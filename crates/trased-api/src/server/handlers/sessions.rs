//! Browser sessions. One session is one browser, opened on a URL, that the
//! caller reads and drives until it closes it (or it idles out).

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use super::super::auth::api_key;
use super::super::server_error;
use crate::db;
use super::super::state::AppState;
use base64::Engine;

use crate::browser::session::{self, OpenError, OpenOptions, Refused};
use crate::browser::view::{self, Narrow};
use crate::browser::{Session, net, page, snapshot};

fn error(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "error": message.into() }))).into_response()
}

/// A browser fault is the caller's to know about in words, and ours in detail.
fn browser_error(e: anyhow::Error) -> Response {
    tracing::warn!(error = format!("{e:#}"), "browser call failed");
    error(StatusCode::BAD_GATEWAY, format!("The browser could not do that: {e}"))
}

/// What an agent is told when it calls a session its person has taken over.
pub const HANDED_OVER: &str = "A person has this browser for now, to do what only they can. Call handoff with its id to wait for them to finish.";

/// The caller's session, with its turn taken and its idle clock reset.
async fn owned(state: &AppState, headers: &HeaderMap, id: &str) -> Result<Arc<Session>, Response> {
    let key = api_key(state, headers).await?;
    let Some(session) = state.browser.sessions.get(id, &key).await else {
        return Err(error(StatusCode::NOT_FOUND, "No such session. It may have closed after sitting idle."));
    };
    session.touch().await;
    // While its person has the browser, the agent stays out: it would be reading what they type.
    if crate::browser::handoff::active(&state.browser, &state.db, &session).await.is_some() {
        return Err(error(StatusCode::CONFLICT, HANDED_OVER));
    }
    Ok(session)
}

