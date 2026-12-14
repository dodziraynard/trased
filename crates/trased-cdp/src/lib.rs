//! A thin Chrome DevTools Protocol client: one WebSocket, calls matched to their
//! replies by id, and every event fanned out to subscribers. It knows nothing
//! about what the methods mean.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

/// How long a single call may take before it is given up on.
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Snapshots of large pages run to tens of megabytes; the default 64 MB cap is kept for safety.
pub fn ws_config() -> WebSocketConfig {
    WebSocketConfig::default().max_message_size(Some(256 << 20)).max_frame_size(Some(256 << 20))
}

#[derive(Debug, Clone)]
pub struct Event {
    pub method: String,
    pub params: Value,
    /// The target session the event belongs to, when attached in flat mode.
    pub session_id: Option<String>,
}

type Pending = Arc<std::sync::Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

fn lock(pending: &Pending) -> std::sync::MutexGuard<'_, HashMap<u64, oneshot::Sender<Result<Value, String>>>> {
    pending.lock().unwrap_or_else(|e| e.into_inner())
}

/// A call whose reply is awaited. However the wait ends (a reply, a timeout, or the caller
/// giving up and dropping it), the call's entry goes with it.
struct Waiting<'a> {
    pending: &'a Pending,
    id: u64,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        lock(self.pending).remove(&self.id);
    }
}

pub struct Cdp {
    next_id: AtomicU64,
    out: mpsc::UnboundedSender<Message>,
    pending: Pending,
    events: broadcast::Sender<Event>,
}

impl Cdp {
    pub async fn connect(url: &str) -> anyhow::Result<Arc<Cdp>> {
        Self::connect_with(url, None).await
    }

    /// Connects, sending `bearer` as the Authorization header when the endpoint asks for a token.
    pub async fn connect_with(url: &str, bearer: Option<&str>) -> anyhow::Result<Arc<Cdp>> {
        let mut request = url.into_client_request()?;
        if let Some(token) = bearer {
            request.headers_mut().insert("authorization", format!("Bearer {token}").parse()?);
        }
        let (ws, _) = tokio_tungstenite::connect_async_with_config(request, Some(ws_config()), false).await?;
        let (mut sink, mut stream) = ws.split();
        let (out, mut out_rx) = mpsc::unbounded_channel::<Message>();
        let pending: Pending = Arc::new(std::sync::Mutex::new(HashMap::new()));
        let (events, _) = broadcast::channel(1024);

        tokio::spawn(async move {
            while let Some(msg) = out_rx.recv().await {
                if sink.send(msg).await.is_err() {
                    break;
                }
            }
            let _ = sink.close().await;
        });

        let reader_pending = pending.clone();
        let reader_events = events.clone();
        tokio::spawn(async move {
            while let Some(Ok(msg)) = stream.next().await {
                let Message::Text(text) = msg else { continue };
                let Ok(mut v) = serde_json::from_str::<Value>(text.as_str()) else { continue };
                if let Some(id) = v.get("id").and_then(Value::as_u64) {
                    let Some(reply) = lock(&reader_pending).remove(&id) else { continue };
                    let result = match v.get("error") {
                        Some(e) => Err(e.get("message").and_then(Value::as_str).unwrap_or("CDP error").to_string()),
                        None => Ok(v.get_mut("result").map(Value::take).unwrap_or(Value::Null)),
                    };
                    let _ = reply.send(result);
                } else if let Some(method) = v.get("method").and_then(Value::as_str) {
                    let _ = reader_events.send(Event {
                        method: method.to_string(),
                        session_id: v.get("sessionId").and_then(Value::as_str).map(str::to_string),
                        params: v.get_mut("params").map(Value::take).unwrap_or(Value::Null),
                    });
                }
            }
            // The browser went away: nobody waiting will ever get a reply.
            for (_, reply) in lock(&reader_pending).drain() {
                let _ = reply.send(Err("browser connection closed".into()));
            }
        });

        Ok(Arc::new(Cdp { next_id: AtomicU64::new(1), out, pending, events }))
    }

    /// Calls `method`. `session` is the flat-mode session id of a target; `None` talks to the browser itself.
    pub async fn call(&self, method: &str, params: Value, session: Option<&str>) -> anyhow::Result<Value> {
        self.send(method, params, session).await?.await
    }

    /// Sends a call and returns its reply to wait for later, so several go out in order without
    /// each waiting on the last: a target held at start answers some only once it runs.
    pub async fn send(&self, method: &str, params: Value, session: Option<&str>) -> anyhow::Result<impl Future<Output = anyhow::Result<Value>> + use<'_>> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut msg = json!({ "id": id, "method": method, "params": params });
        if let Some(s) = session {
            msg["sessionId"] = Value::String(s.to_string());
        }
        let (tx, rx) = oneshot::channel();
        lock(&self.pending).insert(id, tx);
        let waiting = Waiting { pending: &self.pending, id };
        if self.out.send(Message::Text(msg.to_string().into())).is_err() {
            anyhow::bail!("{method}: browser connection closed");
        }
        let method = method.to_string();
        Ok(async move {
            let _waiting = waiting;
            match tokio::time::timeout(CALL_TIMEOUT, rx).await {
                Ok(Ok(Ok(value))) => Ok(value),
                Ok(Ok(Err(e))) => anyhow::bail!("{method}: {e}"),
                Ok(Err(_)) => anyhow::bail!("{method}: browser connection closed"),
                Err(_) => anyhow::bail!("{method}: no reply in {}s", CALL_TIMEOUT.as_secs()),
            }
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// Whether the socket's writer is still alive.
    pub fn is_open(&self) -> bool {
        !self.out.is_closed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// However a wait for a reply ends, nothing is left waiting behind it.
    #[tokio::test]
    async fn a_call_given_up_on_leaves_nothing_behind() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        // A browser that takes calls and never answers.
        tokio::spawn(async move {
            let (tcp, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
            while ws.next().await.is_some() {}
        });
        let cdp = Cdp::connect(&format!("ws://{addr}")).await.unwrap();
        let reply = cdp.send("Page.enable", json!({}), None).await.unwrap();
        assert_eq!(lock(&cdp.pending).len(), 1);
        drop(reply);
        assert!(lock(&cdp.pending).is_empty());
        let _ = tokio::time::timeout(Duration::from_millis(50), cdp.call("Page.enable", json!({}), None)).await;
        assert!(lock(&cdp.pending).is_empty());
    }
}
