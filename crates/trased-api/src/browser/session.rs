use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::{Mutex, RwLock};
use trased_cdp::Cdp;

use super::{Browser, PoolError, page};
use crate::db;

pub struct Session {
    pub id: String,
    /// The API key that opened it; nobody else can see or use it.
    pub key_id: String,
    pub slot: usize,
    pub cdp: Arc<Cdp>,
    /// The flat-mode session id of the page's target.
    pub target: String,
    pub opened: Instant,
    last_used: Mutex<Instant>,
    /// One action at a time per page: a `look` in the middle of a click would read a half-changed page.
    pub turn: Mutex<()>,
}

impl Session {
    pub async fn call(&self, method: &str, params: Value) -> anyhow::Result<Value> {
        self.cdp.call(method, params, Some(&self.target)).await
    }

    pub async fn touch(&self) {
        *self.last_used.lock().await = Instant::now();
    }
}

#[derive(Default)]
pub struct Sessions {
    map: RwLock<HashMap<String, Arc<Session>>>,
}

impl Sessions {
    /// The session, if it exists and belongs to `key_id`.
    pub async fn get(&self, id: &str, key_id: &str) -> Option<Arc<Session>> {
        self.map.read().await.get(id).filter(|s| s.key_id == key_id).cloned()
    }

    pub async fn count(&self) -> usize {
        self.map.read().await.len()
    }

    /// Sessions due to close, each with the reason.
    pub async fn expired(&self, idle: Duration, max_age: Duration) -> Vec<(String, &'static str)> {
        let mut out = Vec::new();
        for s in self.map.read().await.values() {
            if !s.cdp.is_open() {
                out.push((s.id.clone(), "browser_gone"));
            } else if s.opened.elapsed() > max_age {
                out.push((s.id.clone(), "max_age"));
            } else if s.last_used.lock().await.elapsed() > idle {
                out.push((s.id.clone(), "idle"));
            }
        }
        out
    }
}

pub enum OpenError {
    /// What the caller did wrong, in words they can act on.
    Rejected(String),
    Busy,
    Failed(anyhow::Error),
}

/// Leases a browser, opens `url` in it and registers the session.
pub async fn open(browser: &Browser, db: &PgPool, key_id: &str, raw_url: &str) -> Result<(Arc<Session>, Value), OpenError> {
    let url = super::net::check_url(raw_url, browser.allow_private).await.map_err(OpenError::Rejected)?;

    let (slot, ws) = browser.pool.lease("headless").await.map_err(|e| match e {
        PoolError::NoneFree => OpenError::Busy,
        PoolError::Failed(e) => OpenError::Failed(e),
    })?;

    let started = async {
        let cdp = Cdp::connect(&ws).await?;
        let target = cdp.call("Target.createTarget", json!({ "url": "about:blank" }), None).await?;
        let target_id = target["targetId"].as_str().unwrap_or_default().to_string();
        let attached = cdp.call("Target.attachToTarget", json!({ "targetId": target_id, "flatten": true }), None).await?;
        let sid = attached["sessionId"].as_str().ok_or_else(|| anyhow::anyhow!("no session id from the browser"))?.to_string();
        let now = Instant::now();
        let session = Arc::new(Session {
            id: db::generate_id(),
            key_id: key_id.to_string(),
            slot,
            cdp,
            target: sid,
            opened: now,
            last_used: Mutex::new(now),
            turn: Mutex::new(()),
        });
        page::prepare(&session).await?;
        let info = page::navigate(&session, url.as_str()).await?;
        anyhow::Ok((session, info))
    }
    .await;

    let (session, info) = match started {
        Ok(ok) => ok,
        Err(e) => {
            browser.pool.release(slot).await;
            return Err(OpenError::Failed(e));
        }
    };

    if let Err(e) = db::browser_sessions::started(db, &session.id, key_id, url.as_str()).await {
        browser.pool.release(slot).await;
        return Err(OpenError::Failed(e));
    }
    browser.sessions.map.write().await.insert(session.id.clone(), session.clone());
    Ok((session, info))
}

/// Ends a session: the browser is killed and its profile wiped. Safe to call twice.
pub async fn close(browser: &Browser, db: &PgPool, id: &str, reason: &str) {
    let Some(session) = browser.sessions.map.write().await.remove(id) else { return };
    browser.pool.release(session.slot).await;
    if let Err(e) = db::browser_sessions::ended(db, id, reason).await {
        tracing::warn!(session = id, error = format!("{e:#}"), "session end not recorded");
    }
}
