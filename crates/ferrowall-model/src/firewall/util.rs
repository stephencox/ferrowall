//! `library/OPNsense/Firewall/Util.php`: the checks the firewall's fields share.

use std::sync::LazyLock;

use regex::Regex;

use crate::fields::SystemFiles;
use crate::php;

/// `Util::isPort()`: one port or a `from:to` range, each a number from 1 to 65535 or a
/// service name from `/etc/services`; 26.7.10: a range only with `from < to` (PHP's `<`).
pub(crate) fn is_port(text: &str, system: &SystemFiles) -> bool {
    let ports: Vec<&str> = text.split(':').collect();
    let all_valid = ports.iter().all(|port| {
        let number = php::ctype_digit(port)
            && php::filter_int(port)
            && port
                .parse::<u32>()
                .is_ok_and(|port| (1..=65535).contains(&port));
        number || is_service_name(port, system)
    });
    all_valid
        && match ports[..] {
            [_] => true,
            [from, to] => php::compare_keys(from, to) == std::cmp::Ordering::Less,
            _ => false,
        }
}

/// `Util::getservbyname()`: every name and alias in `/etc/services`, as its `preg_split`
/// reads the lines.
pub(crate) fn is_service_name(name: &str, system: &SystemFiles) -> bool {
    system
        .services()
        .split('\n')
        .filter(|line| line.len() > 1 && !line.starts_with('#'))
        .any(|line| {
            php::split_whitespace_runs(line)
                .into_iter()
                .enumerate()
                .take_while(|(_, token)| !token.starts_with('#'))
                .any(|(index, token)| index != 1 && token == name)
        })
}

/// `getprotobyname()`: a protocol's name or one of its aliases in `/etc/protocols`.
pub(crate) fn is_protocol_name(name: &str, system: &SystemFiles) -> bool {
    !name.is_empty()
        && system.protocols().lines().any(|line| {
            let line = line.split('#').next().unwrap_or_default();
            let mut fields = line.split_whitespace();
            let official = fields.next();
            let _number = fields.next();
            official == Some(name) || fields.any(|alias| alias == name)
        })
}

/// `Util::isWildcard()`: `address/mask` with both an address of the same family.
pub(crate) fn is_wildcard(network: &str) -> bool {
    let parts: Vec<&str> = network.split('/').collect();
    let [address, mask] = parts[..] else {
        return false;
    };
    php::is_ip_address(address)
        && php::is_ip_address(mask)
        && address.contains(':') == mask.contains(':')
}

/// `Util::isDomain()`: dot-separated labels of letters, digits and inner hyphens, unless
/// the first and the last label are both all digits (RFC 1123 2.1).
pub(crate) fn is_domain(domain: &str) -> bool {
    static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
        let label = r"(?:[a-z\p{L}0-9]|[a-z\p{L}0-9][a-z\p{L}0-9\-]*[a-z\p{L}0-9])";
        // PCRE's `$` also matches before a final newline.
        Regex::new(&format!(r"(?i)^(?:{label}\.)*{label}\n?$")).expect("the pattern is valid")
    });
    let parts: Vec<&str> = domain.split('.').collect();
    let first = parts.first().copied().unwrap_or_default();
    let last = parts.last().copied().unwrap_or_default();
    if php::ctype_digit(first) && php::ctype_digit(last) {
        return false;
    }
    PATTERN.is_match(domain)
}

/// `Util::isIPInCIDR($address, $cidr)` for IPv4 and IPv6.
pub fn is_ip_in_cidr(address: &str, cidr: &str) -> bool {
    let Some((network, bits)) = cidr.split_once('/') else {
        return false;
    };
    let (Ok(address), Ok(network), Ok(bits)) = (
        address.parse::<std::net::IpAddr>(),
        network.parse::<std::net::IpAddr>(),
        bits.parse::<u32>(),
    ) else {
        return false;
    };
    match (address, network) {
        (std::net::IpAddr::V4(a), std::net::IpAddr::V4(n)) if bits <= 32 => {
            let mask = if bits == 0 {
                0
            } else {
                u32::MAX << (32 - bits)
            };
            (u32::from(a) & mask) == (u32::from(n) & mask)
        }
        (std::net::IpAddr::V6(a), std::net::IpAddr::V6(n)) if bits <= 128 => {
            let mask = if bits == 0 {
                0
            } else {
                u128::MAX << (128 - bits)
            };
            (u128::from(a) & mask) == (u128::from(n) & mask)
        }
        _ => false,
    }
}

