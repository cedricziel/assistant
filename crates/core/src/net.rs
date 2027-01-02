//! Tells private network addresses from public ones.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

const DNS_TIMEOUT: Duration = Duration::from_secs(2);

/// Where a host leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostClass {
    Public,
    /// At least one of its addresses is private.
    Private,
    /// It did not resolve in time.
    Unknown,
}

/// Classify `host`, a name or an IP address (IPv6 with or without brackets).
pub async fn classify_host(host: &str, port: u16) -> HostClass {
    match resolve_host(host, port).await {
        None => HostClass::Unknown,
        Some(addresses) if addresses.iter().any(|a| is_private(a.ip())) => HostClass::Private,
        Some(_) => HostClass::Public,
    }
}

/// The addresses of `host`, a name or an IP address (IPv6 with or without
/// brackets). `None` if it did not resolve in time.
pub async fn resolve_host(host: &str, port: u16) -> Option<Vec<SocketAddr>> {
    let host = host.trim_matches(['[', ']']);
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Some(vec![SocketAddr::new(ip, port)]);
    }
    let lookup = tokio::time::timeout(DNS_TIMEOUT, tokio::net::lookup_host((host, port))).await;
    let addresses: Vec<_> = lookup.ok()?.ok()?.collect();
    (!addresses.is_empty()).then_some(addresses)
}

/// Loopback, private, link-local, unique-local, unspecified or CGNAT.
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || (v4.octets()[0] == 100 && (64..128).contains(&v4.octets()[1]))
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_private(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn addresses_are_classified_without_a_lookup() {
        for (host, class) in [
            ("127.0.0.1", HostClass::Private),
            ("10.1.2.3", HostClass::Private),
            ("169.254.169.254", HostClass::Private),
            ("100.64.0.1", HostClass::Private),
            ("0.0.0.0", HostClass::Private),
            ("[::1]", HostClass::Private),
            ("fd00::1", HostClass::Private),
            ("::ffff:192.168.0.1", HostClass::Private),
            ("93.184.215.14", HostClass::Public),
            ("2606:2800:21f:cb07:6820:80da:af6b:8b2c", HostClass::Public),
        ] {
            assert_eq!(classify_host(host, 80).await, class, "{host}");
        }
    }

    #[tokio::test]
    async fn names_are_resolved() {
        assert_eq!(classify_host("localhost", 80).await, HostClass::Private);
        assert_eq!(
            classify_host("does-not-exist.invalid", 80).await,
            HostClass::Unknown
        );
    }
}
