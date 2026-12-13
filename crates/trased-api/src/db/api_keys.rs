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
