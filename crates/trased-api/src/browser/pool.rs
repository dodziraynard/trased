use std::time::Duration;

use serde_json::Value;
use tokio::sync::Mutex;

#[derive(Debug, Clone)]
pub struct Slot {
    /// "headless" or "headful".
    pub mode: String,
    /// The slot's browserd, e.g. `http://browser-1:7400`.
    pub url: String,
}

#[derive(Debug)]
pub enum PoolError {
    /// Every slot of the wanted mode is in use, or none is configured.
    NoneFree,
    /// A slot was free but its browser would not start.
    Failed(anyhow::Error),
}

/// A browser the launcher handed out: a container of its own, with a token of its own.
#[derive(Debug, Clone, serde::Deserialize)]
struct Launched {
    id: String,
    url: String,
    token: String,
    cdp_path: String,
}

/// Counts for the admin pages, the same in either mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    /// Browsers there can be at once: the fixed slots, or the launcher's maximum. None for no cap.
    pub total: Option<usize>,
    pub busy: usize,
    /// Launcher mode only: ready browsers waiting, and ones starting.
    pub idle: usize,
    pub starting: usize,
}

enum Mode {
    /// A fixed set of browser containers, wiped between leases. All share one token.
    Fixed { slots: Vec<Slot>, busy: Mutex<Vec<bool>>, token: Option<String> },
    /// A container per session from trased-launcher. A slot is this run's handle on one of them;
    /// slots are reused once released.
    Launcher { url: String, token: String, leased: std::sync::Mutex<Vec<Option<Launched>>> },
}

/// Where sessions get their browsers.
pub struct Pool {
    mode: Mode,
    http: reqwest::Client,
}

impl Pool {
    /// Parses `TRASED_BROWSER_SLOTS`: comma-separated `mode:url` entries, e.g.
    /// `headless:http://browser-1:7400,headful:http://browser-h1:7400`.
    pub fn parse(spec: &str, token: Option<String>) -> anyhow::Result<Pool> {
        let mut slots = Vec::new();
        for entry in spec.split(',').map(str::trim).filter(|e| !e.is_empty()) {
            let (mode, url) = entry
                .split_once(':')
                .filter(|(m, _)| *m == "headless" || *m == "headful")
                .ok_or_else(|| anyhow::anyhow!("bad browser slot {entry:?}: expected headless:<url> or headful:<url>"))?;
            slots.push(Slot { mode: mode.to_string(), url: url.trim_end_matches('/').to_string() });
        }
        let http = reqwest::Client::builder().timeout(Duration::from_secs(30)).build()?;
        let token = token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        Ok(Pool { mode: Mode::Fixed { busy: Mutex::new(vec![false; slots.len()]), slots, token }, http })
    }

    /// Browsers from trased-launcher at `url`, called with `token`.
    pub fn launcher(url: &str, token: &str) -> anyhow::Result<Pool> {
        let token = token.trim().to_string();
        anyhow::ensure!(!token.is_empty(), "TRASED_LAUNCHER_TOKEN must be set with TRASED_LAUNCHER_URL");
        // A cold start includes a container starting and its Chrome checking itself.
        let http = reqwest::Client::builder().timeout(Duration::from_secs(90)).build()?;
        Ok(Pool { mode: Mode::Launcher { url: url.trim_end_matches('/').to_string(), token, leased: std::sync::Mutex::default() }, http })
    }

    pub fn is_launcher(&self) -> bool {
        matches!(self.mode, Mode::Launcher { .. })
    }

    /// The token the fixed browsers expect. None in launcher mode, where each browser has its own.
    pub fn token(&self) -> Option<&str> {
        match &self.mode {
            Mode::Fixed { token, .. } => token.as_deref(),
            Mode::Launcher { .. } => None,
        }
    }

    /// Whether every browser call carries a token: the shared one, or each browser's own.
    pub fn tokened(&self) -> bool {
        match &self.mode {
            Mode::Fixed { token, .. } => token.is_some(),
            Mode::Launcher { .. } => true,
        }
    }

    /// The token a slot's browser expects, for its DevTools socket and its daemon.
    pub fn token_of(&self, slot: usize) -> Option<String> {
        match &self.mode {
            Mode::Fixed { token, .. } => token.clone(),
            Mode::Launcher { leased, .. } => leased.lock().unwrap().get(slot).cloned().flatten().map(|l| l.token),
        }
    }

