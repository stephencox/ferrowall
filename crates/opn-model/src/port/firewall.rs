//! Firewall leaf types from `OPNsense\Firewall\FieldTypes`.
//!
//! `AliasContentField` is not owned. Its check depends on the selected alias type.

use std::collections::HashSet;
use std::sync::OnceLock;

use regex::Regex;

use super::Context;

const ALIAS_SHAPE: &str = "The name must start with a letter or single underscore, be less than 32 characters and only consist of alphanumeric characters or underscores.";
const ALIAS_SERVICE: &str = "Reserved protocol or service names may not be used";
const GROUP_CHARS: &str = "Only letters, digits and underscores are allowed as the group name.";
const GROUP_LENGTH: &str = "The group name shall not be longer than 15 characters.";
const GROUP_DIGIT: &str = "The group name shall not start or end with a digit.";
const GROUP_INTERFACE: &str =
    "The specified group name is already used by an interface. Please choose another name.";
const SEQUENCE_MESSAGE: &str = "Sequence shall be between 1 and 999999.";
const PORT_MESSAGE: &str = "Please specify a valid port number, well-known name, alias or range.";
const NETWORK_MESSAGE: &str = " is not a valid source IP address or alias.";

/// pf keywords copied from `AliasNameField`.
const RESERVED_ALIAS_WORDS: &[&str] = &[
    "af-to",
    "all",
    "allow-opts",
    "allow-related",
    "altq",
    "anchor",
    "antispoof",
    "any",
    "bandwidth",
    "binat",
    "binat-anchor",
    "binat-to",
    "bitmask",
    "block",
    "block-policy",
    "bridge-to",
    "buckets",
    "cbq",
    "code",
    "codelq",
    "debug",
    "divert-reply",
    "divert-to",
    "dnpipe",
    "dnqueue",
    "drop",
    "dup-to",
    "endpoint-independent",
    "ether",
    "fail-policy",
    "fairq",
    "fastroute",
    "file",
    "fingerprints",
    "flags",
    "floating",
    "flush",
    "for",
    "fragment",
    "from",
    "global",
    "group",
    "hfsc",
    "hogs",
    "hostid",
    "icmp-type",
    "icmp6-type",
    "if-bound",
    "in",
    "include",
    "inet",
    "inet6",
    "interval",
    "keep",
    "keepcounters",
    "l3",
    "label",
    "limit",
    "linkshare",
    "load",
    "log",
    "loginterface",
    "map-e-portset",
    "match",
    "matches",
    "max",
    "max-mss",
    "max-pkt-rate",
    "max-pkt-size",
    "max-src-conn",
    "max-src-conn-rate",
    "max-src-nodes",
    "max-src-states",
    "min-ttl",
    "modulate",
    "nat",
    "nat-anchor",
    "nat-to",
    "no",
    "no-df",
    "no-route",
    "no-sync",
    "on",
    "optimization",
    "os",
    "out",
    "overload",
    "pass",
    "pflow",
    "port",
    "prefer-ipv6-nexthop",
    "prio",
    "priority",
    "priq",
    "probability",
    "proto",
    "qlimit",
    "queue",
    "quick",
    "random",
    "random-id",
    "rdr",
    "rdr-anchor",
    "rdr-to",
    "realtime",
    "reassemble",
    "received-on",
    "reply-to",
    "require-order",
    "return",
    "return-icmp",
    "return-icmp6",
    "return-rst",
    "ridentifier",
    "round-robin",
    "route",
    "route-to",
    "rtable",
    "rule",
    "ruleset-optimization",
    "scrub",
    "set",
    "set-tos",
    "skip",
    "sloppy",
    "source-hash",
    "source-track",
    "state",
    "state-defaults",
    "state-policy",
    "static-port",
    "sticky-address",
    "syncookies",
    "synproxy",
    "table",
    "tag",
    "tagged",
    "target",
    "tbrsize",
    "timeout",
    "to",
    "tos",
    "ttl",
    "upperlimit",
    "urpf-failed",
    "user",
];

