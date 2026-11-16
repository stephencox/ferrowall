//! `AliasContentField`: content checked against the sibling alias `type`.
//!
//! Items are separated by `\n`. `Util::isAlias` reads alias names from the
//! catalog. An empty list skips that membership check. When names are loaded,
//! a host, network, or port token may be one of those names, and a
//! `networkgroup` token must be one of them.

use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::OnceLock;

use regex::Regex;

use super::Context;

pub fn validate(type_name: &str, value: &str, ctx: &Context<'_>) -> Option<Vec<String>> {
    if !is_alias_content(type_name) {
        return None;
    }
    // `"" != null` is false, so PHP does not add the callback. This field is
    // not required, and an empty value must not report "required".
    if value.is_empty() {
        return Some(Vec::new());
    }
    Some(messages_for(sibling(ctx, "type").unwrap_or(""), value, ctx))
}

/// `BaseField::setValue` stores the string. This type does not rewrite it.
pub fn normalize(type_name: &str, value: &str, _ctx: &Context<'_>) -> Option<String> {
    is_alias_content(type_name).then(|| value.to_string())
}

fn is_alias_content(type_name: &str) -> bool {
    type_name == r".\AliasContentField" || type_name == "AliasContentField"
}

fn sibling<'a>(ctx: &'a Context<'_>, name: &str) -> Option<&'a str> {
    ctx.siblings
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| *value)
}

fn messages_for(alias_type: &str, value: &str, ctx: &Context<'_>) -> Vec<String> {
    // A missing `type` sibling is `""`. PHP's switch then adds no callback.
    // url, urltable, urljson, internal, and external have no content check.
    match alias_type {
        "port" => validate_port(value, ctx),
        "host" => validate_host(value, ctx),
        "geoip" => validate_country(value),
        "network" => validate_network(value, ctx),
        "networkgroup" => validate_nested_alias(value, ctx),
        "mac" => validate_partial_mac(value),
        "dynipv6host" => validate_partial_ipv6(value),
        "asn" => validate_asn(value),
        "authgroup" => validate_groups(value, ctx),
        _ => Vec::new(),
    }
}

fn validate_port(value: &str, ctx: &Context<'_>) -> Vec<String> {
    let mut messages = Vec::new();
    for port in value.split('\n') {
        if !is_port(port) && !known_alias(port, ctx) {
            messages.push(format!("Entry \"{port}\" is not a valid port number."));
        }
    }
    messages
}

fn validate_host(value: &str, ctx: &Context<'_>) -> Vec<String> {
    let mut messages = Vec::new();
    for host in value.split('\n') {
        let range: Vec<&str> = host.split('-').collect();
        if range.len() == 2 && is_ip_address(range[0]) {
            if !is_ip_address(range[1]) {
                messages.push(format!(
                    "Entry \"{host}\" is not a valid hostname, IP address or range."
                ));
            }
        } else if host.starts_with('!') && is_ip_address(&host[1..]) {
            // Excluded address. A leading `!` does not allow a domain.
        } else if !known_alias(host, ctx) && !is_ip_address(host) && !is_domain(host) {
            messages.push(format!(
                "Entry \"{host}\" is not a valid hostname, IP address or range."
            ));
        }
    }
    messages
}

fn validate_network(value: &str, ctx: &Context<'_>) -> Vec<String> {
    let mut messages = Vec::new();
    for network in value.split('\n') {
        let mut ipaddr_count = 0;
        let mut other_count = 0;
        for part in network.split('-') {
            if is_ip_address(part) {
                ipaddr_count += 1;
            } else if !php_trim(part).is_empty() {
                other_count += 1;
            }
        }
        if let Some(rest) = network.strip_prefix('!') {
            if is_ip_address(rest) || is_subnet(rest) || is_wildcard(rest) {
                continue;
            }
        }
        let range_ok = ipaddr_count == 2 && other_count == 0;
        if !known_alias(network, ctx)
            && !is_ip_address(network)
            && !is_subnet(network)
            && !is_wildcard(network)
            && !range_ok
        {
            messages.push(format!("Entry \"{network}\" is not a network."));
        }
    }
    messages
}

/// `Util::isAlias`. An empty catalog skips the check so a config still round-trips.
fn validate_nested_alias(value: &str, ctx: &Context<'_>) -> Vec<String> {
    if ctx.alias_names.is_empty() {
        return Vec::new();
    }
    let mut messages = Vec::new();
    for name in value.split('\n') {
        if !known_alias(name, ctx) {
            messages.push(format!("Entry \"{name}\" is not a valid alias."));
        }
    }
    messages
}

