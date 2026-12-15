//! browserd: the one process in a `trased-browser` container. It owns at most
//! one Chrome at a time.
//!
//! - `POST /lease` starts Chrome on a fresh profile and reports it ready. With `?only_if_free=1` it
//!   refuses (409) when Chrome is leased already, so two callers can never both take one browser.
//! - `GET  /cdp` is Chrome's DevTools socket, proxied, so Chrome itself only
//!   ever listens on loopback.
//! - `POST /release` kills Chrome and wipes the profile.
//!
//! Chrome belongs to the lease, not to a connection: when `trased-api` restarts, its socket
//! drops and Chrome carries on, with its pages as they were, for the next run to connect to.
//! A Chrome nobody has been connected to for `BROWSERD_ORPHAN_SECONDS` (15 minutes unless set;
//! 0 for never) is taken to be abandoned and is released.
//!
//! While nobody is connected, the daemon minds the pages itself: a page that puts up an alert or
//! confirm box freezes until it is answered, and a page frozen when the server comes back can't
//! be picked up. The daemon accepts such boxes and counts them, for `/health` to report.
//!
//! Everything the leased Chrome loads leaves through the guard (`guard.rs`), which connects only
//! to public addresses. `BROWSERD_EGRESS=open` runs without it, for work on a developer's machine;
//! `BROWSERD_EGRESS_ALLOW` names `host:port` pairs the guard lets through though they are private.
//!
//! It must only be reachable from `trased-api`, on the internal `browser-ctl`
//! network. With `BROWSERD_TOKEN` set, every call but `/health` must also carry
//! that token as a bearer.

mod guard;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::extract::{Query, Request, State};
use axum::extract::ws::{Message as ClientMsg, WebSocket, WebSocketUpgrade};
use axum::http::StatusCode;
use axum::http::header::AUTHORIZATION;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use subtle::ConstantTimeEq;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tokio_tungstenite::tungstenite::Message as ChromeMsg;

const DEBUG_PORT: u16 = 9222;
const START_TIMEOUT: Duration = Duration::from_secs(20);

struct Lease {
    child: Child,
    profile: PathBuf,
    ws_url: String,
    version: String,
}

struct Daemon {
    mode: String,
    chrome_bin: String,
    extra_flags: Vec<String>,
    profiles: PathBuf,
    lease: Mutex<Option<Lease>>,
    /// Held for the whole of a lease, so a check that nobody has the browser stays true until it is taken.
    leasing: Mutex<()>,
    /// Why Chrome could not start when this container booted, if it could not.
    fault: Option<String>,
    /// The token callers must send, when one is set.
    token: Option<String>,
    /// How many DevTools connections are open right now.
    clients: AtomicUsize,
    /// When the leased Chrome was last left with nobody connected: its start, or the last disconnect.
    alone_since: std::sync::Mutex<Instant>,
    /// How long a leased Chrome may sit with nobody connected. None for as long as it likes.
    orphan_after: Option<Duration>,
    /// Minds the pages while nobody is connected. Dropped, which ends it, when someone connects.
    sitter: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// Message boxes accepted since the last connection ended.
    boxes: Arc<AtomicUsize>,
    /// Whether Chrome's traffic goes through the guard. False only when it was switched off on purpose.
    guarded: bool,
}

impl Daemon {
    async fn release(&self) {
        let Some(mut lease) = self.lease.lock().await.take() else { return };
        // Chrome runs in its own process group, so its renderers go with it.
        self.unmind();
        if let Some(pid) = lease.child.id() {
            unsafe { libc::killpg(pid as i32, libc::SIGKILL) };
        }
        let _ = lease.child.kill().await;
        let _ = tokio::fs::remove_dir_all(&lease.profile).await;
        tracing::info!("released");
    }