const TOS_NAMES: &[&str] = &[
    "",
    "lowdelay",
    "critical",
    "inetcontrol",
    "netcontrol",
    "throughput",
    "reliability",
    "ef",
    "af11",
    "af12",
    "af13",
    "af21",
    "af22",
    "af23",
    "af31",
    "af32",
    "af33",
    "af41",
    "af42",
    "af43",
    "cs0",
    "cs1",
    "cs2",
    "cs3",
    "cs4",
    "cs5",
    "cs6",
    "cs7",
];

const SNAT_MODES: &[&str] = &["automatic", "hybrid", "advanced", "disabled"];

/// `.\Class` or `Class`. Unknown names, including `AliasContentField`, are `None`.
fn class_name(type_name: &str) -> Option<&str> {
    let name = type_name.strip_prefix(".\\").unwrap_or(type_name);
    match name {
        "AliasNameField"
        | "GroupNameField"
        | "TosField"
        | "ScheduleField"
        | "SNatModeField"
        | "CategoryField"
        | "FilterSequenceField"
        | "DNatSequenceField"
        | "PortMappedField"
        | "NetworkMappedField"
        | "DNatAssociatedRuleField"
        | "CategoryMapField" => Some(name),
        _ => None,
    }
}

pub fn validate(type_name: &str, value: &str, ctx: &Context<'_>) -> Option<Vec<String>> {
    Some(match class_name(type_name)? {
        "AliasNameField" => alias_name_messages(value),
        "GroupNameField" => group_name_messages(value, ctx),
        "TosField" => list_messages(value, ctx.multiple, tos_ok),
        "ScheduleField" => schedule_messages(value, ctx),
        "SNatModeField" => list_messages(value, ctx.multiple, snat_mode_ok),
        "CategoryField" => category_messages(value),
        "FilterSequenceField" | "DNatSequenceField" => sequence_messages(value),
        "PortMappedField" => port_mapped_messages(value, ctx),
        "NetworkMappedField" | "DNatAssociatedRuleField" => network_alias_messages(value, ctx),
        "CategoryMapField" => category_map_messages(value),
        _ => return None,
    })
}

pub fn normalize(type_name: &str, value: &str, _ctx: &Context<'_>) -> Option<String> {
    Some(match class_name(type_name)? {
        // PortField lowercases a well-known name. DNat enables that option.
        "PortMappedField" => crate::fields::normalize_port(value, true),
        // DNatAssociatedRuleField::setValue always stores an empty string.
        // A legacy XML value of `pass` also writes the sibling `pass` field;
        // normalize only returns this leaf.
        "DNatAssociatedRuleField" => String::new(),
        // NetworkMappedField copies an XML value onto sibling address/network
        // fields. The leaf itself is unchanged. CategoryMapField would rewrite
        // sibling category names to UUIDs; the gap is the missing catalog.
        // Sequence fields do not rewrite a value that is already present, and
        // the next number (end of the list, plus 100) is not assigned here.
        // SNatModeField's load hook copies `nat.outbound.mode` and is not
        // applied, because Context has no outbound mode.
        _ => value.to_string(),
    })
}

fn alias_name_messages(value: &str) -> Vec<String> {
    // Empty skips the callback. `'' != null` is false in PHP.
    if value.is_empty() {
        return Vec::new();
    }
    let mut messages = Vec::new();
    if !alias_shape_ok(value) {
        messages.push(ALIAS_SHAPE.to_string());
    }
    if RESERVED_ALIAS_WORDS.contains(&value) {
        messages.push(format!(
            "The name cannot be the internally reserved keyword \"{value}\"."
        ));
    }
    // Util::getservbyname is case-sensitive. getprotobyname is not, and a
    // protocol number of 0 is falsy, so those names are not reserved.
    if is_service_name(value) || is_protocol_name(value) {
        messages.push(ALIAS_SERVICE.to_string());
    }
    messages
}

fn alias_shape_ok(value: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern = PATTERN.get_or_init(|| {
        Regex::new(r"^([a-zA-Z]|(([_a-zA-Z][a-zA-Z0-9]|[a-zA-Z][_a-zA-Z0-9])[_a-zA-Z0-9]{0,29}))$")
            .expect("alias name pattern")
    });
    pattern.is_match(value)
}

fn is_protocol_name(value: &str) -> bool {
    crate::fields::PROTOCOL_NAMES
        .iter()
        .any(|name| name.eq_ignore_ascii_case(value))
}

