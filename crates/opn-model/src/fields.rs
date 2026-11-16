//! Pure checks copied from the PHP field types that do not need live firewall state.
//!
//! Protocol names are the FreeBSD `/etc/protocols` entries OPNsense loads: a line
//! counts when it has a comment column (PHP requires at least four tokens), the
//! number is greater than zero, and the name is not an IPv6 extension header.
//! Port aliases are not loaded. `EnableAlias` still fails closed for those names.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::OnceLock;

use regex::Regex;

/// Official protocol names from FreeBSD's protocols file, lowercase.
pub(crate) const PROTOCOL_NAMES: &[&str] = &[
    "icmp",
    "igmp",
    "ggp",
    "ipencap",
    "st2",
    "tcp",
    "cbt",
    "egp",
    "igp",
    "bbn-rcc",
    "nvp",
    "pup",
    "argus",
    "emcon",
    "xnet",
    "chaos",
    "udp",
    "mux",
    "dcn",
    "hmp",
    "prm",
    "xns-idp",
    "trunk-1",
    "trunk-2",
    "leaf-1",
    "leaf-2",
    "rdp",
    "irtp",
    "iso-tp4",
    "netblt",
    "mfe-nsp",
    "merit-inp",
    "dccp",
    "3pc",
    "idpr",
    "xtp",
    "ddp",
    "idpr-cmtp",
    "tp++",
    "il",
    "ipv6",
    "sdrp",
    "idrp",
    "rsvp",
    "gre",
    "dsr",
    "bna",
    "esp",
    "ah",
    "i-nlsp",
    "swipe",
    "narp",
    "mobile",
    "tlsp",
    "skip",
    "ipv6-icmp",
    "cftp",
    "sat-expak",
    "kryptolan",
    "rvd",
    "ippc",
    "sat-mon",
    "visa",
    "ipcv",
    "cpnx",
    "cphb",
    "wsn",
    "pvp",
    "br-sat-mon",
    "sun-nd",
    "wb-mon",
    "wb-expak",
    "iso-ip",
    "vmtp",
    "secure-vmtp",
    "vines",
    "ttp",
    "nsfnet-igp",
    "dgp",
    "tcf",
    "eigrp",
    "ospf",
    "sprite-rpc",
    "larp",
    "mtp",
    "ax.25",
    "ipip",
    "micp",
    "scc-sp",
    "etherip",
    "encap",
    "gmtp",
    "ifmp",
    "pnni",
    "pim",
    "aris",
    "scps",
    "qnx",
    "a/n",
    "ipcomp",
    "snp",
    "compaq-peer",
    "ipx-in-ip",
    "carp",
    "pgm",
    "l2tp",
    "ddx",
    "iatp",
    "stp",
    "srp",
    "uti",
    "smp",
    "sm",
    "ptp",
    "isis",
    "crtp",
    "crudp",
    "sps",
    "pipe",
    "sctp",
    "fc",
    "rsvp-e2e-ignore",
    "udplite",
    "mpls-in-ip",
    "manet",
    "hip",
    "shim6",
    "wesp",
    "rohc",
    "ethernet",
    "aggfrag",
    "nsh",
    "homa",
    "bit-emu",
    "pfsync",
];

const WELL_KNOWN_PORTS: &[&str] = &[
    "afs3-fileserver",
    "aol",
    "auth",
    "avt-profile-1",
    "cvsup",
    "domain",
    "domain-s",
    "ftp",
    "hbci",
    "http",
    "https",
    "igmpv3lite",
    "imap",
    "imaps",
    "ipsec-msft",
    "ipsec-nat-t",
    "isakmp",
    "l2f",
    "ldap",
    "ldaps",
    "microsoft-ds",
    "ms-streaming",
    "ms-wbt-server",
    "msnp",
    "nat-stun-port",
    "netbios-dgm",
    "netbios-ns",
    "netbios-ssn",
    "nntp",
    "ntp",
    "openvpn",
    "pop3",
    "pop3s",
    "pptp",
    "radius",
    "radius-acct",
    "rfb",
    "sip",
    "sip-tls",
    "smtp",
    "snmp",
    "snmptrap",
    "ssh",
    "submission",
    "submissions",
    "telnet",
    "teredo",
    "tftp",
    "urd",
    "wins",
];

