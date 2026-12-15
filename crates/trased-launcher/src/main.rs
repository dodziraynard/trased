//! trased-launcher: starts a fresh browser container for each session and removes it when the
//! session ends, keeping a few ready so a session rarely waits for one.
//!
//! - `POST /acquire` hands out a ready browser, leased already: `{id, url, token, cdp_path}`.
//! - `POST /release {id}` removes a browser's container. Releasing twice is fine.
//! - `GET  /browsers/{id}` the address and token of a browser in use, for an API that restarted.
//! - `GET  /status` how many are idle, busy and starting, and the maximum.
//! - `GET  /health` open, for the container's own check.
//!
//! Only `trased-api` may call it, on the internal network, with `LAUNCHER_TOKEN` as a bearer.
//! It is the one service with Docker access, and that access goes through a socket proxy that
//! allows only what it needs (see docs/launcher.md).

mod docker;
mod pool;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::http::header::AUTHORIZATION;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use clap::Parser;
use serde_json::json;
use subtle::ConstantTimeEq;

use docker::{Address, Docker, Spec};
use pool::{AcquireError, Limits, Pool, valid_id};

#[derive(Parser)]
#[command(about = "Starts a browser container per Trased session")]
struct Cli {
    #[arg(long, env = "LAUNCHER_PORT", default_value_t = 7500)]
    port: u16,
    /// Callers send this as a bearer token. At least 32 characters.
    #[arg(long, env = "LAUNCHER_TOKEN", hide_env_values = true)]
    token: String,
    /// The browser image: a reference such as `trased-browser:abc123`, or a repository name alone
    /// for the newest image of that repository on this host.
    #[arg(long, env = "LAUNCHER_IMAGE")]
    image: String,
    /// The Docker network the browsers join: the one `trased-api` is on.
    #[arg(long, env = "LAUNCHER_NETWORK")]
    network: String,
    /// Ready, unused browsers to keep.
    #[arg(long, env = "LAUNCHER_MIN_IDLE", default_value_t = 2)]
    min_idle: usize,
    /// The most browser containers at once, in use or not. Empty for no cap.
    #[arg(long, env = "LAUNCHER_MAX", default_value = "")]
    max: String,
    #[arg(long, env = "LAUNCHER_MEMORY_MB", default_value_t = 2048)]
    memory_mb: i64,
    #[arg(long, env = "LAUNCHER_CPUS", default_value_t = 1.0)]
    cpus: f64,
    #[arg(long, env = "LAUNCHER_SHM_MB", default_value_t = 1024)]
    shm_mb: i64,
    #[arg(long, env = "LAUNCHER_PIDS_LIMIT", default_value_t = 2048)]
    pids_limit: i64,
    /// How long a new container gets to have its browser ready.
    #[arg(long, env = "LAUNCHER_START_TIMEOUT_SECONDS", default_value_t = 60)]
    start_timeout: u64,
    /// How long a browser nobody is connected to is kept before it is let go and its container removed.
    #[arg(long, env = "LAUNCHER_ORPHAN_SECONDS", default_value_t = 900)]
    orphan_seconds: u64,
    /// `host:port` pairs the browsers' guard lets through though they are private. Tests only.
    #[arg(long, env = "LAUNCHER_EGRESS_ALLOW", default_value = "")]
    egress_allow: String,
    /// How `trased-api` reaches a browser: `name` (Docker's DNS on the network) or `ip`.
    #[arg(long, env = "LAUNCHER_ADDRESS", default_value = "name")]
    address: String,
    /// Names this launcher's containers, so two launchers on one host leave each other's alone.
    #[arg(long, env = "LAUNCHER_POOL", default_value = "main")]
    pool: String,
    /// A seccomp profile to use instead of the one built in. The built-in one is the browser image's own.
    #[arg(long, env = "LAUNCHER_SECCOMP_FILE")]
    seccomp_file: Option<PathBuf>,
}

struct App {
    pool: Arc<Pool<Docker>>,
    token: String,
}

fn authorised(expected: &str, header: Option<&str>) -> bool {
    let given = header.and_then(|h| h.strip_prefix("Bearer ")).unwrap_or_default();
    !given.is_empty() && bool::from(given.as_bytes().ct_eq(expected.as_bytes()))
}

async fn guard(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    let header = request.headers().get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if authorised(&app.token, header) {
        next.run(request).await
    } else {
        (StatusCode::UNAUTHORIZED, Json(json!({ "error": "a token is required" }))).into_response()
    }
}

