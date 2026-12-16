//! The page as text an agent can act on: what `look`, `scroll`, `find` and the
//! actions answer with. For each document, one pass over the accessibility
//! tree says what things are, and one layout snapshot says where they are and
//! what their elements carry (link targets, titles). Things on one row come
//! out on one line, and each control gets a short id.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use serde_json::{Value, json};

use super::Session;
use super::page::{self, Placed};
use super::session::Shown;
use super::snapshot::is_secret_attr;

/// Roles an agent can act on. Each gets an id.
const INTERACTIVE: &[&str] = &[
    "button", "link", "textbox", "combobox", "checkbox", "radio", "menuitem", "tab", "searchbox", "switch", "slider", "option", "menuitemcheckbox",
    "menuitemradio", "spinbutton", "treeitem",
];
/// Roles shown without an id, for the context around the controls.
const CONTEXT: &[&str] = &["heading", "StaticText", "image", "cell", "columnheader", "rowheader", "gridcell", "dialog", "alertdialog"];
/// Roles whose contents read as one line: a table row, a list item, a card.
const ROWS: &[&str] = &["row", "LayoutTableRow", "listitem", "article"];
/// Roles whose text is one block: pieces that wrap onto the next line still belong together.
const BLOCKS: &[&str] = &[
    "paragraph", "heading", "listitem", "cell", "columnheader", "rowheader", "gridcell", "blockquote", "caption", "figcaption", "term", "definition", "LabelText",
    "legend", "status", "alert",
];
const CELLS: &[&str] = &["cell", "columnheader", "rowheader", "gridcell"];
/// Blocks of running text: two of them are never one line.
const PARAGRAPHS: &[&str] = &["paragraph", "blockquote", "definition"];
/// States worth saying about a control.
const STATES: &[&str] = &["focused", "disabled", "expanded", "checked", "selected"];

pub const MAX_NAME: usize = 80;
/// A line longer than this is broken: a whole article in one table cell is still readable in pieces.
const MAX_LINE: usize = 320;

pub fn clip(text: &str) -> String {
    let flat = flat(text);
    if flat.chars().count() > MAX_NAME { format!("{}…", flat.chars().take(MAX_NAME).collect::<String>()) } else { flat }
}

/// Text on one line, single-spaced, without icon-font glyphs (private-use characters that render as pictures).
fn flat(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || ('\u{e000}'..='\u{f8ff}').contains(&c)).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Brackets inside a control's text would read as the end of the control.
fn unbracket(text: &str) -> String {
    text.replace('[', "(").replace(']', ")")
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// What a layout snapshot says about one node.
#[derive(Default)]
struct DomNode {
    rect: Option<Rect>,
    /// Its CSS display, when it has a box.
    display: String,
    children: Vec<i64>,
    tag: String,
    text: String,
    attrs: Vec<(String, String)>,
}

impl DomNode {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str()).filter(|v| !v.trim().is_empty())
    }
}

/// The documents of one renderer (the page and its same-site frames, or one
/// frame from another site), by backend node id, with every box placed on screen.
#[derive(Default)]
struct Dom {
    nodes: HashMap<i64, DomNode>,
    parent: HashMap<i64, i64>,
    /// The first document's scroll position and size: `(scroll_y, content_height)`.
    scroll: Option<(f64, f64)>,
    /// A large element scrolled inside the page (an app's main pane): `(scroll_top, client_height, scroll_height)`.
    pane: Option<(f64, f64, f64)>,
    /// Elements with a click handler, or a pointer or grab cursor their parent doesn't have, or
    /// that can be dragged: things a person would click or drag even when the page doesn't call them buttons.
    clickable: HashSet<i64>,
}

impl Dom {
    async fn capture(s: &Session, frame: Option<&str>, origin: (f64, f64), viewport: (f64, f64)) -> Dom {
        let Ok(mut snap) = s.call_in(frame, "DOMSnapshot.captureSnapshot", json!({ "computedStyles": ["cursor", "display"], "includeDOMRects": true })).await else { return Dom::default() };
        // Passwords typed for the caller are gone from the page's text before any of it is read.
        super::login::hide(&mut snap["strings"], &s.held_secrets().await);
        let strings: Vec<&str> = snap["strings"].as_array().map(|a| a.iter().map(|v| v.as_str().unwrap_or("")).collect()).unwrap_or_default();
        let st = |v: &Value| v.as_i64().and_then(|i| usize::try_from(i).ok()).and_then(|i| strings.get(i).copied()).unwrap_or("");
        let docs = snap["documents"].as_array().cloned().unwrap_or_default();
        let mut out = Dom::default();
        // Where each document's top-left corner is on screen: the first is at `origin`,
        // a frame's is where its element is in the document that holds it.
        let mut origins: Vec<Option<(f64, f64)>> = vec![None; docs.len()];
        if let Some(o) = origins.first_mut() {
            *o = Some(origin);
        }
        let mut done = vec![false; docs.len()];
        while let Some(d) = (0..docs.len()).find(|&d| !done[d] && origins[d].is_some()) {
            done[d] = true;
            let doc = &docs[d];
            let (ox, oy) = origins[d].unwrap_or_default();
            let (sx, sy) = (doc["scrollOffsetX"].as_f64().unwrap_or(0.0), doc["scrollOffsetY"].as_f64().unwrap_or(0.0));
            if d == 0 {
                out.scroll = Some((sy, doc["contentHeight"].as_f64().unwrap_or(0.0)));
            }
            let nodes = &doc["nodes"];
            let backend: Vec<i64> = nodes["backendNodeId"].as_array().map(|a| a.iter().map(|v| v.as_i64().unwrap_or(-1)).collect()).unwrap_or_default();
            let parents = nodes["parentIndex"].as_array().cloned().unwrap_or_default();
            let names = nodes["nodeName"].as_array().cloned().unwrap_or_default();
            let values = nodes["nodeValue"].as_array().cloned().unwrap_or_default();
            let attributes = nodes["attributes"].as_array().cloned().unwrap_or_default();
            for (i, id) in backend.iter().enumerate() {
                let attrs: Vec<(String, String)> = attributes.get(i).and_then(Value::as_array).map(|a| a.chunks(2).map(|p| (st(&p[0]).to_string(), p.get(1).map(st).unwrap_or("").to_string())).collect()).unwrap_or_default();
                // Something a person can pick up and drag is something they would aim at.
                if attrs.iter().any(|(k, v)| k == "draggable" && v == "true") {
                    out.clickable.insert(*id);
                }
                out.nodes.insert(*id, DomNode { tag: names.get(i).map(st).unwrap_or("").to_ascii_lowercase(), text: values.get(i).map(st).unwrap_or("").to_string(), attrs, ..Default::default() });
            }
            let parent: Vec<Option<usize>> = parents.iter().map(|p| p.as_i64().and_then(|p| usize::try_from(p).ok())).collect();
            for (i, p) in parent.iter().enumerate() {
                if let Some(p) = p.and_then(|p| backend.get(p))
                    && let Some(parent) = out.nodes.get_mut(p)
                {
                    parent.children.push(backend[i]);
                    out.parent.insert(backend[i], *p);
                }
            }
            for i in nodes["isClickable"]["index"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
                if let Some(&id) = backend.get(i as usize) {
                    out.clickable.insert(id);
                }
            }
            let layout = &doc["layout"];
            let bounds = layout["bounds"].as_array().cloned().unwrap_or_default();
            let scrolls = layout["scrollRects"].as_array().cloned().unwrap_or_default();
            let clients = layout["clientRects"].as_array().cloned().unwrap_or_default();
            let styles = layout["styles"].as_array().cloned().unwrap_or_default();
            let mut pointer = vec![false; backend.len()];
            for (j, n) in layout["nodeIndex"].as_array().into_iter().flatten().enumerate() {
                if let Some(n) = n.as_u64().map(|n| n as usize).filter(|n| *n < pointer.len()) {
                    pointer[n] = matches!(styles.get(j).and_then(|v| v.get(0)).map(st), Some("pointer" | "grab" | "move"));
                    if let Some(node) = out.nodes.get_mut(&backend[n]) {
                        node.display = styles.get(j).and_then(|v| v.get(1)).map(st).unwrap_or("").to_string();
                    }
                }
            }
            for (i, on) in pointer.iter().enumerate() {
                if *on && !parent[i].is_some_and(|p| pointer.get(p) == Some(&true)) {
                    out.clickable.insert(backend[i]);
                }
            }
            for (j, n) in layout["nodeIndex"].as_array().into_iter().flatten().enumerate() {
                let Some(&id) = n.as_u64().and_then(|n| backend.get(n as usize)) else { continue };
                let b = |a: &[Value], k: usize| a.get(j).and_then(|r| r.get(k)).and_then(Value::as_f64).unwrap_or(0.0);
                let rect = Rect { x: b(&bounds, 0) - sx + ox, y: b(&bounds, 1) - sy + oy, w: b(&bounds, 2), h: b(&bounds, 3) };
                if let Some(node) = out.nodes.get_mut(&id) {
                    node.rect = Some(rect);
                }
                // An element that scrolls its own content and fills most of the screen: the page's real scroller.
                let (client_h, scroll_h, scroll_top) = (b(&clients, 3), b(&scrolls, 3), b(&scrolls, 1));
                if d == 0 && client_h >= viewport.1 * 0.5 && scroll_h > client_h + 4.0 && rect.w >= viewport.0 * 0.4 && out.pane.is_none_or(|(_, c, _)| client_h > c) {
                    out.pane = Some((scroll_top, client_h, scroll_h));
                }
            }
            // Frames in this document: their documents start where their elements are.
            let cdi = &nodes["contentDocumentIndex"];
            for (n, child) in cdi["index"].as_array().into_iter().flatten().zip(cdi["value"].as_array().into_iter().flatten()) {
                let (Some(n), Some(child)) = (n.as_u64(), child.as_u64()) else { continue };
                let at = backend.get(n as usize).and_then(|id| out.nodes.get(id)).and_then(|o| o.rect);
                if let (Some(r), Some(slot)) = (at, origins.get_mut(child as usize)) {
                    *slot = Some((r.x, r.y));
                }
            }
        }
        out
    }

