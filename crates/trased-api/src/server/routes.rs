use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

use super::config::ServerConfig;
use super::handlers::waitlist;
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
        // Waitlist
        .route("/v1/waitlist", post(waitlist::join))
        .layer(DefaultBodyLimit::max(4 * 1024))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// OK only when the database answers, so a deploy isn't marked healthy without one.
async fn health(State(state): State<Arc<AppState>>) -> (StatusCode, &'static str) {
    match sqlx::query("SELECT 1").execute(&state.db).await {
        Ok(_) => (StatusCode::OK, "OK"),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "database unavailable"),
    }
}

pub async fn serve(config: ServerConfig) -> anyhow::Result<()> {
    let port = config.port;
    let db = config.db.clone();
    let state = Arc::new(AppState { db, config: Arc::new(config) });

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    tracing::info!(port, "trased-api listening");
    axum::serve(listener, router(state)).with_graceful_shutdown(shutdown()).await?;
    Ok(())
}

async fn shutdown() {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM handler");
    tokio::select! {
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}
