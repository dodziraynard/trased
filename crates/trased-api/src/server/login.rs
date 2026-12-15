//! Signing in: with Google, or with a one-time link sent by email. Either way
//! the browser ends up on the site holding a session token, or, when the sign-in
//! was started on a connector's page, on that connector's approval page.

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

/// Google sign-ins in flight, by the state value sent with them. Each remembers when it
/// started and, when it was started on a connector's page, that connector's request id.
pub type GoogleStates = tokio::sync::Mutex<std::collections::HashMap<String, (Instant, Option<String>)>>;

/// Spends a state value Google sent back. None when it was never issued, was used, or is too old.
/// Some holds the connector request the sign-in was started for, if there was one.
fn spend(states: &mut std::collections::HashMap<String, (Instant, Option<String>)>, value: &str) -> Option<Option<String>> {
    states.remove(value).filter(|(made, _)| made.elapsed() < STATE_TTL).map(|(_, connect)| connect)
}

/// Where a sign-in that went wrong is sent: the site's sign-in page, or back to the
/// connector's page it was started on, which can show the reason and offer the other ways in.
fn failure_address(site: &str, api: &str, connect: Option<&str>, why: &str) -> String {
    match connect {
        Some(request) => format!("{api}/oauth/connect/retry?request={request}&problem={why}"),
        None => format!("{site}/login?error={why}"),
    }
}

/// Ends a sign-in. On the site that is a session; for a connector it is that connector's
/// approval page, which only this browser is given the address of.
async fn finished(state: &AppState, user_id: &str, connect_hash: Option<&str>) -> Response {
    let Some(request) = connect_hash else { return signed_in(state, user_id).await };
    match db::connect::signed_in(&state.db, request, user_id).await {
        Ok(Some(grant)) => Redirect::to(&format!("{}/oauth/approve?grant={grant}", api(state))).into_response(),
        Ok(None) => Redirect::to(&format!("{}/oauth/connect/expired", api(state))).into_response(),
        Err(e) => server_error(e),
    }
}

/// GET /api/auth/providers
pub async fn providers(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(json!({ "google": state.config.google.is_some(), "email": true }))
}

// ---- Google

/// GET /api/auth/google
pub async fn google_start(State(state): State<Arc<AppState>>) -> Response {
    google_redirect(&state, None).await
}

/// Sends the browser to Google. `connect` is a connector's request id when the sign-in
/// was started on its page: the one callback address serves both, told apart by what is
/// remembered here against the state value.
pub(crate) async fn google_redirect(state: &AppState, connect: Option<String>) -> Response {
    let Some(google) = &state.config.google else {
        return (StatusCode::SERVICE_UNAVAILABLE, "Google sign-in is not set up").into_response();
    };
    let nonce = db::generate_id() + &db::generate_id();
    let mut states = state.oauth_states.lock().await;
    states.retain(|_, (made, _)| made.elapsed() < STATE_TTL);
    states.insert(nonce.clone(), (Instant::now(), connect));
    drop(states);

    let mut url = url::Url::parse("https://accounts.google.com/o/oauth2/v2/auth").expect("a fixed URL");
    url.query_pairs_mut()
        .append_pair("client_id", &google.client_id)
        .append_pair("redirect_uri", &format!("{}/api/auth/google/callback", api(state)))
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
        Some(s) => spend(&mut *state.oauth_states.lock().await, s),
        None => None,
    };
    // A state value nobody issued says nothing about where the sign-in began: the site answers.
    let Some(connect) = known else { return failed(&state, "google") };
    let connect = connect.as_deref();
    let failed = |state: &AppState, why: &str| Redirect::to(&failure_address(site(state), api(state), connect, why)).into_response();
    let Some(code) = q.code else { return failed(&state, "google") };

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
            tracing::info!(user = user.id, is_new, connector = connect.is_some(), "signed in with Google");
            finished(&state, &user.id, connect.map(db::api_keys::hash).as_deref()).await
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

pub(crate) const BAD_EMAIL: &str = "Enter a valid email address";
pub(crate) const DISPOSABLE_EMAIL: &str = "Use a permanent email address. Temporary mailboxes can't be used to sign in.";

