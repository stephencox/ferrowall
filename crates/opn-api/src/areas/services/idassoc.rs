//! `OPNsense\Interface\Idassoc::prefix()`: the IPv6 prefixes an interface set
//! to "Identity Association" (`ipaddrv6` `idassoc6`) takes from the prefix
//! delegated to the interface it tracks. Kea's DHCPv6 dynamic-prefix checks use it.

use std::net::Ipv6Addr;

use opn_model::{Document, Element};

#[derive(Debug, Clone, PartialEq)]
pub struct Prefix {
    pub on_link: String,
    pub allocated: String,
    pub associated: String,
    pub valid: bool,
    pub source: String,
}

/// `Autoconf::getPrefix($device, 'inet6')`: `/tmp/<dev>[:slaac]_prefixv6`, trimmed.
pub fn autoconf_prefix(device: &str) -> Option<String> {
    ["", ":slaac"]
        .iter()
        .find_map(|slaac| std::fs::read_to_string(format!("/tmp/{device}{slaac}_prefixv6")).ok())
        .map(|text| text.trim().to_string())
}

fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// PHP's `(int)` on a string: leading sign and digits, else 0.
fn php_int(value: &str) -> i64 {
    let value = value.trim_start();
    let (sign, digits) = match value.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, value.strip_prefix('+').unwrap_or(value)),
    };
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    digits[..end].parse::<i64>().map_or(0, |number| sign * number)
}

/// `calculatePrefix()`: the prefix ID's bits written in after the source prefix.
fn calculate_prefix(source: &str, prefix_id: i64, prefix_len: i64) -> Option<String> {
    let (address, source_len) = source.split_once('/').unwrap_or((source, ""));
    let mut bytes = address.parse::<Ipv6Addr>().ok()?.octets();
    let source_len = php_int(source_len);
    let id_bits = 64 - source_len;
    for i in 0..id_bits.max(0) {
        let shift = u32::try_from(id_bits - i - 1).ok()?;
        if prefix_id & 1i64.checked_shl(shift).unwrap_or(0) == 0 {
            continue;
        }
        let bit = usize::try_from(source_len + i).ok()?;
        *bytes.get_mut(bit / 8)? |= 1 << (7 - (bit % 8));
    }
    Some(format!("{}/{prefix_len}", Ipv6Addr::from(bytes)))
}

/// `calculateUsablePrefixLength()`: the largest aligned block at the prefix ID
/// inside `track6_prefix_range` (one /64 when the range is empty).
fn usable_prefix_len(source_len: i64, prefix_id: i64, range: &str) -> i64 {
    let range = if range.is_empty() { 1 } else { php_int(range) };
    let associated_size = u32::try_from(64 - source_len).ok().and_then(|bits| 1i64.checked_shl(bits)).unwrap_or(0);
    let available = range.min(associated_size - prefix_id);
    let (mut size, mut bits) = (1i64, 0);
    while size * 2 <= available && prefix_id % (size * 2) == 0 {
        size *= 2;
        bits += 1;
    }
    64 - bits
}

/// `Idassoc::prefixes()`, in config order. `autoconf` is `Autoconf::getPrefix`.
pub fn prefixes(document: &Document, autoconf: &dyn Fn(&str) -> Option<String>) -> Vec<(String, Prefix)> {
    let mut result = Vec::new();
    let Some(interfaces) = document.root.child("interfaces") else {
        return result;
    };
    // temporaryPrefix(): one placeholder /48 per tracked interface.
    let mut temporary: Vec<String> = Vec::new();
    for interface in interfaces.element_children() {
        if text(interface, "ipaddrv6") != "idassoc6" {
            continue;
        }
        let prefix_id = text(interface, "track6-prefix-id");
        let range = text(interface, "track6_prefix_range");
        let tracked = text(interface, "track6-interface");
        let device = interfaces.child(&tracked).map(|node| text(node, "if")).unwrap_or_default();
        if prefix_id.is_empty() || tracked.is_empty() || device.is_empty() || device == "0" {
            continue;
        }
        let mut valid = true;
        let mut associated = autoconf(&device).unwrap_or_default();
        if associated.is_empty() {
            valid = false;
            let index = match temporary.iter().position(|name| *name == tracked) {
                Some(index) => index,
                None => {
                    temporary.push(tracked.clone());
                    temporary.len() - 1
                }
            };
            associated = format!("dead:beef:{index:x}::/48");
        }
        let source_len = php_int(associated.split_once('/').map_or("", |(_, len)| len));
        let prefix_id = php_int(&prefix_id);
        let usable = usable_prefix_len(source_len, prefix_id, &range);
        let (Some(on_link), Some(allocated)) = (
            calculate_prefix(&associated, prefix_id, 64),
            calculate_prefix(&associated, prefix_id, usable),
        ) else {
            continue;
        };
        result.push((interface.name.clone(), Prefix { on_link, allocated, associated, valid, source: tracked }));
    }
    result
}

