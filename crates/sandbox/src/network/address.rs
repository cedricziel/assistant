//! Which addresses a listed host may resolve to.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Who may connect to an address, from the most open to the closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Reach {
    /// Any listed host.
    Public,
    /// Only a host its entry marks `private`.
    Private,
    /// No host.
    Never,
}

/// Cloud metadata and platform services that are not link-local.
const METADATA_V4: [Ipv4Addr; 3] = [
    // Alibaba Cloud.
    Ipv4Addr::new(100, 100, 100, 200),
    // Oracle Cloud.
    Ipv4Addr::new(192, 0, 0, 192),
    // Azure's wire server.
    Ipv4Addr::new(168, 63, 129, 16),
];
const METADATA_V6: [Ipv6Addr; 2] = [
    // AWS.
    Ipv6Addr::new(0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254),
    // Google Cloud.
    Ipv6Addr::new(0xfd20, 0x00ce, 0, 0, 0, 0, 0, 0x0254),
];

/// Judged here rather than left to the engine: it skips its check for a
/// `private` host, and misses some ranges.
pub(super) fn reach(address: IpAddr) -> Reach {
    match address {
        IpAddr::V4(v4) => reach_v4(v4),
        IpAddr::V6(v6) => reach_v6(v6),
    }
}

fn reach_v4(address: Ipv4Addr) -> Reach {
    let [a, b, c, _] = address.octets();
    let never = a == 0
        // Multicast and the broadcast address.
        || address.is_multicast()
        || address.is_broadcast()
        || address.is_link_local()
        || METADATA_V4.contains(&address);
    if never {
        return Reach::Never;
    }
    let private = address.is_loopback()
        || address.is_private()
        // Carrier-grade NAT, 100.64/10.
        || (a == 100 && (64..128).contains(&b))
        // IETF protocol assignments, documentation and the 6to4 relays.
        || (a == 192 && b == 0 && (c == 0 || c == 2))
        || (a == 192 && b == 88 && c == 99)
        // Benchmarking, 198.18/15, and documentation.
        || (a == 198 && (b == 18 || b == 19))
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113)
        // Reserved, 240/4.
        || a >= 240;
    if private {
        Reach::Private
    } else {
        Reach::Public
    }
}

fn reach_v6(address: Ipv6Addr) -> Reach {
    if let Some(v4) = address.to_ipv4_mapped() {
        return reach_v4(v4);
    }
    if address == Ipv6Addr::LOCALHOST {
        return Reach::Private;
    }
    let s = address.segments();
    let never = address.is_unspecified()
        || address.is_multicast()
        || address.is_unicast_link_local()
        || METADATA_V6.contains(&address)
        // NAT64 for local use: where the IPv4 address sits depends on the
        // network's prefix length.
        || s[..3] == [0x64, 0xff9b, 1];
    if never {
        return Reach::Never;
    }
    // Well-known NAT64 reaches the IPv4 address itself.
    if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        return reach_v4(embedded(s[6], s[7]));
    }
    // Global unicast is 2000::/3, less what is set aside inside it.
    let global = (s[0] & 0xe000) == 0x2000
        // IETF protocol assignments, 2001::/23, with Teredo and benchmarking.
        && !(s[0] == 0x2001 && s[1] < 0x0200)
        // Documentation.
        && !(s[0] == 0x2001 && s[1] == 0x0db8)
        && !(s[0] == 0x3fff && s[1] < 0x1000)
        // 6to4.
        && s[0] != 0x2002;
    let own = if global {
        Reach::Public
    } else {
        Reach::Private
    };
    // Addresses that tunnel or translate to an IPv4 address are no more open
    // than it is.
    let within = match s {
        // IPv4-compatible and IPv4-translated.
        [0, 0, 0, 0, 0, 0, high, low] | [0, 0, 0, 0, 0xffff, 0, high, low] => {
            reach_v4(embedded(high, low))
        }
        [0x2002, high, low, ..] => reach_v4(embedded(high, low)),
        // Teredo: the server, and the client with its bits inverted.
        [0x2001, 0, high, low, _, _, client_high, client_low] => {
            reach_v4(embedded(high, low)).max(reach_v4(embedded(!client_high, !client_low)))
        }
        _ => Reach::Public,
    };
    own.max(within)
}

