use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::{Mutex, RwLock};
use trased_cdp::Cdp;

use super::survive::Keeper;
use super::{Browser, PoolError, page};
use crate::db;
use crate::db::live_sessions::Taken;

/// How long an embedded frame gets to answer one call.
const FRAME_PATIENCE: Duration = Duration::from_millis(1500);

pub struct Session {
    pub id: String,
    /// The API key that opened it; nobody else can see or use it.
    pub key_id: String,
    /// The account the key belongs to, if it belongs to one.
    pub owner: Option<String>,
    pub slot: usize,
    pub cdp: Arc<Cdp>,
    /// The flat-mode session id of the tab being worked in.
    target: std::sync::Mutex<String>,
    /// The tabs: the one the session opened, and any a page in it opened since.
    pub tabs: Mutex<Vec<Tab>>,
    /// The first tab's target in the browser, which outlives a connection to it: where the
    /// session is picked up after a restart.
    pub target_id: String,
    pub opened: Instant,
    last_used: Mutex<Instant>,
    /// Writes the session down so another run of the server can pick it up. None in tests and tools that run without one.
    pub(crate) keeper: Option<Arc<Keeper>>,
    /// When `last_used` was last written down.
    used_kept: Mutex<Instant>,
    /// One action at a time per page: a `look` in the middle of a click would read a half-changed page.
    pub turn: Mutex<()>,
    /// Embedded frames that live in their own process (anything from another
    /// site: consent dialogs, sign-in widgets, payment forms).
    pub frames: Mutex<Vec<Frame>>,
    /// The ids handed out for controls, in the page and in its frames.
    pub elements: Mutex<Elements>,
    /// What the agent was last shown of the page.
    pub shown: Mutex<Shown>,
    /// Things done on the caller's behalf since they last read the page.
    pub notes: Mutex<Vec<String>>,
    pub accept_cookie_banners: bool,
    /// What the browser calls itself to sites, set once when the session opens (see `page::identity`).
    pub identity: std::sync::OnceLock<Value>,
    /// The size of the window pages are laid out in.
    pub viewport: (u32, u32),
    /// Requests to ad and tracker hosts are refused.
    pub block_ads: bool,
    /// The saved profile this session started from and saves back to: whose it is, and its name.
    pub profile: Option<(String, String)>,
    /// Local storage of the sites visited, by origin, kept for the profile.
    pub storage: Mutex<HashMap<String, serde_json::Map<String, Value>>>,
    /// Passwords typed into this session's pages on the caller's behalf. They are taken out of everything the session returns.
    secrets: Mutex<Vec<super::login::Secret>>,
    /// The hand-off in progress, while a person has the browser.
    pub handoff: Mutex<Option<Handoff>>,
    /// The last hand-off and how it ended, for the agent that asks afterwards.
    pub handoff_last: Mutex<Option<(String, &'static str)>>,
    /// The id of the ended hand-off whose outcome the agent has already been told.
    pub handoff_told: Mutex<Option<String>>,
    /// How many direct connections are open to this session's browser right now (see server/direct.rs).
    pub direct: std::sync::atomic::AtomicUsize,
    /// The only sites its pages may load, as origins, when set (the homepage demo): any other document is refused before it is requested.
    pub hosts: Option<Vec<String>>,
    /// How many steps of this session have been recorded (see browser/trail.rs): the first navigation is its open.
    pub steps: std::sync::atomic::AtomicU32,
}

/// A hand-off in progress: the agent has stepped back and its person has, or is about to take, the browser.
pub struct Handoff {
    pub id: String,
    /// What the agent asked the person to do, in the agent's words.
    pub reason: String,
    pub created: Instant,
    /// When the person opened the link.
    pub opened: Option<Instant>,
    /// Told to everyone waiting when it ends: "done", "cancelled" or "expired".
    pub ended: tokio::sync::watch::Sender<Option<&'static str>>,
    /// The script added to the page for the person's view, to take out again afterwards.
    pub script: Option<String>,
    /// Whether the person's view is connected right now. One view at a time.
    pub live: bool,
    /// For a guest link: how long from its making it may be opened. None for the owner's link.
    pub guest_for: Option<Duration>,
}

/// A tab of the session. Each keeps its own ids and what was last shown of it, so
/// moving between tabs changes neither.
pub struct Tab {
    /// What the agent calls it: 1 for the first, and numbers are never reused.
    pub number: usize,
    pub target_id: String,
    /// The tab that opened it.
    pub opener: Option<String>,
    /// The flat-mode CDP session attached to it.
    pub session: String,
    /// Its ids and what was last shown of it, while another tab is in use.
    kept: Option<(Elements, Shown)>,
}

/// A frame rendered out of process, reached through its own CDP session.
#[derive(Clone)]
pub struct Frame {
    /// The CDP session attached to it.
    pub session: String,
    /// The CDP session of the tab it is in.
    pub tab: String,
    /// Its frame id in the page that embeds it.
    pub frame_id: String,
    pub title: String,
}

/// The ids `look` puts on controls: short numbers handed out in reading
/// order, each standing for one element (in the page, or in a frame from
/// another site, by that frame's CDP session). An id keeps pointing at its
/// element while the page shows the same document and the element says the
/// same thing (its role and name): a list that reuses an element for another
/// row gives it a new id, and the old one stops working. A new document starts
/// the numbering again from 1.
#[derive(Default)]
pub struct Elements {
    /// The main frame's loader id when these ids were handed out.
    document: String,
    /// Each element's id, what it said, and the reading it was last in.
    by_node: HashMap<(Option<String>, i64), (i64, String, u64)>,
    by_id: HashMap<i64, (Option<String>, i64)>,
    last: i64,
    /// Ids retired because their element now says something else: it is still on the page, under a new id.
    renamed: HashSet<i64>,
    /// How many readings of this document there have been.
    readings: u64,
}

/// The most ids kept for one document. Past it, the ids of elements the last reading didn't
/// find are let go: an app that never loads a new document would otherwise keep every id it ever had.
const MAX_IDS: usize = 20_000;

impl Elements {
    /// Starts the ids again if the page now shows another document.
    pub fn begin(&mut self, document: &str) {
        if self.document != document {
            *self = Self { document: document.to_string(), ..Default::default() };
        }
        if self.by_id.len() > MAX_IDS {
            let latest = self.readings;
            self.by_node.retain(|_, (_, _, reading)| *reading == latest);
            self.by_id = self.by_node.iter().map(|(key, (id, _, _))| (*id, key.clone())).collect();
            let oldest = self.by_id.keys().min().copied().unwrap_or(self.last);
            self.renamed.retain(|id| *id >= oldest);
        }
        self.readings += 1;
    }

