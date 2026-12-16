//! What each session did, step by step, and how each step went: the trail the admin page reads to
//! tell a session that worked from one that was blocked or kept failing.
//!
//! A row never holds what a page said, what was typed, a password or a query string: only the
//! kind of step, the page's host and path, how it went, and a short label of our own.

use serde_json::Value;
use sqlx::PgPool;

/// A session records at most this many steps: a runaway loop can't fill the table.
pub const CAP: i64 = 500;

/// One step, as written.
#[derive(Debug, Clone)]
pub struct Event {
    pub session_id: String,
    /// open, navigate, click, hover, drag, type, select, upload, press, tab, look, find, scroll, read,
    /// screenshot, login, handoff, blocked, direct.
    pub kind: &'static str,
    /// Host and path of the page the step happened on, with no query string or fragment.
    pub page: Option<String>,
    /// ok, refused, error, blocked, or for a hand-off how it stands.
    pub result: &'static str,
    /// The main document's HTTP status, for open and navigate.
    pub status: Option<i32>,
    /// A short label of our own: why a step was refused, which wall blocked it.
    pub detail: Option<String>,
}

pub async fn migrate(pool: &PgPool) -> anyhow::Result<()> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS session_events (
            id          BIGSERIAL PRIMARY KEY,
            session_id  TEXT NOT NULL,
            at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            kind        TEXT NOT NULL,
            page        TEXT,
            result      TEXT NOT NULL,
            status      INTEGER,
            detail      TEXT
        )",
    )
    .execute(pool)
    .await?;
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_session_events_session ON session_events (session_id, id)").execute(pool).await?;
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_session_events_blocked ON session_events (at) WHERE result = 'blocked'").execute(pool).await?;
    Ok(())
}

/// Writes one step, unless the session already has `CAP` of them.
pub async fn add(pool: &PgPool, e: &Event) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO session_events (session_id, kind, page, result, status, detail)
         SELECT $1, $2, $3, $4, $5, $6
         WHERE (SELECT COUNT(*) FROM session_events WHERE session_id = $1) < $7",
    )
    .bind(&e.session_id)
    .bind(e.kind)
    .bind(&e.page)
    .bind(e.result)
    .bind(e.status)
    .bind(&e.detail)
    .bind(CAP)
    .execute(pool)
    .await?;
    Ok(())
}

/// How a session went, worked out from its steps. One rule, used by every query that shows an
/// outcome, so the table and the detail always agree. `{sid}` is the session's id column.
///
/// In order:
/// 1. **No activity**: no steps were recorded (a session from before steps were kept shows nothing).
/// 2. **Blocked**: the last page step (open, navigate or an action) that says how the page stood
///    found it blocked: HTTP 401, 403 or 429, or a bot wall such as a challenge page or a captcha.
///    The detail is the host and what blocked it.
/// 3. **Handed off**: the last hand-off did not end with the person pressing Done
///    (it was cancelled, ran out of time, or the session closed under it).
/// 4. **Errors**: the page never opened, or at least three actions were tried and at least half
///    of them were refused or failed.
/// 5. **Opened only**: the page opened and nothing else was done with it.
/// 6. **Worked**: anything else.
pub fn outcome_sql(sid: &str) -> String {
    format!(
        "(SELECT CASE
            WHEN o.steps = 0 THEN NULL
            WHEN o.last_state = 'blocked' THEN json_build_object('label', 'Blocked', 'detail', o.last_block)
            WHEN o.last_handoff IS NOT NULL AND o.last_handoff NOT IN ('done', 'started') THEN json_build_object('label', 'Handed off', 'detail', o.last_handoff)
            WHEN o.opened_ok = 0 OR (o.acts >= 3 AND o.acts_failed * 2 >= o.acts) THEN json_build_object('label', 'Errors', 'detail', o.acts_failed || ' of ' || o.acts || ' actions failed')
            WHEN o.steps - o.opens = 0 THEN json_build_object('label', 'Opened only', 'detail', NULL)
            ELSE json_build_object('label', 'Worked', 'detail', o.acts || ' actions')
          END
          FROM (
            SELECT COUNT(*) AS steps,
                   COUNT(*) FILTER (WHERE e.kind = 'open') AS opens,
                   COUNT(*) FILTER (WHERE e.kind IN ('open', 'navigate') AND e.result IN ('ok', 'blocked')) AS opened_ok,
                   COUNT(*) FILTER (WHERE e.kind IN ('click', 'hover', 'drag', 'type', 'select', 'upload', 'press', 'tab', 'login')) AS acts,
                   COUNT(*) FILTER (WHERE e.kind IN ('click', 'hover', 'drag', 'type', 'select', 'upload', 'press', 'tab', 'login') AND e.result IN ('refused', 'error')) AS acts_failed,
                   (SELECT x.result FROM session_events x WHERE x.session_id = {sid} AND x.result IN ('ok', 'blocked')
                      AND x.kind IN ('open', 'navigate', 'click', 'hover', 'drag', 'type', 'select', 'upload', 'press', 'tab', 'blocked')
                      ORDER BY x.id DESC LIMIT 1) AS last_state,
                   (SELECT COALESCE(split_part(x.page, '/', 1), '') || ': ' || COALESCE(x.detail, x.status::text, 'blocked') FROM session_events x
                      WHERE x.session_id = {sid} AND x.result = 'blocked' ORDER BY x.id DESC LIMIT 1) AS last_block,
                   (SELECT x.result FROM session_events x WHERE x.session_id = {sid} AND x.kind = 'handoff' ORDER BY x.id DESC LIMIT 1) AS last_handoff
            FROM session_events e WHERE e.session_id = {sid}
          ) o)"
    )
}

/// A session's steps, oldest first, with its outcome: what the admin page's detail view shows.
pub async fn timeline(pool: &PgPool, session_id: &str) -> anyhow::Result<Value> {
    let outcome = outcome_sql("$1");
    let sql = format!(
        "SELECT json_build_object(
            'outcome', {outcome},
            'capped', (SELECT COUNT(*) FROM session_events WHERE session_id = $1) >= $2,
            'counts', (SELECT COALESCE(json_object_agg(kind, n), '{{}}'::json) FROM (SELECT kind, COUNT(*) AS n FROM session_events WHERE session_id = $1 GROUP BY kind) c),
            'events', (SELECT COALESCE(json_agg(e ORDER BY e.id), '[]'::json) FROM (
                SELECT id, to_char(at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"') AS at, kind, page, result, status, detail
                FROM session_events WHERE session_id = $1
            ) e)
        )::text"
    );
    let (text,): (String,) = sqlx::query_as(&sql).bind(session_id).bind(CAP).fetch_one(pool).await?;
    Ok(serde_json::from_str(&text)?)
}
