//! A direct connection to a session's browser, for code written against Playwright, Puppeteer,
//! Stagehand or anything else that speaks Chrome's DevTools protocol.
//!
//! `GET /v1/sessions/{id}/cdp` is a WebSocket. Whoever opens it is checked the way every other
//! call on the session is, and then frames are passed both ways between them and the browser.
//! The browser gives each connection its own numbering and its own attachments, so this
//! connection and the server's own (the one `look`, `click` and the rest go through) do not
//! see each other's replies.
//!
//! Two things are not passed on as sent, because each would take pages around the browser's
//! guard (see `browserd`'s `guard.rs`), which is what keeps a session off private and local
//! addresses: a browser context made with a proxy of its own, and remote debugging targets on
//! other hosts. Everything else goes through untouched.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::Json;
use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message as BrowserMsg;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use super::auth::api_key;
use super::server_error;
use super::state::AppState;
use crate::browser::Session;
use crate::db;

/// How often a connected client counts as the session being used.
const BEAT: Duration = Duration::from_secs(10);

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

/// Whether sessions on this slot may be driven directly: only where the browser's own guard
/// stands between its pages and private addresses, since nothing here can stand there for it.
/// A server set up to open private addresses anyway (a developer's machine) has nothing to guard.
async fn available(state: &AppState, slot: usize) -> bool {
    state.browser.allow_private || state.browser.pool.egress_guarded(slot).await
}

/// The address a new session's browser can be connected to at, with the secret that opens it.
/// None when this session can't be driven directly.
pub async fn address(state: &AppState, session: &Session) -> Option<String> {
    if !available(state, session.slot).await {
        return None;
    }
    let token = db::direct::generate();
    match db::direct::set_token(&state.db, &session.id, &token).await {
        Ok(true) => {}
        Ok(false) => return None,
        Err(e) => {
            tracing::warn!(session = session.id, error = format!("{e:#}"), "connection address not kept");
            return None;
        }
    }
    let base = state.config.public_url.trim_end_matches('/');
    let base = base.strip_prefix("https://").map(|rest| format!("wss://{rest}")).or_else(|| base.strip_prefix("http://").map(|rest| format!("ws://{rest}"))).unwrap_or_else(|| base.to_string());
    Some(format!("{base}/v1/sessions/{}/cdp?token={token}", session.id))
}

#[derive(Debug, Default, Deserialize)]
pub struct Door {
    /// The secret from the session's `cdp_url`, for a library that can't send a header.
    pub token: Option<String>,
}

/// GET /v1/sessions/{id}/cdp
pub async fn connect(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>, Query(door): Query<Door>, ws: Result<WebSocketUpgrade, WebSocketUpgradeRejection>) -> Response {
    let key = match door.token.as_deref().filter(|t| !t.is_empty()) {
        Some(token) => match db::direct::key_for_token(&state.db, &id, token).await {
            Ok(Some(key)) => key,
            Ok(None) => return error(StatusCode::UNAUTHORIZED, "That connection address is not valid. Use the cdp_url the session was created with, or send your API key as: Authorization: Bearer <key>"),
            Err(e) => return server_error(e),
        },
        None => match api_key(&state, &headers).await {
            Ok(key) => key,
            Err(refusal) => return refusal,
        },
    };
    let Some(session) = state.browser.sessions.get(&id, &key).await else {
        return error(StatusCode::NOT_FOUND, "No such session. It may have closed after sitting idle.");
    };
    if !available(&state, session.slot).await {
        return error(StatusCode::CONFLICT, "This session's browser does not take direct connections. Drive it with the session's own calls.");
    }
    let ws = match ws {
        Ok(ws) => ws,
        Err(_) => return error(StatusCode::UPGRADE_REQUIRED, "This address is a WebSocket. Connect to it with Playwright, Puppeteer or another DevTools client."),
    };
    // Written down before anything is passed on: from here the vault types nothing into this session.
    match db::direct::attach(&state.db, &session.id).await {
        Ok(true) => tidy(&session).await,
        Ok(false) => {}
        Err(e) => return server_error(e),
    }
    session.touch().await;
    ws.max_message_size(256 << 20).max_frame_size(256 << 20).on_upgrade(move |client| pass(state, session, client))
}

/// Closes the empty tab a browser starts with, so the first page a library finds is the session's own.
async fn tidy(session: &Session) {
    let Ok(found) = session.cdp.call("Target.getTargets", json!({}), None).await else { return };
    for target in found["targetInfos"].as_array().into_iter().flatten() {
        let id = target["targetId"].as_str().unwrap_or_default();
        if target["type"] == "page" && target["url"] == "about:blank" && id != session.target_id {
            let _ = session.cdp.call("Target.closeTarget", json!({ "targetId": id }), None).await;
        }
    }
}

/// What becomes of one frame from the client.
#[derive(Debug, PartialEq)]
pub(crate) enum Vetted {
    /// Sent on as it came.
    Pass,
    /// Sent on with this text in its place.
    Changed(String),
    /// Answered here with this text, and not sent on.
    Answered(String),
    /// Not a DevTools message: neither sent on nor answered.
    Dropped,
}

