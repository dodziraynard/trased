//! What a session can do with its page: open a URL, read it as text, click,
//! type, and take a picture.

use std::time::Duration;

use base64::Engine;
use serde_json::{Value, json};

use super::Session;

const LOAD_TIMEOUT: Duration = Duration::from_secs(15);

/// Sets up a tab of the session, by its CDP session.
pub async fn prepare(s: &Session, tab: &str, first_script: Option<String>) -> anyhow::Result<()> {
    // The tab is held before its first request, and a new one has no page to answer from until
    // it runs: send everything, let it run, then wait for the replies.
    let mut sent = Vec::new();
    let mut send = async |method: &'static str, params: Value| -> anyhow::Result<()> {
        sent.push(s.cdp.send(method, params, Some(tab)).await?);
        Ok(())
    };
    send("Page.enable", json!({})).await?;
    send("DOM.enable", json!({})).await?;
    send("Network.enable", json!({})).await?;
    // Frames from other sites run in their own process; attach to each as it appears.
    send("Target.setAutoAttach", json!({ "autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true })).await?;
    if s.block_ads {
        send("Network.setBlockedURLs", json!({ "urls": super::blocklist::patterns() })).await?;
    }
    // A session kept to some sites: every document, in every frame of the tab, is asked about before it is requested.
    if s.hosts.is_some() {
        send("Fetch.enable", json!({ "patterns": [{ "urlPattern": "*", "resourceType": "Document", "requestStage": "Request" }] })).await?;
    }
    // Chrome without a window calls itself "HeadlessChrome". It is the same Chrome, so say Chrome:
    // sites that sniff the name otherwise serve a different page than a person would get.
    if s.identity.get().is_none()
        && let Ok(version) = s.cdp.call("Browser.getVersion", json!({}), None).await
        && let Some(identity) = identity(&version)
    {
        let _ = s.identity.set(identity);
    }
    if let Some(identity) = s.identity.get() {
        send("Emulation.setUserAgentOverride", identity.clone()).await?;
    }
    // No scrollbars: they take width from the page and show up in pictures.
    send("Emulation.setScrollbarsHidden", json!({ "hidden": true })).await?;
    send("Emulation.setDeviceMetricsOverride", json!({ "width": s.viewport.0, "height": s.viewport.1, "deviceScaleFactor": 1, "mobile": false })).await?;
    if let Some(source) = first_script {
        send("Page.addScriptToEvaluateOnNewDocument", json!({ "source": source })).await?;
    }
    send("Runtime.runIfWaitingForDebugger", json!({})).await?;
    for reply in sent {
        reply.await?;
    }
    Ok(())
}

/// The user agent and client hints of this Chrome with "Headless" taken out of its name, as
/// parameters for `Emulation.setUserAgentOverride`. None when the browser already says Chrome.
pub fn identity(version: &Value) -> Option<Value> {
    let agent = version["userAgent"].as_str()?;
    if !agent.contains("HeadlessChrome") {
        return None;
    }
    // "HeadlessChrome/158.0.8127.107" or "Chrome/158.0.8127.107"
    let full = version["product"].as_str().and_then(|p| p.split('/').nth(1)).unwrap_or_default().to_string();
    let major = full.split('.').next().unwrap_or_default().to_string();
    let brands = |v: &str| json!([{ "brand": "Chromium", "version": v }, { "brand": "Google Chrome", "version": v }, { "brand": "Not?A_Brand", "version": "99" }]);
    Some(json!({
        "userAgent": agent.replace("HeadlessChrome", "Chrome"),
        "userAgentMetadata": {
            "brands": brands(&major),
            "fullVersionList": brands(&full),
            "platform": "Linux",
            "platformVersion": "",
            "architecture": "x86",
            "bitness": "64",
            "model": "",
            "mobile": false
        }
    }))
}

/// Waits for the page's load event, or gives up quietly: a slow page is still
/// a page. Returns the HTTP status of the document `loader` fetched, if it was seen.
async fn wait_for_load(s: &Session, mut events: tokio::sync::broadcast::Receiver<trased_cdp::Event>, limit: Duration, loader: Option<&str>) -> Option<i64> {
    let mut status = None;
    let tab = s.target();
    let _ = tokio::time::timeout(limit, async {
        loop {
            match events.recv().await {
                Ok(e) if e.session_id.as_deref() != Some(tab.as_str()) => continue,
                Ok(e) if e.method == "Page.loadEventFired" => break,
                Ok(e) if e.method == "Network.responseReceived" => {
                    if e.params["type"] == "Document" && loader.is_some() && e.params["loaderId"].as_str() == loader {
                        status = e.params["response"]["status"].as_i64();
                    }
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    })
    .await;
    settle(s).await;
    status
}

/// Waits for the page to stop building itself. The load event fires before
/// most sites have finished: scripts go on adding content, popups and sign-in
/// buttons. Done when the element count holds still for a quarter second, or
/// after a second and a half.
pub(super) async fn settle(s: &Session) {
    let count = || async {
        s.call("Runtime.evaluate", json!({ "expression": "document.getElementsByTagName('*').length", "returnByValue": true })).await.ok().and_then(|r| r["result"]["value"].as_i64())
    };
    let mut last = count().await;
    for _ in 0..6 {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let now = count().await;
        if now.is_some() && now == last {
            return;
        }
        last = now;
    }
}

/// `{ url, title, viewport }` of the page as it is now.
pub async fn info(s: &Session) -> anyhow::Result<Value> {
    let r = s
        .call("Runtime.evaluate", json!({ "expression": "JSON.stringify([location.href, document.title, innerWidth, innerHeight])", "returnByValue": true }))
        .await?;
    let parsed: Value = serde_json::from_str(r["result"]["value"].as_str().unwrap_or("[]")).unwrap_or(Value::Null);
    // A form sent with GET puts what was typed in the address: a held password never leaves in it.
    Ok(s.hide(json!({ "url": parsed[0], "title": parsed[1], "viewport": { "width": parsed[2], "height": parsed[3] } })).await)
}

/// `navigate`, recorded in the session's trail (see browser/trail.rs).
pub async fn navigate(s: &Session, url: &str) -> anyhow::Result<Value> {
    let r = navigate_raw(s, url).await;
    super::trail::navigated(s, &r).await;
    r
}

async fn navigate_raw(s: &Session, url: &str) -> anyhow::Result<Value> {
    super::profile::remember_storage(s).await;
    let events = s.cdp.subscribe();
    let r = s.call("Page.navigate", json!({ "url": url })).await?;
    if let Some(err) = r["errorText"].as_str().filter(|e| !e.is_empty()) {
        anyhow::bail!("the page did not open ({err})");
    }
    let status = wait_for_load(s, events, LOAD_TIMEOUT, r["loaderId"].as_str()).await;
    accept_banners(s).await;
    let mut page = info(s).await?;
    // The site's own answer for the page: a 404 or 500 still renders something.
    page["status"] = json!(status);
    Ok(page)
}

/// A frame from another site, placed on the page.
pub(super) struct Placed {
    pub frame: super::session::Frame,
    /// Where its top-left corner is in the viewport.
    pub x: f64,
    pub y: f64,
    /// It sits over the middle of the screen: most likely a dialog in the way.
    pub central: bool,
}

/// Every frame embedded in the page. Whatever reads the page (`look`, a
/// snapshot, the cookie-banner pass) starts from this one list, so none of
/// them can see a frame the others miss.
pub(super) struct Frames {
    /// Frames from the page's own site: same process, reached by frame id.
    pub same_site: Vec<String>,
    /// Frames from other sites that are on screen: each has its own CDP session.
    pub elsewhere: Vec<Placed>,
}

pub(super) async fn frames(s: &Session, width: f64, height: f64) -> Frames {
    let mut ids = Vec::new();
    if let Ok(tree) = s.call("Page.getFrameTree", json!({})).await {
        child_frame_ids(&tree["frameTree"], &mut ids);
    }
    let attached: std::collections::HashSet<String> = s.frames.lock().await.iter().map(|f| f.frame_id.clone()).collect();
    Frames { same_site: ids.into_iter().filter(|id| !attached.contains(id)).take(60).collect(), elsewhere: placed_frames(s, width, height).await }
}

/// The out-of-process frames that are on screen and big enough to matter.
/// (A news page carries dozens of 1-pixel tracking frames.)
async fn placed_frames(s: &Session, width: f64, height: f64) -> Vec<Placed> {
    let tab = s.target();
    let frames: Vec<_> = s.frames.lock().await.iter().filter(|f| f.tab == tab).cloned().collect();
    let mut out = Vec::new();
    for frame in frames {
        let Ok(owner) = s.call("DOM.getFrameOwner", json!({ "frameId": frame.frame_id })).await else { continue };
        let Some(owner) = owner["backendNodeId"].as_i64() else { continue };
        let Ok(m) = s.call("DOM.getBoxModel", json!({ "backendNodeId": owner })).await else { continue };
        let q = m["model"]["content"].as_array().cloned().unwrap_or_default();
        let f = |i: usize| q.get(i).and_then(Value::as_f64).unwrap_or(0.0);
        let (x, y, w, h) = (f(0), f(1), f(4) - f(0), f(5) - f(1));
        if w < 40.0 || h < 40.0 || x >= width || y >= height || x + w <= 0.0 || y + h <= 0.0 {
            continue;
        }
        // Over the middle of the screen and the top thing there: a dialog in the way.
        let (cx, cy) = (width / 2.0, height / 2.0);
        let central = x <= cx && cx <= x + w && y <= cy && cy <= y + h
            && matches!(ask(s, None, owner, ON_TOP_AT_POINT, json!([{ "value": cx }, { "value": cy }])).await, Ok(None));
        // The frame's title isn't known when it attaches; ask it now.
        let mut frame = frame;
        if let Ok(r) = s.call_in(Some(&frame.session), "Runtime.evaluate", json!({ "expression": "document.title", "returnByValue": true })).await {
            frame.title = r["result"]["value"].as_str().unwrap_or_default().to_string();
        }
        out.push(Placed { frame, x, y, central });
    }
    out
}

/// Ids of the frames inside a frame tree, the root left out.
fn child_frame_ids(tree: &Value, out: &mut Vec<String>) {
    for child in tree["childFrames"].as_array().into_iter().flatten() {
        if let Some(id) = child["frame"]["id"].as_str() {
            out.push(id.to_string());
        }
        child_frame_ids(child, out);
    }
}

/// Finds a cookie or consent banner's accept button in one document and clicks
/// it. Returns the button's label. A button only counts inside something that
/// says it is about cookies or consent, so an ordinary "OK" is left alone.
const ACCEPT_BANNER: &str = r#"(() => {
  const WORD = /^(accept( all| additional| optional| the)?( cookies)?|accept (and|&) (continue|close)|allow( all)?( cookies)?|i agree|agree( (and|&) (continue|close))?|i accept|accept everything|yes,? i(’|')m happy|got it|ok(ay)?)\.?$/i;
  const CTX = /cookie|consent|gdpr|onetrust|didomi|sp_message|truste|\bcmp\b/i;
  let framed = false;
  try { framed = window.top !== window; } catch (e) { framed = true; }
  // A frame that talks about cookies is a banner. So is a whole page that sites send you to before the real one.
  const gate = !framed && (/(^|\.)consent\./.test(location.hostname) || /consent|before you continue|cookie (policy|settings|preferences)/i.test(document.title || ''));
  const whole = gate || (framed && CTX.test((document.title || '') + ' ' + (document.body ? document.body.innerText.slice(0, 2000) : '')));
  for (const b of document.querySelectorAll('button, [role=button], a, input[type=button], input[type=submit]')) {
    const name = (b.innerText || b.value || b.getAttribute('aria-label') || '').trim().replace(/\s+/g, ' ');
    if (!name || name.length > 40 || !WORD.test(name)) continue;
    const r = b.getBoundingClientRect();
    if (r.width < 8 || r.height < 8 || getComputedStyle(b).visibility === 'hidden') continue;
    let ok = whole;
    for (let n = b; n && !ok; n = n.parentElement) {
      const dialog = n.getAttribute('role') === 'dialog' || n.getAttribute('role') === 'alertdialog' || n.tagName === 'DIALOG';
      const sig = (n.id || '') + ' ' + (typeof n.className === 'string' ? n.className : '') + ' ' + (n.getAttribute('aria-label') || '') + ' ' + (dialog ? (n.innerText || '').slice(0, 600) : '');
      if (CTX.test(sig)) ok = true;
    }
    if (ok) { b.click(); return name; }
  }
  return null;
})()"#;

/// Accepts a cookie or consent banner if one is showing, in the page or in a
/// frame on it, and leaves a note saying so.
pub(super) async fn accept_banners(s: &Session) {
    if !s.accept_cookie_banners {
        return;
    }
    let mut events = s.cdp.subscribe();
    if let Some(label) = accept_banner(s).await {
        tracing::info!(session = s.id, label, "cookie banner accepted");
        s.notes.lock().await.push(format!("A cookie banner was accepted for you (\"{}\").", super::view::clip(&label)));
        // Some sites put consent on a page of its own and send you on once you accept. If
        // that is happening, wait for where it lands; otherwise just let the banner go.
        let tab = s.target();
        let leaving = tokio::time::timeout(Duration::from_millis(600), async {
            loop {
                match events.recv().await {
                    Ok(e) if e.method == "Page.frameStartedLoading" && e.session_id.as_deref() == Some(tab.as_str()) => break true,
                    Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break false,
                }
            }
        })
        .await
        .unwrap_or(false);
        if leaving {
            wait_for_load(s, events, LOAD_TIMEOUT, None).await;
        }
    }
}

/// Tries the page, then its same-site frames, then visible frames from other sites.
async fn accept_banner(s: &Session) -> Option<String> {
    let clicked = |r: anyhow::Result<Value>| r.ok().and_then(|r| r["result"]["value"].as_str().map(str::to_string));
    let run = json!({ "expression": ACCEPT_BANNER, "returnByValue": true });
    if let Some(label) = clicked(s.call("Runtime.evaluate", run.clone()).await) {
        return Some(label);
    }

    let page = info(s).await.ok()?;
    let (width, height) = (page["viewport"]["width"].as_f64().unwrap_or(1280.0), page["viewport"]["height"].as_f64().unwrap_or(800.0));
    let all = frames(s, width, height).await;
    // Same-site frames run in the page's process; each needs its own script context.
    for frame_id in all.same_site.iter().take(30) {
        let Ok(world) = s.call("Page.createIsolatedWorld", json!({ "frameId": frame_id, "worldName": "trased" })).await else { continue };
        let mut run = run.clone();
        run["contextId"] = world["executionContextId"].clone();
        if let Some(label) = clicked(s.call("Runtime.evaluate", run).await) {
            return Some(label);
        }
    }
    for placed in all.elsewhere {
        if let Some(label) = clicked(s.call_in(Some(&placed.frame.session), "Runtime.evaluate", run.clone()).await) {
            return Some(label);
        }
    }
    None
}

/// Where an id from `look` points now.
struct Target {
    /// The frame's CDP session; None for the page itself.
    frame: Option<String>,
    node: i64,
}

async fn target(s: &Session, id: i64) -> Option<Target> {
    let (frame, node) = s.elements.lock().await.resolve(id)?;
    Some(Target { frame, node })
}

/// The top-left corner of the frame a target lives in, and the element that holds that frame.
async fn frame_origin(s: &Session, t: &Target) -> anyhow::Result<(f64, f64, Option<i64>)> {
    let Some(frame) = &t.frame else { return Ok((0.0, 0.0, None)) };
    let frame_id = s.frames.lock().await.iter().find(|f| &f.session == frame).map(|f| f.frame_id.clone()).ok_or_else(|| anyhow::anyhow!("that frame is gone"))?;
    let owner = s.call("DOM.getFrameOwner", json!({ "frameId": frame_id })).await?["backendNodeId"].as_i64().unwrap_or_default();
    let m = s.call("DOM.getBoxModel", json!({ "backendNodeId": owner })).await?;
    let q = m["model"]["content"].as_array().cloned().unwrap_or_default();
    let f = |i: usize| q.get(i).and_then(Value::as_f64).unwrap_or(0.0);
    Ok((f(0), f(1), Some(owner)))
}

/// The element's centre on screen, after scrolling it into view: only as far as needed,
/// or to the top, middle or bottom of the screen.
async fn centre(s: &Session, t: &Target, at: Option<&str>) -> anyhow::Result<(f64, f64, Option<i64>)> {
    let frame = t.frame.as_deref();
    match at {
        None => _ = s.call_in(frame, "DOM.scrollIntoViewIfNeeded", json!({ "backendNodeId": t.node })).await?,
        Some(block) => _ = ask(s, frame, t.node, "function(block) { this.scrollIntoView({ block, inline: 'nearest' }); }", json!([{ "value": block }])).await?,
    }
    let m = s.call_in(frame, "DOM.getBoxModel", json!({ "backendNodeId": t.node })).await?;
    let q = m["model"]["content"].as_array().cloned().unwrap_or_default();
    let f = |i: usize| q.get(i).and_then(Value::as_f64).unwrap_or(0.0);
    let (dx, dy, owner) = frame_origin(s, t).await?;
    Ok(((f(0) + f(4)) / 2.0 + dx, (f(1) + f(5)) / 2.0 + dy, owner))
}

/// Run on an element: null when it is the top thing at its own centre (through
/// shadow roots and same-site frames), else a few words for what is on top.
/// With "close", the button that closes what is on top, when it has one.
const ON_TOP_AT_CENTRE: &str = r#"function(mode) {
  const up = n => n.parentNode || n.host || null;
  const within = (t, el) => { for (let n = t; n; n = up(n)) if (n === el) return true; return false; };
  // The outermost thing around t that stays put on screen: a banner, a dialog, a sticky header.
  const pinned = t => { let o = null; for (let n = t; n; n = up(n)) if (n.nodeType === 1 && /^(fixed|sticky)$/.test(getComputedStyle(n).position)) o = n; return o; };
  const words = n => (n.getAttribute('aria-label') || n.innerText || n.title || '').trim().split('\n')[0].replace(/\s+/g, ' ').slice(0, 60);
  const say = t => {
    if (t.tagName === 'IFRAME') return 'an embedded frame';
    const o = pinned(t);
    if (!o) return 'a <' + t.tagName.toLowerCase() + '>';
    const name = words(o.matches('[aria-label]') ? o : o.querySelector('[role=dialog][aria-label], h1, h2, h3, [role=heading]') || o);
    return name ? 'something fixed to the screen ("' + name + '")' : 'something fixed to the screen';
  };
  const CLOSE = /^(close|dismiss|no,? thanks|not now|maybe later|skip|hide|collapse|×|✕|x)\b/i;
  const closer = t => {
    const o = pinned(t);
    return o && [...o.querySelectorAll('button, a, [role=button]')].find(b => b.getClientRects().length && CLOSE.test(words(b))) || null;
  };
  let el = this, doc = el.ownerDocument, first = true;
  const r = el.getBoundingClientRect();
  let x = r.left + r.width / 2, y = r.top + r.height / 2;
  for (;;) {
    // The shadow roots the element sits in, closed ones too: from inside, each is its root node.
    const roots = new Map();
    for (let root = el.getRootNode(); root instanceof ShadowRoot; root = root.host.getRootNode()) roots.set(root.host, root);
    let t = doc.elementFromPoint(x, y);
    for (;;) { const sr = t && (t.shadowRoot || roots.get(t)); const d = sr && sr.elementFromPoint(x, y); if (!d || d === t) break; t = d; }
    if (!t) return mode === 'close' ? null : 'OFFSCREEN';
    if (!within(t, el)) return mode === 'close' ? (first ? closer(t) : null) : say(t);
    let holder = null;
    try { holder = doc.defaultView.frameElement; } catch (e) {}
    if (!holder) return null;
    const fr = holder.getBoundingClientRect();
    x += fr.left + holder.clientLeft; y += fr.top + holder.clientTop;
    el = holder; doc = holder.ownerDocument; first = false;
  }
}"#;

/// Run on the element that holds a frame, with a point on screen: null when the frame is the top thing there.
const ON_TOP_AT_POINT: &str = r#"function(x, y) {
  let t = this.ownerDocument.elementFromPoint(x, y);
  while (t && t.shadowRoot) { const d = t.shadowRoot.elementFromPoint(x, y); if (!d || d === t) break; t = d; }
  if (t === this) return null;
  return !t ? 'nothing clickable' : t.tagName === 'IFRAME' ? 'another embedded frame' : 'a <' + t.tagName.toLowerCase() + '>';
}"#;

async fn ask(s: &Session, frame: Option<&str>, node: i64, function: &str, args: Value) -> anyhow::Result<Option<String>> {
    let obj = s.call_in(frame, "DOM.resolveNode", json!({ "backendNodeId": node })).await?;
    let r = s
        .call_in(frame, "Runtime.callFunctionOn", json!({ "objectId": obj["object"]["objectId"], "functionDeclaration": function, "arguments": args, "returnByValue": true }))
        .await?;
    Ok(r["result"]["value"].as_str().map(str::to_string))
}

/// What is on top of the element at (x, y) on screen, if anything is.
async fn covered_by(s: &Session, t: &Target, x: f64, y: f64, owner: Option<i64>) -> anyhow::Result<Option<String>> {
    if let Some(owner) = owner
        && let Some(what) = ask(s, None, owner, ON_TOP_AT_POINT, json!([{ "value": x }, { "value": y }])).await?
    {
        return Ok(Some(what));
    }
    ask(s, t.frame.as_deref(), t.node, ON_TOP_AT_CENTRE, json!([{ "value": "say" }])).await
}

/// The button that closes what covers the target, as `[id name]`, when there is one.
async fn closer(s: &Session, t: &Target) -> Option<String> {
    let frame = t.frame.as_deref();
    let obj = s.call_in(frame, "DOM.resolveNode", json!({ "backendNodeId": t.node })).await.ok()?;
    let r = s
        .call_in(frame, "Runtime.callFunctionOn", json!({ "objectId": obj["object"]["objectId"], "functionDeclaration": ON_TOP_AT_CENTRE, "arguments": [{ "value": "close" }] }))
        .await
        .ok()?;
    let found = r["result"]["objectId"].as_str()?;
    let node = s.call_in(frame, "DOM.describeNode", json!({ "objectId": found })).await.ok()?["node"]["backendNodeId"].as_i64()?;
    let name = ask(s, frame, node, "function() { return (this.getAttribute('aria-label') || this.innerText || this.title || '').trim(); }", json!([])).await.ok()??;
    let id = s.elements.lock().await.id_for(frame, node, None);
    Some(format!("[{id} {}]", super::view::clip(&name)))
}

/// Run on an element: resolves once its box is the same two frames apart (it has stopped
/// moving), or after a couple of seconds. A frame that never comes counts as still.
const STEADY: &str = r#"async function() {
  const box = () => { const r = this.getBoundingClientRect(); return [r.x, r.y, r.width, r.height].join(); };
  const frame = () => new Promise(done => { requestAnimationFrame(() => done()); setTimeout(done, 50); });
  for (let i = 0; i < 20; i++) {
    const before = box();
    await frame();
    await frame();
    if (box() === before) return true;
  }
  return false;
}"#;

/// Waits for the target to stop moving, as an animation or a page still laying itself out moves it.
async fn steady(s: &Session, t: &Target) {
    let frame = t.frame.as_deref();
    let Ok(obj) = s.call_in(frame, "DOM.resolveNode", json!({ "backendNodeId": t.node })).await else { return };
    let _ = s.call_in(frame, "Runtime.callFunctionOn", json!({ "objectId": obj["object"]["objectId"], "functionDeclaration": STEADY, "awaitPromise": true, "returnByValue": true })).await;
}

/// Result of an action: `{ ok: true, url, title }`, or `{ ok: false, error }` when the page refused it.
fn refused(error: impl Into<String>) -> Value {
    json!({ "ok": false, "error": error.into() })
}

async fn done(s: &Session) -> anyhow::Result<Value> {
    let page = info(s).await?;
    Ok(json!({ "ok": true, "url": page["url"], "title": page["title"] }))
}

const GONE: &str = "No element with that id is on the page. Look again.";

/// Where to put the mouse for the control `id`: its centre on screen, scrolled into view.
/// Err is the refusal to give back when it is gone, off screen or covered.
async fn aim(s: &Session, id: i64) -> anyhow::Result<Result<((f64, f64), Target), Value>> {
    accept_banners(s).await;
    let Some(t) = target(s, id).await else { return Ok(Err(refused(GONE))) };
    if centre(s, &t, None).await.is_err() {
        return Ok(Err(refused(GONE)));
    }
    steady(s, &t).await;
    let Ok((mut x, mut y, owner)) = centre(s, &t, None).await else { return Ok(Err(refused(GONE))) };
    let mut cover = covered_by(s, &t, x, y, owner).await?;
    // Something fixed to the screen, a header or a banner, may cover it where it landed: try it elsewhere on screen.
    for at in ["start", "center", "end"] {
        if cover.is_none() || cover.as_deref() == Some("OFFSCREEN") {
            break;
        }
        let Ok(moved) = centre(s, &t, Some(at)).await else { return Ok(Err(refused(GONE))) };
        (x, y) = (moved.0, moved.1);
        cover = covered_by(s, &t, x, y, owner).await?;
    }
    Ok(match cover.as_deref() {
        Some("OFFSCREEN") => Err(refused("This element is off screen and the page would not scroll to it. A dialog may have locked the page: deal with that first.")),
        Some(what) => {
            let close = closer(s, &t).await.map(|c| format!(" Close it with {c} first.")).unwrap_or_default();
            Err(s.hide(refused(format!("covered: {what} is on top of this element.{close}"))).await)
        }
        None => Ok(((x, y), t)),
    })
}

/// Moves the mouse onto the target. Moving it can change the page (a menu the mouse
/// leaves closes, and what was below it moves up): if the target moved, follow it.
async fn reach(s: &Session, (at, t): ((f64, f64), Target)) -> anyhow::Result<(f64, f64)> {
    let mut at = at;
    for _ in 0..3 {
        mouse(s, "mouseMoved", at, false).await?;
        match centre(s, &t, None).await {
            Ok((x, y, _)) if (x - at.0).abs() > 1.0 || (y - at.1).abs() > 1.0 => at = (x, y),
            _ => break,
        }
    }
    Ok(at)
}

/// Waits for what an action set off: a new page if one started loading, else the page settling.
async fn after_action(s: &Session, mut events: tokio::sync::broadcast::Receiver<trased_cdp::Event>) {
    let tab = s.target();
    let navigating = tokio::time::timeout(Duration::from_millis(400), async {
        loop {
            match events.recv().await {
                Ok(e) if e.method == "Page.frameStartedLoading" && e.session_id.as_deref() == Some(tab.as_str()) => break true,
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break false,
            }
        }
    })
    .await
    .unwrap_or(false);
    if navigating {
        wait_for_load(s, events, LOAD_TIMEOUT, None).await;
        accept_banners(s).await;
    } else {
        settle(s).await;
    }
}

async fn mouse(s: &Session, kind: &str, (x, y): (f64, f64), held: bool) -> anyhow::Result<()> {
    // Sent to the page, at a point on screen: the browser passes it down to whichever frame is there.
    let button = if held || kind != "mouseMoved" { "left" } else { "none" };
    s.call("Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": button, "buttons": if held { 1 } else { 0 }, "clickCount": 1 })).await?;
    Ok(())
}