pub(crate) fn port_message(well_known: bool) -> String {
    let mut message = "Please specify a valid port number (1-65535).".to_string();
    if well_known {
        message.push_str(" A service name is also possible (");
        message.push_str(&WELL_KNOWN_PORTS.join(", "));
        message.push_str(").");
    }
    message
}

pub(crate) fn normalize_port(value: &str, well_known: bool) -> String {
    if !well_known {
        return value.to_string();
    }
    let lowered = value.trim().to_ascii_lowercase();
    if lowered == "any" || WELL_KNOWN_PORTS.contains(&lowered.as_str()) {
        lowered
    } else {
        value.to_string()
    }
}

pub(crate) fn port_ok(value: &str, multiple: bool, well_known: bool, ranges: bool) -> bool {
    let tokens: Vec<&str> = if multiple {
        value.split(',').collect()
    } else {
        vec![value]
    };
    tokens
        .iter()
        .all(|token| port_token_ok(token, well_known, ranges))
}

fn port_token_ok(token: &str, well_known: bool, ranges: bool) -> bool {
    if is_port_number(token) {
        return true;
    }
    if well_known && (token == "any" || WELL_KNOWN_PORTS.contains(&token)) {
        return true;
    }
    ranges && is_port_range(token)
}

fn is_port_number(token: &str) -> bool {
    if token.is_empty()
        || token.starts_with('0')
        || !token.bytes().all(|byte| byte.is_ascii_digit())
    {
        return false;
    }
    token
        .parse::<u32>()
        .is_ok_and(|port| (1..=65535).contains(&port))
}

fn is_port_range(token: &str) -> bool {
    let Some((left, right)) = token.split_once('-') else {
        return false;
    };
    if token.matches('-').count() != 1 || left != left.trim() || right != right.trim() {
        return false;
    }
    let Ok(start) = left.parse::<u32>() else {
        return false;
    };
    let Ok(end) = right.parse::<u32>() else {
        return false;
    };
    (1..=65535).contains(&start) && (1..=65535).contains(&end) && start < end
}

pub(crate) fn items<'a>(value: &'a str, as_list: bool, separator: &str) -> Vec<&'a str> {
    if as_list && !separator.is_empty() {
        value.split(separator).collect()
    } else {
        vec![value]
    }
}

/// The `HostnameField` options that decide what one item may be.
#[derive(Clone, Copy, Default)]
pub(crate) struct HostnameRules {
    pub ip_allowed: bool,
    pub host_wildcard: bool,
    pub fqdn_wildcard: bool,
    pub zone_root: bool,
    pub is_dns_name: bool,
}

impl HostnameRules {
    /// A plain host name or IP address (HostnameField with IpAllowed only).
    pub const HOST_OR_IP: HostnameRules = HostnameRules {
        ip_allowed: true,
        host_wildcard: false,
        fqdn_wildcard: false,
        zone_root: false,
        is_dns_name: false,
    };
}

/// First hostname item that fails, in the form the message template sees.
pub(crate) fn bad_hostname<'a>(value: &'a str, as_list: bool, separator: &str, rules: &HostnameRules) -> Option<&'a str> {
    items(value, as_list, separator).into_iter().find(|&item| !hostname_item_ok(item, rules)).map(|v| v as _)
}

fn hostname_item_ok(original: &str, rules: &HostnameRules) -> bool {
    let HostnameRules { ip_allowed, host_wildcard, fqdn_wildcard, zone_root, is_dns_name } = *rules;
    let is_ip = original.parse::<IpAddr>().is_ok();
    let mut value = original;
    if (fqdn_wildcard && value.starts_with("*.")) || (zone_root && value.starts_with("@.")) {
        value = &value[2..];
    }
    if zone_root && value == "@" {
        return true;
    }
    if host_wildcard && value == "*" {
        return true;
    }
    if ip_allowed && is_ip {
        return true;
    }
    if valid_domain(value, !is_dns_name) {
        // An IP is not a hostname when addresses are disabled, even if the
        // domain grammar accepts the dotted form.
        return !is_ip && !value.contains([' ', '\t', '\n', '\r', '/', '*']);
    }
    false
}

