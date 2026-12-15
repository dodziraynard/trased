//! The warm pool: which browser containers exist, which are free, and keeping enough of them ready.
//!
//! Docker is the record: every container this launcher starts carries its labels, so a launcher that
//! restarts finds its containers again. Whether a container is in use is the browser's own record:
//! the launcher leases a browser's Chrome when it hands the container out, and browserd reports
//! `leased` until it is released. So nothing about who has which browser lives only in this process,
//! and a launcher restart takes no busy browser away.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rand::RngCore;
use tokio::sync::{Mutex, Notify};

/// A container as Docker reports it.
#[derive(Clone, Debug)]
pub struct Found {
    /// The launcher's id for it, from its label.
    pub id: String,
    /// Where its browserd answers.
    pub url: String,
    /// Its browserd's token, from its environment. None for a container that has none.
    pub token: Option<String>,
    pub running: bool,
    /// How long ago it was created.
    pub age: Duration,
    /// The image it runs, as an id.
    pub image: Option<String>,
}

/// What a browser's daemon says about itself. A daemon that does not answer, or answers that its
/// Chrome can't start, has no health.
#[derive(Clone, Copy, Debug)]
pub struct Health {
    pub leased: bool,
}

pub enum Leased {
    Ok { cdp_path: String },
    /// Someone else leased this browser first.
    Taken,
    Failed(anyhow::Error),
}

/// What the pool needs from the world. `docker::Docker` is the real one; tests use a fake.
pub trait Backend: Send + Sync + 'static {
    /// Creates and starts a browser container. Returns once Docker has started it, not once its browser is ready.
    fn create(&self, id: &str, token: &str) -> impl Future<Output = anyhow::Result<Found>> + Send;
    /// Every container this launcher's pool owns.
    fn list(&self) -> impl Future<Output = anyhow::Result<Vec<Found>>> + Send;
    /// Removes a container, running or not. Removing one that is gone already is not an error.
    fn remove(&self, id: &str) -> impl Future<Output = anyhow::Result<()>> + Send;
    fn health(&self, url: &str) -> impl Future<Output = Option<Health>> + Send;
    /// Starts the browser's Chrome, only if nobody has it.
    fn lease(&self, url: &str, token: &str) -> impl Future<Output = Leased> + Send;
    /// The image new containers start from, as an id. None when it can't be told.
    fn image(&self) -> impl Future<Output = Option<String>> + Send;
}

#[derive(Clone, Debug)]
pub struct Limits {
    /// How many ready, unused browsers to keep.
    pub min_idle: usize,
    /// The most containers at once, used or not. None for no cap.
    pub max: Option<usize>,
    /// How long a new container gets to have a browser ready.
    pub start_timeout: Duration,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    /// Created or being created; its browser is not ready yet.
    Starting,
    /// Ready and unused.
    Idle,
    /// Being leased for a caller right now.
    Handing,
    /// Its browser is leased: a session has it.
    Busy,
}

struct Entry {
    url: String,
    token: String,
    state: State,
    /// Started for one caller, so not part of the warm pool.
    own: bool,
    since: Instant,
    /// Health checks in a row it did not answer.
    misses: u32,
    image: Option<String>,
    cdp_path: String,
}

/// A browser handed to a caller.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Handed {
    pub id: String,
    pub url: String,
    pub token: String,
    pub cdp_path: String,
}

#[derive(Debug)]
pub enum AcquireError {
    /// At the maximum, and none frees up in time.
    Busy,
    Failed(anyhow::Error),
}

#[derive(Debug, Clone, Copy, serde::Serialize, PartialEq, Eq)]
pub struct Status {
    pub idle: usize,
    pub busy: usize,
    pub starting: usize,
    pub max: Option<usize>,
    pub min_idle: usize,
}

/// A misbehaving container is given this many health checks in a row before it is removed.
const MISSES: u32 = 3;
/// After a container fails to start, the warm pool waits this long before trying again.
const BACKOFF: Duration = Duration::from_secs(5);

pub struct Pool<B> {
    backend: B,
    limits: Limits,
    entries: Mutex<HashMap<String, Entry>>,
    refill_now: Notify,
    failed_at: Mutex<Option<Instant>>,
}

