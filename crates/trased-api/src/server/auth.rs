use axum::Json;
use axum::http::{HeaderMap, StatusCode, header::AUTHORIZATION};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use super::server_error;
use super::state::AppState;
use crate::db;

/// The API key behind a request's Bearer credential: an API key itself, or a
/// session token issued for one. `None` when there is no valid credential.
pub async fn key_id(state: &AppState, headers: &HeaderMap) -> anyhow::Result<Option<String>> {
    let Some(bearer) = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).map(str::trim).filter(|t| t.len() <= 128) else {
        return Ok(None);
    };
    if bearer.starts_with(db::api_keys::PREFIX) {
        db::api_keys::find(&state.db, bearer).await
    } else if bearer.starts_with(db::sessions::PREFIX) {
        db::sessions::key_for_token(&state.db, bearer).await
    } else {
        Ok(None)
    }
}

/// The id of the API key on the request, or the response to send instead.
pub async fn api_key(state: &AppState, headers: &HeaderMap) -> Result<String, Response> {
    match key_id(state, headers).await {
        Ok(Some(id)) => Ok(id),
        Ok(None) => Err((StatusCode::UNAUTHORIZED, Json(json!({ "error": "Missing or invalid API key. Send it as: Authorization: Bearer <key>" }))).into_response()),
        Err(e) => Err(server_error(e)),
    }
}
