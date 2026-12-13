use std::sync::Arc;

use sqlx::PgPool;

use super::config::ServerConfig;
use crate::browser::Browser;

pub struct AppState {
    pub config: Arc<ServerConfig>,
    pub db: PgPool,
    pub browser: Arc<Browser>,
    /// Authorization codes waiting to be exchanged by an MCP client.
    pub codes: super::mcp::oauth::Codes,
    /// Google sign-ins in flight, by the state value sent with them.
    pub oauth_states: tokio::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>,
}
