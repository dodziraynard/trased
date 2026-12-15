//! Hand-offs: the times an agent asked a person to take over a browser, to
//! sign in to something only they can. The link's token is stored hashed.
//!
//! Most go to the account that owns the key. A guest hand-off goes to someone
//! with no account here: a product's own customer. Its link opens for whoever
//! holds it, so it is bound to the first browser that opens it, and that
//! browser's pass is stored hashed too.

use sha2::{Digest, Sha256};
use sqlx::PgPool;

pub fn hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub struct Handoff {
    pub id: String,
    /// The account the session belongs to. For the owner's link, the only account that may open it.
    pub owner: String,
    pub session_id: String,
    pub key_id: String,
    pub reason: String,
    pub ended: bool,
    /// A link for someone without an account.
    pub guest: bool,
    /// The sites that may show a guest link inside a frame of theirs.
    pub embed_origins: Vec<String>,
    /// A line from whoever made the guest link, for the person opening it.
    pub label: String,
    /// The first browser to open a guest link has been given its pass.
    pub bound: bool,
}

/// What makes a hand-off a guest's: how long the link may be opened, where it may be framed, and what it says.
pub struct GuestLink<'a> {
    pub open_for_seconds: u64,
    pub embed_origins: &'a [String],
    pub label: &'a str,
}

pub async fn create(pool: &PgPool, id: &str, token: &str, owner: &str, session_id: &str, key_id: &str, reason: &str, guest: Option<&GuestLink<'_>>) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO handoffs (id, token_hash, owner, session_id, key_id, reason, guest, expires_at, embed_origins, label)
         VALUES ($1, $2, $3, $4, $5, $6, $7, CASE WHEN $7 THEN NOW() + make_interval(secs => $8) END, $9, $10)",
    )
    .bind(id)
    .bind(hash(token))
    .bind(owner)
    .bind(session_id)
    .bind(key_id)
    .bind(reason)
    .bind(guest.is_some())
    .bind(guest.map(|g| g.open_for_seconds as f64).unwrap_or(0.0))
    .bind(guest.map(|g| g.embed_origins.join(" ")).unwrap_or_default())
    .bind(guest.map(|g| g.label).unwrap_or_default())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn by_token(pool: &PgPool, token: &str) -> anyhow::Result<Option<Handoff>> {
    let row: Option<(String, String, String, String, String, bool, bool, String, String, bool)> = sqlx::query_as(
        "SELECT id, owner, session_id, key_id, reason, ended_at IS NOT NULL, guest, embed_origins, label, viewer_hash IS NOT NULL FROM handoffs WHERE token_hash = $1",
    )
    .bind(hash(token))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id, owner, session_id, key_id, reason, ended, guest, origins, label, bound)| Handoff {
        id,
        owner,
        session_id,
        key_id,
        reason,
        ended,
        guest,
        embed_origins: origins.split_whitespace().map(str::to_string).collect(),
        label,
        bound,
    }))
}

/// Gives a guest link to the first browser that asks: true when `pass` is now the one that opens it.
/// A link already given to a browser is not given again.
pub async fn bind_viewer(pool: &PgPool, id: &str, pass: &str) -> anyhow::Result<bool> {
    let bound = sqlx::query("UPDATE handoffs SET viewer_hash = $2 WHERE id = $1 AND guest AND viewer_hash IS NULL AND ended_at IS NULL").bind(id).bind(hash(pass)).execute(pool).await?;
    Ok(bound.rows_affected() == 1)
}

/// Whether `pass` is the one the guest link was bound to.
pub async fn viewer_is(pool: &PgPool, id: &str, pass: &str) -> anyhow::Result<bool> {
    let found: Option<(i32,)> = sqlx::query_as("SELECT 1 FROM handoffs WHERE id = $1 AND guest AND viewer_hash = $2").bind(id).bind(hash(pass)).fetch_optional(pool).await?;
    Ok(found.is_some())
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
