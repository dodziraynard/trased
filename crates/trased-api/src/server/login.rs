//! Signing in: with Google, or with a one-time link sent by email. Either way
//! the browser ends up on the site holding a session token.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use super::resend::send_email;
use super::server_error;
use super::state::AppState;
use crate::db;

const STATE_TTL: Duration = Duration::from_secs(600);
const LOGIN_EMAIL: &str = include_str!("../../assets/emails/login.html");

fn site(state: &AppState) -> &str {
    state.config.site_url.trim_end_matches('/')
}

fn api(state: &AppState) -> &str {
    state.config.public_url.trim_end_matches('/')
}

/// Sends the browser back to the site, signed in. The token rides in the URL
/// fragment, which browsers keep out of requests, logs and referrers.
async fn signed_in(state: &AppState, user_id: &str) -> Response {
    match db::sessions::issue_for_user(&state.db, user_id).await {
        Ok(token) => Redirect::to(&format!("{}/auth/done#token={token}", site(state))).into_response(),
        Err(e) => server_error(e),
    }
}

fn failed(state: &AppState, why: &str) -> Response {
    Redirect::to(&format!("{}/login?error={why}", site(state))).into_response()
}

/// GET /api/auth/providers
pub async fn providers(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(json!({ "google": state.config.google.is_some(), "email": true }))
}

// ---- Google

/// GET /api/auth/google
pub async fn google_start(State(state): State<Arc<AppState>>) -> Response {
    let Some(google) = &state.config.google else {
        return (StatusCode::SERVICE_UNAVAILABLE, "Google sign-in is not set up").into_response();
    };
    let nonce = db::generate_id() + &db::generate_id();
    let mut states = state.oauth_states.lock().await;
    states.retain(|_, made| made.elapsed() < STATE_TTL);
    states.insert(nonce.clone(), Instant::now());
    drop(states);

    let mut url = url::Url::parse("https://accounts.google.com/o/oauth2/v2/auth").expect("a fixed URL");
    url.query_pairs_mut()
        .append_pair("client_id", &google.client_id)
        .append_pair("redirect_uri", &format!("{}/api/auth/google/callback", api(&state)))
        .append_pair("response_type", "code")
        .append_pair("scope", "openid email profile")
        .append_pair("state", &nonce)
        .append_pair("prompt", "select_account");
    Redirect::to(url.as_str()).into_response()
}

#[derive(Deserialize)]
pub struct GoogleCallback {
    code: Option<String>,
    state: Option<String>,
}

/// GET /api/auth/google/callback
pub async fn google_callback(State(state): State<Arc<AppState>>, Query(q): Query<GoogleCallback>) -> Response {
    let Some(google) = &state.config.google else { return failed(&state, "google") };
    let known = match q.state.as_deref() {
        Some(s) => state.oauth_states.lock().await.remove(s).is_some_and(|made| made.elapsed() < STATE_TTL),
        None => false,
    };
    let (true, Some(code)) = (known, q.code) else { return failed(&state, "google") };

    let http = reqwest::Client::new();
    let token: Value = match http
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("code", code.as_str()),
            ("client_id", google.client_id.as_str()),
            ("client_secret", google.client_secret.as_str()),
            ("redirect_uri", format!("{}/api/auth/google/callback", api(&state)).as_str()),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await
    {
        Ok(r) => r.json().await.unwrap_or(Value::Null),
        Err(e) => {
            tracing::warn!(error = %e, "Google token exchange failed");
            return failed(&state, "google");
        }
    };
    let Some(access) = token["access_token"].as_str() else {
        tracing::warn!("Google returned no access token");
        return failed(&state, "google");
    };
    let info: Value = match http.get("https://openidconnect.googleapis.com/v1/userinfo").bearer_auth(access).send().await {
        Ok(r) => r.json().await.unwrap_or(Value::Null),
        Err(_) => return failed(&state, "google"),
    };
    let (Some(sub), Some(email)) = (info["sub"].as_str(), info["email"].as_str()) else { return failed(&state, "google") };
    if info["email_verified"].as_bool() != Some(true) {
        return failed(&state, "unverified");
    }
    if super::disposable::is_disposable(email) {
        return failed(&state, "disposable");
    }
    match db::users::find_or_create(&state.db, email, info["name"].as_str().unwrap_or(""), Some(sub)).await {
        Ok((user, is_new)) => {
            tracing::info!(user = user.id, is_new, "signed in with Google");
            signed_in(&state, &user.id).await
        }
        Err(e) => server_error(e),
    }
}