    /// The id for an element that says `what` (its role and name); None keeps whatever id it has.
    pub fn id_for(&mut self, frame: Option<&str>, node: i64, what: Option<&str>) -> i64 {
        let key = (frame.map(str::to_string), node);
        let reading = self.readings;
        if let Some((id, said, seen)) = self.by_node.get_mut(&key)
            && what.is_none_or(|w| w == said)
        {
            *seen = reading;
            return *id;
        }
        if let Some((old, _, _)) = self.by_node.get(&key) {
            self.by_id.remove(old);
            self.renamed.insert(*old);
        }
        self.last += 1;
        self.by_node.insert(key.clone(), (self.last, what.unwrap_or_default().to_string(), reading));
        self.by_id.insert(self.last, key);
        self.last
    }

    pub fn renamed(&self, id: i64) -> bool {
        self.renamed.contains(&id)
    }

    /// Where an id points: the frame's CDP session (None for the page itself) and the node in it.
    pub fn resolve(&self, id: i64) -> Option<(Option<String>, i64)> {
        self.by_id.get(&id).cloned()
    }
}

/// What the agent has been shown of the page, so the next answer can say only what changed.
#[derive(Default)]
pub struct Shown {
    /// The document these lines are from, and its address when last shown.
    pub document: String,
    pub url: String,
    /// Every line shown from this document, and the lines of the last screen.
    pub seen: HashSet<String>,
    pub screen: Vec<String>,
    /// Each control as it was last shown, by id: `[12 checkbox Keep (checked)]`.
    pub controls: HashMap<String, String>,
}

/// What a session is made from, when it opens and when it is picked up again after a restart.
/// Everything else a session holds starts empty.
pub struct Parts {
    pub id: String,
    pub key_id: String,
    pub owner: Option<String>,
    pub slot: usize,
    pub cdp: Arc<Cdp>,
    pub target: String,
    pub target_id: String,
    pub opened: Instant,
    pub last_used: Instant,
    pub accept_cookie_banners: bool,
    pub viewport: (u32, u32),
    pub block_ads: bool,
    pub profile: Option<(String, String)>,
    pub keeper: Option<Arc<Keeper>>,
    pub secrets: Vec<super::login::Secret>,
    pub storage: HashMap<String, serde_json::Map<String, Value>>,
    pub hosts: Option<Vec<String>>,
}

impl Session {
    pub fn build(p: Parts) -> Session {
        Session {
            id: p.id,
            key_id: p.key_id,
            owner: p.owner,
            slot: p.slot,
            cdp: p.cdp,
            target: std::sync::Mutex::new(p.target.clone()),
            tabs: Mutex::new(vec![Tab { number: 1, target_id: p.target_id.clone(), opener: None, session: p.target, kept: None }]),
            target_id: p.target_id,
            opened: p.opened,
            last_used: Mutex::new(p.last_used),
            keeper: p.keeper,
            used_kept: Mutex::new(Instant::now()),
            turn: Mutex::new(()),
            frames: Mutex::default(),
            elements: Mutex::default(),
            shown: Mutex::default(),
            notes: Mutex::default(),
            accept_cookie_banners: p.accept_cookie_banners,
            identity: std::sync::OnceLock::new(),
            viewport: p.viewport,
            block_ads: p.block_ads,
            profile: p.profile,
            storage: Mutex::new(p.storage),
            secrets: Mutex::new(p.secrets),
            handoff: Mutex::default(),
            handoff_last: Mutex::default(),
            handoff_told: Mutex::default(),
            direct: Default::default(),
            hosts: p.hosts,
            steps: Default::default(),
        }
    }

    /// Whether a page of this session may load `url` as a document.
    pub fn may_load(&self, url: &str) -> bool {
        let Some(hosts) = &self.hosts else { return true };
        allowed(hosts, url)
    }

