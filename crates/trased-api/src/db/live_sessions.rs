//! The open browser sessions, written down so the next run of the server can pick them up.
//!
//! A row is made before a session's browser is started and removed when the session closes.
//! `driver` is the server process that has the session in hand; a row with no driver, or one
//! whose driver has stopped saying it is alive, is there to be taken.

use sqlx::PgPool;

/// How long a server process may go without saying it is alive before its sessions are taken over.
pub const STALE_SECONDS: f64 = 8.0;

/// Why a session could not be written down.
pub enum Taken {
    /// Another session, here or in another process, has this browser.
    Slot,
    /// Another session is using this profile.
    Profile,
    Failed(anyhow::Error),
}

pub struct Claim<'a> {
    pub id: &'a str,
    pub key_id: &'a str,
    pub owner: Option<&'a str>,
    pub slot_url: &'a str,
    /// The launcher's id for the browser, in launcher mode. Not a secret: its token is had from the launcher.
    pub launcher_id: Option<&'a str>,
    pub viewport: (u32, u32),
    pub block_ads: bool,
    pub accept_cookie_banners: bool,
    pub profile: Option<&'a (String, String)>,
    /// False when the session could not be picked up by another run: it will hold things that can only be kept sealed, and there is no vault.
    pub restorable: bool,
    pub driver: &'a str,
}

