//! Handing the browser to a person, for what only they can do: signing in to
//! an account of their own, answering a challenge, approving something.
//!
//! While a hand-off is open the agent is kept out of the session. The person
//! works the live page from their own device; nothing they type is returned to
//! the agent, and what they type into password fields is held as secret from
//! then on. When they finish, the profile is saved at once and the agent goes on.

use std::time::{Duration, Instant};

use rand::RngCore;
use serde_json::{Value, json};
use sqlx::PgPool;

use super::Browser;
use super::session::{Handoff, Session};
use crate::db;

/// The link must be opened within this long.
pub const OPEN_WITHIN: Duration = Duration::from_secs(10 * 60);
/// Once opened, the person has this long.
pub const CONTROL_FOR: Duration = Duration::from_secs(15 * 60);

/// A pass for the in-chat view must be used within this long of being made.
pub const PASS_FOR: Duration = Duration::from_secs(60);

/// The limits in force. Tests shorten them through the environment; nothing else should.
fn limits() -> (Duration, Duration, Duration) {
    static LIMITS: std::sync::OnceLock<(Duration, Duration, Duration)> = std::sync::OnceLock::new();
    *LIMITS.get_or_init(|| {
        let seconds = |name: &str, default: Duration| std::env::var(name).ok().and_then(|v| v.parse().ok()).map(Duration::from_secs).unwrap_or(default);
        (seconds("TRASED_HANDOFF_OPEN_SECONDS", OPEN_WITHIN), seconds("TRASED_HANDOFF_CONTROL_SECONDS", CONTROL_FOR), seconds("TRASED_HANDOFF_PASS_SECONDS", PASS_FOR))
    })
}

/// How long a pass for the in-chat view stays good.
pub fn pass_for() -> Duration {
    limits().2
}

/// How long the person has once they have opened the link.
pub fn control_for() -> Duration {
    limits().1
}

const WORLD: &str = "trased-handoff";
const BINDING: &str = "__trasedReport";