    /// A few words to tell a nameless control by: a title or label on it or inside it, an image's
    /// alt text, an icon's title, then a test id or name, then where a link goes.
    fn hint(&self, node: i64) -> Option<String> {
        let own = self.nodes.get(&node)?;
        let mut queue = std::collections::VecDeque::from([node]);
        let mut seen = 0;
        while let Some(n) = queue.pop_front() {
            seen += 1;
            if seen > 60 {
                break;
            }
            let Some(el) = self.nodes.get(&n) else { continue };
            for key in ["title", "aria-label", "alt"] {
                if let Some(v) = el.attr(key) {
                    return Some(v.to_string());
                }
            }
            if el.tag == "title" {
                let text: String = el.children.iter().filter_map(|c| self.nodes.get(c)).map(|c| c.text.as_str()).collect();
                if !text.trim().is_empty() {
                    return Some(text);
                }
            }
            queue.extend(el.children.iter().copied());
        }
        for key in ["data-testid", "data-test", "name", "id"] {
            // An id reads as words when it has a separator in it ("cart-link"); "mwkw" or "r3f" doesn't.
            if let Some(v) = own.attr(key).filter(|v| v.chars().any(char::is_alphabetic) && !v.contains(':') && (key != "id" || v.contains(['-', '_']))) {
                return Some(v.replace(['-', '_'], " "));
            }
        }
        own.attr("href").filter(|h| !h.starts_with("javascript:")).map(|h| format!("→ {}", h.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/')))
    }

    fn secret(&self, node: i64) -> bool {
        self.nodes.get(&node).is_none_or(|n| n.attrs.iter().any(|(k, v)| is_secret_attr(k, v)))
    }

    /// Whether a clickable element a page doesn't call a control should get an id:
    /// one a person could aim at, not a wrapper around most of the screen.
    fn clickable(&self, node: i64, viewport: (f64, f64)) -> bool {
        self.clickable.contains(&node)
            && self.nodes.get(&node).and_then(|n| n.rect).is_some_and(|r| r.w >= 4.0 && r.h >= 4.0 && r.w * r.h <= 0.4 * viewport.0 * viewport.1)
            && self.nodes.get(&node).is_some_and(|n| !matches!(n.tag.as_str(), "body" | "html" | "label" | "#document"))
    }

    /// The box of the biggest element around `node` that is still about one line tall:
    /// the toolbar a link sits in, the price bar of a card. Things on one line inside it read as one line.
    fn strip(&self, node: i64) -> Option<Rect> {
        let mut rect = self.nodes.get(&node)?.rect?;
        let most = (rect.h * 1.8).max(rect.h + 16.0);
        let mut at = node;
        while let Some(&p) = self.parent.get(&at) {
            match self.nodes.get(&p).and_then(|n| n.rect) {
                Some(r) if r.h <= most && r.w >= rect.w => rect = r,
                Some(_) => break,
                None => {}
            }
            at = p;
        }
        Some(rect)
    }

    /// The block box whose line the node's text flows in: the nearest element around it that isn't inline.
    fn block(&self, node: i64) -> Option<i64> {
        let mut at = node;
        loop {
            let n = self.nodes.get(&at)?;
            let inline = n.display.is_empty() || n.display.starts_with("inline") || n.display == "contents";
            if !inline && at != node || !inline && n.tag != "#text" {
                return Some(at);
            }
            at = *self.parent.get(&at)?;
        }
    }

    /// Whether there is any text inside the element.
    fn has_text(&self, node: i64) -> bool {
        let mut stack = vec![node];
        let mut seen = 0;
        while let Some(n) = stack.pop() {
            seen += 1;
            let Some(el) = self.nodes.get(&n) else { continue };
            if seen > 200 || (el.tag == "#text" && el.text.chars().any(char::is_alphanumeric)) {
                return true;
            }
            stack.extend(el.children.iter().copied());
        }
        false
    }
}

/// One thing worth showing: a control, a heading, a piece of text.
#[derive(Clone, Debug)]
pub(super) struct Item {
    kind: Kind,
    text: String,
    rect: Option<Rect>,
    /// Keys of the row, block and table cell the item sits in.
    row: Option<String>,
    block: Option<String>,
    cell: Option<String>,
    /// In a table with column headers: its cells are kept apart with " | ".
    pipes: bool,
    /// Its block is a paragraph of running text.
    para: bool,
    /// The one-line-tall box around it (see `Dom::strip`).
    strip: Option<Rect>,
    /// The block box its text flows in (see `Dom::block`), by document.
    flow: Option<(usize, i64)>,
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Control { id: i64, name: String, url: Option<String> },
    Heading,
    Text,
    /// A dialog or a frame: always a line of its own.
    Marker,
}

/// Where a reading comes from: the page, a frame from its own site, or a frame from another site.
struct Source<'a> {
    placed: Option<&'a Placed>,
    frame_id: Option<&'a str>,
    tree: usize,
}

/// Context handed down the tree while walking it.
#[derive(Clone, Default)]
struct Ctx {
    row: Option<String>,
    block: Option<String>,
    cell: Option<String>,
    pipes: bool,
    para: bool,
    /// Under something already printed, whose name says this text.
    under: bool,
}

/// Reads one accessibility tree into `items`.
async fn read_tree(s: &Session, src: &Source<'_>, dom: &Dom, viewport: (f64, f64), items: &mut Vec<Item>, secrets: &mut HashSet<String>) {
    let cdp = src.placed.map(|p| p.frame.session.as_str());
    let params = src.frame_id.map(|id| json!({ "frameId": id })).unwrap_or_else(|| json!({}));
    let Ok(mut ax) = s.call_in(cdp, "Accessibility.getFullAXTree", params).await else { return };
    // Passwords typed for the caller are taken out before a name is shortened, so no part of one survives the cut.
    super::login::hide(&mut ax, &s.held_secrets().await);
    let nodes = ax["nodes"].as_array().cloned().unwrap_or_default();
    let id_of = |n: &Value| n["nodeId"].as_str().unwrap_or_default().to_string();
    let role_of = |n: &Value| n["role"]["value"].as_str().unwrap_or_default().to_string();
    let by_id: HashMap<String, &Value> = nodes.iter().map(|n| (id_of(n), n)).collect();
    let children = |n: &Value| -> Vec<String> { n["childIds"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect() };
    let key = |id: &str| format!("{}:{id}", src.tree);

    // What is worth a line of its own: a control, or a heading.
    let listed = |n: &Value| n["ignored"].as_bool() != Some(true) && (INTERACTIVE.contains(&role_of(n).as_str()) || role_of(n) == "heading");
    // Nodes with a listed node somewhere beneath them, and tables with column headers.
    let mut holds_listed: HashSet<String> = HashSet::new();
    let mut headed_tables: HashSet<String> = HashSet::new();
    for n in &nodes {
        let start = listed(n);
        let header = role_of(n) == "columnheader";
        if !start && !header {
            continue;
        }
        let mut at = n["parentId"].as_str().map(str::to_string);
        while let Some(p) = at {
            let Some(pn) = by_id.get(&p) else { break };
            if header && matches!(role_of(pn).as_str(), "table" | "grid" | "treegrid") {
                headed_tables.insert(p.clone());
                if !start {
                    break;
                }
            }
            if start && !holds_listed.insert(p.clone()) && !header {
                break;
            }
            at = pn["parentId"].as_str().map(str::to_string);
        }
    }

    let mut stack: Vec<(&Value, Ctx)> = nodes.first().map(|n| vec![(n, Ctx::default())]).unwrap_or_default();
    let mut visited = HashSet::new();
    let mut elements = s.elements.lock().await;
    while let Some((n, ctx)) = stack.pop() {
        let nid = id_of(n);
        if !visited.insert(nid.clone()) {
            continue;
        }
        let role = role_of(n);
        let mut inner = ctx.clone();
        if ROWS.contains(&role.as_str()) {
            inner.row = Some(key(&nid));
        }
        if BLOCKS.contains(&role.as_str()) {
            inner.block = Some(key(&nid));
            inner.para = PARAGRAPHS.contains(&role.as_str());
        }
        if CELLS.contains(&role.as_str()) {
            inner.cell = Some(key(&nid));
        }
        if matches!(role.as_str(), "table" | "grid" | "treegrid") {
            inner.pipes = headed_tables.contains(&nid);
        }
        // Something clickable the page doesn't call a control (a card, an icon in a <div>): it gets an id,
        // and its text is one block after it.
        let clickable = !ctx.under
            && !INTERACTIVE.contains(&role.as_str())
            && !matches!(role.as_str(), "StaticText" | "RootWebArea" | "heading")
            && n["ignored"].as_bool() != Some(true)
            && !holds_listed.contains(&nid)
            && n["backendDOMNodeId"].as_i64().is_some_and(|b| dom.clickable(b, viewport));
        if clickable {
            inner.block = Some(key(&nid));
            inner.para = false;
        }
        let printed = emit(n, &role, clickable, src.tree, &ctx, &inner, &by_id, &holds_listed, dom, cdp, &mut elements, items, secrets);
        if printed && role != "dialog" && role != "alertdialog" {
            inner.under = true;
        }
        for c in children(n).iter().rev() {
            if let Some(c) = by_id.get(c) {
                stack.push((c, inner.clone()));
            }
        }
    }
}

/// Adds the item for one node, if it is worth one. Returns whether it was printed.
#[allow(clippy::too_many_arguments)]
fn emit(
    n: &Value,
    role: &str,
    clickable: bool,
    tree: usize,
    ctx: &Ctx,
    inner: &Ctx,
    by_id: &HashMap<String, &Value>,
    holds_listed: &HashSet<String>,
    dom: &Dom,
    cdp: Option<&str>,
    elements: &mut super::session::Elements,
    items: &mut Vec<Item>,
    secrets: &mut HashSet<String>,
) -> bool {
    if n["ignored"].as_bool() == Some(true) {
        return false;
    }
    let interactive = INTERACTIVE.contains(&role) || clickable;
    if !interactive && !CONTEXT.contains(&role) {
        return false;
    }
    let nid = n["nodeId"].as_str().unwrap_or_default();
    let name = n["name"]["value"].as_str().unwrap_or("").trim().to_string();
    let backend = n["backendDOMNodeId"].as_i64();
    let rect = backend.and_then(|b| dom.nodes.get(&b)).and_then(|d| d.rect);
    let strip = backend.and_then(|b| dom.strip(b));
    let flow = backend.and_then(|b| dom.block(b)).map(|b| (tree, b));
    let item = |kind: Kind, text: String, rect: Option<Rect>| Item { kind, text, rect, row: inner.row.clone(), block: inner.block.clone(), cell: inner.cell.clone(), pipes: inner.pipes, para: inner.para, strip, flow };

    if role == "StaticText" {
        // Loose text made only of punctuation (the brackets and bars between links) carries nothing.
        if ctx.under || !name.chars().any(char::is_alphanumeric) || secrets.contains(&name) {
            return false;
        }
        items.push(item(Kind::Text, flat(&name), rect));
        return true;
    }
    // A table cell that holds links or buttons is only a wrapper: they speak for themselves.
    if CELLS.contains(&role) && holds_listed.contains(nid) {
        return false;
    }
    // A heading that is one link, word for word, is said by the link.
    if role == "heading" && holds_listed.contains(nid) {
        let mut below: Vec<String> = n["childIds"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        while let Some(id) = below.pop() {
            let Some(c) = by_id.get(&id) else { continue };
            let crole = c["role"]["value"].as_str().unwrap_or("");
            if c["ignored"].as_bool() != Some(true) && INTERACTIVE.contains(&crole) && c["name"]["value"].as_str().map(str::trim) == Some(name.as_str()) {
                return false;
            }
            below.extend(c["childIds"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string));
        }
    }
    if !interactive {
        if name.is_empty() || ctx.under {
            return false;
        }
        let (kind, text) = match role {
            "heading" => {
                let level = n["properties"].as_array().into_iter().flatten().find(|p| p["name"] == "level").and_then(|p| p["value"]["value"].as_u64()).unwrap_or(2).clamp(1, 4);
                (Kind::Heading, format!("{} {}", "#".repeat(level as usize), flat(&name)))
            }
            "image" => (Kind::Text, format!("(image: {})", clip(&name))),
            "dialog" | "alertdialog" => (Kind::Marker, format!("dialog: {}", clip(&name))),
            _ => (Kind::Text, clip(&name)),
        };
        items.push(item(kind, text, rect));
        return true;
    }

    // A control: not rendered means nothing to click.
    let (Some(backend), Some(r)) = (backend, rect) else { return false };
    if r.w < 1.0 || r.h < 1.0 {
        return false;
    }
    let id = elements.id_for(cdp, backend, Some(&format!("{role} {name}")));
    // A clickable thing with text inside: the id, then its text as it reads.
    if clickable && name.is_empty() && dom.has_text(backend) {
        items.push(item(Kind::Control { id, name: String::new(), url: None }, format!("[{id}]"), Some(r)));
        return false;
    }
    let props: Vec<&Value> = n["properties"].as_array().into_iter().flatten().collect();
    let url = props.iter().find(|p| p["name"] == "url").and_then(|p| p["value"]["value"].as_str()).map(str::to_string);
    let shown_name = if name.is_empty() { dom.hint(backend).unwrap_or_default() } else { name.clone() };
    let mut text = format!("[{id}");
    if role != "link" && !clickable {
        text.push(' ');
        text.push_str(role);
    }
    if !shown_name.is_empty() {
        text.push(' ');
        text.push_str(&unbracket(&clip(&shown_name)));
    }
    let states: Vec<&str> = STATES
        .iter()
        .copied()
        .filter(|key| props.iter().any(|p| p["name"] == *key && (p["value"]["value"].as_bool() == Some(true) || p["value"]["value"].as_str() == Some("true"))))
        .collect();
    if !states.is_empty() {
        text.push_str(&format!(" ({})", states.join(", ")));
    }
    if let Some(v) = n["value"]["value"].as_str().filter(|v| !v.is_empty()) {
        // What was typed into a password or one-time-code field never leaves the browser.
        if dom.secret(backend) {
            secrets.insert(v.to_string());
            text.push_str(" = \"••••\"");
        } else {
            text.push_str(&format!(" = \"{}\"", unbracket(&clip(v))));
        }
    }
    text.push(']');
    items.push(item(Kind::Control { id, name: shown_name, url }, text, Some(r)));
    true
}

/// Text the next or previous control already says: a label beside its field, a caption in its button.
fn drop_echoes(items: &mut Vec<Item>) {
    let said_by = |i: usize, items: &[Item]| -> bool {
        let t = items[i].text.to_lowercase();
        let t = t.strip_prefix("(image: ").and_then(|t| t.strip_suffix(')')).unwrap_or(&t).to_string();
        let near = [i.checked_sub(1), Some(i + 1)];
        near.into_iter().flatten().filter_map(|j| items.get(j)).any(|o| match &o.kind {
            Kind::Control { name, .. } => {
                let n = name.to_lowercase();
                !n.is_empty() && (n == t || (n.starts_with(&t) && t.len() >= 3))
            }
            _ => false,
        })
    };
    // A heading that repeats the link beside it, as a news card does: the link says it once,
    // and what the heading adds (a kicker such as "Opinion") stays, before the link.
    let mut i = 0;
    while i < items.len() {
        if items[i].kind == Kind::Heading {
            let (marks, body) = items[i].text.split_once(' ').unwrap_or_default();
            let echo = [i.checked_sub(1), Some(i + 1)].into_iter().flatten().find_map(|j| match items.get(j).map(|o| &o.kind) {
                Some(Kind::Control { name, .. }) if (12..=MAX_NAME).contains(&name.chars().count()) && body.ends_with(name.as_str()) => Some((j, body.len() - name.len())),
                _ => None,
            });
            if let Some((j, at)) = echo {
                let rest = body[..at].trim_end().to_string();
                if rest.is_empty() {
                    items.remove(i);
                    continue;
                }
                items[i].text = format!("{marks} {rest}");
                if j + 1 == i {
                    items.swap(j, i);
                }
            }
        }
        i += 1;
    }
    let mut keep = vec![true; items.len()];
    for i in 0..items.len() {
        if items[i].kind == Kind::Text {
            keep[i] = !said_by(i, items) && !(i > 0 && items[i - 1].kind == Kind::Text && items[i - 1].text == items[i].text);
        }
    }
    let mut k = keep.iter();
    items.retain(|_| *k.next().unwrap_or(&true));
}

/// Whether `b` continues the line `a` ends.
fn same_line(a: &Item, b: &Item) -> bool {
    if matches!(a.kind, Kind::Heading | Kind::Marker) || matches!(b.kind, Kind::Heading | Kind::Marker) {
        return false;
    }
    if a.block.is_some() && a.block == b.block || a.flow.is_some() && a.flow == b.flow {
        return true;
    }
    if a.para || b.para {
        return false;
    }
    if a.row.is_some() || b.row.is_some() {
        return a.row == b.row;
    }
    // Side by side on screen, left to right with a small gap, in something one line tall: a toolbar, a byline.
    let inside = |r: Rect, s: Option<Rect>| s.is_some_and(|s| r.x >= s.x - 1.0 && r.x + r.w <= s.x + s.w + 1.0 && r.y >= s.y - 1.0 && r.y + r.h <= s.y + s.h + 1.0);
    match (a.rect, b.rect) {
        (Some(p), Some(q)) => {
            let (pc, qc) = (p.y + p.h / 2.0, q.y + q.h / 2.0);
            (pc - qc).abs() <= p.h.max(q.h) / 2.0 && q.x + 2.0 >= p.x && q.x - (p.x + p.w) < 120.0 && (inside(q, a.strip) || inside(p, b.strip))
        }
        _ => false,
    }
}

/// A line of the page as shown, and where it is.
pub(super) struct Line {
    pub text: String,
    pub top: Option<f64>,
    pub bottom: Option<f64>,
    pub controls: usize,
}

/// The most of one piece of running text the screen shows; `find`, a section and `read` give all of it.
const SCREEN_TEXT: usize = 200;

/// Groups items into lines. `urls`: say where each link goes. `cut`: the most of a piece of text to show.
fn lines(items: &[Item], urls: bool, origin: &str, cut: Option<usize>) -> Vec<Line> {
    // A link that is only punctuation, next to a link to the same place, is part of that link's text.
    let fragment = |i: usize| -> bool {
        let Kind::Control { name, url: Some(u), .. } = &items[i].kind else { return false };
        if name.chars().any(char::is_alphanumeric) {
            return false;
        }
        [i.checked_sub(1), Some(i + 1)].into_iter().flatten().filter_map(|j| items.get(j)).any(|o| matches!(&o.kind, Kind::Control { url: Some(v), .. } if v == u))
    };
    let mut out: Vec<Line> = Vec::new();
    let mut last: Option<&Item> = None;
    for (i, item) in items.iter().enumerate() {
        let piece = match &item.kind {
            Kind::Text | Kind::Heading if cut.is_some_and(|n| item.text.chars().count() > n) => format!("{}…", item.text.chars().take(cut.unwrap_or_default()).collect::<String>()),
            Kind::Control { name, .. } if fragment(i) => name.clone(),
            Kind::Control { url: Some(u), .. } if urls => format!("{} → {}", item.text.trim_end_matches(']'), short_url(u, origin)) + "]",
            _ => item.text.clone(),
        };
        let join = last.is_some_and(|l| same_line(l, item)) && out.last().is_some_and(|l| l.text.chars().count() + piece.chars().count() < MAX_LINE);
        let control = usize::from(matches!(item.kind, Kind::Control { .. }) && !fragment(i));
        match out.last_mut() {
            Some(line) if join => {
                line.controls += control;
                let between_cells = item.pipes && last.is_some_and(|l| l.cell.is_some() && l.cell != item.cell);
                let tight = piece.starts_with([',', '.', ';', ':', '!', '?', ')', '%']);
                line.text.push_str(if between_cells { " | " } else if tight { "" } else { " " });
                line.text.push_str(&piece);
                if let Some(r) = item.rect {
                    line.top = Some(line.top.map_or(r.y, |t| t.min(r.y)));
                    line.bottom = Some(line.bottom.map_or(r.y + r.h, |b| b.max(r.y + r.h)));
                }
            }
            _ => out.push(Line { text: piece, top: item.rect.map(|r| r.y), bottom: item.rect.map(|r| r.y + r.h), controls: control }),
        }
        last = Some(item);
    }
    out
}

/// A link's address as short as it can be said: a path on this site, the full address elsewhere.
fn short_url(url: &str, origin: &str) -> String {
    url.strip_prefix(origin).filter(|rest| rest.starts_with('/')).map(str::to_string).unwrap_or_else(|| url.to_string())
}

/// Everything readable on the page and in its frames, in reading order.
pub(super) struct Reading {
    pub items: Vec<Item>,
    pub url: String,
    pub title: String,
    pub height: f64,
    pub width: f64,
    pub more_above: bool,
    pub more_below: bool,
    pub document: String,
}

/// Reads the page and its frames. Ids are handed out for every control, on screen or not.
pub(super) async fn read(s: &Session) -> anyhow::Result<Reading> {
    let page = page::info(s).await?;
    let height = page["viewport"]["height"].as_f64().unwrap_or(800.0);
    let width = page["viewport"]["width"].as_f64().unwrap_or(1280.0);
    let document = s.call("Page.getFrameTree", json!({})).await.ok().and_then(|t| t["frameTree"]["frame"]["loaderId"].as_str().map(str::to_string)).unwrap_or_default();
    s.elements.lock().await.begin(&document);
    let page::Frames { same_site, elsewhere: placed } = page::frames(s, width, height).await;
    let dom = Dom::capture(s, None, (0.0, 0.0), (width, height)).await;
    let mut items = Vec::new();
    let mut secrets = HashSet::new();
    let mut tree = 0;
    let header = |p: &Placed| {
        let title = if p.frame.title.trim().is_empty() { "embedded frame" } else { p.frame.title.trim() };
        format!("frame: {}{}", clip(title), if p.central { " (on top of the page)" } else { "" })
    };
    let marker = |text: String, y: f64| Item { kind: Kind::Marker, text, rect: Some(Rect { x: 0.0, y, w: 1.0, h: 1.0 }), row: None, block: None, cell: None, pipes: false, para: false, strip: None, flow: None };
    // A frame from another site over the middle of the screen (a consent dialog, usually) comes first, the rest after the page.
    for p in placed.iter().filter(|p| p.central) {
        tree += 1;
        let fdom = Dom::capture(s, Some(&p.frame.session), (p.x, p.y), (width, height)).await;
        items.push(marker(header(p), p.y));
        read_tree(s, &Source { placed: Some(p), frame_id: None, tree }, &fdom, (width, height), &mut items, &mut secrets).await;
    }
    read_tree(s, &Source { placed: None, frame_id: None, tree: 0 }, &dom, (width, height), &mut items, &mut secrets).await;
    // Frames from the page's own site share its renderer, and its layout snapshot.
    for id in &same_site {
        tree += 1;
        read_tree(s, &Source { placed: None, frame_id: Some(id), tree }, &dom, (width, height), &mut items, &mut secrets).await;
    }
    for p in placed.iter().filter(|p| !p.central) {
        tree += 1;
        let fdom = Dom::capture(s, Some(&p.frame.session), (p.x, p.y), (width, height)).await;
        let before = items.len();
        items.push(marker(header(p), p.y));
        read_tree(s, &Source { placed: Some(p), frame_id: None, tree }, &fdom, (width, height), &mut items, &mut secrets).await;
        if items.len() == before + 1 {
            items.pop(); // nothing readable in it (an ad, a tracker)
        }
    }
    drop_echoes(&mut items);
    let (mut more_above, mut more_below) = match dom.scroll {
        Some((y, content)) => (y > 1.0, y + height < content - 1.0),
        None => (false, false),
    };
    if let Some((top, client, total)) = dom.pane {
        more_above |= top > 1.0;
        more_below |= top + client < total - 1.0;
    }
    Ok(Reading {
        items,
        url: page["url"].as_str().unwrap_or_default().to_string(),
        title: page["title"].as_str().unwrap_or_default().to_string(),
        height,
        width,
        more_above,
        more_below,
        document,
    })
}

impl Reading {
    fn origin(&self) -> String {
        url::Url::parse(&self.url).map(|u| u.origin().ascii_serialization()).unwrap_or_default()
    }

    /// The lines on screen.
    pub fn screen(&self, urls: bool) -> Vec<Line> {
        let on = |r: &Rect| r.y < self.height && r.y + r.h > 0.0 && r.x < self.width && r.x + r.w > 0.0;
        let mut visible: Vec<Item> = Vec::new();
        let mut shown = false;
        for item in &self.items {
            // No box of its own (text the layout split up): it goes with what came before it.
            shown = item.rect.map_or(shown, |r| on(&r));
            if shown {
                visible.push(item.clone());
            }
        }
        lines(&visible, urls, &self.origin(), Some(SCREEN_TEXT))
    }

    /// Every line of the page, on screen or not.
    pub fn whole(&self, urls: bool) -> Vec<Line> {
        lines(&self.items, urls, &self.origin(), None)
    }

    /// The lines under the heading that has all of `words`, down to the next heading as big.
    fn section(&self, words: &[String], urls: bool) -> Option<Vec<Line>> {
        let all = self.whole(urls);
        let level = |l: &Line| l.text.starts_with('#').then(|| l.text.chars().take_while(|c| *c == '#').count());
        let start = all.iter().position(|l| level(l).is_some() && has_words(&l.text, words))?;
        let depth = level(&all[start]).unwrap_or(1);
        let end = all.iter().skip(start + 1).position(|l| level(l).is_some_and(|d| d <= depth)).map_or(all.len(), |n| start + 1 + n);
        Some(all.into_iter().skip(start).take(end - start).collect())
    }
}

/// Whether every word starts a word in `text` ("born" is in "born" and "borne", not "Sherborne").
fn has_words(text: &str, words: &[String]) -> bool {
    let t = text.to_lowercase();
    words.iter().all(|w| t.match_indices(w.as_str()).any(|(i, _)| !t[..i].chars().next_back().is_some_and(char::is_alphanumeric)))
}

fn words(query: &str) -> Vec<String> {
    query.to_lowercase().split_whitespace().map(str::to_string).collect()
}

/// How much of the page `look` shows.
#[derive(Default)]
pub struct Narrow {
    /// Say where each link goes.
    pub urls: bool,
    /// Only the lines with a control on them.
    pub controls: bool,
    /// The part of the page under the heading with these words, on screen or not.
    pub section: Option<String>,
}

const MORE_ABOVE: &str = "↑ more above";
const MORE_BELOW: &str = "↓ more below";

/// What every answer carries: where the page is, notes, and the text.
async fn answer(s: &Session, r: &Reading, text: String, controls: usize) -> Value {
    let notes: Vec<String> = std::mem::take(&mut *s.notes.lock().await);
    s.hide(json!({ "url": r.url, "title": r.title, "controls": controls, "bytes": text.len(), "text": text, "notes": notes, "more_above": r.more_above, "more_below": r.more_below })).await
}

/// The most lines, and controls, remembered as shown from one document.
const MAX_SEEN: usize = 3_000;

/// Records what the agent has now been shown. `screen`: these lines are the whole screen.
async fn remember(s: &Session, r: &Reading, lines: &[Line], screen: bool) {
    let mut shown = s.shown.lock().await;
    if shown.document != r.document {
        *shown = Shown { document: r.document.clone(), ..Default::default() };
    }
    shown.url.clone_from(&r.url);
    // An app that never loads a new document would otherwise keep every line it ever showed: past
    // the limit, start again from these lines. Something shown long ago may then be told again.
    if shown.seen.len() + lines.len() > MAX_SEEN || shown.controls.len() > MAX_SEEN {
        shown.seen.clear();
        shown.controls.clear();
    }
    for l in lines {
        let text = unfocus(&l.text);
        for (id, control) in controls(&text) {
            shown.controls.insert(id.to_string(), control.to_string());
        }
        shown.seen.insert(text);
    }
    if screen {
        shown.screen = lines.iter().map(|l| l.text.clone()).collect();
    }
}

fn join(lines: &[Line]) -> String {
    lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")
}

/// The screen with a line above and below saying whether there is more that way.
fn screen_text(r: &Reading, lines: &[Line]) -> String {
    let mut out = Vec::new();
    if r.more_above {
        out.push(MORE_ABOVE.to_string());
    }
    out.push(if lines.is_empty() { "(nothing on screen)".to_string() } else { join(lines) });
    if r.more_below {
        out.push(MORE_BELOW.to_string());
    }
    out.join("\n")
}

/// `look`, recorded in the session's trail (see browser/trail.rs).
pub async fn look(s: &Session, narrow: &Narrow) -> anyhow::Result<Value> {
    let r = look_raw(s, narrow).await;
    super::trail::read(s, "look", &r).await;
    r
}

/// The page as it is on screen, or the part of it `narrow` asks for.
async fn look_raw(s: &Session, narrow: &Narrow) -> anyhow::Result<Value> {
    page::accept_banners(s).await;
    let r = read(s).await?;
    let (lines, plain) = match &narrow.section {
        Some(q) => match r.section(&words(q), narrow.urls) {
            Some(lines) => (lines, r.section(&words(q), false).unwrap_or_default()),
            None => return Ok(answer(s, &r, format!("No heading on this page has the words \"{q}\"."), 0).await),
        },
        None => (r.screen(narrow.urls), r.screen(false)),
    };
    let lines: Vec<Line> = lines.into_iter().filter(|l| !narrow.controls || l.controls > 0).collect();
    remember(s, &r, &plain, narrow.section.is_none() && !narrow.controls).await;
    let controls = lines.iter().map(|l| l.controls).sum();
    let text = if narrow.section.is_some() { join(&lines) } else { screen_text(&r, &lines) };
    Ok(answer(s, &r, text, controls).await)
}

/// Scrolls by a share of the screen's height: the scrolling element under the middle of the screen if it
/// can still move that way (an app's main pane, a dialog), else the page. (A mouse-wheel event can wait
/// on the page's own handlers for as long as they like; this can't.)
const SCROLL: &str = r#"function(share) {
  const dy = innerHeight * share;
  for (let n = document.elementFromPoint(innerWidth / 2, innerHeight / 2); n; n = n.parentElement) {
    if (n === document.body || n === document.documentElement) break;
    const o = getComputedStyle(n).overflowY;
    if (n.scrollHeight > n.clientHeight + 4 && (o === 'auto' || o === 'scroll')) {
      const was = n.scrollTop;
      n.scrollBy({ top: dy, behavior: 'instant' });
      if (n.scrollTop !== was) return;
    }
  }
  scrollBy({ top: dy, behavior: 'instant' });
}"#;

/// Where the page is scrolled to: the window, and the scrolling element under the middle of the screen.
const POSITION: &str = r#"(() => {
  let t = 0;
  for (let n = document.elementFromPoint(innerWidth / 2, innerHeight / 2); n; n = n.parentElement) {
    const o = getComputedStyle(n).overflowY;
    if (n.scrollHeight > n.clientHeight + 4 && (o === 'auto' || o === 'scroll')) { t = n.scrollTop; break; }
  }
  return scrollX + ',' + scrollY + ',' + t;
})()"#;