/// `Idassoc::prefix($ifname)`.
pub fn prefix(document: &Document, name: &str, autoconf: &dyn Fn(&str) -> Option<String>) -> Option<Prefix> {
    prefixes(document, autoconf).into_iter().find(|(interface, _)| interface == name).map(|(_, prefix)| prefix)
}

/// `Util::splitIPv6Prefix()`: the two halves one bit longer, or None when the
/// prefix is not a strict IPv6 network.
pub fn split_ipv6_prefix(prefix: &str) -> Option<(String, String)> {
    let (address, len) = prefix.split_once('/')?;
    let address: Ipv6Addr = address.parse().ok()?;
    let len: u32 = len.parse().ok().filter(|len| *len <= 128)?;
    let bits = u128::from(address);
    let host = u128::MAX.checked_shr(len).unwrap_or(0);
    if bits & host != 0 {
        return None;
    }
    let child = len + 1;
    if child > 128 {
        return None;
    }
    let second = bits | (1u128 << (128 - child));
    Some((format!("{address}/{child}"), format!("{}/{child}", Ipv6Addr::from(second))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(lan: &str) -> Document {
        Document::parse(&format!(
            "<opnsense><interfaces><wan><if>vtnet1</if></wan><lan><if>vtnet0</if><ipaddrv6>idassoc6</ipaddrv6>{lan}</lan></interfaces></opnsense>"
        ))
        .unwrap()
    }

    #[test]
    fn prefixes_follow_the_tracked_interfaces_delegation() {
        let document = doc("<track6-interface>wan</track6-interface><track6-prefix-id>4</track6-prefix-id><track6_prefix_range>8</track6_prefix_range>");
        let delegated = |device: &str| (device == "vtnet1").then(|| "2001:db8:1234::/56".to_string());
        let lan = prefix(&document, "lan", &delegated).unwrap();
        // ID 4 in a /56 is the fifth /64; 4..8 is an aligned block of four: a /62.
        assert_eq!(lan.on_link, "2001:db8:1234:4::/64");
        assert_eq!(lan.allocated, "2001:db8:1234:4::/62");
        assert_eq!(lan.associated, "2001:db8:1234::/56");
        assert!(lan.valid);
        assert_eq!(lan.source, "wan");
        assert_eq!(split_ipv6_prefix(&lan.allocated), Some(("2001:db8:1234:4::/63".into(), "2001:db8:1234:6::/63".into())));
    }

    #[test]
    fn without_a_delegation_a_placeholder_is_used() {
        let document = doc("<track6-interface>wan</track6-interface><track6-prefix-id>0</track6-prefix-id>");
        let lan = prefix(&document, "lan", &|_| None).unwrap();
        assert_eq!(lan.associated, "dead:beef:0::/48");
        assert_eq!(lan.allocated, "dead:beef::/64");
        assert!(!lan.valid);
        // Unconfigured or missing tracking: no entry, as PHP's [].
        assert_eq!(prefix(&doc(""), "lan", &|_| None), None);
        assert_eq!(prefix(&doc("<track6-interface>opt9</track6-interface><track6-prefix-id>1</track6-prefix-id>"), "lan", &|_| None), None);
    }

    #[test]
    fn split_needs_a_strict_network() {
        assert_eq!(split_ipv6_prefix("2001:db8::1/64"), None);
        assert_eq!(split_ipv6_prefix("2001:db8::/128"), None);
        assert_eq!(split_ipv6_prefix("10.0.0.0/8"), None);
    }
}