/// `click`, recorded in the session's trail (see browser/trail.rs).
pub async fn click(s: &Session, id: i64) -> anyhow::Result<Value> {
    let r = click_raw(s, id).await;
    super::trail::acted(s, "click", &r).await;
    r
}

/// A real mouse click at the element's centre. Refused when something else is on top of it.
async fn click_raw(s: &Session, id: i64) -> anyhow::Result<Value> {
    let aimed = match aim(s, id).await? {
        Ok(aimed) => aimed,
        Err(refusal) => return Ok(refusal),
    };
    let events = s.cdp.subscribe();
    let at = reach(s, aimed).await?;
    mouse(s, "mousePressed", at, true).await?;
    mouse(s, "mouseReleased", at, false).await?;
    after_action(s, events).await;
    done(s).await
}

/// `hover`, recorded in the session's trail (see browser/trail.rs).
pub async fn hover(s: &Session, id: i64) -> anyhow::Result<Value> {
    let r = hover_raw(s, id).await;
    super::trail::acted(s, "hover", &r).await;
    r
}

/// The mouse moved over the element's centre, and left there.
async fn hover_raw(s: &Session, id: i64) -> anyhow::Result<Value> {
    let aimed = match aim(s, id).await? {
        Ok(aimed) => aimed,
        Err(refusal) => return Ok(refusal),
    };
    reach(s, aimed).await?;
    settle(s).await;
    done(s).await
}