    fn post(&self, url: String, token: Option<String>) -> reqwest::RequestBuilder {
        let req = self.http.post(url);
        match token {
            Some(token) => req.bearer_auth(token),
            None => req,
        }
    }

    /// How many fixed slots there are. 0 in launcher mode.
    pub fn len(&self) -> usize {
        match &self.mode {
            Mode::Fixed { slots, .. } => slots.len(),
            Mode::Launcher { .. } => 0,
        }
    }

    /// Whether no session can ever get a browser here.
    pub fn is_empty(&self) -> bool {
        match &self.mode {
            Mode::Fixed { slots, .. } => slots.is_empty(),
            Mode::Launcher { .. } => false,
        }
    }

    pub async fn counts(&self) -> Counts {
        match &self.mode {
            Mode::Fixed { slots, busy, .. } => Counts { total: Some(slots.len()), busy: busy.lock().await.iter().filter(|b| **b).count(), idle: 0, starting: 0 },
            Mode::Launcher { url, token, leased } => {
                let mine = leased.lock().unwrap().iter().filter(|l| l.is_some()).count();
                let asked = self.http.get(format!("{url}/status")).bearer_auth(token).timeout(Duration::from_secs(3)).send().await;
                let status: Value = match asked {
                    Ok(res) if res.status().is_success() => res.json().await.unwrap_or(Value::Null),
                    _ => Value::Null,
                };
                let n = |k: &str| status[k].as_u64().map(|n| n as usize);
                Counts { total: n("max"), busy: n("busy").unwrap_or(mine), idle: n("idle").unwrap_or(0), starting: n("starting").unwrap_or(0) }
            }
        }
    }

    /// Claims a free slot of `mode` and starts its browser. Returns the slot and
    /// the WebSocket URL of the browser's DevTools endpoint.
    pub async fn lease(&self, mode: &str) -> Result<(usize, String), PoolError> {
        let slot = self.reserve(mode, &[]).await?;
        self.start_reserved(slot).await.map(|ws| (slot, ws))
    }

    /// Takes a browser for a new session. In fixed mode a free slot of `mode` is marked as taken,
    /// its browser not started yet; `skip` are slots already tried. In launcher mode the launcher
    /// hands over a browser of its own, started already.
    pub async fn reserve(&self, mode: &str, skip: &[usize]) -> Result<usize, PoolError> {
        match &self.mode {
            Mode::Fixed { slots, busy, .. } => {
                let mut busy = busy.lock().await;
                let i = (0..slots.len()).find(|&i| !busy[i] && slots[i].mode == mode && !skip.contains(&i)).ok_or(PoolError::NoneFree)?;
                busy[i] = true;
                Ok(i)
            }
            Mode::Launcher { url, token, .. } => {
                if mode != "headless" {
                    return Err(PoolError::NoneFree);
                }
                let res = self.post(format!("{url}/acquire"), Some(token.clone())).send().await.map_err(|e| PoolError::Failed(anyhow::anyhow!("the launcher can't be reached: {e}")))?;
                match res.status().as_u16() {
                    200 => {}
                    503 => return Err(PoolError::NoneFree),
                    status => return Err(PoolError::Failed(anyhow::anyhow!("the launcher could not start a browser ({status})"))),
                }
                let launched: Launched = res.json().await.map_err(|e| PoolError::Failed(e.into()))?;
                Ok(self.place(launched))
            }
        }
    }

    /// Gives a launched browser a slot: the first free one.
    fn place(&self, launched: Launched) -> usize {
        let Mode::Launcher { leased, .. } = &self.mode else { unreachable!("only launched browsers are placed") };
        let mut leased = leased.lock().unwrap();
        match leased.iter().position(Option::is_none) {
            Some(i) => {
                leased[i] = Some(launched);
                i
            }
            None => {
                leased.push(Some(launched));
                leased.len() - 1
            }
        }
    }

    fn launched(&self, slot: usize) -> Option<Launched> {
        match &self.mode {
            Mode::Launcher { leased, .. } => leased.lock().unwrap().get(slot).cloned().flatten(),
            Mode::Fixed { .. } => None,
        }
    }

