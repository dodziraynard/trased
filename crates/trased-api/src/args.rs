use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "trased-api", about = "Trased: cloud browsers for AI agents")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,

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
    #[arg(long, env = "RESEND_FROM_EMAIL", default_value = "Trased <founders@trased.dev>")]
    pub resend_from_email: String,

    /// The browser pool: comma-separated `mode:url` of each trased-browser container's browserd,
    /// e.g. `headless:http://browser-1:7400,headless:http://browser-2:7400`. Empty means no browsers.
    #[arg(long, env = "TRASED_BROWSER_SLOTS", default_value = "")]
    pub browser_slots: String,

    /// A session is closed at this age, whatever it is doing
    #[arg(long, env = "TRASED_SESSION_MINUTES", default_value = "20")]
    pub session_minutes: u64,

    /// A session nobody has called for this long is closed
    #[arg(long, env = "TRASED_IDLE_SECONDS", default_value = "300")]
    pub idle_seconds: u64,

    /// `on` lets sessions open private and loopback addresses. For testing your own local app only.
    #[arg(long, env = "TRASED_ALLOW_PRIVATE", default_value = "off")]
    pub allow_private: String,

    /// What to do with cookie and consent banners: `accept` clicks their accept button as pages
    /// load; `leave` leaves them for the agent.
    #[arg(long, env = "TRASED_COOKIE_BANNERS", default_value = "accept")]
    pub cookie_banners: String,

    /// Google OAuth client, for "Continue with Google". Redirect: <public url>/api/auth/google/callback
    #[arg(long, env = "GOOGLE_CLIENT_ID")]
    pub google_client_id: Option<String>,
    #[arg(long, env = "GOOGLE_CLIENT_SECRET")]
    pub google_client_secret: Option<String>,

    /// Stripe secret key. Without it, paid plans can't be bought.
    #[arg(long, env = "STRIPE_SECRET_KEY")]
    pub stripe_secret_key: Option<String>,
    /// Signing secret of the Stripe webhook endpoint at <public url>/api/webhooks/stripe
    #[arg(long, env = "STRIPE_WEBHOOK_SECRET")]
    pub stripe_webhook_secret: Option<String>,
    /// Stripe price ids of the two paid plans
    #[arg(long, env = "STRIPE_PRICE_STARTER")]
    pub stripe_price_starter: Option<String>,
    #[arg(long, env = "STRIPE_PRICE_PRO")]
    pub stripe_price_pro: Option<String>,
    /// Encrypts saved profiles at rest: 32 random bytes in base64 (`openssl rand -base64 32`).
    /// Without it profiles are stored as plain JSON. Losing it loses every saved profile.
    #[arg(long, env = "TRASED_VAULT_KEY", hide_env_values = true)]
    pub vault_key: Option<String>,
    /// The token each browser container expects (its BROWSERD_TOKEN)
    #[arg(long, env = "TRASED_BROWSERD_TOKEN", hide_env_values = true)]
    pub browserd_token: Option<String>,
    /// trased-launcher, e.g. `http://trased-launcher:7500`. When set, every session gets a browser
    /// container of its own from it, and TRASED_BROWSER_SLOTS is not used.
    #[arg(long, env = "TRASED_LAUNCHER_URL")]
    pub launcher_url: Option<String>,
    /// The token trased-launcher expects (its LAUNCHER_TOKEN)
    #[arg(long, env = "TRASED_LAUNCHER_TOKEN", hide_env_values = true)]
    pub launcher_token: Option<String>,
    /// Emails of the accounts that can open the admin page, comma-separated
    #[arg(long, env = "TRASED_ADMIN_EMAILS")]
    pub admin_emails: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Manage API keys
    Keys {
        #[command(subcommand)]
        action: KeyAction,
    },
}

#[derive(Subcommand, Debug)]
pub enum KeyAction {
    /// Create a key and print it. It is shown once and can't be recovered.
    Create {
        /// Who or what the key is for
        name: String,
    },
    /// List keys (never their values)
    List,
    /// Stop a key working
    Revoke { id: String },
}

impl Cli {
    /// The Resend key, if one is set and not blank.
    pub fn outbound_email_key(&self) -> Option<String> {
        self.resend_api_key.clone().filter(|k| !k.trim().is_empty())
    }
}