async fn position(s: &Session) -> String {
    s.call("Runtime.evaluate", json!({ "expression": POSITION, "returnByValue": true })).await.ok().and_then(|r| r["result"]["value"].as_str().map(str::to_string)).unwrap_or_default()
}

/// `scroll`, recorded in the session's trail (see browser/trail.rs).
pub async fn scroll(s: &Session, down: bool) -> anyhow::Result<Value> {
    let r = scroll_raw(s, down).await;
    super::trail::read(s, "scroll", &r).await;
    r
}

/// Scrolls most of a screen down (or up), and answers with what came into view.
async fn scroll_raw(s: &Session, down: bool) -> anyhow::Result<Value> {
    page::accept_banners(s).await;
    let before = position(s).await;
    s.call("Runtime.evaluate", json!({ "expression": format!("({SCROLL})({})", if down { 0.85 } else { -0.85 }) })).await?;
    // Smooth scrolling takes a few frames: done when the position has held for a moment,
    // or has not moved at all for longer.
    let (mut last, mut still) = (before.clone(), 0);
    for _ in 0..60 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let now = position(s).await;
        if now == last {
            still += 1;
        } else {
            (last, still) = (now, 0);
        }
        if still >= if last == before { 8 } else { 3 } {
            break;
        }
    }
    let moved = last != before;
    if moved {
        page::settle(s).await;
    }
    let r = read(s).await?;
    let screen = r.screen(false);
    let fresh: Vec<&Line> = {
        let shown = s.shown.lock().await;
        let same = shown.document == r.document;
        screen.iter().filter(|l| !same || !shown.seen.contains(&l.text)).collect()
    };
    let text = if !moved {
        (if down { "Nothing more below." } else { "Nothing more above." }).to_string()
    } else {
        let mut out: Vec<String> = fresh.iter().map(|l| l.text.clone()).collect();
        if out.is_empty() {
            out.push("Nothing new came into view.".to_string());
        }
        if down && r.more_below {
            out.push(MORE_BELOW.to_string());
        }
        if !down && r.more_above {
            out.push(MORE_ABOVE.to_string());
        }
        out.join("\n")
    };
    let controls = fresh.iter().map(|l| l.controls).sum();
    remember(s, &r, &screen, true).await;
    Ok(answer(s, &r, text, controls).await)
}

