use std::net::Ipv6Addr;

use super::Context;

/// Small custom fields that are not owned by another port module.
///
/// `InterfaceField` is both the Diagnostics and Firewall classes. See
/// [`interface_messages`] for the part the shared type name cannot tell apart.
pub fn validate(type_name: &str, value: &str, ctx: &Context<'_>) -> Option<Vec<String>> {
    let kind = kind_of(type_name)?;
    // Required-field text comes from the base field. PHP also skips several
    // callbacks when the stored value is null or `""` (`!= null` is false).
    if value.is_empty() {
        return Some(Vec::new());
    }
    Some(match kind {
        Kind::UnboundInterface => unbound_interface_messages(value, ctx),
        Kind::AliasReflector => alias_reflector_messages(value),
        Kind::Host => host_messages(value),
        Kind::Interface => interface_messages(value, ctx),
        Kind::Origin => origin_messages(value),
        Kind::PolicyContent => policy_content_messages(value, ctx),
        Kind::VipLinkLocal => vip_link_local_messages(value),
        Kind::GatewayGroupItem => gateway_group_messages(value, ctx),
    })
}

pub fn normalize(type_name: &str, value: &str, _ctx: &Context<'_>) -> Option<String> {
    Some(match kind_of(type_name)? {
        // HostnameField::setValue trims. Alias row add/delete is not a rewrite
        // of this leaf; the post-load alias list is not in Context.
        Kind::AliasReflector => php_trim(value).to_string(),
        Kind::Origin => normalize_origins(value),
        // List fields do not rewrite in setValue. GatewayGroupItemField's
        // `name|tier` pass runs only for a SimpleXMLElement and also writes
        // sibling `item2`..`item5`, which this string cannot carry. PHP
        // `empty("0")` skips the string write; there is no previous value here.
        Kind::UnboundInterface
        | Kind::Host
        | Kind::Interface
        | Kind::PolicyContent
        | Kind::VipLinkLocal
        | Kind::GatewayGroupItem => value.to_string(),
    })
}

enum Kind {
    UnboundInterface,
    AliasReflector,
    Host,
    Interface,
    Origin,
    PolicyContent,
    VipLinkLocal,
    GatewayGroupItem,
}

fn policy_content_messages(value: &str, ctx: &Context<'_>) -> Vec<String> {
    if ctx.policy_rules.is_empty() {
        return Vec::new();
    }
    value
        .split(',')
        .filter(|token| !token.is_empty())
        .filter(|token| !ctx.policy_rules.iter().any(|rule| rule == token))
        .map(|_| "Policy rule not found.".to_string())
        .collect()
}

fn gateway_group_messages(value: &str, ctx: &Context<'_>) -> Vec<String> {
    if ctx.gateway_names.is_empty() {
        return Vec::new();
    }
    let mut messages = Vec::new();
    for token in value.split(',') {
        let name = token.split('|').next().unwrap_or(token).trim();
        if name.is_empty() {
            continue;
        }
        if !ctx.gateway_names.contains(&name) {
            messages.push(format!("Option [{name}] not in list."));
        }
    }
    messages
}

fn kind_of(type_name: &str) -> Option<Kind> {
    let name = type_name.strip_prefix(".\\").unwrap_or(type_name);
    Some(match name {
        "UnboundInterfaceField" => Kind::UnboundInterface,
        "AliasReflector" => Kind::AliasReflector,
        "HostField" => Kind::Host,
        "InterfaceField" => Kind::Interface,
        "OriginField" => Kind::Origin,
        "PolicyContentField" => Kind::PolicyContent,
        "VipLinkLocalField" => Kind::VipLinkLocal,
        "GatewayGroupItemField" => Kind::GatewayGroupItem,
        _ => return None,
    })
}

/// Config interfaces except a non-empty `virtual` tag, plus legacy OpenVPN
/// devices `ovpn` + `s`/`c` + vpnid. Virtual is not on `interface_keys`, so
/// those keys are not removed. OpenVPN rows are not in Context: a numeric
/// `ovpns`/`ovpnc` id skips membership. An empty key list skips the check.
fn unbound_interface_messages(value: &str, ctx: &Context<'_>) -> Vec<String> {
    if ctx.interface_keys.is_empty() {
        return Vec::new();
    }
    option_messages(value, ctx.multiple, |token| {
        ctx.interface_keys.contains(&token) || openvpn_device_key(token)
    })
}

