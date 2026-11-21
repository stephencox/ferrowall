//! `library/OPNsense/Firewall/Util.php`: the checks the firewall's fields share.

use std::sync::LazyLock;

use regex::Regex;

use crate::fields::SystemFiles;
use crate::php;

/// `Util::isPort()`: one port or a `from:to` range, each a number from 1 to 65535 or a
/// service name from `/etc/services`.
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
    all_valid && ports.len() <= 2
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

/// `Util::getAntiLockout()`: the interface the web GUI and SSH must stay reachable on (the
/// first of `lan`, `optN` and `wan` in natural order) and their ports, sorted as `sort()`
/// sorts them; `None` with `noantilockout` set or no such interface.
pub fn anti_lockout(doc: &crate::Document) -> Option<(String, Vec<String>)> {
    let system = doc.root.child("system");
    let webgui = system.and_then(|system| system.child("webgui"));
    if webgui.is_some_and(|webgui| webgui.child("noantilockout").is_some()) {
        return None;
    }
    let mut names: Vec<String> = doc
        .root
        .child("interfaces")
        .into_iter()
        .flat_map(crate::Element::elements)
        .map(|interface| interface.name.clone())
        .collect();
    names.sort_by(|a, b| php::strnatcmp(a, b));
    let pattern = Regex::new(r"^(lan|opt[0-9]+|wan)$").expect("a valid pattern");
    let interface = names.into_iter().find(|name| pattern.is_match(name))?;
    let text = |parent: Option<&crate::Element>, name: &str| {
        parent
            .and_then(|parent| parent.child(name))
            .map(crate::Element::text)
            .unwrap_or_default()
    };
    let https = text(webgui, "protocol") == "https";
    let mut ports = Vec::new();
    if super::present(webgui.and_then(|webgui| webgui.child("port"))) {
        ports.push(text(webgui, "port"));
    } else {
        ports.push(if https { "443" } else { "80" }.to_string());
    }
    if https
        && webgui
            .and_then(|webgui| webgui.child("disablehttpredirect"))
            .is_none()
    {
        ports.push("80".into());
    }
    let ssh = system.and_then(|system| system.child("ssh"));
    if ssh.is_some_and(|ssh| ssh.child("enabled").is_some()) {
        if super::present(ssh.and_then(|ssh| ssh.child("port"))) {
            ports.push(text(ssh, "port"));
        } else {
            ports.push("22".into());
        }
    }
    // sort(): numeric strings by their value, the rest as text
    ports.sort_by(|a, b| match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(x), Ok(y)) if php::is_numeric(a) && php::is_numeric(b) => {
            x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal)
        }
        _ => a.cmp(b),
    });
    Some((interface, ports))
}
