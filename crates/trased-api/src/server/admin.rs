//! The admin page's data. Admins are the accounts whose email is listed in
//! TRASED_ADMIN_EMAILS; to everyone else these routes do not exist.

use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use super::state::AppState;
use super::{account, plans, server_error};
use crate::db;

pub fn is_admin(state: &AppState, email: &str) -> bool {
    let email = email.trim().to_lowercase();
    state.config.admin_emails.iter().any(|a| *a == email)
}

/// The admin on the request, or the response to send instead.
async fn admin(state: &AppState, headers: &HeaderMap) -> Result<(), Response> {
    let user = account::user(state, headers).await?;
    if is_admin(state, &user.email) { Ok(()) } else { Err((StatusCode::NOT_FOUND, Json(json!({ "error": "Not found" }))).into_response()) }
}

/// GET /api/admin/overview
pub async fn overview(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Err(r) = admin(&state, &headers).await {
        return r;
    }
    let read = async {
        let totals = db::admin::totals(&state.db).await?;
        let days = db::admin::days(&state.db).await?;
        let users = db::admin::users(&state.db).await?;
        let sessions = db::admin::sessions(&state.db).await?;
        let sealed = db::profiles::sealed_counts(&state.db).await?;
        let outcomes = db::admin::outcomes(&state.db).await?;
        anyhow::Ok((totals, days, users, sessions, sealed, outcomes))
    };
    let (totals, days, users, sessions, (sealed, plain), outcomes) = match read.await {
        Ok(v) => v,
        Err(e) => return server_error(e),
    };
    // What the paid plans bring in each month, from the plan each account is on.
    let counts = state.browser.pool.counts().await;
    let revenue: i64 = plans::ALL.iter().map(|p| p.price as i64 * totals["plans"][p.id].as_i64().unwrap_or(0)).sum();
    Json(json!({
        "totals": totals,
        "monthly_revenue": revenue,
        "browsers": {
            "mode": if state.browser.pool.is_launcher() { "launcher" } else { "fixed" },
            "total": counts.total,
            "free": counts.total.map(|t| t.saturating_sub(counts.busy)),
            "busy": counts.busy,
            "idle": counts.idle,
            "starting": counts.starting,
            "open_sessions": state.browser.sessions.count().await,
        },
        // Whether what customers leave with us is protected, so a missing key shows up here and not in a breach.
        "security": {
            "vault_key": state.browser.vault.is_some(),
            "profiles_sealed": sealed,
            "profiles_plain": plain,
            "browser_token": state.browser.pool.tokened(),
        },
        "plans": plans::ALL.iter().map(|p| json!({ "id": p.id, "name": p.name, "price": p.price, "minutes": p.minutes })).collect::<Vec<_>>(),
        "days": days,
        "users": users,
        "sessions": sessions,
        "outcomes": outcomes,
    }))
    .into_response()
}

/// GET /api/admin/sessions/{id}: one session and every step it took.
pub async fn session(State(state): State<Arc<AppState>>, headers: HeaderMap, axum::extract::Path(id): axum::extract::Path<String>) -> Response {
    if let Err(r) = admin(&state, &headers).await {
        return r;
    }
    match db::admin::session(&state.db, &id).await {
        Ok(Some(s)) => Json(s).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "error": "No such session" }))).into_response(),
        Err(e) => server_error(e),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn admin_emails_are_matched_whole_and_without_case() {
        let listed: Vec<String> = super::super::config::admin_emails(Some(" Founders@Trased.dev, dana@acme.test ,"));
        assert_eq!(listed, vec!["founders@trased.dev", "dana@acme.test"]);
        assert!(super::super::config::admin_emails(None).is_empty());
    }
}