/// Where to drop what is dragged.
pub enum Onto<'a> {
    /// A control, by its id.
    Id(i64),
    /// Words shown on the page, for a spot with no control (an empty column, a heading).
    Words(&'a str),
}

/// Finds words shown on the page (in the document and its open shadow roots) and gives the centre
/// on screen of what shows them, brought into view first when `show`. Null when nothing shows them.
const FIND_WORDS: &str = r#"(function(words, show) {
  const norm = s => (s || '').replace(/\s+/g, ' ').trim().toLowerCase();
  const w = norm(words);
  if (!w) return null;
  const seen = el => el && el.checkVisibility();
  let found = null;
  const roots = [document];
  for (let i = 0; i < roots.length && !found; i++) {
    const walk = document.createTreeWalker(roots[i], NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      if (n.nodeType === 1) { if (n.shadowRoot) roots.push(n.shadowRoot); continue; }
      if (norm(n.nodeValue).includes(w) && seen(n.parentElement)) { found = n.parentElement; break; }
    }
  }
  // Words split across elements: the innermost visible element that shows them all.
  if (!found) found = [...document.querySelectorAll('body *')].find(el => seen(el) && norm(el.innerText).includes(w) && ![...el.children].some(c => norm(c.innerText).includes(w)));
  if (!found) return null;
  if (show) found.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  const r = found.getBoundingClientRect();
  return [r.left + r.width / 2, r.top + r.height / 2];
})"#;

