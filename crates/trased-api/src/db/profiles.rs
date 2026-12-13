//! Saved browser profiles: the cookies and site storage a session ended with,
//! kept under a name so the next session with that name starts signed in.

use serde_json::Value;
use sqlx::PgPool;

/// The most profiles one owner keeps.
pub const MAX: i64 = 50;

/// Whose profiles these are: the account, or the key itself for a key with no account.
pub fn owner_of(user: Option<&str>, key_id: &str) -> String {
    user.map(str::to_string).unwrap_or_else(|| format!("key:{key_id}"))
}

/// A profile's name: letters, digits, dash and underscore, up to 64.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub async fn load(pool: &PgPool, owner: &str, name: &str) -> anyhow::Result<Option<Value>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT state FROM profiles WHERE owner = $1 AND name = $2").bind(owner).bind(name).fetch_optional(pool).await?;
    Ok(match row {
        Some((state,)) => Some(serde_json::from_str(&state)?),
        None => None,
    })
}

pub async fn save(pool: &PgPool, owner: &str, name: &str, state: &Value) -> anyhow::Result<()> {
    let cookies = state["cookies"].as_array().map(Vec::len).unwrap_or(0) as i32;
    sqlx::query(
        "INSERT INTO profiles (owner, name, state, cookies, updated_at) VALUES ($1, $2, $3, $4, NOW())
         ON CONFLICT (owner, name) DO UPDATE SET state = EXCLUDED.state, cookies = EXCLUDED.cookies, updated_at = NOW()",
    )
    .bind(owner)
    .bind(name)
    .bind(state.to_string())
    .bind(cookies)
    .execute(pool)
    .await?;
    Ok(())
}

/// The owner's profiles, newest first, without their contents.
pub async fn list(pool: &PgPool, owner: &str) -> anyhow::Result<Value> {
    let (text,): (String,) = sqlx::query_as(
        "SELECT COALESCE(json_agg(p), '[]'::json)::text FROM (
            SELECT name, cookies, to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at,
                   to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS updated_at
            FROM profiles WHERE owner = $1 ORDER BY updated_at DESC
        ) p",
    )
    .bind(owner)
    .fetch_one(pool)
    .await?;
    Ok(serde_json::from_str(&text)?)
}

pub async fn delete(pool: &PgPool, owner: &str, name: &str) -> anyhow::Result<bool> {
    Ok(sqlx::query("DELETE FROM profiles WHERE owner = $1 AND name = $2").bind(owner).bind(name).execute(pool).await?.rows_affected() > 0)
}

pub async fn count(pool: &PgPool, owner: &str) -> anyhow::Result<i64> {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM profiles WHERE owner = $1").bind(owner).fetch_one(pool).await?;
    Ok(n)
}