    async fn start(&self) -> anyhow::Result<Value> {
        self.release().await;
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
        let profile = self.profiles.join(format!("p{n}"));
        tokio::fs::create_dir_all(profile.join("Default")).await?;
        // Chrome's password manager opens a dialog over the tab after a sign-in (a save prompt or a
        // data-breach warning), and while it is open no click reaches the page.
        let prefs = json!({ "credentials_enable_service": false, "profile": { "password_manager_enabled": false, "password_manager_leak_detection": false } });
        tokio::fs::write(profile.join("Default/Preferences"), prefs.to_string()).await?;

        let mut cmd = Command::new(&self.chrome_bin);
        if self.mode == "headless" {
            cmd.arg("--headless=new");
        }
        cmd.arg(format!("--remote-debugging-port={DEBUG_PORT}"))
            .arg(format!("--user-data-dir={}", profile.display()))
            .args([
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-gpu",
                "--disable-sync",
                "--disable-extensions",
                "--disable-component-update",
                "--disable-background-networking",
                "--metrics-recording-only",
                "--password-store=basic",
                "--window-size=1280,800",
            ])
            .args(&self.extra_flags);
        if self.guarded {
            cmd.arg(format!("--proxy-server=socks5://127.0.0.1:{}", guard::PORT))
                // Chrome skips its proxy for loopback and link-local addresses unless told otherwise.
                .arg("--proxy-bypass-list=<-loopback>")
                // Names are looked up by the guard and nowhere else.
                .arg("--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1")
                // WebRTC may not open a path of its own around the proxy.
                .arg("--force-webrtc-ip-handling-policy=disable_non_proxied_udp")
                .arg("--webrtc-ip-handling-policy=disable_non_proxied_udp");
        }
        cmd.arg("about:blank")
            // Chrome and the pages it runs get none of this daemon's secrets.
            .env_remove("BROWSERD_TOKEN")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .process_group(0)
            .kill_on_drop(true);
        let mut child = cmd.spawn().map_err(|e| anyhow::anyhow!("could not start {}: {e}", self.chrome_bin))?;

        let http = reqwest::Client::new();
        let deadline = tokio::time::Instant::now() + START_TIMEOUT;
        let info = loop {
            if let Some(status) = child.try_wait()? {
                let _ = tokio::fs::remove_dir_all(&profile).await;
                anyhow::bail!("Chrome exited at startup ({status})");
            }
            if let Ok(res) = http.get(format!("http://127.0.0.1:{DEBUG_PORT}/json/version")).send().await
                && let Ok(v) = res.json::<Value>().await
                && v.get("webSocketDebuggerUrl").is_some()
            {
                break v;
            }
            if tokio::time::Instant::now() > deadline {
                let _ = child.kill().await;
                let _ = tokio::fs::remove_dir_all(&profile).await;
                anyhow::bail!("Chrome did not open its DevTools port in {}s", START_TIMEOUT.as_secs());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let ws_url = info["webSocketDebuggerUrl"].as_str().unwrap_or_default().to_string();
        let version = info["Browser"].as_str().unwrap_or_default().to_string();
        tracing::info!(version, "leased");
        *self.alone_since.lock().unwrap() = Instant::now();
        *self.lease.lock().await = Some(Lease { child, profile, ws_url, version: version.clone() });
        Ok(json!({ "cdp_path": "/cdp", "browser": version, "mode": self.mode, "egress": self.egress() }))
    }
}

impl Daemon {
    /// How the leased Chrome reaches the network, as callers are told: "guarded" or "open".
    fn egress(&self) -> &'static str {
        if self.guarded { "guarded" } else { "open" }
    }

    /// Starts minding the leased Chrome's pages: nobody else is connected to answer a message box.
    async fn mind(&self) {
        let Some(url) = self.lease.lock().await.as_ref().map(|l| l.ws_url.clone()) else { return };
        self.boxes.store(0, Ordering::Relaxed);
        let boxes = self.boxes.clone();
        let minding = tokio::spawn(async move {
            let Ok(chrome) = trased_cdp::Cdp::connect(&url).await else { return };
            let mut events = chrome.subscribe();
            // Every page there is, and every one that opens, is attached to.
            if chrome.call("Target.setAutoAttach", json!({ "autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true }), None).await.is_err() {
                return;
            }
            loop {
                let event = match events.recv().await {
                    Ok(event) => event,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => return,
                };
                match event.method.as_str() {
                    "Target.attachedToTarget" if event.params["targetInfo"]["type"] == "page" => {
                        if let Some(page) = event.params["sessionId"].as_str() {
                            let (chrome, page) = (chrome.clone(), page.to_string());
                            tokio::spawn(async move {
                                let _ = chrome.call("Page.enable", json!({}), Some(&page)).await;
                            });
                        }
                    }
                    "Page.javascriptDialogOpening" => {
                        if let Some(page) = event.session_id.clone() {
                            boxes.fetch_add(1, Ordering::Relaxed);
                            let chrome = chrome.clone();
                            tokio::spawn(async move {
                                let _ = chrome.call("Page.handleJavaScriptDialog", json!({ "accept": true }), Some(&page)).await;
                            });
                        }
                    }
                    _ => {}
                }
            }
        });
        if let Some(old) = self.sitter.lock().unwrap().replace(minding) {
            old.abort();
        }
    }

    /// Stops minding: someone is connecting, and answers for the pages from here.
    fn unmind(&self) {
        if let Some(minding) = self.sitter.lock().unwrap().take() {
            minding.abort();
        }
    }
}

/// Unhealthy when Chrome could not start at boot: a slot that can't run a
/// browser should be seen as down, long before a customer's session lands on it.
async fn health(State(d): State<Arc<Daemon>>) -> Response {
    if let Some(fault) = &d.fault {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "mode": d.mode, "error": fault }))).into_response();
    }
    let lease = d.lease.lock().await;
    Json(json!({ "mode": d.mode, "egress": d.egress(), "leased": lease.is_some(), "browser": lease.as_ref().map(|l| l.version.clone()), "connected": d.clients.load(Ordering::Relaxed), "boxes_accepted": d.boxes.load(Ordering::Relaxed) })).into_response()
}

