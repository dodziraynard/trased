use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;

use super::super::resend::send_email;
use super::super::server_error;
use super::super::state::AppState;
use crate::db;

const CONFIRMATION: &str = include_str!("../../../assets/emails/waitlist.html");
const SUBJECT: &str = "You're on the Trased waitlist";
const MAX_EMAIL_LEN: usize = 254;
const MAX_SOURCE_LEN: usize = 64;

#[derive(Debug, Deserialize)]
pub struct JoinRequest {
    pub email: String,
    /// Where the form was, e.g. "hero" or "footer".
    pub source: Option<String>,
}

/// Public endpoint: nothing here is trusted for length or shape.
pub(crate) fn valid_email(email: &str) -> bool {
    if email.len() > MAX_EMAIL_LEN || email.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    match email.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && !domain.contains('@')
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
        }
        None => false,
    }
}

/// Public: join the waitlist. Stores the address once and sends one
/// confirmation. A repeat is answered as if it landed, so the form can't be
/// used to find out who has signed up.
pub async fn join(State(state): State<Arc<AppState>>, Json(body): Json<JoinRequest>) -> Response {
    let email = body.email.trim().to_string();
    if !valid_email(&email) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Enter a valid email address" }))).into_response();
    }
    let source: Option<String> = body
        .source
        .map(|s| s.trim().chars().take(MAX_SOURCE_LEN).collect::<String>())
        .filter(|s| !s.is_empty());

    let new = match db::waitlist::join(&state.db, &email, source.as_deref()).await {
        Ok(new) => new,
        Err(e) => return server_error(e),
    };

    if new {
        tracing::info!(source = source.as_deref().unwrap_or("-"), "waitlist signup");
        if let Some(key) = state.config.resend_api_key.clone() {
            let from = state.config.resend_from_email.clone();
            let html = CONFIRMATION.replace("{{site}}", &state.config.site_url);
            // The signup is already saved; a failed email must not fail the request.
            tokio::spawn(async move {
                if let Err(e) = send_email(&key, &from, &email, SUBJECT, &html).await {
                    tracing::warn!(error = format!("{e:#}"), "waitlist confirmation not sent");
                }
            });
        }
    }

    Json(json!({ "success": true })).into_response()
}

#[cfg(test)]
mod tests {
    use super::valid_email;

    #[test]
    fn accepts_ordinary_addresses() {
        assert!(valid_email("dana@acme.test"));
        assert!(valid_email("first.last+tag@sub.example.co"));
    }

    #[test]
    fn rejects_malformed_addresses() {
        for bad in ["dana", "dana@acme", "da na@acme.test", "@acme.test", "a@b@c.test", "a@.test", "a@test."] {
            assert!(!valid_email(bad), "{bad}");
        }
        assert!(!valid_email(&format!("{}@acme.test", "a".repeat(260))));
    }
}
