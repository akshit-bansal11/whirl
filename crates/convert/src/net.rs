//! The one rule of which addresses a website may lead to, for every system.

use std::net::{IpAddr, Ipv4Addr};

/// Whether an address is one of the public internet.
pub(crate) fn is_public(ip: IpAddr) -> bool {
    fn v4(ip: Ipv4Addr) -> bool {
        let [a, b, c, _] = ip.octets();
        !(a == 0
            || a == 10
            || a == 127
            || a >= 224
            || (a == 100 && (64..128).contains(&b))
            || (a == 169 && b == 254)
            || (a == 172 && (16..32).contains(&b))
            || (a == 192 && b == 0 && (c == 0 || c == 2))
            || (a == 192 && b == 168)
            || (a == 198 && (b == 18 || b == 19))
            // Set aside for documentation: nothing public answers there.
            || (a == 198 && b == 51 && c == 100)
            || (a == 203 && b == 0 && c == 113))
    }
    match ip {
        IpAddr::V4(ip) => v4(ip),
        IpAddr::V6(ip) => {
            let s = ip.segments();
            let inside = |high: u16, low: u16| {
                let ([a, b], [c, d]) = (high.to_be_bytes(), low.to_be_bytes());
                v4(Ipv4Addr::new(a, b, c, d))
            };
            if let Some(mapped) = ip.to_ipv4_mapped() {
                v4(mapped)
            } else if s[0] == 0x64 && s[1] == 0xff9b && s[2..6] == [0; 4] {
                inside(s[6], s[7])
            } else if s[0] == 0x2002 {
                inside(s[1], s[2])
            } else {
                // Only global unicast, 2000::/3, without Teredo (2001::/32, which carries
                // another address inside) and the documentation block 2001:db8::/32.
                (s[0] & 0xe000) == 0x2000 && !(s[0] == 0x2001 && (s[1] == 0 || s[1] == 0xdb8))
            }
        }
    }
}

/// One address of an interface and the mask of its network, none when it cannot be read.
#[cfg(any(unix, test))]
pub(crate) type Own = (IpAddr, Option<u128>);

/// The address in the bytes of a `sockaddr_in` or `sockaddr_in6`, which every system lays out
/// alike. A mask may be cut short, and have no family: what is missing is zero.
#[cfg(any(unix, test))]
pub(crate) fn mask_of(raw: &[u8], v4: bool) -> Option<u128> {
    if raw.is_empty() {
        return None;
    }
    let mut whole = [0u8; 24];
    let got = raw.len().min(whole.len());
    whole[..got].copy_from_slice(&raw[..got]);
    Some(if v4 {
        u128::from(u32::from_be_bytes([whole[4], whole[5], whole[6], whole[7]]))
    } else {
        let mut address = [0u8; 16];
        address.copy_from_slice(&whole[8..24]);
        u128::from_be_bytes(address)
    })
}

/// Whether `ip` is one of these addresses or in one of their networks. An unread mask counts as
/// a /24, or a /64 for version 6.
#[cfg(any(unix, test))]
pub(crate) fn near(own: &[Own], ip: IpAddr) -> bool {
    let number = |ip: IpAddr| match ip {
        IpAddr::V4(ip) => u128::from(u32::from(ip)),
        IpAddr::V6(ip) => u128::from(ip),
    };
    own.iter().any(|&(address, mask)| {
        let unread = if ip.is_ipv4() {
            0xffff_ff00
        } else {
            u128::MAX << 64
        };
        let mask = mask.unwrap_or(unread);
        let differ = number(address) ^ number(ip);
        // A default route through a tunnel, /0 or two halves, is not a local network.
        address.is_ipv4() == ip.is_ipv4()
            && (differ == 0 || (mask.count_ones() > 1 && differ & mask == 0))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mask_cut_short_and_without_a_family_is_read() {
        // macOS: length 7, family 0, port, and three bytes of a /24.
        let v4 = mask_of(&[7, 0, 0, 0, 255, 255, 255], true);
        assert_eq!(v4, Some(0xffff_ff00));
        // And a /64 of version 6: 16 bytes of the 28.
        let mut raw = [0xff; 16];
        raw[..8].copy_from_slice(&[16, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(mask_of(&raw, false), Some(u128::MAX << 64));
        assert_eq!(mask_of(&[2, 0], true), Some(0));
        assert_eq!(mask_of(&[], true), None);
    }

    #[test]
    fn a_neighbour_is_near_and_an_unread_mask_refuses_more() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        let own = [
            (ip("93.184.216.34"), Some(0xffff_ffe0)),
            (ip("2606:4700::1"), Some(u128::MAX << 64)),
            (ip("198.51.99.7"), None),
            (ip("2a00:1::1"), None),
            (ip("203.0.114.9"), Some(0)),
        ];
        for near_one in [
            "93.184.216.40",
            "2606:4700::ffff:2",
            "198.51.99.200",
            "2a00:1::2",
            "203.0.114.9",
        ] {
            assert!(near(&own, ip(near_one)), "{near_one}");
        }
        for far in ["93.184.217.34", "2606:4700:1::1", "203.0.114.10", "8.8.8.8"] {
            assert!(!near(&own, ip(far)), "{far}");
        }
    }

    #[test]
    fn only_public_addresses_are_public() {
        for public in [
            "1.1.1.1",
            "93.184.216.34",
            "2606:4700::1111",
            "::ffff:8.8.8.8",
        ] {
            assert!(is_public(public.parse().unwrap()), "{public}");
        }
        for local in [
            "0.0.0.0",
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::7f00:1",
            "fe80::1",
            "fd00::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:100.64.0.1",
            "64:ff9b::a00:1",
            "64:ff9b::7f00:1",
            "64:ff9b:1::a00:1",
            "2002:c0a8:101::1",
            "2002:7f00:1::1",
            "2001::1",
            "2001:0:4136:e378:8000:63bf:3fff:fdd2",
            "2001:db8::1",
            "192.0.2.1",
            "198.51.100.1",
            "203.0.113.1",
            "64:ff9b::c000:201",
        ] {
            assert!(!is_public(local.parse().unwrap()), "{local}");
        }
    }
}
