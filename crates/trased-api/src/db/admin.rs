//! What the admin page reads: counts, the accounts, and the latest sessions.
//! Each query answers as one JSON text, so the page's shape is written once, here.

use serde_json::Value;
use sqlx::PgPool;

async fn json(pool: &PgPool, sql: &str) -> anyhow::Result<Value> {
    let (text,): (String,) = sqlx::query_as(sql).fetch_one(pool).await?;
    Ok(serde_json::from_str(&text)?)
}

/// Sessions the server's own smoke test opened (`trased-smoke`, with a key of this name) are
/// not customers' use, so nothing on the admin page counts or lists them.
const REAL: &str = "b.api_key_id NOT IN (SELECT id FROM api_keys WHERE name = 'smoke-test' AND user_id IS NULL) AND b.api_key_id <> 'demo'";

/// Runs of the homepage demo (opened under the `demo` key, which no account has): counted apart, and listed with the rest.
const DEMO: &str = "b.api_key_id = 'demo'";

/// Seconds a session has run, open ones counted up to now.
const SECONDS: &str = "EXTRACT(EPOCH FROM (COALESCE(b.ended_at, NOW()) - b.started_at))";

pub async fn totals(pool: &PgPool) -> anyhow::Result<Value> {
    json(
        pool,
        &format!(
            "SELECT json_build_object(
                'users', (SELECT COUNT(*) FROM users),
                'users_7d', (SELECT COUNT(*) FROM users WHERE created_at >= NOW() - INTERVAL '7 days'),
                'plans', (SELECT COALESCE(json_object_agg(plan, n), '{{}}'::json) FROM (SELECT plan, COUNT(*) AS n FROM users GROUP BY plan) p),
                'active_users_7d', (SELECT COUNT(DISTINCT k.user_id) FROM browser_sessions b JOIN api_keys k ON k.id = b.api_key_id
                                    WHERE k.user_id IS NOT NULL AND b.started_at >= NOW() - INTERVAL '7 days'),
                'sessions_today', (SELECT COUNT(*) FROM browser_sessions b WHERE {REAL} AND b.started_at >= date_trunc('day', NOW())),
                'sessions_7d', (SELECT COUNT(*) FROM browser_sessions b WHERE {REAL} AND b.started_at >= NOW() - INTERVAL '7 days'),
                'sessions_month', (SELECT COUNT(*) FROM browser_sessions b WHERE {REAL} AND b.started_at >= date_trunc('month', NOW())),
                'minutes_today', (SELECT COALESCE(ROUND((SUM({SECONDS}) / 60)::numeric, 1), 0) FROM browser_sessions b WHERE {REAL} AND b.started_at >= date_trunc('day', NOW())),
                'minutes_month', (SELECT COALESCE(ROUND((SUM({SECONDS}) / 60)::numeric, 1), 0) FROM browser_sessions b WHERE {REAL} AND b.started_at >= date_trunc('month', NOW())),
                'demo_today', (SELECT COUNT(*) FROM browser_sessions b WHERE {DEMO} AND b.started_at >= date_trunc('day', NOW())),
                'demo_7d', (SELECT COUNT(*) FROM browser_sessions b WHERE {DEMO} AND b.started_at >= NOW() - INTERVAL '7 days'),
                'waitlist', (SELECT COUNT(*) FROM waitlist),
                'waitlist_entries', (SELECT COALESCE(json_agg(w ORDER BY w.created_at DESC), '[]'::json) FROM (
                    SELECT email, source, to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at
                    FROM waitlist ORDER BY created_at DESC LIMIT 200) w)
            )::text"
        ),
    )
    .await
}

/// Sessions and browser minutes for each of the last 14 days (UTC), oldest first.
pub async fn days(pool: &PgPool) -> anyhow::Result<Value> {
    json(
        pool,
        &format!(
            "SELECT COALESCE(json_agg(d ORDER BY d.day), '[]'::json)::text FROM (
                SELECT to_char(g.day, 'YYYY-MM-DD') AS day, COUNT(b.id) AS sessions, COALESCE(ROUND((SUM({SECONDS}) / 60)::numeric, 1), 0) AS minutes,
                       (SELECT COUNT(*) FROM users u WHERE u.created_at >= g.day AND u.created_at < g.day + INTERVAL '1 day') AS signups
                FROM generate_series(date_trunc('day', NOW()) - INTERVAL '13 days', date_trunc('day', NOW()), INTERVAL '1 day') AS g(day)
                LEFT JOIN browser_sessions b ON b.started_at >= g.day AND b.started_at < g.day + INTERVAL '1 day' AND {REAL}
                GROUP BY g.day
            ) d"
        ),
    )
    .await
}

