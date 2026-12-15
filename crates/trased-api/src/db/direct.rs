//! What a session's direct connection writes down, beside the session's own row: the secret
//! in its connection address, and whether anything has ever connected that way.
//!
//! Both live on the session's row in `live_sessions`, so they are there for whichever run of
//! the server has the session and go when the session closes.

use sha2::{Digest, Sha256};
use sqlx::PgPool;

/// How a connection secret starts, so one is recognised wherever it turns up.
pub const PREFIX: &str = "cdp_";

pub fn hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// A new secret for a session's connection address.
pub fn generate() -> String {
    format!("{PREFIX}{}{}", super::generate_id(), super::generate_id())
}

/// Keeps the secret's hash on the session. False when the session is not written down, so it has no address to hand out.
pub async fn set_token(pool: &PgPool, id: &str, token: &str) -> anyhow::Result<bool> {
    let done = sqlx::query("UPDATE live_sessions SET connect_hash = $2 WHERE id = $1").bind(id).bind(hash(token)).execute(pool).await?;
    Ok(done.rows_affected() == 1)
}

/// The API key that owns the session `token` is the connection secret of, if it is.
pub async fn key_for_token(pool: &PgPool, id: &str, token: &str) -> anyhow::Result<Option<String>> {
    if !token.starts_with(PREFIX) || token.len() > 128 {
        return Ok(None);
    }
    Ok(sqlx::query_as::<_, (String,)>("SELECT key_id FROM live_sessions WHERE id = $1 AND connect_hash = $2").bind(id).bind(hash(token)).fetch_optional(pool).await?.map(|(k,)| k))
}

/// Notes that the session has been driven directly. It stays noted for the life of the session.
/// True the first time.
pub async fn attach(pool: &PgPool, id: &str) -> anyhow::Result<bool> {
    let done = sqlx::query("UPDATE live_sessions SET direct_at = NOW() WHERE id = $1 AND direct_at IS NULL").bind(id).execute(pool).await?;
    Ok(done.rows_affected() == 1)
}

/// Whether the session has ever been driven directly.
pub async fn attached(pool: &PgPool, id: &str) -> anyhow::Result<bool> {
    Ok(sqlx::query_as::<_, (bool,)>("SELECT direct_at IS NOT NULL FROM live_sessions WHERE id = $1").bind(id).fetch_optional(pool).await?.is_some_and(|(yes,)| yes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_long_and_only_its_hash_is_comparable() {
        let (a, b) = (generate(), generate());
        assert!(a.starts_with(PREFIX) && a.len() >= 36);
        assert_ne!(a, b);
        assert_eq!(hash(&a), hash(&a));
        assert_ne!(hash(&a), hash(&b));
        assert!(!hash(&a).contains(&a[PREFIX.len()..]));
    }
}