/// Runs in a script world of its own in every document of the page, where the
/// page's scripts can't see it. It tells the server which fields can be typed
/// into and where they are, which one has the focus, and what was typed into
/// password fields (which the server keeps to itself and hides from then on).
const REPORTER: &str = r#"(() => {
  if (globalThis.__trasedHandoff) return;
  globalThis.__trasedHandoff = true;
  const send = (o) => { try { __trasedReport(JSON.stringify(o)); } catch (e) {} };
  const plain = ['button', 'submit', 'checkbox', 'radio', 'file', 'image', 'reset', 'range', 'color', 'hidden'];
  const editable = (el) => !!el && ((el.tagName === 'INPUT' && !plain.includes(el.type) && !el.disabled && !el.readOnly) || (el.tagName === 'TEXTAREA' && !el.disabled && !el.readOnly) || el.isContentEditable === true);
  const secret = (el) => el.tagName === 'INPUT' && (el.type === 'password' || /(current-password|new-password|one-time-code)/.test(el.autocomplete || ''));
  const describe = (el) => {
    const r = el.getBoundingClientRect();
    return { x: r.x, y: r.y, w: r.width, h: r.height, kind: el.tagName === 'INPUT' ? (el.type || 'text') : 'textarea', mode: el.inputMode || '', auto: el.autocomplete || '', secret: secret(el), multi: el.tagName !== 'INPUT' };
  };
  const active = () => { let a = document.activeElement; while (a && a.shadowRoot && a.shadowRoot.activeElement) a = a.shadowRoot.activeElement; return a; };
  const keep = (el) => { if (el && el.tagName === 'INPUT' && secret(el) && el.value) send({ t: 'secret', v: el.value }); };
  const keepAll = () => { const walk = (root) => { for (const el of root.querySelectorAll('input')) keep(el); for (const el of root.querySelectorAll('*')) if (el.shadowRoot) walk(el.shadowRoot); }; walk(document); };
  addEventListener('change', (e) => keep(e.target), true);
  addEventListener('blur', (e) => keep(e.target), true);
  addEventListener('submit', keepAll, true);
  addEventListener('keydown', (e) => { if (e.key === 'Enter') keepAll(); }, true);
  addEventListener('pagehide', keepAll, true);
  // Positions are only meaningful in the page's own document.
  if (window !== window.top) return;
  const fields = () => {
    const out = [];
    const walk = (root) => {
      for (const el of root.querySelectorAll('input,textarea,[contenteditable=""],[contenteditable="true"]')) {
        if (!editable(el)) continue;
        const r = el.getBoundingClientRect();
        if (r.width > 0 && r.height > 0 && r.bottom > 0 && r.top < innerHeight) out.push(describe(el));
      }
      for (const el of root.querySelectorAll('*')) if (el.shadowRoot) walk(el.shadowRoot);
    };
    walk(document);
    // What is inside a frame can't be seen from here, and a sign-in form often is. Challenges are pressed, not typed into.
    for (const el of document.querySelectorAll('iframe')) {
      if (/captcha|challenges\.cloudflare\.com|arkoselabs\.com|awswaf\.com/i.test(el.src)) continue;
      const r = el.getBoundingClientRect();
      if (r.width >= 30 && r.height >= 20 && r.bottom > 0 && r.top < innerHeight) out.push({ x: r.x, y: r.y, w: r.width, h: r.height, kind: 'frame', mode: '', auto: '', secret: false, multi: true });
    }
    send({ t: 'fields', list: out.slice(0, 80) });
  };
  let timer = 0;
  const soon = () => { clearTimeout(timer); timer = setTimeout(fields, 120); };
  const focus = () => {
    const el = active();
    if (editable(el)) send({ t: 'focus', ...describe(el), value: secret(el) ? '' : String(el.value ?? el.innerText ?? '').slice(0, 2000) });
    else send({ t: 'blur' });
  };
  addEventListener('focusin', focus, true);
  addEventListener('focusout', () => setTimeout(focus, 0), true);
  addEventListener('scroll', soon, true);
  addEventListener('resize', soon);
  new MutationObserver(soon).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['type', 'hidden', 'style', 'class', 'disabled'] });
  const first = () => { fields(); focus(); };
  if (document.readyState === 'loading') addEventListener('DOMContentLoaded', first); else first();
  // The channel to the server can open a moment after a new page starts, so say it again once the page has loaded.
  addEventListener('load', () => setTimeout(first, 50));
})()"#;

/// Selects everything in the focused field, so the text typed next replaces it.
const SELECT_FOCUSED: &str = r#"(() => {
  let el = document.activeElement;
  while (el && el.shadowRoot && el.shadowRoot.activeElement) el = el.shadowRoot.activeElement;
  if (!el || el === document.body) return false;
  if (typeof el.select === 'function') el.select();
  else { const r = document.createRange(); r.selectNodeContents(el); const s = getSelection(); s.removeAllRanges(); s.addRange(r); }
  return true;
})()"#;

/// What is in the page's password fields now, for the server to hold as secret.
const SECRET_VALUES: &str = r#"(() => {
  const out = [];
  const walk = (root) => {
    for (const el of root.querySelectorAll('input')) if ((el.type === 'password' || /(current-password|new-password|one-time-code)/.test(el.autocomplete || '')) && el.value) out.push(el.value);
    for (const el of root.querySelectorAll('*')) if (el.shadowRoot) walk(el.shadowRoot);
  };
  walk(document);
  return JSON.stringify(out);
})()"#;