/// The most lines `find` answers with.
const MAX_FOUND: usize = 15;

/// `find`, recorded in the session's trail (see browser/trail.rs).
pub async fn find(s: &Session, query: &str) -> anyhow::Result<Value> {
    let r = find_raw(s, query).await;
    super::trail::read(s, "find", &r).await;
    r
}

/// Lines anywhere on the page with all of the words in `query`, each with the line after it (a story's
/// links under its title, a price under a product), marked if they are above or below the screen.
async fn find_raw(s: &Session, query: &str) -> anyhow::Result<Value> {
    page::accept_banners(s).await;
    let r = read(s).await?;
    let want = words(query);
    let all = r.whole(false);
    let hits: Vec<usize> = (0..all.len()).filter(|&i| has_words(&all[i].text, &want)).collect();
    let mut shown: Vec<usize> = Vec::new();
    for &i in hits.iter().take(MAX_FOUND) {
        for j in [i, i + 1] {
            if j < all.len() && !shown.contains(&j) && (j == i || !hits.contains(&j)) {
                shown.push(j);
            }
        }
    }
    let place = |l: &Line| match (l.top, l.bottom) {
        (Some(t), _) if t >= r.height => "(below) ",
        (_, Some(b)) if b <= 0.0 => "(above) ",
        _ => "",
    };
    let mut out: Vec<String> = Vec::new();
    for (n, &i) in shown.iter().enumerate() {
        // A gap before a hit that doesn't follow on from the line before.
        if n > 0 && shown[n - 1] + 1 != i {
            out.push("…".to_string());
        }
        out.push(if hits.contains(&i) { format!("{}{}", place(&all[i]), all[i].text) } else { all[i].text.clone() });
    }
    if hits.is_empty() {
        out.push(format!("Nothing on this page has all of \"{query}\"."));
    } else if hits.len() > MAX_FOUND {
        out.push(format!("… and {} more lines; add words to narrow it down.", hits.len() - MAX_FOUND));
    }
    // Not remembered as seen: these are pieces, and scrolling to them shows them in place.
    let controls = shown.iter().map(|&i| all[i].controls).sum();
    Ok(answer(s, &r, out.join("\n"), controls).await)
}

