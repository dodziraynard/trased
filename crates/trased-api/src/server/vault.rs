//! The vault page: the logins an account holds and which of its agents may
//! sign in with each. A password comes in once, is sealed on arrival, and is
//! never sent back to anyone.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;

use super::account::user;
use super::server_error;
use super::state::AppState;
use crate::db;

/// The most logins one account holds.
const MAX_LOGINS: i64 = 500;

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

/// GET /api/vault: every login with who may use it, and the account's agents.
pub async fn overview(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let user = match user(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let read = async {
        let logins = db::logins::list(&state.db, &user.id).await?;
        let agents = db::logins::agents(&state.db, &user.id).await?;
        anyhow::Ok(json!({ "logins": logins, "agents": agents, "enabled": state.browser.vault.is_some() }))
    };
    match read.await {
        Ok(v) => Json(v).into_response(),
        Err(e) => server_error(e),
    }
}

#[derive(Deserialize)]
pub struct NewLogin {
    /// The site: a domain or any address on it.
    pub site: String,
    pub username: String,
    pub password: String,
    /// The keys that may sign in with it. None unless the owner ticks them.
    #[serde(default)]
    pub agents: Vec<String>,
}

/// POST /api/vault/logins: a login the account's owner already has.
pub async fn add(State(state): State<Arc<AppState>>, headers: HeaderMap, Json(body): Json<NewLogin>) -> Response {
    let user = match user(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some(vault) = state.browser.vault.as_deref() else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "Saved logins are not switched on for this server.");
    };
    let Some(site) = crate::browser::login::site_from_input(&body.site) else {
        return error(StatusCode::BAD_REQUEST, "Enter the site as a domain, such as github.com.");
    };
    let username = body.username.trim();
    if username.is_empty() || username.len() > 320 {
        return error(StatusCode::BAD_REQUEST, "Enter the username or email you sign in with.");
    }
    if body.password.is_empty() || body.password.len() > 1024 {
        return error(StatusCode::BAD_REQUEST, "Enter the password.");
    }
    let saved = async {
        if !db::logins::exists(&state.db, &user.id, &site, username).await? && db::logins::count(&state.db, &user.id).await? >= MAX_LOGINS {
            return anyhow::Ok(false);
        }
        db::logins::save_given(&state.db, vault, &user.id, &site, username, &body.password).await?;
        db::logins::set_access(&state.db, &user.id, &site, username, &body.agents).await?;
        db::logins::record(&state.db, &user.id, &site, "save", None, None).await;
        Ok(true)
    };
    match saved.await {
        Ok(true) => (StatusCode::CREATED, Json(json!({ "site": site, "username": username }))).into_response(),
        Ok(false) => error(StatusCode::BAD_REQUEST, &format!("The vault holds up to {MAX_LOGINS} logins. Delete one you no longer use.")),
        Err(e) => server_error(e),
    }
}

#[derive(Deserialize)]
pub struct Access {
    pub site: String,
    pub username: String,
    pub agents: Vec<String>,
}

/// PUT /api/vault/logins/access: exactly which keys may sign in with one login.
pub async fn set_access(State(state): State<Arc<AppState>>, headers: HeaderMap, Json(body): Json<Access>) -> Response {
    let user = match user(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    match db::logins::set_access(&state.db, &user.id, &body.site, &body.username, &body.agents).await {
        Ok(true) => {
            db::logins::record(&state.db, &user.id, &body.site, "access", None, None).await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "No such login"),
        Err(e) => server_error(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct LoginQuery {
    pub site: String,
    pub username: String,
}

/// DELETE /api/vault/logins?site=&username=
pub async fn delete(State(state): State<Arc<AppState>>, headers: HeaderMap, Query(q): Query<LoginQuery>) -> Response {
    let user = match user(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    match db::logins::delete(&state.db, &user.id, &q.site, &q.username).await {
        Ok(true) => {
            db::logins::record(&state.db, &user.id, &q.site, "delete", None, None).await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "No such login"),
        Err(e) => server_error(e),
    }
}
