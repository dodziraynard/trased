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

/// A fixed set of browser containers. Starting containers on demand would mean
/// giving the API the Docker socket; a pool wiped between leases avoids that.
pub struct Pool {
    slots: Vec<Slot>,
    busy: Mutex<Vec<bool>>,
    http: reqwest::Client,
    /// Sent to every browserd as a bearer token, when one is set.
    token: Option<String>,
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
        Ok(Pool { busy: Mutex::new(vec![false; slots.len()]), slots, http, token: token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) })
    }

    /// The token browserd expects, for the DevTools socket.
    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    fn post(&self, url: String) -> reqwest::RequestBuilder {
        let req = self.http.post(url);
        match &self.token {
            Some(token) => req.bearer_auth(token),
            None => req,
        }
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub async fn free(&self) -> usize {
        self.busy.lock().await.iter().filter(|b| !**b).count()
    }

    /// Claims a free slot of `mode` and starts its browser. Returns the slot and
    /// the WebSocket URL of the browser's DevTools endpoint.
    pub async fn lease(&self, mode: &str) -> Result<(usize, String), PoolError> {
        let Some(slot) = self.reserve(mode, &[]).await else { return Err(PoolError::NoneFree) };
        self.start_reserved(slot).await.map(|ws| (slot, ws))
    }

    /// Marks a free slot of `mode` as taken, without starting its browser. `skip` are slots already tried.
    pub async fn reserve(&self, mode: &str, skip: &[usize]) -> Option<usize> {
        let mut busy = self.busy.lock().await;
        let i = (0..self.slots.len()).find(|&i| !busy[i] && self.slots[i].mode == mode && !skip.contains(&i))?;
        busy[i] = true;
        Some(i)
    }

    /// Starts the browser of a reserved slot. A slot whose browser will not start is freed.
    pub async fn start_reserved(&self, slot: usize) -> Result<String, PoolError> {
        match self.start(slot).await {
            Ok(ws) => Ok(ws),
            Err(e) => {
                self.busy.lock().await[slot] = false;
                Err(PoolError::Failed(e))
            }
        }
    }

    /// Frees a reserved slot whose browser was never started.
    pub async fn unreserve(&self, slot: usize) {
        self.busy.lock().await[slot] = false;
    }

    /// Marks a slot as in use by a session picked up from a previous run. Its browser is left as it is.
    pub async fn hold(&self, slot: usize) {
        self.busy.lock().await[slot] = true;
    }

    /// The address a slot is known by, which outlives a restart.
    pub fn url_of(&self, slot: usize) -> &str {
        &self.slots[slot].url
    }

    pub fn slot_at(&self, url: &str) -> Option<usize> {
        self.slots.iter().position(|s| s.url == url.trim_end_matches('/'))
    }

    /// The DevTools endpoint of a slot's browser, as `lease` returns it.
    pub fn cdp_url(&self, slot: usize) -> String {
        let base = &self.slots[slot].url;
        format!("{}/cdp", base.replacen("https://", "wss://", 1).replacen("http://", "ws://", 1))
    }

    /// How many message boxes the slot's daemon accepted while nobody was connected to its browser.
    /// 0 when it does not say (an older daemon, or one that can't be reached).
    pub async fn boxes_accepted(&self, slot: usize) -> u64 {
        let asked = self.http.get(format!("{}/health", self.slots[slot].url)).timeout(Duration::from_secs(3)).send().await;
        match asked {
            Ok(res) => res.json::<Value>().await.ok().and_then(|v| v["boxes_accepted"].as_u64()).unwrap_or(0),
            Err(_) => 0,
        }
    }

    /// Whether everything the slot's browser loads leaves through its daemon's guard, which connects
    /// only to public addresses. False when the daemon does not say so: an older one, or one that can't be reached.
    pub async fn egress_guarded(&self, slot: usize) -> bool {
        let asked = self.http.get(format!("{}/health", self.slots[slot].url)).timeout(Duration::from_secs(3)).send().await;
        match asked {
            Ok(res) => res.json::<Value>().await.ok().is_some_and(|v| v["egress"] == "guarded"),
            Err(_) => false,
        }
    }

    /// Kills the browser at `url`, whether or not this pool has it as busy. For a browser a previous run left behind.
    pub async fn release_at(&self, url: &str) {
        match self.slot_at(url) {
            Some(slot) => self.release(slot).await,
            None => {
                let _ = self.post(format!("{}/release", url.trim_end_matches('/'))).send().await;
            }
        }
    }

    async fn start(&self, slot: usize) -> anyhow::Result<String> {
        let base = &self.slots[slot].url;
        let res = self.post(format!("{base}/lease")).send().await?;
        let status = res.status();
        let body: Value = res.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            anyhow::bail!("browser slot {slot} did not start ({status}): {}", body["error"].as_str().unwrap_or("no detail"));
        }
        let path = body["cdp_path"].as_str().unwrap_or("/cdp");
        let ws_base = base.replacen("https://", "wss://", 1).replacen("http://", "ws://", 1);
        Ok(format!("{ws_base}{path}"))
    }

    /// Kills the slot's browser, wipes its profile and frees the slot.
    pub async fn release(&self, slot: usize) {
        let base = &self.slots[slot].url;
        if let Err(e) = self.post(format!("{base}/release")).send().await {
            tracing::warn!(slot, error = %e, "browser slot did not confirm release");
        }
        self.busy.lock().await[slot] = false;
    }
}

#[cfg(test)]
mod tests {
    use super::Pool;

    #[test]
    fn parses_slots() {
        let pool = Pool::parse("headless:http://browser-1:7400, headful:http://browser-h1:7400/", Some(" secret ".into())).unwrap();
        assert_eq!(pool.len(), 2);
        assert_eq!(pool.slots[1].mode, "headful");
        assert_eq!(pool.slots[1].url, "http://browser-h1:7400");
        assert_eq!(pool.token(), Some("secret"));
        assert!(Pool::parse("", None).unwrap().is_empty());
        assert_eq!(Pool::parse("", Some("  ".into())).unwrap().token(), None);
        assert!(Pool::parse("http://browser-1:7400", None).is_err());
    }
}
