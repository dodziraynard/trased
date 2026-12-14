//! A snapshot is the page itself, as raw as the browser has it: the DOM with
//! computed styles and paint order, the accessibility tree, and a screenshot,
//! for the page and for every frame embedded in it.
//! Interpreting it is the caller's job. Secrets typed into the page are removed
//! before it leaves.

use serde_json::{Value, json};

use super::{Session, page};

/// The computed styles captured for every node.
const STYLES: &[&str] = &[
    "display", "visibility", "opacity", "position", "z-index", "overflow-x", "overflow-y", "color", "background-color",
    "background-image", "font-family", "font-size", "font-weight", "font-style", "line-height", "letter-spacing", "text-align",
    "text-transform", "text-decoration-line", "white-space", "border-top-width", "border-right-width", "border-bottom-width",
    "border-left-width", "border-top-color", "border-right-color", "border-bottom-color", "border-left-color",
    "border-top-style", "border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius",
    "border-bottom-left-radius", "box-shadow", "transform", "object-fit", "fill", "stroke", "stroke-width",
];

const SECRET_AUTOCOMPLETE: &[&str] = &["current-password", "new-password", "one-time-code"];

/// Whether an attribute marks its element as a field for a secret.
pub fn is_secret_attr(name: &str, value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    (name.eq_ignore_ascii_case("type") && value == "password")
        || (name.eq_ignore_ascii_case("autocomplete") && value.split_whitespace().any(|t| SECRET_AUTOCOMPLETE.contains(&t)))
}

/// Blanks every string in `tree` that is one of `secrets`.
fn blank(tree: &mut Value, secrets: &std::collections::HashSet<String>) {
    match tree {
        Value::String(text) if secrets.contains(text.as_str()) => text.clear(),
        Value::Array(items) => items.iter_mut().for_each(|v| blank(v, secrets)),
        Value::Object(map) => map.values_mut().for_each(|v| blank(v, secrets)),
        _ => {}
    }
}

/// Blanks what was typed into password and one-time-code fields, in the DOM
/// and in the accessibility tree. Returns how many fields were scrubbed.
///
/// A snapshot stores every string once and refers to it by index, so a secret
/// is removed by blanking its entry: every reference to it goes at once,
/// wherever the browser put it. Other text on the page identical to a secret
/// is blanked with it, which is the safe side to err on.
pub fn scrub(dom: &mut Value, ax: &mut Value) -> usize {
    let Some(strings) = dom["strings"].as_array().cloned() else { return 0 };
    let text = |i: i64| -> &str { usize::try_from(i).ok().and_then(|i| strings.get(i)).and_then(Value::as_str).unwrap_or("") };

    let mut secret_strings: Vec<usize> = Vec::new();
    let mut fields = 0;
    for doc in dom["documents"].as_array().into_iter().flatten() {
        let nodes = &doc["nodes"];
        let attributes = nodes["attributes"].as_array().cloned().unwrap_or_default();
        let is_secret = |node: usize| -> bool {
            let pairs: Vec<i64> = attributes.get(node).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
            pairs.chunks(2).any(|p| is_secret_attr(text(p[0]), text(*p.get(1).unwrap_or(&-1))))
        };
        // Both what was typed (inputValue) and any value="" attribute the page set itself.
        for key in ["inputValue", "textValue"] {
            let idx = nodes[key]["index"].as_array().cloned().unwrap_or_default();
            let val = nodes[key]["value"].as_array().cloned().unwrap_or_default();
            for (node, value) in idx.iter().zip(val.iter()) {
                let (Some(node), Some(value)) = (node.as_u64(), value.as_i64()) else { continue };
                if is_secret(node as usize) {
                    fields += 1;
                    if let Ok(v) = usize::try_from(value) {
                        secret_strings.push(v);
                    }
                }
            }
        }
        for (node, pairs) in attributes.iter().enumerate() {
            if !is_secret(node) {
                continue;
            }
            let pairs: Vec<i64> = pairs.as_array().map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
            for p in pairs.chunks(2) {
                if text(p[0]).eq_ignore_ascii_case("value")
                    && let Some(v) = p.get(1).and_then(|v| usize::try_from(*v).ok())
                {
                    secret_strings.push(v);
                }
            }
        }
    }

    // The accessibility tree repeats a field's value as plain strings (a
    // password as bullets, a one-time code in clear), so the same values go there too.
    let secrets: std::collections::HashSet<String> = secret_strings.iter().filter_map(|i| strings.get(*i)).filter_map(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string).collect();
    blank(ax, &secrets);
    if let Some(table) = dom["strings"].as_array_mut() {
        for i in secret_strings {
            if let Some(entry) = table.get_mut(i) {
                *entry = Value::String(String::new());
            }
        }
    }
    fields
}

