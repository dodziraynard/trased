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
    s.call("Emulation.setDeviceMetricsOverride", json!({ "width": 1280, "height": 800, "deviceScaleFactor": 1, "mobile": false })).await?;
    Ok(())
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
    // Give scripts that run on load a moment to paint.
    tokio::time::sleep(Duration::from_millis(150)).await;
    status
}

/// `{ url, title, viewport }` of the page as it is now.
pub async fn info(s: &Session) -> anyhow::Result<Value> {
    let r = s
        .call("Runtime.evaluate", json!({ "expression": "JSON.stringify([location.href, document.title, innerWidth, innerHeight])", "returnByValue": true }))
        .await?;
    let parsed: Value = serde_json::from_str(r["result"]["value"].as_str().unwrap_or("[]")).unwrap_or(Value::Null);
    Ok(json!({ "url": parsed[0], "title": parsed[1], "viewport": { "width": parsed[2], "height": parsed[3] } }))
}

pub async fn navigate(s: &Session, url: &str) -> anyhow::Result<Value> {
    let events = s.cdp.subscribe();
    let r = s.call("Page.navigate", json!({ "url": url })).await?;
    if let Some(err) = r["errorText"].as_str().filter(|e| !e.is_empty()) {
        anyhow::bail!("the page did not open ({err})");
    }
    let status = wait_for_load(s, events, LOAD_TIMEOUT, r["loaderId"].as_str()).await;
    let mut page = info(s).await?;
    // The site's own answer for the page: a 404 or 500 still renders something.
    page["status"] = json!(status);
    Ok(page)
}

fn clip(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > MAX_NAME { format!("{}…", flat.chars().take(MAX_NAME).collect::<String>()) } else { flat }
}

