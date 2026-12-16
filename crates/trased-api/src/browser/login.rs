//! Signing in and signing up without the model seeing the password.
//!
//! The agent sends a trigger. The password is generated or opened here, typed
//! into the page by the browser, and from then on removed from everything the
//! session returns. It is only ever typed on the site it was stored for, only
//! into a password field, and only for an agent its owner has allowed.

use rand::Rng;
use rand::seq::SliceRandom;
use serde_json::{Value, json};
use sqlx::PgPool;

use super::session::Session;
use super::{Browser, page};
use crate::db::logins::{self, Stored};

/// What stands in for a secret in anything the session returns.
pub const HIDDEN: &str = "[hidden]";

const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
const DIGITS: &[u8] = b"23456789";
const SYMBOLS: &[u8] = b"!@#$%^&*-_";

/// A 24-character password with every kind of character a site may insist on.
/// `simple` leaves the symbols out, for a site that rejects them.
pub fn generate(simple: bool) -> String {
    let mut rng = rand::rngs::OsRng;
    let mut classes: Vec<&[u8]> = vec![LOWER, UPPER, DIGITS];
    if !simple {
        classes.push(SYMBOLS);
    }
    let all: Vec<u8> = classes.concat();
    // One of each kind, then the rest from all of them, then shuffled so the kinds are not in order.
    let mut out: Vec<u8> = classes.iter().map(|c| c[rng.gen_range(0..c.len())]).collect();
    while out.len() < 24 {
        out.push(all[rng.gen_range(0..all.len())]);
    }
    out.shuffle(&mut rng);
    String::from_utf8(out).expect("ascii")
}

/// The site a page belongs to, for matching a stored login: the registrable
/// domain (`github.com` for `gist.github.com`). None when a login must not be
/// used there at all: not https, or no host.
pub fn site_of(page_url: &str, allow_http: bool) -> Option<String> {
    let url = url::Url::parse(page_url).ok()?;
    if url.scheme() != "https" && !(allow_http && url.scheme() == "http") {
        return None;
    }
    match url.host()? {
        // An address has no registrable domain: it is its own site, whole.
        url::Host::Ipv4(ip) => Some(ip.to_string()),
        url::Host::Ipv6(ip) => Some(ip.to_string()),
        url::Host::Domain(name) => {
            let host = name.trim_end_matches('.').to_ascii_lowercase();
            if host.is_empty() {
                return None;
            }
            // So is a single-label host such as localhost.
            Some(psl::domain_str(&host).map(str::to_string).unwrap_or(host))
        }
    }
}

/// The site a person means when they type one in: `github.com`, `www.github.com` or a
/// whole address such as `https://github.com/login` all name `github.com`.
pub fn site_from_input(typed: &str) -> Option<String> {
    let typed = typed.trim();
    if typed.is_empty() || typed.chars().any(char::is_whitespace) {
        return None;
    }
    let address = if typed.contains("://") { typed.to_string() } else { format!("https://{typed}") };
    let site = site_of(&address, false)?;
    // A real site has a dot in it or is an address; "localhost" and stray words are not somewhere a login is used.
    site.contains(['.', ':']).then_some(site)
}

/// A held secret, with a pattern that finds it however a page or the browser has written it:
/// as it is, percent-encoded in an address, with HTML entities, or with markdown's backslashes.
#[derive(Clone)]
pub struct Secret {
    value: String,
    pattern: regex::Regex,
}

impl Secret {
    pub fn new(value: &str) -> Option<Secret> {
        if value.is_empty() {
            return None;
        }
        let mut pattern = String::new();
        for c in value.chars() {
            let mut utf8 = [0u8; 4];
            let percent: String = c.encode_utf8(&mut utf8).bytes().map(|b| format!("%{b:02x}")).collect();
            let literal = regex::escape(&c.to_string());
            let entities = match c {
                '&' => "|&amp;|&#38;|&#x26;",
                '<' => "|&lt;|&#60;|&#x3c;",
                '>' => "|&gt;|&#62;|&#x3e;",
                '"' => "|&quot;|&#34;|&#x22;",
                '\'' => "|&apos;|&#39;|&#x27;",
                _ => "",
            };
            pattern.push_str(&format!("(?:\\\\?{literal}|(?i:{percent}{entities}))"));
        }
        regex::Regex::new(&pattern).ok().map(|pattern| Secret { value: value.to_string(), pattern })
    }

