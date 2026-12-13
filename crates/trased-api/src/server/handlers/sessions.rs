//! Browser sessions. One session is one browser, opened on a URL, that the
//! caller reads and drives until it closes it (or it idles out).

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use super::super::auth::api_key;
use super::super::state::AppState;
use crate::browser::session::{self, OpenError};
use crate::browser::{Session, net, page, snapshot};

fn error(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "error": message.into() }))).into_response()
}

/// A browser fault is the caller's to know about in words, and ours in detail.
fn browser_error(e: anyhow::Error) -> Response {
    tracing::warn!(error = format!("{e:#}"), "browser call failed");
    error(StatusCode::BAD_GATEWAY, format!("The browser could not do that: {e}"))
}

/// The caller's session, with its turn taken and its idle clock reset.
async fn owned(state: &AppState, headers: &HeaderMap, id: &str) -> Result<Arc<Session>, Response> {
    let key = api_key(state, headers).await?;
    let Some(session) = state.browser.sessions.get(id, &key).await else {
        return Err(error(StatusCode::NOT_FOUND, "No such session. It may have closed after sitting idle."));
    };
    session.touch().await;
    Ok(session)
}

#[derive(Debug, Deserialize)]
pub struct OpenRequest {
    pub url: String,
}

/// POST /v1/sessions
pub async fn open(State(state): State<Arc<AppState>>, headers: HeaderMap, Json(body): Json<OpenRequest>) -> Response {
    let key = match api_key(&state, &headers).await {
        Ok(k) => k,
        Err(r) => return r,
    };
    match session::open(&state.browser, &state.db, &key, &body.url).await {
        Ok((s, page)) => {
            tracing::info!(session = s.id, "session opened");
            let body = json!({
                "id": s.id,
                "url": page["url"],
                "title": page["title"],
                "viewport": page["viewport"],
                "idle_timeout_seconds": state.browser.idle.as_secs(),
                "max_seconds": state.browser.max_age.as_secs()
            });
            (StatusCode::CREATED, Json(body)).into_response()
        }
        Err(OpenError::Rejected(why)) => error(StatusCode::BAD_REQUEST, why),
        Err(OpenError::Busy) => error(StatusCode::SERVICE_UNAVAILABLE, "No browser is free right now. Try again shortly."),
        Err(OpenError::Failed(e)) => browser_error(e),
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

/// GET /v1/sessions/{id}/look
pub async fn look(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    let s = match owned(&state, &headers, &id).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let _turn = s.turn.lock().await;
    match page::look(&s).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => browser_error(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct ActRequest {
    /// "click", "type" or "press".
    pub action: String,
    /// The element's id from `look`. Not needed for "press".
    pub id: Option<i64>,
    /// What to type.
    pub text: Option<String>,
    /// Which key to press: Enter, Tab or Escape.
    pub key: Option<String>,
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
        ("type", Some(el), Some(text), _) => page::type_text(&s, el, text).await,
        ("press", _, _, Some(key)) => page::press(&s, key).await,
        ("click", None, _, _) => return error(StatusCode::BAD_REQUEST, "click needs an id from look"),
        ("type", _, _, _) => return error(StatusCode::BAD_REQUEST, "type needs an id from look and the text to type"),
        ("press", _, _, None) => return error(StatusCode::BAD_REQUEST, "press needs a key: Enter, Tab or Escape"),
        _ => return error(StatusCode::BAD_REQUEST, "action must be click, type or press"),
    };
    match result {
        Ok(v) => Json(v).into_response(),
        Err(e) => browser_error(e),
    }
}

/// GET /v1/sessions/{id}/screenshot
pub async fn screenshot(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    let s = match owned(&state, &headers, &id).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let _turn = s.turn.lock().await;
    match page::screenshot(&s).await {
        Ok(png) => ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "no-store")], png).into_response(),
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