/// Every account, the most recently active first.
pub async fn users(pool: &PgPool) -> anyhow::Result<Value> {
    json(
        pool,
        &format!(
            "SELECT COALESCE(json_agg(u), '[]'::json)::text FROM (
                SELECT u.id, u.email, u.name, u.plan, u.stripe_subscription_id IS NOT NULL AS subscribed,
                       to_char(u.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at,
                       (SELECT COUNT(*) FROM api_keys k WHERE k.user_id = u.id AND k.revoked_at IS NULL) AS keys,
                       COALESCE(s.sessions_month, 0) AS sessions_month, COALESCE(s.minutes_month, 0) AS minutes_month, s.last_session
                FROM users u
                LEFT JOIN (
                    SELECT k.user_id, COUNT(*) FILTER (WHERE b.started_at >= date_trunc('month', NOW())) AS sessions_month,
                           COALESCE(ROUND((SUM({SECONDS}) FILTER (WHERE b.started_at >= date_trunc('month', NOW())) / 60)::numeric, 1), 0) AS minutes_month,
                           to_char(MAX(b.started_at) AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS last_session
                    FROM browser_sessions b JOIN api_keys k ON k.id = b.api_key_id WHERE k.user_id IS NOT NULL GROUP BY k.user_id
                ) s ON s.user_id = u.id
                ORDER BY COALESCE(s.last_session, '') DESC, u.created_at DESC
                LIMIT 500
            ) u"
        ),
    )
    .await
}

/// The latest sessions, newest first, with who opened each.
pub async fn sessions(pool: &PgPool) -> anyhow::Result<Value> {
    let outcome = crate::db::session_events::outcome_sql("b.id");
    json(
        pool,
        &format!(
            "SELECT COALESCE(json_agg(s), '[]'::json)::text FROM (
                SELECT b.id, b.url, to_char(b.started_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS started_at, {outcome} AS outcome,
                       ROUND(({SECONDS})::numeric) AS seconds, b.ended_at IS NULL AS open, b.end_reason, COALESCE(b.via, CASE WHEN b.end_reason = 'captured' THEN 'api' END) AS via, u.email, k.name AS key_name
                FROM browser_sessions b
                LEFT JOIN api_keys k ON k.id = b.api_key_id
                LEFT JOIN users u ON u.id = k.user_id
                WHERE ({REAL}) OR {DEMO}
                ORDER BY b.started_at DESC
                LIMIT 100
            ) s"
        ),
    )
    .await
}

/// One session as its own admin page shows it: who opened it, how, how long it ran, how it went,
/// and every step it took. None when there is no such session.
pub async fn session(pool: &PgPool, id: &str) -> anyhow::Result<Option<Value>> {
    let row: Option<(String,)> = sqlx::query_as(&format!(
        "SELECT json_build_object(
            'id', b.id, 'url', b.url,
            'started_at', to_char(b.started_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
            'seconds', ROUND(({SECONDS})::numeric), 'open', b.ended_at IS NULL, 'end_reason', b.end_reason,
            'via', COALESCE(b.via, CASE WHEN b.end_reason = 'captured' THEN 'api' END),
            'email', u.email, 'key_name', k.name, 'demo', b.api_key_id = 'demo'
        )::text
        FROM browser_sessions b
        LEFT JOIN api_keys k ON k.id = b.api_key_id
        LEFT JOIN users u ON u.id = k.user_id
        WHERE b.id = $1"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some((text,)) = row else { return Ok(None) };
    let mut session: Value = serde_json::from_str(&text)?;
    let trail = crate::db::session_events::timeline(pool, id).await?;
    session["outcome"] = trail["outcome"].clone();
    session["counts"] = trail["counts"].clone();
    session["capped"] = trail["capped"].clone();
    session["events"] = trail["events"].clone();
    Ok(Some(session))
}

/// How sessions went: today's by outcome, and the sites that blocked agents most in the last 7 days.
pub async fn outcomes(pool: &PgPool) -> anyhow::Result<Value> {
    let outcome = crate::db::session_events::outcome_sql("b.id");
    json(
        pool,
        &format!(
            "SELECT json_build_object(
                'today', (SELECT COALESCE(json_object_agg(label, n), '{{}}'::json) FROM (
                    SELECT COALESCE(({outcome})->>'label', 'Not recorded') AS label, COUNT(*) AS n
                    FROM browser_sessions b WHERE ({REAL}) AND b.started_at >= date_trunc('day', NOW()) GROUP BY 1
                ) t),
                'blocking_hosts', (SELECT COALESCE(json_agg(h ORDER BY h.sessions DESC, h.host), '[]'::json) FROM (
                    SELECT split_part(e.page, '/', 1) AS host, COUNT(DISTINCT e.session_id) AS sessions, COUNT(*) AS times,
                           (array_agg(COALESCE(e.detail, e.status::text) ORDER BY e.id DESC))[1] AS latest
                    FROM session_events e JOIN browser_sessions b ON b.id = e.session_id
                    WHERE e.result = 'blocked' AND e.at >= NOW() - INTERVAL '7 days' AND e.page IS NOT NULL AND ({REAL})
                    GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 10
                ) h)
            )::text"
        ),
    )
    .await
}