fn known_alias(name: &str, ctx: &Context<'_>) -> bool {
    ctx.alias_names.contains(&name)
}

fn validate_country(value: &str) -> Vec<String> {
    let mut messages = Vec::new();
    for country in value.split('\n') {
        if !country_ok(country) {
            messages.push(format!("Entry \"{country}\" is not a valid country code."));
        }
    }
    messages
}

fn validate_partial_mac(value: &str) -> Vec<String> {
    let mut messages = Vec::new();
    for macaddr in value.split('\n') {
        if !partial_mac_ok(macaddr) {
            messages.push(format!(
                "Entry \"{macaddr}\" is not a valid (partial) MAC address."
            ));
        }
    }
    messages
}

fn validate_partial_ipv6(value: &str) -> Vec<String> {
    let mut messages = Vec::new();
    for part in value.split('\n') {
        // The example in the PHP message is `::1000` (`0000` + that text).
        if !is_ip_address(&format!("0000{part}")) {
            messages.push(format!(
                "Entry \"{part}\" is not a valid partial ipv6 address definition (e.g. ::1000)."
            ));
        }
    }
    messages
}

fn validate_asn(value: &str) -> Vec<String> {
    let mut messages = Vec::new();
    for asn in value.split('\n') {
        if !asn_ok(asn) {
            messages.push(format!("Entry \"{asn}\" is not a valid ASN."));
        }
    }
    messages
}

fn validate_groups(value: &str, ctx: &Context<'_>) -> Vec<String> {
    // Group ids come from `system.group`. An empty slice skips membership.
    if ctx.group_ids.is_empty() {
        return Vec::new();
    }
    let mut messages = Vec::new();
    for group in value.split('\n') {
        if !ctx.group_ids.contains(&group) {
            messages.push(format!("Entry \"{group}\" is not a valid group id."));
        }
    }
    messages
}

/// `Util::isIpAddress`: `FILTER_VALIDATE_IP`, IPv4 and IPv6, no brackets or zone.
fn is_ip_address(value: &str) -> bool {
    value.parse::<IpAddr>().is_ok()
}

/// `Util::isSubnet`. Mask is required. Host bits may be set. Not strict.
fn is_subnet(value: &str) -> bool {
    crate::fields::network_ok(value, false, "\n", true, true, false, "")
}

/// `Util::isWildcard`: `address/mask` where both sides are the same IP family.
fn is_wildcard(network: &str) -> bool {
    let Some((left, right)) = network.split_once('/') else {
        return false;
    };
    if network.matches('/').count() != 1 || !is_ip_address(left) || !is_ip_address(right) {
        return false;
    }
    left.contains(':') == right.contains(':')
}

/// `Util::isPort` with ranges. The separator is `:`, not `-`.
fn is_port(number: &str) -> bool {
    let parts: Vec<&str> = number.split(':').collect();
    if parts
        .iter()
        .any(|part| !port_number(part) && !service_name(part))
    {
        return false;
    }
    if parts.len() == 2 {
        return port_less(parts[0], parts[1]);
    }
    parts.len() == 1
}

/// `FILTER_VALIDATE_INT` 1..=65535 and `ctype_digit` (no sign, space, or leading zero).
fn port_number(port: &str) -> bool {
    if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    if port.len() > 1 && port.starts_with('0') {
        return false;
    }
    port.parse::<u32>()
        .is_ok_and(|number| (1..=65535).contains(&number))
}

/// Numeric strings compare as integers (`"99" < "100"`). Anything else is byte order.
fn port_less(left: &str, right: &str) -> bool {
    if let (Some(left_n), Some(right_n)) = (digit_value(left), digit_value(right)) {
        return left_n < right_n;
    }
    left < right
}

fn digit_value(value: &str) -> Option<u64> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

/// `Util::getservbyname` reads `/etc/services` and skips the port column.
/// Names are case-sensitive. If the file cannot be read, only numeric ports pass.
fn service_name(name: &str) -> bool {
    static NAMES: OnceLock<HashSet<String>> = OnceLock::new();
    NAMES.get_or_init(load_service_names).contains(name)
}

