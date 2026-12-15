//! Which addresses a session may open. Private and loopback ranges are off
//! limits so a session can't be pointed at the host or its neighbours. This is
//! the check at the door; the browser containers' network enforces the same
//! rule for everything a page then loads.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use reqwest::Url;

fn private_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || (o[0] == 100 && (64..128).contains(&o[1])) // carrier-grade NAT
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // protocol assignments
        || o[0] >= 240
}

fn private_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return private_v4(v4);
    }
    let first = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (first & 0xfe00) == 0xfc00 // unique local
        || (first & 0xffc0) == 0xfe80 // link local
}

pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => private_v4(v4),
        IpAddr::V6(v6) => private_v6(v6),
    }
}

/// Parses `raw` and checks a session may open it. The error is safe to show the caller.
pub async fn check_url(raw: &str, allow_private: bool) -> Result<Url, String> {
    check(raw, allow_private).await.map(|(url, _)| url)
}

/// As `check_url`, with the address the host was found at, to connect to that address and no
/// other (None when private addresses are allowed and the host was not looked up).
pub async fn check(raw: &str, allow_private: bool) -> Result<(Url, Option<std::net::SocketAddr>), String> {
    let url = Url::parse(raw.trim()).map_err(|_| "Enter a full URL, starting with https://".to_string())?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err("Only http and https URLs can be opened".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("URLs with a username or password in them can't be opened".into());
    }
    let Some(host) = url.host_str() else { return Err("The URL has no host".into()) };
    if allow_private {
        return Ok((url, None));
    }
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs: Vec<_> = tokio::net::lookup_host((host.trim_matches(['[', ']']), port))
        .await
        .map_err(|_| format!("{host} could not be found"))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("{host} could not be found"));
    }
    if addrs.iter().any(|a| is_private(a.ip())) {
        return Err("Private and local addresses can't be opened".into());
    }
    Ok((url, addrs.first().copied()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_ranges() {
        for ip in ["127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.1.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "::1", "fd00::1", "fe80::1", "::ffff:10.0.0.1"] {
            assert!(is_private(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "93.184.216.34", "2606:4700:4700::1111"] {
            assert!(!is_private(ip.parse().unwrap()), "{ip}");
        }
    }

    #[tokio::test]
    async fn rejects_bad_urls() {
        assert!(check_url("file:///etc/passwd", false).await.is_err());
        assert!(check_url("javascript:alert(1)", false).await.is_err());
        assert!(check_url("http://127.0.0.1:8000/", false).await.is_err());
        assert!(check_url("http://[::1]/", false).await.is_err());
        assert!(check_url("https://user:pw@example.com/", false).await.is_err());
        assert!(check_url("http://127.0.0.1:8000/", true).await.is_ok());
    }
}