/// Where on screen to drop, brought into view first when `show`. None when it isn't on the page.
async fn drop_spot(s: &Session, to: &Onto<'_>, show: bool) -> anyhow::Result<Option<(f64, f64)>> {
    match to {
        Onto::Id(id) => {
            let Some(t) = target(s, *id).await else { return Ok(None) };
            if show {
                return Ok(centre(s, &t, None).await.ok().map(|(x, y, _)| (x, y)));
            }
            Ok(s.call_in(t.frame.as_deref(), "DOM.getBoxModel", json!({ "backendNodeId": t.node })).await.ok().map(|m| {
                let q = &m["model"]["content"];
                let f = |i: usize| q[i].as_f64().unwrap_or(0.0);
                ((f(0) + f(4)) / 2.0, (f(1) + f(5)) / 2.0)
            }))
        }
        Onto::Words(words) => {
            let r = s.call("Runtime.evaluate", json!({ "expression": format!("{FIND_WORDS}({}, {show})", json!(words)), "returnByValue": true })).await?;
            Ok(r["result"]["value"].as_array().and_then(|p| Some((p.first()?.as_f64()?, p.get(1)?.as_f64()?))))
        }
    }
}

/// `drag`, recorded in the session's trail (see browser/trail.rs).
pub async fn drag(s: &Session, id: i64, to: Onto<'_>) -> anyhow::Result<Value> {
    let r = drag_raw(s, id, to).await;
    super::trail::acted(s, "drag", &r).await;
    r
}

/// Drags the element `id` onto `to` with the mouse, scrolling with it held when the drop is
/// off screen. A page that uses the browser's own drag and drop gets its drag events; one that
/// follows the mouse gets the moves.
async fn drag_raw(s: &Session, id: i64, to: Onto<'_>) -> anyhow::Result<Value> {
    let aimed = match aim(s, id).await? {
        Ok(aimed) => aimed,
        Err(refusal) => return Ok(refusal),
    };
    let Some(ahead) = drop_spot(s, &to, false).await? else {
        return Ok(refused(match to {
            Onto::Id(_) => "No element with the `to` id is on the page. Look again.".to_string(),
            Onto::Words(words) => format!("Nothing on the page says \"{words}\"."),
        }));
    };
    s.call("Input.setInterceptDrags", json!({ "enabled": true })).await?;
    let mut at = aimed.0;
    let dropped = drag_onto(s, aimed, &to, ahead, &mut at).await;
    // Whatever happened, the button is let go where the mouse is and drags go back to the page.
    let events = s.cdp.subscribe();
    let released = mouse(s, "mouseReleased", at, false).await;
    s.call("Input.setInterceptDrags", json!({ "enabled": false })).await?;
    let dropped = dropped?;
    released?;
    if !dropped {
        return Ok(refused("The place to drop it went off the page during the drag. Look again."));
    }
    after_action(s, events).await;
    done(s).await
}