/// Writes a session down before its browser starts. One row per browser and per profile, whoever asks.
pub async fn claim(pool: &PgPool, c: Claim<'_>) -> Result<(), Taken> {
    let done = sqlx::query(
        "INSERT INTO live_sessions (id, key_id, owner, slot_url, viewport_w, viewport_h, block_ads, accept_cookie_banners, profile_owner, profile_name, restorable, driver, launcher_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(c.id)
    .bind(c.key_id)
    .bind(c.owner)
    .bind(c.slot_url)
    .bind(c.viewport.0 as i32)
    .bind(c.viewport.1 as i32)
    .bind(c.block_ads)
    .bind(c.accept_cookie_banners)
    .bind(c.profile.map(|p| p.0.as_str()))
    .bind(c.profile.map(|p| p.1.as_str()))
    .bind(c.restorable)
    .bind(c.driver)
    .bind(c.launcher_id)
    .execute(pool)
    .await;
    match done {
        Ok(_) => Ok(()),
        Err(sqlx::Error::Database(e)) if e.constraint() == Some("live_sessions_slot_url_key") => Err(Taken::Slot),
        Err(sqlx::Error::Database(e)) if e.constraint() == Some("idx_live_sessions_profile") => Err(Taken::Profile),
        Err(e) => Err(Taken::Failed(e.into())),
    }
}

/// The session's page exists: from here it can be picked up again.
pub async fn opened(pool: &PgPool, id: &str, target_id: &str) -> anyhow::Result<()> {
    sqlx::query("UPDATE live_sessions SET target_id = $2, last_used_at = NOW() WHERE id = $1").bind(id).bind(target_id).execute(pool).await?;
    Ok(())
}

/// Keeps what the session holds: `sealed` is its passwords and its profile's storage, sealed by the vault.
pub async fn keep(pool: &PgPool, id: &str, sealed: Option<&[u8]>, restorable: bool, idle_for: std::time::Duration) -> anyhow::Result<()> {
    sqlx::query("UPDATE live_sessions SET sealed = $2, restorable = $3, last_used_at = NOW() - make_interval(secs => $4) WHERE id = $1")
        .bind(id)
        .bind(sealed)
        .bind(restorable)
        .bind(idle_for.as_secs_f64())
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn used(pool: &PgPool, id: &str) {
    let _ = sqlx::query("UPDATE live_sessions SET last_used_at = NOW() WHERE id = $1").bind(id).execute(pool).await;
}

pub async fn forget(pool: &PgPool, id: &str) {
    if let Err(e) = sqlx::query("DELETE FROM live_sessions WHERE id = $1").bind(id).execute(pool).await {
        tracing::warn!(session = id, error = %e, "session record not removed");
    }
}

/// How many sessions an account has open, in every server process.
pub async fn open_for(pool: &PgPool, owner: &str) -> anyhow::Result<i64> {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM live_sessions WHERE owner = $1").bind(owner).fetch_one(pool).await?;
    Ok(n)
}

// ---- which process has what

/// Says this process is alive.
pub async fn beat(pool: &PgPool, me: &str) -> anyhow::Result<()> {
    sqlx::query("INSERT INTO api_instances (id, seen_at) VALUES ($1, NOW()) ON CONFLICT (id) DO UPDATE SET seen_at = NOW()").bind(me).execute(pool).await?;
    // Processes that died without saying goodbye leave a row behind; nothing reads one this old.
    sqlx::query("DELETE FROM api_instances WHERE seen_at < NOW() - INTERVAL '10 minutes'").execute(pool).await?;
    Ok(())
}

/// This process is going: what it had is free to take, at once.
pub async fn retire(pool: &PgPool, me: &str) {
    let _ = sqlx::query("UPDATE live_sessions SET driver = NULL WHERE driver = $1").bind(me).execute(pool).await;
    let _ = sqlx::query("DELETE FROM api_instances WHERE id = $1").bind(me).execute(pool).await;
}

/// Lets go of one session, for another process to take.
pub async fn let_go(pool: &PgPool, id: &str, me: &str) {
    let _ = sqlx::query("UPDATE live_sessions SET driver = NULL WHERE id = $1 AND driver = $2").bind(id).bind(me).execute(pool).await;
}

/// The ids of the sessions this process has.
pub async fn mine(pool: &PgPool, me: &str) -> anyhow::Result<Vec<String>> {
    Ok(sqlx::query_as::<_, (String,)>("SELECT id FROM live_sessions WHERE driver = $1").bind(me).fetch_all(pool).await?.into_iter().map(|(id,)| id).collect())
}

/// A row's driver is gone when it has none, or when the process named has stopped saying it is alive.
const DRIVERLESS: &str = "(l.driver IS NULL OR NOT EXISTS (SELECT 1 FROM api_instances i WHERE i.id = l.driver AND i.seen_at > NOW() - make_interval(secs => $1)))";

/// A session as written down, with how long ago it started and was last used.
#[derive(sqlx::FromRow)]
pub struct Row {
    pub id: String,
    pub key_id: String,
    pub owner: Option<String>,
    pub slot_url: String,
    pub launcher_id: Option<String>,
    pub target_id: Option<String>,
    pub viewport_w: i32,
    pub viewport_h: i32,
    pub block_ads: bool,
    pub accept_cookie_banners: bool,
    pub profile_owner: Option<String>,
    pub profile_name: Option<String>,
    pub sealed: Option<Vec<u8>>,
    pub restorable: bool,
    /// Seconds since the session's browser was taken. None when the session never finished opening.
    pub age: Option<f64>,
    /// Seconds since it was last used.
    pub idle: f64,
}

const ROW: &str = "l.id, l.key_id, l.owner, l.slot_url, l.launcher_id, l.target_id, l.viewport_w, l.viewport_h, l.block_ads, l.accept_cookie_banners, l.profile_owner, l.profile_name, l.sealed, l.restorable,
     (SELECT EXTRACT(EPOCH FROM (NOW() - b.started_at))::float8 FROM browser_sessions b WHERE b.id = l.id) AS age,
     EXTRACT(EPOCH FROM (NOW() - l.last_used_at))::float8 AS idle";

/// The ids of sessions nobody has in hand.
pub async fn adrift(pool: &PgPool) -> anyhow::Result<Vec<String>> {
    Ok(sqlx::query_as::<_, (String,)>(&format!("SELECT l.id FROM live_sessions l WHERE {DRIVERLESS} ORDER BY l.created_at")).bind(STALE_SECONDS).fetch_all(pool).await?.into_iter().map(|(id,)| id).collect())
}

/// Takes a session nobody has in hand. None when someone has it, or it is gone.
pub async fn take(pool: &PgPool, id: &str, me: &str) -> anyhow::Result<Option<Row>> {
    let taken = sqlx::query(&format!("UPDATE live_sessions l SET driver = $2 WHERE l.id = $3 AND {DRIVERLESS}")).bind(STALE_SECONDS).bind(me).bind(id).execute(pool).await?;
    if taken.rows_affected() == 0 {
        return Ok(None);
    }
    Ok(sqlx::query_as::<_, Row>(&format!("SELECT {ROW} FROM live_sessions l WHERE l.id = $1 AND l.driver = $2")).bind(id).bind(me).fetch_optional(pool).await?)
}

/// Where a session stands for a caller that does not have it: its key and whether its driver is `me`. None when there is no such session.
pub async fn whose(pool: &PgPool, id: &str) -> anyhow::Result<Option<(String, Option<String>)>> {
    Ok(sqlx::query_as("SELECT key_id, driver FROM live_sessions WHERE id = $1").bind(id).fetch_optional(pool).await?)
}

/// Ends the records of sessions that are not written down as open: they belonged to a run that could not hand them on.
pub async fn end_unkept(pool: &PgPool) -> anyhow::Result<u64> {
    let ended = sqlx::query("UPDATE browser_sessions b SET ended_at = NOW(), end_reason = 'server_restart' WHERE b.ended_at IS NULL AND NOT EXISTS (SELECT 1 FROM live_sessions l WHERE l.id = b.id)")
        .execute(pool)
        .await?
        .rows_affected();
    sqlx::query("UPDATE handoffs h SET ended_at = NOW(), outcome = 'session closed' WHERE h.ended_at IS NULL AND NOT EXISTS (SELECT 1 FROM live_sessions l WHERE l.id = h.session_id)").execute(pool).await?;
    Ok(ended)
}

/// The hand-off open on a session, if there is one: its id, what was asked, seconds since it was made, seconds since the person
/// opened it, and for a guest link how many seconds from its making it may be opened.
pub async fn open_handoff(pool: &PgPool, session_id: &str) -> anyhow::Result<Option<(String, String, f64, Option<f64>, Option<f64>)>> {
    Ok(sqlx::query_as(
        "SELECT id, reason, EXTRACT(EPOCH FROM (NOW() - created_at))::float8, EXTRACT(EPOCH FROM (NOW() - opened_at))::float8,
                CASE WHEN guest THEN EXTRACT(EPOCH FROM (expires_at - created_at))::float8 END
         FROM handoffs WHERE session_id = $1 AND ended_at IS NULL ORDER BY created_at DESC LIMIT 1",
    )
    .bind(session_id)
    .fetch_optional(pool)
    .await?)
}

/// The session's last ended hand-off and how it ended.
pub async fn last_handoff(pool: &PgPool, session_id: &str) -> anyhow::Result<Option<(String, String)>> {
    Ok(sqlx::query_as("SELECT id, COALESCE(outcome, '') FROM handoffs WHERE session_id = $1 AND ended_at IS NOT NULL ORDER BY ended_at DESC LIMIT 1").bind(session_id).fetch_optional(pool).await?)
}
