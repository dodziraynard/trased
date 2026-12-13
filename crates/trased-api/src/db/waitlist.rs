use sqlx::PgPool;

/// Adds an address to the waitlist. `true` when it is new, `false` when it was
/// already there (in any letter case).
pub async fn join(pool: &PgPool, email: &str, source: Option<&str>) -> anyhow::Result<bool> {
    let done = sqlx::query(
        "INSERT INTO waitlist (email, source, created_at)
         VALUES ($1, $2, NOW())
         ON CONFLICT (lower(email)) DO NOTHING",
    )
    .bind(email)
    .bind(source)
    .execute(pool)
    .await?;
    Ok(done.rows_affected() == 1)
}

pub async fn count(pool: &PgPool) -> anyhow::Result<i64> {
    let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM waitlist").fetch_one(pool).await?;
    Ok(row.0)
}
