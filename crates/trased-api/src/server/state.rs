use std::sync::Arc;

use sqlx::PgPool;

use super::config::ServerConfig;
use crate::browser::Browser;

pub struct AppState {
    pub config: Arc<ServerConfig>,
    pub db: PgPool,
    pub browser: Arc<Browser>,
}