/// `Util::isSubnet()`.
pub fn is_subnet(network: &str) -> bool {
    php::is_subnet(network)
}

/// `Util::isIpAddress()`.
pub fn is_ip_address(address: &str) -> bool {
    php::is_ip_address(address)
}

/// `Util::aliasSummary()` for every alias of the Alias model's content (`aliasIterator()`,
/// its dynamic aliases included), by name: the description in bold, then the first ten
/// content items sorted naturally, case-insensitively, with `[...]` when there are more.
/// A later alias of the same name wins only over an empty summary.
pub fn alias_summaries(alias_content: &serde_json::Value) -> Vec<(String, String)> {
    let mut summaries: Vec<(String, String)> = Vec::new();
    let aliases = alias_content
        .pointer("/aliases/alias")
        .and_then(serde_json::Value::as_object);
    for alias in aliases.into_iter().flat_map(|aliases| aliases.values()) {
        let text = |key: &str| {
            alias
                .get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let name = text("name");
        if summaries
            .iter()
            .any(|(found, summary)| *found == name && !php::empty(summary))
        {
            continue;
        }
        let description = text("description");
        let mut summary = if php::empty(&description) {
            String::new()
        } else {
            format!("<strong>{description}</strong><br/>")
        };
        let content = text("content");
        if !content.is_empty() {
            let items: Vec<&str> = content.split('\n').collect();
            let mut shown: Vec<&str> = items.iter().take(10).copied().collect();
            shown.sort_by(|a, b| php::strnatcasecmp(a, b));
            if items.len() > 10 {
                shown.push("[...]");
            }
            summary.push_str(&shown.join("<br/>"));
        }
        match summaries.iter_mut().find(|(found, _)| *found == name) {
            Some(entry) => entry.1 = summary,
            None => summaries.push((name, summary)),
        }
    }
    summaries
}

/// `Util::isIpv4Address()`.
pub fn is_ipv4_address(address: &str) -> bool {
    php::filter_ip(address, true, false)
}

/// `Util::isIpv6Address()`.
pub fn is_ipv6_address(address: &str) -> bool {
    php::filter_ip(address, false, true)
}

/// `Util::isSubnetStrict()`.
pub fn is_subnet_strict(network: &str) -> bool {
    php::is_subnet_strict(network)
}

/// `Util::cidrToRange()`: the first and last address of a subnet (`isSubnet()`), as text;
/// `None` (PHP's `false`) for anything else.
pub fn cidr_to_range(cidr: &str) -> Option<(String, String)> {
    if !php::is_subnet(cidr) {
        return None;
    }
    let (address, bits) = cidr.split_once('/')?;
    let bits = php::intval(bits);
    match address.parse::<std::net::IpAddr>().ok()? {
        std::net::IpAddr::V4(address) => {
            let mask = u32::MAX.checked_shl(32 - bits as u32).unwrap_or(0);
            let first = u32::from(address) & mask;
            Some((
                std::net::Ipv4Addr::from(first).to_string(),
                std::net::Ipv4Addr::from(first | !mask).to_string(),
            ))
        }
        std::net::IpAddr::V6(address) => {
            let mask = u128::MAX.checked_shl(128 - bits as u32).unwrap_or(0);
            let first = u128::from(address) & mask;
            Some((
                std::net::Ipv6Addr::from(first).to_string(),
                std::net::Ipv6Addr::from(first | !mask).to_string(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_port;
    use crate::fields::SystemFiles;

    #[test]
    fn a_port_range_runs_upwards() {
        // 26.7.10 isPort(): a range is valid only when `$tmp[0] < $tmp[1]`, PHP's `<` (numeric
        // for two numbers, else the strings compared).
        let system = SystemFiles::at(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/system"),
        );
        assert!(is_port("80", &system));
        assert!(is_port("80:443", &system));
        assert!(!is_port("443:80", &system));
        assert!(!is_port("80:80", &system));
        assert!(is_port("9:10", &system), "numbers, not strings");
        assert!(is_port("http:https", &system));
        assert!(!is_port("https:http", &system));
        assert!(
            is_port("80:http", &system),
            "a number and a name compare as strings"
        );
        assert!(!is_port("1:2:3", &system));
    }
}
