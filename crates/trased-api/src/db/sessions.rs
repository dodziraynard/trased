//! Session tokens: what a connected app holds in place of an API key. One works
//! on the REST API and on `/mcp` alike, until its key is revoked.

use rand::RngCore;
use sqlx::PgPool;

use super::api_keys::hash;

pub const PREFIX: &str = "trss_";

/// Issues a session token for `api_key_id`. Only its hash is stored. It works
/// until the key is revoked.
pub async fn issue(pool: &PgPool, api_key_id: &str, client_id: Option<&str>) -> anyhow::Result<String> {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let token = format!("{PREFIX}{}", hex::encode(bytes));
    sqlx::query("INSERT INTO sessions (token_hash, api_key_id, client_id, created_at) VALUES ($1, $2, $3, NOW())")
        .bind(hash(&token))
        .bind(api_key_id)
        .bind(client_id)
        .execute(pool)
        .await?;
    Ok(token)
}

/// The API key a session token stands for, while that key is live.
pub async fn key_for_token(pool: &PgPool, token: &str) -> anyhow::Result<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT k.id FROM sessions t JOIN api_keys k ON k.id = t.api_key_id
         WHERE t.token_hash = $1 AND k.revoked_at IS NULL",
    )
    .bind(hash(token))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| r.0))
}
