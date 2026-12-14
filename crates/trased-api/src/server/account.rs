//! What a signed-in person can do from the dashboard: see their plan and
//! usage, and manage their API keys.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header::AUTHORIZATION};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use super::state::AppState;
use super::{plans, server_error};
use crate::db::{self, users::User};

/// The most keys one account can hold at once.
const MAX_KEYS: usize = 20;

pub fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).map(str::trim).filter(|t| t.len() <= 128)
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

/// The signed-in user, or the response to send instead.
pub async fn user(state: &AppState, headers: &HeaderMap) -> Result<User, Response> {
    let signed_out = || error(StatusCode::UNAUTHORIZED, "Sign in to continue");
    let token = bearer(headers).filter(|t| t.starts_with(db::sessions::PREFIX)).ok_or_else(signed_out)?;
    let id = db::sessions::user_for_token(&state.db, token).await.map_err(server_error)?.ok_or_else(signed_out)?;
    db::users::get(&state.db, &id).await.map_err(server_error)?.ok_or_else(signed_out)
}

fn plan_json(p: &plans::Plan) -> Value {
    json!({ "id": p.id, "name": p.name, "price": p.price, "minutes": p.minutes, "browsers": p.browsers })
}

/// GET /api/plans
pub async fn plan_list() -> Json<Value> {
    Json(json!({ "plans": plans::ALL.iter().map(|p| plan_json(p)).collect::<Vec<_>>() }))
}

/// GET /api/auth/me
pub async fn get(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let user = match user(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let seconds = match db::browser_sessions::seconds_this_month(&state.db, &user.id).await {
        Ok(s) => s,
        Err(e) => return server_error(e),
    };
    let plan = plans::get(&user.plan);
    Json(json!({
        "email": user.email,
        "name": user.name,
        "is_admin": super::admin::is_admin(&state, &user.email),
        "plan": plan_json(plan),
        "usage": { "minutes_used": (seconds as f64 / 60.0 * 10.0).round() / 10.0, "minutes_included": plan.minutes, "browsers_open": state.browser.sessions.open_for(&user.id).await },
        "billing": { "available": state.config.stripe.is_some(), "subscribed": user.stripe_subscription_id.is_some() && plan.price > 0 },
    }))
    .into_response()
}

/// GET /api/keys
pub async fn keys(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let user = match user(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    match db::api_keys::list_for_user(&state.db, &user.id).await {
        Ok(keys) => Json(json!({ "keys": keys })).into_response(),
        Err(e) => server_error(e),
    }
}

#[derive(Deserialize)]
pub struct NewKey {
    #[serde(default)]
    name: String,
}

/// POST /api/keys
pub async fn create_key(State(state): State<Arc<AppState>>, headers: HeaderMap, Json(body): Json<NewKey>) -> Response {
    let user = match user(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let name: String = body.name.trim().chars().take(60).collect();
    let name = if name.is_empty() { "API key".to_string() } else { name };
    match db::api_keys::list_for_user(&state.db, &user.id).await {
        Ok(existing) if existing.len() >= MAX_KEYS => return error(StatusCode::BAD_REQUEST, "You have the most keys an account can hold. Revoke one first."),
        Ok(_) => {}
        Err(e) => return server_error(e),
    }
    match db::api_keys::create_for_user(&state.db, &user.id, &name).await {
        // The only time the key itself is ever sent.
        Ok((id, key)) => (StatusCode::CREATED, Json(json!({ "id": id, "name": name, "key": key }))).into_response(),
        Err(e) => server_error(e),
    }
}

/// DELETE /api/keys/{id}
pub async fn revoke_key(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    let user = match user(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    match db::api_keys::revoke_for_user(&state.db, &user.id, &id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => error(StatusCode::NOT_FOUND, "No such key"),
        Err(e) => server_error(e),
    }
}

/// GET /api/profiles: the account's saved profiles and the logins each holds. Never a cookie or a password.
pub async fn profiles(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let user = match user(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let read = async {
        let mut profiles = db::profiles::list(&state.db, &user.id).await?;
        for profile in profiles.as_array_mut().into_iter().flatten() {
            let name = profile["name"].as_str().unwrap_or_default().to_string();
            profile["credentials"] = db::credentials::list(&state.db, &user.id, &name).await?;
        }
        anyhow::Ok(profiles)
    };
    match read.await {
        Ok(profiles) => Json(json!({ "profiles": profiles })).into_response(),
        Err(e) => server_error(e),
    }
}

/// DELETE /api/profiles/{name}: the profile, its sign-ins and its logins.
pub async fn delete_profile(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(name): Path<String>) -> Response {
    let user = match user(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    match db::profiles::delete(&state.db, &user.id, &name).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => error(StatusCode::NOT_FOUND, "No such profile"),
        Err(e) => server_error(e),
    }
}

/// The most logins one profile holds.
const MAX_LOGINS: i64 = 200;

#[derive(Deserialize)]
pub struct NewLogin {
    /// The site: a domain or any address on it.
    pub site: String,
    pub username: String,
    pub password: String,
}

/// POST /api/profiles/{name}/credentials: a login the account's owner already has, for their agent to sign in with.
/// The password is sealed on arrival and is never returned, to the owner or to anyone else.
pub async fn add_login(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(name): Path<String>, Json(body): Json<NewLogin>) -> Response {
    let user = match user(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some(vault) = state.browser.vault.as_deref() else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "Saved logins are not switched on for this server.");
    };
    if !db::profiles::valid_name(&name) {
        return error(StatusCode::BAD_REQUEST, "A profile name is 1 to 64 letters, digits, dashes or underscores.");
    }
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
        if !db::profiles::ensure(&state.db, Some(vault), &user.id, &name).await? {
            return anyhow::Ok(Err(format!("You have {} profiles, the most an account keeps. Delete one you no longer use.", db::profiles::MAX)));
        }
        if db::credentials::count(&state.db, &user.id, &name).await? >= MAX_LOGINS {
            return Ok(Err(format!("A profile holds up to {MAX_LOGINS} logins.")));
        }
        db::credentials::save_given(&state.db, vault, &user.id, &name, &site, username, &body.password).await?;
        db::credentials::record(&state.db, &user.id, &name, &site, "save", None).await;
        Ok(Ok(()))
    };
    match saved.await {
        Ok(Ok(())) => (StatusCode::CREATED, Json(json!({ "profile": name, "site": site, "username": username }))).into_response(),
        Ok(Err(why)) => error(StatusCode::BAD_REQUEST, &why),
        Err(e) => server_error(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct LoginQuery {
    pub site: String,
    pub username: String,
}

/// DELETE /api/profiles/{name}/credentials?site=&username=
pub async fn delete_login(State(state): State<Arc<AppState>>, headers: HeaderMap, Path(name): Path<String>, Query(q): Query<LoginQuery>) -> Response {
    let user = match user(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    match db::credentials::delete(&state.db, &user.id, &name, &q.site, &q.username).await {
        Ok(true) => {
            db::credentials::record(&state.db, &user.id, &name, &q.site, "delete", None).await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "No such login"),
        Err(e) => server_error(e),
    }
}
