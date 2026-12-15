//! The reader on its own: an MCP server over stdio that drives a Chrome you
//! started, with the hosted service's tools and page text. No database, no
//! accounts. The reader benchmark (`bench/reader`) runs it.
//!
//!   trased-reader --browser http://127.0.0.1:9222

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use trased_api::browser::session::{self, OpenOptions, Parts, Session};
use trased_api::browser::{net, page};
use trased_api::server::mcp::tools;
use trased_cdp::Cdp;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()))
        .with_writer(std::io::stderr)
        .init();
    let browser = std::env::args().skip_while(|a| a != "--browser").nth(1).unwrap_or_else(|| "http://127.0.0.1:9222".into());
    let version: Value = reqwest::get(format!("{browser}/json/version")).await?.json().await?;
    let ws = version["webSocketDebuggerUrl"].as_str().ok_or_else(|| anyhow::anyhow!("no DevTools socket at {browser}"))?;
    let cdp = Cdp::connect(ws).await?;
    let mut sessions: HashMap<String, Arc<Session>> = HashMap::new();

    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();
    while let Some(line) = lines.next_line().await? {
        let Ok(req) = serde_json::from_str::<Value>(&line) else { continue };
        if req["id"].is_null() {
            continue; // a notification
        }
        let params = &req["params"];
        let result = match req["method"].as_str().unwrap_or_default() {
            "initialize" => json!({
                "protocolVersion": "2025-06-18",
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "trased", "title": "Trased", "version": env!("CARGO_PKG_VERSION") },
                "instructions": tools::INSTRUCTIONS,
            }),
            "tools/list" => json!({ "tools": tools::list(false).as_array().into_iter().flatten().filter(|t| !matches!(t["name"].as_str(), Some("login" | "handoff" | "handoff_wait"))).collect::<Vec<_>>() }),
            "tools/call" => call(&cdp, &mut sessions, params["name"].as_str().unwrap_or_default(), &params["arguments"]).await,
            _ => json!({}),
        };
        let mut out = serde_json::to_vec(&json!({ "jsonrpc": "2.0", "id": req["id"], "result": result }))?;
        out.push(b'\n');
        stdout.write_all(&out).await?;
        stdout.flush().await?;
    }
    Ok(())
}

async fn call(cdp: &Arc<Cdp>, sessions: &mut HashMap<String, Arc<Session>>, name: &str, args: &Value) -> Value {
    if name == "open" {
        let url = match net::check_url(args["url"].as_str().unwrap_or_default(), true).await {
            Ok(url) => url,
            Err(why) => return tools::failed(why),
        };
        let opened = async {
            let opts = OpenOptions::default();
            let now = std::time::Instant::now();
            let s = session::start(Parts {
                id: trased_api::db::generate_id(),
                key_id: "local".into(),
                owner: None,
                slot: 0,
                cdp: cdp.clone(),
                target: String::new(),
                target_id: String::new(),
                opened: now,
                last_used: now,
                accept_cookie_banners: true,
                viewport: opts.viewport,
                block_ads: opts.block_ads,
                profile: None,
                keeper: None,
                secrets: Vec::new(),
                storage: HashMap::new(),
                hosts: None,
            })
            .await?;
            let info = page::navigate(&s, url.as_str()).await?;
            anyhow::Ok((s, info))
        };
        return match opened.await {
            Ok((s, info)) => {
                sessions.insert(s.id.clone(), s.clone());
                tools::page_text(&s, info["status"].as_i64()).await
            }
            Err(e) => tools::browser_failed(e),
        };
    }
    let Some(s) = args["session_id"].as_str().and_then(|id| sessions.get(id)).cloned() else {
        return tools::failed("No such session. Open a new one.");
    };
    if name == "close" {
        sessions.remove(&s.id);
        let tabs: Vec<String> = s.tabs.lock().await.iter().map(|t| t.target_id.clone()).collect();
        for target_id in tabs {
            let _ = s.cdp.call("Target.closeTarget", json!({ "targetId": target_id }), None).await;
        }
        // New tabs are held until a session sets them up; with no session left, let any tab run.
        if sessions.is_empty() {
            let _ = cdp.call("Target.setAutoAttach", json!({ "autoAttach": false, "waitForDebuggerOnStart": false }), None).await;
        }
        return tools::text("Closed.");
    }
    let _turn = s.turn.lock().await;
    tools::act(&s, name, args, true).await
}
