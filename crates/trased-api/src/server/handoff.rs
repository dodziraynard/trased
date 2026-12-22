//! The hand-off's doors: the agent's side (ask, then wait) and the person's
//! side (a live view of the browser over a WebSocket).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use serde::Deserialize;
use serde_json::{Value, json};

use super::auth::api_key;
use super::server_error;
use super::state::AppState;
use crate::browser::handoff::{self, Screen, Started};
use crate::browser::net;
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

/// Starts a hand-off of `s`: to the person who owns the key, or with `guest` to whoever is given the link.
pub async fn ask(state: &AppState, s: &Session, reason: &str, guest: Option<&handoff::Guest>) -> anyhow::Result<Asked> {
    let Some(owner) = db::api_keys::owner(&state.db, &s.key_id).await? else {
        return Ok(Asked::Refused("A hand-off goes to the account that owns the key, and this key has no account. Use a key made in the dashboard.".into()));
    };
    Ok(match handoff::start(&state.browser, &state.db, s, &owner, reason, &state.config.site_url, &state.config.public_url, guest).await? {
        Started::New { id, url } => Asked::Started { id, url },
        Started::Already { id } => Asked::Already { id },
    })
}

#[derive(Debug, Default, Deserialize)]
pub struct AskRequest {
    /// What the person is being asked to do, shown to them. Never an instruction to the agent.
    #[serde(default)]
    pub reason: String,
    /// "guest" for a link that opens without an account. Left out, the link is for the account that owns the key.
    #[serde(default, rename = "for")]
    pub whom: Option<String>,
    /// Guest links: seconds the link may be opened for.
    #[serde(default)]
    pub expires_in: Option<u64>,
    /// Guest links: the sites that may show the link inside a frame of theirs.
    #[serde(default)]
    pub embed_origins: Option<Vec<String>>,
    /// Guest links: a short line for the person opening it.
    #[serde(default)]
    pub label: Option<String>,
}

/// A guest link may be opened for this long unless it says otherwise.
pub const GUEST_OPEN_FOR: u64 = 15 * 60;
/// A guest link can wait no longer than a session can live.
pub const GUEST_OPEN_MAX: u64 = 20 * 60;
const GUEST_OPEN_LIMITS: std::ops::RangeInclusive<u64> = 10..=GUEST_OPEN_MAX;

/// `origin` as a site that may frame a guest link: a scheme and a host, a port if it has one, nothing after.
/// Encrypted sites only, and this machine for building against.
fn embed_origin(origin: &str) -> Option<String> {
    let url = url::Url::parse(origin).ok()?;
    let host = url.host_str()?;
    let local = matches!(host, "localhost" | "127.0.0.1" | "[::1]");
    // One named site, never a pattern.
    if !local && !host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
        return None;
    }
    if !(url.scheme() == "https" || (url.scheme() == "http" && local)) || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let ascii = url.origin().ascii_serialization();
    // Anything after the host and port means it was an address, which says less than it seems to: frames are allowed by site.
    (origin.trim_end_matches('/') == ascii).then_some(ascii)
}

