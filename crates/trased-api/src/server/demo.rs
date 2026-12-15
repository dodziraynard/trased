//! The demo on the homepage: a visitor with no account picks one of a few tasks and watches a real
//! browser do it, step by step, beside the text the agent is given. They can take the browser over
//! at any point and hand it back with Done.
//!
//! What keeps it from being a free browser for anyone:
//! - The tasks are fixed here. The visitor names a task and nothing else: no address, no text.
//! - Each task's browser loads documents from its own sites only, checked by the browser before
//!   each request (`Session::hosts`), on top of the guard every browser has.
//! - Runs are short (`TRASED_DEMO_SECONDS`) and few at once (`TRASED_DEMO_MAX`), apart from accounts' plans.
//! - A run's session is opened under `DEMO_KEY`, which no API key has: no caller can reach it, no
//!   profile, vault sign-in or direct connection is offered on it, and no account's usage counts it.
//! - A run belongs to the page that started it: when that page goes, so does the browser.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use base64::Engine;
use serde_json::{Value, json};
use tokio::sync::{Mutex, Semaphore, mpsc, watch};

use super::state::AppState;
use crate::browser::page;
use crate::browser::session::{self, DEMO_KEY, Handoff, OpenError, OpenOptions, Session, Via};
use crate::browser::view::{self, Narrow};
use crate::db;

/// One task a visitor can pick: where it starts, and the site its browser may load (its origin).
pub struct Task {
    pub name: &'static str,
    pub origin: &'static str,
    pub path: &'static str,
}

pub const TASKS: &[Task] = &[
    Task { name: "hacker-news", origin: "https://news.ycombinator.com", path: "/" },
    Task { name: "wikipedia", origin: "https://en.wikipedia.org", path: "/wiki/Main_Page" },
    Task { name: "github", origin: "https://github.com", path: "/microsoft/playwright" },
];

impl Task {
    /// Where the task starts and the origin it is kept to. The test suite points every task at its practice
    /// site (`TRASED_DEMO_TEST_SITE`, under `/demo/<task>`); nothing else should set it.
    pub fn place(&self) -> (String, String) {
        match std::env::var("TRASED_DEMO_TEST_SITE").ok().filter(|s| !s.is_empty()) {
            Some(site) => {
                let site = site.trim_end_matches('/').to_string();
                (format!("{site}/demo/{}{}", self.name, self.path), site)
            }
            None => (format!("{}{}", self.origin, self.path), self.origin.to_string()),
        }
    }
}

/// The demo's own share of browsers, and the passes that let a visitor's page take its browser over.
pub struct Demos {
    slots: Arc<Semaphore>,
    pub max: usize,
    pub length: Duration,
    /// By the hash of the pass: the run's session, the hand-off the pass opens, and when the run ends. Each is used once.
    passes: Mutex<HashMap<String, (Arc<Session>, String, Instant)>>,
}

impl Demos {
    pub fn from_env() -> Self {
        let max = std::env::var("TRASED_DEMO_MAX").ok().and_then(|v| v.parse().ok()).unwrap_or(3usize);
        let seconds = std::env::var("TRASED_DEMO_SECONDS").ok().and_then(|v| v.parse().ok()).unwrap_or(90u64);
        Self { slots: Arc::new(Semaphore::new(max)), max, length: Duration::from_secs(seconds.max(5)), passes: Mutex::default() }
    }

    /// The run's session and hand-off for `pass`, if it is good. A pass opens the browser once.
    pub async fn take_pass(&self, pass: &str) -> Option<(Arc<Session>, String, Instant)> {
        self.passes.lock().await.remove(&db::handoffs::hash(pass))
    }
}

/// GET /api/demo/ws: one run of the demo, for as long as the page that opened it stays connected.
pub async fn live(State(state): State<Arc<AppState>>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(4 * 1024).on_upgrade(move |socket| serve(state, socket))
}

async fn tell(socket: &mut WebSocket, message: Value) -> bool {
    socket.send(Message::Text(message.to_string().into())).await.is_ok()
}