/// `Util::getservbyname`: names and aliases from `/etc/services`, skipping the port column.
fn is_service_name(value: &str) -> bool {
    static NAMES: OnceLock<HashSet<String>> = OnceLock::new();
    NAMES.get_or_init(load_service_names).contains(value)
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

fn group_name_messages(value: &str, ctx: &Context<'_>) -> Vec<String> {
    let mut messages = Vec::new();
    if group_chars_bad(value) {
        messages.push(GROUP_CHARS.to_string());
    }
    // PHP `empty("0")` is true, so the length check does not see "0".
    if !value.is_empty() && value != "0" && value.len() > 15 {
        messages.push(GROUP_LENGTH.to_string());
    }
    if group_digit_edge(value) {
        messages.push(GROUP_DIGIT.to_string());
    }
    // The PHP reads the config root. The message is an interface collision.
    // An empty `interface_keys` skips it so a config round-trips. Virtual
    // interfaces are not distinguished: PHP allows the name when that node
    // has a `virtual` child, and Context does not carry the flag.
    if !ctx.interface_keys.is_empty() && ctx.interface_keys.contains(&value) {
        messages.push(GROUP_INTERFACE.to_string());
    }
    messages
}

fn group_chars_bad(value: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern = PATTERN.get_or_init(|| Regex::new(r"[^a-zA-Z0-9_]+").expect("group chars"));
    pattern.is_match(value)
}

fn group_digit_edge(value: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern = PATTERN.get_or_init(|| Regex::new(r"^[0-9]|[0-9]$").expect("group digit"));
    pattern.is_match(value)
}

fn tos_ok(value: &str) -> bool {
    TOS_NAMES.contains(&value) || tos_hex_ok(value)
}

/// Keys are `0x` plus `dechex` (lowercase, no pad): `0x0`, `0xa`, `0xff`.
fn tos_hex_ok(value: &str) -> bool {
    let Some(hex) = value.strip_prefix("0x") else {
        return false;
    };
    if hex.is_empty() || hex.len() > 2 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return false;
    }
    if hex.bytes().any(|byte| byte.is_ascii_uppercase()) || (hex.len() > 1 && hex.starts_with('0'))
    {
        return false;
    }
    u8::from_str_radix(hex, 16).is_ok()
}

fn snat_mode_ok(value: &str) -> bool {
    SNAT_MODES.contains(&value)
}

/// Single-select PHP calls `getValidationMessage()` with no token, so `%s` is empty.
fn list_messages(value: &str, multiple: bool, ok: fn(&str) -> bool) -> Vec<String> {
    if value.is_empty() {
        return Vec::new();
    }
    let tokens: Vec<&str> = if multiple {
        value.split(',').collect()
    } else {
        vec![value]
    };
    let mut messages = Vec::new();
    for token in tokens {
        if ok(token) {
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

/// Schedule names come from `schedules/schedule`. An empty list skips membership.
fn schedule_messages(value: &str, ctx: &Context<'_>) -> Vec<String> {
    if value.is_empty() || ctx.schedule_names.is_empty() {
        return Vec::new();
    }
    if ctx.schedule_names.contains(&value) {
        return Vec::new();
    }
    vec![format!("Option [{value}] not in list.")]
}

/// Category names come from the Firewall Category model. Context has no
/// category list, so membership is skipped. The gap is the missing catalog.
fn category_messages(_value: &str) -> Vec<String> {
    Vec::new()
}

/// CategoryMapField rewrites sibling category names to UUIDs. Context has no
/// category id catalog, so there is nothing to validate. The gap is the
/// missing catalog.
fn category_map_messages(_value: &str) -> Vec<String> {
    Vec::new()
}

/// `AutoNumberField` integer plus min/max. Firewall models set 1..=999999
/// (`Filter.xml`, `DNat.xml`). The next number is not chosen here.
fn sequence_messages(value: &str) -> Vec<String> {
    if value.is_empty() {
        return Vec::new();
    }
    let mut messages = Vec::new();
    if !php_filter_int(value) {
        messages.push(SEQUENCE_MESSAGE.to_string());
    }
    if !php_minmax(value, 1.0, 999_999.0) {
        messages.push(SEQUENCE_MESSAGE.to_string());
    }
    messages
}

/// `FILTER_VALIDATE_INT`: trimmed, optional sign, no leading zero, fits in i64.
fn php_filter_int(value: &str) -> bool {
    let trimmed = value.trim();
    let (negative, digits) = if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest)
    } else if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest)
    } else {
        (false, trimmed)
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    if digits.len() > 1 && digits.starts_with('0') {
        return false;
    }
    let Ok(magnitude) = digits.parse::<u64>() else {
        return false;
    };
    if negative {
        magnitude <= i64::MAX as u64 + 1
    } else {
        magnitude <= i64::MAX as u64
    }
}