/// Whether a request carries the token this daemon was started with. Always true when none is set.
fn authorised(expected: Option<&str>, header: Option<&str>) -> bool {
    let Some(expected) = expected else { return true };
    let given = header.and_then(|h| h.strip_prefix("Bearer ")).unwrap_or_default();
    given.as_bytes().ct_eq(expected.as_bytes()).into()
}

async fn guard(State(d): State<Arc<Daemon>>, request: Request, next: Next) -> Response {
    let header = request.headers().get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if authorised(d.token.as_deref(), header) {
        next.run(request).await
    } else {
        (StatusCode::UNAUTHORIZED, Json(json!({ "error": "a token is required" }))).into_response()
    }
}

#[derive(serde::Deserialize)]
struct LeaseQuery {
    only_if_free: Option<String>,
}

async fn lease(State(d): State<Arc<Daemon>>, Query(q): Query<LeaseQuery>) -> Response {
    let _leasing = d.leasing.lock().await;
    if q.only_if_free.is_some_and(|v| v == "1" || v == "true") && d.lease.lock().await.is_some() {
        return (StatusCode::CONFLICT, Json(json!({ "error": "this browser is leased already" }))).into_response();
    }
    match d.start().await {
        Ok(v) => Json(v).into_response(),
        Err(e) => {
            tracing::error!(error = format!("{e:#}"), "lease failed");
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response()
        }
    }
}

async fn release(State(d): State<Arc<Daemon>>) -> StatusCode {
    d.release().await;
    StatusCode::NO_CONTENT
}

async fn cdp(State(d): State<Arc<Daemon>>, ws: WebSocketUpgrade) -> Response {
    let Some(url) = d.lease.lock().await.as_ref().map(|l| l.ws_url.clone()) else {
        return (StatusCode::CONFLICT, "no browser is leased").into_response();
    };
    ws.max_message_size(256 << 20).max_frame_size(256 << 20).on_upgrade(move |client| async move {
        d.clients.fetch_add(1, Ordering::Relaxed);
        d.unmind();
        proxy(client, url).await;
        // Chrome stays: whoever was connected may be restarting, and will be back for its pages.
        *d.alone_since.lock().unwrap() = Instant::now();
        if d.clients.fetch_sub(1, Ordering::Relaxed) == 1 {
            d.mind().await;
        }
    })
}

/// Whether a leased Chrome has been left alone for longer than it may be.
fn abandoned(connected: usize, alone_for: Duration, limit: Option<Duration>) -> bool {
    connected == 0 && limit.is_some_and(|limit| alone_for > limit)
}

/// Releases a Chrome that nobody has connected to for too long. Runs for the life of the daemon.
fn spawn_orphan_reaper(d: Arc<Daemon>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(5));
        loop {
            tick.tick().await;
            let alone_for = d.alone_since.lock().unwrap().elapsed();
            if d.lease.lock().await.is_some() && abandoned(d.clients.load(Ordering::Relaxed), alone_for, d.orphan_after) {
                tracing::warn!(seconds = alone_for.as_secs(), "nobody has been connected to this browser; releasing it");
                d.release().await;
            }
        }
    });
}

/// Copies frames both ways until either side closes.
async fn proxy(client: WebSocket, chrome_url: String) {
    let Ok((chrome, _)) = tokio_tungstenite::connect_async_with_config(&chrome_url, Some(trased_cdp::ws_config()), false).await else {
        return;
    };
    let (mut chrome_tx, mut chrome_rx) = chrome.split();
    let (mut client_tx, mut client_rx) = client.split();

    let up = async {
        while let Some(Ok(msg)) = client_rx.next().await {
            let out = match msg {
                ClientMsg::Text(t) => ChromeMsg::Text(t.as_str().into()),
                ClientMsg::Binary(b) => ChromeMsg::Binary(b),
                ClientMsg::Close(_) => break,
                _ => continue,
            };
            if chrome_tx.send(out).await.is_err() {
                break;
            }
        }
    };
    let down = async {
        while let Some(Ok(msg)) = chrome_rx.next().await {
            let out = match msg {
                ChromeMsg::Text(t) => ClientMsg::Text(t.as_str().into()),
                ChromeMsg::Binary(b) => ClientMsg::Binary(b),
                ChromeMsg::Close(_) => break,
                _ => continue,
            };
            if client_tx.send(out).await.is_err() {
                break;
            }
        }
    };
    tokio::select! { _ = up => {}, _ = down => {} }
}