/// A new container's id and its browser's token. The token is never logged.
fn fresh() -> (String, String) {
    let mut id = [0u8; 6];
    let mut token = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut id);
    rand::thread_rng().fill_bytes(&mut token);
    (hex::encode(id), hex::encode(token))
}

/// Ids are the launcher's own: 12 hex digits. Anything else is refused before it reaches Docker.
pub fn valid_id(id: &str) -> bool {
    id.len() == 12 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl<B: Backend> Pool<B> {
    pub fn new(backend: B, limits: Limits) -> Arc<Self> {
        Arc::new(Pool { backend, limits, entries: Mutex::default(), refill_now: Notify::new(), failed_at: Mutex::default() })
    }

    pub async fn status(&self) -> Status {
        let e = self.entries.lock().await;
        let count = |s: State| e.values().filter(|x| x.state == s).count();
        Status { idle: count(State::Idle), busy: count(State::Busy) + count(State::Handing), starting: count(State::Starting), max: self.limits.max, min_idle: self.limits.min_idle }
    }

    fn room(&self, e: &HashMap<String, Entry>) -> bool {
        self.limits.max.is_none_or(|max| e.len() < max)
    }

    /// Takes over the containers a previous run of the launcher left: a leased browser stays its
    /// session's, a ready one joins the warm pool, and anything else is removed.
    pub async fn adopt(self: &Arc<Self>) -> anyhow::Result<()> {
        let found = self.backend.list().await?;
        let (mut busy, mut idle, mut removed) = (0, 0, 0);
        for f in found {
            let Some(token) = f.token.clone().filter(|_| f.running && valid_id(&f.id)) else {
                let _ = self.backend.remove(&f.id).await;
                removed += 1;
                continue;
            };
            let state = match self.backend.health(&f.url).await {
                Some(h) if h.leased => State::Busy,
                Some(_) => State::Idle,
                // Still starting: it gets what is left of its time.
                None if f.age < self.limits.start_timeout => State::Starting,
                None => {
                    let _ = self.backend.remove(&f.id).await;
                    removed += 1;
                    continue;
                }
            };
            busy += usize::from(state == State::Busy);
            idle += usize::from(state == State::Idle);
            let entry = Entry { url: f.url.clone(), token, state, own: false, since: Instant::now(), misses: 0, image: f.image.clone(), cdp_path: "/cdp".into() };
            self.entries.lock().await.insert(f.id.clone(), entry);
            if state == State::Starting {
                let (pool, id, url, left) = (self.clone(), f.id.clone(), f.url.clone(), self.limits.start_timeout.saturating_sub(f.age));
                tokio::spawn(async move { pool.settle(&id, &url, left).await });
            }
        }
        tracing::info!(busy, idle, removed, "containers from an earlier run taken over");
        Ok(())
    }

    /// A ready browser for one session, leased already. From the warm pool when one is ready, else
    /// started now. Busy when the pool is at its maximum and nothing frees up in time.
    pub async fn acquire(self: &Arc<Self>) -> Result<Handed, AcquireError> {
        enum Next {
            Lease(String, String, String),
            Start(String, String),
            Wait,
        }
        let deadline = Instant::now() + self.limits.start_timeout;
        loop {
            let next = {
                let mut e = self.entries.lock().await;
                let oldest_idle = e.iter().filter(|(_, x)| x.state == State::Idle).min_by_key(|(_, x)| x.since).map(|(id, _)| id.clone());
                if let Some(id) = oldest_idle {
                    let x = e.get_mut(&id).expect("just found");
                    x.state = State::Handing;
                    Next::Lease(id, x.url.clone(), x.token.clone())
                } else if self.room(&e) {
                    let (id, token) = fresh();
                    e.insert(id.clone(), Entry { url: String::new(), token: token.clone(), state: State::Starting, own: true, since: Instant::now(), misses: 0, image: None, cdp_path: "/cdp".into() });
                    Next::Start(id, token)
                } else if e.values().any(|x| x.state == State::Starting && !x.own) {
                    Next::Wait
                } else {
                    return Err(AcquireError::Busy);
                }
            };
            self.refill_now.notify_one();
            match next {
                Next::Lease(id, url, token) => match self.lease(&id, &url, &token).await {
                    Some(handed) => return Ok(handed),
                    None => continue,
                },
                Next::Start(id, token) => {
                    let url = match self.start(&id, &token).await {
                        Ok(url) => url,
                        Err(e) => return Err(AcquireError::Failed(e)),
                    };
                    self.set(&id, State::Handing).await;
                    return self.lease(&id, &url, &token).await.ok_or_else(|| AcquireError::Failed(anyhow::anyhow!("a new browser would not start")));
                }
                Next::Wait => {
                    if Instant::now() >= deadline {
                        return Err(AcquireError::Busy);
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        }
    }

    /// Leases the browser of a container being handed out. None when it can't be had: it is then
    /// marked as someone else's, or removed.
    async fn lease(&self, id: &str, url: &str, token: &str) -> Option<Handed> {
        match self.backend.lease(url, token).await {
            Leased::Ok { cdp_path } => {
                let mut e = self.entries.lock().await;
                let x = e.get_mut(id)?;
                x.state = State::Busy;
                x.since = Instant::now();
                x.cdp_path = cdp_path.clone();
                Some(Handed { id: id.to_string(), url: url.to_string(), token: token.to_string(), cdp_path })
            }
            Leased::Taken => {
                tracing::warn!(id, "a browser in the warm pool was leased by someone else; leaving it to them");
                self.set(id, State::Busy).await;
                None
            }
            Leased::Failed(err) => {
                tracing::warn!(id, error = format!("{err:#}"), "a browser would not lease; removing its container");
                self.discard(id).await;
                None
            }
        }
    }

    /// Creates a container and waits for its browser. On failure the container is removed.
    async fn start(&self, id: &str, token: &str) -> anyhow::Result<String> {
        let t = Instant::now();
        let made = tokio::time::timeout(self.limits.start_timeout, self.backend.create(id, token)).await;
        let found = match made {
            Ok(Ok(found)) => found,
            Ok(Err(e)) => {
                self.discard(id).await;
                return Err(e.context("the browser container would not start"));
            }
            Err(_) => {
                self.discard(id).await;
                anyhow::bail!("Docker did not start the browser container in time");
            }
        };
        if let Some(x) = self.entries.lock().await.get_mut(id) {
            x.url = found.url.clone();
            x.image = found.image.clone();
        }
        if !self.ready(&found.url, self.limits.start_timeout.saturating_sub(t.elapsed())).await {
            self.discard(id).await;
            anyhow::bail!("the browser in the new container was not ready in {}s", self.limits.start_timeout.as_secs());
        }
        tracing::info!(id, seconds = format!("{:.1}", t.elapsed().as_secs_f64()), "browser container ready");
        Ok(found.url)
    }

    /// Waits for a browser to answer as ready, for up to `within`.
    async fn ready(&self, url: &str, within: Duration) -> bool {
        let deadline = Instant::now() + within;
        loop {
            if self.backend.health(url).await.is_some() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }

    /// Lets a container a previous run left starting finish, or removes it.
    async fn settle(&self, id: &str, url: &str, within: Duration) {
        if self.ready(url, within).await {
            self.set(id, State::Idle).await;
        } else {
            self.discard(id).await;
        }
    }

    async fn set(&self, id: &str, state: State) {
        if let Some(x) = self.entries.lock().await.get_mut(id) {
            x.state = state;
            x.since = Instant::now();
        }
    }

    async fn discard(&self, id: &str) {
        self.entries.lock().await.remove(id);
        if let Err(e) = self.backend.remove(id).await {
            tracing::warn!(id, error = format!("{e:#}"), "container not removed");
        }
        self.refill_now.notify_one();
    }

    /// Ends a browser for good: its container is removed. Releasing one that is gone already is fine.
    pub async fn release(&self, id: &str) {
        let had = self.entries.lock().await.remove(id).is_some();
        if let Err(e) = self.backend.remove(id).await {
            tracing::warn!(id, error = format!("{e:#}"), "container not removed");
        }
        if had {
            tracing::info!(id, "browser released; container removed");
        }
        self.refill_now.notify_one();
    }

    /// A browser a session has, for a caller that lost track of it (the API after a restart).
    /// Only a leased browser is given out this way.
    pub async fn get(&self, id: &str) -> Option<Handed> {
        let known = self.entries.lock().await.get(id).filter(|x| x.state == State::Busy).map(|x| Handed { id: id.to_string(), url: x.url.clone(), token: x.token.clone(), cdp_path: x.cdp_path.clone() });
        if known.is_some() {
            return known;
        }
        // Another run of the launcher may have started it since this one looked.
        let found = self.backend.list().await.ok()?.into_iter().find(|f| f.id == id && f.running)?;
        let token = found.token.clone()?;
        if !self.backend.health(&found.url).await?.leased {
            return None;
        }
        let mut e = self.entries.lock().await;
        e.entry(id.to_string()).or_insert(Entry { url: found.url.clone(), token: token.clone(), state: State::Busy, own: false, since: Instant::now(), misses: 0, image: found.image, cdp_path: "/cdp".into() });
        Some(Handed { id: id.to_string(), url: found.url, token, cdp_path: "/cdp".into() })
    }

    /// Starts what the warm pool is short of, in the background.
    pub async fn refill(self: &Arc<Self>) {
        if self.failed_at.lock().await.is_some_and(|t| t.elapsed() < BACKOFF) {
            return;
        }
        let todo: Vec<(String, String)> = {
            let mut e = self.entries.lock().await;
            let have = e.values().filter(|x| x.state == State::Idle || (x.state == State::Starting && !x.own)).count();
            let mut todo = Vec::new();
            for _ in have..self.limits.min_idle {
                if !self.room(&e) {
                    break;
                }
                let (id, token) = fresh();
                e.insert(id.clone(), Entry { url: String::new(), token: token.clone(), state: State::Starting, own: false, since: Instant::now(), misses: 0, image: None, cdp_path: "/cdp".into() });
                todo.push((id, token));
            }
            todo
        };
        for (id, token) in todo {
            let pool = self.clone();
            tokio::spawn(async move {
                match pool.start(&id, &token).await {
                    Ok(_) => pool.set(&id, State::Idle).await,
                    Err(e) => {
                        tracing::error!(error = format!("{e:#}"), "the warm pool could not start a browser");
                        *pool.failed_at.lock().await = Some(Instant::now());
                    }
                }
            });
        }
    }

    /// Checks every ready and busy browser once. A busy browser that is no longer leased was let go
    /// (its session ended, or nobody connected to it for the orphan time): its container is removed.
    /// A container that stops answering is removed after a few checks. An unused container on an
    /// image that has since been replaced is removed too, and the warm pool starts a new one.
    pub async fn sweep(&self) {
        let current = self.backend.image().await;
        let checks: Vec<(String, String, State, Option<String>)> =
            self.entries.lock().await.iter().filter(|(_, x)| matches!(x.state, State::Idle | State::Busy)).map(|(id, x)| (id.clone(), x.url.clone(), x.state, x.image.clone())).collect();
        let healths = futures_util::future::join_all(checks.iter().map(|(_, url, ..)| self.backend.health(url))).await;
        let mut gone = Vec::new();
        {
            let mut e = self.entries.lock().await;
            for ((id, _, state, image), health) in checks.into_iter().zip(healths) {
                let Some(x) = e.get_mut(&id) else { continue };
                // It changed hands while it was being checked: the next sweep looks again.
                if x.state != state {
                    continue;
                }
                match health {
                    None => {
                        x.misses += 1;
                        if x.misses >= MISSES {
                            tracing::warn!(id, "browser stopped answering; removing its container");
                            gone.push(id);
                        }
                    }
                    Some(h) => {
                        x.misses = 0;
                        match (state, h.leased) {
                            (State::Busy, false) => {
                                tracing::info!(id, "browser was let go; removing its container");
                                gone.push(id);
                            }
                            (State::Idle, true) => {
                                tracing::warn!(id, "an unused browser was leased by someone else; leaving it to them");
                                x.state = State::Busy;
                            }
                            (State::Idle, false) if current.is_some() && image.is_some() && image != current => {
                                tracing::info!(id, "an unused browser runs an older image; replacing it");
                                gone.push(id);
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        for id in gone {
            self.discard(&id).await;
        }
        // Containers removed behind the launcher's back are forgotten.
        if let Ok(found) = self.backend.list().await {
            let there: std::collections::HashSet<String> = found.into_iter().map(|f| f.id).collect();
            self.entries.lock().await.retain(|id, x| x.state == State::Starting || x.state == State::Handing || there.contains(id));
        }
    }

    /// Keeps the warm pool full and the browsers checked, for the life of the launcher.
    pub fn spawn(self: &Arc<Self>, sweep_every: Duration) {
        let pool = self.clone();
        tokio::spawn(async move {
            loop {
                pool.refill().await;
                let _ = tokio::time::timeout(Duration::from_secs(1), pool.refill_now.notified()).await;
            }
        });
        let pool = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(sweep_every);
            tick.tick().await;
            loop {
                tick.tick().await;
                pool.sweep().await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as Sync;

    /// Docker and the browsers, in memory.
    #[derive(Default)]
    struct Fake {
        boxes: Sync<HashMap<String, FakeBox>>,
        image: Sync<String>,
        /// Containers that will never have a ready browser.
        broken: Sync<bool>,
        created: Sync<usize>,
    }

    #[derive(Clone)]
    struct FakeBox {
        token: String,
        leased: bool,
        answers: bool,
        image: String,
        ready_at: Instant,
    }

    impl Fake {
        fn by_url(&self, url: &str) -> Option<(String, FakeBox)> {
            let id = url.strip_prefix("http://b-")?;
            self.boxes.lock().unwrap().get(id).map(|b| (id.to_string(), b.clone()))
        }
        fn leased(&self) -> usize {
            self.boxes.lock().unwrap().values().filter(|b| b.leased).count()
        }
        fn total(&self) -> usize {
            self.boxes.lock().unwrap().len()
        }
    }

    impl Backend for Arc<Fake> {
        async fn create(&self, id: &str, token: &str) -> anyhow::Result<Found> {
            *self.created.lock().unwrap() += 1;
            let image = self.image.lock().unwrap().clone();
            let answers = !*self.broken.lock().unwrap();
            self.boxes.lock().unwrap().insert(id.into(), FakeBox { token: token.into(), leased: false, answers, image: image.clone(), ready_at: Instant::now() + Duration::from_millis(30) });
            Ok(Found { id: id.into(), url: format!("http://b-{id}"), token: Some(token.into()), running: true, age: Duration::ZERO, image: Some(image) })
        }
        async fn list(&self) -> anyhow::Result<Vec<Found>> {
            Ok(self.boxes.lock().unwrap().iter().map(|(id, b)| Found { id: id.clone(), url: format!("http://b-{id}"), token: Some(b.token.clone()), running: true, age: Duration::from_secs(600), image: Some(b.image.clone()) }).collect())
        }
        async fn remove(&self, id: &str) -> anyhow::Result<()> {
            self.boxes.lock().unwrap().remove(id);
            Ok(())
        }
        async fn health(&self, url: &str) -> Option<Health> {
            let (_, b) = self.by_url(url)?;
            (b.answers && Instant::now() >= b.ready_at).then_some(Health { leased: b.leased })
        }
        async fn lease(&self, url: &str, token: &str) -> Leased {
            let Some((id, b)) = self.by_url(url) else { return Leased::Failed(anyhow::anyhow!("gone")) };
            if b.token != token {
                return Leased::Failed(anyhow::anyhow!("wrong token"));
            }
            if b.leased {
                return Leased::Taken;
            }
            self.boxes.lock().unwrap().get_mut(&id).unwrap().leased = true;
            Leased::Ok { cdp_path: "/cdp".into() }
        }
        async fn image(&self) -> Option<String> {
            Some(self.image.lock().unwrap().clone())
        }
    }

    fn pool(min_idle: usize, max: Option<usize>) -> (Arc<Fake>, Arc<Pool<Arc<Fake>>>) {
        let fake = Arc::new(Fake::default());
        *fake.image.lock().unwrap() = "sha256:one".into();
        let pool = Pool::new(fake.clone(), Limits { min_idle, max, start_timeout: Duration::from_secs(2) });
        (fake, pool)
    }

    async fn settled<F: Fn() -> bool>(f: F) -> bool {
        for _ in 0..100 {
            if f() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        false
    }

    async fn idle(pool: &Arc<Pool<Arc<Fake>>>) -> usize {
        pool.status().await.idle
    }

    #[tokio::test]
    async fn the_warm_pool_fills_and_refills_after_a_hand_out() {
        let (fake, pool) = pool(2, None);
        pool.refill().await;
        assert!(settled(|| fake.total() == 2).await);
        for _ in 0..50 {
            if idle(&pool).await == 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(idle(&pool).await, 2);

        let handed = pool.acquire().await.unwrap();
        assert_eq!(fake.leased(), 1, "the browser is leased before it is handed out");
        assert!(!handed.token.is_empty());
        pool.refill().await;
        for _ in 0..50 {
            if idle(&pool).await == 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(idle(&pool).await, 2, "another browser is warmed for the next caller");
        assert_eq!(pool.status().await.busy, 1);
    }

    #[tokio::test]
    async fn with_an_empty_pool_a_browser_is_started_for_the_caller() {
        let (fake, pool) = pool(0, None);
        let handed = pool.acquire().await.unwrap();
        assert!(fake.by_url(&handed.url).unwrap().1.leased);
        let st = pool.status().await;
        assert_eq!((st.busy, st.idle), (1, 0));
    }

    #[tokio::test]
    async fn each_browser_has_its_own_token() {
        let (_, pool) = pool(0, None);
        let a = pool.acquire().await.unwrap();
        let b = pool.acquire().await.unwrap();
        assert_ne!(a.token, b.token);
        assert_ne!(a.id, b.id);
        assert!(valid_id(&a.id) && valid_id(&b.id));
    }

    #[tokio::test]
    async fn the_maximum_is_never_passed() {
        let (fake, pool) = pool(2, Some(3));
        pool.refill().await;
        let mut handed = Vec::new();
        for _ in 0..3 {
            handed.push(pool.acquire().await.unwrap());
            pool.refill().await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(matches!(pool.acquire().await, Err(AcquireError::Busy)), "a fourth is refused as busy");
        assert!(fake.total() <= 3);
        // One is released: there is room again.
        pool.release(&handed[0].id).await;
        assert!(pool.acquire().await.is_ok());
        assert!(fake.total() <= 3);
    }

    #[tokio::test]
    async fn the_warm_pool_stays_inside_the_maximum() {
        let (fake, pool) = pool(5, Some(2));
        pool.refill().await;
        tokio::time::sleep(Duration::from_millis(150)).await;
        pool.refill().await;
        assert_eq!(fake.total(), 2);
    }

    #[tokio::test]
    async fn releasing_removes_the_container_and_twice_is_fine() {
        let (fake, pool) = pool(0, None);
        let handed = pool.acquire().await.unwrap();
        pool.release(&handed.id).await;
        assert_eq!(fake.total(), 0);
        pool.release(&handed.id).await;
        assert_eq!(pool.status().await.busy, 0);
    }

    #[tokio::test]
    async fn a_restarted_launcher_keeps_busy_browsers_and_reuses_ready_ones() {
        let (fake, first) = pool(1, None);
        first.refill().await;
        let busy = first.acquire().await.unwrap();
        tokio::time::sleep(Duration::from_millis(150)).await;
        let before = fake.total();
        drop(first);

        let second = Pool::new(fake.clone(), Limits { min_idle: 1, max: None, start_timeout: Duration::from_secs(2) });
        second.adopt().await.unwrap();
        assert_eq!(fake.total(), before, "nothing was removed");
        assert!(fake.by_url(&busy.url).unwrap().1.leased, "the busy browser is untouched");
        let st = second.status().await;
        assert_eq!(st.busy, 1);
        let again = second.get(&busy.id).await.unwrap();
        assert_eq!((again.url, again.token), (busy.url.clone(), busy.token.clone()), "its address and token can be had again");
        let next = second.acquire().await.unwrap();
        assert_ne!(next.id, busy.id, "a busy browser is never handed out twice");
    }

    #[tokio::test]
    async fn a_container_a_previous_run_left_broken_is_removed() {
        let (fake, pool) = pool(0, None);
        fake.boxes.lock().unwrap().insert("aaaaaaaaaaaa".into(), FakeBox { token: "t".into(), leased: false, answers: false, image: "x".into(), ready_at: Instant::now() });
        pool.adopt().await.unwrap();
        assert_eq!(fake.total(), 0);
    }

    #[tokio::test]
    async fn a_browser_that_was_let_go_is_removed() {
        let (fake, pool) = pool(0, None);
        let handed = pool.acquire().await.unwrap();
        pool.sweep().await;
        assert_eq!(fake.total(), 1, "a leased browser is kept");
        // Its daemon released Chrome: nobody was connected for the orphan time.
        fake.boxes.lock().unwrap().get_mut(&handed.id).unwrap().leased = false;
        pool.sweep().await;
        assert_eq!(fake.total(), 0);
    }

    #[tokio::test]
    async fn a_browser_that_stops_answering_is_removed_after_a_few_checks() {
        let (fake, pool) = pool(0, None);
        let handed = pool.acquire().await.unwrap();
        fake.boxes.lock().unwrap().get_mut(&handed.id).unwrap().answers = false;
        pool.sweep().await;
        assert_eq!(fake.total(), 1, "one missed check is not enough");
        for _ in 0..MISSES {
            pool.sweep().await;
        }
        assert_eq!(fake.total(), 0);
    }

    #[tokio::test]
    async fn unused_browsers_on_an_old_image_are_replaced_and_busy_ones_are_not() {
        let (fake, pool) = pool(1, None);
        pool.refill().await;
        let busy = pool.acquire().await.unwrap();
        pool.refill().await;
        for _ in 0..50 {
            if idle(&pool).await == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        *fake.image.lock().unwrap() = "sha256:two".into();
        pool.sweep().await;
        assert!(fake.by_url(&busy.url).is_some(), "the busy browser stays on its image");
        pool.refill().await;
        for _ in 0..50 {
            if idle(&pool).await == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let images: Vec<String> = fake.boxes.lock().unwrap().values().filter(|b| !b.leased).map(|b| b.image.clone()).collect();
        assert!(!images.is_empty() && images.iter().all(|i| i == "sha256:two"), "{images:?}");
    }

    #[tokio::test]
    async fn a_container_that_never_becomes_ready_is_not_left_behind() {
        let (fake, pool) = pool(0, None);
        *fake.broken.lock().unwrap() = true;
        let started = Pool::new(fake.clone(), Limits { min_idle: 0, max: None, start_timeout: Duration::from_millis(300) });
        drop(pool);
        assert!(matches!(started.acquire().await, Err(AcquireError::Failed(_))));
        assert_eq!(fake.total(), 0);
        assert_eq!(started.status().await, Status { idle: 0, busy: 0, starting: 0, max: None, min_idle: 0 });
    }

    #[tokio::test]
    async fn a_browser_someone_else_leased_is_not_handed_out() {
        let (fake, pool) = pool(1, None);
        pool.refill().await;
        for _ in 0..50 {
            if idle(&pool).await == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        // Another run of the launcher took the ready one first.
        for b in fake.boxes.lock().unwrap().values_mut() {
            b.leased = true;
        }
        let handed = pool.acquire().await.unwrap();
        assert_eq!(fake.leased(), 2, "a different browser was started and leased");
        assert!(fake.boxes.lock().unwrap().contains_key(&handed.id));
    }

    #[test]
    fn ids_are_checked() {
        assert!(valid_id("0123456789ab"));
        assert!(!valid_id("../../etc"));
        assert!(!valid_id("0123456789AB"));
        assert!(!valid_id(""));
    }
}
