//! `Firewall/FieldTypes/AliasContentField.php`: an alias's content, one item per line, each
//! checked as its alias type (`type`, a sibling) asks: ports, hosts, networks, nested
//! aliases, MAC prefixes, IPv6 suffixes, ASNs, countries or OpenVPN group ids.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use super::super::{Context, Field, FieldState, FieldType};
use crate::firewall::util::{is_domain, is_port, is_wildcard};
use crate::firewall::{alias, children_at, text};
use crate::php;
use crate::validation::Validator;

#[derive(Debug, Clone, Copy)]
pub(super) struct AliasContentField;

/// What the checks look items up in.
struct Known {
    aliases: Vec<String>,
}

impl Known {
    fn is_alias(&self, name: &str) -> bool {
        !name.is_empty() && self.aliases.iter().any(|alias| alias == name)
    }
}

/// `getCountryCodes()`: `XK` (Kosovo, missing from IANA's list), then each code in the
/// contrib ISO 3166 table.
fn country_codes(ctx: &Context) -> Vec<String> {
    std::iter::once("XK".to_string())
        .chain(ctx.system.countries().split('\n').filter_map(|line| {
            let line = line.trim();
            (line.len() > 3 && !line.starts_with('#')).then(|| line.chars().take(2).collect())
        }))
        .collect()
}

/// `getUserGroups()`: the system groups' ids.
fn group_ids(ctx: &Context) -> Vec<String> {
    children_at(&ctx.document.root, &["system", "group"])
        .into_iter()
        .map(|group| text(group, "gid"))
        .collect()
}

fn invalid(ctx: &Context, message: &str, item: &str) -> String {
    php::sprintf(ctx.catalog.gettext(message), &[item])
}