    /// The flat-mode session id of the tab being worked in.
    pub fn target(&self) -> String {
        self.target.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub async fn call(&self, method: &str, params: Value) -> anyhow::Result<Value> {
        self.cdp.call(method, params, Some(&self.target())).await
    }

    /// A call in an embedded frame's session, or the page's own when `frame` is None.
    ///
    /// A frame gets little patience: pages carry frames that are frozen, crashed
    /// or mid-teardown and will never answer. One that doesn't is dropped, so it
    /// costs the wait once.
    pub async fn call_in(&self, frame: Option<&str>, method: &str, params: Value) -> anyhow::Result<Value> {
        let Some(frame) = frame else { return self.call(method, params).await };
        match tokio::time::timeout(FRAME_PATIENCE, self.cdp.call(method, params, Some(frame))).await {
            Ok(result) => result,
            Err(_) => {
                self.frames.lock().await.retain(|f| f.session != frame);
                anyhow::bail!("an embedded frame did not answer")
            }
        }
    }

    /// Keeps a secret out of everything this session returns from now on, and after a restart too:
    /// it is written down, sealed, before this returns.
    pub async fn hold_secret(&self, secret: &str) {
        {
            let mut held = self.secrets.lock().await;
            if held.iter().any(|s| s.is(secret)) {
                return;
            }
            let Some(secret) = super::login::Secret::new(secret) else { return };
            held.push(secret);
        }
        self.kept().await;
    }

    /// Writes down what the session holds, so a restart of the server loses none of it.
    pub async fn kept(&self) {
        if let Some(keeper) = &self.keeper {
            keeper.keep(self).await;
            *self.used_kept.lock().await = Instant::now();
        }
    }

    /// How long since the session was last used.
    pub async fn idle_for(&self) -> Duration {
        self.last_used.lock().await.elapsed()
    }

    /// The secrets held, to hide them from what is about to be returned.
    pub async fn held_secrets(&self) -> Vec<super::login::Secret> {
        self.secrets.lock().await.clone()
    }

    /// Removes held secrets from a value on its way out.
    pub async fn hide(&self, mut value: Value) -> Value {
        super::login::hide(&mut value, &self.held_secrets().await);
        value
    }

    pub async fn touch(&self) {
        *self.last_used.lock().await = Instant::now();
        // Written down now and then, so a session picked up after a restart is closed for idleness when it would have been.
        let Some(keeper) = &self.keeper else { return };
        let mut kept = self.used_kept.lock().await;
        if kept.elapsed() > Duration::from_secs(15) {
            *kept = Instant::now();
            keeper.used(&self.id);
        }
    }
}

#[derive(Default)]
pub struct Sessions {
    map: RwLock<HashMap<String, Arc<Session>>>,
    /// Profiles a session is using or about to: two sessions on one profile would overwrite each other.
    profiles: Mutex<std::collections::HashSet<(String, String)>>,
    /// Writes sessions down and picks them up again after a restart. Set once, at start-up.
    pub(crate) keeper: std::sync::OnceLock<Arc<Keeper>>,
}

impl Sessions {
    /// The session, if it exists and belongs to `key_id`. One that a previous run of the server
    /// left open is picked up here, which can take a moment.
    pub async fn get(&self, id: &str, key_id: &str) -> Option<Arc<Session>> {
        if let Some(found) = self.map.read().await.get(id) {
            return Some(found.clone()).filter(|s| s.key_id == key_id);
        }
        self.keeper.get()?.revive(id, key_id).await
    }

    /// The session, if this process has it.
    pub(crate) async fn here(&self, id: &str) -> Option<Arc<Session>> {
        self.map.read().await.get(id).cloned()
    }

    pub(crate) async fn ids(&self) -> std::collections::HashSet<String> {
        self.map.read().await.keys().cloned().collect()
    }

    /// Takes in a session picked up from a previous run.
    pub(crate) async fn take_in(&self, session: Arc<Session>) {
        if let Some(profile) = &session.profile {
            self.profiles.lock().await.insert(profile.clone());
        }
        self.map.write().await.insert(session.id.clone(), session);
    }

    /// Lets go of sessions without closing them: their browsers carry on, for another process to pick up.
    pub(crate) async fn let_go(&self, keep: impl Fn(&str) -> bool) -> Vec<Arc<Session>> {
        let mut map = self.map.write().await;
        let going: Vec<String> = map.keys().filter(|id| !keep(id)).cloned().collect();
        let mut gone = Vec::new();
        for id in going {
            if let Some(session) = map.remove(&id) {
                if let Some(profile) = &session.profile {
                    self.profiles.lock().await.remove(profile);
                }
                gone.push(session);
            }
        }
        gone
    }

    /// Whether the server is stopping: nothing new is started, and what is open is being handed on.
    pub fn is_stopping(&self) -> bool {
        self.keeper.get().is_some_and(|k| k.is_stopping())
    }

    /// Resolves when the server begins to stop. Never, for a server that runs without a keeper.
    pub async fn stopping(&self) {
        match self.keeper.get() {
            Some(keeper) => keeper.stopping().await,
            None => std::future::pending().await,
        }
    }

    /// How many sessions an account has open, in every process of the server.
    pub async fn open_for(&self, owner: &str) -> usize {
        if let Some(keeper) = self.keeper.get()
            && let Ok(n) = db::live_sessions::open_for(keeper.db(), owner).await
        {
            return n as usize;
        }
        self.map.read().await.values().filter(|s| s.owner.as_deref() == Some(owner)).count()
    }

    pub async fn count(&self) -> usize {
        self.map.read().await.len()
    }

    /// The sessions this process holds.
    pub async fn all(&self) -> Vec<Arc<Session>> {
        self.map.read().await.values().cloned().collect()
    }

