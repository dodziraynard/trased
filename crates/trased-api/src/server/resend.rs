use serde::Serialize;

const RESEND_API_BASE: &str = "https://api.resend.com";

#[derive(Serialize)]
struct SendEmailBody<'a> {
    from: &'a str,
    to: [&'a str; 1],
    subject: &'a str,
    html: &'a str,
}

pub async fn send_email(api_key: &str, from: &str, to: &str, subject: &str, html: &str) -> anyhow::Result<()> {
    let body = SendEmailBody { from, to: [to], subject, html };
    let res = reqwest::Client::new()
        .post(format!("{RESEND_API_BASE}/emails"))
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .await?;

    let status = res.status();
    if !status.is_success() {
        let text = res.text().await.unwrap_or_default();
        anyhow::bail!("Resend send-email failed ({status}): {text}");
    }
    Ok(())
}