/// Picks up the dragged element, brings the drop into view and moves there, the button held,
/// keeping `at` where the mouse is. False when the drop could not be found once picked up.
async fn drag_onto(s: &Session, from: ((f64, f64), Target), to: &Onto<'_>, ahead: (f64, f64), at: &mut (f64, f64)) -> anyhow::Result<bool> {
    let mut events = s.cdp.subscribe();
    *at = reach(s, from).await?;
    mouse(s, "mousePressed", *at, true).await?;
    // Pages start a drag only once the mouse has moved a little way: a few steps towards the drop.
    let (dx, dy) = (ahead.0 - at.0, ahead.1 - at.1);
    let length = dx.hypot(dy).max(1.0);
    let start = *at;
    for i in 1..=4 {
        let d = 4.0 * f64::from(i);
        *at = (start.0 + dx / length * d, start.1 + dy / length * d);
        mouse(s, "mouseMoved", *at, true).await?;
    }
    // The browser's own drag and drop, if the page started one: it is handed to us to finish.
    let tab = s.target();
    let data = tokio::time::timeout(Duration::from_millis(300), async {
        loop {
            match events.recv().await {
                Ok(e) if e.method == "Input.dragIntercepted" && e.session_id.as_deref() == Some(tab.as_str()) => break Some(e.params["data"].clone()),
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break None,
            }
        }
    })
    .await
    .ok()
    .flatten();
    // With it held, scroll the drop into view, as a person would, then go to it in steps.
    let Some(to_at) = drop_spot(s, to, true).await? else { return Ok(false) };
    const STEPS: u32 = 10;
    let start = *at;
    for i in 1..=STEPS {
        let f = f64::from(i) / f64::from(STEPS);
        *at = (start.0 + (to_at.0 - start.0) * f, start.1 + (to_at.1 - start.1) * f);
        mouse(s, "mouseMoved", *at, true).await?;
    }
    if let Some(data) = data {
        for kind in ["dragEnter", "dragOver", "drop"] {
            s.call("Input.dispatchDragEvent", json!({ "type": kind, "x": to_at.0, "y": to_at.1, "data": data })).await?;
        }
    }
    Ok(true)
}

/// Run on a <select>: chooses the option that shows `want`, as a person picking it would.
const CHOOSE: &str = r#"function(want) {
  if (this.tagName !== 'SELECT') return { error: 'not a dropdown' };
  if (this.disabled) return { error: 'disabled' };
  const norm = s => (s || '').replace(/\s+/g, ' ').trim().toLowerCase();
  const w = norm(want), all = [...this.options], some = all.filter(o => norm(o.text).includes(w));
  const o = all.find(o => norm(o.text) === w) || all.find(o => norm(o.value) === w) || (some.length === 1 && some[0]);
  if (!o) return { error: some.length ? 'several' : 'no option', options: (some.length ? some : all).slice(0, 30).map(o => o.text.trim()) };
  if (o.disabled || o.parentElement.disabled) return { error: 'disabled' };
  this.focus();
  for (const x of all) x.selected = x === o;
  this.dispatchEvent(new Event('input', { bubbles: true }));
  this.dispatchEvent(new Event('change', { bubbles: true }));
  return { chosen: o.text.trim() };
}"#;

/// `select`, recorded in the session's trail (see browser/trail.rs).
pub async fn select(s: &Session, id: i64, option: &str) -> anyhow::Result<Value> {
    let r = select_raw(s, id, option).await;
    super::trail::acted(s, "select", &r).await;
    r
}

/// Chooses an option in a dropdown by the words it shows.
async fn select_raw(s: &Session, id: i64, option: &str) -> anyhow::Result<Value> {
    let Some(t) = target(s, id).await else { return Ok(refused(GONE)) };
    let frame = t.frame.as_deref();
    let Ok(obj) = s.call_in(frame, "DOM.resolveNode", json!({ "backendNodeId": t.node })).await else { return Ok(refused(GONE)) };
    let r = s.call_in(frame, "Runtime.callFunctionOn", json!({ "objectId": obj["object"]["objectId"], "functionDeclaration": CHOOSE, "arguments": [{ "value": option }], "returnByValue": true })).await?;
    let r = &r["result"]["value"];
    match r["error"].as_str() {
        Some("not a dropdown") => return Ok(refused("That isn't a dropdown list. If it opens a menu when clicked, click it, then click the option.")),
        Some(error @ ("no option" | "several")) => {
            let options: Vec<&str> = r["options"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let which = if error == "several" { "Several options say" } else { "No option says" };
            return Ok(s.hide(refused(format!("{which} \"{option}\": {}. Give the whole option.", options.join(" | ")))).await);
        }
        Some("disabled") => return Ok(refused("That can't be chosen: the page has it turned off.")),
        _ => {}
    }
    settle(s).await;
    done(s).await
}

/// Run on an object only `upload` can reach: adds the next piece of the file to it, in base64.
const ADD_PIECE: &str = r#"function(data) {
  let bytes;
  if (Uint8Array.fromBase64) bytes = Uint8Array.fromBase64(data);
  else { const bin = atob(data); bytes = new Uint8Array(bin.length); for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i); }
  this.blob = new Blob([this.blob, bytes]);
}"#;

/// Run on a file field: gives it the file gathered in `held`, as choosing it from disk would.
const GIVE_FILE: &str = r#"function(held, name, type) {
  const dt = new DataTransfer();
  dt.items.add(new File([held.blob], name, { type }));
  this.files = dt.files;
  this.dispatchEvent(new Event('input', { bubbles: true }));
  this.dispatchEvent(new Event('change', { bubbles: true }));
}"#;

/// A file being fetched: the response to read it from, its name and media type.
struct Fetching {
    response: reqwest::Response,
    name: String,
    kind: String,
}

/// How many times a file's address may send `upload` on to another.
const MAX_REDIRECTS: usize = 10;

/// Starts fetching `url`. Redirects are followed here one at a time: every address on the way
/// is checked as `open` checks one, and connected to only at the address that was checked.
/// Err is why the file can't be had, for the agent.
async fn fetch_file(s: &Session, url: &str, allow_private: bool) -> anyhow::Result<Result<Fetching, String>> {
    // The site sees the browser's own name, as it would from the page.
    let version = s.cdp.call("Browser.getVersion", json!({}), None).await?;
    let agent = identity(&version).as_ref().unwrap_or(&version)["userAgent"].as_str().unwrap_or_default().to_string();
    let mut at = url.to_string();
    for _ in 0..=MAX_REDIRECTS {
        let (url, addr) = match super::net::check(&at, allow_private).await {
            Ok(checked) => checked,
            Err(why) => return Ok(Err(format!("The file could not be fetched from {at}: {why}."))),
        };
        let mut client = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(15)).read_timeout(Duration::from_secs(60)).user_agent(agent.as_str());
        if let (Some(addr), Some(host)) = (addr, url.host_str()) {
            client = client.resolve(host, addr);
        }
        let response = match client.build()?.get(url.clone()).send().await {
            Ok(r) => r,
            Err(e) => return Ok(Err(format!("The file could not be fetched: {e}."))),
        };
        let status = response.status();
        if status.is_redirection()
            && let Some(next) = response.headers().get(reqwest::header::LOCATION).and_then(|l| l.to_str().ok()).and_then(|l| url.join(l).ok())
        {
            at = next.to_string();
            continue;
        }
        if !status.is_success() {
            return Ok(Err(format!("The file could not be fetched: the site answered {}.", status.as_u16())));
        }
        let header = |name: reqwest::header::HeaderName| response.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
        let name = header(reqwest::header::CONTENT_DISPOSITION)
            .split(';')
            .filter_map(|p| p.trim().strip_prefix("filename=").map(|v| v.trim_matches('"').to_string()))
            .next()
            .or_else(|| url.path_segments()?.next_back().filter(|n| !n.is_empty()).map(str::to_string))
            .unwrap_or_else(|| "file".into());
        let kind = header(reqwest::header::CONTENT_TYPE).split(';').next().unwrap_or_default().trim().to_string();
        return Ok(Ok(Fetching { response, name, kind }));
    }
    Ok(Err(format!("The file could not be fetched: its address sent it on more than {MAX_REDIRECTS} times.")))
}

/// How much of the file goes to the page in one piece.
const PIECE: usize = 8 << 20;

/// Reads the fetched file into the field's document a piece at a time and gives it to the
/// field. Only one piece is held here at once, so a file of any size passes through.
async fn give_file(s: &Session, frame: Option<&str>, node: i64, mut file: Fetching) -> anyhow::Result<()> {
    let field = s.call_in(frame, "DOM.resolveNode", json!({ "backendNodeId": node })).await?["object"]["objectId"].clone();
    // An object nothing on the page holds a reference to: the pieces gather in it out of the page's reach.
    let held = s.call_in(frame, "Runtime.callFunctionOn", json!({ "objectId": field, "functionDeclaration": "function() { return { blob: new Blob() }; }" })).await?["result"]["objectId"].clone();
    let given = async {
        let mut piece = Vec::with_capacity(PIECE);
        loop {
            let chunk = file.response.chunk().await?;
            if let Some(c) = &chunk {
                piece.extend_from_slice(c);
            }
            if piece.len() >= PIECE || (chunk.is_none() && !piece.is_empty()) {
                let data = base64::engine::general_purpose::STANDARD.encode(&piece);
                piece.clear();
                s.call_in(frame, "Runtime.callFunctionOn", json!({ "objectId": held, "functionDeclaration": ADD_PIECE, "arguments": [{ "value": data }] })).await?;
            }
            if chunk.is_none() {
                break;
            }
        }
        s.call_in(frame, "Runtime.callFunctionOn", json!({ "objectId": field, "functionDeclaration": GIVE_FILE, "arguments": [{ "objectId": held }, { "value": file.name }, { "value": file.kind }] })).await?;
        anyhow::Ok(())
    }
    .await;
    let _ = s.call_in(frame, "Runtime.releaseObject", json!({ "objectId": held })).await;
    given
}