fn env(key: &str, default: &str) -> String {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| default.to_string())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "browserd=info".into()))
        .with_writer(std::io::stderr)
        .init();

    let mode = env("BROWSER_MODE", "headless");
    anyhow::ensure!(mode == "headless" || mode == "headful", "BROWSER_MODE must be headless or headful");
    let mut daemon = Daemon {
        mode,
        chrome_bin: env("CHROME_BIN", "/usr/bin/google-chrome"),
        extra_flags: env("BROWSERD_CHROME_FLAGS", "").split_whitespace().map(str::to_string).collect(),
        profiles: PathBuf::from(env("BROWSERD_PROFILE_DIR", "/tmp/trased-profiles")),
        lease: Mutex::new(None),
        leasing: Mutex::new(()),
        fault: None,
        token: std::env::var("BROWSERD_TOKEN").ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()),
        clients: AtomicUsize::new(0),
        alone_since: std::sync::Mutex::new(Instant::now()),
        orphan_after: Some(env("BROWSERD_ORPHAN_SECONDS", "900").parse::<u64>()?).filter(|s| *s > 0).map(Duration::from_secs),
        sitter: std::sync::Mutex::new(None),
        boxes: Arc::new(AtomicUsize::new(0)),
        guarded: !env("BROWSERD_EGRESS", "guarded").eq_ignore_ascii_case("open"),
    };
    if daemon.guarded {
        let rules = guard::Rules::parse(&env("BROWSERD_EGRESS_ALLOW", ""))?;
        if !rules.allow.is_empty() {
            tracing::warn!(allowed = ?rules.allow, "the guard lets these private addresses through");
        }
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", guard::PORT)).await?;
        tokio::spawn(guard::serve(listener, Arc::new(rules)));
    } else {
        tracing::warn!("BROWSERD_EGRESS=open: pages can reach private and local addresses");
    }
    if daemon.token.is_none() {
        tracing::warn!("BROWSERD_TOKEN is not set: anything that can reach this port can drive the browser");
    }
    // Anything left by a previous run is someone else's session data.
    let _ = tokio::fs::remove_dir_all(&daemon.profiles).await;

    // Start Chrome once now. If its sandbox can't come up here (a missing
    // seccomp profile, a host that forbids user namespaces), say so at boot.
    match daemon.start().await {
        Ok(v) => tracing::info!(browser = v["browser"].as_str().unwrap_or_default(), "self-check passed: Chrome starts sandboxed"),
        Err(e) => {
            tracing::error!(error = format!("{e:#}"), "self-check failed: this slot can't run a browser");
            daemon.fault = Some(e.to_string());
        }
    }
    daemon.release().await;
    let daemon = Arc::new(daemon);
    spawn_orphan_reaper(daemon.clone());

    let port: u16 = env("BROWSERD_PORT", "7400").parse()?;
    let app = Router::new()
        .route("/lease", post(lease))
        .route("/release", post(release))
        .route("/cdp", get(cdp))
        .route_layer(middleware::from_fn_with_state(daemon.clone(), guard))
        // Health stays open: the container's own check calls it without a token.
        .route("/health", get(health))
        .with_state(daemon.clone());

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    tracing::info!(port, mode = daemon.mode, "browserd listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM handler");
            tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
        })
        .await?;
    daemon.release().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{abandoned, authorised};
    use std::time::Duration;

    #[test]
    fn a_browser_is_abandoned_only_when_alone_for_too_long() {
        let limit = Some(Duration::from_secs(900));
        assert!(!abandoned(1, Duration::from_secs(5000), limit), "someone is connected");
        assert!(!abandoned(0, Duration::from_secs(30), limit), "a server restarting is back well inside the limit");
        assert!(abandoned(0, Duration::from_secs(901), limit));
        assert!(!abandoned(0, Duration::from_secs(1_000_000), None), "no limit set");
    }

    #[test]
    fn the_token_is_required_once_it_is_set() {
        assert!(authorised(None, None), "no token set: open, as before");
        assert!(authorised(None, Some("Bearer anything")));
        assert!(authorised(Some("s3cret"), Some("Bearer s3cret")));
        assert!(!authorised(Some("s3cret"), None));
        assert!(!authorised(Some("s3cret"), Some("Bearer wrong")));
        assert!(!authorised(Some("s3cret"), Some("Bearer s3cre")));
        assert!(!authorised(Some("s3cret"), Some("s3cret")), "the bearer scheme is required");
        assert!(!authorised(Some("s3cret"), Some("Bearer ")));
    }
}
