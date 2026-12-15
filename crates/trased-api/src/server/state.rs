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
    /// Passes for the in-chat view of a hand-off, by the hash of the pass. Each opens one hand-off, once.
    pub view_tickets: tokio::sync::Mutex<std::collections::HashMap<String, super::handoff::ViewTicket>>,
    /// Google sign-ins in flight, by the state value sent with them.
    pub oauth_states: super::login::GoogleStates,
    /// The homepage demo's own share of browsers.
    pub demo: super::demo::Demos,
}
