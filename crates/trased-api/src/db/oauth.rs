//! Apps registered to connect over OAuth (MCP clients register themselves).

use sqlx::PgPool;

use super::generate_id;

pub struct Client {
    pub id: String,
    pub name: Option<String>,
    pub redirect_uris: Vec<String>,
}

pub async fn register_client(pool: &PgPool, name: Option<&str>, redirect_uris: &[String]) -> anyhow::Result<String> {
    let id = generate_id();
    sqlx::query("INSERT INTO oauth_clients (id, name, redirect_uris, created_at) VALUES ($1, $2, $3, NOW())")
        .bind(&id)
        .bind(name)
        .bind(serde_json::to_string(redirect_uris)?)
        .execute(pool)
        .await?;
    Ok(id)
}

pub async fn client(pool: &PgPool, id: &str) -> anyhow::Result<Option<Client>> {
    let row: Option<(String, Option<String>, String)> =
        sqlx::query_as("SELECT id, name, redirect_uris FROM oauth_clients WHERE id = $1").bind(id).fetch_optional(pool).await?;
    Ok(row.map(|(id, name, uris)| Client { id, name, redirect_uris: serde_json::from_str(&uris).unwrap_or_default() }))
}