/// Run on an element: whether it is a file field.
const IS_FILE_FIELD: &str = "function() { return this.tagName === 'INPUT' && this.type === 'file'; }";

/// `upload`, recorded in the session's trail (see browser/trail.rs).
pub async fn upload(s: &Session, id: i64, url: &str, allow_private: bool) -> anyhow::Result<Value> {
    let r = upload_raw(s, id, url, allow_private).await;
    super::trail::acted(s, "upload", &r).await;
    r
}

/// Gives a file field the file at `url`. `id` may be the field, or the button that opens it:
/// that is clicked and the field it opens takes the file.
async fn upload_raw(s: &Session, id: i64, url: &str, allow_private: bool) -> anyhow::Result<Value> {
    let Some(t) = target(s, id).await else { return Ok(refused(GONE)) };
    let file = match fetch_file(s, url, allow_private).await? {
        Ok(file) => file,
        Err(why) => return Ok(refused(why)),
    };
    give_to(s, id, &t, file).await
}

/// Finds the field `id` stands for, and gives it the file.
async fn give_to(s: &Session, id: i64, t: &Target, file: Fetching) -> anyhow::Result<Value> {
    let field = if ask_bool(s, t.frame.as_deref(), t.node, IS_FILE_FIELD).await {
        (t.frame.clone(), t.node)
    } else {
        // Most pages hide the field behind a button: click it and catch the file chooser it opens.
        let mut events = s.cdp.subscribe();
        // The chooser opens in the document the button is in: a frame from another site is a document of its own.
        let frames: Vec<Option<&str>> = if t.frame.is_some() { vec![None, t.frame.as_deref()] } else { vec![None] };
        for &f in &frames {
            s.call_in(f, "Page.setInterceptFileChooserDialog", json!({ "enabled": true })).await?;
        }
        let clicked = click_raw(s, id).await;
        let opened = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                match events.recv().await {
                    Ok(e) if e.method == "Page.fileChooserOpened" => break e.params["backendNodeId"].as_i64().map(|n| (e.session_id.clone(), n)),
                    Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break None,
                }
            }
        })
        .await
        .ok()
        .flatten();
        for &f in &frames {
            let _ = s.call_in(f, "Page.setInterceptFileChooserDialog", json!({ "enabled": false })).await;
        }
        let clicked = clicked?;
        if clicked["ok"] == false {
            return Ok(clicked);
        }
        let Some((session, node)) = opened else { return Ok(refused("That control didn't open a file chooser. Give `upload` the file field, or the button that opens one.")) };
        // The chooser's field is in the page, or in a frame from another site with its own session.
        let frame = session.filter(|f| *f != s.target());
        (frame, node)
    };
    give_file(s, field.0.as_deref(), field.1, file).await?;
    settle(s).await;
    done(s).await
}

async fn ask_bool(s: &Session, frame: Option<&str>, node: i64, function: &str) -> bool {
    let Ok(obj) = s.call_in(frame, "DOM.resolveNode", json!({ "backendNodeId": node })).await else { return false };
    s.call_in(frame, "Runtime.callFunctionOn", json!({ "objectId": obj["object"]["objectId"], "functionDeclaration": function, "returnByValue": true }))
        .await
        .is_ok_and(|r| r["result"]["value"] == true)
}

/// Run on an element: whether text can be typed into it. If so, its contents are selected, to be replaced.
const TAKES_TEXT: &str = r#"function() {
  const kinds = ['button', 'submit', 'reset', 'checkbox', 'radio', 'image', 'file', 'color', 'range', 'hidden'];
  const ok = this.isContentEditable || this.tagName === 'TEXTAREA' || (this.tagName === 'INPUT' && !kinds.includes(this.type));
  if (ok && this.select) this.select();
  return ok;
}"#;

/// `type_text`, recorded in the session's trail (see browser/trail.rs).
pub async fn type_text(s: &Session, id: i64, text: &str) -> anyhow::Result<Value> {
    let r = type_text_raw(s, id, text).await;
    super::trail::acted(s, "type", &r).await;
    r
}

/// Replaces the field's contents with `text`, as typing would.
async fn type_text_raw(s: &Session, id: i64, text: &str) -> anyhow::Result<Value> {
    const NOT_A_FIELD: &str = "That element can't take text. Look again.";
    let Some(t) = target(s, id).await else { return Ok(refused(NOT_A_FIELD)) };
    let frame = t.frame.as_deref();
    if s.call_in(frame, "DOM.focus", json!({ "backendNodeId": t.node })).await.is_err() {
        return Ok(refused(NOT_A_FIELD));
    }
    if !replace_contents(s, frame, t.node, text).await? {
        return Ok(refused(NOT_A_FIELD));
    }
    done(s).await
}

/// Selects what a focused field holds and types over it. False, with nothing typed, when it can't take text.
async fn replace_contents(s: &Session, frame: Option<&str>, node: i64, text: &str) -> anyhow::Result<bool> {
    let obj = s.call_in(frame, "DOM.resolveNode", json!({ "backendNodeId": node })).await?;
    let field = s.call_in(frame, "Runtime.callFunctionOn", json!({ "objectId": obj["object"]["objectId"], "functionDeclaration": TAKES_TEXT, "returnByValue": true })).await?;
    if field["result"]["value"] != true {
        return Ok(false);
    }
    s.call_in(frame, "Input.insertText", json!({ "text": text })).await?;
    Ok(true)
}

/// Types into a field of the page's own document, by node. Used for logins, which are never typed into a frame from another site.
pub async fn put(s: &Session, node: i64, text: &str) -> anyhow::Result<()> {
    s.call("DOM.focus", json!({ "backendNodeId": node })).await?;
    anyhow::ensure!(replace_contents(s, None, node, text).await?, "that field can't take text");
    Ok(())
}

/// Whether a node is a password field right now: nothing else is given a stored password.
async fn password_field(s: &Session, node: i64) -> bool {
    let Ok(d) = s.call("DOM.describeNode", json!({ "backendNodeId": node })).await else { return false };
    let attrs: Vec<&str> = d["node"]["attributes"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    d["node"]["nodeName"].as_str().is_some_and(|n| n.eq_ignore_ascii_case("input")) && attrs.chunks(2).any(|p| p[0].eq_ignore_ascii_case("type") && p.get(1).is_some_and(|v| v.eq_ignore_ascii_case("password")))
}

/// The fields a login goes into, as nodes of the page's own document.
pub struct LoginFields {
    pub username: Option<i64>,
    pub passwords: Vec<i64>,
}

/// Finds the visible sign-in or sign-up fields. `[username or null, ...password fields]`.
/// Open shadow roots are searched; fields that are hidden, disabled or read-only are not counted.
const FIND_LOGIN_FIELDS: &str = r#"(function(creating) {
  const all = [];
  const walk = (root) => {
    for (const el of root.querySelectorAll('input')) all.push(el);
    for (const el of root.querySelectorAll('*')) if (el.shadowRoot) walk(el.shadowRoot);
  };
  walk(document);
  const shown = (el) => {
    const r = el.getBoundingClientRect(), st = getComputedStyle(el);
    return r.width > 0 && r.height > 0 && st.visibility !== 'hidden' && st.display !== 'none' && !el.disabled && !el.readOnly;
  };
  const inputs = all.filter(shown);
  const hint = (el) => ((el.autocomplete || '') + ' ' + (el.name || '') + ' ' + (el.id || '')).toLowerCase();
  const texty = (el) => ['email', 'text', 'tel', ''].includes((el.getAttribute('type') || '').toLowerCase());
  let passwords = inputs.filter((el) => el.type === 'password');
  if (creating) passwords = passwords.filter((el) => !hint(el).includes('current-password')).slice(0, 2);
  else passwords = (passwords.filter((el) => !hint(el).includes('new-password')).length ? passwords.filter((el) => !hint(el).includes('new-password')) : passwords).slice(0, 1);
  let user = null;
  if (passwords.length) {
    for (let i = inputs.indexOf(passwords[0]) - 1; i >= 0; i--) if (texty(inputs[i])) { user = inputs[i]; break; }
  } else {
    const named = inputs.filter((el) => texty(el) && /user|email|login/.test(hint(el)));
    const texts = inputs.filter(texty);
    user = named[0] || (texts.length === 1 ? texts[0] : null);
  }
  return [user, ...passwords];
})"#;