/// The task a visitor's first message asks for. Anything but `{ "t": "start", "task": <name> }` is refused.
pub fn asked(hello: &Value) -> Result<&'static Task, &'static str> {
    let Some(fields) = hello.as_object() else { return Err("Pick one of the tasks.") };
    if fields.keys().any(|k| k != "t" && k != "task") || hello["t"] != "start" {
        return Err("Pick one of the tasks.");
    }
    let name = hello["task"].as_str().unwrap_or_default();
    TASKS.iter().find(|t| t.name == name).ok_or("There is no task by that name.")
}

async fn serve(state: Arc<AppState>, mut socket: WebSocket) {
    let first = tokio::time::timeout(Duration::from_secs(10), socket.recv()).await;
    let Ok(Some(Ok(Message::Text(first)))) = first else { return };
    let hello: Value = serde_json::from_str(first.as_str()).unwrap_or(Value::Null);
    let task = match asked(&hello) {
        Ok(task) => task,
        Err(message) => {
            tell(&mut socket, json!({ "t": "error", "message": message })).await;
            return;
        }
    };
    let Ok(_slot) = state.demo.slots.clone().try_acquire_owned() else {
        tell(&mut socket, json!({ "t": "busy" })).await;
        return;
    };
    if !tell(&mut socket, json!({ "t": "starting", "task": task.name })).await {
        return;
    }
    let (start, origin) = task.place();
    let opts = OpenOptions { viewport: (1280, 800), block_ads: true, profile: None, hosts: Some(vec![origin]) };
    let opened = tokio::time::timeout(Duration::from_secs(30), session::open(&state.browser, &state.db, DEMO_KEY, None, &start, opts, Via::Demo)).await;
    let s = match opened {
        Ok(Ok((s, _))) => s,
        Ok(Err(OpenError::Busy)) => {
            tell(&mut socket, json!({ "t": "busy" })).await;
            return;
        }
        Ok(Err(OpenError::Rejected(e))) => {
            tracing::warn!(task = task.name, error = e, "demo did not start");
            tell(&mut socket, json!({ "t": "error", "message": "The browser could not start. Try again in a moment." })).await;
            return;
        }
        Ok(Err(OpenError::Failed(e))) => {
            tracing::warn!(task = task.name, error = format!("{e:#}"), "demo did not start");
            tell(&mut socket, json!({ "t": "error", "message": "The browser could not start. Try again in a moment." })).await;
            return;
        }
        Err(_) => {
            tracing::warn!(task = task.name, "demo took too long to start");
            tell(&mut socket, json!({ "t": "error", "message": "The browser took too long to start. Try again in a moment." })).await;
            return;
        }
    };
    tracing::info!(session = s.id, task = task.name, "demo started");
    let reason = run(&state, &mut socket, &s, task, start).await;
    // Whatever pass this run handed out stops working with it.
    state.demo.passes.lock().await.retain(|_, (held, _, _)| held.id != s.id);
    session::close(&state.browser, &state.db, &s.id, reason).await;
    tracing::info!(session = s.id, task = task.name, reason, "demo ended");
    let _ = socket.send(Message::Close(None)).await;
}