/// The hand-off holding this session, if there is one. One that has run out of time is ended here.
pub async fn active(browser: &Browser, db: &PgPool, s: &Session) -> Option<String> {
    let state = s.handoff.lock().await.as_ref().map(|h| (h.id.clone(), h.created, h.opened, h.guest_for));
    let (id, created, opened, guest_for) = state?;
    let out_of_time = match opened {
        // A guest link says for itself how long it may be opened.
        None => created.elapsed() > guest_for.unwrap_or(limits().0),
        Some(at) => at.elapsed() > limits().1,
    };
    if out_of_time {
        finish(browser, db, s, "expired").await;
        return None;
    }
    Some(id)
}

/// How an open hand-off stands, for the person's view: what was asked, whether a view is connected, whether anyone has opened it, and the seconds left.
pub async fn standing(s: &Session) -> Option<(String, bool, bool, u64)> {
    let held = s.handoff.lock().await;
    let h = held.as_ref()?;
    let left = match h.opened {
        None => h.guest_for.unwrap_or(limits().0).saturating_sub(h.created.elapsed()),
        Some(at) => limits().1.saturating_sub(at.elapsed()),
    };
    Some((h.reason.clone(), h.live, h.opened.is_some(), left.as_secs()))
}

pub enum Started {
    /// A new hand-off: its id and the link for the person.
    New { id: String, url: String },
    /// One is already open on this session.
    Already { id: String },
}

/// A guest link: for someone with no account here, such as a product's own customer.
pub struct Guest {
    /// How long the link may be opened.
    pub open_for: Duration,
    /// The sites that may show it inside a frame of theirs. None: it is shown in no frame.
    pub embed_origins: Vec<String>,
    /// A line for the person opening it, from whoever made the link.
    pub label: String,
}

/// Starts a hand-off. Without `guest` it goes to the account that owns the session, at `site_url`.
/// With it, the link opens for whoever holds it first, at `public_url`.
pub async fn start(browser: &Browser, db: &PgPool, s: &Session, owner: &str, reason: &str, site_url: &str, public_url: &str, guest: Option<&Guest>) -> anyhow::Result<Started> {
    if let Some(id) = active(browser, db, s).await {
        return Ok(Started::Already { id });
    }
    let mut raw = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut raw);
    let token = hex::encode(raw);
    let id = db::generate_id();
    let reason: String = reason.trim().chars().take(300).collect();
    let link = guest.map(|g| db::handoffs::GuestLink { open_for_seconds: g.open_for.as_secs(), embed_origins: &g.embed_origins, label: &g.label });
    db::handoffs::create(db, &id, &token, owner, &s.id, &s.key_id, &reason, link.as_ref()).await?;
    let (ended, _) = tokio::sync::watch::channel(None);
    *s.handoff.lock().await = Some(Handoff { id: id.clone(), reason: reason.clone(), created: Instant::now(), opened: None, ended, script: None, live: false, guest_for: guest.map(|g| g.open_for) });
    let url = match guest {
        // Served by the API itself, which can say for each link where it may be framed.
        Some(_) => format!("{}/handoff/g/{token}", public_url.trim_end_matches('/')),
        None => format!("{}/handoff/{token}", site_url.trim_end_matches('/')),
    };
    let here = super::page::info(s).await.ok().and_then(|p| p["url"].as_str().map(str::to_string));
    super::trail::note(s, "handoff", here.as_deref(), "started", None, Some(if guest.is_some() { "guest".into() } else { "owner".into() }));
    Ok(Started::New { id, url })
}

/// How the hand-off `id` ended, if it was this session's last one.
pub async fn outcome_of(s: &Session, id: &str) -> Option<&'static str> {
    s.handoff_last.lock().await.as_ref().filter(|(last, _)| last == id).map(|(_, outcome)| *outcome)
}

/// Whether the agent has been told how the hand-off `id` ended.
pub async fn told(s: &Session, id: &str) -> bool {
    s.handoff_told.lock().await.as_deref() == Some(id)
}