fn ports(items: &[&str], ctx: &Context, known: &Known) -> Vec<String> {
    items
        .iter()
        .filter(|port| !known.is_alias(port) && !is_port(port, ctx.system))
        .map(|port| invalid(ctx, r#"Entry "%s" is not a valid port number."#, port))
        .collect()
}

/// `filter_var($asn, FILTER_VALIDATE_INT)` from 1 to 4294967296.
fn asns(items: &[&str], ctx: &Context) -> Vec<String> {
    items
        .iter()
        .filter(|asn| {
            !(php::filter_int(asn)
                && asn
                    .trim_matches([' ', '\t', '\n', '\r', '\x0b', '\0'])
                    .parse::<i64>()
                    .is_ok_and(|number| (1..=4_294_967_296).contains(&number)))
        })
        .map(|asn| invalid(ctx, r#"Entry "%s" is not a valid ASN."#, asn))
        .collect()
}

fn hosts(items: &[&str], ctx: &Context, known: &Known) -> Vec<String> {
    let message = r#"Entry "%s" is not a valid hostname, IP address or range."#;
    let mut messages = Vec::new();
    for host in items {
        let range: Vec<&str> = host.split('-').collect();
        let valid = if range.len() == 2 && php::is_ip_address(range[0]) {
            php::is_ip_address(range[1])
        } else if let Some(excluded) = host.strip_prefix('!') {
            php::is_ip_address(excluded)
                || known.is_alias(host)
                || php::is_ip_address(host)
                || is_domain(host)
        } else {
            known.is_alias(host) || php::is_ip_address(host) || is_domain(host)
        };
        if !valid {
            messages.push(invalid(ctx, message, host));
        }
    }
    messages
}

fn nested(items: &[&str], ctx: &Context, known: &Known) -> Vec<String> {
    items
        .iter()
        .filter(|host| !known.is_alias(host))
        .map(|host| invalid(ctx, r#"Entry "%s" is not a valid alias."#, host))
        .collect()
}

fn networks(items: &[&str], ctx: &Context, known: &Known) -> Vec<String> {
    let mut messages = Vec::new();
    for network in items {
        let parts: Vec<&str> = network.split('-').collect();
        let addresses = parts.iter().filter(|part| php::is_ip_address(part)).count();
        let others = parts
            .iter()
            .filter(|part| !php::is_ip_address(part) && !php_trim(part).is_empty())
            .count();
        let excluded = network.strip_prefix('!').is_some_and(|rest| {
            php::is_ip_address(rest) || php::is_subnet(rest) || is_wildcard(rest)
        });
        if excluded {
            continue;
        }
        let valid = known.is_alias(network)
            || php::is_ip_address(network)
            || php::is_subnet(network)
            || is_wildcard(network)
            || (addresses == 2 && others == 0);
        if !valid {
            messages.push(invalid(ctx, r#"Entry "%s" is not a network."#, network));
        }
    }
    messages
}

/// `trim()`'s default characters.
fn php_trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\x0b', '\0'])
}

fn ipv6_suffixes(items: &[&str], ctx: &Context) -> Vec<String> {
    items
        .iter()
        .filter(|suffix| !php::is_ip_address(&format!("0000{suffix}")))
        .map(|suffix| {
            invalid(
                ctx,
                r#"Entry "%s" is not a valid partial ipv6 address definition (e.g. ::1000)."#,
                suffix,
            )
        })
        .collect()
}

fn countries(items: &[&str], ctx: &Context) -> Vec<String> {
    let codes = country_codes(ctx);
    items
        .iter()
        .filter(|country| !codes.iter().any(|code| code == *country))
        .map(|country| invalid(ctx, r#"Entry "%s" is not a valid country code."#, country))
        .collect()
}

fn mac_prefixes(items: &[&str], ctx: &Context) -> Vec<String> {
    static MAC: LazyLock<Regex> = LazyLock::new(|| {
        // PCRE's `$` also matches before a final newline.
        Regex::new(r"(?i)^[0-9A-Fa-f]{2}(?:[:][0-9A-Fa-f]{2}){1,5}\n?$")
            .expect("the pattern is valid")
    });
    items
        .iter()
        .filter(|mac| !MAC.is_match(mac))
        .map(|mac| {
            invalid(
                ctx,
                r#"Entry "%s" is not a valid (partial) MAC address."#,
                mac,
            )
        })
        .collect()
}

fn groups(items: &[&str], ctx: &Context) -> Vec<String> {
    let ids = group_ids(ctx);
    items
        .iter()
        .filter(|group| !ids.iter().any(|id| id == *group))
        .map(|group| invalid(ctx, r#"Entry "%s" is not a valid group id."#, group))
        .collect()
}

impl FieldType for AliasContentField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\AliasContentField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    /// `getNodeData()`: each line, selected.
    fn node_data(&self, state: &FieldState, _ctx: &Context) -> Value {
        let mut items = Map::new();
        for item in state.value.split('\n') {
            items.insert(item.into(), json!({ "value": item, "selected": 1 }));
        }
        Value::Object(items)
    }

    fn parent_validators(
        &self,
        state: &FieldState,
        ctx: &Context,
        parent: &Field,
    ) -> Vec<Validator> {
        if state.value.is_empty() {
            return Vec::new();
        }
        let items: Vec<&str> = state.value.split('\n').collect();
        let kind = parent.child("type").map(Field::display).unwrap_or_default();
        let known = || Known {
            aliases: alias::names(ctx),
        };
        let messages = match kind.as_str() {
            "port" => ports(&items, ctx, &known()),
            "host" => hosts(&items, ctx, &known()),
            "geoip" => countries(&items, ctx),
            "network" => networks(&items, ctx, &known()),
            "networkgroup" => nested(&items, ctx, &known()),
            "mac" => mac_prefixes(&items, ctx),
            "dynipv6host" => ipv6_suffixes(&items, ctx),
            "asn" => asns(&items, ctx),
            "authgroup" => groups(&items, ctx),
            _ => return Vec::new(),
        };
        vec![Validator::Callback { messages }]
    }
}