pub async fn capture(s: &Session) -> anyhow::Result<Value> {
    let page = page::info(s).await?;
    let (width, height) = (page["viewport"]["width"].as_f64().unwrap_or(1280.0), page["viewport"]["height"].as_f64().unwrap_or(800.0));
    let frames = page::frames(s, width, height).await;
    let capture = json!({ "computedStyles": STYLES, "includePaintOrder": true, "includeDOMRects": true });

    // The page's process: one DOM capture covers it and its same-site frames;
    // their accessibility trees are asked for frame by frame.
    let mut dom = s.call("DOMSnapshot.captureSnapshot", capture.clone()).await?;
    let mut same_site = Vec::new();
    for id in &frames.same_site {
        if let Ok(ax) = s.call("Accessibility.getFullAXTree", json!({ "frameId": id })).await {
            same_site.push(json!({ "frame_id": id, "ax": ax["nodes"] }));
        }
    }
    let mut ax = json!({ "page": s.call("Accessibility.getFullAXTree", json!({})).await?["nodes"], "frames": same_site });
    let mut scrubbed = scrub(&mut dom, &mut ax);

    // Frames from other sites: each is its own process, captured and scrubbed on its own.
    let mut elsewhere = Vec::new();
    for placed in &frames.elsewhere {
        let frame = Some(placed.frame.session.as_str());
        let Ok(mut dom) = s.call_in(frame, "DOMSnapshot.captureSnapshot", capture.clone()).await else { continue };
        let mut ax = s.call_in(frame, "Accessibility.getFullAXTree", json!({})).await.map(|v| v["nodes"].clone()).unwrap_or(Value::Null);
        scrubbed += scrub(&mut dom, &mut ax);
        elsewhere.push(json!({ "frame_id": placed.frame.frame_id, "title": placed.frame.title, "x": placed.x, "y": placed.y, "dom": dom, "ax": ax }));
    }

    let shot = page::capture_png(s, json!({ "format": "png" })).await?;
    // A password typed for the caller is hidden wherever the page holds it, whatever kind of field it is in now.
    Ok(s.hide(json!({
        "url": page["url"],
        "title": page["title"],
        "viewport": page["viewport"],
        "computed_styles": STYLES,
        "scrubbed_fields": scrubbed,
        "dom": dom,
        "ax": ax["page"],
        // Same-site frames: their DOM is a document inside `dom`; here are their accessibility trees.
        "same_site_frames": ax["frames"],
        // Frames from other sites, each placed at (x, y) in the viewport.
        "frames": elsewhere,
        "screenshot": { "format": "png", "data": shot["data"] }
    }))
    .await)
}

#[cfg(test)]
mod tests {
    use super::scrub;
    use serde_json::json;

    #[test]
    fn blanks_typed_passwords_and_codes() {
        // strings: 0 "type", 1 "password", 2 "hunter2", 3 "text", 4 "dana", 5 "autocomplete", 6 "one-time-code", 7 "123456", 8 "value", 9 "preset"
        let mut dom = json!({
            "strings": ["type", "password", "hunter2", "text", "dana", "autocomplete", "one-time-code", "123456", "value", "preset"],
            "documents": [{ "nodes": {
                "attributes": [[0, 1, 8, 9], [0, 3], [5, 6]],
                "inputValue": { "index": [0, 1, 2], "value": [2, 4, 7] }
            }}]
        });
        let mut ax = json!({ "nodes": [{ "role": { "value": "textbox" }, "value": { "value": "123456" } }, { "name": { "value": "dana" } }] });
        assert_eq!(scrub(&mut dom, &mut ax), 2);
        assert_eq!(ax["nodes"][0]["value"]["value"], "", "one-time code in the accessibility tree");
        assert_eq!(ax["nodes"][1]["name"]["value"], "dana");
        let s = dom["strings"].as_array().unwrap();
        assert_eq!(s[2], "", "typed password");
        assert_eq!(s[7], "", "one-time code");
        assert_eq!(s[9], "", "value attribute on a password field");
        assert_eq!(s[4], "dana", "ordinary fields are untouched");
    }

    #[test]
    fn leaves_pages_without_secrets_alone() {
        let mut dom = json!({ "strings": ["type", "text", "hello"], "documents": [{ "nodes": { "attributes": [[0, 1]], "inputValue": { "index": [0], "value": [2] } } }] });
        let before = dom.clone();
        assert_eq!(scrub(&mut dom, &mut json!({})), 0);
        assert_eq!(dom, before);
    }
}
