//! Saved browser profiles: the cookies and site storage a session ended with,
//! kept under a name so the next session with that name starts signed in.

use serde_json::Value;
use sqlx::PgPool;

use crate::vault::Vault;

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

fn place(name: &str) -> String {
    format!("profiles/{name}")
}

/// A saved profile. One stored before the vault key was set is sealed as it is read.
pub async fn load(pool: &PgPool, vault: Option<&Vault>, owner: &str, name: &str) -> anyhow::Result<Option<Value>> {
    let row: Option<(Option<String>, Option<Vec<u8>>)> =
        sqlx::query_as("SELECT state, state_sealed FROM profiles WHERE owner = $1 AND name = $2").bind(owner).bind(name).fetch_optional(pool).await?;
    Ok(match row {
        None => None,
        Some((_, Some(sealed))) => {
            let vault = vault.ok_or_else(|| anyhow::anyhow!("this profile is encrypted and TRASED_VAULT_KEY is not set"))?;
            Some(serde_json::from_slice(&vault.open(pool, owner, &place(name), &sealed).await?)?)
        }
        Some((Some(plain), None)) => {
            let state: Value = serde_json::from_str(&plain)?;
            if vault.is_some() {
                save(pool, vault, owner, name, &state).await?;
            }
            Some(state)
        }
        Some((None, None)) => None,
    })
}

/// Stores a profile: sealed when there is a vault, as plain JSON when there is not.
pub async fn save(pool: &PgPool, vault: Option<&Vault>, owner: &str, name: &str, state: &Value) -> anyhow::Result<()> {
    let cookies = state["cookies"].as_array().map(Vec::len).unwrap_or(0) as i32;
    let (plain, sealed) = match vault {
        Some(vault) => (None, Some(vault.seal(pool, owner, &place(name), state.to_string().as_bytes()).await?)),
        None => (Some(state.to_string()), None),
    };
    sqlx::query(
        "INSERT INTO profiles (owner, name, state, state_sealed, cookies, updated_at) VALUES ($1, $2, $3, $4, $5, NOW())
         ON CONFLICT (owner, name) DO UPDATE SET state = EXCLUDED.state, state_sealed = EXCLUDED.state_sealed, cookies = EXCLUDED.cookies, updated_at = NOW()",
    )
    .bind(owner)
    .bind(name)
    .bind(plain)
    .bind(sealed)
    .bind(cookies)
    .execute(pool)
    .await?;
    Ok(())
}

/// Makes an empty profile if there is none by that name. Returns false when the owner already has as many as an account keeps.
pub async fn ensure(pool: &PgPool, vault: Option<&Vault>, owner: &str, name: &str) -> anyhow::Result<bool> {
    let (exists,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM profiles WHERE owner = $1 AND name = $2)").bind(owner).bind(name).fetch_one(pool).await?;
    if exists {
        return Ok(true);
    }
    if count(pool, owner).await? >= MAX {
        return Ok(false);
    }
    save(pool, vault, owner, name, &serde_json::json!({ "cookies": [], "storage": {} })).await?;
    Ok(true)
}

/// Seals every profile still stored as plain JSON. Returns how many it sealed.
pub async fn seal_all(pool: &PgPool, vault: &Vault) -> anyhow::Result<usize> {
    let rows: Vec<(String, String, String)> = sqlx::query_as("SELECT owner, name, state FROM profiles WHERE state IS NOT NULL AND state_sealed IS NULL").fetch_all(pool).await?;
    for (owner, name, plain) in &rows {
        let sealed = vault.seal(pool, owner, &place(name), plain.as_bytes()).await?;
        // Only if a session has not saved it again in the meantime.
        sqlx::query("UPDATE profiles SET state = NULL, state_sealed = $3 WHERE owner = $1 AND name = $2 AND state = $4").bind(owner).bind(name).bind(sealed).bind(plain).execute(pool).await?;
    }
    Ok(rows.len())
}

/// How many profiles are stored sealed, and how many as plain JSON.
pub async fn sealed_counts(pool: &PgPool) -> anyhow::Result<(i64, i64)> {
    Ok(sqlx::query_as("SELECT COUNT(*) FILTER (WHERE state_sealed IS NOT NULL), COUNT(*) FILTER (WHERE state_sealed IS NULL) FROM profiles").fetch_one(pool).await?)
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
    super::credentials::delete_all(pool, owner, name).await?;
    Ok(sqlx::query("DELETE FROM profiles WHERE owner = $1 AND name = $2").bind(owner).bind(name).execute(pool).await?.rows_affected() > 0)
}

pub async fn count(pool: &PgPool, owner: &str) -> anyhow::Result<i64> {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM profiles WHERE owner = $1").bind(owner).fetch_one(pool).await?;
    Ok(n)
}