/// The fields for a login. The outer error is the browser failing; the inner one is a reason to give the caller.
pub async fn login_fields(s: &Session, creating: bool, username_id: Option<i64>, password_id: Option<i64>) -> anyhow::Result<Result<LoginFields, String>> {
    // Ids from the caller: they must be in the page's own document and, for the password, a password field.
    let own = |id: i64| async move {
        match target(s, id).await {
            Some(Target { frame: None, node }) => Ok(node),
            Some(_) => Err("That field is in a frame from another site. A login is only typed into the page it was saved for.".to_string()),
            None => Err("No element with that id is on the page. Look again.".to_string()),
        }
    };
    let mut fields = LoginFields { username: None, passwords: Vec::new() };
    if let Some(id) = username_id {
        match own(id).await {
            Ok(node) => fields.username = Some(node),
            Err(why) => return Ok(Err(why)),
        }
    }
    if let Some(id) = password_id {
        match own(id).await {
            Ok(node) => fields.passwords.push(node),
            Err(why) => return Ok(Err(why)),
        }
    }
    if username_id.is_none() || password_id.is_none() {
        // In a world of its own, so the page's scripts can neither see nor change the search.
        let tree = s.call("Page.getFrameTree", json!({})).await?;
        let frame_id = tree["frameTree"]["frame"]["id"].as_str().unwrap_or_default();
        let world = s.call("Page.createIsolatedWorld", json!({ "frameId": frame_id, "worldName": "trased-login" })).await?;
        let found = s
            .call("Runtime.evaluate", json!({ "expression": format!("{FIND_LOGIN_FIELDS}({creating})"), "contextId": world["executionContextId"], "returnByValue": false }))
            .await?;
        let mut nodes: Vec<Option<i64>> = Vec::new();
        if let Some(array) = found["result"]["objectId"].as_str() {
            let props = s.call("Runtime.getProperties", json!({ "objectId": array, "ownProperties": true })).await?;
            let mut items: Vec<(usize, Option<i64>)> = Vec::new();
            for p in props["result"].as_array().into_iter().flatten() {
                let Some(index) = p["name"].as_str().and_then(|n| n.parse::<usize>().ok()) else { continue };
                let node = match p["value"]["objectId"].as_str() {
                    Some(object) => s.call("DOM.describeNode", json!({ "objectId": object })).await.ok().and_then(|d| d["node"]["backendNodeId"].as_i64()),
                    None => None,
                };
                items.push((index, node));
            }
            items.sort_by_key(|(i, _)| *i);
            nodes = items.into_iter().map(|(_, n)| n).collect();
        }
        if username_id.is_none() {
            fields.username = nodes.first().copied().flatten();
        }
        if password_id.is_none() {
            fields.passwords = nodes.iter().skip(1).filter_map(|n| *n).collect();
        }
    }
    // Whatever found them, a password goes only into a password field.
    for node in &fields.passwords {
        if !password_field(s, *node).await {
            return Ok(Err("That is not a password field. A saved password is only typed into a password field.".to_string()));
        }
    }
    Ok(Ok(fields))
}

/// `press`, recorded in the session's trail (see browser/trail.rs).
pub async fn press(s: &Session, key: &str) -> anyhow::Result<Value> {
    let r = press_raw(s, key).await;
    super::trail::acted(s, "press", &r).await;
    r
}

/// Presses one of the keys a form needs.
async fn press_raw(s: &Session, key: &str) -> anyhow::Result<Value> {
    let (code, text) = match key {
        "Enter" => (13, Some("\r")),
        "Tab" => (9, None),
        "Escape" => (27, None),
        _ => return Ok(refused("Only Enter, Tab and Escape can be pressed")),
    };
    let events = s.cdp.subscribe();
    let mut down = json!({ "type": "keyDown", "key": key, "code": key, "windowsVirtualKeyCode": code });
    if let Some(t) = text {
        down["text"] = json!(t);
    }
    s.call("Input.dispatchKeyEvent", down).await?;
    s.call("Input.dispatchKeyEvent", json!({ "type": "keyUp", "key": key, "code": key, "windowsVirtualKeyCode": code })).await?;
    if key == "Enter" {
        wait_for_load(s, events, Duration::from_millis(1500), None).await;
    }
    done(s).await
}

/// Scrolls the whole page once, top to bottom and back, so images that load
/// only when they come into view are there for a full-page capture.
const SCROLL_THROUGH: &str = r#"(async () => {
  const step = innerHeight, max = Math.min(document.documentElement.scrollHeight, 30 * step);
  for (let y = 0; y < max; y += step) { scrollTo(0, y); await new Promise(r => setTimeout(r, 80)); }
  scrollTo(0, 0);
  await new Promise(r => setTimeout(r, 150));
})()"#;

/// The tallest full-page capture, in CSS pixels. Past this the picture is cut off.
const MAX_FULL_PAGE: f64 = 16_000.0;

/// `screenshot`, recorded in the session's trail (see browser/trail.rs).
pub async fn screenshot(s: &Session, full_page: bool) -> anyhow::Result<Vec<u8>> {
    let r = screenshot_raw(s, full_page).await;
    super::trail::read(s, "screenshot", &r).await;
    r
}

/// A PNG of the viewport, or of the whole page from top to bottom.
async fn screenshot_raw(s: &Session, full_page: bool) -> anyhow::Result<Vec<u8>> {
    accept_banners(s).await;
    let mut params = json!({ "format": "png" });
    if full_page {
        s.call("Runtime.evaluate", json!({ "expression": SCROLL_THROUGH, "awaitPromise": true })).await?;
        let m = s.call("Page.getLayoutMetrics", json!({})).await?;
        let size = &m["cssContentSize"];
        let (w, h) = (size["width"].as_f64().unwrap_or(s.viewport.0 as f64), size["height"].as_f64().unwrap_or(s.viewport.1 as f64));
        params["captureBeyondViewport"] = json!(true);
        params["clip"] = json!({ "x": 0, "y": 0, "width": w.max(s.viewport.0 as f64), "height": h.clamp(1.0, MAX_FULL_PAGE), "scale": 1 });
    }
    let r = capture_png(s, params).await?;
    Ok(base64::engine::general_purpose::STANDARD.decode(r["data"].as_str().unwrap_or_default())?)
}

/// Covers or uncovers fields that hold a held password, and says whether one is showing as page text.
/// Field text is drawn as dots, the way a password field draws it, so a "show password" toggle reveals nothing in a picture.
const MASK_SECRETS: &str = r#"(function(secrets, on) {
  const kept = (globalThis.__trasedMasked ||= new Map());
  let asText = false;
  const walk = (root) => {
    for (const el of root.querySelectorAll('input, textarea')) {
      if (on) {
        if (typeof el.value === 'string' && secrets.some((x) => el.value.includes(x))) {
          kept.set(el, [el.style.getPropertyValue('-webkit-text-security'), el.style.getPropertyPriority('-webkit-text-security')]);
          el.style.setProperty('-webkit-text-security', 'disc', 'important');
        }
      } else if (kept.has(el)) {
        const [value, priority] = kept.get(el);
        if (value) el.style.setProperty('-webkit-text-security', value, priority); else el.style.removeProperty('-webkit-text-security');
        kept.delete(el);
      }
    }
    for (const el of root.querySelectorAll('*')) if (el.shadowRoot) walk(el.shadowRoot);
  };
  walk(document);
  if (on && document.documentElement) asText = secrets.some((x) => (document.documentElement.innerText || '').includes(x));
  return asText;
})"#;