    /// The secret itself, for the browser to compare field contents against. Never for a response.
    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn is(&self, value: &str) -> bool {
        self.value == value
    }
}

/// Replaces every held secret in `text`, in any of the forms it can take.
pub fn hide_in(text: &str, secrets: &[Secret]) -> String {
    let mut out = std::borrow::Cow::Borrowed(text);
    for secret in secrets {
        if secret.pattern.is_match(&out) {
            out = std::borrow::Cow::Owned(secret.pattern.replace_all(&out, HIDDEN).into_owned());
        }
    }
    out.into_owned()
}

/// Replaces every held secret in every string of `value`.
pub fn hide(value: &mut Value, secrets: &[Secret]) {
    if secrets.is_empty() {
        return;
    }
    match value {
        Value::String(text) => {
            if secrets.iter().any(|s| s.pattern.is_match(text)) {
                *text = hide_in(text, secrets);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| hide(v, secrets)),
        Value::Object(map) => map.values_mut().for_each(|v| hide(v, secrets)),
        _ => {}
    }
}

fn refused(error: impl Into<String>) -> Value {
    json!({ "ok": false, "error": error.into() })
}

pub struct Request<'a> {
    /// `create` or `fill`.
    pub action: &'a str,
    pub username: Option<&'a str>,
    /// Ids from `look`, when the caller wants to say which fields.
    pub username_id: Option<i64>,
    pub password_id: Option<i64>,
    /// Letters and digits only, for a site that rejected the first password.
    pub simple: bool,
    /// Where the vault page lives, for the link a refusal carries.
    pub site_url: &'a str,
}

/// The vault page, opened where the person can fix what stopped the agent: the add form for a
/// site with nothing saved, or the login that this agent has not been given. The link names the
/// site and the agent, and never anything secret.
pub fn vault_link(site_url: &str, site: &str, key_id: &str, adding: bool) -> String {
    let base = format!("{}/vault", site_url.trim_end_matches('/'));
    match url::Url::parse(&base) {
        Ok(mut link) => {
            link.query_pairs_mut().append_pair(if adding { "add" } else { "site" }, site).append_pair("agent", key_id);
            link.to_string()
        }
        Err(_) => base,
    }
}

/// Creates or fills a login on the page the session is on, and records how it went in the
/// session's trail: filled, created, or why not. Never what was typed.
pub async fn login(browser: &Browser, db: &PgPool, s: &Session, req: Request<'_>) -> anyhow::Result<Value> {
    let action = if req.action == "create" { "created" } else { "filled" };
    let r = login_raw(browser, db, s, req).await;
    let (result, detail) = match &r {
        Ok(v) if v["ok"] == true => ("ok", action.to_string()),
        Ok(v) => ("refused", login_refusal(v["error"].as_str().unwrap_or_default()).to_string()),
        Err(_) => ("error", "failed".to_string()),
    };
    let url = super::page::info(s).await.ok().and_then(|p| p["url"].as_str().map(str::to_string));
    super::trail::note(s, "login", url.as_deref(), result, None, Some(detail));
    r
}

/// Why a login was not typed, as a short label of our own.
fn login_refusal(error: &str) -> &'static str {
    if error.starts_with("No login is saved") {
        "none saved"
    } else if error.contains("has not been given access") {
        "not allowed"
    } else if error.contains("direct connection") {
        "direct connection"
    } else if error.contains("not switched on") {
        "vault off"
    } else if error.contains("only used on https") {
        "not https"
    } else if error.contains("field") {
        "no login form"
    } else if error.starts_with("Several logins") {
        "several saved"
    } else {
        "refused"
    }
}

