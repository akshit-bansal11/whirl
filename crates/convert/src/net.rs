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
            || (a == 192 && b == 0 && c == 0)
            || (a == 192 && b == 168)
            || (a == 198 && (b == 18 || b == 19)))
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
                // Only global unicast, 2000::/3.
                (s[0] & 0xe000) == 0x2000
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        ] {
            assert!(!is_public(local.parse().unwrap()), "{local}");
        }
    }
}