/// The run: the script working through its steps, the picture streaming, and the visitor's
/// requests to take over and hand back. Returns why it ended.
async fn run(state: &AppState, socket: &mut WebSocket, s: &Arc<Session>, task: &'static Task, start: String) -> &'static str {
    let until = tokio::time::Instant::now() + state.demo.length;
    if !tell(socket, json!({ "t": "started", "task": task.name, "seconds": state.demo.length.as_secs() })).await {
        return "demo_left";
    }
    let mut events = s.cdp.subscribe();
    let _ = stream(s).await;
    let (steps, mut told) = mpsc::channel::<Value>(16);
    let (hold, held) = watch::channel(false);
    let script = tokio::spawn(script(s.clone(), task, start, steps, held));
    // While the visitor has the browser, its hand-off says when they give it back.
    let mut taken: Option<watch::Receiver<Option<&'static str>>> = None;
    let reason = loop {
        tokio::select! {
            _ = tokio::time::sleep_until(until) => {
                tell(socket, json!({ "t": "ended", "reason": "time" })).await;
                break "demo_time";
            }
            _ = state.browser.sessions.stopping() => {
                tell(socket, json!({ "t": "ended", "reason": "restart" })).await;
                break "server_restart";
            }
            message = told.recv(), if !told.is_closed() => {
                let Some(message) = message else { continue };
                if !tell(socket, message).await {
                    break "demo_left";
                }
            }
            back = async { match taken.as_mut() { Some(rx) => { let _ = rx.changed().await; } None => std::future::pending::<()>().await } } => {
                let () = back;
                let outcome = taken.take().and_then(|rx| *rx.borrow()).unwrap_or("done");
                let _ = stream(s).await;
                let _ = hold.send(false);
                if !tell(socket, json!({ "t": "resumed", "outcome": outcome })).await {
                    break "demo_left";
                }
            }
            event = events.recv() => {
                let event = match event {
                    Ok(event) => event,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => {
                        tell(socket, json!({ "t": "ended", "reason": "browser" })).await;
                        break "browser_gone";
                    }
                };
                // The visitor's own view streams the picture while they have the browser.
                if taken.is_some() || event.method != "Page.screencastFrame" || event.session_id.as_deref() != Some(s.target().as_str()) {
                    continue;
                }
                let frame = base64::engine::general_purpose::STANDARD.decode(event.params["data"].as_str().unwrap_or_default()).unwrap_or_default();
                if socket.send(Message::Binary(frame.into())).await.is_err() {
                    break "demo_left";
                }
                let _ = s.call("Page.screencastFrameAck", json!({ "sessionId": event.params["sessionId"] })).await;
            }
            message = socket.recv() => {
                let text = match message {
                    Some(Ok(Message::Text(text))) => text,
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break "demo_left",
                    Some(Ok(_)) => continue,
                };
                let m: Value = serde_json::from_str(text.as_str()).unwrap_or(Value::Null);
                match m["t"].as_str() {
                    Some("stop") => break "demo_done",
                    Some("takeover") if taken.is_none() => {
                        let _ = hold.send(true);
                        let (ended, rx) = watch::channel(None);
                        let id = db::generate_id();
                        *s.handoff.lock().await = Some(Handoff {
                            id: id.clone(),
                            reason: "Click and type in the page. Press Done and the agent carries on.".into(),
                            created: Instant::now(),
                            opened: None,
                            ended,
                            script: None,
                            live: false,
                            guest_for: None,
                        });
                        let _ = s.call("Page.stopScreencast", json!({})).await;
                        taken = Some(rx);
                        let pass = {
                            use rand::RngCore;
                            let mut raw = [0u8; 32];
                            rand::rngs::OsRng.fill_bytes(&mut raw);
                            hex::encode(raw)
                        };
                        state.demo.passes.lock().await.insert(db::handoffs::hash(&pass), (s.clone(), id, until.into_std()));
                        let base = state.config.public_url.trim_end_matches('/');
                        let ws = if let Some(rest) = base.strip_prefix("https://") { format!("wss://{rest}") } else { base.replacen("http://", "ws://", 1) };
                        if !tell(socket, json!({ "t": "takeover", "pass": pass, "ws": format!("{ws}/api/demo/live") })).await {
                            break "demo_left";
                        }
                    }
                    _ => {}
                }
            }
        }
    };
    script.abort();
    reason
}

/// Streams the page's picture: small and light, it is shown at a fraction of its size.
async fn stream(s: &Session) -> anyhow::Result<()> {
    s.call("Page.startScreencast", json!({ "format": "jpeg", "quality": 60, "maxWidth": 1280, "maxHeight": 800, "everyNthFrame": 1 })).await.map(|_| ())
}

/// One task's steps, told to the page as they happen. Waits between steps while the visitor has the browser.
async fn script(s: Arc<Session>, task: &'static Task, start: String, told: mpsc::Sender<Value>, held: watch::Receiver<bool>) {
    let mut run = Steps { s: &s, told: &told, held, n: 0, mcp: Vec::new(), curl: Vec::new(), start };
    let result = match task.name {
        "hacker-news" => hacker_news(&mut run).await,
        "wikipedia" => wikipedia(&mut run).await,
        _ => github(&mut run).await,
    };
    let message = match result {
        Ok(result) => json!({ "t": "result", "result": result, "mcp": run.mcp, "curl": run.curl }),
        Err(e) => {
            tracing::warn!(session = s.id, task = task.name, error = format!("{e:#}"), "demo script stopped");
            json!({ "t": "failed", "mcp": run.mcp, "curl": run.curl })
        }
    };
    let _ = told.send(message).await;
}

const KEY: &str = "Authorization: Bearer $TRASED_KEY";
const API: &str = "https://api.trased.dev/v1/sessions";

struct Steps<'a> {
    s: &'a Session,
    told: &'a mpsc::Sender<Value>,
    held: watch::Receiver<bool>,
    n: usize,
    mcp: Vec<String>,
    curl: Vec<String>,
    start: String,
}