/// The page as compact text in reading order. Controls an agent can act on
/// carry an id in brackets; the id is what `act` takes. Only what is on screen
/// is listed.
pub async fn look(s: &Session) -> anyhow::Result<Value> {
    let page = info(s).await?;
    let height = page["viewport"]["height"].as_f64().unwrap_or(800.0);
    let ax = s.call("Accessibility.getFullAXTree", json!({})).await?;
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

    let mut lines: Vec<String> = Vec::new();
    // Names already shown (a button's label is also a text node inside it) and secret values to keep out.
    let mut said = std::collections::HashSet::new();
    let mut controls = 0;
    for n in ordered {
        if n["ignored"].as_bool() == Some(true) {
            continue;
        }
        let role = n["role"]["value"].as_str().unwrap_or("");
        let interactive = INTERACTIVE.contains(&role);
        if !interactive && !CONTEXT.contains(&role) {
            continue;
        }
        let name = n["name"]["value"].as_str().unwrap_or("");
        if role == "StaticText" && (name.trim().is_empty() || said.contains(name)) {
            continue;
        }
        let id = n["backendDOMNodeId"].as_i64();
        let mut rect = None;
        if let Some(id) = id
            && let Ok(m) = s.call("DOM.getBoxModel", json!({ "backendNodeId": id })).await
            && let Some(q) = m["model"]["border"].as_array()
        {
            let f = |i: usize| q.get(i).and_then(Value::as_f64).unwrap_or(0.0);
            rect = Some((f(1), f(5) - f(1)));
        }
        if interactive && rect.is_none() {
            continue; // not rendered: nothing to click
        }
        if let Some((y, h)) = rect
            && (y > height || y + h < 0.0)
        {
            continue; // off screen
        }
        if lines.len() >= MAX_LINES {
            lines.push("  … more on this page than fits; scroll or narrow down".into());
            break;
        }
        said.insert(name.to_string());
        if interactive {
            let mut line = format!("[{}] {role} \"{}\"", id.unwrap_or_default(), clip(name));
            if let Some(v) = n["value"]["value"].as_str().filter(|v| !v.is_empty()) {
                // What was typed into a password or one-time-code field never leaves the browser.
                if secret_field(s, id.unwrap_or_default()).await {
                    said.insert(v.to_string());
                    line.push_str(" value=\"••••\"");
                } else {
                    line.push_str(&format!(" value=\"{}\"", clip(v)));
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
            lines.push(line);
            controls += 1;
        } else {
            lines.push(format!("  {role} \"{}\"", clip(name)));
        }
    }
    let text = lines.join("\n");
    Ok(json!({ "url": page["url"], "title": page["title"], "controls": controls, "bytes": text.len(), "text": text }))
}

/// Whether an element is a password or one-time-code field.
async fn secret_field(s: &Session, id: i64) -> bool {
    let Ok(d) = s.call("DOM.describeNode", json!({ "backendNodeId": id })).await else { return true };
    let attrs: Vec<&str> = d["node"]["attributes"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    attrs.chunks(2).any(|p| super::snapshot::is_secret_attr(p[0], p.get(1).copied().unwrap_or("")))
}

async fn centre(s: &Session, id: i64) -> anyhow::Result<(f64, f64)> {
    s.call("DOM.scrollIntoViewIfNeeded", json!({ "backendNodeId": id })).await?;
    let m = s.call("DOM.getBoxModel", json!({ "backendNodeId": id })).await?;
    let q = m["model"]["content"].as_array().cloned().unwrap_or_default();
    let f = |i: usize| q.get(i).and_then(Value::as_f64).unwrap_or(0.0);
    Ok(((f(0) + f(4)) / 2.0, (f(1) + f(5)) / 2.0))
}

/// What is on top at (x, y), if it is not the element or something inside it.
async fn covered_by(s: &Session, id: i64, x: f64, y: f64) -> anyhow::Result<Option<String>> {
    let hit = s.call("DOM.getNodeForLocation", json!({ "x": x as i64, "y": y as i64, "includeUserAgentShadowDOM": true })).await?;
    let top = hit["backendNodeId"].as_i64().unwrap_or_default();
    if top == id {
        return Ok(None);
    }
    let top_obj = s.call("DOM.resolveNode", json!({ "backendNodeId": top })).await?;
    let own_obj = s.call("DOM.resolveNode", json!({ "backendNodeId": id })).await?;
    let inside = s
        .call(
            "Runtime.callFunctionOn",
            json!({
                "objectId": own_obj["object"]["objectId"],
                "functionDeclaration": "function(o){ return this.contains(o) || (o.getRootNode && o.getRootNode().host === this) }",
                "arguments": [{ "objectId": top_obj["object"]["objectId"] }],
                "returnByValue": true
            }),
        )
        .await?;
    if inside["result"]["value"].as_bool() == Some(true) {
        return Ok(None);
    }
    let what = s.call("DOM.describeNode", json!({ "backendNodeId": top })).await?;
    Ok(Some(what["node"]["nodeName"].as_str().unwrap_or("another element").to_lowercase()))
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
    let Ok((x, y)) = centre(s, id).await else { return Ok(refused("No element with that id is on the page. Look again.")) };
    if let Some(what) = covered_by(s, id, x, y).await? {
        return Ok(refused(format!("covered: a <{what}> is on top of this element")));
    }
    let mut events = s.cdp.subscribe();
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
    }
    done(s).await
}

/// Replaces the field's contents with `text`, as typing would.
pub async fn type_text(s: &Session, id: i64, text: &str) -> anyhow::Result<Value> {
    if s.call("DOM.focus", json!({ "backendNodeId": id })).await.is_err() {
        return Ok(refused("That element can't take text. Look again."));
    }
    let obj = s.call("DOM.resolveNode", json!({ "backendNodeId": id })).await?;
    s.call(
        "Runtime.callFunctionOn",
        json!({ "objectId": obj["object"]["objectId"], "functionDeclaration": "function(){ if (this.select) this.select(); }" }),
    )
    .await?;
    s.call("Input.insertText", json!({ "text": text })).await?;
    done(s).await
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

/// The viewport as a PNG.
pub async fn screenshot(s: &Session) -> anyhow::Result<Vec<u8>> {
    let r = s.call("Page.captureScreenshot", json!({ "format": "png" })).await?;
    Ok(base64::engine::general_purpose::STANDARD.decode(r["data"].as_str().unwrap_or_default())?)
}
