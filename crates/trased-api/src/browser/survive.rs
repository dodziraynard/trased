//! Sessions that outlive the server process.
//!
//! A browser runs in its own container and carries on when this process stops. What is lost
//! with the process is the server's side of the session: which browser it has, whose it is, the
//! passwords to keep out of what it returns. The keeper writes that down as it changes
//! (`db::live_sessions`) and, in the next run, connects to the same browser and page and carries
//! on under the same session id.
//!
//! Two runs can be alive at once during a deploy. Each session has one driver at a time: a run
//! takes a session only when the row has no driver, or its driver has stopped saying it is alive.
//! A run that is stopping lets its sessions go once the calls in flight have finished.

use std::collections::HashSet;
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::{Mutex, watch};
use trased_cdp::Cdp;

use super::session::{self, Handoff, OpenOptions, Parts, Session};
use super::Browser;
use crate::db;
use crate::db::live_sessions::{self, Claim, Row, Taken};

/// How long a call for a session this process does not have yet waits for it to be picked up.
const REVIVE_WAIT: Duration = Duration::from_secs(25);
/// How long the calls in flight get to finish once the server is told to stop.
pub const DRAIN: Duration = Duration::from_secs(15);
/// How often this process says it is alive.
const BEAT: Duration = Duration::from_secs(2);

/// What a session holds that must stay secret at rest: sealed by the vault, or not kept at all.
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Sensitive {
    secrets: Vec<String>,
    storage: std::collections::HashMap<String, serde_json::Map<String, Value>>,
}

pub struct Keeper {
    db: PgPool,
    /// This run of the server.
    me: String,
    browser: OnceLock<Weak<Browser>>,
    stop: watch::Sender<bool>,
    /// Sessions being picked up right now, so two callers do not both connect to one browser.
    taking: Mutex<HashSet<String>>,
}

impl Keeper {
    /// Starts keeping `browser`'s sessions: ends the records nobody can pick up, picks up what a
    /// previous run left, and keeps doing so for as long as the server runs.
    pub async fn start(browser: &Arc<Browser>, db: PgPool) -> anyhow::Result<Arc<Keeper>> {
        let (stop, _) = watch::channel(false);
        let keeper = Arc::new(Keeper { db, me: db::generate_id(), browser: OnceLock::new(), stop, taking: Mutex::default() });
        let _ = keeper.browser.set(Arc::downgrade(browser));
        live_sessions::beat(&keeper.db, &keeper.me).await?;
        if browser.sessions.keeper.set(keeper.clone()).is_err() {
            anyhow::bail!("this browser already has a keeper");
        }
        let unkept = live_sessions::end_unkept(&keeper.db).await?;
        if unkept > 0 {
            tracing::info!(unkept, "closed session records that no run of the server can pick up");
        }
        // What is free to take is taken before the first call is answered.
        let picked_up = keeper.take_adrift().await;
        if picked_up > 0 {
            tracing::info!(picked_up, "sessions picked up from a previous run");
        }
        let looping = keeper.clone();
        tokio::spawn(async move {
            let mut last_beat = Instant::now();
            loop {
                tokio::time::sleep(Duration::from_millis(500)).await;
                if looping.is_stopping() {
                    break;
                }
                if last_beat.elapsed() >= BEAT {
                    last_beat = Instant::now();
                    if looping.is_stopping() {
                        break;
                    }
                    if let Err(e) = live_sessions::beat(&looping.db, &looping.me).await {
                        tracing::warn!(error = format!("{e:#}"), "could not say this process is alive");
                    }
                    looping.drop_taken().await;
                }
                looping.take_adrift().await;
            }
        });
        Ok(keeper)
    }

    pub fn db(&self) -> &PgPool {
        &self.db
    }

    fn browser(&self) -> Option<Arc<Browser>> {
        self.browser.get()?.upgrade()
    }

    pub fn is_stopping(&self) -> bool {
        *self.stop.borrow()
    }

    /// Resolves when the server begins to stop.
    pub async fn stopping(&self) {
        let mut changes = self.stop.subscribe();
        while !*changes.borrow() {
            if changes.changed().await.is_err() {
                return;
            }
        }
    }

    /// Nothing new is started from here on, and whoever is waiting on a session is told to come back.
    pub fn begin_stop(&self) {
        let _ = self.stop.send(true);
    }

    // ---- writing down