impl Steps<'_> {
    /// Waits while the visitor has the browser.
    async fn turn(&mut self) {
        let _ = self.held.wait_for(|held| !*held).await;
    }

    /// Tells the page one step: the call made and the text the agent got back.
    async fn tell(&mut self, call: String, text: &str, mcp: String, curl: String) {
        self.n += 1;
        self.mcp.push(mcp);
        self.curl.push(curl);
        let url = page::info(self.s).await.ok().and_then(|p| p["url"].as_str().map(str::to_string)).unwrap_or_default();
        let text: String = text.chars().take(6000).collect();
        let _ = self.told.send(json!({ "t": "step", "n": self.n, "call": call, "text": text, "url": url })).await;
    }

    async fn look(&self) -> anyhow::Result<String> {
        let _turn = self.s.turn.lock().await;
        let seen = view::look(self.s, &Narrow::default()).await?;
        Ok(seen["text"].as_str().unwrap_or_default().to_string())
    }

    async fn opened(&mut self) -> anyhow::Result<()> {
        self.turn().await;
        let text = self.look().await?;
        let start = self.start.clone();
        self.tell(format!("open {start}"), &text, format!("open {{\"url\": \"{start}\"}}"), format!("curl -s {API} -H \"{KEY}\" -d '{{\"url\": \"{start}\"}}'")).await;
        Ok(())
    }

    /// `find`, and the first control on the lines found that `pick` likes.
    async fn find(&mut self, words: &str, pick: impl Fn(&str) -> bool) -> anyhow::Result<Option<i64>> {
        self.turn().await;
        let found = {
            let _turn = self.s.turn.lock().await;
            view::find(self.s, words).await?
        };
        let text = found["text"].as_str().unwrap_or_default().to_string();
        let query = words.replace(' ', "+");
        self.tell(format!("find \"{words}\""), &text, format!("find {{\"session_id\": \"$ID\", \"text\": \"{words}\"}}"), format!("curl -s \"{API}/$ID/look?find={query}\" -H \"{KEY}\"")).await;
        Ok(control(&text, pick))
    }

    async fn click(&mut self, id: i64) -> anyhow::Result<bool> {
        self.turn().await;
        let done = {
            let _turn = self.s.turn.lock().await;
            page::click(self.s, id).await?
        };
        if done["ok"] != true {
            return Ok(false);
        }
        let text = self.look().await?;
        self.tell(format!("click {id}"), &text, format!("click {{\"session_id\": \"$ID\", \"id\": {id}}}"), format!("curl -s {API}/$ID/act -H \"{KEY}\" -d '{{\"action\": \"click\", \"id\": {id}}}'")).await;
        Ok(true)
    }

    async fn type_and_enter(&mut self, id: i64, words: &str) -> anyhow::Result<bool> {
        self.turn().await;
        let before = self.url().await;
        let typed = {
            let _turn = self.s.turn.lock().await;
            let typed = page::type_text(self.s, id, words).await?;
            if typed["ok"] == true { page::press(self.s, "Enter").await?; }
            typed
        };
        if typed["ok"] != true {
            return Ok(false);
        }
        // Enter usually loads a new page: give it a moment to land before reading.
        for _ in 0..12 {
            if self.url().await != before {
                tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        let text = self.look().await?;
        self.tell(
            format!("type {id} \"{words}\" and press Enter"),
            &text,
            format!("type {{\"session_id\": \"$ID\", \"id\": {id}, \"text\": \"{words}\", \"submit\": true}}"),
            format!("curl -s {API}/$ID/act -H \"{KEY}\" -d '{{\"action\": \"type\", \"id\": {id}, \"text\": \"{words}\"}}' && curl -s {API}/$ID/act -H \"{KEY}\" -d '{{\"action\": \"press\", \"key\": \"Enter\"}}'"),
        )
        .await;
        Ok(true)
    }

    async fn navigate(&mut self, url: &str) -> anyhow::Result<()> {
        self.turn().await;
        {
            let _turn = self.s.turn.lock().await;
            page::navigate(self.s, url).await?;
        }
        let text = self.look().await?;
        self.tell(format!("navigate {url}"), &text, format!("navigate {{\"session_id\": \"$ID\", \"url\": \"{url}\"}}"), format!("curl -s {API}/$ID/navigate -H \"{KEY}\" -d '{{\"url\": \"{url}\"}}'")).await;
        Ok(())
    }

    /// Reads values off the page for the result line.
    async fn read(&self, expression: &str) -> Value {
        let r = self.s.call("Runtime.evaluate", json!({ "expression": expression, "returnByValue": true })).await.unwrap_or_default();
        serde_json::from_str(r["result"]["value"].as_str().unwrap_or("null")).unwrap_or(Value::Null)
    }

    /// An address on the task's site, relative to where it started.
    fn at(&self, relative: &str) -> String {
        url::Url::parse(&self.start).and_then(|u| u.join(relative)).map(|u| u.to_string()).unwrap_or_default()
    }

    async fn url(&self) -> String {
        page::info(self.s).await.ok().and_then(|p| p["url"].as_str().map(str::to_string)).unwrap_or_default()
    }
}

/// The id of the first control in `text`, `[12 …]`, whose words `pick` likes.
pub fn control(text: &str, pick: impl Fn(&str) -> bool) -> Option<i64> {
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        let after = &rest[start + 1..];
        let Some(end) = after.find(']') else { break };
        let inside = &after[..end];
        let digits = inside.chars().take_while(char::is_ascii_digit).count();
        if digits > 0
            && inside[digits..].starts_with(' ')
            && pick(inside[digits + 1..].trim())
            && let Ok(id) = inside[..digits].parse()
        {
            return Some(id);
        }
        rest = &after[end..];
    }
    None
}

