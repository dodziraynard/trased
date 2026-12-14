//! The hand-off's doors: the agent's side (ask, then wait) and the person's
//! side (a live view of the browser over a WebSocket).

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use serde::Deserialize;
use serde_json::{Value, json};

use super::auth::api_key;
use super::server_error;
use super::state::AppState;
use crate::browser::handoff::{self, Screen, Started};
use crate::browser::session::Session;
use crate::db;

fn error(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "error": message.into() }))).into_response()
}

/// What the agent is told when it asks for a hand-off, over REST or MCP.
pub enum Asked {
    Started { id: String, url: String },
    Already { id: String },
    Refused(String),
}

/// Starts a hand-off of `s` to the person who owns the key.
pub async fn ask(state: &AppState, s: &Session, reason: &str) -> anyhow::Result<Asked> {
    let Some(owner) = db::api_keys::owner(&state.db, &s.key_id).await? else {
        return Ok(Asked::Refused("A hand-off goes to the account that owns the key, and this key has no account. Use a key made in the dashboard.".into()));
    };
    Ok(match handoff::start(&state.browser, &state.db, s, &owner, reason, &state.config.site_url).await? {
        Started::New { id, url } => Asked::Started { id, url },
        Started::Already { id } => Asked::Already { id },
    })
}

#[derive(Debug, Default, Deserialize)]
pub struct AskRequest {
    /// What the person is being asked to do, shown to them. Never an instruction to the agent.
    #[serde(default)]
    pub reason: String,
}

