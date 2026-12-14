//! Carrying a browser's signed-in state from one session to the next.
//!
//! A profile is the cookies the browser held and the local storage of the sites
//! it visited. A session opened with a profile is given both before its first
//! page loads, and hands them back when it closes.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::session::Session;

/// The most local storage kept for a profile, across all its sites.
const MAX_STORAGE_BYTES: usize = 2_000_000;
/// The most cookies kept for a profile.
const MAX_COOKIES: usize = 3000;

/// The cookie fields `Network.setCookies` takes back.
const COOKIE_FIELDS: &[&str] = &["name", "value", "domain", "path", "secure", "httpOnly", "sameSite", "priority", "sourceScheme", "sourcePort", "partitionKey"];

/// A cookie as the browser reports it, as one it accepts.
fn restorable(cookie: &Value) -> Value {
    let mut out = serde_json::Map::new();
    for field in COOKIE_FIELDS {
        if let Some(v) = cookie.get(*field).filter(|v| !v.is_null()) {
            out.insert((*field).to_string(), v.clone());
        }
    }
    // A cookie with no expiry lasts for the browser session; -1 is how the browser reports that.
    if let Some(expires) = cookie["expires"].as_f64().filter(|e| *e > 0.0) {
        out.insert("expires".into(), json!(expires));
    }
    Value::Object(out)
}

/// Runs in every new document, before the page's own scripts: puts back the
/// local storage this site had, once per browser session.
fn restore_script(storage: &Value) -> String {
    format!(
        "(() => {{ try {{ const all = {storage}; const mine = all[location.origin]; \
         if (!mine || sessionStorage.getItem('__trased_restored')) return; \
         sessionStorage.setItem('__trased_restored', '1'); \
         for (const [k, v] of Object.entries(mine)) if (localStorage.getItem(k) === null) localStorage.setItem(k, v); }} catch (e) {{}} }})()"
    )
}

/// Gives a new session what the profile held. Called before the first page loads.
pub async fn restore(s: &Session, state: &Value) -> anyhow::Result<()> {
    let cookies: Vec<Value> = state["cookies"].as_array().map(|c| c.iter().map(restorable).collect()).unwrap_or_default();
    if !cookies.is_empty() {
        // One cookie the browser refuses fails the whole call, so fall back to one at a time.
        if s.call("Network.setCookies", json!({ "cookies": cookies })).await.is_err() {
            for cookie in &cookies {
                let _ = s.call("Network.setCookies", json!({ "cookies": [cookie] })).await;
            }
        }
    }
    if let Some(storage) = state["storage"].as_object().filter(|m| !m.is_empty()) {
        s.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": restore_script(&Value::Object(storage.clone())) })).await?;
        *s.storage.lock().await = storage.iter().filter_map(|(origin, items)| Some((origin.clone(), items.as_object()?.clone()))).collect();
    }
    Ok(())
}

/// Puts the storage script back for a session picked up after a restart: scripts added for new
/// documents go when the connection that added them does.
pub async fn rearm(s: &Session) {
    let storage: serde_json::Map<String, Value> = s.storage.lock().await.iter().map(|(origin, items)| (origin.clone(), Value::Object(items.clone()))).collect();
    if !storage.is_empty() {
        let _ = s.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": restore_script(&Value::Object(storage)) })).await;
    }
}

/// Notes the local storage of the page the session is on, so it is not lost
/// when the session moves to another site. Cheap enough to call before every navigation.
pub async fn remember_storage(s: &Session) {
    if s.profile.is_none() {
        return;
    }
    let read = "(() => { try { if (!/^https?:/.test(location.protocol)) return null; const o = {}; \
                for (let i = 0; i < localStorage.length; i++) { const k = localStorage.key(i); if (k !== null) o[k] = localStorage.getItem(k); } \
                return JSON.stringify([location.origin, o]); } catch (e) { return null; } })()";
    let Ok(r) = s.call("Runtime.evaluate", json!({ "expression": read, "returnByValue": true })).await else { return };
    let Some(parsed) = r["result"]["value"].as_str().and_then(|t| serde_json::from_str::<Value>(t).ok()) else { return };
    let (Some(origin), Some(items)) = (parsed[0].as_str(), parsed[1].as_object()) else { return };
    let changed = s.storage.lock().await.insert(origin.to_string(), items.clone()).as_ref() != Some(items);
    // Kept as it changes, so a restart of the server never leaves the profile with less than the session had.
    if changed {
        s.kept().await;
    }
}

/// What the session leaves behind for the next one with its profile.
pub async fn capture(s: &Session) -> anyhow::Result<Value> {
    remember_storage(s).await;
    let all = s.cdp.call("Storage.getCookies", json!({}), None).await?;
    let mut cookies: Vec<Value> = all["cookies"].as_array().cloned().unwrap_or_default();
    cookies.truncate(MAX_COOKIES);

    // Keep whole sites until the budget runs out, smallest first, so one huge site can't push out the rest.
    let mut sites: Vec<(String, serde_json::Map<String, Value>)> = s.storage.lock().await.clone().into_iter().filter(|(_, items)| !items.is_empty()).collect();
    sites.sort_by_key(|(_, items)| items.iter().map(|(k, v)| k.len() + v.as_str().map(str::len).unwrap_or(0)).sum::<usize>());
    let (mut kept, mut used) = (HashMap::new(), 0usize);
    for (origin, items) in sites {
        let size: usize = items.iter().map(|(k, v)| k.len() + v.as_str().map(str::len).unwrap_or(0)).sum();
        if used + size > MAX_STORAGE_BYTES {
            break;
        }
        used += size;
        kept.insert(origin, Value::Object(items));
    }
    Ok(json!({ "cookies": cookies, "storage": kept }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reported_cookie_becomes_one_the_browser_takes_back() {
        let reported = json!({ "name": "sid", "value": "abc", "domain": ".acme.test", "path": "/", "expires": -1, "size": 6, "httpOnly": true, "secure": true, "session": true, "sameSite": "Lax", "priority": "Medium", "sameParty": false });
        let c = restorable(&reported);
        assert_eq!(c["name"], "sid");
        assert_eq!(c["httpOnly"], true);
        assert!(c.get("expires").is_none(), "a session cookie has no expiry to set");
        assert!(c.get("size").is_none() && c.get("session").is_none());
        let lasting = restorable(&json!({ "name": "r", "value": "1", "domain": "acme.test", "path": "/", "expires": 1900000000.5 }));
        assert_eq!(lasting["expires"], 1900000000.5);
    }

    #[test]
    fn the_restore_script_only_fills_its_own_site() {
        let script = restore_script(&json!({ "https://app.acme.test": { "token": "t" } }));
        assert!(script.contains("all[location.origin]") && script.contains("\"token\":\"t\""));
    }
}