    /// Starts the browser of a reserved slot. A slot whose browser will not start is freed.
    pub async fn start_reserved(&self, slot: usize) -> Result<String, PoolError> {
        if let Some(l) = self.launched(slot) {
            // The launcher started it before handing it over.
            return Ok(format!("{}{}", ws_of(&l.url), l.cdp_path));
        }
        match self.start(slot).await {
            Ok(ws) => Ok(ws),
            Err(e) => {
                self.unreserve(slot).await;
                Err(PoolError::Failed(e))
            }
        }
    }

    /// Lets go of a slot without touching its browser: it was never this session's to start, or
    /// another run of the server has it now.
    pub async fn unreserve(&self, slot: usize) {
        match &self.mode {
            Mode::Fixed { busy, .. } => busy.lock().await[slot] = false,
            Mode::Launcher { leased, .. } => {
                if let Some(l) = leased.lock().unwrap().get_mut(slot) {
                    *l = None;
                }
            }
        }
    }

    /// Gives back a browser this run took and did not use. In launcher mode its container goes.
    pub async fn discard(&self, slot: usize) {
        if self.is_launcher() {
            self.release(slot).await;
        } else {
            self.unreserve(slot).await;
        }
    }

    /// Marks a slot as in use by a session picked up from a previous run. Its browser is left as it is.
    pub async fn hold(&self, slot: usize) {
        if let Mode::Fixed { busy, .. } = &self.mode {
            busy.lock().await[slot] = true;
        }
    }

    /// The address a slot is known by, which outlives a restart.
    pub fn url_of(&self, slot: usize) -> String {
        match &self.mode {
            Mode::Fixed { slots, .. } => slots[slot].url.clone(),
            Mode::Launcher { .. } => self.launched(slot).map(|l| l.url).unwrap_or_default(),
        }
    }

    /// The launcher's id for a slot's browser, which outlives a restart of either side. None in fixed mode.
    pub fn launcher_id_of(&self, slot: usize) -> Option<String> {
        self.launched(slot).map(|l| l.id)
    }

    /// The slot of the browser a session from a previous run was on, taking it back from the
    /// launcher in launcher mode. None when that browser can't be had.
    pub async fn find(&self, url: &str, launcher_id: Option<&str>) -> Option<usize> {
        match &self.mode {
            Mode::Fixed { slots, .. } => slots.iter().position(|s| s.url == url.trim_end_matches('/')),
            Mode::Launcher { url: base, token, .. } => {
                let id = launcher_id?;
                let res = self.http.get(format!("{base}/browsers/{id}")).bearer_auth(token).timeout(Duration::from_secs(10)).send().await.ok()?;
                if !res.status().is_success() {
                    return None;
                }
                let launched: Launched = res.json().await.ok()?;
                Some(self.place(launched))
            }
        }
    }

    /// The DevTools endpoint of a slot's browser, as `lease` returns it.
    pub fn cdp_url(&self, slot: usize) -> String {
        match self.launched(slot) {
            Some(l) => format!("{}{}", ws_of(&l.url), l.cdp_path),
            None => format!("{}/cdp", ws_of(&self.url_of(slot))),
        }
    }

    async fn health(&self, slot: usize) -> Option<Value> {
        let res = self.http.get(format!("{}/health", self.url_of(slot))).timeout(Duration::from_secs(3)).send().await.ok()?;
        res.json::<Value>().await.ok()
    }

    /// How many message boxes the slot's daemon accepted while nobody was connected to its browser.
    /// 0 when it does not say (an older daemon, or one that can't be reached).
    pub async fn boxes_accepted(&self, slot: usize) -> u64 {
        self.health(slot).await.and_then(|v| v["boxes_accepted"].as_u64()).unwrap_or(0)
    }

    /// Whether everything the slot's browser loads leaves through its daemon's guard, which connects
    /// only to public addresses. False when the daemon does not say so: an older one, or one that can't be reached.
    pub async fn egress_guarded(&self, slot: usize) -> bool {
        self.health(slot).await.is_some_and(|v| v["egress"] == "guarded")
    }

    /// Ends the browser a previous run left behind, whether or not this pool has it as busy.
    pub async fn release_at(&self, url: &str, launcher_id: Option<&str>) {
        match &self.mode {
            Mode::Fixed { slots, token, .. } => match slots.iter().position(|s| s.url == url.trim_end_matches('/')) {
                Some(slot) => self.release(slot).await,
                None => {
                    let _ = self.post(format!("{}/release", url.trim_end_matches('/')), token.clone()).send().await;
                }
            },
            Mode::Launcher { .. } => {
                if let Some(id) = launcher_id {
                    self.release_launched(id).await;
                }
            }
        }
    }

