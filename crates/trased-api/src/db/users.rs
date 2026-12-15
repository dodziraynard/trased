//! People with an account, and the one-time links that sign them in by email.

use sqlx::PgPool;

use super::api_keys::hash;
use super::generate_id;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct User {
    pub id: String,
    pub email: String,
    pub name: String,
    pub plan: String,
    pub stripe_customer_id: Option<String>,
    pub stripe_subscription_id: Option<String>,
}

const COLUMNS: &str = "id, email, name, plan, stripe_customer_id, stripe_subscription_id";

pub async fn get(pool: &PgPool, id: &str) -> anyhow::Result<Option<User>> {
    Ok(sqlx::query_as(&format!("SELECT {COLUMNS} FROM users WHERE id = $1")).bind(id).fetch_optional(pool).await?)
}

/// The account for an email address, created on first sight. Returns whether it is new.
pub async fn find_or_create(pool: &PgPool, email: &str, name: &str, google_sub: Option<&str>) -> anyhow::Result<(User, bool)> {
    let email = email.trim().to_lowercase();
    if let Some(user) = sqlx::query_as::<_, User>(&format!("SELECT {COLUMNS} FROM users WHERE email = $1")).bind(&email).fetch_optional(pool).await? {
        if google_sub.is_some() {
            sqlx::query("UPDATE users SET google_sub = COALESCE(google_sub, $2), name = CASE WHEN name = '' THEN $3 ELSE name END WHERE id = $1")
                .bind(&user.id)
                .bind(google_sub)
                .bind(name)
                .execute(pool)
                .await?;
        }
        return Ok((user, false));
    }
    let user: User = sqlx::query_as(&format!(
        "INSERT INTO users (id, email, name, google_sub, plan, created_at) VALUES ($1, $2, $3, $4, 'free', NOW())
         ON CONFLICT (email) DO UPDATE SET email = EXCLUDED.email RETURNING {COLUMNS}"
    ))
    .bind(generate_id())
    .bind(&email)
    .bind(name)
    .bind(google_sub)
    .fetch_one(pool)
    .await?;
    Ok((user, true))
}

/// When the account was made, ISO 8601, UTC.
pub async fn joined(pool: &PgPool, id: &str) -> anyhow::Result<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as(r#"SELECT to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') FROM users WHERE id = $1"#).bind(id).fetch_optional(pool).await?;
    Ok(row.map(|r| r.0))
}

pub async fn set_plan(pool: &PgPool, id: &str, plan: &str) -> anyhow::Result<()> {
    sqlx::query("UPDATE users SET plan = $2 WHERE id = $1").bind(id).bind(plan).execute(pool).await?;
    Ok(())
}

pub async fn set_stripe(pool: &PgPool, id: &str, customer: Option<&str>, subscription: Option<&str>) -> anyhow::Result<()> {
    sqlx::query("UPDATE users SET stripe_customer_id = COALESCE($2, stripe_customer_id), stripe_subscription_id = COALESCE($3, stripe_subscription_id) WHERE id = $1")
        .bind(id)
        .bind(customer)
        .bind(subscription)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn by_stripe_customer(pool: &PgPool, customer: &str) -> anyhow::Result<Option<User>> {
    Ok(sqlx::query_as(&format!("SELECT {COLUMNS} FROM users WHERE stripe_customer_id = $1")).bind(customer).fetch_optional(pool).await?)
}

/// Stores a sign-in link for `email`. False when one was sent in the last minute.
/// `connect_request` is the hash of a connector's request id, when the link finishes that connection.
pub async fn store_login_link(pool: &PgPool, email: &str, token: &str, connect_request: Option<&str>) -> anyhow::Result<bool> {
    let email = email.trim().to_lowercase();
    let recent: Option<(i32,)> = sqlx::query_as("SELECT 1 FROM login_links WHERE email = $1 AND created_at > NOW() - INTERVAL '1 minute' LIMIT 1").bind(&email).fetch_optional(pool).await?;
    if recent.is_some() {
        // The link already in their inbox finishes this connection, so no second email is needed.
        if connect_request.is_some() {
            sqlx::query("UPDATE login_links SET connect_request = $2 WHERE email = $1 AND used_at IS NULL AND created_at > NOW() - INTERVAL '1 minute'").bind(&email).bind(connect_request).execute(pool).await?;
        }
        return Ok(false);
    }
    sqlx::query("INSERT INTO login_links (token_hash, email, connect_request, created_at) VALUES ($1, $2, $3, NOW())").bind(hash(token)).bind(&email).bind(connect_request).execute(pool).await?;
    Ok(true)
}

/// Spends a sign-in link: the email it was sent to and the connector request it finishes, if
/// it is unused and under 15 minutes old.
pub async fn redeem_login_link(pool: &PgPool, token: &str) -> anyhow::Result<Option<(String, Option<String>)>> {
    Ok(sqlx::query_as(
        "UPDATE login_links SET used_at = NOW() WHERE token_hash = $1 AND used_at IS NULL AND created_at > NOW() - INTERVAL '15 minutes' RETURNING email, connect_request",
    )
    .bind(hash(token))
    .fetch_optional(pool)
    .await?)
}
