use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

pub async fn open(url: &str) -> anyhow::Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(10))
        .connect(url)
        .await?;
    migrate(&pool).await?;
    Ok(pool)
}

async fn migrate(pool: &PgPool) -> anyhow::Result<()> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS waitlist (
            id          BIGSERIAL PRIMARY KEY,
            email       TEXT NOT NULL,
            source      TEXT,
            created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(pool)
    .await?;

    // One row per address, whatever case it was typed in.
    sqlx::query("CREATE UNIQUE INDEX IF NOT EXISTS idx_waitlist_email_lower ON waitlist (lower(email))")
        .execute(pool)
        .await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS api_keys (
            id          TEXT PRIMARY KEY,
            name        TEXT NOT NULL,
            key_hash    TEXT NOT NULL UNIQUE,
            created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            revoked_at  TIMESTAMPTZ
        )",
    )
    .execute(pool)
    .await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS browser_sessions (
            id          TEXT PRIMARY KEY,
            api_key_id  TEXT NOT NULL,
            url         TEXT NOT NULL,
            started_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            ended_at    TIMESTAMPTZ,
            end_reason  TEXT
        )",
    )
    .execute(pool)
    .await?;

    // How the session was asked for: "mcp" or "api". Older rows have none.
    sqlx::query("ALTER TABLE browser_sessions ADD COLUMN IF NOT EXISTS via TEXT").execute(pool).await?;

    sqlx::query("CREATE INDEX IF NOT EXISTS idx_browser_sessions_key ON browser_sessions (api_key_id, started_at)")
        .execute(pool)
        .await?;

    // What each session did, step by step (see db/session_events.rs).
    super::session_events::migrate(pool).await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS oauth_clients (
            id            TEXT PRIMARY KEY,
            name          TEXT,
            redirect_uris TEXT NOT NULL,
            created_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(pool)
    .await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS sessions (
            token_hash  TEXT PRIMARY KEY,
            api_key_id  TEXT NOT NULL,
            client_id   TEXT,
            created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(pool)
    .await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS users (
            id                      TEXT PRIMARY KEY,
            email                   TEXT NOT NULL UNIQUE,
            name                    TEXT NOT NULL DEFAULT '',
            google_sub              TEXT,
            plan                    TEXT NOT NULL DEFAULT 'free',
            stripe_customer_id      TEXT,
            stripe_subscription_id  TEXT,
            created_at              TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(pool)
    .await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS login_links (
            token_hash  TEXT PRIMARY KEY,
            email       TEXT NOT NULL,
            created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            used_at     TIMESTAMPTZ
        )",
    )
    .execute(pool)
    .await?;

    // A key made from the dashboard belongs to a user. One made with the CLI has no owner and no plan limits.
    sqlx::query("ALTER TABLE api_keys ADD COLUMN IF NOT EXISTS user_id TEXT").execute(pool).await?;
    // A connector being connected by signing in: what it asked for, kept until the person answers.
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS connect_requests (
            id_hash         TEXT PRIMARY KEY,
            client_id       TEXT NOT NULL,
            redirect_uri    TEXT NOT NULL,
            state           TEXT,
            code_challenge  TEXT NOT NULL,
            user_id         TEXT,
            grant_hash      TEXT UNIQUE,
            expires_at      TIMESTAMPTZ NOT NULL
        )",
    )
    .execute(pool)
    .await?;
    // A sign-in link asked for on a connector's page finishes that connection.
    sqlx::query("ALTER TABLE login_links ADD COLUMN IF NOT EXISTS connect_request TEXT").execute(pool).await?;
    // The key made for a connector when its owner allowed it: one per account and connector.
    sqlx::query("ALTER TABLE api_keys ADD COLUMN IF NOT EXISTS connect_client_id TEXT").execute(pool).await?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS profiles (
            owner       TEXT NOT NULL,
            name        TEXT NOT NULL,
            state       TEXT NOT NULL,
            cookies     INTEGER NOT NULL DEFAULT 0,
            created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            PRIMARY KEY (owner, name)
        )",
    )
    .execute(pool)
    .await?;
    // Profiles are stored sealed once a vault key is set; `state` then stays empty.
    sqlx::query("ALTER TABLE profiles ADD COLUMN IF NOT EXISTS state_sealed BYTEA").execute(pool).await?;
    sqlx::query("ALTER TABLE profiles ALTER COLUMN state DROP NOT NULL").execute(pool).await?;
    // Each owner's data key, wrapped by the vault's master key.
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS owner_keys (
            owner       TEXT PRIMARY KEY,
            key_id      TEXT NOT NULL,
            wrapped     BYTEA NOT NULL,
            created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(pool)
    .await?;
    // The vault's logins belong to an account. `previous_sealed` keeps a password that was replaced.
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS logins (
            owner           TEXT NOT NULL,
            site            TEXT NOT NULL,
            username        TEXT NOT NULL,
            secret_sealed   BYTEA NOT NULL,
            previous_sealed BYTEA,
            totp_sealed     BYTEA,
            source          TEXT NOT NULL DEFAULT 'generated',
            created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            last_used_at    TIMESTAMPTZ,
            last_used_by    TEXT,
            PRIMARY KEY (owner, site, username)
        )",
    )
    .execute(pool)
    .await?;
    // The API keys (agents) allowed to use each login. A key that is not listed gets nothing.
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS login_access (
            owner       TEXT NOT NULL,
            site        TEXT NOT NULL,
            username    TEXT NOT NULL,
            key_id      TEXT NOT NULL,
            granted_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            PRIMARY KEY (owner, site, username, key_id)
        )",
    )
    .execute(pool)
    .await?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS credential_events (
            id          BIGSERIAL PRIMARY KEY,
            owner       TEXT NOT NULL,
            profile     TEXT NOT NULL DEFAULT '',
            site        TEXT NOT NULL,
            action      TEXT NOT NULL,
            session_id  TEXT,
            at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(pool)
    .await?;
    sqlx::query("ALTER TABLE credential_events ADD COLUMN IF NOT EXISTS key_id TEXT").execute(pool).await?;
    // Times an agent handed its browser to its person, to sign in to something only they can.
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS handoffs (
            id          TEXT PRIMARY KEY,
            token_hash  TEXT NOT NULL UNIQUE,
            owner       TEXT NOT NULL,
            session_id  TEXT NOT NULL,
            key_id      TEXT NOT NULL,
            reason      TEXT NOT NULL DEFAULT '',
            created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            opened_at   TIMESTAMPTZ,
            ended_at    TIMESTAMPTZ,
            outcome     TEXT
        )",
    )
    .execute(pool)
    .await?;
    // A guest hand-off: a link for someone who has no account here (see db/handoffs.rs).
    for column in ["guest BOOLEAN NOT NULL DEFAULT FALSE", "expires_at TIMESTAMPTZ", "embed_origins TEXT NOT NULL DEFAULT ''", "label TEXT NOT NULL DEFAULT ''", "viewer_hash TEXT"] {
        sqlx::query(&format!("ALTER TABLE handoffs ADD COLUMN IF NOT EXISTS {column}")).execute(pool).await?;
    }
    // The open browser sessions, so the next run of the server can pick them up (see db/live_sessions.rs).
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS live_sessions (
            id                     TEXT PRIMARY KEY,
            key_id                 TEXT NOT NULL,
            owner                  TEXT,
            slot_url               TEXT NOT NULL UNIQUE,
            target_id              TEXT,
            viewport_w             INTEGER NOT NULL,
            viewport_h             INTEGER NOT NULL,
            block_ads              BOOLEAN NOT NULL DEFAULT FALSE,
            accept_cookie_banners  BOOLEAN NOT NULL DEFAULT TRUE,
            profile_owner          TEXT,
            profile_name           TEXT,
            sealed                 BYTEA,
            restorable             BOOLEAN NOT NULL DEFAULT TRUE,
            driver                 TEXT,
            created_at             TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            last_used_at           TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(pool)
    .await?;
    sqlx::query("CREATE UNIQUE INDEX IF NOT EXISTS idx_live_sessions_profile ON live_sessions (profile_owner, profile_name) WHERE profile_name IS NOT NULL").execute(pool).await?;
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_live_sessions_owner ON live_sessions (owner)").execute(pool).await?;
    // A session's direct connection: the hash of the secret in its address, and when it was first used (see db/direct.rs).
    sqlx::query("ALTER TABLE live_sessions ADD COLUMN IF NOT EXISTS connect_hash TEXT").execute(pool).await?;
    sqlx::query("ALTER TABLE live_sessions ADD COLUMN IF NOT EXISTS direct_at TIMESTAMPTZ").execute(pool).await?;
    // In launcher mode, the launcher's id for the session's browser, to have it back after a restart.
    sqlx::query("ALTER TABLE live_sessions ADD COLUMN IF NOT EXISTS launcher_id TEXT").execute(pool).await?;
    // The server processes that are running, each saying so every couple of seconds.
    sqlx::query("CREATE TABLE IF NOT EXISTS api_instances (id TEXT PRIMARY KEY, seen_at TIMESTAMPTZ NOT NULL DEFAULT NOW())").execute(pool).await?;
    // A session token stands for an API key (a connected app) or for a signed-in user (the dashboard).
    sqlx::query("ALTER TABLE sessions ALTER COLUMN api_key_id DROP NOT NULL").execute(pool).await?;
    sqlx::query("ALTER TABLE sessions ADD COLUMN IF NOT EXISTS user_id TEXT").execute(pool).await?;
    sqlx::query("ALTER TABLE sessions ADD COLUMN IF NOT EXISTS expires_at TIMESTAMPTZ").execute(pool).await?;

    Ok(())
}