    /// Writes a session down before its browser starts.
    pub async fn claim(&self, id: &str, key_id: &str, owner: Option<&str>, slot: usize, opts: &OpenOptions, profile: Option<&(String, String)>) -> Result<(), Taken> {
        let Some(browser) = self.browser() else { return Err(Taken::Failed(anyhow::anyhow!("the server is stopping"))) };
        let (slot_url, launcher_id) = (browser.pool.url_of(slot), browser.pool.launcher_id_of(slot));
        live_sessions::claim(
            &self.db,
            Claim {
                id,
                key_id,
                owner,
                slot_url: &slot_url,
                launcher_id: launcher_id.as_deref(),
                viewport: opts.viewport,
                block_ads: opts.block_ads,
                accept_cookie_banners: browser.accept_cookie_banners,
                profile,
                restorable: browser.vault.is_some() || profile.is_none(),
                driver: &self.me,
            },
        )
        .await
    }

    /// The session's page exists; it can be picked up from here.
    pub async fn opened(&self, s: &Session) -> anyhow::Result<()> {
        live_sessions::opened(&self.db, &s.id, &s.target_id).await?;
        self.keep(s).await;
        Ok(())
    }

    /// Keeps what the session holds now: its passwords and its profile's storage, sealed. Without
    /// a vault neither is written anywhere, and a session that has either is marked as one that
    /// ends with this process.
    pub async fn keep(&self, s: &Session) {
        let Some(browser) = self.browser() else { return };
        let sensitive = Sensitive { secrets: s.held_secrets().await.iter().map(|x| x.value().to_string()).collect(), storage: s.storage.lock().await.clone() };
        let holds = !sensitive.secrets.is_empty() || !sensitive.storage.is_empty();
        let whose = db::profiles::owner_of(s.owner.as_deref(), &s.key_id);
        let (sealed, restorable) = match (&browser.vault, holds) {
            (Some(vault), true) => {
                let sealed = async {
                    let plain = serde_json::to_vec(&sensitive)?;
                    vault.seal(&self.db, &whose, &context(&s.id), &plain).await
                };
                match sealed.await {
                    Ok(sealed) => (Some(sealed), true),
                    Err(e) => {
                        tracing::error!(session = s.id, error = format!("{e:#}"), "what the session holds could not be sealed: it will end with this process");
                        (None, false)
                    }
                }
            }
            (Some(_), false) => (None, true),
            (None, holds) => (None, !holds && s.profile.is_none()),
        };
        if let Err(e) = live_sessions::keep(&self.db, &s.id, sealed.as_deref(), restorable, s.idle_for().await).await {
            tracing::error!(session = s.id, error = format!("{e:#}"), "session not written down");
        }
    }

    /// Notes that the session was used just now. Not waited for.
    pub fn used(&self, id: &str) {
        let (db, id) = (self.db.clone(), id.to_string());
        tokio::spawn(async move { live_sessions::used(&db, &id).await });
    }

    pub async fn forget(&self, id: &str) {
        live_sessions::forget(&self.db, id).await;
    }

    // ---- picking up

