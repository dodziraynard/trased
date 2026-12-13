use sqlx::PgPool;

/// Records that a browser session began. The row outlives the session: it is
/// what usage is counted from.
pub async fn started(pool: &PgPool, id: &str, api_key_id: &str, url: &str) -> anyhow::Result<()> {
    sqlx::query("INSERT INTO browser_sessions (id, api_key_id, url, started_at) VALUES ($1, $2, $3, NOW())")
        .bind(id)
        .bind(api_key_id)
        .bind(url)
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