fn load_service_names() -> HashSet<String> {
    let mut names = HashSet::new();
    let Ok(text) = std::fs::read_to_string("/etc/services") else {
        return names;
    };
    for line in text.lines() {
        if line.len() <= 1 || line.as_bytes()[0] == b'#' {
            continue;
        }
        for (idx, token) in line.split_whitespace().enumerate() {
            if token.starts_with('#') {
                break;
            }
            if idx != 1 {
                names.insert(token.to_string());
            }
        }
    }
    names
}

/// `Util::isDomain`. A dotted-decimal label pair is rejected (`123.45`, `1.2.3.4`).
fn is_domain(domain: &str) -> bool {
    let parts: Vec<&str> = domain.split('.').collect();
    let first = parts.first().copied().unwrap_or("");
    let last = parts.last().copied().unwrap_or("");
    if ctype_digit(first) && ctype_digit(last) {
        return false;
    }
    domain_pattern().is_match(domain)
}

fn ctype_digit(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn domain_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(
            r"(?iu)^(?:(?:[a-z\p{L}0-9]|[a-z\p{L}0-9][a-z\p{L}0-9-]*[a-z\p{L}0-9])\.)*(?:[a-z\p{L}0-9]|[a-z\p{L}0-9][a-z\p{L}0-9-]*[a-z\p{L}0-9])$",
        )
        .expect("domain pattern")
    })
}