async fn hacker_news(run: &mut Steps<'_>) -> anyhow::Result<String> {
    run.opened().await?;
    let comments = run.find("comments", |w| (w.ends_with("comments") || w.ends_with("comment")) && w.starts_with(|c: char| c.is_ascii_digit())).await?;
    let clicked = match comments {
        Some(id) => run.click(id).await?,
        None => false,
    };
    if !clicked || !run.url().await.contains("item?id=") {
        let item = run.read("JSON.stringify(document.querySelector('.athing')?.id || '')").await;
        let item = item.as_str().filter(|i| !i.is_empty() && i.chars().all(|c| c.is_ascii_digit())).ok_or_else(|| anyhow::anyhow!("no story on the front page"))?.to_string();
        let item = run.at(&format!("item?id={item}"));
        run.navigate(&item).await?;
    }
    let found = run.read("JSON.stringify([document.querySelector('.titleline > a')?.innerText || '', document.querySelector('.score')?.innerText || ''])").await;
    let title = found[0].as_str().unwrap_or_default();
    let score = found[1].as_str().unwrap_or_default();
    anyhow::ensure!(!title.is_empty(), "no story title on the page");
    Ok(if score.is_empty() { format!("Top story: \"{title}\"") } else { format!("Top story: \"{title}\", {score}") })
}

const WIKI_TERM: &str = "Headless browser";