    /// Sessions due to close, each with the reason.
    pub async fn expired(&self, idle: Duration, max_age: Duration) -> Vec<(String, &'static str)> {
        let mut out = Vec::new();
        for s in self.map.read().await.values() {
            if !s.cdp.is_open() {
                out.push((s.id.clone(), "browser_gone"));
            } else if s.opened.elapsed() > max_age {
                out.push((s.id.clone(), "max_age"));
            } else if s.last_used.lock().await.elapsed() > idle && !s.handoff.lock().await.as_ref().is_some_and(|h| h.guest_for.is_some()) {
                // A guest link is waited on by someone who calls nothing: the session stays for as long as the link does.
                out.push((s.id.clone(), "idle"));
            }
        }
        out
    }
}

/// The key the homepage demo's sessions are opened under. No API key has it: no caller can reach
/// a demo session, and no account's usage counts it.
pub const DEMO_KEY: &str = "demo";

/// How a session was asked for, kept with its usage row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    Mcp,
    Api,
    /// The demo on the homepage, run for a visitor with no account.
    Demo,
}

impl Via {
    pub fn as_str(self) -> &'static str {
        match self {
            Via::Mcp => "mcp",
            Via::Api => "api",
            Via::Demo => "demo",
        }
    }
}

/// How a session is set up. The defaults suit an agent working in an app.
#[derive(Clone)]
pub struct OpenOptions {
    pub viewport: (u32, u32),
    pub block_ads: bool,
    /// The saved profile to start from and save back to.
    pub profile: Option<String>,
    /// The only sites its pages may load (see `Session::hosts`). None: any public site.
    pub hosts: Option<Vec<String>>,
}

/// What stops a session opening, as the caller should hear it.
pub enum Refused {
    /// The account is at its plan's limit.
    Plan(String),
    Open(OpenError),
}

/// `open`, after checking the key's account is inside its plan.
pub async fn open_within_plan(browser: &Browser, db: &PgPool, key_id: &str, raw_url: &str, opts: OpenOptions, via: Via) -> Result<(Arc<Session>, Value), Refused> {
    let owner = match crate::server::plans::admit(db, browser, key_id).await {
        Ok(Ok(owner)) => owner,
        Ok(Err(over)) => return Err(Refused::Plan(over.message())),
        Err(e) => return Err(Refused::Open(OpenError::Failed(e))),
    };
    open(browser, db, key_id, owner, raw_url, opts, via).await.map_err(Refused::Open)
}

impl Default for OpenOptions {
    fn default() -> Self {
        Self { viewport: (1280, 800), block_ads: false, profile: None, hosts: None }
    }
}

/// The smallest window a page is opened in, and the longest side of the largest:
/// 4K in either orientation, so a 3840×2160 or a 2160×3840 capture is taken as asked.
pub const MIN_VIEWPORT: (u32, u32) = (320, 240);
pub const MAX_VIEWPORT: u32 = 3840;

impl OpenOptions {
    /// Sizes outside what a real screen has are pulled back into range.
    /// The same options, starting from and saving to the named profile.
    pub fn with_profile(mut self, profile: Option<String>) -> Self {
        self.profile = profile.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
        self
    }

    pub fn sized(width: Option<u32>, height: Option<u32>, block_ads: bool) -> Self {
        let d = Self::default();
        Self { viewport: (width.unwrap_or(d.viewport.0).clamp(MIN_VIEWPORT.0, MAX_VIEWPORT), height.unwrap_or(d.viewport.1).clamp(MIN_VIEWPORT.1, MAX_VIEWPORT)), block_ads, profile: None, hosts: None }
    }
}

pub enum OpenError {
    /// What the caller did wrong, in words they can act on.
    Rejected(String),
    Busy,
    Failed(anyhow::Error),
}