fn embedded(high: u16, low: u16) -> Ipv4Addr {
    Ipv4Addr::from((u32::from(high) << 16) | u32::from(low))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn check(expected: Reach, addresses: &[&str]) {
        for address in addresses {
            let parsed: IpAddr = address.parse().expect("an address");
            assert_eq!(reach(parsed), expected, "{address}");
        }
    }

    #[test]
    fn ordinary_addresses_are_public() {
        check(
            Reach::Public,
            &[
                "93.184.215.14",
                "1.1.1.1",
                "100.63.255.255",
                "100.128.0.0",
                "172.15.255.255",
                "172.32.0.0",
                "192.0.1.1",
                "198.17.255.255",
                "198.20.0.0",
                "223.255.255.255",
                "2606:4700:4700::1111",
                "2001:200::1",
                "::ffff:93.184.215.14",
                "64:ff9b::93.184.215.14",
            ],
        );
    }

    #[test]
    fn addresses_of_a_private_network_or_none_need_the_opt_in() {
        check(
            Reach::Private,
            &[
                "127.0.0.1",
                "127.255.255.254",
                "10.0.0.1",
                "172.16.0.1",
                "172.31.255.255",
                "192.168.1.5",
                "100.64.0.1",
                "100.127.255.255",
                "192.0.0.8",
                "192.0.2.1",
                "192.88.99.1",
                "198.18.0.1",
                "198.19.255.255",
                "198.51.100.1",
                "203.0.113.1",
                "240.0.0.1",
                "::1",
                "fc00::1",
                "fd12:3456::1",
                "fec0::1",
                "100::1",
                "5f00::1",
                "4000::1",
                "2001:2::1",
                "2001:20::1",
                "2001:db8::1",
                "3fff::1",
            ],
        );
    }

    #[test]
    fn link_local_metadata_and_no_destination_are_closed_to_every_host() {
        check(
            Reach::Never,
            &[
                "169.254.0.1",
                "169.254.169.254",
                "169.254.170.2",
                "100.100.100.200",
                "192.0.0.192",
                "168.63.129.16",
                "fd00:ec2::254",
                "fd20:ce::254",
                "fe80::1",
                "febf::1",
                "0.0.0.0",
                "0.1.2.3",
                "224.0.0.1",
                "239.255.255.250",
                "255.255.255.255",
                "::",
                "ff02::1",
            ],
        );
    }

    #[test]
    fn an_ipv4_address_inside_an_ipv6_one_counts() {
        // IPv4-mapped and well-known NAT64 reach the IPv4 address itself.
        check(
            Reach::Private,
            &[
                "::ffff:127.0.0.1",
                "::ffff:10.0.0.1",
                "64:ff9b::192.168.1.1",
            ],
        );
        check(
            Reach::Never,
            &[
                "::ffff:169.254.169.254",
                "64:ff9b::169.254.169.254",
                "64:ff9b::100.100.100.200",
                // Compatible and translated.
                "::169.254.169.254",
                "::ffff:0:169.254.169.254",
                // 6to4: the address follows `2002:`.
                "2002:a9fe:a9fe::1",
                // Teredo: the server is in the second half of the prefix, and
                // the client is the last 32 bits, inverted.
                "2001:0:a9fe:a9fe:8000:ffff:a247:27f1",
                "2001:0:5db8:d70e:8000:ffff:5601:5601",
                // The local NAT64 prefix can hold the address in several
                // places, so all of it is closed.
                "64:ff9b:1::1",
                "64:ff9b:1:a9fe:a9:fe00::",
            ],
        );
        // Forms that only tunnel or translate are never public.
        check(
            Reach::Private,
            &[
                "::93.184.215.14",
                "::ffff:0:93.184.215.14",
                "2002:5db8:d70e::1",
                "2001:0:5db8:d70e:8000:ffff:a247:28f1",
            ],
        );
    }
}