/// How a hand-off stands: "waiting", or how it ended. Waits up to `up_to` for it to end.
/// This is the agent's question, so an ending it returns counts as told to the agent.
pub async fn wait(browser: &Browser, db: &PgPool, s: &Session, id: &str, up_to: Duration) -> &'static str {
    let status = wait_for(browser, db, s, id, up_to).await;
    if !matches!(status, "waiting" | "unknown") {
        *s.handoff_told.lock().await = Some(id.to_string());
    }
    status
}

async fn wait_for(browser: &Browser, db: &PgPool, s: &Session, id: &str, up_to: Duration) -> &'static str {
    if active(browser, db, s).await.as_deref() != Some(id) {
        return outcome_of(s, id).await.unwrap_or("unknown");
    }
    let mut changes = match s.handoff.lock().await.as_ref() {
        Some(h) if h.id == id => h.ended.subscribe(),
        _ => return outcome_of(s, id).await.unwrap_or("unknown"),
    };
    // A server that is stopping answers "waiting" now: the agent asks again and the next run answers.
    tokio::select! {
        _ = tokio::time::timeout(up_to, changes.changed()) => {}
        _ = browser.sessions.stopping() => {}
    }
    if active(browser, db, s).await.as_deref() == Some(id) { "waiting" } else { outcome_of(s, id).await.unwrap_or("unknown") }
}

/// The page's own document, in the script world the page can't reach.
async fn world(s: &Session) -> anyhow::Result<Value> {
    let tree = s.call("Page.getFrameTree", json!({})).await?;
    let frame = tree["frameTree"]["frame"]["id"].as_str().unwrap_or_default();
    let made = s.call("Page.createIsolatedWorld", json!({ "frameId": frame, "worldName": WORLD })).await?;
    Ok(made["executionContextId"].clone())
}

async fn run(s: &Session, expression: &str) -> anyhow::Result<Value> {
    let context = world(s).await?;
    let r = s.call("Runtime.evaluate", json!({ "expression": expression, "contextId": context, "returnByValue": true })).await?;
    Ok(r["result"]["value"].clone())
}

/// What the person's device looks like, so the page can be laid out for it.
#[derive(Clone, Copy)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub touch: bool,
}

/// Gets the page ready for a person: shaped for their screen, reporting its fields, and streaming.
pub async fn begin_live(s: &Session, screen: Option<Screen>) -> anyhow::Result<()> {
    if let Some(sc) = screen {
        s.call("Emulation.setDeviceMetricsOverride", json!({ "width": sc.width, "height": sc.height, "deviceScaleFactor": sc.scale, "mobile": sc.touch })).await?;
        s.call("Emulation.setTouchEmulationEnabled", json!({ "enabled": sc.touch, "maxTouchPoints": 1 })).await?;
    }
    s.call("Runtime.enable", json!({})).await?;
    // The reporter's line to the server exists only in its own world.
    let _ = s.call("Runtime.addBinding", json!({ "name": BINDING, "executionContextName": WORLD })).await;
    let already = s.handoff.lock().await.as_ref().and_then(|h| h.script.clone());
    if already.is_none() {
        let added = s.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": REPORTER, "worldName": WORLD })).await?;
        if let Some(h) = s.handoff.lock().await.as_mut() {
            h.script = added["identifier"].as_str().map(str::to_string);
        }
    }
    run(s, REPORTER).await?;
    s.call("Page.startScreencast", json!({ "format": "jpeg", "quality": 70, "everyNthFrame": 1 })).await?;
    Ok(())
}

/// Stops streaming. The page keeps its shape until the hand-off ends, so a dropped connection can pick up again.
pub async fn pause_live(s: &Session) {
    let _ = s.call("Page.stopScreencast", json!({})).await;
}

/// Replaces what the focused field holds with `text`, as typing would.
pub async fn set_text(s: &Session, text: &str) -> anyhow::Result<()> {
    if run(s, SELECT_FOCUSED).await?.as_bool() != Some(true) {
        return Ok(());
    }
    if text.is_empty() {
        key(s, "Backspace").await
    } else {
        s.call("Input.insertText", json!({ "text": text })).await.map(|_| ())
    }
}