// ---- email link

#[derive(Deserialize)]
pub struct EmailRequest {
    email: String,
}

fn valid_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else { return false };
    !local.is_empty() && email.len() <= 254 && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.') && !email.chars().any(char::is_whitespace)
}

/// POST /api/auth/email/request-link
///
/// Always answers the same way, so it can't be used to learn who has an account.
pub async fn email_start(State(state): State<Arc<AppState>>, Json(body): Json<EmailRequest>) -> Response {
    let email = body.email.trim().to_lowercase();
    if !valid_email(&email) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Enter a valid email address" }))).into_response();
    }
    if super::disposable::is_disposable(&email) {
        tracing::info!(domain = email.rsplit_once('@').map(|(_, d)| d).unwrap_or(""), "sign-up refused: disposable email domain");
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Use a permanent email address. Temporary mailboxes can't be used to sign in." }))).into_response();
    }
    let token = db::generate_id() + &db::generate_id() + &db::generate_id();
    match db::users::store_login_link(&state.db, &email, &token).await {
        Ok(true) => {
            let link = format!("{}/api/auth/email/verify?token={token}", api(&state));
            match state.config.resend_api_key.clone() {
                Some(key) => {
                    let from = state.config.resend_from_email.clone();
                    let html = LOGIN_EMAIL.replace("{{link}}", &link);
                    tokio::spawn(async move {
                        if let Err(e) = send_email(&key, &from, &email, "Sign in to Trased", &html).await {
                            tracing::error!(error = format!("{e:#}"), "sign-in email failed");
                        }
                    });
                }
                // No email provider (local development): the link goes to the log.
                None => tracing::info!(link, "sign-in link (email is not configured)"),
            }
        }
        Ok(false) => {} // one was sent a moment ago
        Err(e) => return server_error(e),
    }
    Json(json!({ "success": true })).into_response()
}

#[derive(Deserialize)]
pub struct VerifyQuery {
    token: String,
}

/// GET /api/auth/email/verify
pub async fn email_verify(State(state): State<Arc<AppState>>, Query(q): Query<VerifyQuery>) -> Response {
    let email = match db::users::redeem_login_link(&state.db, &q.token).await {
        Ok(Some(email)) => email,
        Ok(None) => return failed(&state, "link"),
        Err(e) => return server_error(e),
    };
    match db::users::find_or_create(&state.db, &email, "", None).await {
        Ok((user, is_new)) => {
            tracing::info!(user = user.id, is_new, "signed in by email link");
            signed_in(&state, &user.id).await
        }
        Err(e) => server_error(e),
    }
}

/// POST /api/auth/logout
pub async fn logout(State(state): State<Arc<AppState>>, headers: HeaderMap) -> StatusCode {
    if let Some(token) = super::account::bearer(&headers) {
        let _ = db::sessions::end(&state.db, token).await;
    }
    StatusCode::NO_CONTENT
}

#[cfg(test)]
mod tests {
    use super::valid_email;

    #[test]
    fn email_shapes() {
        assert!(valid_email("dana@acme.test"));
        for bad in ["", "dana", "@acme.test", "dana@acme", "dana @acme.test", "dana@.test"] {
            assert!(!valid_email(bad), "{bad}");
        }
    }
}