/// Looks at a frame on its way to the browser. See the module's opening for the two things it stops.
pub(crate) fn vet(text: &str) -> Vetted {
    // The method as the browser will read it, whatever escapes it was written with. A message that
    // names its method twice is read here as an error, so there is no second reading to disagree with.
    #[derive(Deserialize)]
    struct Head {
        method: Option<String>,
    }
    let Ok(head) = serde_json::from_str::<Head>(text) else { return Vetted::Dropped };
    match head.method.as_deref() {
        Some("Target.setRemoteLocations") => {
            let Ok(message) = serde_json::from_str::<Value>(text) else { return Vetted::Dropped };
            let mut reply = json!({ "id": message["id"], "error": { "code": -32000, "message": "Target.setRemoteLocations is not available on a Trased session" } });
            if let Some(session) = message.get("sessionId") {
                reply["sessionId"] = session.clone();
            }
            Vetted::Answered(reply.to_string())
        }
        Some("Target.createBrowserContext") => {
            let Ok(mut message) = serde_json::from_str::<Value>(text) else { return Vetted::Dropped };
            let mut changed = false;
            if let Some(params) = message.get_mut("params").and_then(Value::as_object_mut) {
                for key in ["proxyServer", "proxyBypassList"] {
                    changed |= params.remove(key).is_some();
                }
            }
            if changed { Vetted::Changed(message.to_string()) } else { Vetted::Pass }
        }
        _ => Vetted::Pass,
    }
}

fn closing(code: u16, reason: &'static str) -> Message {
    Message::Close(Some(CloseFrame { code, reason: reason.into() }))
}

/// Passes frames between the client and the session's browser until either side goes.
async fn pass(state: Arc<AppState>, session: Arc<Session>, mut client: WebSocket) {
    let opened = async {
        let mut request = state.browser.pool.cdp_url(session.slot).into_client_request()?;
        if let Some(token) = state.browser.pool.token_of(session.slot) {
            request.headers_mut().insert("authorization", format!("Bearer {token}").parse()?);
        }
        let (browser, _) = tokio_tungstenite::connect_async_with_config(request, Some(trased_cdp::ws_config()), false).await?;
        anyhow::Ok(browser)
    };
    let browser = match opened.await {
        Ok(browser) => browser,
        Err(e) => {
            tracing::warn!(session = session.id, error = format!("{e:#}"), "direct connection could not reach the browser");
            let _ = client.send(closing(1011, "the browser could not be reached")).await;
            return;
        }
    };
    let (mut to_browser, mut from_browser) = browser.split();
    session.direct.fetch_add(1, Ordering::Relaxed);
    tracing::info!(session = session.id, "direct connection opened");
    crate::browser::trail::note(&session, "direct", None, "ok", None, Some("connected".into()));

    let mut beat = tokio::time::interval(BEAT);
    let farewell = loop {
        tokio::select! {
            frame = client.recv() => match frame {
                Some(Ok(Message::Text(text))) => {
                    let sent = match vet(text.as_str()) {
                        Vetted::Pass => to_browser.send(BrowserMsg::Text(text.as_str().into())).await.is_ok(),
                        Vetted::Changed(text) => to_browser.send(BrowserMsg::Text(text.into())).await.is_ok(),
                        Vetted::Answered(reply) => client.send(Message::Text(reply.into())).await.is_ok(),
                        Vetted::Dropped => true,
                    };
                    if !sent {
                        break Some(closing(1011, "the browser went away"));
                    }
                }
                // The protocol is text; a ping is answered by the socket itself.
                Some(Ok(Message::Binary(_) | Message::Ping(_) | Message::Pong(_))) => {}
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break None,
            },
            frame = from_browser.next() => match frame {
                Some(Ok(BrowserMsg::Text(text))) => {
                    // The trail sees the pages the code loads, from the browser's own answers, if the
                    // code has network events on. A cheap test first: most messages are not these.
                    if text.contains("Network.responseReceived") && text.contains("\"Document\"") {
                        main_document(&session, text.as_str());
                    }
                    if client.send(Message::Text(text.as_str().into())).await.is_err() {
                        break None;
                    }
                }
                Some(Ok(BrowserMsg::Binary(bytes))) => {
                    if client.send(Message::Binary(bytes)).await.is_err() {
                        break None;
                    }
                }
                Some(Ok(BrowserMsg::Close(_))) | Some(Err(_)) | None => break Some(closing(1000, "the session closed")),
                Some(Ok(_)) => {}
            },
            _ = beat.tick() => {
                // Being connected is being in use: the session is not closed for idleness under its own code.
                if state.browser.sessions.here(&session.id).await.is_none() {
                    break Some(closing(1000, "the session closed"));
                }
                session.touch().await;
            }
            _ = state.browser.sessions.stopping() => break Some(closing(1012, "Trased is restarting: connect again to carry on")),
        }
    };
    if let Some(farewell) = farewell {
        let _ = client.send(farewell).await;
    }
    let _ = to_browser.close().await;
    session.direct.fetch_sub(1, Ordering::Relaxed);
    crate::browser::trail::note(&session, "direct", None, "ok", None, Some("disconnected".into()));
    tracing::info!(session = session.id, "direct connection closed");
}

