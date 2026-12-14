//! The vault's logins: a site, a username, and the password sealed by the
//! vault. A login belongs to an account. Each has a list of the API keys
//! (the agents) allowed to use it, and a key that is not on the list gets
//! nothing. Nothing here returns a password to a caller; only the browser
//! layer opens one, to type it into the page it belongs to.

use serde_json::Value;
use sqlx::PgPool;

use crate::vault::Vault;

/// Where a login's secret is sealed: moving it to another row makes it unreadable.
fn place(site: &str, username: &str) -> String {
    format!("logins/{site}/{username}")
}

/// A stored login, opened.
pub struct Login {
    pub username: String,
    pub password: String,
}

/// The usernames a key may sign in with on a site, most recently used first.
pub async fn usernames_for(pool: &PgPool, owner: &str, site: &str, key_id: &str) -> anyhow::Result<Vec<String>> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT l.username FROM logins l JOIN login_access a ON a.owner = l.owner AND a.site = l.site AND a.username = l.username
         WHERE l.owner = $1 AND l.site = $2 AND a.key_id = $3 ORDER BY l.last_used_at DESC NULLS LAST, l.updated_at DESC",
    )
    .bind(owner)
    .bind(site)
    .bind(key_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

/// Whether the account holds any login for a site, whoever may use it.
pub async fn any_for_site(pool: &PgPool, owner: &str, site: &str) -> anyhow::Result<bool> {
    let (found,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM logins WHERE owner = $1 AND site = $2)").bind(owner).bind(site).fetch_one(pool).await?;
    Ok(found)
}

pub async fn exists(pool: &PgPool, owner: &str, site: &str, username: &str) -> anyhow::Result<bool> {
    let (found,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM logins WHERE owner = $1 AND site = $2 AND username = $3)").bind(owner).bind(site).bind(username).fetch_one(pool).await?;
    Ok(found)
}

/// Whether a key is on a login's access list.
pub async fn allowed(pool: &PgPool, owner: &str, site: &str, username: &str, key_id: &str) -> anyhow::Result<bool> {
    let (found,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM login_access WHERE owner = $1 AND site = $2 AND username = $3 AND key_id = $4)")
        .bind(owner)
        .bind(site)
        .bind(username)
        .bind(key_id)
        .fetch_one(pool)
        .await?;
    Ok(found)
}

/// Opens one login for a key that is on its list, and marks it used by that key.
pub async fn open(pool: &PgPool, vault: &Vault, owner: &str, site: &str, username: &str, key_id: &str) -> anyhow::Result<Option<Login>> {
    if !allowed(pool, owner, site, username, key_id).await? {
        return Ok(None);
    }
    let row: Option<(Vec<u8>,)> = sqlx::query_as("SELECT secret_sealed FROM logins WHERE owner = $1 AND site = $2 AND username = $3").bind(owner).bind(site).bind(username).fetch_optional(pool).await?;
    let Some((sealed,)) = row else { return Ok(None) };
    let password = String::from_utf8(vault.open(pool, owner, &place(site, username), &sealed).await?)?;
    sqlx::query("UPDATE logins SET last_used_at = NOW(), last_used_by = $4 WHERE owner = $1 AND site = $2 AND username = $3").bind(owner).bind(site).bind(username).bind(key_id).execute(pool).await?;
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

/// Stores a generated password before it is typed, so one the site accepts is never lost, and puts
/// the key that made it on its access list. A password that was stored but never used to sign in
/// gives way to the new one and is kept beside it, in case the site did accept it.
pub async fn store(pool: &PgPool, vault: &Vault, owner: &str, site: &str, username: &str, password: &str, key_id: &str) -> anyhow::Result<Stored> {
    let existing: Option<(bool,)> = sqlx::query_as("SELECT last_used_at IS NOT NULL OR source = 'saved' FROM logins WHERE owner = $1 AND site = $2 AND username = $3").bind(owner).bind(site).bind(username).fetch_optional(pool).await?;
    if existing == Some((true,)) {
        return Ok(Stored::InUse);
    }
    let sealed = vault.seal(pool, owner, &place(site, username), password.as_bytes()).await?;
    sqlx::query(
        "INSERT INTO logins (owner, site, username, secret_sealed, source) VALUES ($1, $2, $3, $4, 'generated')
         ON CONFLICT (owner, site, username) DO UPDATE SET previous_sealed = logins.secret_sealed, secret_sealed = EXCLUDED.secret_sealed, updated_at = NOW()",
    )
    .bind(owner)
    .bind(site)
    .bind(username)
    .bind(sealed)
    .execute(pool)
    .await?;
    grant(pool, owner, site, username, key_id).await?;
    Ok(if existing.is_some() { Stored::Replaced } else { Stored::New })
}

/// Stores a login its owner typed in. One already there for the same site and username is replaced, and kept as the previous one.
pub async fn save_given(pool: &PgPool, vault: &Vault, owner: &str, site: &str, username: &str, password: &str) -> anyhow::Result<()> {
    let sealed = vault.seal(pool, owner, &place(site, username), password.as_bytes()).await?;
    sqlx::query(
        "INSERT INTO logins (owner, site, username, secret_sealed, source) VALUES ($1, $2, $3, $4, 'saved')
         ON CONFLICT (owner, site, username) DO UPDATE SET previous_sealed = logins.secret_sealed, secret_sealed = EXCLUDED.secret_sealed, source = 'saved', updated_at = NOW()",
    )
    .bind(owner)
    .bind(site)
    .bind(username)
    .bind(sealed)
    .execute(pool)
    .await?;
    Ok(())
}

/// Puts one key on a login's access list.
pub async fn grant(pool: &PgPool, owner: &str, site: &str, username: &str, key_id: &str) -> anyhow::Result<()> {
    sqlx::query("INSERT INTO login_access (owner, site, username, key_id) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING").bind(owner).bind(site).bind(username).bind(key_id).execute(pool).await?;
    Ok(())
}

/// Makes a login's access list exactly the given keys. Only the account's own live keys count; anything else in the list is dropped.
pub async fn set_access(pool: &PgPool, user_id: &str, site: &str, username: &str, key_ids: &[String]) -> anyhow::Result<bool> {
    let mut tx = pool.begin().await?;
    let (found,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM logins WHERE owner = $1 AND site = $2 AND username = $3)").bind(user_id).bind(site).bind(username).fetch_one(&mut *tx).await?;
    if !found {
        return Ok(false);
    }
    sqlx::query("DELETE FROM login_access WHERE owner = $1 AND site = $2 AND username = $3").bind(user_id).bind(site).bind(username).execute(&mut *tx).await?;
    sqlx::query(
        "INSERT INTO login_access (owner, site, username, key_id)
         SELECT $1, $2, $3, k.id FROM api_keys k WHERE k.user_id = $1 AND k.revoked_at IS NULL AND k.id = ANY($4)",
    )
    .bind(user_id)
    .bind(site)
    .bind(username)
    .bind(key_ids)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// An account's logins, without their passwords: who may use each, and who last did.
pub async fn list(pool: &PgPool, owner: &str) -> anyhow::Result<Value> {
    let (text,): (String,) = sqlx::query_as(
        "SELECT COALESCE(json_agg(l), '[]'::json)::text FROM (
            SELECT g.site, g.username, g.source,
                   to_char(g.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at,
                   to_char(g.last_used_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS last_used_at,
                   (SELECT json_build_object('id', k.id, 'name', k.name) FROM api_keys k WHERE k.id = g.last_used_by) AS last_used_by,
                   COALESCE((SELECT json_agg(a.key_id ORDER BY a.granted_at) FROM login_access a JOIN api_keys k ON k.id = a.key_id AND k.revoked_at IS NULL
                             WHERE a.owner = g.owner AND a.site = g.site AND a.username = g.username), '[]'::json) AS access
            FROM logins g WHERE g.owner = $1 ORDER BY g.site, g.username
        ) l",
    )
    .bind(owner)
    .fetch_one(pool)
    .await?;
    Ok(serde_json::from_str(&text)?)
}

/// The logins one key may use: where and for whom. Never a password.
pub async fn list_for_key(pool: &PgPool, owner: &str, key_id: &str) -> anyhow::Result<Value> {
    let (text,): (String,) = sqlx::query_as(
        "SELECT COALESCE(json_agg(l), '[]'::json)::text FROM (
            SELECT g.site, g.username, g.source,
                   to_char(g.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at,
                   to_char(g.last_used_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS last_used_at
            FROM logins g JOIN login_access a ON a.owner = g.owner AND a.site = g.site AND a.username = g.username
            WHERE g.owner = $1 AND a.key_id = $2 ORDER BY g.site, g.username
        ) l",
    )
    .bind(owner)
    .bind(key_id)
    .fetch_one(pool)
    .await?;
    Ok(serde_json::from_str(&text)?)
}

/// The account's agents: its live API keys, each with the apps connected through it.
pub async fn agents(pool: &PgPool, user_id: &str) -> anyhow::Result<Value> {
    let (text,): (String,) = sqlx::query_as(
        "SELECT COALESCE(json_agg(a), '[]'::json)::text FROM (
            SELECT k.id, k.name,
                   COALESCE((SELECT json_agg(DISTINCT c.name) FROM sessions s JOIN oauth_clients c ON c.id = s.client_id
                             WHERE s.api_key_id = k.id AND c.name IS NOT NULL AND c.name <> ''), '[]'::json) AS apps
            FROM api_keys k WHERE k.user_id = $1 AND k.revoked_at IS NULL ORDER BY k.created_at
        ) a",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok(serde_json::from_str(&text)?)
}

pub async fn delete(pool: &PgPool, owner: &str, site: &str, username: &str) -> anyhow::Result<bool> {
    sqlx::query("DELETE FROM login_access WHERE owner = $1 AND site = $2 AND username = $3").bind(owner).bind(site).bind(username).execute(pool).await?;
    Ok(sqlx::query("DELETE FROM logins WHERE owner = $1 AND site = $2 AND username = $3").bind(owner).bind(site).bind(username).execute(pool).await?.rows_affected() > 0)
}

/// How many logins an account holds.
pub async fn count(pool: &PgPool, owner: &str) -> anyhow::Result<i64> {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM logins WHERE owner = $1").bind(owner).fetch_one(pool).await?;
    Ok(n)
}

/// Records that a login was created, filled, refused, saved, shared or deleted, and by which key. Never the password.
pub async fn record(pool: &PgPool, owner: &str, site: &str, action: &str, session: Option<&str>, key_id: Option<&str>) {
    let done = sqlx::query("INSERT INTO credential_events (owner, profile, site, action, session_id, key_id) VALUES ($1, '', $2, $3, $4, $5)")
        .bind(owner)
        .bind(site)
        .bind(action)
        .bind(session)
        .bind(key_id)
        .execute(pool)
        .await;
    if let Err(e) = done {
        tracing::warn!(error = %e, "login event not recorded");
    }
}

/// Moves logins from the first, per-profile table into the vault. Each keeps working for the
/// keys that could use it before: every live key of its account. Returns how many moved.
/// A row that can't be opened with this vault key is left where it is.
pub async fn move_old(pool: &PgPool, vault: &Vault) -> anyhow::Result<usize> {
    let (old,): (bool,) = sqlx::query_as("SELECT to_regclass('credentials') IS NOT NULL").fetch_one(pool).await?;
    if !old {
        return Ok(0);
    }
    let rows: Vec<(String, String, String, String, Vec<u8>, String)> = sqlx::query_as("SELECT owner, profile, site, username, secret_sealed, source FROM credentials ORDER BY updated_at").fetch_all(pool).await?;
    let mut moved = 0;
    for (owner, profile, site, username, sealed, source) in rows {
        let Ok(password) = vault.open(pool, &owner, &format!("credentials/{profile}/{site}/{username}"), &sealed).await else { continue };
        let resealed = vault.seal(pool, &owner, &place(&site, &username), &password).await?;
        sqlx::query("INSERT INTO logins (owner, site, username, secret_sealed, source) VALUES ($1, $2, $3, $4, $5) ON CONFLICT (owner, site, username) DO NOTHING")
            .bind(&owner)
            .bind(&site)
            .bind(&username)
            .bind(resealed)
            .bind(&source)
            .execute(pool)
            .await?;
        match owner.strip_prefix("key:") {
            Some(key_id) => grant(pool, &owner, &site, &username, key_id).await?,
            None => {
                sqlx::query("INSERT INTO login_access (owner, site, username, key_id) SELECT $1, $2, $3, k.id FROM api_keys k WHERE k.user_id = $1 AND k.revoked_at IS NULL ON CONFLICT DO NOTHING")
                    .bind(&owner)
                    .bind(&site)
                    .bind(&username)
                    .execute(pool)
                    .await?;
            }
        }
        sqlx::query("DELETE FROM credentials WHERE owner = $1 AND profile = $2 AND site = $3 AND username = $4").bind(&owner).bind(&profile).bind(&site).bind(&username).execute(pool).await?;
        moved += 1;
    }
    Ok(moved)
}