/// Sends a sign-in link to `email`, tidied. Err holds what to tell the person when the
/// address can't be used. `connect` is the hash of a connector's request id when the link
/// is to finish that connection.
pub(crate) async fn send_link(state: &AppState, email: &str, connect: Option<&str>) -> anyhow::Result<Result<String, &'static str>> {
    let email = email.trim().to_lowercase();
    if !valid_email(&email) {
        return Ok(Err(BAD_EMAIL));
    }
    if super::disposable::is_disposable(&email) {
        tracing::info!(domain = email.rsplit_once('@').map(|(_, d)| d).unwrap_or(""), "sign-up refused: disposable email domain");
        return Ok(Err(DISPOSABLE_EMAIL));
    }
    let token = db::generate_id() + &db::generate_id() + &db::generate_id();
    if db::users::store_login_link(&state.db, &email, &token, connect).await? {
        let link = format!("{}/api/auth/email/verify?token={token}", api(state));
        match state.config.resend_api_key.clone() {
            Some(key) => {
                let from = state.config.resend_from_email.clone();
                let html = LOGIN_EMAIL.replace("{{link}}", &link);
                let to = email.clone();
                tokio::spawn(async move {
                    if let Err(e) = send_email(&key, &from, &to, "Sign in to Trased", &html).await {
                        tracing::error!(error = format!("{e:#}"), "sign-in email failed");
                    }
                });
            }
            // No email provider (local development): the link goes to the log.
            None => tracing::info!(link, "sign-in link (email is not configured)"),
        }
    } // otherwise one was sent a moment ago
    Ok(Ok(email))
}

/// POST /api/auth/email/request-link
///
/// Always answers the same way, so it can't be used to learn who has an account.
pub async fn email_start(State(state): State<Arc<AppState>>, Json(body): Json<EmailRequest>) -> Response {
    match send_link(&state, &body.email, None).await {
        Ok(Ok(_)) => Json(json!({ "success": true })).into_response(),
        Ok(Err(why)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": why }))).into_response(),
        Err(e) => server_error(e),
    }
}

#[derive(Deserialize)]
pub struct VerifyQuery {
    token: String,
}

/// GET /api/auth/email/verify
pub async fn email_verify(State(state): State<Arc<AppState>>, Query(q): Query<VerifyQuery>) -> Response {
    let (email, connect) = match db::users::redeem_login_link(&state.db, &q.token).await {
        Ok(Some(link)) => link,
        Ok(None) => return failed(&state, "link"),
        Err(e) => return server_error(e),
    };
    match db::users::find_or_create(&state.db, &email, "", None).await {
        Ok((user, is_new)) => {
            tracing::info!(user = user.id, is_new, connector = connect.is_some(), "signed in by email link");
            finished(&state, &user.id, connect.as_deref()).await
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
    use super::*;

    #[test]
    fn a_google_state_value_works_once_and_carries_where_the_sign_in_began() {
        let mut states = std::collections::HashMap::new();
        states.insert("site".to_string(), (Instant::now(), None));
        states.insert("connector".to_string(), (Instant::now(), Some("req1".to_string())));
        assert_eq!(spend(&mut states, "never-issued"), None);
        assert_eq!(spend(&mut states, "site"), Some(None));
        assert_eq!(spend(&mut states, "connector"), Some(Some("req1".to_string())));
        assert_eq!(spend(&mut states, "connector"), None, "a second use is refused");
    }

    #[test]
    fn a_google_state_value_that_is_too_old_is_refused() {
        let Some(long_ago) = Instant::now().checked_sub(STATE_TTL + Duration::from_secs(1)) else { return };
        let mut states = std::collections::HashMap::new();
        states.insert("old".to_string(), (long_ago, Some("req1".to_string())));
        assert_eq!(spend(&mut states, "old"), None);
    }

    #[test]
    fn a_failed_sign_in_goes_back_to_where_it_began() {
        let (site, api) = ("https://site.test", "https://api.test");
        let from_site = failure_address(site, api, None, "unverified");
        let from_connector = failure_address(site, api, Some("req1"), "disposable");
        assert!(from_site.starts_with(site) && from_site.contains("unverified"));
        assert!(from_connector.starts_with(api) && from_connector.contains("req1") && from_connector.contains("disposable"));
    }

    #[test]
    fn email_shapes() {
        assert!(valid_email("dana@acme.test"));
        for bad in ["", "dana", "@acme.test", "dana@acme", "dana @acme.test", "dana@.test"] {
            assert!(!valid_email(bad), "{bad}");
        }
    }
}
