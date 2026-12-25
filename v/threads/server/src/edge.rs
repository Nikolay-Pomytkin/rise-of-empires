//! Who is in front of the server: whether an address is one of
//! Cloudflare's own, which is how the server tells a request Cloudflare
//! passed on from one that only says so.
//!
//! Cloudflare publishes the addresses its proxy reaches a server from
//! (<https://www.cloudflare.com/ips/>), and they change seldom. A range it
//! adds later and this list lacks only costs its visitors their own share
//! of each limit (they are counted together, under Cloudflare's address),
//! and, with `CLOUDFLARE_ONLY`, turns them away: check the list against the
//! page when Cloudflare says it has changed.

use std::net::IpAddr;

/// Cloudflare's IPv4 ranges, as published on 2026-12-10.
const V4: [&str; 15] = [
    "173.245.48.0/20",
    "103.21.244.0/22",
    "103.22.200.0/22",
    "103.31.4.0/22",
    "141.101.64.0/18",
    "108.162.192.0/18",
    "190.93.240.0/20",
    "188.114.96.0/20",
    "197.234.240.0/22",
    "198.41.128.0/17",
    "162.158.0.0/15",
    "104.16.0.0/13",
    "104.24.0.0/14",
    "172.64.0.0/13",
    "131.0.72.0/22",
];

/// Its IPv6 ranges, as published the same day.
const V6: [&str; 7] = [
    "2400:cb00::/32",
    "2606:4700::/32",
    "2803:f800::/32",
    "2405:b500::/32",
    "2405:8100::/32",
    "2a06:98c0::/29",
    "2c0f:f248::/32",
];

/// A range of addresses: those sharing the first `bits` bits of `start`.
fn range(text: &str) -> Option<(IpAddr, u32)> {
    let (start, bits) = text.split_once('/')?;
    Some((start.parse().ok()?, bits.parse().ok()?))
}

/// Whether `address` is within `bits` bits of `start`. Never, between an
/// IPv4 and an IPv6 address.
fn within(address: IpAddr, start: IpAddr, bits: u32) -> bool {
    match (address, start) {
        (IpAddr::V4(address), IpAddr::V4(start)) => {
            let mask = u32::MAX.checked_shl(32 - bits.min(32)).unwrap_or(0);
            u32::from(address) & mask == u32::from(start) & mask
        }
        (IpAddr::V6(address), IpAddr::V6(start)) => {
            let mask = u128::MAX.checked_shl(128 - bits.min(128)).unwrap_or(0);
            u128::from(address) & mask == u128::from(start) & mask
        }
        _ => false,
    }
}

/// Whether `address` is one Cloudflare's proxy reaches a server from.
pub fn is_cloudflare(address: IpAddr) -> bool {
    // An IPv4 address written as an IPv6 one is the IPv4 address.
    let address = address.to_canonical();
    V4.iter()
        .chain(&V6)
        .filter_map(|text| range(text))
        .any(|(start, bits)| within(address, start, bits))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn every_range_listed_can_be_read() {
        for text in V4.iter().chain(&V6) {
            let (start, bits) = range(text).unwrap_or_else(|| panic!("{text}"));
            assert!(bits > 0 && bits <= if start.is_ipv4() { 32 } else { 128 });
            assert!(is_cloudflare(start), "{text}");
        }
    }

    #[test]
    fn cloudflare_s_addresses_are_told_from_everyone_else_s() {
        for inside in [
            "173.245.48.0",
            "173.245.63.255",
            "172.70.1.1",
            "104.21.33.54",
            "162.159.255.255",
            "2606:4700::1",
            "2a06:98c7:ffff::1",
            "::ffff:172.70.1.1",
        ] {
            assert!(is_cloudflare(address(inside)), "{inside}");
        }
        for outside in [
            "173.245.47.255",
            "173.245.64.0",
            "172.72.0.0",
            "203.0.113.7",
            "10.0.0.9",
            "127.0.0.1",
            "0.0.0.0",
            "2606:4701::1",
            "2a06:98c8::1",
            "2001:db8::7",
            "::1",
            "::ffff:203.0.113.7",
        ] {
            assert!(!is_cloudflare(address(outside)), "{outside}");
        }
    }
}
