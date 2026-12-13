//! Hosts that serve ads and trackers. With `block_ads` on, a session never
//! requests anything from them: pages load faster and screenshots come out
//! without ad slots filled.
//!
//! Short on purpose: the big networks, by domain. Consent managers are not
//! here; they are handled by the cookie-banner pass.

pub const HOSTS: &[&str] = &[
    // Google
    "doubleclick.net", "googlesyndication.com", "googleadservices.com", "google-analytics.com", "googletagmanager.com",
    "googletagservices.com", "adservice.google.com", "pagead2.googlesyndication.com", "imasdk.googleapis.com",
    // Meta, X, LinkedIn, TikTok, Snap, Pinterest, Reddit
    "connect.facebook.net", "facebook.com/tr", "analytics.twitter.com", "ads-twitter.com", "static.ads-twitter.com",
    "px.ads.linkedin.com", "snap.licdn.com", "analytics.tiktok.com", "sc-static.net", "tr.snapchat.com", "ct.pinterest.com",
    "alb.reddit.com", "redditstatic.com/ads",
    // Ad exchanges and networks
    "amazon-adsystem.com", "adnxs.com", "adsrvr.org", "criteo.com", "criteo.net", "rubiconproject.com", "pubmatic.com",
    "openx.net", "casalemedia.com", "indexww.com", "taboola.com", "outbrain.com", "smartadserver.com", "adform.net",
    "bidswitch.net", "3lift.com", "sharethrough.com", "teads.tv", "moatads.com", "adsafeprotected.com", "doubleverify.com",
    "media.net", "yieldmo.com", "gumgum.com", "33across.com", "lijit.com", "sovrn.com", "advertising.com", "adroll.com",
    "quantserve.com", "scorecardresearch.com", "zemanta.com", "mgid.com", "revcontent.com", "bing.com/action", "bat.bing.com",
    "ads.yahoo.com", "permutive.com", "permutive.app", "id5-sync.com", "liveramp.com", "rlcdn.com", "crwdcntrl.net",
    "bluekai.com", "demdex.net", "everesttech.net", "omtrdc.net", "2o7.net", "krxd.net", "tapad.com", "agkn.com",
    // Analytics and session recording
    "hotjar.com", "hotjar.io", "fullstory.com", "mouseflow.com", "clarity.ms", "segment.io", "cdn.segment.com",
    "mixpanel.com", "amplitude.com", "heap.io", "heapanalytics.com", "chartbeat.com", "chartbeat.net", "parsely.com",
    "newrelic.com", "nr-data.net", "optimizely.com", "branch.io", "appsflyer.com", "adjust.com", "kochava.com",
    "matomo.cloud", "plausible.io/api/event", "stats.wp.com", "pixel.wp.com", "sentry-cdn.com", "bugsnag.com",
];

/// The list as URL patterns for `Network.setBlockedURLs`: each host and its
/// subdomains, on any port. An entry with a path blocks that path and below.
pub fn patterns() -> Vec<String> {
    let mut out = Vec::with_capacity(HOSTS.len() * 4);
    for entry in HOSTS {
        match entry.split_once('/') {
            Some((host, path)) => {
                out.push(format!("*://{host}/{path}*"));
                out.push(format!("*://*.{host}/{path}*"));
            }
            None => {
                for prefix in ["", "*."] {
                    out.push(format!("*://{prefix}{entry}/*"));
                    out.push(format!("*://{prefix}{entry}:*"));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::patterns;

    #[test]
    fn patterns_cover_a_domain_and_its_subdomains() {
        let p = patterns();
        assert!(p.contains(&"*://doubleclick.net/*".to_string()));
        assert!(p.contains(&"*://*.doubleclick.net/*".to_string()));
        // A host with a path keeps the path as a prefix.
        assert!(p.contains(&"*://facebook.com/tr*".to_string()));
    }
}