/// The controls on a line, `[12 …]`, with their ids.
fn controls(line: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find('[') {
        let after = &rest[start + 1..];
        let digits = after.chars().take_while(char::is_ascii_digit).count();
        let Some(end) = after.find(']') else { break };
        if digits > 0 && (end == digits || after[digits..].starts_with(' ')) {
            out.push((&after[..digits], &rest[start..start + end + 2]));
        }
        rest = &after[end.min(after.len())..];
    }
    out
}

/// The line without where the focus is: focus moves with every click, and isn't a change worth telling.
fn unfocus(line: &str) -> String {
    line.replace(" (focused)", "").replace("focused, ", "")
}

/// The most lines a change is told in before the whole screen is the shorter answer.
const MAX_GONE: usize = 5;

/// The page after an action, told as what changed since the agent last saw it: the
/// whole screen if it is a new page or most of it changed, otherwise the lines that
/// are new and the ones that went. `new_page` and `url_changed` say which.
pub async fn changes(s: &Session) -> anyhow::Result<Value> {
    page::accept_banners(s).await;
    let r = read(s).await?;
    let screen = r.screen(false);
    let (same, url_changed, fresh, gone) = {
        let shown = s.shown.lock().await;
        let same = shown.document == r.document;
        let seen_all = shown.seen.iter().map(String::as_str).collect::<Vec<_>>().join("\n");
        // Known: shown before as it is now. A long line passes if its pieces were all shown (the screen
        // cuts long text, and a row cut by the screen's edge is part of one seen whole).
        let known = |text: &str, all: &str, set: Option<&HashSet<String>>| {
            set.is_some_and(|set| set.contains(text)) || text.chars().count() >= 20 && text.split('…').map(str::trim).filter(|p| p.chars().count() >= 8).all(|p| all.contains(p))
        };
        let fresh: Vec<String> = screen
            .iter()
            .filter(|l| {
                let t = unfocus(&l.text);
                // A control not shown before, or shown in another state, makes the line news.
                controls(&t).iter().any(|(id, c)| shown.controls.get(*id).is_none_or(|was| was != c)) || !known(&t, &seen_all, Some(&shown.seen))
            })
            .map(|l| l.text.clone())
            .collect();
        let whole = unfocus(&join(&r.whole(false)));
        let ids_now: HashSet<&str> = controls(&whole).into_iter().map(|(id, _)| id).collect();
        let elements = s.elements.lock().await;
        let renamed = |id: &str| id.parse().is_ok_and(|id| elements.renamed(id));
        // Gone: off the page, and not a control that is still there, under its id or a new one (its new line is news above).
        let gone: Vec<String> = shown
            .screen
            .iter()
            .filter(|t| {
                let t = unfocus(t);
                !known(&t, &whole, None) && !whole.contains(&t) && !controls(&t).iter().any(|(id, _)| ids_now.contains(id) || renamed(id))
            })
            .cloned()
            .collect();
        (same, shown.url != r.url, fresh, gone)
    };
    let whole_screen = !same || (fresh.len() >= 8 && fresh.len() * 2 >= screen.len());
    let (text, controls) = if whole_screen {
        (screen_text(&r, &screen), screen.iter().map(|l| l.controls).sum())
    } else if fresh.is_empty() && gone.is_empty() {
        ("No change on screen.".to_string(), 0)
    } else {
        let mut out = fresh.clone();
        out.extend(gone.iter().take(MAX_GONE).map(|t| format!("gone: {t}")));
        if gone.len() > MAX_GONE {
            out.push(format!("gone: {} more lines", gone.len() - MAX_GONE));
        }
        (out.join("\n"), fresh.iter().map(|t| controls(t).len()).sum())
    };
    remember(s, &r, &screen, true).await;
    let mut v = answer(s, &r, text, controls).await;
    v["new_page"] = json!(!same);
    v["url_changed"] = json!(url_changed);
    v["whole_screen"] = json!(whole_screen);
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64, w: f64) -> Option<Rect> {
        Some(Rect { x, y, w, h: 20.0 })
    }

    fn item(kind: Kind, text: &str, rect: Option<Rect>) -> Item {
        Item { kind, text: text.into(), rect, row: None, block: None, cell: None, pipes: false, para: false, strip: None, flow: None }
    }

    fn link(id: i64, name: &str, url: &str, rect: Option<Rect>) -> Item {
        item(Kind::Control { id, name: name.into(), url: Some(url.into()) }, &format!("[{id} {name}]"), rect)
    }

    fn texts(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|l| l.text.as_str()).collect()
    }

    #[test]
    fn a_heading_that_repeats_its_link_keeps_only_what_it_adds() {
        let mut items = vec![
            link(1, "Tuvalu votes on its future", "https://x.test/1", at(0.0, 0.0, 300.0)),
            item(Kind::Heading, "### Pacific Tuvalu votes on its future", at(0.0, 30.0, 300.0)),
            link(2, "Second story in the list", "https://x.test/2", at(0.0, 60.0, 300.0)),
            item(Kind::Heading, "### Second story in the list", at(0.0, 90.0, 300.0)),
            item(Kind::Heading, "## A section heading", at(0.0, 120.0, 300.0)),
        ];
        drop_echoes(&mut items);
        let texts: Vec<&str> = items.iter().map(|i| i.text.as_str()).collect();
        assert_eq!(texts, ["### Pacific", "[1 Tuvalu votes on its future]", "[2 Second story in the list]", "## A section heading"]);
    }

    #[test]
    fn a_row_is_one_line_and_rows_are_apart() {
        let row = |r: &str, mut i: Item| {
            i.row = Some(r.into());
            i
        };
        let items = [
            row("a", item(Kind::Text, "1.", at(0.0, 0.0, 10.0))),
            row("a", link(1, "First story", "https://x.test/1", at(20.0, 0.0, 100.0))),
            row("b", item(Kind::Text, "2.", at(0.0, 30.0, 10.0))),
            row("b", link(2, "Second story", "https://x.test/2", at(20.0, 30.0, 100.0))),
        ];
        assert_eq!(texts(&lines(&items, false, "https://x.test", None)), ["1. [1 First story]", "2. [2 Second story]"]);
    }

    #[test]
    fn paragraphs_never_share_a_line() {
        let para = |b: &str, mut i: Item| {
            (i.block, i.para, i.row) = (Some(b.into()), true, Some("article".into()));
            i
        };
        let items = [para("p1", item(Kind::Text, "One.", at(0.0, 0.0, 100.0))), para("p2", item(Kind::Text, "Two.", at(0.0, 30.0, 100.0)))];
        assert_eq!(texts(&lines(&items, false, "", None)), ["One.", "Two."]);
    }

    #[test]
    fn side_by_side_joins_only_inside_one_line_box() {
        let strip = at(0.0, 0.0, 300.0);
        let mut a = link(1, "Home", "https://x.test/", at(0.0, 0.0, 50.0));
        let mut b = link(2, "About", "https://x.test/about", at(60.0, 0.0, 50.0));
        (a.strip, b.strip) = (strip, strip);
        assert_eq!(texts(&lines(&[a.clone(), b.clone()], false, "", None)), ["[1 Home] [2 About]"]);
        // The same two side by side in different cards of a grid.
        (a.strip, b.strip) = (at(0.0, 0.0, 50.0), at(60.0, 0.0, 50.0));
        assert_eq!(texts(&lines(&[a, b], false, "", None)), ["[1 Home]", "[2 About]"]);
    }

    #[test]
    fn punctuation_links_join_their_neighbour_and_urls_are_short() {
        let block = |mut i: Item| {
            i.block = Some("b".into());
            i
        };
        let items = [
            block(link(1, "microsoft/playwright", "https://x.test/repo", at(0.0, 0.0, 100.0))),
            block(link(2, ")", "https://x.test/repo", at(100.0, 0.0, 5.0))),
            block(item(Kind::Text, ", and more", at(110.0, 0.0, 60.0))),
        ];
        assert_eq!(texts(&lines(&items, false, "https://x.test", None)), ["[1 microsoft/playwright])"].map(|l| l.to_string() + ", and more"));
        assert_eq!(texts(&lines(&items[..1], true, "https://x.test", None)), ["[1 microsoft/playwright → /repo]"]);
    }

    #[test]
    fn headed_tables_keep_cells_apart() {
        let cell = |c: &str, i: Item| Item { row: Some("r".into()), cell: Some(c.into()), pipes: true, ..i };
        let items = [cell("c1", item(Kind::Text, "Churn by plan", at(0.0, 0.0, 100.0))), cell("c2", item(Kind::Text, "4.2%", at(200.0, 0.0, 40.0)))];
        assert_eq!(texts(&lines(&items, false, "", None)), ["Churn by plan | 4.2%"]);
    }

    #[test]
    fn the_screen_cuts_long_text_and_find_does_not() {
        let long = "word ".repeat(100);
        let items = [item(Kind::Text, long.trim(), at(0.0, 0.0, 100.0))];
        assert!(lines(&items, false, "", Some(SCREEN_TEXT))[0].text.ends_with('…'));
        assert_eq!(lines(&items, false, "", None)[0].text, long.trim());
    }

    #[test]
    fn words_match_at_word_starts() {
        let w = words("born London");
        assert!(has_words("Born in London", &w));
        assert!(!has_words("Sherborne, London", &w));
        assert!(has_words("the town of borne, london", &w));
    }

    #[test]
    fn controls_are_read_back_from_lines() {
        let line = r#"46 points by [14 dalvrosa] [15 checkbox Keep (focused, checked)] [16] Backpack [citation needed] [17 searchbox Search = "a b"]"#;
        let ids: Vec<&str> = controls(line).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, ["14", "15", "16", "17"]);
        assert_eq!(controls(&unfocus(line))[1].1, "[15 checkbox Keep (checked)]");
        assert_eq!(unfocus("[3 textbox Name (focused) = \"x\"]"), "[3 textbox Name = \"x\"]");
    }
}