    async fn release_launched(&self, id: &str) {
        let Mode::Launcher { url, token, leased } = &self.mode else { return };
        leased.lock().unwrap().iter_mut().filter(|l| l.as_ref().is_some_and(|l| l.id == id)).for_each(|l| *l = None);
        let sent = self.post(format!("{url}/release"), Some(token.clone())).json(&serde_json::json!({ "id": id })).send().await;
        if let Err(e) = sent.and_then(|r| r.error_for_status()) {
            tracing::warn!(browser = id, error = %e, "the launcher did not confirm a release");
        }
    }

    async fn start(&self, slot: usize) -> anyhow::Result<String> {
        let base = self.url_of(slot);
        let res = self.post(format!("{base}/lease"), self.token_of(slot)).send().await?;
        let status = res.status();
        let body: Value = res.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            anyhow::bail!("browser slot {slot} did not start ({status}): {}", body["error"].as_str().unwrap_or("no detail"));
        }
        let path = body["cdp_path"].as_str().unwrap_or("/cdp");
        Ok(format!("{}{path}", ws_of(&base)))
    }

    /// Kills the slot's browser and frees the slot: in fixed mode its profile is wiped, in
    /// launcher mode its container is removed.
    pub async fn release(&self, slot: usize) {
        match &self.mode {
            Mode::Fixed { slots, busy, token } => {
                let base = &slots[slot].url;
                if let Err(e) = self.post(format!("{base}/release"), token.clone()).send().await {
                    tracing::warn!(slot, error = %e, "browser slot did not confirm release");
                }
                busy.lock().await[slot] = false;
            }
            Mode::Launcher { .. } => {
                if let Some(l) = self.launched(slot) {
                    self.release_launched(&l.id).await;
                }
            }
        }
    }
}

fn ws_of(base: &str) -> String {
    base.replacen("https://", "wss://", 1).replacen("http://", "ws://", 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_slots() {
        let pool = Pool::parse("headless:http://browser-1:7400, headful:http://browser-h1:7400/", Some(" secret ".into())).unwrap();
        assert_eq!(pool.len(), 2);
        let Mode::Fixed { slots, .. } = &pool.mode else { panic!() };
        assert_eq!(slots[1].mode, "headful");
        assert_eq!(slots[1].url, "http://browser-h1:7400");
        assert_eq!(pool.token(), Some("secret"));
        assert!(Pool::parse("", None).unwrap().is_empty());
        assert_eq!(Pool::parse("", Some("  ".into())).unwrap().token(), None);
        assert!(Pool::parse("http://browser-1:7400", None).is_err());
    }

    fn launched(id: &str, n: u8) -> Launched {
        Launched { id: id.into(), url: format!("http://10.0.0.{n}:7400"), token: format!("token-{id}"), cdp_path: "/cdp".into() }
    }

    #[tokio::test]
    async fn each_launched_browser_is_reached_with_its_own_token() {
        let pool = Pool::launcher("http://launcher:7500/", "t").unwrap();
        assert!(Pool::launcher("http://launcher:7500", " ").is_err(), "a launcher needs a token");
        let a = pool.place(launched("aaaaaaaaaaaa", 1));
        let b = pool.place(launched("bbbbbbbbbbbb", 2));
        assert_ne!(a, b);
        assert_eq!(pool.token_of(a).as_deref(), Some("token-aaaaaaaaaaaa"));
        assert_eq!(pool.token_of(b).as_deref(), Some("token-bbbbbbbbbbbb"));
        assert_eq!(pool.cdp_url(b), "ws://10.0.0.2:7400/cdp");
        assert_eq!(pool.launcher_id_of(a).as_deref(), Some("aaaaaaaaaaaa"));
        assert_eq!(pool.token(), None, "there is no shared token");
        assert!(pool.tokened() && !pool.is_empty());
        // A slot let go is reused, and its old browser's token goes with it.
        pool.unreserve(a).await;
        assert_eq!(pool.token_of(a), None);
        let c = pool.place(launched("cccccccccccc", 3));
        assert_eq!(c, a);
        assert_eq!(pool.token_of(c).as_deref(), Some("token-cccccccccccc"));
    }
}
