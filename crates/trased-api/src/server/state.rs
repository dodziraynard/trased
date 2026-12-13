use std::sync::Arc;

use sqlx::PgPool;

use super::config::ServerConfig;

pub struct AppState {
    pub config: Arc<ServerConfig>,
    pub db: PgPool,
}
