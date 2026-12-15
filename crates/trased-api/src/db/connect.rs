//! A connector's request to be connected, kept while the person signs in and approves it.
//!
//! The browser only ever holds a random id for the request, and after sign-in a second
//! random value that only the signed-in browser is given. Both are stored as hashes, and
//! what the request asks for is read from here, never from the browser.

use sqlx::PgPool;

use super::api_keys::hash;
use super::generate_id;

/// How long a request waits for the sign-in, and then for the answer.
const MINUTES: i32 = 10;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Pending {
    pub client_id: String,
    pub redirect_uri: String,
    pub state: Option<String>,
    pub code_challenge: String,
    pub user_id: Option<String>,
}

const COLUMNS: &str = "client_id, redirect_uri, state, code_challenge, user_id";

fn secret() -> String {
    generate_id() + &generate_id() + &generate_id()
}

/// Keeps a request and returns the id the browser carries for it.
pub async fn start(pool: &PgPool, client_id: &str, redirect_uri: &str, state: Option<&str>, code_challenge: &str) -> anyhow::Result<String> {
    sqlx::query("DELETE FROM connect_requests WHERE expires_at < NOW()").execute(pool).await?;
    let id = secret();
    sqlx::query(
        "INSERT INTO connect_requests (id_hash, client_id, redirect_uri, state, code_challenge, expires_at)
         VALUES ($1, $2, $3, $4, $5, NOW() + make_interval(mins => $6))",
    )
    .bind(hash(&id))
    .bind(client_id)
    .bind(redirect_uri)
    .bind(state)
    .bind(code_challenge)
    .bind(MINUTES)
    .execute(pool)
    .await?;
    Ok(id)
}

/// A request nobody has signed in for yet, by the hash of its id.
pub async fn waiting(pool: &PgPool, id_hash: &str) -> anyhow::Result<Option<Pending>> {
    Ok(sqlx::query_as(&format!("SELECT {COLUMNS} FROM connect_requests WHERE id_hash = $1 AND user_id IS NULL AND expires_at > NOW()"))
        .bind(id_hash)
        .fetch_optional(pool)
        .await?)
}

/// Records who signed in for a request, once. Returns the value that opens its approval
/// page: from here on the request's first id opens nothing.
pub async fn signed_in(pool: &PgPool, id_hash: &str, user_id: &str) -> anyhow::Result<Option<String>> {
    let grant = secret();
    let done = sqlx::query(
        "UPDATE connect_requests SET user_id = $2, grant_hash = $3, expires_at = NOW() + make_interval(mins => $4)
         WHERE id_hash = $1 AND user_id IS NULL AND expires_at > NOW()",
    )
    .bind(id_hash)
    .bind(user_id)
    .bind(hash(&grant))
    .bind(MINUTES)
    .execute(pool)
    .await?;
    Ok((done.rows_affected() == 1).then_some(grant))
}

/// The request an approval page is for.
pub async fn to_approve(pool: &PgPool, grant: &str) -> anyhow::Result<Option<Pending>> {
    Ok(sqlx::query_as(&format!("SELECT {COLUMNS} FROM connect_requests WHERE grant_hash = $1 AND user_id IS NOT NULL AND expires_at > NOW()"))
        .bind(hash(grant))
        .fetch_optional(pool)
        .await?)
}

/// Spends a request on its answer. It can be answered once.
pub async fn answer(pool: &PgPool, grant: &str) -> anyhow::Result<Option<Pending>> {
    Ok(sqlx::query_as(&format!("DELETE FROM connect_requests WHERE grant_hash = $1 AND user_id IS NOT NULL AND expires_at > NOW() RETURNING {COLUMNS}"))
        .bind(hash(grant))
        .fetch_optional(pool)
        .await?)
}
