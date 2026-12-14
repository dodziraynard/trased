use sqlx::PgPool;

/// Records that a browser session began `ago` before now, when its browser was taken: the row is
/// written once the first page has loaded, and that load is part of the session. The row outlives
/// the session: it is what usage is counted from.
pub async fn started(pool: &PgPool, id: &str, api_key_id: &str, url: &str, ago: std::time::Duration) -> anyhow::Result<()> {
    sqlx::query("INSERT INTO browser_sessions (id, api_key_id, url, started_at) VALUES ($1, $2, $3, NOW() - make_interval(secs => $4))")
        .bind(id)
        .bind(api_key_id)
        .bind(url)
        .bind(ago.as_secs_f64())
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn ended(pool: &PgPool, id: &str, reason: &str) -> anyhow::Result<()> {
    sqlx::query("UPDATE browser_sessions SET ended_at = NOW(), end_reason = $2 WHERE id = $1 AND ended_at IS NULL")
        .bind(id)
        .bind(reason)
        .execute(pool)
        .await?;
    Ok(())
}

/// Sessions still open in the table belong to a server that has since
/// restarted; their browsers are gone.
pub async fn close_orphans(pool: &PgPool) -> anyhow::Result<u64> {
    let done = sqlx::query("UPDATE browser_sessions SET ended_at = NOW(), end_reason = 'server_restart' WHERE ended_at IS NULL").execute(pool).await?;
    Ok(done.rows_affected())
}

/// Browser seconds a user has used since the month began (UTC), sessions still open included.
pub async fn seconds_this_month(pool: &PgPool, user_id: &str) -> anyhow::Result<i64> {
    let row: (Option<f64>,) = sqlx::query_as(
        "SELECT SUM(EXTRACT(EPOCH FROM (COALESCE(b.ended_at, NOW()) - b.started_at)))::float8
         FROM browser_sessions b JOIN api_keys k ON k.id = b.api_key_id
         WHERE k.user_id = $1 AND b.started_at >= date_trunc('month', NOW())",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok(row.0.unwrap_or(0.0).ceil() as i64)
}

/// What an account's own Sessions page reads: how many sessions it has ever opened, each of the
/// last 14 days (UTC, oldest first), and its latest sessions with the key that opened each.
/// One JSON text, so the page's shape is written once, here.
pub async fn activity(pool: &PgPool, user_id: &str) -> anyhow::Result<serde_json::Value> {
    const SECONDS: &str = "EXTRACT(EPOCH FROM (COALESCE(b.ended_at, NOW()) - b.started_at))";
    const STAMP: &str = "'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'";
    let sql = format!(
        "WITH mine AS (
            SELECT b.id, b.url, b.started_at, b.ended_at, b.end_reason, k.name AS key_name, {SECONDS} AS seconds
            FROM browser_sessions b JOIN api_keys k ON k.id = b.api_key_id WHERE k.user_id = $1
        )
        SELECT json_build_object(
            'total_sessions', (SELECT COUNT(*) FROM mine),
            'days', (SELECT COALESCE(json_agg(d ORDER BY d.day), '[]'::json) FROM (
                SELECT to_char(g.day, 'YYYY-MM-DD') AS day, COUNT(m.id) AS sessions, COALESCE(ROUND((SUM(m.seconds) / 60)::numeric, 1), 0) AS minutes
                FROM generate_series(date_trunc('day', NOW()) - INTERVAL '13 days', date_trunc('day', NOW()), INTERVAL '1 day') AS g(day)
                LEFT JOIN mine m ON m.started_at >= g.day AND m.started_at < g.day + INTERVAL '1 day'
                GROUP BY g.day
            ) d),
            'sessions', (SELECT COALESCE(json_agg(s), '[]'::json) FROM (
                SELECT id, url, to_char(started_at AT TIME ZONE 'UTC', {STAMP}) AS started_at, ROUND(seconds::numeric) AS seconds,
                       ended_at IS NULL AS open, end_reason, key_name
                FROM mine ORDER BY started_at DESC LIMIT 100
            ) s)
        )::text"
    );
    let (text,): (String,) = sqlx::query_as(&sql).bind(user_id).fetch_one(pool).await?;
    Ok(serde_json::from_str(&text)?)
}
