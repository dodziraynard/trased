//! Paying for a plan, through Stripe: checkout to start, the customer portal
//! to change or cancel, and the webhook that tells us what happened.

use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Sha256;

use super::account::user;
use super::state::AppState;
use super::{plans, server_error};
use crate::db;

const STRIPE: &str = "https://api.stripe.com/v1";
/// How old a webhook's timestamp may be.
const TOLERANCE_SECONDS: i64 = 300;

pub struct StripeConfig {
    pub secret_key: String,
    pub webhook_secret: Option<String>,
    pub price_starter: Option<String>,
    pub price_pro: Option<String>,
}

impl StripeConfig {
    fn price(&self, plan: &str) -> Option<&str> {
        match plan {
            "starter" => self.price_starter.as_deref(),
            "pro" => self.price_pro.as_deref(),
            _ => None,
        }
    }

    fn plan_of_price(&self, price: &str) -> Option<&'static str> {
        if self.price_starter.as_deref() == Some(price) {
            Some("starter")
        } else if self.price_pro.as_deref() == Some(price) {
            Some("pro")
        } else {
            None
        }
    }
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

async fn stripe_post(key: &str, path: &str, form: &[(&str, &str)]) -> anyhow::Result<Value> {
    stripe_post_as(key, path, form, None).await
}

/// Whether this Stripe account has a live customer with that id.
async fn customer_exists(key: &str, id: &str) -> anyhow::Result<bool> {
    let res = reqwest::Client::new().get(format!("{STRIPE}/customers/{id}")).bearer_auth(key).send().await?;
    let status = res.status();
    let body: Value = res.json().await.unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(body["deleted"].as_bool() != Some(true));
    }
    if status.as_u16() == 404 || body["error"]["code"] == "resource_missing" {
        return Ok(false);
    }
    anyhow::bail!("Stripe customer lookup failed ({status}): {}", body["error"]["message"].as_str().unwrap_or("no message"))
}

/// The first API version whose Checkout Sessions take `branding_settings`.
const BRANDING_VERSION: &str = "2025-09-30.clover";

/// A Stripe call, optionally pinned to an API version newer than the account's default.
async fn stripe_post_as(key: &str, path: &str, form: &[(&str, &str)], version: Option<&str>) -> anyhow::Result<Value> {
    let mut req = reqwest::Client::new().post(format!("{STRIPE}{path}")).bearer_auth(key).form(form);
    if let Some(version) = version {
        req = req.header("Stripe-Version", version);
    }
    let res = req.send().await?;
    let status = res.status();
    let body: Value = res.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        anyhow::bail!("Stripe {path} failed ({status}): {}", body["error"]["message"].as_str().unwrap_or("no message"));
    }
    Ok(body)
}

#[derive(Deserialize)]
pub struct CheckoutRequest {
    plan: String,
}

