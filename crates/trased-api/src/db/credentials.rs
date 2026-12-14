//! Logins an agent's profile holds: the site, the username, and the password
//! sealed by the vault. Nothing here returns a password to a caller; only the
//! browser layer opens one, to type it into the page it belongs to.

use serde_json::Value;
use sqlx::PgPool;

use crate::vault::Vault;

/// Where a credential's secret is sealed: moving it to another row makes it unreadable.
fn place(profile: &str, site: &str, username: &str) -> String {
    format!("credentials/{profile}/{site}/{username}")
}

/// A stored login, opened.
pub struct Login {
    pub username: String,
    pub password: String,
}

/// The usernames stored for a site, most recently used first.
pub async fn usernames(pool: &PgPool, owner: &str, profile: &str, site: &str) -> anyhow::Result<Vec<String>> {
    let rows: Vec<(String,)> =
        sqlx::query_as("SELECT username FROM credentials WHERE owner = $1 AND profile = $2 AND site = $3 ORDER BY last_used_at DESC NULLS LAST, updated_at DESC").bind(owner).bind(profile).bind(site).fetch_all(pool).await?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

/// Opens one login and marks it used.
pub async fn open(pool: &PgPool, vault: &Vault, owner: &str, profile: &str, site: &str, username: &str) -> anyhow::Result<Option<Login>> {
    let row: Option<(Vec<u8>,)> = sqlx::query_as("SELECT secret_sealed FROM credentials WHERE owner = $1 AND profile = $2 AND site = $3 AND username = $4").bind(owner).bind(profile).bind(site).bind(username).fetch_optional(pool).await?;
    let Some((sealed,)) = row else { return Ok(None) };
    let password = String::from_utf8(vault.open(pool, owner, &place(profile, site, username), &sealed).await?)?;
    sqlx::query("UPDATE credentials SET last_used_at = NOW() WHERE owner = $1 AND profile = $2 AND site = $3 AND username = $4").bind(owner).bind(profile).bind(site).bind(username).execute(pool).await?;
    Ok(Some(Login { username: username.to_string(), password }))
}

/// What happened when a new password was stored.
pub enum Stored {
    New,
    /// A password stored earlier for this username and never used was kept as the previous one.
    Replaced,
    /// This username already has a password that has been used to sign in.
    InUse,
}

/// Stores a generated password before it is typed, so one the site accepts is never lost.
/// A password that was stored but never used to sign in gives way to the new one and is
/// kept beside it, in case the site did accept it.
pub async fn store(pool: &PgPool, vault: &Vault, owner: &str, profile: &str, site: &str, username: &str, password: &str) -> anyhow::Result<Stored> {
    let existing: Option<(bool,)> = sqlx::query_as("SELECT last_used_at IS NOT NULL FROM credentials WHERE owner = $1 AND profile = $2 AND site = $3 AND username = $4").bind(owner).bind(profile).bind(site).bind(username).fetch_optional(pool).await?;
    if existing == Some((true,)) {
        return Ok(Stored::InUse);
    }
    let sealed = vault.seal(pool, owner, &place(profile, site, username), password.as_bytes()).await?;
    sqlx::query(
        "INSERT INTO credentials (owner, profile, site, username, secret_sealed, source) VALUES ($1, $2, $3, $4, $5, 'generated')
         ON CONFLICT (owner, profile, site, username) DO UPDATE SET previous_sealed = credentials.secret_sealed, secret_sealed = EXCLUDED.secret_sealed, updated_at = NOW()",
    )
    .bind(owner)
    .bind(profile)
    .bind(site)
    .bind(username)
    .bind(sealed)
    .execute(pool)
    .await?;
    Ok(if existing.is_some() { Stored::Replaced } else { Stored::New })
}

/// Stores a login its owner typed in. One already there for the same site and username is replaced, and kept as the previous one.
pub async fn save_given(pool: &PgPool, vault: &Vault, owner: &str, profile: &str, site: &str, username: &str, password: &str) -> anyhow::Result<()> {
    let sealed = vault.seal(pool, owner, &place(profile, site, username), password.as_bytes()).await?;
    sqlx::query(
        "INSERT INTO credentials (owner, profile, site, username, secret_sealed, source) VALUES ($1, $2, $3, $4, $5, 'saved')
         ON CONFLICT (owner, profile, site, username) DO UPDATE SET previous_sealed = credentials.secret_sealed, secret_sealed = EXCLUDED.secret_sealed, source = 'saved', updated_at = NOW()",
    )
    .bind(owner)
    .bind(profile)
    .bind(site)
    .bind(username)
    .bind(sealed)
    .execute(pool)
    .await?;
    Ok(())
}

/// How many logins a profile holds.
pub async fn count(pool: &PgPool, owner: &str, profile: &str) -> anyhow::Result<i64> {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM credentials WHERE owner = $1 AND profile = $2").bind(owner).bind(profile).fetch_one(pool).await?;
    Ok(n)
}

/// A profile's logins, without their passwords.
pub async fn list(pool: &PgPool, owner: &str, profile: &str) -> anyhow::Result<Value> {
    let (text,): (String,) = sqlx::query_as(
        "SELECT COALESCE(json_agg(c), '[]'::json)::text FROM (
            SELECT site, username, source,
                   to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at,
                   to_char(last_used_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS last_used_at
            FROM credentials WHERE owner = $1 AND profile = $2 ORDER BY site, username
        ) c",
    )
    .bind(owner)
    .bind(profile)
    .fetch_one(pool)
    .await?;
    Ok(serde_json::from_str(&text)?)
}

pub async fn delete(pool: &PgPool, owner: &str, profile: &str, site: &str, username: &str) -> anyhow::Result<bool> {
    Ok(sqlx::query("DELETE FROM credentials WHERE owner = $1 AND profile = $2 AND site = $3 AND username = $4").bind(owner).bind(profile).bind(site).bind(username).execute(pool).await?.rows_affected() > 0)
}

/// Removes every login a profile holds, when the profile itself is deleted.
pub async fn delete_all(pool: &PgPool, owner: &str, profile: &str) -> anyhow::Result<()> {
    sqlx::query("DELETE FROM credentials WHERE owner = $1 AND profile = $2").bind(owner).bind(profile).execute(pool).await?;
    Ok(())
}

/// Records that a login was created, filled, refused or deleted. Never the password.
pub async fn record(pool: &PgPool, owner: &str, profile: &str, site: &str, action: &str, session: Option<&str>) {
    let done = sqlx::query("INSERT INTO credential_events (owner, profile, site, action, session_id) VALUES ($1, $2, $3, $4, $5)").bind(owner).bind(profile).bind(site).bind(action).bind(session).execute(pool).await;
    if let Err(e) = done {
        tracing::warn!(error = %e, "credential event not recorded");
    }
}