/// POST /v1/sessions/{id}/handoff
pub async fn start(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>, body: Option<Json<AskRequest>>) -> Response {
    let key = match api_key(&state, &headers).await {
        Ok(k) => k,
        Err(r) => return r,
    };
    let Some(s) = state.browser.sessions.get(&id, &key).await else {
        return error(StatusCode::NOT_FOUND, "No such session. It may have closed after sitting idle.");
    };
    s.touch().await;
    let reason = body.map(|b| b.0.reason).unwrap_or_default();
    match ask(&state, &s, &reason).await {
        Ok(Asked::Started { id, url }) => (StatusCode::CREATED, Json(json!({ "id": id, "status": "waiting", "url": url, "open_within_seconds": handoff::OPEN_WITHIN.as_secs() }))).into_response(),
        Ok(Asked::Already { id }) => Json(json!({ "id": id, "status": "waiting" })).into_response(),
        Ok(Asked::Refused(why)) => error(StatusCode::BAD_REQUEST, why),
        Err(e) => server_error(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct WaitQuery {
    pub id: String,
    /// Seconds to wait for it to end, up to 50.
    #[serde(default)]
    pub wait: u64,
}

/// GET /v1/sessions/{id}/handoff?id=&wait=
pub async fn status(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>, Query(q): Query<WaitQuery>) -> Response {
    let key = match api_key(&state, &headers).await {
        Ok(k) => k,
        Err(r) => return r,
    };
    let Some(s) = state.browser.sessions.get(&id, &key).await else {
        return error(StatusCode::NOT_FOUND, "No such session. It may have closed after sitting idle.");
    };
    s.touch().await;
    let status = handoff::wait(&state.browser, &state.db, &s, &q.id, Duration::from_secs(q.wait.min(50))).await;
    if status == "unknown" {
        return error(StatusCode::NOT_FOUND, "This session has no hand-off with that id.");
    }
    Json(json!({ "id": q.id, "status": status })).into_response()
}

/// A pass for the in-chat view: it opens one hand-off, once, and only for a short while.
pub struct ViewTicket {
    pub session_id: String,
    pub key_id: String,
    pub handoff_id: String,
    pub expires: Instant,
}

/// Makes a pass for the hand-off `handoff_id`. Any earlier pass for it stops working.
async fn mint_ticket(state: &AppState, s: &Session, handoff_id: &str) -> String {
    use rand::RngCore;
    let mut raw = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut raw);
    let ticket = hex::encode(raw);
    let now = Instant::now();
    let mut all = state.view_tickets.lock().await;
    all.retain(|_, t| t.expires > now && t.handoff_id != handoff_id);
    all.insert(db::handoffs::hash(&ticket), ViewTicket { session_id: s.id.clone(), key_id: s.key_id.clone(), handoff_id: handoff_id.to_string(), expires: now + handoff::pass_for() });
    ticket
}

/// What the in-chat view is told about a hand-off. With `open`, and while nobody else has the
/// browser on screen, the answer carries a pass and the address to connect to.
///
/// The view asks through the chat app, which calls this with the connector's own key: whoever
/// is in that conversation is the holder of the key the session belongs to.
pub async fn view(state: &AppState, key_id: &str, session_id: &str, handoff_id: &str, open: bool) -> Value {
    let Some(s) = state.browser.sessions.get(session_id, key_id).await else {
        return json!({ "status": "session closed" });
    };
    if handoff::active(&state.browser, &state.db, &s).await.as_deref() != Some(handoff_id) {
        let status = handoff::outcome_of(&s, handoff_id).await.unwrap_or("ended");
        return json!({ "status": status, "told": handoff::told(&s, handoff_id).await });
    }
    let Some((reason, live, opened, seconds_left)) = handoff::standing(&s).await else {
        return json!({ "status": "ended" });
    };
    let mut out = json!({ "status": "waiting", "reason": reason, "live": live, "opened": opened, "seconds_left": seconds_left });
    if open && !live {
        s.touch().await;
        out["ticket"] = json!(mint_ticket(state, &s, handoff_id).await);
        let base = state.config.public_url.trim_end_matches('/');
        let ws = if let Some(rest) = base.strip_prefix("https://") { format!("wss://{rest}") } else { base.replacen("http://", "ws://", 1) };
        out["ws"] = json!(format!("{ws}/api/handoff-view/ws"));
    }
    out
}

/// Which way the person came to the live view.
pub enum Door {
    /// The link, opened in a browser by the signed-in owner of the key.
    Link(String),
    /// The view inside a chat app, holding a pass.
    Pass,
}

/// GET /api/handoff/{token}/ws: the person's live view, from the link.
pub async fn live(State(state): State<Arc<AppState>>, Path(token): Path<String>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(64 * 1024).on_upgrade(move |socket| serve(state, Door::Link(token), socket))
}

/// GET /api/handoff-view/ws: the person's live view, from inside a chat app.
pub async fn live_view(State(state): State<Arc<AppState>>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(64 * 1024).on_upgrade(move |socket| serve(state, Door::Pass, socket))
}

async fn tell(socket: &mut WebSocket, message: Value) -> bool {
    socket.send(Message::Text(message.to_string().into())).await.is_ok()
}

async fn serve(state: Arc<AppState>, door: Door, mut socket: WebSocket) {
    // The first message says who is there. A browser can't send a header with a WebSocket, and the address is no place for a session token or a pass.
    let first = tokio::time::timeout(Duration::from_secs(10), socket.recv()).await;
    let Ok(Some(Ok(Message::Text(first)))) = first else { return };
    let hello: Value = serde_json::from_str(first.as_str()).unwrap_or(Value::Null);
    let refuse = |message: &str| json!({ "t": "error", "message": message });

    let (s, handoff_id, reason) = match door {
        Door::Link(token) => {
            let found = match db::handoffs::by_token(&state.db, &token).await {
                Ok(found) => found,
                Err(_) => {
                    tell(&mut socket, refuse("Something went wrong. Try again in a moment.")).await;
                    return;
                }
            };
            let Some(record) = found else {
                tell(&mut socket, refuse("This link is not valid.")).await;
                return;
            };
            let user = match hello["session"].as_str() {
                Some(session) => db::sessions::user_for_token(&state.db, session).await.ok().flatten(),
                None => None,
            };
            let Some(user) = user else {
                tell(&mut socket, json!({ "t": "signin" })).await;
                return;
            };
            if user != record.owner {
                tell(&mut socket, refuse("This link belongs to another account. Sign in with the account your agent runs under.")).await;
                return;
            }
            if record.ended {
                tell(&mut socket, refuse("This hand-off has ended.")).await;
                return;
            }
            let Some(s) = state.browser.sessions.get(&record.session_id, &record.key_id).await else {
                db::handoffs::finish(&state.db, &record.id, "session closed").await;
                tell(&mut socket, refuse("The browser session has closed, so there is nothing to take over.")).await;
                return;
            };
            if handoff::active(&state.browser, &state.db, &s).await.as_deref() != Some(record.id.as_str()) {
                tell(&mut socket, refuse("This hand-off has ended.")).await;
                return;
            }
            (s, record.id, record.reason)
        }
        Door::Pass => {
            // A pass is taken out as it is used, so it opens the browser once.
            let pass = match hello["ticket"].as_str() {
                Some(ticket) => state.view_tickets.lock().await.remove(&db::handoffs::hash(ticket)),
                None => None,
            };
            let Some(pass) = pass.filter(|p| p.expires > Instant::now()) else {
                tell(&mut socket, json!({ "t": "error", "again": true, "message": "This view took too long to open. Open it again." })).await;
                return;
            };
            let Some(s) = state.browser.sessions.get(&pass.session_id, &pass.key_id).await else {
                tell(&mut socket, refuse("The browser session has closed, so there is nothing to take over.")).await;
                return;
            };
            if handoff::active(&state.browser, &state.db, &s).await.as_deref() != Some(pass.handoff_id.as_str()) {
                tell(&mut socket, refuse("This hand-off has ended.")).await;
                return;
            }
            let reason = s.handoff.lock().await.as_ref().map(|h| h.reason.clone()).unwrap_or_default();
            (s, pass.handoff_id, reason)
        }
    };
    // One view at a time.
    let (mut ended, deadline) = {
        let mut held = s.handoff.lock().await;
        let Some(h) = held.as_mut() else { return };
        if h.live {
            drop(held);
            tell(&mut socket, refuse("This hand-off is open in another window.")).await;
            return;
        }
        h.live = true;
        let opened = *h.opened.get_or_insert_with(Instant::now);
        (h.ended.subscribe(), opened + handoff::control_for())
    };
    db::handoffs::opened(&state.db, &handoff_id).await;

    let screen = hello["screen"].as_object().map(|sc| Screen {
        width: (sc.get("w").and_then(Value::as_f64).unwrap_or(390.0) as u32).clamp(320, 1600),
        height: (sc.get("h").and_then(Value::as_f64).unwrap_or(700.0) as u32).clamp(320, 1600),
        scale: sc.get("scale").and_then(Value::as_f64).unwrap_or(1.0).clamp(1.0, 3.0),
        touch: sc.get("touch").and_then(Value::as_bool).unwrap_or(false),
    });
    let mut events = s.cdp.subscribe();
    let outcome = match handoff::begin_live(&s, screen).await {
        Err(e) => {
            tracing::warn!(session = s.id, error = format!("{e:#}"), "the live view did not start");
            tell(&mut socket, refuse("The browser could not be shown. Try opening the link again.")).await;
            None
        }
        Ok(()) => {
            let page_url = s.call("Page.getFrameTree", json!({})).await.ok().and_then(|t| t["frameTree"]["frame"]["url"].as_str().map(str::to_string)).unwrap_or_default();
            let (w, h) = screen.map(|sc| (sc.width, sc.height)).unwrap_or(s.viewport);
            tell(
                &mut socket,
                json!({ "t": "ready", "reason": reason, "url": page_url, "viewport": { "w": w, "h": h }, "seconds_left": deadline.saturating_duration_since(Instant::now()).as_secs() }),
            )
            .await;
            // A server that is stopping drops the view; the hand-off stays open and the person's page connects again to the next run.
            tokio::select! {
                outcome = run(&s, &mut socket, &mut events, &mut ended, deadline) => outcome,
                _ = state.browser.sessions.stopping() => None,
            }
        }
    };

    match outcome {
        Some(outcome) => {
            handoff::finish(&state.browser, &state.db, &s, outcome).await;
            tell(&mut socket, json!({ "t": "ended", "outcome": outcome })).await;
        }
        None => {
            // The connection dropped, or the hand-off was ended from elsewhere. If it is still open, the person can come back to it.
            handoff::pause_live(&s).await;
            if let Some(h) = s.handoff.lock().await.as_mut() {
                h.live = false;
            }
            // Ended from elsewhere (the agent closed the session, or the time ran out): the person is told which, so the page does not offer to reconnect.
            let how = *ended.borrow();
            if let Some(outcome) = how {
                tell(&mut socket, json!({ "t": "ended", "outcome": outcome })).await;
            }
        }
    }
    let _ = socket.send(Message::Close(None)).await;
}

/// The live view's loop. Returns how the hand-off ended, or None when the connection simply went away.
async fn run(
    s: &Session,
    socket: &mut WebSocket,
    events: &mut tokio::sync::broadcast::Receiver<trased_cdp::Event>,
    ended: &mut tokio::sync::watch::Receiver<Option<&'static str>>,
    deadline: Instant,
) -> Option<&'static str> {
    let until = tokio::time::Instant::from_std(deadline);
    // The stream comes at one pixel per point whatever the screen, so it is soft on a phone. It carries motion;
    // anything that holds still is sent again as a still at the screen's own sharpness.
    let mut still_at: Option<tokio::time::Instant> = Some(tokio::time::Instant::now());
    let mut last_frame: Option<tokio::time::Instant> = None;
    let mut echo_until = tokio::time::Instant::now();
    let mut echoes_left = 1u8;
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(until) => return Some("expired"),
            _ = async { match still_at { Some(at) => tokio::time::sleep_until(at).await, None => std::future::pending().await } } => {
                still_at = None;
                let shot = tokio::time::timeout(Duration::from_secs(3), s.call("Page.captureScreenshot", json!({ "format": "jpeg", "quality": 90, "optimizeForSpeed": true }))).await;
                if let Ok(Ok(shot)) = shot
                    && let Ok(still) = base64::engine::general_purpose::STANDARD.decode(shot["data"].as_str().unwrap_or_default())
                    && !still.is_empty()
                    && socket.send(Message::Binary(still.into())).await.is_err()
                {
                    return None;
                }
                // Taking a still can itself make the stream send a frame of the same picture.
                echo_until = tokio::time::Instant::now() + Duration::from_millis(120);
            }
            _ = ended.changed() => return None,
            event = events.recv() => {
                let event = match event {
                    Ok(event) => event,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => return None,
                };
                if event.session_id.as_deref() != Some(s.target().as_str()) {
                    continue;
                }
                match event.method.as_str() {
                    "Page.screencastFrame" => {
                        let now = tokio::time::Instant::now();
                        if now < echo_until {
                            // Probably the still's own echo; one more still covers the case that it was a real change.
                            if echoes_left > 0 {
                                echoes_left -= 1;
                                still_at = Some(echo_until + Duration::from_millis(60));
                            }
                        } else {
                            echoes_left = 1;
                            let moving = last_frame.is_some_and(|at| now.duration_since(at) < Duration::from_millis(150));
                            last_frame = Some(now);
                            if moving {
                                let frame = base64::engine::general_purpose::STANDARD.decode(event.params["data"].as_str().unwrap_or_default()).unwrap_or_default();
                                if socket.send(Message::Binary(frame.into())).await.is_err() {
                                    return None;
                                }
                                still_at = Some(now + Duration::from_millis(180));
                            } else {
                                // A lone change (a typed letter, the cursor blinking) goes out sharp straight away.
                                still_at = Some(now + Duration::from_millis(45));
                            }
                        }
                        // The browser sends the next frame only once this one is acknowledged, so a slow connection gets fewer frames, not a queue.
                        let _ = s.call("Page.screencastFrameAck", json!({ "sessionId": event.params["sessionId"] })).await;
                    }
                    "Runtime.bindingCalled" if event.params["name"] == "__trasedReport" => {
                        let report: Value = serde_json::from_str(event.params["payload"].as_str().unwrap_or("null")).unwrap_or(Value::Null);
                        match report["t"].as_str() {
                            // What the person typed into a password field stays here.
                            Some("secret") => s.hold_secret(report["v"].as_str().unwrap_or_default()).await,
                            Some("fields" | "focus" | "blur") => {
                                if !tell(socket, report).await {
                                    return None;
                                }
                            }
                            _ => {}
                        }
                    }
                    "Page.frameNavigated" if event.params["frame"]["parentId"].is_null() => {
                        if !tell(socket, json!({ "t": "page", "url": event.params["frame"]["url"] })).await {
                            return None;
                        }
                    }
                    _ => {}
                }
            }
            message = socket.recv() => {
                let text = match message {
                    Some(Ok(Message::Text(text))) => text,
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return None,
                    Some(Ok(_)) => continue,
                };
                s.touch().await;
                let m: Value = serde_json::from_str(text.as_str()).unwrap_or(Value::Null);
                let (x, y) = (m["x"].as_f64().unwrap_or(0.0), m["y"].as_f64().unwrap_or(0.0));
                let sent = match m["t"].as_str() {
                    Some("done") => return Some("done"),
                    Some("cancel") => return Some("cancelled"),
                    Some("touch") => {
                        let (kind, points) = match m["p"].as_str() {
                            Some("start") => ("touchStart", json!([{ "x": x, "y": y }])),
                            Some("move") => ("touchMove", json!([{ "x": x, "y": y }])),
                            Some("cancel") => ("touchCancel", json!([])),
                            _ => ("touchEnd", json!([])),
                        };
                        s.call("Input.dispatchTouchEvent", json!({ "type": kind, "touchPoints": points })).await.map(|_| ())
                    }
                    Some("mouse") => {
                        let (kind, buttons) = match m["p"].as_str() {
                            Some("down") => ("mousePressed", 1),
                            Some("up") => ("mouseReleased", 0),
                            _ => ("mouseMoved", if m["held"] == true { 1 } else { 0 }),
                        };
                        let button = if kind == "mouseMoved" && buttons == 0 { "none" } else { "left" };
                        s.call("Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": if kind == "mouseMoved" { 0 } else { 1 } })).await.map(|_| ())
                    }
                    Some("wheel") => s
                        .call("Input.dispatchMouseEvent", json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": m["dx"].as_f64().unwrap_or(0.0).clamp(-2000.0, 2000.0), "deltaY": m["dy"].as_f64().unwrap_or(0.0).clamp(-2000.0, 2000.0) }))
                        .await
                        .map(|_| ()),
                    Some("text") => handoff::set_text(s, m["v"].as_str().unwrap_or_default()).await,
                    Some("char") => s.call("Input.insertText", json!({ "text": m["v"].as_str().unwrap_or_default() })).await.map(|_| ()),
                    Some("key") => handoff::key(s, m["k"].as_str().unwrap_or_default()).await,
                    Some("nav") => match m["a"].as_str() {
                        Some("reload") => s.call("Page.reload", json!({})).await.map(|_| ()),
                        Some(way @ ("back" | "forward")) => go(s, way == "back").await,
                        _ => Ok(()),
                    },
                    _ => Ok(()),
                };
                if let Err(e) = sent {
                    tracing::debug!(session = s.id, error = format!("{e:#}"), "hand-off input not delivered");
                }
            }
        }
    }
}

/// One step back or forward in the tab's history.
async fn go(s: &Session, back: bool) -> anyhow::Result<()> {
    let history = s.call("Page.getNavigationHistory", json!({})).await?;
    let at = history["currentIndex"].as_i64().unwrap_or(0);
    let wanted = if back { at - 1 } else { at + 1 };
    if let Some(entry) = usize::try_from(wanted).ok().and_then(|i| history["entries"].get(i)) {
        s.call("Page.navigateToHistoryEntry", json!({ "entryId": entry["id"] })).await?;
    }
    Ok(())
}
