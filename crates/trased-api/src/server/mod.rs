pub mod account;
pub mod admin;
pub mod auth;
pub mod billing;
pub mod config;
pub mod demo;
pub mod direct;
pub mod disposable;
pub mod handlers;
pub mod handoff;
pub mod login;
pub mod mcp;
pub mod plans;
pub mod resend;
pub mod routes;
pub mod state;
pub mod vault;

pub use config::ServerConfig;
pub use routes::serve;

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

/// What a client sees for a 500; the cause stays in the logs.
const SERVER_ERROR_MESSAGE: &str = "Something went wrong. Please try again.";

/// A 500 for `e`, logged with its causes (tower_http's span adds method and URI).
pub(crate) fn server_error(e: impl Into<anyhow::Error>) -> Response {
    let e = e.into();
    tracing::error!(error = format!("{e:#}"), "request failed");
    let body = serde_json::json!({ "success": false, "message": SERVER_ERROR_MESSAGE });
    (StatusCode::INTERNAL_SERVER_ERROR, Json(body)).into_response()
}