/// PHP `FILTER_VALIDATE_DOMAIN`, with `FILTER_FLAG_HOSTNAME` when `hostname` is set.
fn valid_domain(domain: &str, hostname: bool) -> bool {
    let raw = domain.as_bytes();
    let mut end = raw.len();
    if end > 0 && raw[end - 1] == b'.' {
        end -= 1;
    }
    if end > 253 {
        return false;
    }
    if end == 0 {
        if raw.is_empty() {
            return !hostname;
        }
        return raw[0] != b'.' && !(hostname && !raw[0].is_ascii_alphanumeric());
    }
    if raw[0] == b'.' || (hostname && !raw[0].is_ascii_alphanumeric()) {
        return false;
    }
    let mut label_len: u8 = 1;
    let mut index = 0;
    while index < end {
        let current = raw[index];
        if current == b'.' {
            let next = raw.get(index + 1).copied().unwrap_or(0);
            if next == b'.'
                || (hostname
                    && (!raw[index - 1].is_ascii_alphanumeric() || !next.is_ascii_alphanumeric()))
            {
                return false;
            }
            label_len = 1;
        } else {
            let next = raw.get(index + 1).copied().unwrap_or(0);
            let bad_hostname =
                hostname && ((current != b'-' || next == 0) && !current.is_ascii_alphanumeric());
            if label_len > 63 || bad_hostname {
                return false;
            }
            label_len = label_len.saturating_add(1);
        }
        index += 1;
    }
    true
}

pub(crate) fn network_ok(
    value: &str,
    as_list: bool,
    separator: &str,
    netmask_required: bool,
    netmask_allowed: bool,
    strict: bool,
    family: &str,
) -> bool {
    items(value, as_list, separator)
        .into_iter()
        .all(|item| network_item_ok(item, netmask_required, netmask_allowed, strict, family))
}

fn network_item_ok(
    value: &str,
    netmask_required: bool,
    netmask_allowed: bool,
    strict: bool,
    family: &str,
) -> bool {
    let address = if let Some((address, mask)) = value.split_once('/') {
        if !netmask_allowed
            || value.matches('/').count() != 1
            || !mask.bytes().all(|b| b.is_ascii_digit())
        {
            return false;
        }
        let Ok(bits) = mask.parse::<u32>() else {
            return false;
        };
        if address.contains(':') {
            if bits > 128 {
                return false;
            }
        } else if bits > 32 {
            return false;
        }
        if strict && !subnet_strict(value) {
            return false;
        }
        address
    } else if netmask_required {
        return false;
    } else {
        value
    };
    match address.parse::<IpAddr>() {
        Ok(IpAddr::V4(_)) => family != "ipv6",
        Ok(IpAddr::V6(_)) => family != "ipv4",
        Err(_) => false,
    }
}

fn subnet_strict(cidr: &str) -> bool {
    let Some((address, mask)) = cidr.split_once('/') else {
        return false;
    };
    let Ok(bits) = mask.parse::<u32>() else {
        return false;
    };
    match address.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) if bits <= 32 => {
            let ip = u32::from(ip);
            let mask = if bits == 0 {
                0
            } else {
                u32::MAX << (32 - bits)
            };
            ip & mask == ip
        }
        Ok(IpAddr::V6(ip)) if bits <= 128 => {
            let ip = u128::from(ip);
            let mask = if bits == 0 {
                0
            } else {
                u128::MAX << (128 - bits)
            };
            ip & mask == ip
        }
        _ => false,
    }
}

pub(crate) fn email_ok(value: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN
        .get_or_init(|| Regex::new(r"(?i)^[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}$").unwrap())
        .is_match(value)
}