async fn login_raw(browser: &Browser, db: &PgPool, s: &Session, req: Request<'_>) -> anyhow::Result<Value> {
    let Some(vault) = browser.vault.as_deref() else {
        return Ok(refused("Saved logins are not switched on for this server."));
    };
    if !matches!(req.action, "create" | "fill") {
        return Ok(refused("action must be create or fill"));
    }
    // Code connected directly to the browser can read whatever is typed into a page, so the vault types nothing there.
    if crate::db::direct::attached(db, &s.id).await? {
        return Ok(refused("This session has been driven over a direct connection, so it signs in with its own code. Saved logins are typed in sessions driven through Trased's own tools: open one of those to use them."));
    }
    // Logins belong to the account behind the key; a key with no account has a vault of its own.
    let owner = crate::db::profiles::owner_of(s.owner.as_deref(), &s.key_id);
    let (owner, key) = (owner.as_str(), s.key_id.as_str());

    // Where the browser itself says the page is, not what the page says about itself.
    let tree = s.call("Page.getFrameTree", json!({})).await?;
    let page_url = tree["frameTree"]["frame"]["url"].as_str().unwrap_or_default();
    let Some(site) = site_of(page_url, browser.allow_private) else {
        return Ok(refused("Logins are only used on https pages."));
    };

    let fields = match page::login_fields(s, req.action == "create", req.username_id, req.password_id).await? {
        Ok(fields) => fields,
        Err(why) => return Ok(refused(why)),
    };

    // What to say when this agent has nothing it may use here: whether to add a login or to be given one that exists.
    let nothing_usable = |exists: bool| {
        if exists {
            refused(format!(
                "A login for {site} is in the vault, and this agent has not been given access to it. Ask the person you work for to allow it here: {}",
                vault_link(req.site_url, &site, key, false)
            ))
        } else {
            refused(format!(
                "No login is saved for {site}. A login saved for one site is never used on another. Ask the person you work for to add it here, then try again: {}",
                vault_link(req.site_url, &site, key, true)
            ))
        }
    };

    let usable = logins::usernames_for(db, owner, &site, key).await?;
    let username = match (req.action, req.username.map(str::trim).filter(|u| !u.is_empty())) {
        ("create", None) => return Ok(refused("create needs the username or email to sign up with.")),
        (_, Some(u)) => u.to_string(),
        ("fill", None) => match usable.as_slice() {
            [] => {
                logins::record(db, owner, &site, "refuse", Some(&s.id), Some(key)).await;
                return Ok(nothing_usable(logins::any_for_site(db, owner, &site).await?));
            }
            [only] => only.clone(),
            many => return Ok(refused(format!("Several logins are saved for {site}: {}. Say which with username.", many.join(", ")))),
        },
        _ => unreachable!(),
    };

    if req.action == "fill" {
        if !usable.contains(&username) {
            logins::record(db, owner, &site, "refuse", Some(&s.id), Some(key)).await;
            return Ok(nothing_usable(logins::exists(db, owner, &site, &username).await?));
        }
        // A page with only the username step: type that and let the caller move on.
        if fields.passwords.is_empty() {
            let Some(user_field) = fields.username else {
                return Ok(refused("There is no username or password field on screen to fill."));
            };
            page::put(s, user_field, &username).await?;
            let mut done = page::info(s).await?;
            done["ok"] = json!(true);
            done["site"] = json!(site);
            done["username"] = json!(username);
            done["filled"] = json!(["username"]);
            done["next"] = json!("Only the username was asked for. Continue to the password step and call login again.");
            return Ok(done);
        }
        let Some(login) = logins::open(db, vault, owner, &site, &username, key).await? else {
            logins::record(db, owner, &site, "refuse", Some(&s.id), Some(key)).await;
            return Ok(nothing_usable(logins::exists(db, owner, &site, &username).await?));
        };
        s.hold_secret(&login.password).await;
        let mut filled = Vec::new();
        if let Some(user_field) = fields.username {
            page::put(s, user_field, &login.username).await?;
            filled.push("username");
        }
        page::put(s, fields.passwords[0], &login.password).await?;
        filled.push("password");
        logins::record(db, owner, &site, "fill", Some(&s.id), Some(key)).await;
        let mut done = page::info(s).await?;
        done["ok"] = json!(true);
        done["site"] = json!(site);
        done["username"] = json!(login.username);
        done["filled"] = json!(filled);
        return Ok(done);
    }

    // create
    if fields.passwords.is_empty() {
        return Ok(refused("There is no password field on screen to put a new password in."));
    }
    // A login someone else holds for this username is theirs to share, not this agent's to replace.
    if logins::exists(db, owner, &site, &username).await? && !logins::allowed(db, owner, &site, &username, key).await? {
        logins::record(db, owner, &site, "refuse", Some(&s.id), Some(key)).await;
        return Ok(nothing_usable(true));
    }
    let password = generate(req.simple);
    // Held before it is stored or typed, so nothing the session returns from here on can carry it.
    s.hold_secret(&password).await;
    let stored = logins::store(db, vault, owner, &site, &username, &password, key).await?;
    if matches!(stored, Stored::InUse) {
        return Ok(refused(format!("{username} already has a login for {site} that has been used. Use fill to sign in.")));
    }
    let mut filled = Vec::new();
    if let Some(user_field) = fields.username {
        page::put(s, user_field, &username).await?;
        filled.push("username");
    }
    for field in &fields.passwords {
        page::put(s, *field, &password).await?;
    }
    filled.push("password");
    logins::record(db, owner, &site, "create", Some(&s.id), Some(key)).await;
    let mut done = page::info(s).await?;
    done["ok"] = json!(true);
    done["site"] = json!(site);
    done["username"] = json!(username);
    done["filled"] = json!(filled);
    done["password_fields"] = json!(fields.passwords.len());
    if matches!(stored, Stored::Replaced) {
        done["note"] = json!("A password generated earlier for this username was never used to sign in. It was replaced and kept as the previous one.");
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_are_long_varied_and_different_each_time() {
        let a = generate(false);
        let b = generate(false);
        assert_ne!(a, b);
        assert!(a.len() >= 16, "{a} is short");
        for class in [LOWER, UPPER, DIGITS, SYMBOLS] {
            assert!(a.bytes().any(|c| class.contains(&c)), "{a} is missing a kind of character");
        }
        let simple = generate(true);
        assert!(simple.len() >= 16, "{simple} is short");
        assert!(simple.bytes().all(|c| c.is_ascii_alphanumeric()), "{simple} has a symbol");
    }

    #[test]
    fn a_site_is_its_registrable_domain() {
        assert_eq!(site_of("https://github.com/login", false).as_deref(), Some("github.com"));
        assert_eq!(site_of("https://gist.github.com/x", false).as_deref(), Some("github.com"));
        assert_eq!(site_of("https://GitHub.com./login", false).as_deref(), Some("github.com"));
        assert_eq!(site_of("https://accounts.example.co.uk/", false).as_deref(), Some("example.co.uk"));
        // A site hosted on a shared suffix is its own site, not the host's.
        assert_eq!(site_of("https://alice.github.io/", false).as_deref(), Some("alice.github.io"));
        assert_ne!(site_of("https://alice.github.io/", false), site_of("https://bob.github.io/", false));
    }

    #[test]
    fn a_typed_site_is_understood() {
        for typed in ["github.com", " GitHub.com ", "www.github.com", "https://github.com/login?next=/", "gist.github.com/x"] {
            assert_eq!(site_from_input(typed).as_deref(), Some("github.com"), "{typed}");
        }
        assert_eq!(site_from_input("accounts.example.co.uk").as_deref(), Some("example.co.uk"));
        for typed in ["", "   ", "github", "http://github.com", "not a site", "ftp://github.com", "javascript:alert(1)"] {
            assert_eq!(site_from_input(typed), None, "{typed:?}");
        }
    }

    #[test]
    fn the_vault_link_names_the_site_and_the_agent() {
        assert_eq!(vault_link("https://trased.dev/", "github.com", "k1", true), "https://trased.dev/vault?add=github.com&agent=k1");
        assert_eq!(vault_link("https://trased.dev", "github.com", "k1", false), "https://trased.dev/vault?site=github.com&agent=k1");
        // Whatever a site is called, it stays a value in the link and never becomes part of it.
        assert_eq!(vault_link("https://trased.dev", "a.com&agent=evil#x", "k 1", true), "https://trased.dev/vault?add=a.com%26agent%3Devil%23x&agent=k+1");
    }

    #[test]
    fn look_alikes_are_other_sites() {
        let real = site_of("https://github.com/login", false);
        for fake in ["https://github.com.evil.example/login", "https://github-com.example/login", "https://githubcom.example/", "https://evil.example/github.com/login", "https://github.com@evil.example/"] {
            assert_ne!(site_of(fake, false), real, "{fake}");
        }
    }

    #[test]
    fn logins_are_for_https_pages() {
        assert_eq!(site_of("http://github.com/login", false), None);
        assert_eq!(site_of("about:blank", false), None);
        assert_eq!(site_of("data:text/html,<input type=password>", false), None);
        assert_eq!(site_of("file:///etc/passwd", false), None);
        assert_eq!(site_of("", false), None);
        // For testing an app on a private address, when the server allows those at all.
        assert_eq!(site_of("http://172.17.0.1:8931/login", true).as_deref(), Some("172.17.0.1"));
        assert_eq!(site_of("http://localhost:3000/", true).as_deref(), Some("localhost"));
        // Two addresses that end alike are two sites.
        assert_ne!(site_of("https://10.0.0.1/", false), site_of("https://192.168.0.1/", false));
        assert_eq!(site_of("https://[2001:db8::1]/", false).as_deref(), Some("2001:db8::1"));
    }

    #[test]
    fn held_secrets_are_hidden_wherever_they_appear() {
        let secrets = vec![Secret::new("Xk9#mPq2vLw8").unwrap()];
        assert_eq!(hide_in("value=\"Xk9#mPq2vLw8\"", &secrets), "value=\"[hidden]\"");
        assert_eq!(hide_in("https://x.test/?p=Xk9#mPq2vLw8&again=Xk9#mPq2vLw8", &secrets), "https://x.test/?p=[hidden]&again=[hidden]");
        assert_eq!(hide_in("nothing here", &secrets), "nothing here");
        let mut v = json!({ "text": "Your password is Xk9#mPq2vLw8", "list": ["Xk9#mPq2vLw8", 3, null], "deep": { "url": "https://x.test/#Xk9#mPq2vLw8" } });
        hide(&mut v, &secrets);
        assert!(!v.to_string().contains("Xk9#mPq2vLw8"));
        assert_eq!(v["list"][0], HIDDEN);
        assert_eq!(v["list"][1], 3);
        // With nothing held, nothing changes, and there is no such thing as an empty secret.
        let mut same = json!({ "text": "abc" });
        hide(&mut same, &[]);
        assert_eq!(same["text"], "abc");
        assert!(Secret::new("").is_none());
    }

    #[test]
    fn a_secret_is_found_however_it_was_encoded() {
        let secrets = vec![Secret::new("ma*n5&C<L^R-o_g\"x'").unwrap()];
        for written in [
            "ma*n5&C<L^R-o_g\"x'",
            // an address, as Chrome writes a query
            "https://x.test/got?password=ma*n5%26C%3CL%5ER-o_g%22x%27&next=1",
            // every byte percent-encoded, in either case
            "%6d%61%2A%6E%35%26%43%3c%4C%5e%52%2D%6F%5F%67%22%78%27",
            // HTML
            "<p>ma*n5&amp;C&lt;L^R-o_g&quot;x&#39;</p>",
            // markdown, with its escapes
            "Your password is ma\\*n5&C<L^R-o\\_g\"x'",
        ] {
            let hidden = hide_in(written, &secrets);
            assert!(hidden.contains(HIDDEN), "not found in {written}");
            assert!(!hidden.contains("n5") && !hidden.to_lowercase().contains("%6e%35"), "left in {hidden}");
        }
        // Text that only shares a few characters is left alone.
        assert_eq!(hide_in("ma*n5 and more", &secrets), "ma*n5 and more");
        // Characters that mean something in a pattern are matched as themselves.
        let dots = vec![Secret::new("a.c+d").unwrap()];
        assert_eq!(hide_in("abc+d a.c+d", &dots), "abc+d [hidden]");
        // Other alphabets too.
        let other = vec![Secret::new("pässwörd").unwrap()];
        assert_eq!(hide_in("p%C3%A4ssw%c3%b6rd", &other), HIDDEN);
    }
}
