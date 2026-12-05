//! `library/OPNsense/Interface/Idassoc.php`: the IPv6 prefixes interfaces configured as
//! identity associations (`ipaddrv6` `idassoc6`) take from the prefix their tracked interface
//! was delegated, or from a temporary `dead:beef:<n>::/48` until it has one.

use std::collections::HashMap;
use std::net::Ipv6Addr;

use crate::fields::Context;
use crate::{autoconf, php, Element};

/// What `prefix($ifname)` gives an interface (the parts Kea's validation reads).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefix {
    /// `prefix_on_link`: the /64 on the interface itself.
    pub on_link: String,
    /// `prefix_allocated`: the largest aligned block starting at the prefix ID.
    pub allocated: String,
    /// `prefix_valid`: false while the prefix is the temporary one.
    pub valid: bool,
}

fn text(element: &Element, tag: &str) -> String {
    element.child(tag).map(Element::text).unwrap_or_default()
}

/// `calculatePrefix($source_prefix, $prefix_id, $prefix_len)`: the source prefix with the
/// prefix ID in the bits between its length and 64.
fn calculate_prefix(source_prefix: &str, prefix_id: i64, prefix_len: i64) -> String {
    let (address, source_len) = source_prefix.split_once('/').unwrap_or((source_prefix, ""));
    let mut bytes = address
        .parse::<Ipv6Addr>()
        .map(|address| address.octets())
        .unwrap_or_default();
    let source_len = php::intval(source_len);
    let id_bits = 64 - source_len;
    for i in 0..id_bits.max(0) {
        let flag = 1_i64.checked_shl((id_bits - i - 1) as u32).unwrap_or(0);
        if prefix_id & flag == 0 {
            continue;
        }
        let bit = (source_len + i) as usize;
        if let Some(byte) = bytes.get_mut(bit / 8) {
            *byte |= 1 << (7 - (bit % 8));
        }
    }
    format!("{}/{prefix_len}", Ipv6Addr::from(bytes))
}

/// `calculateUsablePrefixLength()`: the largest aligned prefix starting at the prefix ID
/// within the configured range (one /64 without one).
fn usable_prefix_length(source_len: i64, prefix_id: i64, range: &str) -> i64 {
    let range = if range.is_empty() {
        1
    } else {
        php::intval(range)
    };
    let associated = 1_i64.checked_shl((64 - source_len) as u32).unwrap_or(0);
    let available = range.min(associated - prefix_id);
    let (mut size, mut bits) = (1_i64, 0);
    while size * 2 <= available && prefix_id % (size * 2) == 0 {
        size *= 2;
        bits += 1;
    }
    64 - bits
}

/// `prefix($ifname)`: the interface's identity association prefixes, `None` (PHP's `[]`)
/// for an interface that isn't one or can't be computed.
pub fn prefix(ctx: &Context, ifname: &str) -> Option<Prefix> {
    let interfaces = ctx.document.root.child("interfaces")?;
    // temporaryPrefix(): numbered by tracked interface, in the order they come up.
    let mut temporary: HashMap<String, usize> = HashMap::new();
    for interface in interfaces.elements() {
        if text(interface, "ipaddrv6") != "idassoc6" {
            continue;
        }
        let prefix_id = text(interface, "track6-prefix-id");
        let range = text(interface, "track6_prefix_range");
        let tracked = text(interface, "track6-interface");
        let device = interfaces
            .child(&tracked)
            .map(|tracked| text(tracked, "if"))
            .unwrap_or_default();
        if prefix_id.is_empty() || tracked.is_empty() || php::empty(&device) {
            continue;
        }
        let found = autoconf::get(ctx.system.tmp_dir(), &device, "prefix", "inet6")
            .filter(|found| !found.is_empty());
        let valid = found.is_some();
        let associated = found.unwrap_or_else(|| {
            let next = temporary.len();
            let n = *temporary.entry(tracked.clone()).or_insert(next);
            format!("dead:beef:{n:x}::/48")
        });
        if interface.name != ifname {
            continue;
        }
        let source_len = php::intval(associated.split_once('/').map_or("", |(_, len)| len));
        let prefix_id = php::intval(&prefix_id);
        let usable = usable_prefix_length(source_len, prefix_id, &range);
        return Some(Prefix {
            on_link: calculate_prefix(&associated, prefix_id, 64),
            allocated: calculate_prefix(&associated, prefix_id, usable),
            valid,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{calculate_prefix, usable_prefix_length};

    #[test]
    fn a_prefix_id_fills_the_bits_up_to_64() {
        assert_eq!(
            calculate_prefix("dead:beef:0::/48", 4, 62),
            "dead:beef:0:4::/62"
        );
        assert_eq!(
            calculate_prefix("2001:db8:1200::/56", 0x34, 64),
            "2001:db8:1200:34::/64"
        );
        assert_eq!(usable_prefix_length(48, 4, "4"), 62);
        assert_eq!(usable_prefix_length(48, 1, ""), 64);
        assert_eq!(usable_prefix_length(56, 6, "8"), 63);
    }
}