/// What a request for a guest link asked for, checked. `Ok(None)` when it asked for the ordinary link.
pub fn guest_options(whom: Option<&str>, expires_in: Option<u64>, embed_origins: Option<&[String]>, label: Option<&str>) -> Result<Option<handoff::Guest>, String> {
    match whom {
        None | Some("owner") => {
            if expires_in.is_some() || embed_origins.is_some() || label.is_some() {
                return Err("expires_in, embed_origins and label belong to a guest link. Add \"for\": \"guest\".".into());
            }
            return Ok(None);
        }
        Some("guest") => {}
        Some(_) => return Err("\"for\" is \"guest\" or \"owner\".".into()),
    }
    let seconds = expires_in.unwrap_or(GUEST_OPEN_FOR);
    if !GUEST_OPEN_LIMITS.contains(&seconds) {
        return Err(format!("expires_in is a number of seconds from 10 to {GUEST_OPEN_MAX}."));
    }
    let given = embed_origins.unwrap_or_default();
    if given.len() > 5 {
        return Err("embed_origins takes up to 5 sites.".into());
    }
    let mut origins = Vec::new();
    for origin in given {
        let Some(origin) = embed_origin(origin) else {
            return Err(format!("embed_origins takes sites such as https://app.example.com, and {origin:?} is not one."));
        };
        if !origins.contains(&origin) {
            origins.push(origin);
        }
    }
    let label: String = label.unwrap_or_default().chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(80).collect();
    Ok(Some(handoff::Guest { open_for: Duration::from_secs(seconds), embed_origins: origins, label }))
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
    let asked = body.map(|b| b.0).unwrap_or_default();
    let guest = match guest_options(asked.whom.as_deref(), asked.expires_in, asked.embed_origins.as_deref(), asked.label.as_deref()) {
        Ok(guest) => guest,
        Err(why) => return error(StatusCode::BAD_REQUEST, why),
    };
    match ask(&state, &s, &asked.reason, guest.as_ref()).await {
        Ok(Asked::Started { id, url }) => {
            let mut made = json!({ "id": id, "status": "waiting", "url": url, "open_within_seconds": handoff::OPEN_WITHIN.as_secs() });
            if let Some(g) = &guest {
                made["for"] = json!("guest");
                made["open_within_seconds"] = json!(g.open_for.as_secs());
                made["embed_origins"] = json!(g.embed_origins);
            }
            (StatusCode::CREATED, Json(made)).into_response()
        }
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

#[derive(Debug, Default, Deserialize)]
pub struct EndQuery {
    /// The hand-off to end. Left out, whichever is open.
    #[serde(default)]
    pub id: Option<String>,
}

/// DELETE /v1/sessions/{id}/handoff: takes an open hand-off back. Its link stops working and the session is the agent's again.
pub async fn end(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>, Query(q): Query<EndQuery>) -> Response {
    let key = match api_key(&state, &headers).await {
        Ok(k) => k,
        Err(r) => return r,
    };
    let Some(s) = state.browser.sessions.get(&id, &key).await else {
        return error(StatusCode::NOT_FOUND, "No such session. It may have closed after sitting idle.");
    };
    s.touch().await;
    let open = handoff::active(&state.browser, &state.db, &s).await;
    match (open, q.id) {
        (Some(open), wanted) if wanted.as_deref().is_none_or(|w| w == open) => {
            handoff::finish(&state.browser, &state.db, &s, "withdrawn").await;
            *s.handoff_told.lock().await = Some(open.clone());
            Json(json!({ "id": open, "status": "withdrawn" })).into_response()
        }
        _ => error(StatusCode::NOT_FOUND, "This session has no open hand-off to end."),
    }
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
    /// A guest link, opened by whoever was given it.
    Guest(String),
    /// The homepage demo, from the visitor's page that started the run, holding the pass it was given.
    Demo,
}

/// The page a guest link opens, served from here so each link can say where it may be framed.
const GUEST_HTML: &str = include_str!("../../assets/handoff-guest.html");
const GUEST_DATA: &str = "__TRASED_GUEST__";

fn attribute(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The guest page for one link: what it should know before it connects, a script that only this answer may run,
/// and the sites that may frame it. `origins` empty: no site may.
fn guest_document(public_url: &str, standing: &str, label: &str, reason: &str, site: &str, origins: &[String]) -> (String, String) {
    use rand::RngCore;
    let mut raw = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut raw);
    let nonce = hex::encode(raw);
    let known = json!({ "state": standing, "label": label, "reason": reason, "site": site, "origins": origins }).to_string();
    let html = GUEST_HTML.replacen("<script", &format!("<script nonce=\"{nonce}\""), 1).replacen(GUEST_DATA, &attribute(&known), 1);
    let base = public_url.trim_end_matches('/');
    let socket = if let Some(rest) = base.strip_prefix("https://") { format!("wss://{rest}") } else { base.replacen("http://", "ws://", 1) };
    let ancestors = if origins.is_empty() { "'none'".to_string() } else { origins.join(" ") };
    let policy = format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'unsafe-inline'; img-src data: blob:; connect-src 'self' {socket}; base-uri 'none'; form-action 'none'; frame-ancestors {ancestors}"
    );
    (html, policy)
}

/// GET /handoff/g/{token}: the page behind a guest link. It shows nothing of the browser until it has connected and been let in.
pub async fn guest_page(State(state): State<Arc<AppState>>, Path(token): Path<String>) -> Response {
    let record = if token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()) { db::handoffs::by_token(&state.db, &token).await.ok().flatten().filter(|r| r.guest) } else { None };
    // The start screen names the site before anything connects. Looking costs nothing and claims nothing.
    let mut site = String::new();
    if let Some(r) = record.as_ref().filter(|r| !r.ended)
        && let Some(s) = state.browser.sessions.get(&r.session_id, &r.key_id).await
        && let Ok(Ok(tree)) = tokio::time::timeout(Duration::from_secs(2), s.call("Page.getFrameTree", json!({}))).await
    {
        site = tree["frameTree"]["frame"]["url"].as_str().unwrap_or_default().to_string();
    }
    let (status, standing, label, reason, origins) = match &record {
        Some(r) if r.ended => (StatusCode::GONE, "ended", r.label.as_str(), "", r.embed_origins.as_slice()),
        Some(r) => (StatusCode::OK, "open", r.label.as_str(), r.reason.as_str(), r.embed_origins.as_slice()),
        None => (StatusCode::NOT_FOUND, "unknown", "", "", [].as_slice()),
    };
    let (html, policy) = guest_document(&state.config.public_url, standing, label, reason, &site, origins);
    let mut res = (status, html).into_response();
    let h = res.headers_mut();
    h.insert(CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    // The address is a key: it is kept by nothing and told to no site reached from here.
    h.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(HeaderName::from_static("x-robots-tag"), HeaderValue::from_static("noindex, nofollow"));
    if origins.is_empty() {
        h.insert(X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    }
    if let Ok(policy) = HeaderValue::from_str(&policy) {
        h.insert(CONTENT_SECURITY_POLICY, policy);
    }
    res
}

/// GET /api/handoff/g/{token}/ws: the live view, from a guest link.
pub async fn live_guest(State(state): State<Arc<AppState>>, Path(token): Path<String>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(64 * 1024).on_upgrade(move |socket| serve(state, Door::Guest(token), socket))
}

/// GET /api/handoff/{token}/ws: the person's live view, from the link.
pub async fn live(State(state): State<Arc<AppState>>, Path(token): Path<String>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(64 * 1024).on_upgrade(move |socket| serve(state, Door::Link(token), socket))
}

/// GET /api/demo/live: the visitor taking over the homepage demo's browser.
pub async fn live_demo(State(state): State<Arc<AppState>>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(64 * 1024).on_upgrade(move |socket| serve(state, Door::Demo, socket))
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
    // What a guest link's maker wants its opener to see.
    let mut label = String::new();
    // A demo run's browser is the visitor's only until the run ends.
    let mut ends: Option<Instant> = None;

    let (s, handoff_id, reason) = match door {
        Door::Link(token) => {
            let found = match db::handoffs::by_token(&state.db, &token).await {
                Ok(found) => found,
                Err(_) => {
                    tell(&mut socket, refuse("Something went wrong. Try again in a moment.")).await;
                    return;
                }
            };
            // A guest link has its own door.
            let Some(record) = found.filter(|r| !r.guest) else {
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
        Door::Demo => {
            let found = match hello["pass"].as_str() {
                Some(pass) => state.demo.take_pass(pass).await,
                None => None,
            };
            let Some((s, handoff_id, run_ends)) = found else {
                tell(&mut socket, refuse("This view took too long to open. Press Take over again.")).await;
                return;
            };
            if handoff::active(&state.browser, &state.db, &s).await.as_deref() != Some(handoff_id.as_str()) {
                tell(&mut socket, refuse("The agent has the browser again.")).await;
                return;
            }
            let reason = s.handoff.lock().await.as_ref().map(|h| h.reason.clone()).unwrap_or_default();
            ends = Some(run_ends);
            (s, handoff_id, reason)
        }
        Door::Guest(token) => {
            let found = match db::handoffs::by_token(&state.db, &token).await {
                Ok(found) => found,
                Err(_) => {
                    tell(&mut socket, refuse("Something went wrong. Try again in a moment.")).await;
                    return;
                }
            };
            let Some(record) = found.filter(|r| r.guest) else {
                tell(&mut socket, refuse("This link is not valid.")).await;
                return;
            };
            if record.ended {
                tell(&mut socket, refuse("This link has ended. Ask for a new one.")).await;
                return;
            }
            let Some(s) = state.browser.sessions.get(&record.session_id, &record.key_id).await else {
                db::handoffs::finish(&state.db, &record.id, "session closed").await;
                tell(&mut socket, refuse("This link has ended. Ask for a new one.")).await;
                return;
            };
            if handoff::active(&state.browser, &state.db, &s).await.as_deref() != Some(record.id.as_str()) {
                tell(&mut socket, refuse("This link has ended. Ask for a new one.")).await;
                return;
            }
            // The link belongs to the first browser that opens it. That browser is given a pass, which it shows from then on;
            // anyone who comes by the link later has none.
            let elsewhere = "This link is already open in another browser. Go back to where you first opened it, or ask for a new link.";
            let let_in = match hello["pass"].as_str() {
                Some(pass) => db::handoffs::viewer_is(&state.db, &record.id, pass).await.unwrap_or(false),
                None if record.bound => false,
                None => {
                    use rand::RngCore;
                    let mut raw = [0u8; 32];
                    rand::rngs::OsRng.fill_bytes(&mut raw);
                    let pass = hex::encode(raw);
                    let bound = db::handoffs::bind_viewer(&state.db, &record.id, &pass).await.unwrap_or(false);
                    bound && tell(&mut socket, json!({ "t": "pass", "pass": pass })).await
                }
            };
            if !let_in {
                tell(&mut socket, refuse(elsewhere)).await;
                return;
            }
            label = record.label;
            (s, record.id, record.reason)
        }
    };
    // One view at a time. A page that is reloading closes its old view a moment after the new one arrives, so wait that moment out first.
    for _ in 0..30 {
        if !s.handoff.lock().await.as_ref().is_some_and(|h| h.live) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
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
        let deadline = opened + handoff::control_for();
        (h.ended.subscribe(), ends.map_or(deadline, |e| e.min(deadline)))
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
                json!({ "t": "ready", "reason": reason, "label": label, "url": page_url, "viewport": { "w": w, "h": h }, "seconds_left": deadline.saturating_duration_since(Instant::now()).as_secs() }),
            )
            .await;
            // A server that is stopping drops the view; the hand-off stays open and the person's page connects again to the next run.
            tokio::select! {
                outcome = run(&state, &s, &mut socket, &mut events, &mut ended, deadline) => outcome,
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
    state: &AppState,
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
    // A pasted link on its way. A slow site must not hold up the picture, Done or Cancel, so it is waited for beside them.
    let mut opening: Option<Pin<Box<dyn Future<Output = Result<(), String>> + Send + '_>>> = None;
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
            opened = async { match opening.as_mut() { Some(link) => link.await, None => std::future::pending().await } } => {
                opening = None;
                let news = match opened {
                    Ok(()) => json!({ "t": "opened" }),
                    Err(why) => json!({ "t": "unopened", "message": why }),
                };
                if !tell(socket, news).await {
                    return None;
                }
            }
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
                        // A link sent to the person, such as a sign-in link in an email: it has to open here, not in their own browser.
                        Some("open") => {
                            opening = Some(Box::pin(open_link(state, s, m["url"].as_str().unwrap_or_default().to_string())));
                            Ok(())
                        }
                        // The person changed their mind about a link that is still on its way.
                        Some("stop") if opening.take().is_some() => s.call("Page.stopLoading", json!({})).await.map(|_| ()),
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

/// Opens a link the person pasted, held to the same rules as an address from the agent. Err says why not, to them.
async fn open_link(state: &AppState, s: &Session, link: String) -> Result<(), String> {
    // The homepage demo is kept to its own sites, and nobody gives it an address.
    if s.hosts.is_some() {
        return Err("Links can't be opened here.".into());
    }
    let url = net::check_url(link.trim(), state.browser.allow_private).await?;
    match s.call("Page.navigate", json!({ "url": url.as_str() })).await {
        Ok(r) => match r["errorText"].as_str().unwrap_or_default() {
            "" => Ok(()),
            // A download, or an answer with no page in it.
            "net::ERR_ABORTED" => Err("That link didn't open a page.".into()),
            _ => Err("That page didn't open. Check the link and try again.".into()),
        },
        Err(_) => {
            let _ = s.call("Page.stopLoading", json!({})).await;
            Err("That page took too long to open. Try again.".into())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ordinary_link_takes_no_guest_options() {
        assert!(guest_options(None, None, None, None).unwrap().is_none());
        assert!(guest_options(Some("owner"), None, None, None).unwrap().is_none());
        // Asking for a guest's settings without asking for a guest link is a mistake worth hearing about.
        assert!(guest_options(None, Some(60), None, None).is_err());
        assert!(guest_options(None, None, Some(&["https://app.example.com".to_string()]), None).is_err());
        assert!(guest_options(Some("anyone"), None, None, None).is_err());
    }

    #[test]
    fn a_guest_link_lasts_as_long_as_asked_within_bounds() {
        assert_eq!(guest_options(Some("guest"), None, None, None).unwrap().unwrap().open_for.as_secs(), GUEST_OPEN_FOR);
        assert_eq!(guest_options(Some("guest"), Some(120), None, None).unwrap().unwrap().open_for.as_secs(), 120);
        assert!(guest_options(Some("guest"), Some(1), None, None).is_err());
        assert!(guest_options(Some("guest"), Some(GUEST_OPEN_MAX), None, None).is_ok());
        assert!(guest_options(Some("guest"), Some(GUEST_OPEN_MAX + 1), None, None).is_err());
    }

    #[test]
    fn only_a_whole_site_may_frame_a_guest_link() {
        for good in ["https://app.example.com", "https://app.example.com/", "https://app.example.com:8443", "http://localhost:3000", "http://127.0.0.1:5173"] {
            assert!(embed_origin(good).is_some(), "{good}");
        }
        for bad in ["*", "https://*.example.com", "http://app.example.com", "https://app.example.com/path", "https://user@app.example.com", "app.example.com", "javascript:alert(1)", "https://a.example.com https://b.example.com", "'none'", "https://app.example.com; script-src *"] {
            assert!(embed_origin(bad).is_none(), "{bad}");
            assert!(guest_options(Some("guest"), None, Some(&[bad.to_string()]), None).is_err(), "{bad}");
        }
        let many: Vec<String> = (0..9).map(|n| format!("https://s{n}.example.com")).collect();
        assert!(guest_options(Some("guest"), None, Some(&many), None).is_err());
    }

    #[test]
    fn a_label_is_short_plain_text() {
        let g = guest_options(Some("guest"), None, None, Some(&format!("  Acme\u{0007}\n Assistant {}", "x".repeat(500)))).unwrap().unwrap();
        assert!(g.label.starts_with("Acme Assistant"));
        assert!(g.label.chars().count() <= 80 && !g.label.chars().any(char::is_control));
    }

    fn policy_part<'a>(policy: &'a str, name: &str) -> &'a str {
        policy.split(';').map(str::trim).find_map(|part| part.strip_prefix(name)).unwrap_or_default().trim()
    }

    #[test]
    fn a_guest_page_is_framed_only_where_its_link_says() {
        let (_, alone) = guest_document("https://api.example.test", "open", "", "", "", &[]);
        assert_eq!(policy_part(&alone, "frame-ancestors"), "'none'");
        let (_, framed) = guest_document("https://api.example.test", "open", "", "", "", &["https://app.example.com".to_string(), "https://admin.example.com".to_string()]);
        assert_eq!(policy_part(&framed, "frame-ancestors"), "https://app.example.com https://admin.example.com");
    }

    #[test]
    fn a_guest_page_runs_only_its_own_script_and_talks_only_to_this_server() {
        let (html, policy) = guest_document("https://api.example.test", "open", "", "", "", &[]);
        let nonce = policy_part(&policy, "script-src").trim_start_matches("'nonce-").trim_end_matches('\'').to_string();
        assert!(nonce.len() >= 32 && html.contains(&format!("<script nonce=\"{nonce}\"")));
        assert_eq!(policy_part(&policy, "default-src"), "'none'");
        assert_eq!(policy_part(&policy, "connect-src"), "'self' wss://api.example.test");
        // Each answer has a script pass of its own.
        assert_ne!(guest_document("https://api.example.test", "open", "", "", "", &[]).1, policy);
    }

    #[test]
    fn what_a_guest_page_is_told_cannot_break_out_of_the_page() {
        let (html, _) = guest_document("https://api.example.test", "open", "\"><script>alert(1)</script>", "</script><script>alert(2)</script>", "", &[]);
        assert!(!html.contains("<script>alert(1)") && !html.contains("<script>alert(2)"));
        assert!(!html.contains(GUEST_DATA));
    }
}
