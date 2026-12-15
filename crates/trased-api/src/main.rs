mod args;

use std::io;
use std::sync::Arc;
use std::time::Duration;

use clap::Parser;

use trased_api::browser::{Browser, Pool, Sessions};
use trased_api::db;
use trased_api::server::billing::StripeConfig;
use trased_api::server::config::GoogleConfig;
use trased_api::server::{self, ServerConfig};

use args::{Cli, Command, KeyAction};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    let cli = Cli::parse();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "trased_api=debug,tower_http=info".into()),
        )
        .with_writer(io::stderr)
        .init();

    let db_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let db = db::open(&db_url).await?;
    tracing::info!("Connected to database");

    if let Some(Command::Keys { action }) = &cli.command {
        match action {
            KeyAction::Create { name } => {
                let (id, key) = db::api_keys::create(&db, name).await?;
                println!("id:  {id}\nkey: {key}\n\nStore the key now. It is not shown again.");
            }
            KeyAction::List => {
                for (id, name, revoked) in db::api_keys::list(&db).await? {
                    println!("{id}  {}  {name}", if revoked { "revoked" } else { "active " });
                }
            }
            KeyAction::Revoke { id } => {
                println!("{}", if db::api_keys::revoke(&db, id).await? { "revoked" } else { "no active key with that id" });
            }
        }
        return Ok(());
    }

    let resend_api_key = cli.outbound_email_key();
    if resend_api_key.is_none() {
        tracing::warn!("RESEND_API_KEY is not set: waitlist signups are stored without a confirmation email");
    }

    let launcher = cli.launcher_url.clone().filter(|u| !u.trim().is_empty());
    let pool = match &launcher {
        Some(url) => {
            tracing::info!(launcher = url.as_str(), "each session gets a browser container of its own from the launcher");
            Pool::launcher(url, cli.launcher_token.as_deref().unwrap_or_default())?
        }
        None => Pool::parse(&cli.browser_slots, cli.browserd_token.clone())?,
    };
    if !pool.is_empty() && !pool.tokened() {
        tracing::warn!("TRASED_BROWSERD_TOKEN is not set: browser containers are called without a token");
    }
    if pool.is_empty() {
        tracing::warn!("TRASED_BROWSER_SLOTS is empty: sessions can't be opened");
    }
    // A key that is set but wrong stops the server: storing profiles unsealed by mistake is worse.
    let vault = trased_api::vault::Vault::from_env(cli.vault_key.as_deref())?.map(Arc::new);
    match &vault {
        Some(vault) => {
            let sealed = db::profiles::seal_all(&db, vault).await?;
            tracing::info!(sealed, "saved profiles are encrypted at rest");
            let moved = db::logins::move_old(&db, vault).await?;
            if moved > 0 {
                tracing::info!(moved, "logins moved from profiles to their accounts");
            }
        }
        None => tracing::warn!("TRASED_VAULT_KEY is not set: saved profiles are stored unencrypted"),
    }
    let allow_private = cli.allow_private.eq_ignore_ascii_case("on");
    if allow_private {
        tracing::warn!("TRASED_ALLOW_PRIVATE is on: sessions may open private and loopback addresses");
    }
    let browser = Arc::new(Browser {
        pool,
        sessions: Sessions::default(),
        allow_private,
        accept_cookie_banners: !cli.cookie_banners.eq_ignore_ascii_case("leave"),
        idle: Duration::from_secs(cli.idle_seconds),
        max_age: Duration::from_secs(cli.session_minutes * 60),
        vault: vault.clone(),
    });

    let set = |v: &Option<String>| v.clone().filter(|v| !v.trim().is_empty());
    let google = match (set(&cli.google_client_id), set(&cli.google_client_secret)) {
        (Some(client_id), Some(client_secret)) => Some(GoogleConfig { client_id, client_secret }),
        _ => None,
    };
    let stripe = set(&cli.stripe_secret_key).map(|secret_key| StripeConfig {
        secret_key,
        webhook_secret: set(&cli.stripe_webhook_secret),
        price_starter: set(&cli.stripe_price_starter),
        price_pro: set(&cli.stripe_price_pro),
    });
    tracing::info!(google = google.is_some(), stripe = stripe.is_some(), "sign-in and billing");

    server::serve(ServerConfig {
        port: cli.port,
        public_url: cli.public_url,
        site_url: cli.site_url,
        db,
        resend_api_key,
        resend_from_email: cli.resend_from_email,
        browser,
        google,
        stripe,
        admin_emails: server::config::admin_emails(cli.admin_emails.as_deref()),
    })
    .await
}
