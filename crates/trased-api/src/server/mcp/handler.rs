//! The MCP JSON-RPC request handler.

use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header::ALLOW};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use super::protocol::{self, JsonRpcRequest, PROTOCOL_VERSION, SESSION_HEADER};
use super::{apps, oauth, tools};
use crate::db;
use crate::server::state::AppState;

/// `POST /mcp`
pub async fn handle(State(state): State<Arc<AppState>>, headers: HeaderMap, Json(req): Json<JsonRpcRequest>) -> Response {
    // The tool list is public (it is in the docs), so directories that check a server without
    // signing in can read it. Everything else, connecting included, needs a key.
    // A client that renders views in the conversation said so when it connected, and its session id remembers.
    let ui = apps::negotiated(&headers);
    if is_public(&req.method) {
        return protocol::ok(&req.id, json!({ "tools": tools::list(ui) }));
    }
    let key_id = match oauth::api_key(&state, &headers).await {
        Ok(id) => id,
        Err(res) => return res,
    };

    match req.method.as_str() {
        "initialize" => {
            let ui = apps::offered(&req.params);
            tracing::info!(client = req.params["clientInfo"]["name"].as_str().unwrap_or("?"), views = ui, "mcp initialize");
            let mut capabilities = json!({ "tools": {}, "resources": {} });
            if ui {
                capabilities["extensions"] = json!({ apps::EXTENSION: {} });
            }
            let mut res = protocol::ok(
                &req.id,
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": capabilities,
                    "serverInfo": { "name": "trased", "title": "Trased", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": tools::instructions(ui),
                }),
            );
            if let Ok(id) = HeaderValue::from_str(&apps::session_id(db::generate_id(), ui)) {
                res.headers_mut().insert(SESSION_HEADER, id);
            }
            res
        }
        "ping" => protocol::ok(&req.id, json!({})),
        m if m.starts_with("notifications/") => StatusCode::ACCEPTED.into_response(),
        "tools/list" => protocol::ok(&req.id, json!({ "tools": tools::list(ui) })),
        "tools/call" => {
            let name = req.params["name"].as_str().unwrap_or_default();
            tracing::info!(tool = name, "mcp tools/call");
            match tools::call(&state, &key_id, name, &req.params["arguments"], ui).await {
                Some(result) => protocol::ok(&req.id, result),
                None => protocol::error(&req.id, -32602, &format!("unknown tool: {name}")),
            }
        }
        "resources/list" => protocol::ok(&req.id, json!({ "resources": apps::list() })),
        "resources/templates/list" => protocol::ok(&req.id, json!({ "resourceTemplates": [] })),
        "resources/read" => {
            let uri = req.params["uri"].as_str().unwrap_or_default();
            match apps::read(&state, uri) {
                Some(result) => protocol::ok(&req.id, result),
                None => protocol::error(&req.id, -32002, &format!("resource not found: {uri}")),
            }
        }
        "prompts/list" => protocol::ok(&req.id, json!({ "prompts": [] })),
        other => protocol::error(&req.id, -32601, &format!("method not found: {other}")),
    }
}

/// Whether a method is answered without credentials.
fn is_public(method: &str) -> bool {
    method == "tools/list"
}

/// `GET /mcp`: this server answers each request directly and has no stream to offer.
pub async fn not_a_stream() -> Response {
    (StatusCode::METHOD_NOT_ALLOWED, [(ALLOW, "POST")]).into_response()
}

#[cfg(test)]
mod tests {
    use super::is_public;

    #[test]
    fn only_the_tool_list_is_answered_without_a_key() {
        assert!(is_public("tools/list"));
        for method in ["initialize", "tools/call", "ping", "resources/list", "resources/read", "prompts/list", "notifications/initialized", "tools/list/x", ""] {
            assert!(!is_public(method), "{method} needs a key");
        }
    }
}
