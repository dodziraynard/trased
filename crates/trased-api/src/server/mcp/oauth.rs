//! OAuth 2.1 for MCP clients (discovery, dynamic registration, PKCE).
//!
//! The person connecting a client signs in on the authorize page, in their own
//! browser, with Google or an emailed link (the site's own sign-in), and allows
//! the client. It is given a key of its own on their account. Pasting an API key
//! is the other way in. Either way the client gets a session token that stands
//! for the key and never sees the key. The token works until the key is revoked.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::{Query, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, REFERRER_POLICY, WWW_AUTHENTICATE, X_FRAME_OPTIONS};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Form, Json};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use crate::db;
use crate::server::server_error;
use crate::server::state::AppState;

const CODE_TTL: Duration = Duration::from_secs(120);

pub struct AuthCode {
    client_id: String,
    api_key_id: String,
    redirect_uri: String,
    code_challenge: String,
    created: Instant,
}

pub type Codes = Mutex<HashMap<String, AuthCode>>;

fn base(state: &AppState) -> String {
    state.config.public_url.trim_end_matches('/').to_string()
}

// ---- discovery (RFC 9728 / RFC 8414)

pub async fn protected_resource(State(state): State<Arc<AppState>>) -> Json<Value> {
    let base = base(&state);
    Json(json!({ "resource": format!("{base}/mcp"), "authorization_servers": [base] }))
}

