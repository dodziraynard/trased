//! Hand-offs: the times an agent asked its person to take over a browser, to
//! sign in to something only they can. The link's token is stored hashed.

use sha2::{Digest, Sha256};
use sqlx::PgPool;

pub fn hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub struct Handoff {
    pub id: String,
    /// The account that may open the link.
    pub owner: String,
    pub session_id: String,
    pub key_id: String,
    pub reason: String,
    pub ended: bool,
}

pub async fn create(pool: &PgPool, id: &str, token: &str, owner: &str, session_id: &str, key_id: &str, reason: &str) -> anyhow::Result<()> {
    sqlx::query("INSERT INTO handoffs (id, token_hash, owner, session_id, key_id, reason) VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(id)
        .bind(hash(token))
        .bind(owner)
        .bind(session_id)
        .bind(key_id)
        .bind(reason)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn by_token(pool: &PgPool, token: &str) -> anyhow::Result<Option<Handoff>> {
    let row: Option<(String, String, String, String, String, bool)> =
        sqlx::query_as("SELECT id, owner, session_id, key_id, reason, ended_at IS NOT NULL FROM handoffs WHERE token_hash = $1").bind(hash(token)).fetch_optional(pool).await?;
    Ok(row.map(|(id, owner, session_id, key_id, reason, ended)| Handoff { id, owner, session_id, key_id, reason, ended }))
}

pub async fn opened(pool: &PgPool, id: &str) {
    let _ = sqlx::query("UPDATE handoffs SET opened_at = COALESCE(opened_at, NOW()) WHERE id = $1").bind(id).execute(pool).await;
}

/// Records how a hand-off ended. The first ending recorded stands.
pub async fn finish(pool: &PgPool, id: &str, outcome: &str) {
    let done = sqlx::query("UPDATE handoffs SET ended_at = NOW(), outcome = $2 WHERE id = $1 AND ended_at IS NULL").bind(id).bind(outcome).execute(pool).await;
    if let Err(e) = done {
        tracing::warn!(error = %e, "hand-off ending not recorded");
    }
}

/// Ends the records of hand-offs whose sessions are gone, after a restart.
pub async fn close_orphans(pool: &PgPool) -> anyhow::Result<u64> {
    Ok(sqlx::query("UPDATE handoffs SET ended_at = NOW(), outcome = 'session closed' WHERE ended_at IS NULL").execute(pool).await?.rows_affected())
}
