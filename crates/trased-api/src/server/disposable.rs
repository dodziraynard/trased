//! Throwaway email addresses are refused at sign-up: one person with a disposable mailbox
//! is as many free accounts as they care to make.
//!
//! Two lists are built in. `disposable-domains.txt` is the community list (CC0), refreshed with
//! `scripts/update-disposable-domains.sh`. `disposable-domains-own.txt` is ours, for what we see
//! ourselves. An entry covers the domain and every subdomain of it.

use std::collections::HashSet;
use std::sync::OnceLock;

const COMMUNITY: &str = include_str!("../../assets/disposable-domains.txt");
const OWN: &str = include_str!("../../assets/disposable-domains-own.txt");

fn listed() -> &'static HashSet<&'static str> {
    static LIST: OnceLock<HashSet<&'static str>> = OnceLock::new();
    LIST.get_or_init(|| {
        COMMUNITY
            .lines()
            .chain(OWN.lines())
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#') && line.contains('.'))
            .collect()
    })
}

/// Whether an address is on a disposable domain. Takes the whole address, lowercased or not.
pub fn is_disposable(email: &str) -> bool {
    let Some((_, domain)) = email.rsplit_once('@') else { return false };
    let domain = domain.trim().trim_end_matches('.').to_lowercase();
    let list = listed();
    // The domain itself, then each parent, stopping before the last label alone.
    let mut rest = domain.as_str();
    loop {
        if !rest.contains('.') {
            return false;
        }
        if list.contains(rest) {
            return true;
        }
        match rest.split_once('.') {
            Some((_, parent)) => rest = parent,
            None => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_loaded() {
        assert!(listed().len() > 5000);
        assert!(listed().contains("dpdns.org"));
    }

    #[test]
    fn throwaway_addresses_are_caught() {
        for email in ["a@mailinator.com", "A@Mailinator.COM", "x@guerrillamail.com", "tr1215@gzx1214.dpdns.org", "x@anything.new.dpdns.org", "x@sub.mailinator.com", "x@dpdns.org."] {
            assert!(is_disposable(email), "{email}");
        }
    }

    #[test]
    fn ordinary_addresses_pass() {
        for email in ["dana@gmail.com", "dana@acme.test", "founders@trased.dev", "x@outlook.com", "x@proton.me", "x@icloud.com", "x@mail.acme.co.uk", "x@notdpdns.org", "x@org", "nonsense"] {
            assert!(!is_disposable(email), "{email}");
        }
    }
}