async fn acquire(State(app): State<Arc<App>>) -> Response {
    match app.pool.acquire().await {
        Ok(handed) => {
            tracing::info!(id = handed.id, "browser handed out");
            Json(handed).into_response()
        }
        Err(AcquireError::Busy) => (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "busy" }))).into_response(),
        Err(AcquireError::Failed(e)) => {
            tracing::error!(error = format!("{e:#}"), "no browser could be started");
            (StatusCode::BAD_GATEWAY, Json(json!({ "error": "a browser could not be started" }))).into_response()
        }
    }
}

#[derive(serde::Deserialize)]
struct ReleaseBody {
    id: String,
}

async fn release(State(app): State<Arc<App>>, Json(body): Json<ReleaseBody>) -> Response {
    if !valid_id(&body.id) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "no such browser" }))).into_response();
    }
    app.pool.release(&body.id).await;
    StatusCode::NO_CONTENT.into_response()
}

async fn browser(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    if !valid_id(&id) {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "no such browser" }))).into_response();
    }
    match app.pool.get(&id).await {
        Some(handed) => Json(handed).into_response(),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "no such browser" }))).into_response(),
    }
}

async fn status(State(app): State<Arc<App>>) -> Response {
    Json(app.pool.status().await).into_response()
}

async fn health() -> Response {
    Json(json!({ "ok": true })).into_response()
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "trased_launcher=info".into()))
        .with_writer(std::io::stderr)
        .init();
    let cli = Cli::parse();
    let token = cli.token.trim().to_string();
    anyhow::ensure!(token.len() >= 32, "LAUNCHER_TOKEN must be at least 32 characters");
    let max = match cli.max.trim() {
        "" => None,
        n => Some(n.parse::<usize>().map_err(|_| anyhow::anyhow!("LAUNCHER_MAX must be a number, or empty for no cap"))?),
    };
    anyhow::ensure!(max != Some(0), "LAUNCHER_MAX must be at least 1");
    let address = match cli.address.as_str() {
        "name" => Address::Name,
        "ip" => Address::Ip,
        other => anyhow::bail!("LAUNCHER_ADDRESS must be name or ip, not {other:?}"),
    };
    anyhow::ensure!(cli.pool.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !cli.pool.is_empty(), "LAUNCHER_POOL must be letters, digits and dashes");
    let seccomp = match &cli.seccomp_file {
        Some(path) => std::fs::read_to_string(path)?,
        None => docker::SECCOMP.to_string(),
    };
    serde_json::from_str::<serde_json::Value>(&seccomp).map_err(|e| anyhow::anyhow!("the seccomp profile is not JSON: {e}"))?;

    // DOCKER_HOST names the socket proxy, e.g. tcp://docker-proxy:2375.
    let client = bollard::Docker::connect_with_defaults()?;
    let version = client.version().await.map_err(|e| anyhow::anyhow!("Docker can't be reached: {e}"))?;
    tracing::info!(docker = version.version.unwrap_or_default(), "connected to Docker");

    let spec = Spec {
        pool: cli.pool.clone(),
        image: cli.image.clone(),
        network: cli.network.clone(),
        address,
        memory_mb: cli.memory_mb,
        cpus: cli.cpus,
        shm_mb: cli.shm_mb,
        pids_limit: cli.pids_limit,
        orphan_seconds: cli.orphan_seconds,
        egress_allow: Some(cli.egress_allow.trim().to_string()).filter(|a| !a.is_empty()),
        seccomp,
    };
    let backend = Docker::new(client, spec)?;
    let limits = Limits { min_idle: cli.min_idle, max, start_timeout: Duration::from_secs(cli.start_timeout) };
    let pool = Pool::new(backend, limits);
    pool.adopt().await?;
    pool.spawn(Duration::from_secs(5));
    tracing::info!(min_idle = cli.min_idle, max = ?max, pool = cli.pool, "launcher ready");

    let app = Arc::new(App { pool, token });
    let router = Router::new()
        .route("/acquire", post(acquire))
        .route("/release", post(release))
        .route("/browsers/{id}", get(browser))
        .route("/status", get(status))
        .route_layer(middleware::from_fn_with_state(app.clone(), guard))
        .route("/health", get(health))
        .with_state(app);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", cli.port)).await?;
    tracing::info!(port = cli.port, "launcher listening");
    // Stopping leaves every container as it is: busy browsers carry on, and the next run adopts them all.
    axum::serve(listener, router)
        .with_graceful_shutdown(async {
            let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM handler");
            tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
        })
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::authorised;

    #[test]
    fn the_token_is_required() {
        let t = "0123456789abcdef0123456789abcdef";
        assert!(authorised(t, Some(&format!("Bearer {t}"))));
        assert!(!authorised(t, None));
        assert!(!authorised(t, Some("Bearer ")));
        assert!(!authorised(t, Some("Bearer 0123456789abcdef0123456789abcdee")));
        assert!(!authorised(t, Some(t)), "the bearer scheme is required");
    }
}
