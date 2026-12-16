//! Records what each session does and how each step goes (see db/session_events.rs), and
//! recognises pages that block an agent: an HTTP refusal, a challenge page or a captcha.
//!
//! Steps are handed to one writer task and written in order, so recording never slows a step
//! down, and a database that is briefly away costs only the trail. Nothing a page says, nothing
//! typed, no password and no query string is ever recorded.

use std::sync::OnceLock;
use std::time::Duration;

use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::mpsc;

use super::Session;
use crate::db::session_events::{self, Event};

static SINK: OnceLock<mpsc::UnboundedSender<Event>> = OnceLock::new();

/// Starts the writer. Until it runs (in tests and tools), steps are not recorded.
pub fn start(db: PgPool) {
    let (tx, mut rx) = mpsc::unbounded_channel::<Event>();
    if SINK.set(tx).is_err() {
        return;
    }
    tokio::spawn(async move {
        while let Some(e) = rx.recv().await {
            if let Err(err) = session_events::add(&db, &e).await {
                tracing::debug!(session = e.session_id, error = format!("{err:#}"), "session step not recorded");
            }
        }
    });
}

/// Host and path of `url`, without its query string, fragment, user name or password.
/// Pages that are not on the web (about:blank, a browser error page) have none.
pub fn page_of(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    let host = u.host_str()?;
    let port = u.port().map(|p| format!(":{p}")).unwrap_or_default();
    let mut page = format!("{host}{port}{}", u.path());
    if page.len() > 200 {
        let mut end = 200;
        while !page.is_char_boundary(end) {
            end -= 1;
        }
        page.truncate(end);
    }
    Some(page)
}

/// Records a step of `s`.
pub fn note(s: &Session, kind: &'static str, url: Option<&str>, result: &'static str, status: Option<i64>, detail: Option<String>) {
    let Some(sink) = SINK.get() else { return };
    let kind = if kind == "navigate" && s.steps.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 { "open" } else {
        if kind != "navigate" {
            s.steps.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        kind
    };
    let _ = sink.send(Event {
        session_id: s.id.clone(),
        kind,
        page: url.and_then(page_of),
        result,
        status: status.and_then(|n| i32::try_from(n).ok()),
        detail: detail.map(|d| d.chars().take(120).collect()),
    });
}

/// Where the page of `s` is now, for a step that has no answer of its own to read it from.
async fn here(s: &Session) -> Option<String> {
    let r = tokio::time::timeout(Duration::from_secs(2), s.call("Runtime.evaluate", json!({ "expression": "location.href", "returnByValue": true }))).await.ok()?.ok()?;
    r["result"]["value"].as_str().map(str::to_string)
}

/// What blocks a page, if anything does: a short label, or None.
///
/// The signals, in one place. Each is something a real wall shows and an ordinary page does not:
/// - **Cloudflare challenge page**: the title "Just a moment..." or "Attention Required! | Cloudflare",
///   or its challenge elements (#challenge-form, #challenge-running, #challenge-stage, #cf-challenge-running).
/// - **A visible captcha frame** (at least 30×30 on screen, so the invisible score-only kind on
///   ordinary pages is not counted): reCAPTCHA (google.com/recaptcha, recaptcha.net), hCaptcha
///   (hcaptcha.com), Cloudflare Turnstile (challenges.cloudflare.com), Arkose / FunCaptcha
///   (arkoselabs.com, funcaptcha.com), DataDome (captcha-delivery.com), AWS WAF (awswaf.com),
///   GeeTest (geetest.com).
/// - **PerimeterX / HUMAN**: its #px-captcha element.
/// - **Refusal pages**: on a short page (under 3,000 characters of text), the title
///   "Access Denied" or "403 Forbidden", or the words "unusual traffic", "are you a robot",
///   "verify you are human" or "access denied". Google's /sorry/ page is one of these.
const WALL: &str = r#"(() => {
  const title = (document.title || '').trim().toLowerCase();
  if (title.startsWith('just a moment') || title.includes('attention required! | cloudflare')
      || document.querySelector('#challenge-form, #challenge-running, #challenge-stage, #cf-challenge-running')) return 'Cloudflare challenge';
  const hosts = [
    ['google.com/recaptcha', 'reCAPTCHA'], ['recaptcha.net', 'reCAPTCHA'], ['hcaptcha.com', 'hCaptcha'],
    ['challenges.cloudflare.com', 'Turnstile'], ['arkoselabs.com', 'Arkose captcha'], ['funcaptcha.com', 'Arkose captcha'],
    ['captcha-delivery.com', 'DataDome'], ['awswaf.com', 'AWS WAF captcha'], ['geetest.com', 'GeeTest captcha'],
  ];
  for (const f of document.querySelectorAll('iframe')) {
    const src = (f.src || '').toLowerCase();
    const hit = hosts.find(([h]) => src.includes(h));
    if (!hit) continue;
    const r = f.getBoundingClientRect();
    if (r.width >= 30 && r.height >= 30) return hit[1];
  }
  if (document.querySelector('#px-captcha')) return 'PerimeterX captcha';
  const text = (document.body && document.body.innerText || '');
  if (text.length < 3000) {
    if (title === 'access denied' || title.startsWith('403 forbidden')) return 'Access denied';
    const t = text.toLowerCase();
    if (t.includes('unusual traffic') || t.includes('are you a robot')) return 'Unusual traffic';
    if (t.includes('verify you are human')) return 'Human check';
    if (t.includes('access denied')) return 'Access denied';
  }
  return null;
})()"#;

