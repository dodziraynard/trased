use std::sync::Arc;

use sqlx::PgPool;

use crate::browser::Browser;

pub struct ServerConfig {
    pub port: u16,
    pub public_url: String,
    pub site_url: String,
    pub db: PgPool,
    pub resend_api_key: Option<String>,
    pub resend_from_email: String,
    pub browser: Arc<Browser>,
    /// Google sign-in, when its client is configured.
    pub google: Option<GoogleConfig>,
    /// Paid plans, when Stripe is configured.
    pub stripe: Option<super::billing::StripeConfig>,
}

pub struct GoogleConfig {
    pub client_id: String,
    pub client_secret: String,
}
