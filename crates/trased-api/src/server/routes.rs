use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

use super::config::ServerConfig;
use super::handlers::{sessions, waitlist};
use super::mcp;
use super::{account, admin, billing, login, vault};
use super::state::AppState;

pub fn router(state: Arc<AppState>) -> Router {
    // Browsers keep a preflight's answer this long (Chrome caps it at 2 hours), so the site's API calls
    // stop paying a round trip each before they go out.
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any)
        .max_age(Duration::from_secs(2 * 60 * 60));

    Router::new()
        .route("/health", get(health))
        // The icon Claude and other clients show for the connector, read from the server's own address.
        .route("/favicon.ico", get(favicon))
        .route("/apple-touch-icon.png", get(touch_icon))
        // Waitlist
        .route("/v1/waitlist", post(waitlist::join))
        // Browser sessions
        .route("/v1/sessions", post(sessions::open))
        .route("/v1/sessions/{id}", get(sessions::get))
        .route("/v1/sessions/{id}", delete(sessions::close))
        .route("/v1/sessions/{id}/navigate", post(sessions::navigate))
        .route("/v1/sessions/{id}/look", get(sessions::look))
        .route("/v1/sessions/{id}/act", post(sessions::act))
        .route("/v1/sessions/{id}/login", post(sessions::login))
        .route("/v1/sessions/{id}/handoff", post(super::handoff::start).get(super::handoff::status).delete(super::handoff::end))
        .route("/handoff/g/{token}", get(super::handoff::guest_page))
        .route("/api/handoff/g/{token}/ws", get(super::handoff::live_guest))
        .route("/api/handoff/{token}/ws", get(super::handoff::live))
        .route("/api/handoff-view/ws", get(super::handoff::live_view))
        // The homepage demo: a run, and the visitor taking its browser over
        .route("/api/demo/ws", get(super::demo::live))
        .route("/api/demo/live", get(super::handoff::live_demo))
        .route("/v1/sessions/{id}/screenshot", get(sessions::screenshot))
        .route("/v1/sessions/{id}/cdp", get(super::direct::connect))
        .route("/v1/sessions/{id}/markdown", get(sessions::markdown))
        .route("/v1/capture", post(sessions::capture))
        .route("/v1/profiles", get(sessions::profiles))
        .route("/v1/profiles/{name}", delete(sessions::delete_profile))
        .route("/v1/logins", get(sessions::logins))
        .route("/v1/sessions/{id}/snapshots", post(sessions::snapshot))
        // Signing in, and the dashboard's account API
        .route("/api/auth/providers", get(login::providers))
        .route("/api/auth/google", get(login::google_start))
        .route("/api/auth/google/callback", get(login::google_callback))
        .route("/api/auth/email/request-link", post(login::email_start))
        .route("/api/auth/email/verify", get(login::email_verify))
        .route("/api/auth/logout", post(login::logout))
        .route("/api/plans", get(account::plan_list))
        .route("/api/auth/me", get(account::get))
        .route("/api/keys", get(account::keys).post(account::create_key))
        .route("/api/keys/{id}", delete(account::revoke_key))
        .route("/api/activity", get(account::activity))
        .route("/api/profiles", get(account::profiles))
        .route("/api/profiles/{name}", delete(account::delete_profile))
        .route("/api/vault", get(vault::overview))
        .route("/api/vault/logins", post(vault::add).delete(vault::delete))
        .route("/api/vault/logins/access", put(vault::set_access))
        .route("/api/billing/create-checkout-session", post(billing::checkout))
        .route("/api/billing/create-portal-session", post(billing::portal))
        .route("/api/webhooks/stripe", post(billing::webhook))
        .route("/api/admin/overview", get(admin::overview))
        .route("/api/admin/sessions/{id}", get(admin::session))
        // MCP, and the sign-in that connects a client to an API key
        .route("/mcp", post(mcp::handle).get(mcp::not_a_stream))
        .route("/.well-known/oauth-protected-resource", get(mcp::oauth::protected_resource))
        .route("/.well-known/oauth-protected-resource/mcp", get(mcp::oauth::protected_resource))
        .route("/.well-known/oauth-authorization-server", get(mcp::oauth::authorization_server))
        .route("/oauth/register", post(mcp::oauth::register))
        .route("/oauth/authorize", get(mcp::oauth::authorize_page).post(mcp::oauth::authorize_submit))
        .route("/oauth/connect/google", get(mcp::oauth::connect_google))
        .route("/oauth/connect/email", post(mcp::oauth::connect_email))
        .route("/oauth/connect/retry", get(mcp::oauth::connect_retry))
        .route("/oauth/connect/expired", get(mcp::oauth::connect_expired))
        .route("/oauth/approve", get(mcp::oauth::approve_page).post(mcp::oauth::approve_submit))
        .route("/oauth/token", post(mcp::oauth::token))
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// OK only when the database answers, so a deploy isn't marked healthy without one.
const FAVICON: &[u8] = include_bytes!("../../assets/favicon.ico");
const TOUCH_ICON: &[u8] = include_bytes!("../../assets/apple-touch-icon.png");

async fn favicon() -> impl axum::response::IntoResponse {
    ([(axum::http::header::CONTENT_TYPE, "image/x-icon"), (axum::http::header::CACHE_CONTROL, "public, max-age=86400")], FAVICON)
}

async fn touch_icon() -> impl axum::response::IntoResponse {
    ([(axum::http::header::CONTENT_TYPE, "image/png"), (axum::http::header::CACHE_CONTROL, "public, max-age=86400")], TOUCH_ICON)
}

async fn health(State(state): State<Arc<AppState>>) -> (StatusCode, &'static str) {
    match sqlx::query("SELECT 1").execute(&state.db).await {
        Ok(_) => (StatusCode::OK, "OK"),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "database unavailable"),
    }
}

pub async fn serve(config: ServerConfig) -> anyhow::Result<()> {
    let port = config.port;
    let db = config.db.clone();
    let browser = config.browser.clone();
    // Sessions a previous run left open are picked up here, before the first call is answered.
    let keeper = crate::browser::survive::Keeper::start(&browser, db.clone()).await?;
    browser.spawn_reaper(db.clone());
    crate::browser::trail::start(db.clone());
    tracing::info!(slots = browser.pool.len(), launcher = browser.pool.is_launcher(), "browser pool ready");
    let state = Arc::new(AppState { db, browser, config: Arc::new(config), codes: Default::default(), view_tickets: Default::default(), oauth_states: Default::default(), demo: super::demo::Demos::from_env() });

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    tracing::info!(port, "trased-api listening");
    let stopping = keeper.clone();
    let served = async {
        axum::serve(listener, router(state))
            .with_graceful_shutdown(async move {
                shutdown().await;
                tracing::info!("stopping: no new calls are taken, and open sessions are handed on to the next run");
                stopping.begin_stop();
            })
            .await
    };
    let drain = crate::browser::survive::DRAIN;
    tokio::select! {
        done = served => done?,
        _ = async { keeper.stopping().await; tokio::time::sleep(drain).await } => {
            tracing::warn!(seconds = drain.as_secs(), "calls were still running; handing sessions on as they stand");
        }
    }
    keeper.hand_over().await;
    Ok(())
}

async fn shutdown() {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM handler");
    tokio::select! {
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}