/// `MinMaxValidator`: `is_numeric`, then compare. Non-integers such as `1.5`
/// can pass this check and still fail `IntegerValidator`.
fn php_minmax(value: &str, min: f64, max: f64) -> bool {
    let Some(number) = php_numeric(value) else {
        return false;
    };
    number >= min && number <= max
}

fn php_numeric(value: &str) -> Option<f64> {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern = PATTERN.get_or_init(|| {
        Regex::new(r"^[+-]?(?:(?:\d+\.?\d*)|(?:\.\d+))(?:[eE][+-]?\d+)?$").expect("is_numeric")
    });
    let trimmed = value.trim();
    if !pattern.is_match(trimmed) {
        return None;
    }
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
}

fn port_mapped_messages(value: &str, ctx: &Context<'_>) -> Vec<String> {
    if value.is_empty() {
        return Vec::new();
    }
    // The class only stringifies XML, then uses PortField. Every core field
    // enables well-known names, ranges, and aliases. Alias names are loaded
    // from the alias model. Context has no alias catalog, so those tokens
    // fail closed. The gap is the missing catalog.
    let tokens: Vec<&str> = if ctx.multiple {
        value.split(',').collect()
    } else {
        vec![value]
    };
    let mut messages = Vec::new();
    for token in tokens {
        if port_token_ok(token) {
            continue;
        }
        messages.push(PORT_MESSAGE.to_string());
    }
    messages
}

fn port_token_ok(token: &str) -> bool {
    if crate::fields::port_ok(token, false, true, true) {
        return true;
    }
    // setValue lowercases a well-known name before the list check.
    let normalized = crate::fields::normalize_port(token, true);
    normalized != token && crate::fields::port_ok(&normalized, false, true, true)
}

fn network_alias_messages(value: &str, ctx: &Context<'_>) -> Vec<String> {
    if value.is_empty() {
        return Vec::new();
    }
    let tokens: Vec<&str> = if ctx.multiple {
        value.split(',').collect()
    } else {
        vec![value]
    };
    let mut messages = Vec::new();
    for token in tokens {
        if network_alias_token_ok(token, ctx) {
            continue;
        }
        // `defaultValidationMessage` already includes the whole field value.
        messages.push(format!("{value}{NETWORK_MESSAGE}"));
    }
    messages
}