async fn wikipedia(run: &mut Steps<'_>) -> anyhow::Result<String> {
    run.opened().await?;
    let search = run.find("Search", |w| (w.starts_with("searchbox") || w.starts_with("combobox") || w.starts_with("textbox")) && w.contains("Search")).await?;
    let typed = match search {
        Some(id) => run.type_and_enter(id, WIKI_TERM).await?,
        None => false,
    };
    // Enter starts a navigation that may still be landing when the type call returns.
    if typed {
        for _ in 0..20 {
            if run.url().await.contains("/wiki/Headless_browser") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    }
    if !typed || !run.url().await.contains("/wiki/Headless_browser") {
        let page = run.at("Headless_browser");
        run.navigate(&page).await?;
    }
    let first = run
        .read("JSON.stringify([...document.querySelectorAll('#mw-content-text .mw-parser-output > p')].map(p => p.innerText.trim()).find(t => t.length > 40) || '')")
        .await;
    let first = first.as_str().unwrap_or_default();
    anyhow::ensure!(!first.is_empty(), "no article text on the page");
    // The first sentence, without the article's footnote marks.
    let clean: String = first.split('[').enumerate().map(|(i, part)| if i == 0 { part.to_string() } else { part.split_once(']').map(|(_, after)| after.to_string()).unwrap_or_default() }).collect();
    let sentence = clean.split_inclusive(". ").next().unwrap_or(&clean).trim().to_string();
    let short: String = sentence.chars().take(240).collect();
    Ok(short)
}

async fn github(run: &mut Steps<'_>) -> anyhow::Result<String> {
    run.opened().await?;
    let releases = run.find("Releases", |w| w.starts_with("Releases")).await?;
    let clicked = match releases {
        Some(id) => run.click(id).await?,
        None => false,
    };
    if !clicked || !run.url().await.contains("/releases") {
        let releases = format!("{}/releases", run.start.trim_end_matches('/'));
        run.navigate(&releases).await?;
    }
    let found = run.read("JSON.stringify((() => { const a = document.querySelector('a[href*=\"/releases/tag/\"]'); return a ? [a.innerText.trim(), a.getAttribute('href')] : ['', '']; })())").await;
    let name = found[0].as_str().unwrap_or_default();
    let tag = found[1].as_str().unwrap_or_default().rsplit('/').next().unwrap_or_default().to_string();
    anyhow::ensure!(!name.is_empty() || !tag.is_empty(), "no release on the page");
    Ok(match (name.is_empty(), tag.is_empty() || name.contains(&tag)) {
        (false, true) => format!("Latest Playwright release: {name}"),
        (false, false) => format!("Latest Playwright release: {name} ({tag})"),
        _ => format!("Latest Playwright release: {tag}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_visitor_names_a_task_and_nothing_else() {
        assert!(asked(&json!({ "t": "start", "task": "github" })).is_ok());
        assert!(asked(&json!({ "t": "start", "task": "nope" })).is_err());
        assert!(asked(&json!({ "t": "start", "task": "github", "url": "https://example.com" })).is_err());
        assert!(asked(&json!({ "t": "start", "url": "https://example.com" })).is_err());
        assert!(asked(&json!({ "t": "go", "task": "github" })).is_err());
        assert!(asked(&json!("github")).is_err());
    }

    #[test]
    fn controls_are_found_by_their_words() {
        let text = "1. [4 Show HN: a thing] (example.com)\n120 points by x | [7 hide] | [8 45 comments]";
        assert_eq!(control(text, |w| w.ends_with("comments")), Some(8));
        assert_eq!(control("[3 searchbox Search Wikipedia]", |w| w.starts_with("searchbox")), Some(3));
        assert_eq!(control("[x link] [12]", |_| true), None);
    }

    #[test]
    fn every_task_starts_on_its_own_site_over_https() {
        for t in TASKS {
            let (start, origin) = (format!("{}{}", t.origin, t.path), t.origin.to_string());
            assert!(origin.starts_with("https://"), "{}", t.name);
            assert!(session::allowed(&[origin], &start), "{}", t.name);
        }
    }
}
