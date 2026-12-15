//! The way out of the container for everything the leased Chrome loads.
//!
//! Chrome is started with this as its only proxy, so every connection a page makes, whoever is
//! driving the browser, is asked for here first: the name is looked up here, and a connection is
//! made only to an address on the public internet. Loopback, this container's neighbours, the
//! host and every other private range are refused. Nothing a DevTools client can send changes
//! what this process does.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use fast_socks5::server::Socks5ServerProtocol;
use fast_socks5::util::target_addr::TargetAddr;
use fast_socks5::{ReplyError, Socks5Command};
use tokio::net::{TcpListener, TcpStream};

/// Where Chrome is told to send its traffic. Loopback only.
pub const PORT: u16 = 7401;

const LOOKUP: Duration = Duration::from_secs(10);
const CONNECT: Duration = Duration::from_secs(10);

/// What the guard lets through besides public addresses.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Rules {
    /// `host:port` pairs that may be reached though they are private. For testing against a server on this machine.
    pub allow: Vec<(String, u16)>,
}

impl Rules {
    /// Parses `BROWSERD_EGRESS_ALLOW`: comma-separated `host:port` entries.
    pub fn parse(spec: &str) -> anyhow::Result<Rules> {
        let mut allow = Vec::new();
        for entry in spec.split(',').map(str::trim).filter(|e| !e.is_empty()) {
            let (host, port) = entry.rsplit_once(':').ok_or_else(|| anyhow::anyhow!("bad BROWSERD_EGRESS_ALLOW entry {entry:?}: expected host:port"))?;
            let host = host.trim_matches(['[', ']']).to_ascii_lowercase();
            anyhow::ensure!(!host.is_empty(), "bad BROWSERD_EGRESS_ALLOW entry {entry:?}: no host");
            allow.push((host, port.parse().map_err(|_| anyhow::anyhow!("bad BROWSERD_EGRESS_ALLOW entry {entry:?}: bad port"))?));
        }
        Ok(Rules { allow })
    }

    fn allows(&self, host: &str, port: u16) -> bool {
        let host = host.trim_matches(['[', ']']).to_ascii_lowercase();
        self.allow.iter().any(|(h, p)| *h == host && *p == port)
    }

    /// The addresses a connection to `host:port` may be made to, given what the name resolved to.
    /// None when it may not be made at all.
    pub fn admit(&self, host: &str, port: u16, resolved: &[SocketAddr]) -> Option<Vec<SocketAddr>> {
        if resolved.is_empty() {
            return None;
        }
        if self.allows(host, port) {
            return Some(resolved.to_vec());
        }
        // One private address among them is enough to refuse: a name that answers both ways is not to be trusted with either.
        if resolved.iter().any(|a| is_private(a.ip())) {
            return None;
        }
        Some(resolved.to_vec())
    }
}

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
        || o[0] == 0 // "this network"
        || o[0] >= 240
}

fn private_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return private_v4(v4);
    }
    if ip.is_loopback() || ip.is_unspecified() {
        return true;
    }
    let s = ip.segments();
    // The older ways of writing an IPv4 address inside an IPv6 one: ::a.b.c.d and the 64:ff9b::/96 translation prefix.
    if s[..6] == [0, 0, 0, 0, 0, 0] || (s[0] == 0x64 && s[1] == 0xff9b && s[2..6] == [0, 0, 0, 0]) {
        let o = ip.octets();
        return private_v4(Ipv4Addr::new(o[12], o[13], o[14], o[15]));
    }
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (s[0] & 0xfe00) == 0xfc00 // unique local
        || (s[0] & 0xffc0) == 0xfe80 // link local
}

/// The same ranges `trased-api` refuses at the door (`browser/net.rs`).
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => private_v4(v4),
        IpAddr::V6(v6) => private_v6(v6),
    }
}