fn openvpn_device_key(token: &str) -> bool {
    let Some(rest) = token.strip_prefix("ovpn") else {
        return false;
    };
    let mut chars = rest.chars();
    let Some(mode) = chars.next() else {
        return false;
    };
    if mode != 's' && mode != 'c' {
        return false;
    }
    let id = chars.as_str();
    !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())
}

/// Unbound.xml, not the HostnameField defaults (Context has no wildcard or
/// `AsList` flags): comma list, host and `*.` wildcards, DNS names, no IP.
/// The class message replaces the hostname default.
fn alias_reflector_messages(value: &str) -> Vec<String> {
    match crate::fields::bad_hostname(value, true, ",", &crate::fields::HostnameRules { ip_allowed: false, host_wildcard: true, fqdn_wildcard: true, zone_root: false, is_dns_name: true }) {
        Some(item) => vec![format!("[{item}] is not a valid host/domain name.")],
        None => Vec::new(),
    }
}

/// `HostField`: space-separated nets and `and` / `or` / `not`. Invalid tokens
/// are reported before the order check. `preg_split` drops empty pieces, so a
/// value of only spaces has no tokens and is valid.
fn host_messages(value: &str) -> Vec<String> {
    let parts: Vec<&str> = value.split(' ').filter(|part| !part.is_empty()).collect();
    let mut messages = Vec::new();
    let mut tokens = Vec::with_capacity(parts.len());
    for part in &parts {
        if is_net(part) {
            tokens.push(HostToken::Net);
        } else if let Some(op) = host_operator(part) {
            tokens.push(op);
        } else {
            messages.push(format!("invalid token {part}"));
        }
    }
    if !messages.is_empty() {
        return messages;
    }
    for (index, token) in tokens.iter().enumerate() {
        let prev = index.checked_sub(1).map(|prior| tokens[prior]);
        let next = tokens.get(index + 1).copied();
        let bad = (*token == HostToken::Net && prev == Some(HostToken::Net))
            || (*token == HostToken::Not && next != Some(HostToken::Net))
            || (token.is_and_or() && prev != Some(HostToken::Net))
            || (token.is_and_or() && !matches!(next, Some(HostToken::Net | HostToken::Not)));
        if bad {
            messages.push(format!("unexpected token at {index} ({})", parts[index]));
        }
    }
    messages
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HostToken {
    Net,
    And,
    Or,
    Not,
}

impl HostToken {
    fn is_and_or(self) -> bool {
        matches!(self, Self::And | Self::Or)
    }
}

fn host_operator(part: &str) -> Option<HostToken> {
    match part.to_ascii_lowercase().as_str() {
        "and" => Some(HostToken::And),
        "or" => Some(HostToken::Or),
        "not" => Some(HostToken::Not),
        _ => None,
    }
}

fn is_net(part: &str) -> bool {
    crate::fields::network_ok(part, false, "", false, false, false, "")
        || crate::fields::network_ok(part, false, "", true, true, false, "")
        || crate::fields::mac_ok(part)
}

/// Firewall keys are logical interface names except `type == group`.
/// Diagnostics keys are device names from configd `interface list ifconfig`.
/// The type name does not say which module it came from, so a non-empty
/// `interface_keys` list is the Firewall check. A Diagnostics name such as
/// `igb0` then fails. Groups stay: keys have no type tag, and `group_ids`
/// are auth gids. An empty key list skips membership. `AllowDynamic` on
/// packet capture is not a setter of the Diagnostics class.
fn interface_messages(value: &str, ctx: &Context<'_>) -> Vec<String> {
    if ctx.interface_keys.is_empty() {
        return Vec::new();
    }
    option_messages(value, ctx.multiple, |token| {
        ctx.interface_keys.contains(&token)
    })
}

fn option_messages(value: &str, multiple: bool, known: impl Fn(&str) -> bool) -> Vec<String> {
    let tokens: Vec<&str> = if multiple {
        value.split(',').collect()
    } else {
        vec![value]
    };
    let mut messages = Vec::new();
    for token in tokens {
        if known(token) {
            continue;
        }
        if multiple {
            messages.push(format!("Option [{token}] not in list."));
        } else {
            messages.push("Option [] not in list.".to_string());
        }
    }
    messages
}

/// `OriginField` is a `CSVListField` (`AsList` is on in the class). The first
/// bad origin stops the callback. Canonical form is lowercase scheme and host,
/// with `:80` / `:443` removed. Invalid text is kept so this can still see it.
fn origin_messages(value: &str) -> Vec<String> {
    for origin in value.split(',') {
        if normalize_origin(origin).is_none() {
            return vec![format!(
                "\"{origin}\" is invalid. Enter an HTTP origin using scheme, hostname and optional port without a path."
            )];
        }
    }
    Vec::new()
}

fn normalize_origins(value: &str) -> String {
    value
        .split(',')
        .map(|origin| normalize_origin(origin).unwrap_or_else(|| origin.to_string()))
        .collect::<Vec<_>>()
        .join(",")
}

/// `FILTER_VALIDATE_URL` plus `parse_url`, then scheme `http`/`https` and no
/// user, path, query, or fragment. PHP `empty("0")` rejects host `0`. A port
/// of more than five digits does not parse. A trailing colon is not a port.
fn normalize_origin(origin: &str) -> Option<String> {
    let (scheme, rest) = origin.split_once(':')?;
    if scheme.is_empty() || !scheme.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return None;
    }
    let rest = rest.strip_prefix("//")?;
    if rest.is_empty() || rest.contains(['/', '?', '#', '@']) {
        return None;
    }
    let (host, port) = split_origin_host(rest)?;
    if host.is_empty() || host == "0" {
        return None;
    }
    if !host.starts_with('[')
        && crate::fields::bad_hostname(host, false, "", &crate::fields::HostnameRules::HOST_OR_IP).is_some()
    {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let mut result = format!("{scheme}://{}", host.to_ascii_lowercase());
    if let Some(port) = port {
        if port == 0 {
            return None;
        }
        let default = (scheme == "http" && port == 80) || (scheme == "https" && port == 443);
        if !default {
            result.push(':');
            result.push_str(&port.to_string());
        }
    }
    Some(result)
}

fn split_origin_host(rest: &str) -> Option<(&str, Option<u16>)> {
    if let Some(body) = rest.strip_prefix('[') {
        let end = body.find(']')?;
        if body[..end].parse::<Ipv6Addr>().is_err() {
            return None;
        }
        let host = &rest[..end + 2];
        let port = optional_port(&rest[end + 2..])?;
        return Some((host, port));
    }
    if let Some((host, digits)) = rest.rsplit_once(':') {
        if host.is_empty() || host.contains(':') {
            return None;
        }
        return Some((host, optional_port_digits(digits)?));
    }
    Some((rest, None))
}

fn optional_port(after: &str) -> Option<Option<u16>> {
    if after.is_empty() {
        return Some(None);
    }
    let digits = after.strip_prefix(':')?;
    optional_port_digits(digits)
}

fn optional_port_digits(digits: &str) -> Option<Option<u16>> {
    if digits.is_empty() {
        return Some(None);
    }
    if digits.len() > 5 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let port = digits.parse::<u32>().ok()?;
    if port > 65535 {
        return None;
    }
    Some(Some(port as u16))
}

/// Link-local address with no zone and no mask. `Vip::findSubnet` against the
/// sibling `interface` is another model and is not in Context, so a
/// well-formed address is not rejected for a missing VIP.
fn vip_link_local_messages(value: &str) -> Vec<String> {
    if vip_link_local_ok(value) {
        Vec::new()
    } else {
        vec!["Please specify an IPv6 link-local address without a zone index or netmask.".into()]
    }
}

fn vip_link_local_ok(addr: &str) -> bool {
    if addr.contains('%') || addr.contains('/') {
        return false;
    }
    crate::fields::network_ok(addr, false, "", false, false, false, "ipv6")
        && link_local_prefix(addr)
}

/// `Util::isLinkLocal`: `/^fe[89ab][0-9a-f]:/i`.
fn link_local_prefix(addr: &str) -> bool {
    let bytes = addr.as_bytes();
    if bytes.len() < 5 {
        return false;
    }
    let mut head = [0u8; 5];
    for (index, byte) in bytes[..5].iter().enumerate() {
        head[index] = byte.to_ascii_lowercase();
    }
    head[0] == b'f'
        && head[1] == b'e'
        && matches!(head[2], b'8' | b'9' | b'a' | b'b')
        && head[3].is_ascii_hexdigit()
        && head[4] == b':'
}

/// PHP `trim()` default mask: space, tab, LF, CR, NUL, vertical tab.
fn php_trim(value: &str) -> &str {
    value.trim_matches(|ch: char| matches!(ch, ' ' | '\t' | '\n' | '\r' | '\0' | '\u{000b}'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Context<'static> {
        Context::default()
    }

    #[test]
    fn host_expression() {
        let ctx = open();
        assert!(validate("HostField", "", &ctx).unwrap().is_empty());
        assert!(validate(r".\HostField", "   ", &ctx).unwrap().is_empty());
        for value in [
            "10.0.0.1",
            "10.0.0.0/24",
            "fe80::1",
            "aa:bb:cc:dd:ee:ff",
            "10.0.0.1 and 10.0.0.2",
            "10.0.0.1 or not fe80::1",
            "NOT 10.1.1.1",
            "AA-BB-CC-DD-EE-FF and 10.0.0.0/24",
        ] {
            assert!(
                validate(r".\HostField", value, &ctx).unwrap().is_empty(),
                "{value}"
            );
        }
        assert_eq!(
            validate("HostField", "foo bar", &ctx).unwrap(),
            vec![
                "invalid token foo".to_string(),
                "invalid token bar".to_string()
            ]
        );
        assert_eq!(
            validate("HostField", "10.0.0.1/33", &ctx).unwrap(),
            vec!["invalid token 10.0.0.1/33".to_string()]
        );
        assert_eq!(
            validate(r".\HostField", "10.0.0.1 10.0.0.2", &ctx).unwrap(),
            vec!["unexpected token at 1 (10.0.0.2)".to_string()]
        );
        assert_eq!(
            validate("HostField", "and 10.0.0.1", &ctx).unwrap(),
            vec!["unexpected token at 0 (and)".to_string()]
        );
        assert_eq!(
            validate("HostField", "10.0.0.1 10.0.0.2 and", &ctx).unwrap(),
            vec![
                "unexpected token at 1 (10.0.0.2)".to_string(),
                "unexpected token at 2 (and)".to_string()
            ]
        );
        assert_eq!(
            normalize(r".\HostField", "10.0.0.1 and 10.0.0.2", &ctx).unwrap(),
            "10.0.0.1 and 10.0.0.2"
        );
    }

    #[test]
    fn interface_uses_logical_keys_when_present() {
        let loaded = Context {
            interface_keys: &["lan", "wan"],
            multiple: true,
            ..Context::default()
        };
        assert!(validate(r".\InterfaceField", "lan,wan", &loaded)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate("InterfaceField", "lan,igb0", &loaded).unwrap(),
            vec!["Option [igb0] not in list.".to_string()]
        );
        let single = Context {
            interface_keys: &["lan"],
            ..Context::default()
        };
        assert_eq!(
            validate(r".\InterfaceField", "igb0", &single).unwrap(),
            vec!["Option [] not in list.".to_string()]
        );
        // Diagnostics device names round-trip only while the key list is empty.
        assert!(validate(r".\InterfaceField", "igb0", &open())
            .unwrap()
            .is_empty());
        assert_eq!(
            normalize("InterfaceField", "lan,wan", &loaded).unwrap(),
            "lan,wan"
        );
    }

    #[test]
    fn origin_canonical_form() {
        let ctx = open();
        assert!(validate(r".\OriginField", "", &ctx).unwrap().is_empty());
        assert!(validate("OriginField", "HTTP://Example.COM:80", &ctx)
            .unwrap()
            .is_empty());
        assert!(validate("OriginField", "https://[2001:DB8::1]", &ctx)
            .unwrap()
            .is_empty());
        assert_eq!(
            normalize(r".\OriginField", "HTTP://Example.COM:80", &ctx).unwrap(),
            "http://example.com"
        );
        assert_eq!(
            normalize(
                "OriginField",
                "https://Example.COM:443,http://A.test:8080",
                &ctx
            )
            .unwrap(),
            "https://example.com,http://a.test:8080"
        );
        assert_eq!(
            normalize("OriginField", "http://Example.COM/a", &ctx).unwrap(),
            "http://Example.COM/a"
        );
        for (raw, stored) in [
            ("http://example.com:", "http://example.com"),
            ("http://example.com:080", "http://example.com"),
            ("http://[::1]:", "http://[::1]"),
            ("http://[::1]:080", "http://[::1]"),
            ("https://example.com:80", "https://example.com:80"),
            ("http://example.com:443", "http://example.com:443"),
            ("http://127.0.0.1.", "http://127.0.0.1."),
            ("http://00", "http://00"),
            ("http://[::FFFF:192.0.2.1]", "http://[::ffff:192.0.2.1]"),
        ] {
            assert_eq!(
                normalize("OriginField", raw, &ctx).unwrap(),
                stored,
                "{raw}"
            );
            assert!(
                validate("OriginField", raw, &ctx).unwrap().is_empty(),
                "{raw}"
            );
        }
        assert_eq!(
            validate("OriginField", "http://example.com/x", &ctx).unwrap(),
            vec!["\"http://example.com/x\" is invalid. Enter an HTTP origin using scheme, hostname and optional port without a path.".to_string()]
        );
        assert_eq!(
            validate(
                r".\OriginField",
                "http://ok.example,ftp://files.example",
                &ctx
            )
            .unwrap(),
            vec!["\"ftp://files.example\" is invalid. Enter an HTTP origin using scheme, hostname and optional port without a path.".to_string()]
        );
        assert_eq!(
            validate("OriginField", "http://0", &ctx).unwrap(),
            vec!["\"http://0\" is invalid. Enter an HTTP origin using scheme, hostname and optional port without a path.".to_string()]
        );
        for raw in [
            "http://example.com:0",
            "http://example.com#",
            "http://ex_ample.com",
        ] {
            assert_eq!(normalize("OriginField", raw, &ctx).unwrap(), raw, "{raw}");
            assert!(
                !validate("OriginField", raw, &ctx).unwrap().is_empty(),
                "{raw}"
            );
        }
    }

    #[test]
    fn vip_link_local_skips_vip_catalog() {
        let ctx = Context {
            siblings: &[("interface", "lan")],
            ..Context::default()
        };
        assert!(validate("VipLinkLocalField", "", &ctx).unwrap().is_empty());
        assert!(validate(r".\VipLinkLocalField", "fe80::1", &ctx)
            .unwrap()
            .is_empty());
        assert!(validate("VipLinkLocalField", "FE80::abcd", &ctx)
            .unwrap()
            .is_empty());
        let message = "Please specify an IPv6 link-local address without a zone index or netmask.";
        for value in ["::1", "fe80::1%em0", "fe80::1/64", "1.2.3.4", "fec0::1"] {
            assert_eq!(
                validate(r".\VipLinkLocalField", value, &ctx).unwrap(),
                vec![message.to_string()],
                "{value}"
            );
        }
        assert_eq!(
            normalize("VipLinkLocalField", "fe80::1", &ctx).unwrap(),
            "fe80::1"
        );
    }

    #[test]
    fn alias_reflector_and_skipped_catalogs() {
        let ctx = open();
        assert!(validate(r".\AliasReflector", "", &ctx).unwrap().is_empty());
        for value in ["host", "*.example.com", "*", "a.example,b.example"] {
            assert!(
                validate("AliasReflector", value, &ctx).unwrap().is_empty(),
                "{value}"
            );
        }
        assert_eq!(
            validate(r".\AliasReflector", "1.2.3.4", &ctx).unwrap(),
            vec!["[1.2.3.4] is not a valid host/domain name.".to_string()]
        );
        assert_eq!(
            normalize("AliasReflector", "  *.Example.com  ", &ctx).unwrap(),
            "*.Example.com"
        );
        assert!(
            validate(r".\PolicyContentField", "classtype.trojan-activity", &ctx)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            normalize("PolicyContentField", "classtype.trojan-activity", &ctx).unwrap(),
            "classtype.trojan-activity"
        );
        assert!(validate(r".\GatewayGroupItemField", "WAN_GW,WAN_GW2", &ctx)
            .unwrap()
            .is_empty());
        assert_eq!(
            normalize("GatewayGroupItemField", "GW_A|1", &ctx).unwrap(),
            "GW_A|1"
        );
        let unbound = Context {
            interface_keys: &["lan"],
            multiple: true,
            ..Context::default()
        };
        assert!(validate(r".\UnboundInterfaceField", "lan,ovpnc1", &unbound)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate("UnboundInterfaceField", "lan,em0", &unbound).unwrap(),
            vec!["Option [em0] not in list.".to_string()]
        );
        assert!(validate("TextField", "x", &ctx).is_none());
        assert!(normalize(r".\AliasContentField", "10.0.0.1", &ctx).is_none());
    }
}
