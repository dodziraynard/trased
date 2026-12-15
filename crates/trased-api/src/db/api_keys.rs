use rand::RngCore;
use sha2::{Digest, Sha256};
use sqlx::PgPool;

use super::generate_id;

pub const PREFIX: &str = "trsd_";

/// Only a key's hash is stored: a database leak doesn't leak working keys.
pub fn hash(key: &str) -> String {
    hex::encode(Sha256::digest(key.as_bytes()))
}

/// Creates a key. The plaintext is returned once and can't be recovered later.
pub async fn create(pool: &PgPool, name: &str) -> anyhow::Result<(String, String)> {
    let mut bytes = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut bytes);
    let key = format!("{PREFIX}{}", hex::encode(bytes));
    let id = generate_id();
    sqlx::query("INSERT INTO api_keys (id, name, key_hash, created_at) VALUES ($1, $2, $3, NOW())")
        .bind(&id)
        .bind(name)
        .bind(hash(&key))
        .execute(pool)
        .await?;
    Ok((id, key))
}

/// The id of the live key with this plaintext, if there is one.
pub async fn find(pool: &PgPool, key: &str) -> anyhow::Result<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT id FROM api_keys WHERE key_hash = $1 AND revoked_at IS NULL")
        .bind(hash(key))
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| r.0))
}

pub async fn revoke(pool: &PgPool, id: &str) -> anyhow::Result<bool> {
    let done = sqlx::query("UPDATE api_keys SET revoked_at = NOW() WHERE id = $1 AND revoked_at IS NULL").bind(id).execute(pool).await?;
    Ok(done.rows_affected() == 1)
}

pub async fn list(pool: &PgPool) -> anyhow::Result<Vec<(String, String, bool)>> {
    Ok(sqlx::query_as("SELECT id, name, revoked_at IS NOT NULL FROM api_keys ORDER BY created_at").fetch_all(pool).await?)
}

/// A key as its owner sees it in the dashboard. The value itself is never stored.
#[derive(Debug, sqlx::FromRow, serde::Serialize)]
pub struct OwnedKey {
    pub id: String,
    pub name: String,
    /// ISO 8601, UTC.
    pub created_at: String,
    /// When the key last opened a browser. None until it has.
    pub last_used_at: Option<String>,
}

/// Creates a key that belongs to `user_id`. The plaintext is returned once.
pub async fn create_for_user(pool: &PgPool, user_id: &str, name: &str) -> anyhow::Result<(String, String)> {
    let (id, key) = create(pool, name).await?;
    sqlx::query("UPDATE api_keys SET user_id = $2 WHERE id = $1").bind(&id).bind(user_id).execute(pool).await?;
    Ok((id, key))
}

/// The key a connector uses on `user_id`'s account, made the first time they allow it.
/// Allowing the same connector again gives it the same key while that key is live.
pub async fn for_connector(pool: &PgPool, user_id: &str, client_id: &str, name: &str) -> anyhow::Result<String> {
    let live: Option<(String,)> = sqlx::query_as("SELECT id FROM api_keys WHERE user_id = $1 AND connect_client_id = $2 AND revoked_at IS NULL ORDER BY created_at LIMIT 1")
        .bind(user_id)
        .bind(client_id)
        .fetch_optional(pool)
        .await?;
    if let Some((id,)) = live {
        return Ok(id);
    }
    let (id, _) = create_for_user(pool, user_id, name).await?;
    sqlx::query("UPDATE api_keys SET connect_client_id = $2 WHERE id = $1").bind(&id).bind(client_id).execute(pool).await?;
    Ok(id)
}

pub async fn list_for_user(pool: &PgPool, user_id: &str) -> anyhow::Result<Vec<OwnedKey>> {
    Ok(sqlx::query_as(
        r#"SELECT id, name, to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
                  (SELECT to_char(MAX(b.started_at) AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') FROM browser_sessions b WHERE b.api_key_id = api_keys.id) AS last_used_at
           FROM api_keys WHERE user_id = $1 AND revoked_at IS NULL ORDER BY api_keys.created_at"#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?)
}

pub async fn revoke_for_user(pool: &PgPool, user_id: &str, id: &str) -> anyhow::Result<bool> {
    let done = sqlx::query("UPDATE api_keys SET revoked_at = NOW() WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL").bind(id).bind(user_id).execute(pool).await?;
    Ok(done.rows_affected() == 1)
}

/// The user a key belongs to. None for a key made with the CLI.
pub async fn owner(pool: &PgPool, id: &str) -> anyhow::Result<Option<String>> {
    let row: Option<(Option<String>,)> = sqlx::query_as("SELECT user_id FROM api_keys WHERE id = $1").bind(id).fetch_optional(pool).await?;
    Ok(row.and_then(|r| r.0))
}
