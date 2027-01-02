//! Matches a connection against the entries of `[sandbox.network]`.

use std::net::IpAddr;
use std::sync::Arc;

use assistant_core::types::sandbox_network::{NetworkHost, SandboxNetworkConfig};

/// What a port of a listed host speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Transport {
    Https,
    Http,
}

/// The hosts one organization lists.
#[derive(Debug, Clone)]
pub(super) struct Hosts(pub(super) Arc<SandboxNetworkConfig>);

impl Hosts {
    /// `None` when no entry opens `port` of `host`.
    pub(super) fn transport(&self, host: &str, port: u16) -> Option<Transport> {
        let mut found = None;
        for entry in self.entries(host) {
            if entry.https_ports.contains(&port) {
                // Where two entries disagree, the stricter one holds.
                return Some(Transport::Https);
            }
            if entry.http_ports.contains(&port) {
                found = Some(Transport::Http);
            }
        }
        found
    }

    /// Whether an entry that opens `port` of `host` lets it be private.
    pub(super) fn private(&self, host: &str, port: u16) -> bool {
        self.opening(host, port).any(|entry| entry.private)
    }

    /// Whether an entry that opens `port` of `host` has a secret.
    pub(super) fn has_secrets(&self, host: &str, port: u16) -> bool {
        self.opening(host, port)
            .any(|entry| !entry.secrets.is_empty())
    }

    /// The entries that list `host` and open `port`.
    fn opening<'a>(&'a self, host: &str, port: u16) -> impl Iterator<Item = &'a NetworkHost> {
        self.entries(host).filter(move |entry| {
            entry.https_ports.contains(&port) || entry.http_ports.contains(&port)
        })
    }

    /// The entries that list `host`.
    fn entries<'a>(&'a self, host: &str) -> impl Iterator<Item = &'a NetworkHost> {
        let host = normalize(host);
        self.0
            .hosts
            .iter()
            .filter(move |entry| lists(&entry.host, &host))
    }
}

/// The engine's pattern for `port` of an entry's host.
pub(super) fn pattern(host: &str, port: u16) -> String {
    match normalize(host) {
        address if address.contains(':') => format!("[{address}]:{port}"),
        host => format!("{host}:{port}"),
    }
}

/// One spelling for a host: lower case, no trailing dot or brackets, and an IP
/// address as Rust writes it. Other spellings of an address stay as they are,
/// so they match no entry.
fn normalize(host: &str) -> String {
    let host = host
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(host);
    let host = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
    match host.parse::<IpAddr>() {
        Ok(address) => address.to_canonical().to_string(),
        Err(_) => host,
    }
}

/// Whether the entry's host, a name, address or `*.` pattern, is `host`.
fn lists(entry: &str, host: &str) -> bool {
    let Some(suffix) = entry.strip_prefix("*.") else {
        return normalize(entry) == host;
    };
    // At least one whole label before the suffix.
    host.strip_suffix(suffix)
        .and_then(|rest| rest.strip_suffix('.'))
        .is_some_and(|labels| {
            labels.split('.').all(|label| {
                !label.is_empty()
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            })
        })
}

#[cfg(test)]
pub(super) mod tests {
    use assistant_core::types::sandbox_network::OrgSandboxConfig;

    use super::*;

    /// The hosts of `toml`, a list of `[[network.hosts]]` entries.
    pub(in crate::network) fn hosts(toml: &str) -> Hosts {
        let config: OrgSandboxConfig = toml::from_str(toml).expect("a valid configuration");
        Hosts(Arc::new(config.network))
    }

    const LISTED: &str = r#"
[[network.hosts]]
host = "API.example.test"

[[network.hosts]]
host = "*.wild.example.test"

[[network.hosts]]
host = "127.0.0.1"
private = true
http_ports = [8123]

[[network.hosts]]
host = "0:0:0:0:0:0:0:1"
private = true

[[network.hosts]]
host = "both.example.test"
http_ports = [443]

[[network.hosts]]
host = "both.example.test"
"#;

    #[test]
    fn a_host_is_reachable_on_the_ports_its_entry_names() {
        let hosts = hosts(LISTED);
        for (host, port, expected) in [
            ("api.example.test", 443, Some(Transport::Https)),
            ("Api.Example.Test.", 443, Some(Transport::Https)),
            ("api.example.test", 80, None),
            ("api.example.test", 8443, None),
            ("other.example.test", 443, None),
            ("a.wild.example.test", 443, Some(Transport::Https)),
            ("b.a.wild.example.test", 443, Some(Transport::Https)),
            ("127.0.0.1", 8123, Some(Transport::Http)),
            ("127.0.0.1", 443, None),
            ("::1", 443, Some(Transport::Https)),
            ("[::1]", 443, Some(Transport::Https)),
            // Named both ways by two entries: the stricter one holds.
            ("both.example.test", 443, Some(Transport::Https)),
        ] {
            assert_eq!(hosts.transport(host, port), expected, "{host}:{port}");
        }
    }

    #[test]
    fn a_name_that_only_resembles_a_listed_one_is_not_it() {
        let hosts = hosts(LISTED);
        for host in [
            "wild.example.test",
            ".wild.example.test",
            "evilwild.example.test",
            "a/b.wild.example.test",
            "a..wild.example.test",
            "api.example.test..",
            "api.example.test.evil",
            "api.example.test%1",
            "user@api.example.test",
            // Other spellings of a listed address.
            "0x7f.1",
            "2130706433",
            "127.1",
        ] {
            assert_eq!(hosts.transport(host, 443), None, "{host}");
            assert_eq!(hosts.transport(host, 8123), None, "{host}");
        }
    }

    #[test]
    fn private_holds_for_the_entrys_own_host_and_ports() {
        let hosts = hosts(LISTED);
        assert!(hosts.private("127.0.0.1", 8123));
        assert!(hosts.private("::1", 443));
        assert!(!hosts.private("127.0.0.1", 443));
        assert!(!hosts.private("api.example.test", 443));
        assert!(!hosts.private("other.example.test", 443));
    }
}
