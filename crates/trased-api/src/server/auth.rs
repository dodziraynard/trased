use axum::Json;
use axum::http::{HeaderMap, StatusCode, header::AUTHORIZATION};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use super::server_error;
use super::state::AppState;
use crate::db;

fn unauthorized() -> Response {
    (StatusCode::UNAUTHORIZED, Json(json!({ "error": "Missing or invalid API key. Send it as: Authorization: Bearer <key>" }))).into_response()
}

/// The id of the API key on the request, or the response to send instead.
pub async fn api_key(state: &AppState, headers: &HeaderMap) -> Result<String, Response> {
    let key = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|k| k.starts_with(db::api_keys::PREFIX) && k.len() <= 128)
        .ok_or_else(unauthorized)?;
    match db::api_keys::find(&state.db, key).await {
        Ok(Some(id)) => Ok(id),
        Ok(None) => Err(unauthorized()),
        Err(e) => Err(server_error(e)),
    }
}