/// Answers connections from Chrome for the life of the daemon.
pub async fn serve(listener: TcpListener, rules: Arc<Rules>) {
    loop {
        match listener.accept().await {
            Ok((socket, _)) => {
                let rules = rules.clone();
                tokio::spawn(async move {
                    if let Err(e) = connect(socket, &rules).await {
                        tracing::debug!(error = %e, "connection through the guard ended");
                    }
                });
            }
            Err(e) => {
                tracing::warn!(error = %e, "the guard could not accept a connection");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
}

async fn connect(socket: TcpStream, rules: &Rules) -> anyhow::Result<()> {
    let (proto, command, target) = Socks5ServerProtocol::accept_no_auth(socket).await?.read_command().await?;
    if command != Socks5Command::TCPConnect {
        proto.reply_error(&ReplyError::CommandNotSupported).await?;
        return Ok(());
    }
    let (host, port, resolved) = match &target {
        TargetAddr::Ip(addr) => (addr.ip().to_string(), addr.port(), vec![*addr]),
        TargetAddr::Domain(name, port) => {
            let found = tokio::time::timeout(LOOKUP, tokio::net::lookup_host((name.as_str(), *port))).await;
            let addrs: Vec<SocketAddr> = match found {
                Ok(Ok(addrs)) => addrs.collect(),
                _ => Vec::new(),
            };
            (name.clone(), *port, addrs)
        }
    };
    if resolved.is_empty() {
        proto.reply_error(&ReplyError::HostUnreachable).await?;
        return Ok(());
    }
    let Some(mut admitted) = rules.admit(&host, port, &resolved) else {
        tracing::info!(host, port, "refused: a private or local address");
        proto.reply_error(&ReplyError::ConnectionNotAllowed).await?;
        return Ok(());
    };
    // IPv4 first: a container often has no way out over IPv6.
    admitted.sort_by_key(|a| a.is_ipv6());
    let mut outbound = None;
    for addr in admitted {
        if let Ok(Ok(stream)) = tokio::time::timeout(CONNECT, TcpStream::connect(addr)).await {
            outbound = Some((stream, addr));
            break;
        }
    }
    let Some((mut outbound, addr)) = outbound else {
        proto.reply_error(&ReplyError::HostUnreachable).await?;
        return Ok(());
    };
    let _ = outbound.set_nodelay(true);
    let mut inner = proto.reply_success(addr).await?;
    let _ = tokio::io::copy_bidirectional(&mut inner, &mut outbound).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ip: &str, port: u16) -> SocketAddr {
        SocketAddr::new(ip.parse().unwrap(), port)
    }

    #[test]
    fn private_and_local_ranges_are_private() {
        for ip in ["127.0.0.1", "10.1.2.3", "172.16.0.1", "172.17.0.1", "192.168.1.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "::1", "::", "fd00::1", "fe80::1", "::ffff:10.0.0.1", "::127.0.0.1", "64:ff9b::a00:1"] {
            assert!(is_private(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "93.184.216.34", "2606:4700:4700::1111", "64:ff9b::101:101"] {
            assert!(!is_private(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn only_public_addresses_are_admitted() {
        let rules = Rules::default();
        assert!(rules.admit("example.com", 443, &[at("93.184.216.34", 443)]).is_some());
        assert!(rules.admit("127.0.0.1", 7400, &[at("127.0.0.1", 7400)]).is_none(), "this container's own daemon");
        assert!(rules.admit("browser-2", 7400, &[at("172.18.0.5", 7400)]).is_none(), "a neighbour by name");
        assert!(rules.admit("metadata", 80, &[at("169.254.169.254", 80)]).is_none());
        assert!(rules.admit("nowhere.invalid", 80, &[]).is_none(), "a name that does not resolve");
    }

    #[test]
    fn a_name_that_answers_with_a_private_address_among_public_ones_is_refused() {
        let rules = Rules::default();
        assert!(rules.admit("rebind.example", 80, &[at("93.184.216.34", 80), at("10.0.0.5", 80)]).is_none());
    }

    #[test]
    fn an_allowed_pair_is_let_through_and_nothing_beside_it() {
        let rules = Rules::parse("172.17.0.1:8080, [::1]:9000").unwrap();
        assert!(rules.admit("172.17.0.1", 8080, &[at("172.17.0.1", 8080)]).is_some());
        assert!(rules.admit("172.17.0.1", 8081, &[at("172.17.0.1", 8081)]).is_none(), "another port on the same host");
        assert!(rules.admit("172.17.0.2", 8080, &[at("172.17.0.2", 8080)]).is_none(), "another host on the same port");
        assert!(rules.admit("::1", 9000, &[at("::1", 9000)]).is_some());
        assert!(Rules::parse("no-port").is_err());
        assert!(Rules::parse("host:notaport").is_err());
        assert_eq!(Rules::parse("").unwrap(), Rules::default());
    }
}