fn network_alias_token_ok(token: &str, ctx: &Context<'_>) -> bool {
    if token == "any" || token == "(self)" {
        return true;
    }
    // Bare address or subnet. PHP `isSubnet` does not require host bits clear.
    if crate::fields::network_ok(token, false, ",", false, true, false, "") {
        return true;
    }
    // Interface nets, `ifname + "ip"`, and non-port aliases. No alias catalog
    // is available. An empty interface list skips membership so names round-trip.
    // The gap for aliases, and for categories elsewhere, is the missing
    // catalog. `ifnameip` is accepted for every key: PHP suppresses it
    // for virtual interfaces, and Context has no virtual flag.
    if ctx.interface_keys.is_empty() {
        return !token.is_empty();
    }
    if ctx.interface_keys.contains(&token) {
        return true;
    }
    match token.strip_suffix("ip") {
        Some(base) if !base.is_empty() => ctx.interface_keys.contains(&base),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Context<'static> {
        Context::default()
    }

    #[test]
    fn alias_name_rules() {
        let ctx = ctx();
        assert!(validate(r".\AliasNameField", "", &ctx).unwrap().is_empty());
        assert!(validate("AliasNameField", "web_servers", &ctx)
            .unwrap()
            .is_empty());
        assert!(validate(r".\AliasNameField", "_web1", &ctx)
            .unwrap()
            .is_empty());
        assert!(validate(r".\AliasNameField", &"a".repeat(31), &ctx)
            .unwrap()
            .is_empty());
        assert_eq!(
            normalize(r".\AliasNameField", "web_servers", &ctx).unwrap(),
            "web_servers"
        );

        let shape = validate(r".\AliasNameField", "__web", &ctx).unwrap();
        assert_eq!(shape, vec![ALIAS_SHAPE.to_string()]);
        assert_eq!(
            validate(r".\AliasNameField", &"a".repeat(32), &ctx).unwrap(),
            vec![ALIAS_SHAPE.to_string()]
        );
        assert!(validate(r".\AliasNameField", "1web", &ctx)
            .unwrap()
            .iter()
            .any(|message| message == ALIAS_SHAPE));

        assert_eq!(
            validate(r".\AliasNameField", "pass", &ctx).unwrap(),
            vec!["The name cannot be the internally reserved keyword \"pass\".".to_string()]
        );
        assert_eq!(
            validate(r".\AliasNameField", "tcp", &ctx).unwrap(),
            vec![ALIAS_SERVICE.to_string()]
        );
        assert_eq!(
            validate(r".\AliasNameField", "http", &ctx).unwrap(),
            vec![ALIAS_SERVICE.to_string()]
        );
        assert!(validate(r".\AliasContentField", "10.0.0.1", &ctx).is_none());
        assert!(normalize("AliasContentField", "10.0.0.1", &ctx).is_none());
    }

    #[test]
    fn group_name_rules() {
        let ctx = ctx();
        assert!(validate(r".\GroupNameField", "", &ctx).unwrap().is_empty());
        assert!(validate("GroupNameField", "lan_group", &ctx)
            .unwrap()
            .is_empty());
        assert!(validate(r".\GroupNameField", &"a".repeat(15), &ctx)
            .unwrap()
            .is_empty());
        assert!(validate(r".\GroupNameField", "lan", &ctx)
            .unwrap()
            .is_empty());

        assert_eq!(
            validate(r".\GroupNameField", "1bad name", &ctx).unwrap(),
            vec![GROUP_CHARS.to_string(), GROUP_DIGIT.to_string()]
        );
        assert_eq!(
            validate(r".\GroupNameField", "abc1", &ctx).unwrap(),
            vec![GROUP_DIGIT.to_string()]
        );
        assert_eq!(
            validate(r".\GroupNameField", "0", &ctx).unwrap(),
            vec![GROUP_DIGIT.to_string()]
        );
        assert_eq!(
            validate(r".\GroupNameField", &"a".repeat(16), &ctx).unwrap(),
            vec![GROUP_LENGTH.to_string()]
        );
        assert_eq!(
            validate(r".\GroupNameField", "1234567890123456", &ctx).unwrap(),
            vec![GROUP_LENGTH.to_string(), GROUP_DIGIT.to_string()]
        );

        let used = Context {
            interface_keys: &["lan"],
            ..Context::default()
        };
        assert_eq!(
            validate(r".\GroupNameField", "lan", &used).unwrap(),
            vec![GROUP_INTERFACE.to_string()]
        );
        assert_eq!(
            normalize(r".\GroupNameField", "lan_group", &ctx).unwrap(),
            "lan_group"
        );
    }

    #[test]
    fn tos_value() {
        let ctx = ctx();
        for value in ["ef", "lowdelay", "af11", "cs0", "0x0", "0xa", "0xff"] {
            assert!(
                validate(r".\TosField", value, &ctx).unwrap().is_empty(),
                "{value}"
            );
            assert_eq!(normalize("TosField", value, &ctx).unwrap(), value);
        }
        assert!(validate(r".\TosField", "", &ctx).unwrap().is_empty());
        assert_eq!(
            validate(r".\TosField", "0x0A", &ctx).unwrap(),
            vec!["Option [] not in list.".to_string()]
        );
        assert_eq!(
            validate(r".\TosField", "AF11", &ctx).unwrap(),
            vec!["Option [] not in list.".to_string()]
        );
        let multiple = Context {
            multiple: true,
            ..Context::default()
        };
        assert_eq!(
            validate(r".\TosField", "ef,nope", &multiple).unwrap(),
            vec!["Option [nope] not in list.".to_string()]
        );

        assert!(validate(r".\SNatModeField", "automatic", &ctx)
            .unwrap()
            .is_empty());
        assert!(validate(r".\SNatModeField", "disabled", &ctx)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate(r".\SNatModeField", "nope", &ctx).unwrap(),
            vec!["Option [] not in list.".to_string()]
        );
    }

    #[test]
    fn sequence_integer_range() {
        let ctx = ctx();
        for value in ["", "1", "999999", "+1", " 999999 "] {
            assert!(
                validate(r".\FilterSequenceField", value, &ctx)
                    .unwrap()
                    .is_empty(),
                "{value:?}"
            );
            assert!(
                validate("DNatSequenceField", value, &ctx)
                    .unwrap()
                    .is_empty(),
                "{value:?}"
            );
        }
        assert_eq!(normalize(r".\FilterSequenceField", "", &ctx).unwrap(), "");
        assert_eq!(normalize(r".\DNatSequenceField", "40", &ctx).unwrap(), "40");
        let message = SEQUENCE_MESSAGE.to_string();
        assert_eq!(
            validate(r".\FilterSequenceField", "0", &ctx).unwrap(),
            vec![message.clone()]
        );
        assert_eq!(
            validate(r".\DNatSequenceField", "1000000", &ctx).unwrap(),
            vec![message.clone()]
        );
        assert_eq!(
            validate(r".\FilterSequenceField", "1.5", &ctx).unwrap(),
            vec![message.clone()]
        );
        assert_eq!(
            validate(r".\DNatSequenceField", "nope", &ctx).unwrap(),
            vec![message.clone(), message]
        );
    }

    #[test]
    fn mapped_ports_networks_and_catalog_gaps() {
        let ctx = ctx();
        assert!(validate(r".\ScheduleField", "office_hours", &ctx)
            .unwrap()
            .is_empty());
        assert!(validate(r".\CategoryField", "web", &ctx)
            .unwrap()
            .is_empty());
        assert_eq!(
            normalize(r".\CategoryMapField", "web", &ctx).unwrap(),
            "web"
        );
        assert!(validate(r".\PortMappedField", "443", &ctx)
            .unwrap()
            .is_empty());
        assert!(validate(r".\PortMappedField", "HTTP", &ctx)
            .unwrap()
            .is_empty());
        assert!(validate(r".\PortMappedField", "80-90", &ctx)
            .unwrap()
            .is_empty());
        assert_eq!(
            normalize(r".\PortMappedField", "HTTP", &ctx).unwrap(),
            "http"
        );
        assert_eq!(
            validate(r".\PortMappedField", "99999", &ctx).unwrap(),
            vec![PORT_MESSAGE.to_string()]
        );

        assert!(validate(r".\NetworkMappedField", "any", &ctx)
            .unwrap()
            .is_empty());
        assert!(validate(r".\NetworkMappedField", "(self)", &ctx)
            .unwrap()
            .is_empty());
        assert!(validate(r".\NetworkMappedField", "10.1.1.1", &ctx)
            .unwrap()
            .is_empty());
        assert!(validate(r".\NetworkMappedField", "10.0.0.0/8", &ctx)
            .unwrap()
            .is_empty());
        assert!(validate(r".\NetworkMappedField", "web_servers", &ctx)
            .unwrap()
            .is_empty());
        let keys = Context {
            interface_keys: &["lan"],
            ..Context::default()
        };
        assert!(validate(r".\NetworkMappedField", "lan", &keys)
            .unwrap()
            .is_empty());
        assert!(validate(r".\NetworkMappedField", "lanip", &keys)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate(r".\NetworkMappedField", "web_servers", &keys).unwrap(),
            vec!["web_servers is not a valid source IP address or alias.".to_string()]
        );
        assert!(validate(r".\DNatAssociatedRuleField", "10.0.0.1", &ctx)
            .unwrap()
            .is_empty());
        assert_eq!(
            normalize(r".\DNatAssociatedRuleField", "pass", &ctx).unwrap(),
            ""
        );
    }
}
