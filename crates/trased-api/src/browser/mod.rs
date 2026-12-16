//! The browser core: a fixed pool of `trased-browser` containers, the sessions
//! leased from it, and what a session can do with its page.

pub mod blocklist;
pub mod handoff;
pub mod login;
pub mod net;
pub mod page;
pub mod pool;
pub mod profile;
pub mod session;
pub mod snapshot;
pub mod survive;
pub mod trail;
pub mod view;

use std::sync::Arc;
use std::time::Duration;

pub use pool::{Pool, PoolError};
pub use session::{Session, Sessions};

pub struct Browser {
    pub pool: Pool,
    pub sessions: Sessions,
    /// Lets sessions open private and loopback addresses. For testing your own local app only.
    pub allow_private: bool,
    /// Accept cookie and consent banners as pages load, so they are out of the agent's way.
    pub accept_cookie_banners: bool,
    /// A session nobody has called for this long is closed.
    pub idle: Duration,
    /// A session is closed at this age whatever it is doing.
    pub max_age: Duration,
    /// Seals saved profiles at rest, when a vault key is set.
    pub vault: Option<Arc<crate::vault::Vault>>,
}

impl Browser {
    /// Closes sessions that are idle or too old. Runs for the life of the server.
    pub fn spawn_reaper(self: &Arc<Self>, db: sqlx::PgPool) {
        let browser = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(5));
            loop {
                tick.tick().await;
                // A server that is stopping hands its sessions on; it closes none.
                if browser.sessions.is_stopping() {
                    continue;
                }
                // A hand-off that has run out of time ends here, so a guest link stops holding its session the moment it lapses.
                for s in browser.sessions.all().await {
                    handoff::active(&browser, &db, &s).await;
                }
                for (id, reason) in browser.sessions.expired(browser.idle, browser.max_age).await {
                    tracing::info!(session = id, reason, "closing session");
                    session::close(&browser, &db, &id, reason).await;
                }
            }
        });
    }
}
