use clap::Parser;

#[derive(Parser, Debug)]
#[command(name = "trased-api", about = "Trased: cloud browsers for AI agents")]
pub struct Cli {
    /// Port for the HTTP server
    #[arg(long, default_value = "2030", env = "TRASED_PORT")]
    pub port: u16,

    /// Public base URL of this server
    #[arg(long, default_value = "http://localhost:2030", env = "TRASED_PUBLIC_URL")]
    pub public_url: String,

    /// Public URL of the site, linked from emails
    #[arg(long, default_value = "https://trased.dev", env = "TRASED_SITE_URL")]
    pub site_url: String,

    /// Resend API key (for transactional email). Without it, signups are stored and no email goes out.
    #[arg(long, env = "RESEND_API_KEY")]
    pub resend_api_key: Option<String>,

    /// "From" address for transactional email (must be a verified Resend sender)
    #[arg(long, env = "RESEND_FROM_EMAIL", default_value = "Trased <hello@trased.dev>")]
    pub resend_from_email: String,
}

impl Cli {
    /// The Resend key, if one is set and not blank.
    pub fn outbound_email_key(&self) -> Option<String> {
        self.resend_api_key.clone().filter(|k| !k.trim().is_empty())
    }
}
