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
    /// The accounts that can open the admin page, by email, lowercased.
    pub admin_emails: Vec<String>,
}

/// TRASED_ADMIN_EMAILS as a list: comma-separated, trimmed, lowercased.
pub fn admin_emails(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or_default().split(',').map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty()).collect()
}

pub struct GoogleConfig {
    pub client_id: String,
    pub client_secret: String,
}