/// Leases a browser, opens `url` in it and registers the session.
pub async fn open(browser: &Browser, db: &PgPool, key_id: &str, owner: Option<String>, raw_url: &str, opts: OpenOptions, via: Via) -> Result<(Arc<Session>, Value), OpenError> {
    let url = super::net::check_url(raw_url, browser.allow_private).await.map_err(OpenError::Rejected)?;

    // A profile is one browser's state: claim it before anything else, so two sessions never share one.
    let profile = match &opts.profile {
        Some(name) if !db::profiles::valid_name(name) => {
            return Err(OpenError::Rejected("A profile name is 1 to 64 letters, digits, dashes or underscores".into()));
        }
        Some(name) => Some((db::profiles::owner_of(owner.as_deref(), key_id), name.clone())),
        None => None,
    };
    let saved = match &profile {
        Some((whose, name)) => {
            if !browser.sessions.profiles.lock().await.insert((whose.clone(), name.clone())) {
                return Err(OpenError::Rejected(format!("Profile \"{name}\" is in use by another session. Close that session first, or use a different profile.")));
            }
            let found = async {
                let state = db::profiles::load(db, browser.vault.as_deref(), whose, name).await?;
                let full = state.is_none() && db::profiles::count(db, whose).await? >= db::profiles::MAX;
                anyhow::Ok((state, full))
            };
            match found.await {
                Ok((_, true)) => {
                    browser.sessions.profiles.lock().await.remove(&(whose.clone(), name.clone()));
                    return Err(OpenError::Rejected(format!("You have {} profiles, the most an account keeps. Delete one you no longer use.", db::profiles::MAX)));
                }
                Ok((state, false)) => state,
                Err(e) => {
                    browser.sessions.profiles.lock().await.remove(&(whose.clone(), name.clone()));
                    return Err(OpenError::Failed(e));
                }
            }
        }
        None => None,
    };
    let unclaim = || async {
        if let Some(p) = &profile {
            browser.sessions.profiles.lock().await.remove(p);
        }
    };

    let keeper = browser.sessions.keeper.get().cloned();
    if browser.sessions.is_stopping() {
        unclaim().await;
        return Err(OpenError::Rejected("Trased is restarting. Try again in a few seconds.".into()));
    }
    let keeper_here = &keeper;
    let forget = |id: String| async move {
        if let Some(k) = keeper_here {
            k.forget(&id).await;
        }
    };

    // The browser is the account's from here: starting it and loading the page are part of the session's length.
    let leased_at = std::time::Instant::now();
    let id = db::generate_id();
    // A browser is this session's once that is written down: another process of the server may have it otherwise.
    let mut tried = Vec::new();
    let slot = loop {
        let slot = match browser.pool.reserve("headless", &tried).await {
            Ok(slot) => slot,
            Err(e) => {
                unclaim().await;
                return Err(match e {
                    PoolError::NoneFree => OpenError::Busy,
                    PoolError::Failed(e) => OpenError::Failed(e),
                });
            }
        };
        let Some(k) = &keeper else { break slot };
        match k.claim(&id, key_id, owner.as_deref(), slot, &opts, profile.as_ref()).await {
            Ok(()) => break slot,
            Err(Taken::Slot) => {
                browser.pool.discard(slot).await;
                tried.push(slot);
            }
            Err(Taken::Profile) => {
                browser.pool.discard(slot).await;
                unclaim().await;
                let name = profile.as_ref().map(|p| p.1.as_str()).unwrap_or_default();
                return Err(OpenError::Rejected(format!("Profile \"{name}\" is in use by another session. Close that session first, or use a different profile.")));
            }
            Err(Taken::Failed(e)) => {
                browser.pool.discard(slot).await;
                unclaim().await;
                return Err(OpenError::Failed(e));
            }
        }
    };
    let ws = match browser.pool.start_reserved(slot).await {
        Ok(ws) => ws,
        Err(e) => {
            forget(id).await;
            unclaim().await;
            return Err(match e {
                PoolError::NoneFree => OpenError::Busy,
                PoolError::Failed(e) => OpenError::Failed(e),
            });
        }
    };

    let started = async {
        let cdp = Cdp::connect_with(&ws, browser.pool.token_of(slot).as_deref()).await?;
        let now = Instant::now();
        let session = start(Parts {
            id: id.clone(),
            key_id: key_id.to_string(),
            owner: owner.clone(),
            slot,
            cdp,
            target: String::new(),
            target_id: String::new(),
            opened: now,
            last_used: now,
            accept_cookie_banners: browser.accept_cookie_banners,
            viewport: opts.viewport,
            block_ads: opts.block_ads,
            profile: profile.clone(),
            keeper: keeper.clone(),
            secrets: Vec::new(),
            storage: HashMap::new(),
            hosts: opts.hosts.clone(),
        })
        .await?;
        if let Some(state) = &saved {
            super::profile::restore(&session, state).await?;
        }
        let info = page::navigate(&session, url.as_str()).await?;
        anyhow::Ok((session, info))
    }
    .await;

    let (session, info) = match started {
        Ok(ok) => ok,
        Err(e) => {
            browser.pool.release(slot).await;
            forget(id).await;
            unclaim().await;
            return Err(OpenError::Failed(e));
        }
    };

    let recorded = async {
        db::browser_sessions::started(db, &session.id, key_id, url.as_str(), via.as_str(), leased_at.elapsed()).await?;
        // From here another run of the server can pick the session up.
        if let Some(k) = &keeper {
            k.opened(&session).await?;
        }
        anyhow::Ok(())
    };
    if let Err(e) = recorded.await {
        browser.pool.release(slot).await;
        let _ = db::browser_sessions::ended(db, &session.id, "failed").await;
        forget(id).await;
        unclaim().await;
        return Err(OpenError::Failed(e));
    }
    browser.sessions.map.write().await.insert(session.id.clone(), session.clone());
    Ok((session, info))
}

/// Has the browser attach and hold every new tab before its first request, so it is set up (what
/// the browser calls itself, its window) before a site sees it. `watch` takes the ones this
/// session's pages open. Tabs closing are announced too.
async fn hold_new_tabs(cdp: &Cdp) -> anyhow::Result<()> {
    cdp.call("Target.setDiscoverTargets", json!({ "discover": true }), None).await?;
    cdp.call("Target.setAutoAttach", json!({ "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true, "filter": [{ "type": "page" }] }), None).await?;
    Ok(())
}

/// A new tab in the browser behind `p.cdp`, set up as a session and still blank. The session's
/// target and target id are the new tab's.
pub async fn start(mut p: Parts) -> anyhow::Result<Arc<Session>> {
    let cdp = p.cdp.clone();
    hold_new_tabs(&cdp).await?;
    let mut events = cdp.subscribe();
    let target = cdp.call("Target.createTarget", json!({ "url": "about:blank" }), None).await?;
    let target_id = target["targetId"].as_str().unwrap_or_default().to_string();
    let sid = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match events.recv().await {
                Ok(e) if e.session_id.is_none() && e.method == "Target.attachedToTarget" && e.params["targetInfo"]["targetId"] == target_id.as_str() => {
                    break e.params["sessionId"].as_str().map(str::to_string);
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break None,
            }
        }
    })
    .await
    .ok()
    .flatten()
    .ok_or_else(|| anyhow::anyhow!("the browser did not attach the new tab"))?;
    in_use().insert(target_id.clone());
    (p.target, p.target_id) = (sid.clone(), target_id);
    let session = Arc::new(Session::build(p));
    watch(&session);
    page::prepare(&session, &sid, None).await?;
    Ok(session)
}

/// Carries on a session picked up after a restart, on the tab it was attached to again: set up
/// as when it opened, with its profile's storage, and taking new tabs again.
pub(crate) async fn carry_on(session: &Arc<Session>) -> anyhow::Result<()> {
    in_use().insert(session.target_id.clone());
    watch(session);
    page::prepare(session, &session.target(), super::profile::tab_script(session).await).await?;
    hold_new_tabs(&session.cdp).await
}

/// The tabs of every session open in this process, by target id. A tab one of them opens is
/// that session's to set up; any other new tab is let go at once.
fn in_use() -> std::sync::MutexGuard<'static, HashSet<String>> {
    static TABS: std::sync::LazyLock<std::sync::Mutex<HashSet<String>>> = std::sync::LazyLock::new(Default::default);
    TABS.lock().unwrap_or_else(|e| e.into_inner())
}