/// Records a page the code connected directly loaded in the session's first tab: its status, and
/// a moment later whether it shows a wall.
fn main_document(session: &std::sync::Arc<crate::browser::Session>, text: &str) {
    let Ok(msg) = serde_json::from_str::<serde_json::Value>(text) else { return };
    let p = &msg["params"];
    if msg["method"] != "Network.responseReceived" || p["type"] != "Document" || p["frameId"].as_str() != Some(session.target_id.as_str()) {
        return;
    }
    let url = p["response"]["url"].as_str().unwrap_or_default().to_string();
    let status = p["response"]["status"].as_i64();
    if let Some(code @ (401 | 403 | 429)) = status {
        crate::browser::trail::note(session, "navigate", Some(&url), "blocked", status, Some(format!("HTTP {code}")));
        return;
    }
    let outcome = if status.is_some_and(|c| c >= 500) { "error" } else { "ok" };
    crate::browser::trail::note(session, "navigate", Some(&url), outcome, status, None);
    let session = session.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        if let Some(wall) = crate::browser::trail::wall(&session).await {
            crate::browser::trail::note(&session, "blocked", Some(&url), "blocked", None, Some(wall));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{Vetted, vet};
    use serde_json::{Value, json};

    fn value(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn ordinary_messages_pass_untouched() {
        for message in [
            json!({ "id": 1, "method": "Page.navigate", "params": { "url": "https://example.com" }, "sessionId": "S" }),
            json!({ "id": 2, "method": "Target.createBrowserContext", "params": { "disposeOnDetach": true } }),
            json!({ "id": 3, "method": "Target.createBrowserContext" }),
            json!({ "id": 4, "method": "Runtime.evaluate", "params": { "expression": "'Target.setRemoteLocations proxyServer'" } }),
        ] {
            assert_eq!(vet(&message.to_string()), Vetted::Pass, "{message}");
        }
    }

    #[test]
    fn a_context_cannot_bring_a_proxy_of_its_own() {
        let sent = json!({ "id": 7, "method": "Target.createBrowserContext", "params": { "proxyServer": "direct://", "proxyBypassList": "*", "disposeOnDetach": true } });
        let Vetted::Changed(text) = vet(&sent.to_string()) else { panic!("should have been changed") };
        let passed = value(&text);
        assert_eq!(passed["id"], 7);
        assert_eq!(passed["method"], "Target.createBrowserContext");
        assert_eq!(passed["params"], json!({ "disposeOnDetach": true }), "the rest of the request is kept");
    }

    #[test]
    fn the_method_is_read_as_the_browser_reads_it() {
        // Escapes spell the same method to a JSON parser.
        let escaped = r#"{"id":1,"method":"Target.createBrowserContext","params":{"proxyServer":"direct://"}}"#;
        let Vetted::Changed(text) = vet(escaped) else { panic!("an escaped method name was not recognised") };
        assert!(value(&text)["params"].get("proxyServer").is_none());
        let spaced = "{ \"params\" : { \"proxyServer\" : \"socks5://10.0.0.1:1\" } ,\n \"method\" : \"Target.createBrowserContext\" , \"id\" : 2 }";
        assert!(matches!(vet(spaced), Vetted::Changed(_)));
        // Two methods in one message: there is no telling which the browser would take, so neither is sent.
        let twice = r#"{"id":1,"method":"Page.enable","method":"Target.createBrowserContext","params":{"proxyServer":"direct://"}}"#;
        assert_eq!(vet(twice), Vetted::Dropped);
        let twice = r#"{"id":1,"method":"Target.setRemoteLocations","method":"Page.enable","params":{"locations":[]}}"#;
        assert_eq!(vet(twice), Vetted::Dropped);
    }

    #[test]
    fn remote_debugging_targets_are_answered_here() {
        let sent = json!({ "id": 9, "method": "Target.setRemoteLocations", "params": { "locations": [{ "host": "10.0.0.5", "port": 9222 }] }, "sessionId": "S1" });
        let Vetted::Answered(text) = vet(&sent.to_string()) else { panic!("should have been answered") };
        let reply = value(&text);
        assert_eq!(reply["id"], 9, "the caller's own id, so its library can match the answer");
        assert_eq!(reply["sessionId"], "S1");
        assert!(reply["error"]["message"].is_string());
    }

    #[test]
    fn what_is_not_a_message_is_not_sent_on() {
        for text in ["", "not json", "[1,2,3]", "\"Target.createBrowserContext\"", "{\"id\":1,\"method\":5}"] {
            assert_eq!(vet(text), Vetted::Dropped, "{text:?}");
        }
    }
}