#[derive(Debug, Deserialize)]
pub struct OpenRequest {
    pub url: String,
    #[serde(default)]
    pub viewport: Viewport,
    /// Refuse requests to ad and tracker hosts.
    #[serde(default)]
    pub block_ads: bool,
    /// Start from this saved profile, and save back to it when the session closes.
    pub profile: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct Viewport {
    pub width: Option<u32>,
    pub height: Option<u32>,
}

fn open_error(e: Refused) -> Response {
    match e {
        // The account is at its plan's limit: 402, so a client can tell it from a busy pool.
        Refused::Plan(why) => error(StatusCode::PAYMENT_REQUIRED, why),
        Refused::Open(OpenError::Rejected(why)) => error(StatusCode::BAD_REQUEST, why),
        Refused::Open(OpenError::Busy) => error(StatusCode::SERVICE_UNAVAILABLE, "No browser is free right now. Try again shortly."),
        Refused::Open(OpenError::Failed(e)) => browser_error(e),
    }
}

/// POST /v1/sessions
pub async fn open(State(state): State<Arc<AppState>>, headers: HeaderMap, Json(body): Json<OpenRequest>) -> Response {
    let key = match api_key(&state, &headers).await {
        Ok(k) => k,
        Err(r) => return r,
    };
    let opts = OpenOptions::sized(body.viewport.width, body.viewport.height, body.block_ads).with_profile(body.profile);
    match session::open_within_plan(&state.browser, &state.db, &key, &body.url, opts, session::Via::Api).await {
        Ok((s, page)) => {
            tracing::info!(session = s.id, "session opened");
            let mut body = json!({
                "id": s.id,
                "url": page["url"],
                "title": page["title"],
                "viewport": page["viewport"],
                "profile": s.profile.as_ref().map(|(_, name)| name),
                "idle_timeout_seconds": state.browser.idle.as_secs(),
                "max_seconds": state.browser.max_age.as_secs()
            });
            // Where Playwright, Puppeteer or Stagehand connect to drive this browser themselves.
            if let Some(address) = super::super::direct::address(&state, &s).await {
                body["cdp_url"] = json!(address);
            }
            (StatusCode::CREATED, Json(body)).into_response()
        }
        Err(e) => open_error(e),
    }
}

/// GET /v1/sessions/{id}
pub async fn get(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    let s = match owned(&state, &headers, &id).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let _turn = s.turn.lock().await;
    match page::info(&s).await {
        Ok(mut page) => {
            page["id"] = json!(s.id);
            page["age_seconds"] = json!(s.opened.elapsed().as_secs());
            Json(page).into_response()
        }
        Err(e) => browser_error(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct NavigateRequest {
    pub url: String,
}

/// POST /v1/sessions/{id}/navigate
pub async fn navigate(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>, Json(body): Json<NavigateRequest>) -> Response {
    let s = match owned(&state, &headers, &id).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let url = match net::check_url(&body.url, state.browser.allow_private).await {
        Ok(u) => u,
        Err(why) => return error(StatusCode::BAD_REQUEST, why),
    };
    let _turn = s.turn.lock().await;
    match page::navigate(&s, url.as_str()).await {
        Ok(page) => Json(page).into_response(),
        Err(e) => browser_error(e),
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct LookQuery {
    /// Say where each link goes.
    #[serde(default)]
    pub urls: bool,
    /// Only the lines with a control on them.
    #[serde(default)]
    pub controls: bool,
    /// Words from a heading: the part of the page under it, on screen or not.
    pub section: Option<String>,
    /// Words to find: the lines anywhere on the page that have all of them.
    pub find: Option<String>,
}

/// GET /v1/sessions/{id}/look
pub async fn look(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>, Query(q): Query<LookQuery>) -> Response {
    let s = match owned(&state, &headers, &id).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let _turn = s.turn.lock().await;
    let result = match q.find.as_deref().filter(|f| !f.trim().is_empty()) {
        Some(words) => view::find(&s, words).await,
        None => view::look(&s, &Narrow { urls: q.urls, controls: q.controls, section: q.section }).await,
    };
    match result {
        Ok(v) => Json(v).into_response(),
        Err(e) => browser_error(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct ActRequest {
    /// "click", "hover", "drag", "type", "select", "upload", "press", "scroll" or "tab".
    pub action: String,
    /// The element's id from `look`. Not needed for "press", "scroll" or "tab".
    pub id: Option<i64>,
    /// What to type.
    pub text: Option<String>,
    /// Which key to press: Enter, Tab or Escape.
    pub key: Option<String>,
    /// Which way to scroll: "down" (the default) or "up".
    pub direction: Option<String>,
    /// For "drag": the id of the control to drop it on.
    pub to: Option<i64>,
    /// For "drag": or words shown where to drop it.
    pub to_text: Option<String>,
    /// For "select": the option, as the dropdown shows it.
    pub option: Option<String>,
    /// For "upload": an http or https address of the file.
    pub url: Option<String>,
    /// For "tab": the number of the tab to switch to. Left out, the tabs are listed.
    pub tab: Option<usize>,
}

/// POST /v1/sessions/{id}/act
pub async fn act(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>, Json(body): Json<ActRequest>) -> Response {
    let s = match owned(&state, &headers, &id).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let _turn = s.turn.lock().await;
    let result = match (body.action.as_str(), body.id, body.text.as_deref(), body.key.as_deref()) {
        ("click", Some(el), _, _) => page::click(&s, el).await,
        ("hover", Some(el), _, _) => page::hover(&s, el).await,
        ("drag", Some(el), _, _) => {
            let to = match (body.to, body.to_text.as_deref().filter(|w| !w.trim().is_empty())) {
                (Some(to), _) => page::Onto::Id(to),
                (None, Some(words)) => page::Onto::Words(words),
                (None, None) => return error(StatusCode::BAD_REQUEST, "drag needs where to drop it: the id of a control (to) or words shown there (to_text)"),
            };
            page::drag(&s, el, to).await
        }
        ("type", Some(el), Some(text), _) => page::type_text(&s, el, text).await,
        ("select", Some(el), _, _) => {
            let Some(option) = body.option.as_deref() else { return error(StatusCode::BAD_REQUEST, "select needs the id of a dropdown and the option") };
            page::select(&s, el, option).await
        }
        ("upload", Some(el), _, _) => {
            let Some(raw) = body.url.as_deref() else { return error(StatusCode::BAD_REQUEST, "upload needs the id of a file field and the file's url") };
            match net::check_url(raw, state.browser.allow_private).await {
                Ok(url) => page::upload(&s, el, url.as_str(), state.browser.allow_private).await,
                Err(why) => return error(StatusCode::BAD_REQUEST, why),
            }
        }
        ("press", _, _, Some(key)) => page::press(&s, key).await,
        ("scroll", _, _, _) => view::scroll(&s, body.direction.as_deref() != Some("up")).await,
        ("tab", _, _, _) => match body.tab {
            None => Ok(json!({ "ok": true, "tabs": session::tabs(&s).await })),
            Some(n) => match session::switch_tab(&s, n).await {
                Ok(()) => page::info(&s).await.map(|p| json!({ "ok": true, "url": p["url"], "title": p["title"] })),
                Err(why) => Ok(json!({ "ok": false, "error": why })),
            },
        },
        ("click" | "hover" | "drag" | "select" | "upload", None, _, _) => return error(StatusCode::BAD_REQUEST, format!("{} needs an id from look", body.action)),
        ("type", _, _, _) => return error(StatusCode::BAD_REQUEST, "type needs an id from look and the text to type"),
        ("press", _, _, None) => return error(StatusCode::BAD_REQUEST, "press needs a key: Enter, Tab or Escape"),
        _ => return error(StatusCode::BAD_REQUEST, "action must be click, hover, drag, type, select, upload, press, scroll or tab"),
    };
    match result {
        Ok(v) => Json(v).into_response(),
        Err(e) => browser_error(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    /// "fill" or "create".
    pub action: String,
    /// The username or email. Needed for create; for fill only when the profile has several logins for the site.
    pub username: Option<String>,
    /// Ids from `look`, to say which fields when they are not found.
    pub username_id: Option<i64>,
    pub password_id: Option<i64>,
    /// create only: letters and digits, for a site that rejected the first password.
    #[serde(default)]
    pub simple: bool,
}

/// POST /v1/sessions/{id}/login
pub async fn login(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>, Json(body): Json<LoginRequest>) -> Response {
    let s = match owned(&state, &headers, &id).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let _turn = s.turn.lock().await;
    let request = crate::browser::login::Request { action: &body.action, username: body.username.as_deref(), username_id: body.username_id, password_id: body.password_id, simple: body.simple, site_url: &state.config.site_url };
    match crate::browser::login::login(&state.browser, &state.db, &s, request).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => browser_error(e),
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct ScreenshotQuery {
    /// The whole page from top to bottom, where the default is what is on screen.
    #[serde(default)]
    pub full_page: bool,
}

/// GET /v1/sessions/{id}/screenshot
pub async fn screenshot(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>, Query(q): Query<ScreenshotQuery>) -> Response {
    let s = match owned(&state, &headers, &id).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let _turn = s.turn.lock().await;
    match page::screenshot(&s, q.full_page).await {
        Ok(png) => ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "no-store")], png).into_response(),
        Err(e) => browser_error(e),
    }
}

/// The most markdown one read returns.
const MAX_MARKDOWN: usize = 400_000;

#[derive(Debug, Default, Deserialize)]
pub struct MarkdownQuery {
    pub max_chars: Option<usize>,
}

/// GET /v1/sessions/{id}/markdown
pub async fn markdown(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>, Query(q): Query<MarkdownQuery>) -> Response {
    let s = match owned(&state, &headers, &id).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let _turn = s.turn.lock().await;
    match page::markdown(&s, q.max_chars.unwrap_or(MAX_MARKDOWN).min(MAX_MARKDOWN)).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => browser_error(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct CaptureRequest {
    pub url: String,
    #[serde(default)]
    pub viewport: Viewport,
    /// Return the page as markdown.
    #[serde(default)]
    pub markdown: bool,
    /// Return a PNG screenshot.
    #[serde(default)]
    pub screenshot: bool,
    #[serde(default)]
    pub full_page: bool,
    /// Wait this long after the page loads before capturing. At most 10 seconds.
    #[serde(default)]
    pub delay_ms: u64,
    /// Ads and trackers are blocked unless this is false.
    pub block_ads: Option<bool>,
    pub max_chars: Option<usize>,
    /// Start from this saved profile, and save back to it after the capture.
    pub profile: Option<String>,
}

/// POST /v1/capture
///
/// One call for a page you only want to read or picture: a browser is opened
/// on the URL, the capture is taken, and the browser is destroyed.
pub async fn capture(State(state): State<Arc<AppState>>, headers: HeaderMap, Json(body): Json<CaptureRequest>) -> Response {
    let key = match api_key(&state, &headers).await {
        Ok(k) => k,
        Err(r) => return r,
    };
    if !body.markdown && !body.screenshot {
        return error(StatusCode::BAD_REQUEST, "Ask for markdown, a screenshot, or both");
    }
    let opts = OpenOptions::sized(body.viewport.width, body.viewport.height, body.block_ads.unwrap_or(true)).with_profile(body.profile.clone());
    let (s, page) = match session::open_within_plan(&state.browser, &state.db, &key, &body.url, opts, session::Via::Api).await {
        Ok(ok) => ok,
        Err(e) => return open_error(e),
    };

    let taken = async {
        let _turn = s.turn.lock().await;
        tokio::time::sleep(std::time::Duration::from_millis(body.delay_ms.min(10_000))).await;
        let mut out = json!({ "url": page["url"], "title": page["title"], "status": page["status"], "viewport": page["viewport"] });
        if body.markdown {
            let md = page::markdown(&s, body.max_chars.unwrap_or(MAX_MARKDOWN).min(MAX_MARKDOWN)).await?;
            out["url"] = md["url"].clone();
            out["title"] = md["title"].clone();
            out["markdown"] = md["markdown"].clone();
            out["truncated"] = md["truncated"].clone();
        }
        if body.screenshot {
            let png = page::screenshot(&s, body.full_page).await?;
            out["screenshot"] = json!({ "format": "png", "data": base64::engine::general_purpose::STANDARD.encode(png) });
        }
        anyhow::Ok(out)
    }
    .await;
    session::close(&state.browser, &state.db, &s.id, "captured").await;

    match taken {
        Ok(v) => Json(v).into_response(),
        Err(e) => browser_error(e),
    }
}

/// POST /v1/sessions/{id}/snapshots
pub async fn snapshot(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    let s = match owned(&state, &headers, &id).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let _turn = s.turn.lock().await;
    match snapshot::capture(&s).await {
        Ok(v) => Json::<Value>(v).into_response(),
        Err(e) => browser_error(e),
    }
}

/// DELETE /v1/sessions/{id}
pub async fn close(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    let key = match api_key(&state, &headers).await {
        Ok(k) => k,
        Err(r) => return r,
    };
    if state.browser.sessions.get(&id, &key).await.is_none() {
        return error(StatusCode::NOT_FOUND, "No such session. It may have closed after sitting idle.");
    }
    session::close(&state.browser, &state.db, &id, "closed").await;
    StatusCode::NO_CONTENT.into_response()
}

/// Whose profiles the key on the request reads and writes.
async fn profile_owner(state: &AppState, headers: &HeaderMap) -> Result<String, Response> {
    let key = api_key(state, headers).await?;
    let user = db::api_keys::owner(&state.db, &key).await.map_err(server_error)?;
    Ok(db::profiles::owner_of(user.as_deref(), &key))
}

/// GET /v1/profiles
pub async fn profiles(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let owner = match profile_owner(&state, &headers).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    match db::profiles::list(&state.db, &owner).await {
        Ok(list) => Json(json!({ "profiles": list })).into_response(),
        Err(e) => server_error(e),
    }
}

/// DELETE /v1/profiles/{name}
pub async fn delete_profile(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(name): Path<String>) -> Response {
    let owner = match profile_owner(&state, &headers).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    match db::profiles::delete(&state.db, &owner, &name).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => error(StatusCode::NOT_FOUND, "No such profile"),
        Err(e) => server_error(e),
    }
}

/// GET /v1/logins: the logins this key may sign in with. Never their passwords.
pub async fn logins(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let key = match api_key(&state, &headers).await {
        Ok(k) => k,
        Err(r) => return r,
    };
    let owner = match db::api_keys::owner(&state.db, &key).await {
        Ok(user) => db::profiles::owner_of(user.as_deref(), &key),
        Err(e) => return server_error(e),
    };
    match db::logins::list_for_key(&state.db, &owner, &key).await {
        Ok(list) => Json(json!({ "logins": list })).into_response(),
        Err(e) => server_error(e),
    }
}