/// `FILTER_VALIDATE_INT` with min 1 and max 4294967296. `+` and outer space are allowed.
fn asn_ok(value: &str) -> bool {
    let trimmed =
        value.trim_matches(|ch: char| matches!(ch, ' ' | '\t' | '\n' | '\r' | '\u{000b}'));
    let digits = if let Some(rest) = trimmed.strip_prefix('+') {
        rest
    } else if trimmed.starts_with('-') {
        return false;
    } else {
        trimmed
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    if digits.len() > 1 && digits.starts_with('0') {
        return false;
    }
    digits
        .parse::<u64>()
        .is_ok_and(|number| (1..=4_294_967_296).contains(&number))
}

fn partial_mac_ok(value: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN
        .get_or_init(|| {
            Regex::new(r"(?i)^[0-9A-Fa-f]{2}(?::[0-9A-Fa-f]{2}){1,5}$").expect("partial mac")
        })
        .is_match(value)
}

/// Codes from the bundled tzdata `iso3166.tab`, plus Maxmind's `EU`.
fn country_ok(code: &str) -> bool {
    static CODES: OnceLock<HashSet<String>> = OnceLock::new();
    CODES
        .get_or_init(|| {
            let mut codes = HashSet::from([String::from("EU")]);
            for (code, _) in crate::fields::country_options(false) {
                codes.insert(code);
            }
            codes
        })
        .contains(code)
}

/// PHP `trim` default mask: space, tab, LF, CR, NUL, vertical tab.
fn php_trim(value: &str) -> &str {
    value.trim_matches(|ch: char| matches!(ch, ' ' | '\n' | '\r' | '\t' | '\u{000b}' | '\0'))
}

#[cfg(test)]
mod tests {
    use super::*;

    macro_rules! typed {
        ($alias_type:literal) => {
            Context {
                siblings: &[("type", $alias_type)],
                ..Context::default()
            }
        };
    }

    #[test]
    fn empty_value_and_other_types() {
        let host = typed!("host");
        assert!(validate(r".\AliasContentField", "", &host)
            .unwrap()
            .is_empty());
        assert!(validate("AliasContentField", "", &host).unwrap().is_empty());
        assert_eq!(normalize(r".\AliasContentField", "", &host).unwrap(), "");
        assert_eq!(
            normalize("AliasContentField", "10.0.0.1\nExample.COM", &host).unwrap(),
            "10.0.0.1\nExample.COM"
        );
        assert!(validate(r".\AliasNameField", "10.0.0.1", &host).is_none());
        assert!(normalize("AliasNameField", "10.0.0.1", &host).is_none());
        assert!(validate(
            r"OPNsense\Firewall\FieldTypes\AliasContentField",
            "10.0.0.1",
            &host
        )
        .is_none());

        // No `type` sibling: PHP adds no content callback.
        let bare = Context::default();
        assert!(
            validate("AliasContentField", "not valid for any type", &bare)
                .unwrap()
                .is_empty()
        );
        // url has no content callback either.
        assert!(
            validate(r".\AliasContentField", "https://example", &typed!("url"))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn host_examples() {
        let ctx = typed!("host");
        for value in [
            "10.0.0.1",
            "0.0.0.0",
            "2001:db8::1",
            "FE80::1",
            "10.0.0.1-10.0.0.5",
            "2001:db8::1-2001:db8::2",
            "!10.0.0.1",
            "!2001:db8::1",
            "example.com",
            "Example.COM",
            "localhost",
            "my-host.example.com",
            "münchen.de",
            "10.0.0.1\nexample.com",
        ] {
            assert!(
                validate(r".\AliasContentField", value, &ctx)
                    .unwrap()
                    .is_empty(),
                "{value}"
            );
        }

        assert_eq!(
            validate("AliasContentField", "not a host", &ctx).unwrap(),
            vec!["Entry \"not a host\" is not a valid hostname, IP address or range.".to_string()]
        );
        assert_eq!(
            validate(r".\AliasContentField", "10.0.0.1-not", &ctx).unwrap(),
            vec![
                "Entry \"10.0.0.1-not\" is not a valid hostname, IP address or range.".to_string()
            ]
        );
        assert_eq!(
            validate(r".\AliasContentField", "!example.com", &ctx).unwrap(),
            vec![
                "Entry \"!example.com\" is not a valid hostname, IP address or range.".to_string()
            ]
        );
        assert_eq!(
            validate(r".\AliasContentField", "123.45", &ctx).unwrap(),
            vec!["Entry \"123.45\" is not a valid hostname, IP address or range.".to_string()]
        );
        // Nested alias names are not accepted without an alias catalog.
        assert_eq!(
            validate(r".\AliasContentField", "web_hosts", &ctx).unwrap(),
            vec!["Entry \"web_hosts\" is not a valid hostname, IP address or range.".to_string()]
        );
        assert_eq!(
            validate(r".\AliasContentField", "10.0.0.1\nnot a host", &ctx).unwrap(),
            vec!["Entry \"not a host\" is not a valid hostname, IP address or range.".to_string()]
        );
    }

    #[test]
    fn port_examples() {
        let ctx = typed!("port");
        for value in [
            "80",
            "1",
            "65535",
            "80:443",
            "http",
            "https",
            "http:https",
            "80\n443",
            "domain",
        ] {
            assert!(
                validate("AliasContentField", value, &ctx)
                    .unwrap()
                    .is_empty(),
                "{value}"
            );
        }
        assert_eq!(
            normalize(r".\AliasContentField", "HTTP", &ctx).unwrap(),
            "HTTP"
        );

        assert_eq!(
            validate(r".\AliasContentField", "0", &ctx).unwrap(),
            vec!["Entry \"0\" is not a valid port number.".to_string()]
        );
        assert_eq!(
            validate(r".\AliasContentField", "65536", &ctx).unwrap(),
            vec!["Entry \"65536\" is not a valid port number.".to_string()]
        );
        assert_eq!(
            validate(r".\AliasContentField", "80-443", &ctx).unwrap(),
            vec!["Entry \"80-443\" is not a valid port number.".to_string()]
        );
        assert_eq!(
            validate(r".\AliasContentField", "443:80", &ctx).unwrap(),
            vec!["Entry \"443:80\" is not a valid port number.".to_string()]
        );
        assert_eq!(
            validate(r".\AliasContentField", "https:http", &ctx).unwrap(),
            vec!["Entry \"https:http\" is not a valid port number.".to_string()]
        );
        assert_eq!(
            validate(r".\AliasContentField", "HTTP", &ctx).unwrap(),
            vec!["Entry \"HTTP\" is not a valid port number.".to_string()]
        );
        assert_eq!(
            validate(r".\AliasContentField", "any", &ctx).unwrap(),
            vec!["Entry \"any\" is not a valid port number.".to_string()]
        );
        assert_eq!(
            validate("AliasContentField", "0\nnope", &ctx).unwrap(),
            vec![
                "Entry \"0\" is not a valid port number.".to_string(),
                "Entry \"nope\" is not a valid port number.".to_string(),
            ]
        );
        // A blank line is its own item. Alias names are not accepted.
        assert_eq!(
            validate(r".\AliasContentField", "80\n", &ctx).unwrap(),
            vec!["Entry \"\" is not a valid port number.".to_string()]
        );
        assert_eq!(
            validate(r".\AliasContentField", "web_servers", &ctx).unwrap(),
            vec!["Entry \"web_servers\" is not a valid port number.".to_string()]
        );
    }

    #[test]
    fn network_mac_asn_country_and_groups() {
        let network = typed!("network");
        for value in [
            "10.0.0.0/24",
            "10.0.0.1/32",
            "10.0.0.1/24",
            "fe80::/64",
            "::/0",
            "10.0.0.1-10.0.0.5",
            "10.0.0.0/255.255.255.0",
            "!10.0.0.1",
            "!10.0.0.0/24",
            "!10.0.0.0/255.0.0.0",
        ] {
            assert!(
                validate(r".\AliasContentField", value, &network)
                    .unwrap()
                    .is_empty(),
                "{value}"
            );
        }
        assert_eq!(
            validate("AliasContentField", "example.com", &network).unwrap(),
            vec!["Entry \"example.com\" is not a network.".to_string()]
        );
        assert_eq!(
            validate(r".\AliasContentField", "10.0.0.1/33", &network).unwrap(),
            vec!["Entry \"10.0.0.1/33\" is not a network.".to_string()]
        );

        // An empty alias list skips membership.
        assert!(validate(
            r".\AliasContentField",
            "not_an_alias",
            &typed!("networkgroup")
        )
        .unwrap()
        .is_empty());
        let named = Context {
            siblings: &[("type", "networkgroup")],
            alias_names: &["web_hosts"],
            ..Context::default()
        };
        assert!(validate(r".\AliasContentField", "web_hosts", &named)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate(r".\AliasContentField", "missing_alias", &named).unwrap(),
            vec!["Entry \"missing_alias\" is not a valid alias.".to_string()]
        );
        let host_alias = Context {
            siblings: &[("type", "host")],
            alias_names: &["web_hosts"],
            ..Context::default()
        };
        assert!(validate(r".\AliasContentField", "web_hosts", &host_alias)
            .unwrap()
            .is_empty());
        let port_alias = Context {
            siblings: &[("type", "port")],
            alias_names: &["web_ports"],
            ..Context::default()
        };
        assert!(validate(r".\AliasContentField", "web_ports", &port_alias)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate(r".\AliasContentField", "nope", &port_alias).unwrap(),
            vec!["Entry \"nope\" is not a valid port number.".to_string()]
        );

        let mac = typed!("mac");
        assert!(validate("AliasContentField", "aa:bb", &mac)
            .unwrap()
            .is_empty());
        assert!(validate(r".\AliasContentField", "aa:bb:cc:dd:ee:ff", &mac)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate(r".\AliasContentField", "aa-bb", &mac).unwrap(),
            vec!["Entry \"aa-bb\" is not a valid (partial) MAC address.".to_string()]
        );

        let asn = typed!("asn");
        assert!(validate("AliasContentField", "1", &asn).unwrap().is_empty());
        assert!(validate(r".\AliasContentField", "4294967296", &asn)
            .unwrap()
            .is_empty());
        assert!(validate(r".\AliasContentField", "+1", &asn)
            .unwrap()
            .is_empty());
        assert!(validate(r".\AliasContentField", " 12 ", &asn)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate("AliasContentField", "0", &asn).unwrap(),
            vec!["Entry \"0\" is not a valid ASN.".to_string()]
        );

        let geo = typed!("geoip");
        assert!(validate(r".\AliasContentField", "US\nEU", &geo)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate("AliasContentField", "XX", &geo).unwrap(),
            vec!["Entry \"XX\" is not a valid country code.".to_string()]
        );
        assert_eq!(
            validate(r".\AliasContentField", "us", &geo).unwrap(),
            vec!["Entry \"us\" is not a valid country code.".to_string()]
        );

        let v6 = typed!("dynipv6host");
        assert!(validate("AliasContentField", "::1000", &v6)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate(r".\AliasContentField", "1000", &v6).unwrap(),
            vec![
                "Entry \"1000\" is not a valid partial ipv6 address definition (e.g. ::1000)."
                    .to_string()
            ]
        );

        assert!(
            validate(r".\AliasContentField", "nope", &typed!("authgroup"))
                .unwrap()
                .is_empty()
        );
        let groups = Context {
            siblings: &[("type", "authgroup")],
            group_ids: &["1999", "2000"],
            ..Context::default()
        };
        assert!(validate("AliasContentField", "1999\n2000", &groups)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate(r".\AliasContentField", "1999\nnope", &groups).unwrap(),
            vec!["Entry \"nope\" is not a valid group id.".to_string()]
        );
    }
}
