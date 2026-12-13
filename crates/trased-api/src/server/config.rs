use sqlx::PgPool;

pub struct ServerConfig {
    pub port: u16,
    pub public_url: String,
    pub site_url: String,
    pub db: PgPool,
    pub resend_api_key: Option<String>,
    pub resend_from_email: String,
}
