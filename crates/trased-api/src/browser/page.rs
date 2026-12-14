//! What a session can do with its page: open a URL, read it as text, click,
//! type, and take a picture.

use std::time::Duration;

use base64::Engine;
use serde_json::{Value, json};

use super::Session;

/// Roles an agent can act on. Each gets an id in `look`.
const INTERACTIVE: &[&str] = &[
    "button", "link", "textbox", "combobox", "checkbox", "radio", "menuitem", "tab", "searchbox", "switch", "slider", "option",
];
/// Roles shown without an id, for the context around the controls.
const CONTEXT: &[&str] = &["heading", "StaticText", "image", "cell", "columnheader", "dialog"];

const LOAD_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_NAME: usize = 80;
const MAX_LINES: usize = 600;

pub async fn prepare(s: &Session) -> anyhow::Result<()> {
    s.call("Page.enable", json!({})).await?;
    s.call("DOM.enable", json!({})).await?;
    s.call("Network.enable", json!({})).await?;
    // Frames from other sites run in their own process; attach to each as it appears.
    s.call("Target.setAutoAttach", json!({ "autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true })).await?;
    if s.block_ads {
        s.call("Network.setBlockedURLs", json!({ "urls": super::blocklist::patterns() })).await?;
    }
    // Chrome without a window calls itself "HeadlessChrome". It is the same Chrome, so say Chrome:
    // sites that sniff the name otherwise serve a different page than a person would get.
    if let Ok(version) = s.cdp.call("Browser.getVersion", json!({}), None).await
        && let Some(identity) = identity(&version)
    {
        s.call("Emulation.setUserAgentOverride", identity.clone()).await?;
        let _ = s.identity.set(identity);
    }
    // No scrollbars: they take width from the page and show up in pictures.
    s.call("Emulation.setScrollbarsHidden", json!({ "hidden": true })).await?;
    s.call("Emulation.setDeviceMetricsOverride", json!({ "width": s.viewport.0, "height": s.viewport.1, "deviceScaleFactor": 1, "mobile": false })).await?;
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
    let _ = tokio::time::timeout(limit, async {
        loop {
            match events.recv().await {
                Ok(e) if e.session_id.as_deref() != Some(s.target.as_str()) => continue,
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
async fn settle(s: &Session) {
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

pub async fn navigate(s: &Session, url: &str) -> anyhow::Result<Value> {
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

fn clip(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > MAX_NAME { format!("{}…", flat.chars().take(MAX_NAME).collect::<String>()) } else { flat }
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
    let frames = s.frames.lock().await.clone();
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

/// What `look` is building.
struct Reading {
    lines: Vec<String>,
    /// Names already shown (a button's label is also a text node inside it) and secret values to keep out.
    said: std::collections::HashSet<String>,
    controls: usize,
    full: bool,
    /// The last line, if it is loose text: its index and where the text sits on screen.
    last_text: Option<(usize, (f64, f64))>,
    /// Passwords typed for the caller: hidden before a name is shortened, so no part of one survives the cut.
    secrets: Vec<super::login::Secret>,
}

/// Adds one accessibility tree to the reading: the page's own, a same-site
/// frame's (`frame_id`), or a frame's from another site (`placed`).
async fn read_tree(s: &Session, placed: Option<&Placed>, frame_id: Option<&str>, height: f64, out: &mut Reading) {
    let cdp = placed.map(|p| p.frame.session.as_str());
    let dy = placed.map(|p| p.y).unwrap_or(0.0);
    let params = frame_id.map(|id| json!({ "frameId": id })).unwrap_or_else(|| json!({}));
    let Ok(ax) = s.call_in(cdp, "Accessibility.getFullAXTree", params).await else { return };
    let nodes = ax["nodes"].as_array().cloned().unwrap_or_default();

    // The tree arrives as a flat list; walk it from the root so lines come out in reading order.
    let by_id: std::collections::HashMap<&str, &Value> = nodes.iter().filter_map(|n| Some((n["nodeId"].as_str()?, n))).collect();
    let mut ordered: Vec<&Value> = Vec::with_capacity(nodes.len());
    let mut stack: Vec<&Value> = nodes.first().into_iter().collect();
    let mut visited = std::collections::HashSet::new();
    while let Some(n) = stack.pop() {
        if !visited.insert(n["nodeId"].as_str().unwrap_or_default()) {
            continue;
        }
        ordered.push(n);
        for child in n["childIds"].as_array().into_iter().flatten().rev() {
            if let Some(c) = child.as_str().and_then(|id| by_id.get(id)) {
                stack.push(c);
            }
        }
    }

    // What is worth a line of its own: a control, or a heading.
    let listed = |n: &Value| {
        let role = n["role"]["value"].as_str().unwrap_or("");
        n["ignored"].as_bool() != Some(true) && (INTERACTIVE.contains(&role) || role == "heading")
    };
    let children = |n: &Value| -> Vec<String> { n["childIds"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect() };
    // Nodes with a listed node somewhere beneath them. The list is parents-first, so read it backwards.
    let mut holds_listed: std::collections::HashSet<String> = Default::default();
    for n in ordered.iter().rev() {
        if children(n).iter().any(|c| holds_listed.contains(c) || by_id.get(c.as_str()).is_some_and(|c| listed(c))) {
            holds_listed.insert(n["nodeId"].as_str().unwrap_or_default().to_string());
        }
    }
    // Nodes under something already printed: their text is in that line's name.
    let mut spoken_for: std::collections::HashSet<String> = Default::default();

    for n in ordered {
        if out.full {
            return;
        }
        let under_printed = spoken_for.contains(n["nodeId"].as_str().unwrap_or_default());
        if under_printed {
            spoken_for.extend(children(n));
        }
        if n["ignored"].as_bool() == Some(true) {
            continue;
        }
        let role = n["role"]["value"].as_str().unwrap_or("");
        let interactive = INTERACTIVE.contains(&role);
        if !interactive && !CONTEXT.contains(&role) {
            continue;
        }
        let name = super::login::hide_in(n["name"]["value"].as_str().unwrap_or(""), &out.secrets);
        let name = name.as_str();
        // Loose text made only of punctuation (the brackets and bars between links) carries nothing.
        if role == "StaticText" && (under_printed || !name.chars().any(char::is_alphanumeric) || out.said.contains(name)) {
            continue;
        }
        // A table cell that holds links or buttons is only a wrapper: its
        // name is their text run together. Let them speak for themselves.
        if matches!(role, "cell" | "columnheader") && holds_listed.contains(n["nodeId"].as_str().unwrap_or_default()) {
            continue;
        }
        // A heading that is one link, word for word, is said by the link.
        if role == "heading" && holds_listed.contains(n["nodeId"].as_str().unwrap_or_default()) {
            let mut below = children(n);
            let mut echoed = false;
            while let Some(id) = below.pop() {
                let Some(c) = by_id.get(id.as_str()) else { continue };
                if listed(c) && c["name"]["value"].as_str().map(str::trim) == Some(name.trim()) {
                    echoed = true;
                    break;
                }
                below.extend(children(c));
            }
            if echoed {
                continue;
            }
        }
        // A context line with nothing in it says nothing. (A nameless control stays: it can still be clicked.)
        if !interactive && name.trim().is_empty() {
            continue;
        }
        let node = n["backendDOMNodeId"].as_i64();
        let mut rect = None;
        if let Some(node) = node
            && let Ok(m) = s.call_in(cdp, "DOM.getBoxModel", json!({ "backendNodeId": node })).await
            && let Some(q) = m["model"]["border"].as_array()
        {
            let f = |i: usize| q.get(i).and_then(Value::as_f64).unwrap_or(0.0);
            rect = Some((f(1) + dy, f(5) - f(1)));
        }
        if interactive && rect.is_none() {
            continue; // not rendered: nothing to click
        }
        if let Some((y, h)) = rect
            && (y > height || y + h < 0.0)
        {
            continue; // off screen
        }
        if out.lines.len() >= MAX_LINES {
            out.lines.push("  … more on this page than fits; scroll or narrow down".into());
            out.full = true;
            return;
        }
        out.said.insert(name.to_string());
        if interactive {
            let node = node.unwrap_or_default();
            let id = match cdp {
                Some(frame) => s.elements.lock().await.id_for(frame, node),
                None => node,
            };
            let mut line = format!("[{id}] {role} \"{}\"", clip(name));
            if let Some(v) = n["value"]["value"].as_str().filter(|v| !v.is_empty()) {
                // What was typed into a password or one-time-code field never leaves the browser.
                if secret_field(s, cdp, node).await {
                    out.said.insert(v.to_string());
                    line.push_str(" value=\"••••\"");
                } else {
                    line.push_str(&format!(" value=\"{}\"", clip(&super::login::hide_in(v, &out.secrets))));
                }
            }
            for p in n["properties"].as_array().into_iter().flatten() {
                let key = p["name"].as_str().unwrap_or("");
                let on = p["value"]["value"].as_bool() == Some(true) || p["value"]["value"].as_str() == Some("true");
                if on && ["focused", "disabled", "expanded", "checked", "selected"].contains(&key) {
                    line.push(' ');
                    line.push_str(key);
                }
            }
            out.lines.push(line);
            out.controls += 1;
            spoken_for.extend(children(n));
        } else if role == "StaticText" {
            // A sentence with a link or a bold word in it arrives in pieces. Pieces that
            // follow one another on the same or the next line of text are one sentence.
            let here = rect.map(|(y, h)| (y, h.max(1.0)));
            let joins = match (out.last_text, here) {
                (Some((at, (y0, h0))), Some((y, h))) => at + 1 == out.lines.len() && (y - y0).abs() <= 1.6 * h.max(h0),
                _ => false,
            };
            if joins && let Some(line) = out.lines.last_mut().filter(|l| l.chars().count() < 240) {
                line.pop(); // the closing quote
                line.push(' ');
                line.push_str(&clip(name));
                line.push('"');
            } else {
                out.lines.push(format!("  text \"{}\"", clip(name)));
            }
            out.last_text = here.map(|r| (out.lines.len() - 1, r));
        } else {
            out.lines.push(format!("  {role} \"{}\"", clip(name)));
            if role != "dialog" {
                spoken_for.extend(children(n));
            }
        }
    }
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

/// The page as compact text in reading order. Controls an agent can act on
/// carry an id in brackets; the id is what `act` takes. Only what is on screen
/// is listed. Embedded frames are read too: one sitting over the middle of the
/// screen (a consent dialog, usually) comes first, the rest after the page.
pub async fn look(s: &Session) -> anyhow::Result<Value> {
    accept_banners(s).await;
    let page = info(s).await?;
    let height = page["viewport"]["height"].as_f64().unwrap_or(800.0);
    let width = page["viewport"]["width"].as_f64().unwrap_or(1280.0);
    let Frames { same_site, elsewhere: placed } = frames(s, width, height).await;
    let mut out = Reading { lines: Vec::new(), said: Default::default(), controls: 0, full: false, last_text: None, secrets: s.held_secrets().await };

    let header = |p: &Placed| {
        let title = if p.frame.title.trim().is_empty() { "embedded frame" } else { p.frame.title.trim() };
        format!("  frame \"{}\"{}", clip(title), if p.central { " (on top of the page)" } else { "" })
    };
    for p in placed.iter().filter(|p| p.central) {
        out.lines.push(header(p));
        read_tree(s, Some(p), None, height, &mut out).await;
    }
    read_tree(s, None, None, height, &mut out).await;
    // Frames from the page's own site share its process, and its node ids.
    for id in &same_site {
        read_tree(s, None, Some(id), height, &mut out).await;
    }
    for p in placed.iter().filter(|p| !p.central) {
        let before = out.lines.len();
        out.lines.push(header(p));
        read_tree(s, Some(p), None, height, &mut out).await;
        if out.lines.len() == before + 1 {
            out.lines.pop(); // nothing readable in it (an ad, a tracker)
        }
    }

    let notes: Vec<String> = std::mem::take(&mut *s.notes.lock().await);
    let text = out.lines.join("\n");
    let text = super::login::hide_in(&text, &out.secrets);
    Ok(s.hide(json!({ "url": page["url"], "title": page["title"], "controls": out.controls, "bytes": text.len(), "text": text, "notes": notes })).await)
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
async fn accept_banners(s: &Session) {
    if !s.accept_cookie_banners {
        return;
    }
    let mut events = s.cdp.subscribe();
    if let Some(label) = accept_banner(s).await {
        tracing::info!(session = s.id, label, "cookie banner accepted");
        s.notes.lock().await.push(format!("A cookie banner was accepted for you (\"{}\").", clip(&label)));
        // Some sites put consent on a page of its own and send you on once you accept. If
        // that is happening, wait for where it lands; otherwise just let the banner go.
        let leaving = tokio::time::timeout(Duration::from_millis(600), async {
            loop {
                match events.recv().await {
                    Ok(e) if e.method == "Page.frameStartedLoading" && e.session_id.as_deref() == Some(s.target.as_str()) => break true,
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

/// Whether an element is a password or one-time-code field.
async fn secret_field(s: &Session, frame: Option<&str>, node: i64) -> bool {
    let Ok(d) = s.call_in(frame, "DOM.describeNode", json!({ "backendNodeId": node })).await else { return true };
    let attrs: Vec<&str> = d["node"]["attributes"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    attrs.chunks(2).any(|p| super::snapshot::is_secret_attr(p[0], p.get(1).copied().unwrap_or("")))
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

/// The element's centre on screen, after scrolling it into view.
async fn centre(s: &Session, t: &Target) -> anyhow::Result<(f64, f64, Option<i64>)> {
    let frame = t.frame.as_deref();
    s.call_in(frame, "DOM.scrollIntoViewIfNeeded", json!({ "backendNodeId": t.node })).await?;
    let m = s.call_in(frame, "DOM.getBoxModel", json!({ "backendNodeId": t.node })).await?;
    let q = m["model"]["content"].as_array().cloned().unwrap_or_default();
    let f = |i: usize| q.get(i).and_then(Value::as_f64).unwrap_or(0.0);
    let (dx, dy, owner) = frame_origin(s, t).await?;
    Ok(((f(0) + f(4)) / 2.0 + dx, (f(1) + f(5)) / 2.0 + dy, owner))
}

/// Run on an element: null when it is the top thing at its own centre (through
/// shadow roots and same-site frames), else a few words for what is on top.
const ON_TOP_AT_CENTRE: &str = r#"function() {
  const up = n => n.parentNode || n.host || null;
  const within = (t, el) => { for (let n = t; n; n = up(n)) if (n === el) return true; return false; };
  const say = t => t.tagName === 'IFRAME' ? 'an embedded frame' : 'a <' + t.tagName.toLowerCase() + '>';
  let el = this, doc = el.ownerDocument;
  const r = el.getBoundingClientRect();
  let x = r.left + r.width / 2, y = r.top + r.height / 2;
  for (;;) {
    let t = doc.elementFromPoint(x, y);
    while (t && t.shadowRoot) { const d = t.shadowRoot.elementFromPoint(x, y); if (!d || d === t) break; t = d; }
    if (!t) return 'OFFSCREEN';
    if (!within(t, el)) return say(t);
    let holder = null;
    try { holder = doc.defaultView.frameElement; } catch (e) {}
    if (!holder) return null;
    const fr = holder.getBoundingClientRect();
    x += fr.left + holder.clientLeft; y += fr.top + holder.clientTop;
    el = holder; doc = holder.ownerDocument;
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
    ask(s, t.frame.as_deref(), t.node, ON_TOP_AT_CENTRE, json!([])).await
}

/// Result of an action: `{ ok: true, url, title }`, or `{ ok: false, error }` when the page refused it.
fn refused(error: impl Into<String>) -> Value {
    json!({ "ok": false, "error": error.into() })
}

async fn done(s: &Session) -> anyhow::Result<Value> {
    let page = info(s).await?;
    Ok(json!({ "ok": true, "url": page["url"], "title": page["title"] }))
}

/// A real mouse click at the element's centre. Refused when something else is on top of it.
pub async fn click(s: &Session, id: i64) -> anyhow::Result<Value> {
    accept_banners(s).await;
    const GONE: &str = "No element with that id is on the page. Look again.";
    let Some(t) = target(s, id).await else { return Ok(refused(GONE)) };
    let Ok((x, y, owner)) = centre(s, &t).await else { return Ok(refused(GONE)) };
    match covered_by(s, &t, x, y, owner).await?.as_deref() {
        Some("OFFSCREEN") => return Ok(refused("This element is off screen and the page would not scroll to it. A dialog may have locked the page: deal with that first.")),
        Some(what) => return Ok(s.hide(refused(format!("covered: {what} is on top of this element"))).await),
        None => {}
    }
    let mut events = s.cdp.subscribe();
    // Sent to the page, at a point on screen: the browser passes it down to whichever frame is there.
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        s.call("Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": "left", "buttons": if kind == "mousePressed" { 1 } else { 0 }, "clickCount": 1 })).await?;
    }
    // If the click started a navigation, wait for the new page before answering.
    let navigating = tokio::time::timeout(Duration::from_millis(400), async {
        loop {
            match events.recv().await {
                Ok(e) if e.method == "Page.frameStartedLoading" && e.session_id.as_deref() == Some(s.target.as_str()) => break true,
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
    }
    done(s).await
}

/// Replaces the field's contents with `text`, as typing would.
pub async fn type_text(s: &Session, id: i64, text: &str) -> anyhow::Result<Value> {
    const NOT_A_FIELD: &str = "That element can't take text. Look again.";
    let Some(t) = target(s, id).await else { return Ok(refused(NOT_A_FIELD)) };
    let frame = t.frame.as_deref();
    if s.call_in(frame, "DOM.focus", json!({ "backendNodeId": t.node })).await.is_err() {
        return Ok(refused(NOT_A_FIELD));
    }
    replace_contents(s, frame, t.node, text).await?;
    done(s).await
}

/// Selects what a focused field holds and types over it.
async fn replace_contents(s: &Session, frame: Option<&str>, node: i64, text: &str) -> anyhow::Result<()> {
    let obj = s.call_in(frame, "DOM.resolveNode", json!({ "backendNodeId": node })).await?;
    s.call_in(frame, "Runtime.callFunctionOn", json!({ "objectId": obj["object"]["objectId"], "functionDeclaration": "function(){ if (this.select) this.select(); }" }))
        .await?;
    s.call_in(frame, "Input.insertText", json!({ "text": text })).await?;
    Ok(())
}

/// Types into a field of the page's own document, by node. Used for logins, which are never typed into a frame from another site.
pub async fn put(s: &Session, node: i64, text: &str) -> anyhow::Result<()> {
    s.call("DOM.focus", json!({ "backendNodeId": node })).await?;
    replace_contents(s, None, node, text).await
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

/// Presses one of the keys a form needs.
pub async fn press(s: &Session, key: &str) -> anyhow::Result<Value> {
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

/// A PNG of the viewport, or of the whole page from top to bottom.
pub async fn screenshot(s: &Session, full_page: bool) -> anyhow::Result<Vec<u8>> {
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

/// The whole page as markdown, on screen or not, cut to `max_chars`.
pub async fn markdown(s: &Session, max_chars: usize) -> anyhow::Result<Value> {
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