/// Which wall the page of `s` shows now, if any.
pub async fn wall(s: &Session) -> Option<String> {
    let r = tokio::time::timeout(Duration::from_secs(2), s.call("Runtime.evaluate", json!({ "expression": WALL, "returnByValue": true }))).await.ok()?.ok()?;
    r["result"]["value"].as_str().map(str::to_string)
}

/// Records an open or a navigation: its status, and whether what loaded blocks the agent.
pub async fn navigated(s: &Session, result: &anyhow::Result<Value>) {
    if SINK.get().is_none() {
        return;
    }
    match result {
        Ok(page) => {
            let url = page["url"].as_str().unwrap_or_default().to_string();
            let status = page["status"].as_i64();
            let blocked = match status {
                Some(401 | 403 | 429) => Some(format!("HTTP {}", status.unwrap_or_default())),
                _ => wall(s).await,
            };
            let outcome = match (&blocked, status) {
                (Some(_), _) => "blocked",
                (None, Some(code)) if code >= 500 => "error",
                _ => "ok",
            };
            note(s, "navigate", Some(&url), outcome, status, blocked);
        }
        Err(e) => {
            let url = here(s).await;
            note(s, "navigate", url.as_deref(), "error", None, Some(navigation_error(&format!("{e:#}"))));
        }
    }
}

/// A navigation's failure as a short label: Chrome's own net:: code when there is one.
fn navigation_error(error: &str) -> String {
    if let Some(at) = error.find("net::") {
        let code: String = error[at..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == ':').collect();
        if code.contains("PROXY") || code.contains("BLOCKED_BY_CLIENT") || code.contains("ACCESS_DENIED") {
            return format!("refused by the browser ({code})");
        }
        return code;
    }
    if error.contains("timed out") || error.contains("timeout") {
        return "timed out".into();
    }
    "did not open".into()
}

/// Why the page refused an action, as a short label of our own (never the page's words).
pub fn refusal(error: &str) -> &'static str {
    let e = error.to_lowercase();
    if e.starts_with("no element with that id") {
        "gone"
    } else if e.starts_with("covered") {
        "covered"
    } else if e.contains("off screen") {
        "off screen"
    } else if e.contains("isn't a dropdown") {
        "not a dropdown"
    } else if e.contains("turned off") {
        "disabled"
    } else if e.contains("give the whole option") {
        "no such option"
    } else if e.contains("can't take text") {
        "not a text field"
    } else if e.contains("file chooser") || e.contains("file field") {
        "not a file field"
    } else if e.contains("only enter, tab and escape") {
        "key not allowed"
    } else if e.contains("drop") {
        "drop place gone"
    } else if e.contains("download") || e.contains("file") {
        "file not fetched"
    } else {
        "refused"
    }
}

/// Records an action (click, type, ...): done, refused and why, or failed. After one that worked,
/// checks whether the page it led to blocks the agent.
pub async fn acted(s: &Session, kind: &'static str, result: &anyhow::Result<Value>) {
    if SINK.get().is_none() {
        return;
    }
    match result {
        Ok(v) if v["ok"] == true => {
            let url = v["url"].as_str().map(str::to_string);
            let url = match url {
                Some(u) => Some(u),
                None => here(s).await,
            };
            note(s, kind, url.as_deref(), "ok", None, None);
            if let Some(blocked) = wall(s).await {
                note(s, "blocked", url.as_deref(), "blocked", None, Some(blocked));
            }
        }
        Ok(v) => {
            let url = here(s).await;
            note(s, kind, url.as_deref(), "refused", None, Some(refusal(v["error"].as_str().unwrap_or_default()).to_string()));
        }
        Err(_) => {
            let url = here(s).await;
            note(s, kind, url.as_deref(), "error", None, None);
        }
    }
}

/// Records a read of the page (look, find, scroll, read, screenshot): that it happened and on
/// which page, never what it returned.
pub async fn read<T>(s: &Session, kind: &'static str, result: &anyhow::Result<T>) {
    if SINK.get().is_none() {
        return;
    }
    let url = here(s).await;
    note(s, kind, url.as_deref(), if result.is_ok() { "ok" } else { "error" }, None, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_its_host_and_path_and_nothing_else() {
        assert_eq!(page_of("https://user:pw@shop.example.com:8443/cart/1?token=abc#pay").as_deref(), Some("shop.example.com:8443/cart/1"));
        assert_eq!(page_of("https://example.com/?q=secret").as_deref(), Some("example.com/"));
        assert_eq!(page_of("about:blank"), None);
        assert_eq!(page_of("chrome-error://chromewebdata/"), None);
        let long = format!("https://example.com/{}", "é".repeat(300));
        assert!(page_of(&long).unwrap().len() <= 200);
    }

    #[test]
    fn refusals_become_our_own_labels() {
        assert_eq!(refusal("No element with that id is on the page. Look again."), "gone");
        assert_eq!(refusal("covered: [Accept all] is on top of this element."), "covered");
        assert_eq!(refusal("That element can't take text. Look again."), "not a text field");
        assert_eq!(refusal("Something the page said about secret things"), "refused");
    }

    #[test]
    fn failed_navigations_keep_only_the_code() {
        assert_eq!(navigation_error("the page did not open (net::ERR_NAME_NOT_RESOLVED) at https://x.test/?a=b"), "net::ERR_NAME_NOT_RESOLVED");
        assert_eq!(navigation_error("the page did not open (net::ERR_PROXY_CONNECTION_FAILED)"), "refused by the browser (net::ERR_PROXY_CONNECTION_FAILED)");
        assert_eq!(navigation_error("something else"), "did not open");
    }
}