/// POST /api/billing/create-checkout-session
pub async fn checkout(State(state): State<Arc<AppState>>, headers: HeaderMap, Json(body): Json<CheckoutRequest>) -> Response {
    let user = match user(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some(stripe) = &state.config.stripe else { return error(StatusCode::SERVICE_UNAVAILABLE, "Paid plans aren't open yet") };
    let Some(price) = stripe.price(&body.plan) else { return error(StatusCode::BAD_REQUEST, "No such plan") };
    let site = state.config.site_url.trim_end_matches('/');
    let (success, cancel) = (format!("{site}/dashboard?upgraded=1"), format!("{site}/dashboard"));
    let mut form = vec![
        ("mode", "subscription"),
        ("line_items[0][price]", price),
        ("line_items[0][quantity]", "1"),
        ("success_url", success.as_str()),
        ("cancel_url", cancel.as_str()),
        ("client_reference_id", user.id.as_str()),
        ("metadata[plan]", body.plan.as_str()),
        ("subscription_data[metadata][plan]", body.plan.as_str()),
        ("subscription_data[metadata][user_id]", user.id.as_str()),
        // The Stripe account is shared with another product: mark what is ours.
        ("metadata[product]", "trased"),
        ("subscription_data[metadata][product]", "trased"),
        ("allow_promotion_codes", "true"),
    ];
    // The customer is created by us, tagged as ours, before the checkout. The Stripe
    // account is shared with another product, and this tag is how each tells its
    // customers from the other's.
    // A stored customer id is only good on the Stripe account it was made in. If the
    // account behind our key has changed, or the customer was deleted, start a new one.
    let stored = match user.stripe_customer_id.clone() {
        Some(id) => match customer_exists(&stripe.secret_key, &id).await {
            Ok(true) => Some(id),
            Ok(false) => {
                tracing::warn!(user = user.id, "stored Stripe customer is not on this account; creating a new one");
                None
            }
            Err(e) => return server_error(e),
        },
        None => None,
    };
    let customer = match stored {
        Some(id) => id,
        None => {
            let made = stripe_post(&stripe.secret_key, "/customers", &[("email", user.email.as_str()), ("metadata[product]", "trased"), ("metadata[user_id]", user.id.as_str())]).await;
            let id = match made.as_ref().map(|c| c["id"].as_str()) {
                Ok(Some(id)) => id.to_string(),
                Ok(None) => return server_error(anyhow::anyhow!("Stripe returned a customer without an id")),
                Err(_) => return server_error(made.unwrap_err()),
            };
            if let Err(e) = db::users::set_stripe(&state.db, &user.id, Some(&id), None).await {
                return server_error(e);
            }
            id
        }
    };
    form.push(("customer", customer.as_str()));
    // The Stripe account's own branding is another product's, so the page says whose checkout this is.
    let icon = format!("{site}/apple-touch-icon.png");
    let mut branded = form.clone();
    branded.extend([
        ("branding_settings[display_name]", "Trased"),
        ("branding_settings[icon][type]", "url"),
        ("branding_settings[icon][url]", icon.as_str()),
        ("branding_settings[background_color]", "#000000"),
        ("branding_settings[button_color]", "#ffffff"),
        ("branding_settings[border_style]", "rectangular"),
    ]);
    let session = match stripe_post_as(&stripe.secret_key, "/checkout/sessions", &branded, Some(BRANDING_VERSION)).await {
        Ok(session) => Ok(session),
        // Never lose a sale to a styling option: without it the page still works, under the account's name.
        Err(e) => {
            tracing::warn!(error = format!("{e:#}"), "checkout could not be branded; opening it unbranded");
            stripe_post(&stripe.secret_key, "/checkout/sessions", &form).await
        }
    };
    match session {
        Ok(session) => Json(json!({ "url": session["url"] })).into_response(),
        Err(e) => server_error(e),
    }
}

/// POST /api/billing/create-portal-session
pub async fn portal(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let user = match user(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some(stripe) = &state.config.stripe else { return error(StatusCode::SERVICE_UNAVAILABLE, "Paid plans aren't open yet") };
    let Some(customer) = user.stripe_customer_id.as_deref() else { return error(StatusCode::BAD_REQUEST, "There is no subscription to manage yet") };
    let back = format!("{}/dashboard", state.config.site_url.trim_end_matches('/'));
    match stripe_post(&stripe.secret_key, "/billing_portal/sessions", &[("customer", customer), ("return_url", back.as_str())]).await {
        Ok(session) => Json(json!({ "url": session["url"] })).into_response(),
        Err(e) => server_error(e),
    }
}

/// Checks a `Stripe-Signature` header (`t=<unix>,v1=<hex hmac>`) against the raw body.
pub fn signature_ok(payload: &[u8], header: &str, secret: &str, now: i64) -> bool {
    let (mut timestamp, mut signatures) = (None, Vec::new());
    for part in header.split(',') {
        match part.trim().split_once('=') {
            Some(("t", v)) => timestamp = v.parse::<i64>().ok(),
            Some(("v1", v)) => signatures.push(v),
            _ => {}
        }
    }
    let Some(t) = timestamp.filter(|t| (now - t).abs() <= TOLERANCE_SECONDS) else { return false };
    signatures.iter().any(|sig| {
        let Ok(expected) = hex::decode(sig) else { return false };
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC takes any key length");
        mac.update(t.to_string().as_bytes());
        mac.update(b".");
        mac.update(payload);
        mac.verify_slice(&expected).is_ok()
    })
}

/// POST /api/webhooks/stripe
pub async fn webhook(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> StatusCode {
    let Some(stripe) = &state.config.stripe else { return StatusCode::SERVICE_UNAVAILABLE };
    let Some(secret) = stripe.webhook_secret.as_deref() else { return StatusCode::SERVICE_UNAVAILABLE };
    let header = headers.get("stripe-signature").and_then(|v| v.to_str().ok()).unwrap_or_default();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    if !signature_ok(&body, header, secret, now) {
        return StatusCode::BAD_REQUEST;
    }
    let Ok(event) = serde_json::from_slice::<Value>(&body) else { return StatusCode::BAD_REQUEST };
    match apply(&state, stripe, &event).await {
        Ok(()) => StatusCode::OK,
        Err(e) => {
            // A 500 makes Stripe send the event again later.
            tracing::error!(error = format!("{e:#}"), kind = event["type"].as_str().unwrap_or(""), "Stripe event not applied");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

/// Brings a user's plan in line with what Stripe says happened.
async fn apply(state: &AppState, stripe: &StripeConfig, event: &Value) -> anyhow::Result<()> {
    let object = &event["data"]["object"];
    match event["type"].as_str().unwrap_or("") {
        "checkout.session.completed" => {
            // Checkouts for the other product on this Stripe account arrive here too.
            if object["metadata"]["product"].as_str() != Some("trased") {
                return Ok(());
            }
            let (Some(user_id), Some(plan)) = (object["client_reference_id"].as_str(), object["metadata"]["plan"].as_str()) else { return Ok(()) };
            db::users::set_stripe(&state.db, user_id, object["customer"].as_str(), object["subscription"].as_str()).await?;
            db::users::set_plan(&state.db, user_id, plans::get(plan).id).await?;
            tracing::info!(user = user_id, plan, "plan started");
        }
        kind @ ("customer.subscription.updated" | "customer.subscription.deleted") => {
            let Some(customer) = object["customer"].as_str() else { return Ok(()) };
            let Some(user) = db::users::by_stripe_customer(&state.db, customer).await? else { return Ok(()) };
            let live = kind.ends_with("updated") && matches!(object["status"].as_str(), Some("active" | "trialing" | "past_due"));
            let plan = if live {
                let price = object["items"]["data"][0]["price"]["id"].as_str().unwrap_or("");
                stripe.plan_of_price(price).or(object["metadata"]["plan"].as_str()).map(|p| plans::get(p).id).unwrap_or("free")
            } else {
                "free"
            };
            db::users::set_plan(&state.db, &user.id, plan).await?;
            tracing::info!(user = user.id, plan, "plan changed");
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sign(payload: &[u8], secret: &str, t: i64) -> String {
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(format!("{t}.").as_bytes());
        mac.update(payload);
        format!("t={t},v1={}", hex::encode(mac.finalize().into_bytes()))
    }

    #[test]
    fn accepts_only_a_fresh_signature_from_the_right_secret() {
        let (body, now) = (br#"{"type":"x"}"#, 1_800_000_000);
        assert!(signature_ok(body, &sign(body, "whsec_a", now), "whsec_a", now));
        assert!(!signature_ok(body, &sign(body, "whsec_b", now), "whsec_a", now), "wrong secret");
        assert!(!signature_ok(b"{}", &sign(body, "whsec_a", now), "whsec_a", now), "changed body");
        assert!(!signature_ok(body, &sign(body, "whsec_a", now - 3600), "whsec_a", now), "old timestamp");
        assert!(!signature_ok(body, "nonsense", "whsec_a", now));
    }
}