pub(crate) fn url_ok(value: &str) -> bool {
    if value.is_empty() || value.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((scheme, rest)) = value.split_once(':') else {
        return false;
    };
    if scheme.is_empty() || !scheme.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return false;
    }
    let scheme = scheme.to_ascii_lowercase();
    if matches!(scheme.as_str(), "mailto" | "news" | "file") {
        return !rest.is_empty();
    }
    let Some(after_slashes) = rest.strip_prefix("//") else {
        return false;
    };
    if after_slashes.is_empty() {
        return false;
    }
    let authority = after_slashes.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return false;
    }
    let host = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority);
    let host = if let Some(inner) = host.strip_prefix('[') {
        let Some((ip, tail)) = inner.split_once(']') else {
            return false;
        };
        if !tail.is_empty() && !tail.starts_with(':') {
            return false;
        }
        return ip.parse::<Ipv6Addr>().is_ok();
    } else {
        host.split(':').next().unwrap_or("")
    };
    if host.is_empty() {
        return false;
    }
    if scheme == "http" || scheme == "https" {
        valid_domain(host, true) || host.parse::<Ipv4Addr>().is_ok()
    } else {
        true
    }
}

pub(crate) fn mac_ok(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() == 17 && (bytes[2] == b':' || bytes[2] == b'-') {
        let separator = bytes[2];
        return (0..6).all(|index| {
            let offset = index * 3;
            (index == 5 || bytes[offset + 2] == separator) && hex_run(&bytes[offset..offset + 2])
        });
    }
    if bytes.len() == 14 && bytes[4] == b'.' {
        return (0..3).all(|index| {
            let offset = index * 5;
            (index == 2 || bytes[offset + 4] == b'.') && hex_run(&bytes[offset..offset + 4])
        });
    }
    false
}

fn hex_run(bytes: &[u8]) -> bool {
    bytes.iter().all(|byte| byte.is_ascii_hexdigit())
}

pub(crate) fn numeric_ok(value: &str, minimum: f64, maximum: f64) -> bool {
    let Some(number) = parse_php_numeric(value) else {
        return false;
    };
    number >= minimum && number <= maximum
}

fn parse_php_numeric(value: &str) -> Option<f64> {
    let value = value.trim();
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern = PATTERN.get_or_init(|| {
        Regex::new(r"^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$").expect("numeric pattern")
    });
    if !pattern.is_match(value) {
        return None;
    }
    let normalized = if let Some(body) = value.strip_suffix('.') {
        format!("{body}.0")
    } else {
        value.to_string()
    };
    normalized
        .parse()
        .ok()
        .filter(|number: &f64| number.is_finite())
}

pub(crate) fn country_options(inverse: bool) -> Vec<(String, String)> {
    let mut options = Vec::new();
    for line in include_str!("iso3166.tab").lines() {
        let line = line.trim();
        if line.len() <= 3 || line.starts_with('#') || !line.is_char_boundary(2) {
            continue;
        }
        let code = line[..2].to_string();
        if !code.chars().all(|ch| ch.is_ascii_uppercase()) {
            continue;
        }
        let name = line[2..].trim().to_string();
        options.push((code.clone(), name.clone()));
        if inverse {
            options.push((format!("!{code}"), format!("{name} (not)")));
        }
    }
    // natcasesort() (stable since PHP 8).
    options.sort_by(|left, right| crate::php::strnatcasecmp(&left.1, &right.1));
    options
}

/// `Util::isPort` without a range, then the IPv4, hostname, and bracketed IPv6 checks.
pub(crate) fn bad_ip_port<'a>(
    value: &'a str,
    as_list: bool,
    separator: &str,
    family: &str,
    port_optional: bool,
    hostname_allowed: bool,
) -> Option<&'a str> {
    items(value, as_list, separator).into_iter().find(|&item| !ip_port_item_ok(item, family, port_optional, hostname_allowed)).map(|v| v as _)
}

