mod args;

use std::io;

use clap::Parser;

use trased_api::db;
use trased_api::server::{self, ServerConfig};

use args::Cli;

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

    let resend_api_key = cli.outbound_email_key();
    if resend_api_key.is_none() {
        tracing::warn!("RESEND_API_KEY is not set: waitlist signups are stored without a confirmation email");
    }

    server::serve(ServerConfig {
        port: cli.port,
        public_url: cli.public_url,
        site_url: cli.site_url,
        db,
        resend_api_key,
        resend_from_email: cli.resend_from_email,
    })
    .await
}