/// A screenshot with every held password drawn as dots. Refused when one is written out as page text,
/// where it can't be covered.
pub(super) async fn capture_png(s: &Session, params: Value) -> anyhow::Result<Value> {
    let secrets = s.held_secrets().await;
    if secrets.is_empty() {
        return s.call("Page.captureScreenshot", params).await;
    }
    let list = serde_json::to_string(&secrets.iter().map(|s| s.value()).collect::<Vec<_>>())?;
    // Every document of the page: its own and same-site frames each in a world the page's scripts can't reach,
    // and frames from other sites through their own sessions.
    let mut worlds: Vec<(Option<String>, Option<i64>)> = Vec::new();
    let tree = s.call("Page.getFrameTree", json!({})).await?;
    let mut ids = vec![tree["frameTree"]["frame"]["id"].as_str().unwrap_or_default().to_string()];
    child_frame_ids(&tree["frameTree"], &mut ids);
    let attached: Vec<super::session::Frame> = s.frames.lock().await.clone();
    for id in ids.iter().filter(|id| !attached.iter().any(|f| &f.frame_id == *id)) {
        if let Ok(world) = s.call("Page.createIsolatedWorld", json!({ "frameId": id, "worldName": "trased-mask" })).await {
            worlds.push((None, world["executionContextId"].as_i64()));
        }
    }
    worlds.extend(attached.iter().map(|f| (Some(f.session.clone()), None)));

    let run = |on: bool, world: (Option<String>, Option<i64>)| {
        let list = list.clone();
        async move {
            let mut params = json!({ "expression": format!("{MASK_SECRETS}({list}, {on})"), "returnByValue": true });
            if let Some(context) = world.1 {
                params["contextId"] = json!(context);
            }
            s.call_in(world.0.as_deref(), "Runtime.evaluate", params).await.map(|r| r["result"]["value"].as_bool() == Some(true)).unwrap_or(false)
        }
    };
    let mut as_text = false;
    for world in &worlds {
        as_text |= run(true, world.clone()).await;
    }
    let shot = if as_text { None } else { Some(s.call("Page.captureScreenshot", params).await) };
    for world in &worlds {
        run(false, world.clone()).await;
    }
    match shot {
        Some(shot) => shot,
        None => anyhow::bail!("a saved password is written out as text on this page, so a picture of it would show the password. Use look or read instead"),
    }
}

/// The page's visible content as plain HTML, ready for a markdown converter.
/// This is the part only the browser can do: leave out what is hidden, read
/// through shadow roots, and make every link and image address absolute.
const VISIBLE_HTML: &str = r#"(() => {
  const SKIP = new Set(['SCRIPT','STYLE','NOSCRIPT','TEMPLATE','SVG','CANVAS','IFRAME','HEAD','LINK','META','INPUT','TEXTAREA','SELECT','BUTTON']);
  const INLINE = new Set(['A','SPAN','B','STRONG','I','EM','CODE','SMALL','LABEL','ABBR','TIME','MARK','U','S','SUB','SUP','KBD','CITE','Q']);
  const esc = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  const attr = s => esc(s).replace(/"/g, '&quot;');
  const abs = u => { try { return new URL(u, location.href).href; } catch (e) { return u; } };
  const hidden = el => { if (el.hidden || el.getAttribute('aria-hidden') === 'true') return true; const cs = getComputedStyle(el); return cs.display === 'none' || cs.visibility === 'hidden'; };
  function walk(node) {
    if (node.nodeType === 3) return esc(node.nodeValue);
    if (node.nodeType !== 1) return '';
    const tag = node.tagName.toUpperCase();
    if (SKIP.has(tag) || hidden(node)) return '';
    if (tag === 'IMG') {
      const src = node.currentSrc || node.src || '';
      return !src || src.startsWith('data:') ? '' : '<img src="' + attr(abs(src)) + '" alt="' + attr(node.getAttribute('alt') || '') + '">';
    }
    if (tag === 'BR' || tag === 'HR') return '<' + tag.toLowerCase() + '>';
    if (tag === 'PRE') return '<pre>' + esc(node.innerText) + '</pre>';
    let attrs = '';
    if (tag === 'A') { const h = node.getAttribute('href'); if (h && !h.startsWith('javascript:') && !h.startsWith('#')) attrs = ' href="' + attr(abs(h)) + '"'; }
    if (tag === 'TD' || tag === 'TH') for (const k of ['colspan', 'rowspan']) if (node.hasAttribute(k)) attrs += ' ' + k + '="' + attr(node.getAttribute(k)) + '"';
    if (tag === 'OL' && node.hasAttribute('start')) attrs += ' start="' + attr(node.getAttribute('start')) + '"';
    let inner = '';
    for (const c of node.childNodes) inner += walk(c);
    if (node.shadowRoot) for (const c of node.shadowRoot.childNodes) inner += walk(c);
    // A converter goes by tag names, but pages lay things out with CSS: a row of
    // links in a flex nav are separate items, not one run of text. Say so.
    const display = getComputedStyle(node).display;
    const parent = node.parentElement ? getComputedStyle(node.parentElement).display : '';
    const boxed = !display.startsWith('inline') && display !== 'contents' || /flex|grid/.test(parent);
    // A custom element has no meaning to a converter; pass it on as a plain box.
    if (tag.includes('-')) return boxed ? '<div>' + inner + '</div>' : '<span>' + inner + '</span>';
    const html = '<' + tag.toLowerCase() + attrs + '>' + inner + '</' + tag.toLowerCase() + '>';
    return boxed && INLINE.has(tag) ? '<div>' + html + '</div>' : html;
  }
  return walk(document.body);
})()"#;

/// HTML to markdown, by the `htmd` library.
fn to_markdown(html: &str) -> anyhow::Result<String> {
    use htmd::options::{BulletListMarker, Options};
    let options = Options { bullet_list_marker: BulletListMarker::Dash, ul_bullet_spacing: 1, ol_number_spacing: 1, bare_pre_as_code_block: true, ..Default::default() };
    let converter = htmd::HtmlToMarkdown::builder().options(options).build();
    converter.convert(html).map_err(|e| anyhow::anyhow!("the page could not be turned into markdown ({e})"))
}

/// `markdown`, recorded in the session's trail (see browser/trail.rs).
pub async fn markdown(s: &Session, max_chars: usize) -> anyhow::Result<Value> {
    let r = markdown_raw(s, max_chars).await;
    super::trail::read(s, "read", &r).await;
    r
}

/// The whole page as markdown, on screen or not, cut to `max_chars`.
async fn markdown_raw(s: &Session, max_chars: usize) -> anyhow::Result<Value> {
    accept_banners(s).await;
    let page = info(s).await?;
    let r = s.call("Runtime.evaluate", json!({ "expression": VISIBLE_HTML, "returnByValue": true })).await?;
    if let Some(problem) = r["exceptionDetails"]["text"].as_str() {
        anyhow::bail!("the page could not be read ({problem})");
    }
    let secrets = s.held_secrets().await;
    // Hidden in the HTML, before the converter rewrites it, and again in what the converter made.
    // The stand-in is a plain word here, because the converter would escape the brackets of the usual one.
    const STAND_IN: &str = "TRASEDHIDDENVALUE";
    let html = super::login::hide_in(r["result"]["value"].as_str().unwrap_or_default(), &secrets);
    let html = if secrets.is_empty() { html } else { html.replace(super::login::HIDDEN, STAND_IN) };
    // A large page takes real time to convert: keep it off the async workers.
    let full = tokio::task::spawn_blocking(move || to_markdown(&html)).await??;
    // Hidden before the cut, so no part of a held password is left at the end.
    let full = super::login::hide_in(&full, &secrets);
    let full = if secrets.is_empty() { full } else { full.replace(STAND_IN, super::login::HIDDEN) };
    let cut: String = full.chars().take(max_chars).collect();
    let truncated = cut.len() < full.len();
    Ok(json!({ "url": page["url"], "title": page["title"], "markdown": cut, "truncated": truncated }))
}

#[cfg(test)]
mod tests {
    use super::to_markdown;

    #[test]
    fn converts_the_usual_elements() {
        let md = to_markdown(
            "<div><h1>Guide</h1><p>From <strong>£12</strong>, see <a href=\"https://x.test/a\">the report</a>.</p>\
             <ul><li>Seats</li><li>Exports<ul><li>CSV</li></ul></li></ul><ol><li>Sign up</li></ol>\
             <table><tr><th>Plan</th><th>Price</th></tr><tr><td>Pro</td><td>£12</td></tr></table>\
             <pre>curl x.test</pre><img src=\"https://x.test/l.png\" alt=\"Logo\"></div>",
        )
        .unwrap();
        for part in ["# Guide", "**£12**", "[the report](https://x.test/a)", "- Seats", "  - CSV", "1. Sign up", "| Plan | Price |", "| Pro  | £12   |", "```\ncurl x.test\n```", "![Logo](https://x.test/l.png)"] {
            assert!(md.contains(part), "missing {part:?} in:\n{md}");
        }
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    #[test]
    fn headless_is_taken_out_of_the_name() {
        let v = json!({ "product": "HeadlessChrome/158.0.8127.107", "userAgent": "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) HeadlessChrome/158.0.0.0 Safari/537.36" });
        let id = identity(&v).unwrap();
        assert_eq!(id["userAgent"], "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36");
        assert_eq!(id["userAgentMetadata"]["brands"][1], json!({ "brand": "Google Chrome", "version": "158" }));
        assert_eq!(id["userAgentMetadata"]["fullVersionList"][1]["version"], "158.0.8127.107");
        assert!(identity(&json!({ "product": "Chrome/158.0.8127.107", "userAgent": "Mozilla/5.0 Chrome/158.0.0.0 Safari/537.36" })).is_none());
    }
}