pub async fn authorization_server(State(state): State<Arc<AppState>>) -> Json<Value> {
    let base = base(&state);
    Json(json!({
        "issuer": base,
        "authorization_endpoint": format!("{base}/oauth/authorize"),
        "token_endpoint": format!("{base}/oauth/token"),
        "registration_endpoint": format!("{base}/oauth/register"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
    }))
}

// ---- dynamic client registration (RFC 7591)

#[derive(Deserialize)]
pub struct RegisterRequest {
    #[serde(default)]
    redirect_uris: Vec<String>,
    client_name: Option<String>,
}

/// A client may be sent back to an https address, or to this machine.
fn redirect_allowed(uri: &str) -> bool {
    let Ok(url) = url::Url::parse(uri) else { return false };
    match url.scheme() {
        "https" => true,
        "http" => matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")),
        // Desktop apps register their own scheme (cursor://, vscode://).
        scheme => !matches!(scheme, "javascript" | "data" | "file" | "vbscript"),
    }
}

pub async fn register(State(state): State<Arc<AppState>>, Json(body): Json<RegisterRequest>) -> Response {
    if body.redirect_uris.is_empty() || body.redirect_uris.len() > 10 || !body.redirect_uris.iter().all(|u| u.len() <= 500 && redirect_allowed(u)) {
        let body = json!({ "error": "invalid_client_metadata", "error_description": "redirect_uris must be 1 to 10 https or localhost addresses" });
        return (StatusCode::BAD_REQUEST, Json(body)).into_response();
    }
    let name = body.client_name.as_deref().map(|n| n.chars().take(80).collect::<String>());
    match db::oauth::register_client(&state.db, name.as_deref(), &body.redirect_uris).await {
        Ok(client_id) => (
            StatusCode::CREATED,
            Json(json!({
                "client_id": client_id,
                "redirect_uris": body.redirect_uris,
                "token_endpoint_auth_method": "none",
                "grant_types": ["authorization_code"],
                "response_types": ["code"],
                "client_name": name,
            })),
        )
            .into_response(),
        Err(e) => server_error(e),
    }
}

// ---- authorize: the page where the person signs in, or pastes an API key

#[derive(Deserialize)]
pub struct AuthorizeParams {
    #[serde(default)]
    response_type: String,
    client_id: String,
    redirect_uri: String,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    state: Option<String>,
    /// Only on the key form's submit.
    api_key: Option<String>,
    /// The id of the request the page was shown for, so a retry stays on it.
    request: Option<String>,
}

impl AuthorizeParams {
    /// What a kept request asked for, as it was checked when it arrived. It is checked again from this.
    fn of(pending: &db::connect::Pending) -> Self {
        AuthorizeParams {
            response_type: "code".into(),
            client_id: pending.client_id.clone(),
            redirect_uri: pending.redirect_uri.clone(),
            code_challenge: Some(pending.code_challenge.clone()),
            code_challenge_method: Some("S256".into()),
            state: pending.state.clone(),
            api_key: None,
            request: None,
        }
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn client_redirect(redirect_uri: &str, params: &[(&str, &str)]) -> Response {
    let mut url = match url::Url::parse(redirect_uri) {
        Ok(u) => u,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid redirect_uri").into_response(),
    };
    url.query_pairs_mut().extend_pairs(params);
    Redirect::to(url.as_str()).into_response()
}

const STYLE: &str = include_str!("../../../assets/pages/connect.css");

/// One of the connect pages, with the headers they all carry: never framed, never kept,
/// nothing loaded from elsewhere, and its address never passed on to the next site.
fn shown(status: StatusCode, html: String) -> Response {
    let mut res = (status, Html(html.replace("{{style}}", STYLE))).into_response();
    let h = res.headers_mut();
    h.insert(X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; form-action *; frame-ancestors 'none'"));
    res
}

fn host_of(redirect_uri: &str) -> String {
    url::Url::parse(redirect_uri).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default()
}

/// Which way in the page opens on.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    SignIn,
    Key,
}

/// The page with the ways to connect: Google, an emailed link, or an API key.
fn page(state: &AppState, p: &AuthorizeParams, client_name: &str, request: &str, way: Way, problem: Option<&str>) -> Response {
    let hidden = [
        ("response_type", p.response_type.as_str()),
        ("client_id", p.client_id.as_str()),
        ("redirect_uri", p.redirect_uri.as_str()),
        ("code_challenge", p.code_challenge.as_deref().unwrap_or_default()),
        ("code_challenge_method", p.code_challenge_method.as_deref().unwrap_or_default()),
        ("state", p.state.as_deref().unwrap_or_default()),
        ("request", request),
    ]
    .iter()
    .map(|(k, v)| format!(r#"<input type="hidden" name="{k}" value="{}">"#, escape(v)))
    .collect::<String>();
    let problem = problem.map(|m| format!(r#"<p class="bad" role="alert">{}</p>"#, escape(m))).unwrap_or_default();
    let with_google = state.config.google.is_some();
    let google = if with_google {
        format!(r#"<a class="btn" href="/oauth/connect/google?request={}">Continue with Google</a><div class="or">or</div>"#, escape(request))
    } else {
        String::new()
    };
    let html = include_str!("../../../assets/pages/connect.html")
        .replace("{{client}}", &escape(client_name))
        .replace("{{host}}", &escape(&host_of(&p.redirect_uri)))
        .replace("{{hidden}}", &hidden)
        .replace("{{request}}", &escape(request))
        .replace("{{google}}", &google)
        .replace("{{email_class}}", if with_google { r#" class="quiet""# } else { "" })
        .replace("{{key_open}}", if way == Way::Key { " open" } else { "" })
        .replace("{{problem}}", &problem);
    shown(StatusCode::OK, html)
}

fn expired(status: StatusCode) -> Response {
    shown(status, include_str!("../../../assets/pages/connect-expired.html").to_string())
}

/// The registered client behind a request, once its redirect address is
/// confirmed to be one it registered. Until then nothing is sent to that address.
async fn checked_client(state: &AppState, p: &AuthorizeParams) -> Result<db::oauth::Client, Response> {
    let client = match db::oauth::client(&state.db, &p.client_id).await {
        Ok(Some(c)) => c,
        Ok(None) => return Err((StatusCode::BAD_REQUEST, "Unknown client. Remove the connection and add it again.").into_response()),
        Err(e) => return Err(server_error(e)),
    };
    if !client.redirect_uris.contains(&p.redirect_uri) {
        return Err((StatusCode::BAD_REQUEST, "redirect_uri is not registered for this client").into_response());
    }
    let state_param: Vec<(&str, &str)> = p.state.as_deref().map(|s| ("state", s)).into_iter().collect();
    if p.response_type != "code" {
        return Err(client_redirect(&p.redirect_uri, &[&[("error", "unsupported_response_type")][..], &state_param].concat()));
    }
    if p.code_challenge.as_deref().is_none_or(str::is_empty) || p.code_challenge_method.as_deref() != Some("S256") {
        return Err(client_redirect(&p.redirect_uri, &[&[("error", "invalid_request")][..], &state_param].concat()));
    }
    Ok(client)
}

fn shown_name(client: &db::oauth::Client) -> &str {
    client.name.as_deref().filter(|n| !n.trim().is_empty()).unwrap_or("This app")
}

/// What the key made for a connector is called on the dashboard.
fn key_name(client: &db::oauth::Client) -> String {
    match client.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(name) => format!("{} connector", name.chars().take(60).collect::<String>()),
        None => "Connector".to_string(),
    }
}

/// Keeps what the client asked for and returns the id the page carries for it.
async fn keep(state: &AppState, p: &AuthorizeParams) -> Result<String, Response> {
    db::connect::start(&state.db, &p.client_id, &p.redirect_uri, p.state.as_deref(), p.code_challenge.as_deref().unwrap_or_default()).await.map_err(server_error)
}

/// A kept request nobody has signed in for yet, with its client checked again.
async fn waiting(state: &AppState, request: &str) -> Result<(AuthorizeParams, db::oauth::Client), Response> {
    let pending = match db::connect::waiting(&state.db, &db::api_keys::hash(request)).await {
        Ok(Some(p)) => p,
        Ok(None) => return Err(expired(StatusCode::BAD_REQUEST)),
        Err(e) => return Err(server_error(e)),
    };
    let p = AuthorizeParams::of(&pending);
    let client = checked_client(state, &p).await?;
    Ok((p, client))
}

pub async fn authorize_page(State(state): State<Arc<AppState>>, Query(p): Query<AuthorizeParams>) -> Response {
    let client = match checked_client(&state, &p).await {
        Ok(c) => c,
        Err(res) => return res,
    };
    match keep(&state, &p).await {
        Ok(request) => page(&state, &p, shown_name(&client), &request, Way::SignIn, None),
        Err(res) => res,
    }
}

/// Hands the client its one-time code: the last step, whichever way the person connected.
async fn connected(state: &AppState, client: &db::oauth::Client, api_key_id: String, p: &AuthorizeParams) -> Response {
    let code = db::generate_id() + &db::generate_id();
    let mut codes = state.codes.lock().await;
    codes.retain(|_, c| c.created.elapsed() < CODE_TTL);
    codes.insert(
        code.clone(),
        AuthCode {
            client_id: client.id.clone(),
            api_key_id,
            redirect_uri: p.redirect_uri.clone(),
            code_challenge: p.code_challenge.clone().unwrap_or_default(),
            created: Instant::now(),
        },
    );
    drop(codes);
    tracing::info!(client = shown_name(client), "MCP client connected");
    let mut params = vec![("code", code.as_str())];
    if let Some(s) = p.state.as_deref() {
        params.push(("state", s));
    }
    client_redirect(&p.redirect_uri, &params)
}

pub async fn authorize_submit(State(state): State<Arc<AppState>>, Form(p): Form<AuthorizeParams>) -> Response {
    let client = match checked_client(&state, &p).await {
        Ok(c) => c,
        Err(res) => return res,
    };
    let key = p.api_key.as_deref().unwrap_or_default().trim();
    let key_id = if key.starts_with(db::api_keys::PREFIX) && key.len() <= 128 {
        match db::api_keys::find(&state.db, key).await {
            Ok(found) => found,
            Err(e) => return server_error(e),
        }
    } else {
        None
    };
    let Some(api_key_id) = key_id else {
        // The page comes back on the request it was shown for when that is still waiting.
        let same = match p.request.as_deref() {
            Some(r) => db::connect::waiting(&state.db, &db::api_keys::hash(r)).await.ok().flatten().map(|_| r.to_string()),
            None => None,
        };
        let request = match same {
            Some(r) => r,
            None => match keep(&state, &p).await {
                Ok(r) => r,
                Err(res) => return res,
            },
        };
        return page(&state, &p, shown_name(&client), &request, Way::Key, Some("That key isn't valid. Check it and try again."));
    };
    connected(&state, &client, api_key_id, &p).await
}

// ---- signing in on the authorize page

#[derive(Deserialize)]
pub struct RequestQuery {
    request: String,
    problem: Option<String>,
}

/// GET /oauth/connect/google
pub async fn connect_google(State(state): State<Arc<AppState>>, Query(q): Query<RequestQuery>) -> Response {
    match waiting(&state, &q.request).await {
        Ok(_) => crate::server::login::google_redirect(&state, Some(q.request)).await,
        Err(res) => res,
    }
}

#[derive(Deserialize)]
pub struct EmailForm {
    request: String,
    email: String,
}

/// POST /oauth/connect/email
pub async fn connect_email(State(state): State<Arc<AppState>>, Form(f): Form<EmailForm>) -> Response {
    let (p, client) = match waiting(&state, &f.request).await {
        Ok(found) => found,
        Err(res) => return res,
    };
    match crate::server::login::send_link(&state, &f.email, Some(&db::api_keys::hash(&f.request))).await {
        Ok(Ok(email)) => {
            let html = include_str!("../../../assets/pages/connect-sent.html").replace("{{client}}", &escape(shown_name(&client))).replace("{{email}}", &escape(&email));
            shown(StatusCode::OK, html)
        }
        Ok(Err(why)) => page(&state, &p, shown_name(&client), &f.request, Way::SignIn, Some(why)),
        Err(e) => server_error(e),
    }
}

/// GET /oauth/connect/retry: the page again, after a sign-in that did not finish.
pub async fn connect_retry(State(state): State<Arc<AppState>>, Query(q): Query<RequestQuery>) -> Response {
    let (p, client) = match waiting(&state, &q.request).await {
        Ok(found) => found,
        Err(res) => return res,
    };
    let problem = match q.problem.as_deref() {
        Some("disposable") => crate::server::login::DISPOSABLE_EMAIL,
        Some("unverified") => "Google hasn't verified that account's email address. Use another account, or an email link.",
        _ => "Google sign-in didn't finish. Try again, or use an email link.",
    };
    page(&state, &p, shown_name(&client), &q.request, Way::SignIn, Some(problem))
}

/// GET /oauth/connect/expired
pub async fn connect_expired() -> Response {
    expired(StatusCode::OK)
}

// ---- approval: the signed-in person allows the client, or doesn't

#[derive(Deserialize)]
pub struct GrantQuery {
    grant: String,
}

/// GET /oauth/approve
pub async fn approve_page(State(state): State<Arc<AppState>>, Query(q): Query<GrantQuery>) -> Response {
    let pending = match db::connect::to_approve(&state.db, &q.grant).await {
        Ok(Some(p)) => p,
        Ok(None) => return expired(StatusCode::BAD_REQUEST),
        Err(e) => return server_error(e),
    };
    let p = AuthorizeParams::of(&pending);
    let client = match checked_client(&state, &p).await {
        Ok(c) => c,
        Err(res) => return res,
    };
    let user = match db::users::get(&state.db, pending.user_id.as_deref().unwrap_or_default()).await {
        Ok(Some(u)) => u,
        Ok(None) => return expired(StatusCode::BAD_REQUEST),
        Err(e) => return server_error(e),
    };
    let html = include_str!("../../../assets/pages/connect-approve.html")
        .replace("{{client}}", &escape(shown_name(&client)))
        .replace("{{host}}", &escape(&host_of(&p.redirect_uri)))
        .replace("{{email}}", &escape(&user.email))
        .replace("{{grant}}", &escape(&q.grant));
    shown(StatusCode::OK, html)
}

#[derive(Deserialize)]
pub struct Decision {
    /// Known only to the approval page of the browser that signed in. Without it nothing is allowed.
    #[serde(default)]
    grant: String,
    #[serde(default)]
    decision: String,
}

/// POST /oauth/approve
pub async fn approve_submit(State(state): State<Arc<AppState>>, Form(d): Form<Decision>) -> Response {
    if d.decision != "allow" && d.decision != "cancel" {
        return (StatusCode::BAD_REQUEST, "Choose Allow or Cancel.").into_response();
    }
    // Spent here, whatever the answer: a request is answered once.
    let pending = match db::connect::answer(&state.db, &d.grant).await {
        Ok(Some(p)) => p,
        Ok(None) => return expired(StatusCode::BAD_REQUEST),
        Err(e) => return server_error(e),
    };
    let p = AuthorizeParams::of(&pending);
    let client = match checked_client(&state, &p).await {
        Ok(c) => c,
        Err(res) => return res,
    };
    if d.decision == "cancel" {
        let mut params = vec![("error", "access_denied")];
        if let Some(s) = p.state.as_deref() {
            params.push(("state", s));
        }
        return client_redirect(&p.redirect_uri, &params);
    }
    let user_id = pending.user_id.as_deref().unwrap_or_default();
    match db::api_keys::for_connector(&state.db, user_id, &client.id, &key_name(&client)).await {
        Ok(api_key_id) => connected(&state, &client, api_key_id, &p).await,
        Err(e) => server_error(e),
    }
}

// ---- token

#[derive(Deserialize)]
pub struct TokenRequest {
    grant_type: String,
    #[serde(default)]
    code: String,
    #[serde(default)]
    redirect_uri: String,
    #[serde(default)]
    code_verifier: String,
    client_id: Option<String>,
}

fn pkce_matches(verifier: &str, challenge: &str) -> bool {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())) == challenge
}

fn token_error(status: StatusCode, error: &str) -> Response {
    (status, Json(json!({ "error": error }))).into_response()
}

fn issued(token: anyhow::Result<String>) -> Response {
    match token {
        Ok(token) => Json(json!({ "access_token": token, "token_type": "Bearer" })).into_response(),
        Err(e) => {
            tracing::error!(error = format!("{e:#}"), "MCP token request failed");
            token_error(StatusCode::INTERNAL_SERVER_ERROR, "server_error")
        }
    }
}

pub async fn token(State(state): State<Arc<AppState>>, Form(body): Form<TokenRequest>) -> Response {
    let mut res = match body.grant_type.as_str() {
        "authorization_code" => {
            let code = state.codes.lock().await.remove(&body.code);
            match code {
                Some(c)
                    if c.created.elapsed() <= CODE_TTL
                        && c.redirect_uri == body.redirect_uri
                        && pkce_matches(&body.code_verifier, &c.code_challenge)
                        && body.client_id.as_ref().is_none_or(|id| *id == c.client_id) =>
                {
                    issued(db::sessions::issue(&state.db, &c.api_key_id, Some(&c.client_id)).await)
                }
                _ => token_error(StatusCode::BAD_REQUEST, "invalid_grant"),
            }
        }
        _ => token_error(StatusCode::BAD_REQUEST, "unsupported_grant_type"),
    };
    res.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

// ---- the guard on /mcp

/// The API key behind an MCP request. The error is a 401 that tells the client
/// where to start the sign-in.
pub async fn api_key(state: &AppState, headers: &HeaderMap) -> Result<String, Response> {
    let unauthorized = || {
        let metadata = format!("{}/.well-known/oauth-protected-resource", base(state));
        (StatusCode::UNAUTHORIZED, [(WWW_AUTHENTICATE, format!("Bearer resource_metadata=\"{metadata}\""))], "authentication required").into_response()
    };
    match crate::server::auth::key_id(state, headers).await {
        Ok(Some(id)) => Ok(id),
        Ok(None) => Err(unauthorized()),
        Err(e) => Err(server_error(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_s256_matches_reference_vector() {
        assert!(pkce_matches("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk", "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"));
        assert!(!pkce_matches("wrong", "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"));
    }

    #[test]
    fn redirects_go_to_https_or_this_machine() {
        assert!(redirect_allowed("https://claude.ai/api/mcp/auth_callback"));
        assert!(redirect_allowed("http://localhost:33418/callback"));
        assert!(redirect_allowed("cursor://anysphere.cursor-mcp/oauth/callback"));
        assert!(!redirect_allowed("http://evil.example/cb"));
        assert!(!redirect_allowed("javascript:alert(1)"));
        assert!(!redirect_allowed("not a url"));
    }

    #[test]
    fn a_connector_key_is_named_after_the_app_however_long_or_empty_its_name() {
        let client = |name: Option<&str>| db::oauth::Client { id: "c".into(), name: name.map(str::to_string), redirect_uris: vec![] };
        assert!(key_name(&client(Some("Claude"))).contains("Claude"));
        assert!(!key_name(&client(None)).trim().is_empty());
        assert!(!key_name(&client(Some("   "))).trim().is_empty());
        assert!(key_name(&client(Some(&"x".repeat(500)))).chars().count() < 100);
    }

    #[test]
    fn a_kept_request_is_checked_again_as_a_code_request_with_pkce() {
        let pending = db::connect::Pending { client_id: "c".into(), redirect_uri: "https://app.test/cb".into(), state: Some("s".into()), code_challenge: "ch".into(), user_id: None };
        let p = AuthorizeParams::of(&pending);
        assert_eq!((p.client_id.as_str(), p.redirect_uri.as_str(), p.state.as_deref(), p.code_challenge.as_deref()), ("c", "https://app.test/cb", Some("s"), Some("ch")));
        assert_eq!((p.response_type.as_str(), p.code_challenge_method.as_deref()), ("code", Some("S256")));
    }

    #[test]
    fn page_values_are_escaped() {
        assert_eq!(escape(r#""><script>"#), "&quot;&gt;&lt;script&gt;");
    }
}