fn ip_port_item_ok(value: &str, family: &str, port_optional: bool, hostname_allowed: bool) -> bool {
    let v4 = family.is_empty() || family == "ipv4";
    let v6 = family.is_empty() || family == "ipv6";
    if v4 {
        let parts: Vec<&str> = value.split(':').collect();
        if parts.len() == 2 && parts[0].parse::<Ipv4Addr>().is_ok() && is_util_port(parts[1]) {
            return true;
        }
        if port_optional && value.parse::<Ipv4Addr>().is_ok() {
            return true;
        }
    }
    if hostname_allowed {
        let parts: Vec<&str> = value.split(':').collect();
        if parts.len() == 2 && is_util_port(parts[1]) && valid_domain(parts[0], true) {
            return true;
        }
        if port_optional && valid_domain(value, true) {
            return true;
        }
    }
    if v6 {
        if let Some((ip, tail)) = value
            .strip_prefix('[')
            .and_then(|rest| rest.split_once(']'))
        {
            if !ip.is_empty()
                && !tail.is_empty()
                && ip.parse::<Ipv6Addr>().is_ok()
                && tail.contains(':')
                && is_util_port(tail.trim_matches([':', ' ']))
            {
                return true;
            }
        }
        if port_optional && value.parse::<Ipv6Addr>().is_ok() {
            return true;
        }
    }
    false
}

fn is_util_port(token: &str) -> bool {
    !token.is_empty()
        && token.bytes().all(|byte| byte.is_ascii_digit())
        && token
            .parse::<u32>()
            .is_ok_and(|port| (1..=65535).contains(&port))
}

pub(crate) fn json_ok(value: &str) -> bool {
    let stripped = value.replace('\n', "");
    let Some(decoded) = decode_base64(&stripped) else {
        return false;
    };
    let Ok(text) = std::str::from_utf8(&decoded) else {
        return false;
    };
    serde_json::from_str::<serde_json::Value>(text).is_ok()
}

pub(crate) fn base64_ok(value: &str) -> bool {
    let stripped = value.replace('\n', "");
    match decode_base64(&stripped) {
        Some(decoded) => encode_base64(&decoded) == stripped,
        None => false,
    }
}

fn encode_base64(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= data.len() {
        let number =
            ((data[index] as u32) << 16) | ((data[index + 1] as u32) << 8) | data[index + 2] as u32;
        out.push(TABLE[((number >> 18) & 63) as usize] as char);
        out.push(TABLE[((number >> 12) & 63) as usize] as char);
        out.push(TABLE[((number >> 6) & 63) as usize] as char);
        out.push(TABLE[(number & 63) as usize] as char);
        index += 3;
    }
    if index < data.len() {
        let remaining = data.len() - index;
        let mut number = (data[index] as u32) << 16;
        if remaining == 2 {
            number |= (data[index + 1] as u32) << 8;
        }
        out.push(TABLE[((number >> 18) & 63) as usize] as char);
        out.push(TABLE[((number >> 12) & 63) as usize] as char);
        if remaining == 2 {
            out.push(TABLE[((number >> 6) & 63) as usize] as char);
            out.push('=');
        } else {
            out.push('=');
            out.push('=');
        }
    }
    out
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let mut padding = 0;
        let mut number = 0u32;
        for (index, byte) in chunk.iter().copied().enumerate() {
            let value = match byte {
                b'=' => {
                    if index < 2 {
                        return None;
                    }
                    padding += 1;
                    0
                }
                _ if padding > 0 => return None,
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            number = (number << 6) | u32::from(value);
        }
        if padding > 2 {
            return None;
        }
        out.push((number >> 16) as u8);
        if padding < 2 {
            out.push((number >> 8) as u8);
        }
        if padding < 1 {
            out.push(number as u8);
        }
    }
    Some(out)
}

/// PHP's mask callback accepts a pattern only when the first match is the entire string.
pub(crate) fn full_match(pattern: &Regex, value: &str) -> bool {
    pattern
        .find(value)
        .is_some_and(|found| found.start() == 0 && found.as_str() == value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trip_rejects_loose_padding() {
        assert!(base64_ok("YQ=="));
        assert!(base64_ok("YQ==\n"));
        assert!(!base64_ok("YQ="));
        assert!(!base64_ok("!!!!"));
    }

    #[test]
    fn strict_network_clears_host_bits() {
        assert!(subnet_strict("192.168.1.0/24"));
        assert!(!subnet_strict("192.168.1.1/24"));
        assert!(subnet_strict("0.0.0.0/0"));
        assert!(!subnet_strict("1.2.3.4/0"));
    }
}