    /// The session `id` of `key_id`, picked up if a previous run left it open. Waits while
    /// another run still has it, which during a deploy is a few seconds.
    pub async fn revive(self: &Arc<Self>, id: &str, key_id: &str) -> Option<Arc<Session>> {
        let deadline = Instant::now() + REVIVE_WAIT;
        loop {
            let browser = self.browser()?;
            if let Some(found) = browser.sessions.here(id).await {
                return Some(found).filter(|s| s.key_id == key_id);
            }
            match live_sessions::whose(&self.db, id).await {
                Ok(Some((key, driver))) if key == key_id => {
                    if driver.as_deref() != Some(self.me.as_str())
                        && let Some(session) = self.take(id).await
                    {
                        return Some(session);
                    }
                }
                _ => return None,
            }
            if Instant::now() > deadline || self.is_stopping() {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// Picks up every session nobody has in hand. Returns how many it now has.
    async fn take_adrift(self: &Arc<Self>) -> usize {
        let ids = match live_sessions::adrift(&self.db).await {
            Ok(ids) => ids,
            Err(_) => return 0,
        };
        let mut picking = tokio::task::JoinSet::new();
        for id in ids {
            let keeper = self.clone();
            picking.spawn(async move { keeper.take(&id).await.is_some() });
        }
        let mut picked = 0;
        while let Some(done) = picking.join_next().await {
            picked += usize::from(done.unwrap_or(false));
        }
        picked
    }

    /// Takes one session and connects to its browser. None when another run has it, it is being
    /// picked up already, or its browser is gone (it is closed then).
    async fn take(self: &Arc<Self>, id: &str) -> Option<Arc<Session>> {
        if self.is_stopping() || !self.taking.lock().await.insert(id.to_string()) {
            return None;
        }
        // In a task of its own: a caller that gives up half way must not leave a session half picked up.
        let (keeper, id) = (self.clone(), id.to_string());
        tokio::spawn(async move {
            let picked = keeper.pick_up(&id).await;
            keeper.taking.lock().await.remove(&id);
            picked
        })
        .await
        .ok()
        .flatten()
    }

    async fn pick_up(&self, id: &str) -> Option<Arc<Session>> {
        let browser = self.browser()?;
        let row = match live_sessions::take(&self.db, id, &self.me).await {
            Ok(Some(row)) => row,
            Ok(None) => return None,
            Err(e) => {
                tracing::warn!(session = id, error = format!("{e:#}"), "could not take a session");
                return None;
            }
        };
        // The run that had it stopped before its first page loaded: there is no session to carry on, only a browser to free.
        if row.target_id.is_none() {
            browser.pool.release_at(&row.slot_url, row.launcher_id.as_deref()).await;
            live_sessions::forget(&self.db, &row.id).await;
            return None;
        }
        // A demo run belongs to the visitor's page that started it, which went with the old run.
        if row.key_id == super::session::DEMO_KEY {
            self.lose(&browser, &row, "server_restart", "a demo run ends with the page that started it").await;
            return None;
        }
        if !row.restorable {
            self.lose(&browser, &row, "server_restart", "it held a password or a profile and there is no vault key to keep them with").await;
            return None;
        }
        let reattached = match tokio::time::timeout(Duration::from_secs(20), self.reattach(&browser, &row)).await {
            Ok(done) => done,
            Err(_) => Err(anyhow::anyhow!("its browser took too long to answer")),
        };
        match reattached {
            Ok(session) => {
                tracing::info!(session = row.id, slot = session.slot, "session picked up after a restart");
                Some(session)
            }
            Err(e) => {
                self.lose(&browser, &row, "browser_gone", &format!("{e:#}")).await;
                None
            }
        }
    }

    /// Ends a session that can't be carried on. Its profile is left as it was last saved:
    /// nothing read from a browser in an unknown state is written over it.
    async fn lose(&self, browser: &Browser, row: &Row, reason: &str, why: &str) {
        tracing::warn!(session = row.id, reason, why, "session not picked up; closing it");
        if let Ok(Some((handoff, ..))) = live_sessions::open_handoff(&self.db, &row.id).await {
            db::handoffs::finish(&self.db, &handoff, "session closed").await;
        }
        browser.pool.release_at(&row.slot_url, row.launcher_id.as_deref()).await;
        if let Err(e) = db::browser_sessions::ended(&self.db, &row.id, reason).await {
            tracing::warn!(session = row.id, error = format!("{e:#}"), "session end not recorded");
        }
        live_sessions::forget(&self.db, &row.id).await;
    }

    /// Connects to the browser and page a session was left on and rebuilds the server's side of it.
    async fn reattach(&self, browser: &Arc<Browser>, row: &Row) -> anyhow::Result<Arc<Session>> {
        let slot = browser.pool.find(&row.slot_url, row.launcher_id.as_deref()).await.ok_or_else(|| anyhow::anyhow!("its browser is no longer there"))?;
        let target_id = row.target_id.clone().unwrap_or_default();
        let whose = db::profiles::owner_of(row.owner.as_deref(), &row.key_id);
        let sensitive: Sensitive = match &row.sealed {
            Some(sealed) => {
                let vault = browser.vault.as_ref().ok_or_else(|| anyhow::anyhow!("it holds sealed passwords and there is no vault key to open them"))?;
                serde_json::from_slice(&vault.open(&self.db, &whose, &context(&row.id), sealed).await?)?
            }
            None => Sensitive::default(),
        };

        let cdp = tokio::time::timeout(Duration::from_secs(10), Cdp::connect_with(&browser.pool.cdp_url(slot), browser.pool.token_of(slot).as_deref())).await.map_err(|_| anyhow::anyhow!("its browser did not answer"))??;
        // The page's id is the browser's own: a browser started afresh has no such page.
        let attached = cdp.call("Target.attachToTarget", json!({ "targetId": &target_id, "flatten": true }), None).await?;
        let target = attached["sessionId"].as_str().ok_or_else(|| anyhow::anyhow!("no session id from the browser"))?.to_string();

        let ago = |seconds: f64| Instant::now().checked_sub(Duration::from_secs_f64(seconds.max(0.0))).unwrap_or_else(Instant::now);
        let session = Arc::new(Session::build(Parts {
            id: row.id.clone(),
            key_id: row.key_id.clone(),
            owner: row.owner.clone(),
            slot,
            cdp,
            target,
            target_id,
            opened: ago(row.age.unwrap_or(0.0)),
            last_used: ago(row.idle),
            accept_cookie_banners: row.accept_cookie_banners,
            viewport: (row.viewport_w.max(1) as u32, row.viewport_h.max(1) as u32),
            block_ads: row.block_ads,
            profile: row.profile_owner.clone().zip(row.profile_name.clone()),
            keeper: browser.sessions.keeper.get().cloned(),
            secrets: sensitive.secrets.iter().filter_map(|s| super::login::Secret::new(s)).collect(),
            storage: sensitive.storage,
            hosts: None,
        }));
        // Its open was recorded by the run that started it.
        session.steps.store(1, std::sync::atomic::Ordering::Relaxed);
        // While nobody was connected the browser's own daemon answered any message box the page put up
        // (a box left unanswered freezes the page). It says how many, so the agent can be told.
        match browser.pool.boxes_accepted(slot).await {
            0 => {}
            1 => session.notes.lock().await.push("While Trased was restarting the page showed a message box; it was accepted for you.".into()),
            n => session.notes.lock().await.push(format!("While Trased was restarting the page showed {n} message boxes; they were accepted for you.")),
        }
        // Everything a connection sets on a page goes with the connection: the window's size, what the browser calls itself, the blocked hosts.
        session::carry_on(&session).await?;

        if let Some((id, reason, made, opened, guest_for)) = live_sessions::open_handoff(&self.db, &row.id).await? {
            let (ended, _) = watch::channel(None);
            let guest_for = guest_for.map(|seconds| Duration::from_secs_f64(seconds.max(0.0)));
            *session.handoff.lock().await = Some(Handoff { id, reason, created: ago(made), opened: opened.map(ago), ended, script: None, live: false, guest_for });
        }
        if let Some((id, outcome)) = live_sessions::last_handoff(&self.db, &row.id).await? {
            *session.handoff_last.lock().await = Some((id, outcome_word(&outcome)));
        }
        session.notes.lock().await.push(RESTARTED.into());

        browser.pool.hold(slot).await;
        browser.sessions.take_in(session.clone()).await;
        Ok(session)
    }

    /// Drops, without closing them, the sessions another run has taken: a process that was held
    /// up long enough to look dead must not carry on driving a browser someone else now has.
    async fn drop_taken(&self) {
        let Some(browser) = self.browser() else { return };
        // Only sessions that were here before the question was asked: one picked up since is ours.
        let here = browser.sessions.ids().await;
        let Ok(mine) = live_sessions::mine(&self.db, &self.me).await else { return };
        let mine: HashSet<String> = mine.into_iter().collect();
        for session in browser.sessions.let_go(|id| mine.contains(id) || !here.contains(id)).await {
            tracing::warn!(session = session.id, "another run of the server has this session; letting go of it");
            browser.pool.unreserve(session.slot).await;
        }
    }

    // ---- stopping

    /// Hands every session on: waits for the call in flight on each, writes down what it holds,
    /// and lets go. The browsers are left running for the next run to pick up.
    pub async fn hand_over(&self) {
        self.begin_stop();
        let Some(browser) = self.browser() else { return };
        let sessions = browser.sessions.let_go(|_| false).await;
        let handed = sessions.len();
        let mut handing = tokio::task::JoinSet::new();
        for session in sessions {
            let Some(keeper) = session.keeper.clone() else { continue };
            handing.spawn(async move {
                // A call still running gets a little longer; after that the session is handed on as it stands.
                let _turn = tokio::time::timeout(Duration::from_secs(5), session.turn.lock()).await;
                keeper.keep(&session).await;
                live_sessions::let_go(&keeper.db, &session.id, &keeper.me).await;
            });
        }
        while handing.join_next().await.is_some() {}
        live_sessions::retire(&self.db, &self.me).await;
        if handed > 0 {
            tracing::info!(handed, "sessions left open for the next run");
        }
    }
}

/// What the agent is told on its first call after a restart.
const RESTARTED: &str = "Trased restarted while this session was open and picked it up again: the page, its cookies and what was typed are as they were. Ids of controls inside embedded frames are new, so look again before acting on one.";

/// Where a session's sealed state lives, for the vault.
fn context(id: &str) -> String {
    format!("live-sessions/{id}")
}

/// How a hand-off ended, as the words the rest of the server uses.
fn outcome_word(outcome: &str) -> &'static str {
    match outcome {
        "done" => "done",
        "cancelled" => "cancelled",
        "expired" => "expired",
        "withdrawn" => "withdrawn",
        _ => "session closed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_session_holds_round_trips() {
        let mut held = Sensitive::default();
        held.secrets.push("pä$$ \"w0rd\"".into());
        held.storage.insert("https://app.acme.test".into(), serde_json::from_value(json!({ "token": "t" })).unwrap());
        let back: Sensitive = serde_json::from_slice(&serde_json::to_vec(&held).unwrap()).unwrap();
        assert_eq!(back.secrets, held.secrets);
        assert_eq!(back.storage["https://app.acme.test"]["token"], "t");
    }

    #[test]
    fn endings_keep_their_words() {
        for word in ["done", "cancelled", "expired", "withdrawn", "session closed"] {
            assert_eq!(outcome_word(word), word);
        }
        assert_eq!(outcome_word("anything else"), "session closed");
    }
}