impl Drop for Session {
    fn drop(&mut self) {
        let mut tabs = in_use();
        for t in self.tabs.get_mut().iter() {
            tabs.remove(&t.target_id);
        }
    }
}

/// Keeps `session.frames` and `session.tabs` in step with the frames and tabs
/// the browser attaches, opens and closes, and answers alert boxes. Ends when
/// the session or the browser goes.
fn watch(session: &Arc<Session>) {
    if session.hosts.is_some() {
        keep_to_hosts(session);
    }
    let mut events = session.cdp.subscribe();
    let weak = Arc::downgrade(session);
    tokio::spawn(async move {
        loop {
            let event = match events.recv().await {
                Ok(e) => e,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            let Some(session) = weak.upgrade() else { break };
            // From the browser itself: tabs opening and closing.
            let Some(tab) = event.session_id.clone() else {
                match event.method.as_str() {
                    "Target.attachedToTarget" if event.params["targetInfo"]["type"] == "page" => tab_opened(&session, &event.params).await,
                    "Target.targetDestroyed" => tab_closed(&session, event.params["targetId"].as_str().unwrap_or_default()).await,
                    _ => {}
                }
                continue;
            };
            if !session.tabs.lock().await.iter().any(|t| t.session == tab) {
                continue;
            }
            match event.method.as_str() {
                "Target.attachedToTarget" if event.params["targetInfo"]["type"] == "iframe" => {
                    let Some(child) = event.params["sessionId"].as_str() else { continue };
                    let info = &event.params["targetInfo"];
                    session.frames.lock().await.push(Frame {
                        session: child.to_string(),
                        tab: tab.clone(),
                        frame_id: info["targetId"].as_str().unwrap_or_default().to_string(),
                        title: info["title"].as_str().unwrap_or_default().to_string(),
                    });
                    let _ = session.cdp.call("DOM.enable", json!({}), Some(child)).await;
                    // A frame from another site is its own process, and introduces itself separately.
                    if let Some(identity) = session.identity.get() {
                        let _ = session.cdp.call("Emulation.setUserAgentOverride", identity.clone(), Some(child)).await;
                    }
                    if session.block_ads {
                        let _ = session.cdp.call("Network.enable", json!({}), Some(child)).await;
                        let _ = session.cdp.call("Network.setBlockedURLs", json!({ "urls": super::blocklist::patterns() }), Some(child)).await;
                    }
                }
                // An alert or confirm box freezes the page until it is answered, and nobody is there to answer it.
                // Code connected directly answers its own boxes, as its library expects to.
                "Page.javascriptDialogOpening" if session.direct.load(std::sync::atomic::Ordering::Relaxed) > 0 => {}
                "Page.javascriptDialogOpening" => {
                    let message: String = event.params["message"].as_str().unwrap_or_default().chars().take(120).collect();
                    let kind = event.params["type"].as_str().unwrap_or("dialog").to_string();
                    session.notes.lock().await.push(format!("The page showed a {kind} box (\"{message}\"); it was accepted for you."));
                    let cdp = session.cdp.clone();
                    tokio::spawn(async move {
                        let _ = cdp.call("Page.handleJavaScriptDialog", json!({ "accept": true }), Some(&tab)).await;
                    });
                }
                "Target.detachedFromTarget" => {
                    let gone = event.params["sessionId"].as_str().unwrap_or_default().to_string();
                    session.frames.lock().await.retain(|f| f.session != gone);
                }
                _ => {}
            }
        }
    });
}

/// Answers every document request a session kept to some sites makes: on its sites, it goes ahead;
/// anywhere else, it is refused before it leaves the browser. On its own, so that a tab being set up
/// (which waits on its first request) is never waiting on this.
fn keep_to_hosts(session: &Arc<Session>) {
    let mut events = session.cdp.subscribe();
    let weak = Arc::downgrade(session);
    tokio::spawn(async move {
        loop {
            let event = match events.recv().await {
                Ok(e) => e,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            let Some(session) = weak.upgrade() else { break };
            // One browser per session: a paused request on it is this session's, in a tab or in one of its frames.
            let (Some(tab), "Fetch.requestPaused") = (event.session_id.clone(), event.method.as_str()) else { continue };
            let url = event.params["request"]["url"].as_str().unwrap_or_default();
            let request = event.params["requestId"].clone();
            let (method, params) = if session.may_load(url) {
                ("Fetch.continueRequest", json!({ "requestId": request }))
            } else {
                tracing::info!(session = session.id, "a page of a session kept to its sites tried to load another");
                session.notes.lock().await.push("That page is on another site, which this session can't open.".to_string());
                ("Fetch.failRequest", json!({ "requestId": request, "errorReason": "BlockedByClient" }))
            };
            let cdp = session.cdp.clone();
            tokio::spawn(async move {
                let _ = cdp.call(method, params, Some(&tab)).await;
            });
        }
    });
}

/// A new tab, attached and held before its first request. One a page of this session opened
/// joins it, set up like the first; any other is let go, unless another session here opened it.
async fn tab_opened(s: &Session, params: &Value) {
    let info = &params["targetInfo"];
    let (Some(target_id), Some(sid)) = (info["targetId"].as_str(), params["sessionId"].as_str()) else { return };
    let opener = info["openerId"].as_str();
    let number = {
        let mut tabs = s.tabs.lock().await;
        let mine = opener.is_some_and(|o| tabs.iter().any(|t| t.target_id == o)) && !tabs.iter().any(|t| t.target_id == target_id);
        if !mine {
            drop(tabs);
            if params["waitingForDebugger"] == true && opener.is_none_or(|o| !in_use().contains(o)) {
                let _ = s.cdp.call("Runtime.runIfWaitingForDebugger", json!({}), Some(sid)).await;
            }
            return;
        }
        let number = tabs.iter().map(|t| t.number).max().unwrap_or(0) + 1;
        tabs.push(Tab { number, target_id: target_id.to_string(), opener: opener.map(str::to_string), session: sid.to_string(), kept: None });
        in_use().insert(target_id.to_string());
        number
    };
    s.notes.lock().await.push(format!("A new tab opened (tab {number}). `tab` switches to it."));
    if let Err(e) = page::prepare(s, sid, super::profile::tab_script(s).await).await {
        tracing::warn!(session = s.id, error = format!("{e:#}"), "new tab not set up");
        let _ = s.cdp.call("Runtime.runIfWaitingForDebugger", json!({}), Some(sid)).await;
    }
    // The browser brings a new tab to the front; work stays in the tab in use until `tab` moves it.
    let here = s.target();
    let in_use = s.tabs.lock().await.iter().find(|t| t.session == here).map(|t| t.target_id.clone());
    if let Some(in_use) = in_use {
        let _ = s.cdp.call("Target.activateTarget", json!({ "targetId": in_use }), None).await;
    }
}

/// A tab closed. If it was the one in use, work moves to the tab that opened it.
async fn tab_closed(s: &Session, target_id: &str) {
    let (gone, back) = {
        let mut tabs = s.tabs.lock().await;
        let Some(i) = tabs.iter().position(|t| t.target_id == target_id) else { return };
        let gone = tabs.remove(i);
        in_use().remove(&gone.target_id);
        let in_use = gone.session == s.target();
        let back = tabs.iter().find(|t| gone.opener.as_ref() == Some(&t.target_id)).or(tabs.last()).map(|t| t.number).filter(|_| in_use);
        (gone, back)
    };
    s.frames.lock().await.retain(|f| f.tab != gone.session);
    if let Some(back) = back
        && switch_tab_raw(s, back).await.is_ok()
    {
        s.notes.lock().await.push(format!("Tab {} closed; you are on tab {back}.", gone.number));
    }
}

/// Moves work to the tab numbered `number`, keeping the ids of the one left.
/// `switch_tab`, recorded in the session's trail.
pub async fn switch_tab(s: &Session, number: usize) -> Result<(), String> {
    let r = switch_tab_raw(s, number).await;
    let (result, detail) = match &r { Ok(()) => ("ok", None), Err(_) => ("refused", Some("no such tab".to_string())) };
    let here = page::info(s).await.ok().and_then(|p| p["url"].as_str().map(str::to_string));
    super::trail::note(s, "tab", here.as_deref(), result, None, detail);
    r
}

async fn switch_tab_raw(s: &Session, number: usize) -> Result<(), String> {
    // A profile keeps each site's local storage: note the tab's before leaving it.
    super::profile::remember_storage(s).await;
    let target_id = {
        let mut tabs = s.tabs.lock().await;
        let here = s.target();
        let Some(to) = tabs.iter().position(|t| t.number == number) else { return Err(format!("There is no tab {number}. `tab` lists them.")) };
        let sid = tabs[to].session.clone();
        if sid != here {
            let mut elements = s.elements.lock().await;
            let mut shown = s.shown.lock().await;
            let left = (std::mem::take(&mut *elements), std::mem::take(&mut *shown));
            if let Some(from) = tabs.iter_mut().find(|t| t.session == here) {
                from.kept = Some(left);
            }
            (*elements, *shown) = tabs[to].kept.take().unwrap_or_default();
            *s.target.lock().unwrap_or_else(|e| e.into_inner()) = sid;
        }
        tabs[to].target_id.clone()
    };
    let _ = s.cdp.call("Target.activateTarget", json!({ "targetId": target_id }), None).await;
    Ok(())
}

/// The session's tabs: `{ number, title, url, in_use }` each.
pub async fn tabs(s: &Session) -> Vec<Value> {
    let tabs: Vec<(usize, String, bool)> = {
        let here = s.target();
        s.tabs.lock().await.iter().map(|t| (t.number, t.target_id.clone(), t.session == here)).collect()
    };
    let mut out = Vec::new();
    for (number, target_id, here) in tabs {
        let info = s.cdp.call("Target.getTargetInfo", json!({ "targetId": target_id }), None).await.unwrap_or_default();
        out.push(s.hide(json!({ "number": number, "title": info["targetInfo"]["title"], "url": info["targetInfo"]["url"], "in_use": here })).await);
    }
    out
}

/// The tabs as lines for the agent: number, title and address, and which is in use.
pub async fn tab_list(s: &Session) -> String {
    let lines: Vec<String> = tabs(s).await.iter().map(|t| {
        let (title, url) = (t["title"].as_str().unwrap_or_default(), t["url"].as_str().unwrap_or_default());
        format!("tab {}: {title} — {url}{}", t["number"], if t["in_use"] == true { " (in use)" } else { "" })
    }).collect();
    lines.join("\n")
}

/// Ends a session: the browser is killed and its profile wiped. Safe to call twice.
pub async fn close(browser: &Browser, db: &PgPool, id: &str, reason: &str) {
    let Some(session) = browser.sessions.map.write().await.remove(id) else { return };
    // Anyone waiting on a hand-off is told the session went away under it.
    if let Some(handoff) = session.handoff.lock().await.take() {
        db::handoffs::finish(db, &handoff.id, "session closed").await;
        super::trail::note(&session, "handoff", None, "closed", None, Some("session closed".into()));
        *session.handoff_last.lock().await = Some((handoff.id.clone(), "session closed"));
        let _ = handoff.ended.send(Some("session closed"));
    }
    // Before the browser is destroyed, keep what the next session with this profile starts from.
    if let Some((whose, name)) = &session.profile {
        let kept = async {
            let _turn = session.turn.lock().await;
            let state = tokio::time::timeout(Duration::from_secs(10), super::profile::capture(&session)).await??;
            db::profiles::save(db, browser.vault.as_deref(), whose, name, &state).await
        };
        if let Err(e) = kept.await {
            tracing::warn!(session = id, profile = name, error = format!("{e:#}"), "profile not saved");
        }
        browser.sessions.profiles.lock().await.remove(&(whose.clone(), name.clone()));
    }
    browser.pool.release(session.slot).await;
    if let Err(e) = db::browser_sessions::ended(db, id, reason).await {
        tracing::warn!(session = id, error = format!("{e:#}"), "session end not recorded");
    }
    if let Some(keeper) = &session.keeper {
        keeper.forget(id).await;
    }
}

#[cfg(test)]
mod viewport_tests {
    use super::*;

    #[test]
    fn viewports_up_to_4k_are_taken_as_asked() {
        assert_eq!(OpenOptions::sized(Some(3840), Some(2160), false).viewport, (3840, 2160));
        assert_eq!(OpenOptions::sized(Some(2160), Some(3840), false).viewport, (2160, 3840));
        assert_eq!(OpenOptions::sized(Some(9000), Some(10), false).viewport, (3840, 240));
        assert_eq!(OpenOptions::sized(None, None, false).viewport, (1280, 800));
    }

    #[test]
    fn an_id_lasts_while_its_element_says_the_same_thing() {
        let mut e = Elements::default();
        e.begin("doc");
        let row = e.id_for(None, 7, Some("link Invoice A"));
        assert_eq!(e.id_for(None, 7, Some("link Invoice A")), row);
        assert_eq!(e.id_for(None, 7, None), row);
        // The list reuses the element for another row: a new id, and the old one points nowhere.
        let reused = e.id_for(None, 7, Some("link Invoice Q"));
        assert_ne!(reused, row);
        assert_eq!(e.resolve(row), None);
        assert_eq!(e.resolve(reused), Some((None, 7)));
        // Numbers are never handed out twice, and a new document starts again.
        assert!(e.id_for(None, 8, Some("button Pay")) > reused);
        e.begin("next");
        assert_eq!(e.id_for(None, 7, Some("link Invoice Q")), 1);
    }

    #[test]
    fn ids_stay_bounded_on_a_page_that_never_reloads() {
        let mut e = Elements::default();
        e.begin("app");
        // Rows that come and go, as in an app's endless feed: every reading finds new ones.
        for reading in 0..60 {
            e.begin("app");
            for row in 0..1_000 {
                e.id_for(None, reading * 1_000 + row, Some("link Row"));
            }
        }
        assert!(e.resolve(e.last).is_some());
        e.begin("app");
        assert!(e.by_id.len() <= MAX_IDS && e.by_node.len() == e.by_id.len());
        // What the last reading found still has its id; the rows long gone don't.
        assert_eq!(e.resolve(e.last), Some((None, 59_999)));
        assert_eq!(e.resolve(1), None);
    }
}

/// Whether `url` is on one of `origins` (or a subdomain of one's host), with the same scheme and port.
pub fn allowed(origins: &[String], url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else { return false };
    let Some(host) = u.host_str() else { return false };
    origins.iter().any(|o| {
        let Ok(a) = url::Url::parse(o) else { return false };
        a.scheme() == u.scheme() && a.port_or_known_default() == u.port_or_known_default() && a.host_str().is_some_and(|h| host == h || host.ends_with(&format!(".{h}")))
    })
}

#[cfg(test)]
mod hosts_tests {
    use super::allowed;

    #[test]
    fn only_the_named_sites_over_https() {
        let hosts = vec!["https://news.ycombinator.com".to_string()];
        assert!(allowed(&hosts, "https://news.ycombinator.com/item?id=1"));
        assert!(!allowed(&hosts, "http://news.ycombinator.com/"));
        assert!(!allowed(&hosts, "https://example.com/"));
        assert!(!allowed(&hosts, "https://news.ycombinator.com.evil.test/"));
        assert!(!allowed(&hosts, "https://evilnews.ycombinator.com.test/"));
        assert!(!allowed(&hosts, "https://user@example.com/news.ycombinator.com"));
        assert!(!allowed(&hosts, "javascript:alert(1)"));
        assert!(!allowed(&hosts, "data:text/html,hi"));
    }
}