/// Presses one key.
pub async fn key(s: &Session, name: &str) -> anyhow::Result<()> {
    let (code, text) = match name {
        "Enter" => (13, Some("\r")),
        "Tab" => (9, None),
        "Escape" => (27, None),
        "Backspace" => (8, None),
        "Delete" => (46, None),
        "ArrowLeft" => (37, None),
        "ArrowUp" => (38, None),
        "ArrowRight" => (39, None),
        "ArrowDown" => (40, None),
        "Home" => (36, None),
        "End" => (35, None),
        "PageUp" => (33, None),
        "PageDown" => (34, None),
        _ => return Ok(()),
    };
    let mut down = json!({ "type": "keyDown", "key": name, "code": name, "windowsVirtualKeyCode": code });
    if let Some(t) = text {
        down["text"] = json!(t);
    }
    s.call("Input.dispatchKeyEvent", down).await?;
    s.call("Input.dispatchKeyEvent", json!({ "type": "keyUp", "key": name, "code": name, "windowsVirtualKeyCode": code })).await?;
    Ok(())
}

/// Ends the hand-off, however it ended, and gives the session back to the agent.
pub async fn finish(browser: &Browser, db: &PgPool, s: &Session, outcome: &'static str) {
    let Some(handoff) = s.handoff.lock().await.take() else { return };
    // Whatever is in a password field now was typed by the person: it stays out of everything the agent reads.
    if handoff.opened.is_some() {
        if let Ok(values) = run(s, SECRET_VALUES).await
            && let Ok(list) = serde_json::from_str::<Vec<String>>(values.as_str().unwrap_or("[]"))
        {
            for v in list {
                s.hold_secret(&v).await;
            }
        }
        let _ = s.call("Page.stopScreencast", json!({})).await;
        if let Some(script) = &handoff.script {
            let _ = s.call("Page.removeScriptToEvaluateOnNewDocument", json!({ "identifier": script })).await;
        }
        let _ = s.call("Runtime.removeBinding", json!({ "name": BINDING })).await;
        // Back to the shape the agent's session was opened with.
        let _ = s.call("Emulation.setTouchEmulationEnabled", json!({ "enabled": false })).await;
        let _ = s.call("Emulation.setDeviceMetricsOverride", json!({ "width": s.viewport.0, "height": s.viewport.1, "deviceScaleFactor": 1, "mobile": false })).await;
    }
    // A sign-in the person just completed is worth keeping even if the session never closes cleanly.
    if outcome == "done"
        && let Some((whose, name)) = &s.profile
    {
        let saved = async {
            let state = tokio::time::timeout(Duration::from_secs(10), super::profile::capture(s)).await??;
            db::profiles::save(db, browser.vault.as_deref(), whose, name, &state).await
        };
        if let Err(e) = saved.await {
            tracing::warn!(session = s.id, error = format!("{e:#}"), "profile not saved after the hand-off");
        }
    }
    db::handoffs::finish(db, &handoff.id, outcome).await;
    let here = super::page::info(s).await.ok().and_then(|p| p["url"].as_str().map(str::to_string));
    super::trail::note(s, "handoff", here.as_deref(), handoff_result(outcome), None, Some(outcome.to_string()));
    *s.handoff_last.lock().await = Some((handoff.id.clone(), outcome));
    let _ = handoff.ended.send(Some(outcome));
    tracing::info!(session = s.id, handoff = handoff.id, outcome, "hand-off ended");
}

/// A hand-off's ending as the trail records it.
pub fn handoff_result(outcome: &str) -> &'static str {
    match outcome {
        "done" => "done",
        "cancelled" => "cancelled",
        "expired" => "expired",
        "withdrawn" => "withdrawn",
        _ => "closed",
    }
}
