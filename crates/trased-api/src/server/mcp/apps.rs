//! MCP Apps: the piece of interface a chat app can show inside the conversation.
//!
//! Trased has one: the hand-off view, the agent's browser in the person's hands
//! without leaving the chat. It is declared as a `ui://` resource, linked from the
//! `handoff` tool, and only used by clients that said they render such views.

use axum::http::HeaderMap;
use serde_json::{Value, json};

use super::protocol::SESSION_HEADER;
use crate::server::state::AppState;

/// The extension's name in `capabilities.extensions`.
pub const EXTENSION: &str = "io.modelcontextprotocol/ui";
/// The only kind of view the extension defines so far.
pub const MIME: &str = "text/html;profile=mcp-app";
/// The hand-off view.
pub const HANDOFF_VIEW: &str = "ui://trased/handoff.html";

/// The view itself: one HTML document with its script and styles inside it, built from the
/// same source as the page at /handoff/ (see trased-web/view). It is kept in the repository
/// because this crate's image is built without Node.
const HANDOFF_HTML: &str = include_str!("../../../assets/handoff-view.html");

/// Marks a session whose client said it renders views. The server keeps no session state, so the id carries it.
const SESSION_MARK: &str = ".ui";

/// Whether the client's `initialize` says it renders views of this kind.
pub fn offered(params: &Value) -> bool {
    params["capabilities"]["extensions"][EXTENSION]["mimeTypes"].as_array().is_some_and(|kinds| kinds.iter().any(|k| k == MIME))
}

/// The session id to hand a client, marked when it renders views.
pub fn session_id(id: String, ui: bool) -> String {
    if ui { format!("{id}{SESSION_MARK}") } else { id }
}

/// Whether this request comes from a session that renders views.
pub fn negotiated(headers: &HeaderMap) -> bool {
    headers.get(SESSION_HEADER).and_then(|v| v.to_str().ok()).is_some_and(|id| id.ends_with(SESSION_MARK))
}

/// What a tool carries to say "show this view with my result". Both spellings: the nested one is current, the flat one is what older hosts read.
pub fn tool_meta(app_only: bool) -> Value {
    let mut ui = json!({ "resourceUri": HANDOFF_VIEW });
    if app_only {
        ui["visibility"] = json!(["app"]);
    }
    json!({ "ui": ui, "ui/resourceUri": HANDOFF_VIEW })
}

/// `resources/list`
pub fn list() -> Value {
    json!([{
        "uri": HANDOFF_VIEW,
        "name": "handoff_view",
        "title": "Hand-off view",
        "description": "The agent's browser, shown to its person inside the conversation for a step only they can do.",
        "mimeType": MIME,
    }])
}

/// The origins the view talks to: this API, for the live picture and what the person types.
fn connect_domains(public_url: &str) -> Vec<String> {
    let base = public_url.trim_end_matches('/');
    let socket = match base.strip_prefix("https://") {
        Some(rest) => format!("wss://{rest}"),
        None => base.replacen("http://", "ws://", 1),
    };
    vec![base.to_string(), socket]
}

/// `resources/read`
pub fn read(state: &AppState, uri: &str) -> Option<Value> {
    (uri == HANDOFF_VIEW).then(|| {
        json!({ "contents": [{
            "uri": HANDOFF_VIEW,
            "mimeType": MIME,
            "text": HANDOFF_HTML,
            "_meta": { "ui": {
                // Nothing is loaded from anywhere: the document is whole. It connects to this API and nowhere else.
                "csp": { "connectDomains": connect_domains(&state.config.public_url) },
                "prefersBorder": true,
            } },
        }] })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_must_name_the_kind_of_view_it_renders() {
        assert!(offered(&json!({ "capabilities": { "extensions": { EXTENSION: { "mimeTypes": [MIME] } } } })));
        assert!(!offered(&json!({ "capabilities": { "extensions": { EXTENSION: { "mimeTypes": ["text/html"] } } } })));
        assert!(!offered(&json!({ "capabilities": { "extensions": { EXTENSION: {} } } })));
        assert!(!offered(&json!({ "capabilities": {} })));
    }

    #[test]
    fn the_session_id_carries_the_answer() {
        let mut headers = HeaderMap::new();
        assert!(!negotiated(&headers));
        headers.insert(SESSION_HEADER, session_id("abc".into(), false).parse().unwrap());
        assert!(!negotiated(&headers));
        headers.insert(SESSION_HEADER, session_id("abc".into(), true).parse().unwrap());
        assert!(negotiated(&headers));
    }

    #[test]
    fn the_view_may_reach_this_api_and_its_socket() {
        assert_eq!(connect_domains("https://api.trased.dev/"), ["https://api.trased.dev", "wss://api.trased.dev"]);
        assert_eq!(connect_domains("http://127.0.0.1:2030"), ["http://127.0.0.1:2030", "ws://127.0.0.1:2030"]);
    }

    #[test]
    fn the_view_is_one_whole_document() {
        assert!(HANDOFF_HTML.trim_start().to_ascii_lowercase().starts_with("<!doctype html"));
        // Nothing may be fetched: a script or style sheet with an address would be blocked by the host.
        for needle in ["<script src=", "<link rel=\"stylesheet\"", "<link rel=\"modulepreload\""] {
            assert!(!HANDOFF_HTML.contains(needle), "the view loads something with {needle}");
        }
    }
}
