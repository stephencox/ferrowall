//! The helpers the legacy firewall pages call that only read the config, from
//! `legacy_bindings.inc` (`legacy_move_config_list_items()`, `legacy_list_aliases()`,
//! `get_alias_description()`), `util.inc` (`is_alias()`, `is_port()`, `is_portrange()`,
//! `is_portoralias()`, `is_ipaddroralias()`), `filter.inc` (`get_tos_values()`,
//! `get_protocols()`) and `www/guiconfig.inc` (`is_specialnet()`, `get_specialnets()`).
//!
//! The aliases are the Alias model's, its dynamic ones included, as `new Alias(true)` and
//! `Alias::getCachedData()` read them.

use serde_json::Value;

use crate::fields::{Context, SystemFiles};
use crate::firewall::util::{alias_summaries, is_service_name};
use crate::gettext::Catalog;
use crate::interfaces_inc::{legacy_config_get_enabled_interfaces, legacy_config_get_interfaces};
use crate::php;
use crate::Document;

/// `legacy_move_config_list_items($source, $id, $items)` over a list, `$id` as a page posts
/// it and `$items` the selected indices as posted (`None` when they aren't a list, which
/// leaves the list as it is). The rules before `$id` that aren't selected, then the selected
/// ones, then `$id`'s, then the rest, each index compared with `==` as PHP compares an int
/// with a string. An `$id` that is a number but not one of the list's keys (`"01"`) is
/// copied as PHP copies `$source[$id]`: nothing there, so `None`.
pub fn move_config_list_items<T: Clone>(
    source: &[T],
    id: &str,
    items: Option<&[String]>,
) -> Vec<Option<T>> {
    let all = || source.iter().cloned().map(Some).collect();
    let Some(items) = items else {
        return all();
    };
    // `is_numericint($id)`: a non-empty string of digits.
    if !php::ctype_digit(id) {
        return all();
    }
    let target: usize = id.parse().unwrap_or(usize::MAX);
    let selected = |index: usize| {
        items
            .iter()
            .any(|item| php::loose_eq(index.to_string().as_bytes(), item.as_bytes()))
    };
    let mut moved: Vec<Option<T>> = Vec::new();
    for (index, item) in source.iter().enumerate().take(target.min(source.len())) {
        if !selected(index) {
            moved.push(Some(item.clone()));
        }
    }
    for (index, item) in source.iter().enumerate() {
        if index != target && selected(index) {
            moved.push(Some(item.clone()));
        }
    }
    if target < source.len() {
        // `$source[$id]`: only the canonical spelling of an index is its key.
        let key = id == "0" || !id.starts_with('0');
        moved.push(key.then(|| source[target].clone()));
    }
    for (index, item) in source.iter().enumerate().skip(target.saturating_add(1)) {
        if !selected(index) {
            moved.push(Some(item.clone()));
        }
    }
    moved
}

/// `Alias::getCachedData()['aliases']['alias']`: each alias's fields, in the model's order.
fn aliases(ctx: &Context) -> Vec<serde_json::Map<String, Value>> {
    let content = ctx
        .models
        .node_content(r"OPNsense\Firewall\Alias", ctx)
        .ok()
        .flatten()
        .unwrap_or_default();
    content
        .pointer("/aliases/alias")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|aliases| aliases.values())
        .filter_map(Value::as_object)
        .cloned()
        .collect()
}

fn field(alias: &serde_json::Map<String, Value>, key: &str) -> String {
    match alias.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

/// `Util::getAliasByName($name)`: the alias of that name, none for an empty name.
fn alias_by_name(ctx: &Context, name: &str) -> Option<serde_json::Map<String, Value>> {
    if php::empty(name) {
        return None;
    }
    aliases(ctx)
        .into_iter()
        .find(|alias| field(alias, "name") == name)
}

/// `Util::getPortAlias($name)`: the ports of the port alias of that name, its nested
/// port aliases' ports in their place (each alias once), every port once.
pub fn port_alias(ctx: &Context, name: &str) -> Vec<String> {
    let all = aliases(ctx);
    let mut seen = Vec::new();
    port_alias_in(&all, name, &mut seen)
}

fn port_alias_in(
    all: &[serde_json::Map<String, Value>],
    name: &str,
    seen: &mut Vec<String>,
) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for alias in all {
        if php::empty(name) || field(alias, "name") != name || field(alias, "type") != "port" {
            continue;
        }
        seen.push(name.to_string());
        let content = field(alias, "content");
        let items: Vec<&str> = if content.is_empty() {
            Vec::new()
        } else {
            content.split('\n').collect()
        };
        for item in items {
            let nested = !php::empty(item) && all.iter().any(|other| field(other, "name") == item);
            if nested {
                if !seen.iter().any(|done| done == item) {
                    for port in port_alias_in(all, item, &mut seen.clone()) {
                        if !result.contains(&port) {
                            result.push(port);
                        }
                    }
                }
            } else if !result.iter().any(|port| port == item) {
                result.push(item.to_string());
            }
        }
    }
    result
}

/// `legacy_list_aliases($type)`: each alias's name and type, the internal ones left out;
/// for `port` only the port aliases, for anything else every other kind.
pub fn list_aliases(ctx: &Context, kind: &str) -> Vec<(String, String)> {
    aliases(ctx)
        .iter()
        .filter_map(|alias| {
            let found = field(alias, "type");
            let wanted = match found.as_str() {
                "internal" => false,
                "port" => kind == "port",
                _ => kind != "port",
            };
            wanted.then(|| (field(alias, "name"), found))
        })
        .collect()
}

/// `is_alias($name)` (`Util::isAlias($name)`): an alias of that name exists.
pub fn is_alias(ctx: &Context, name: &str) -> bool {
    alias_by_name(ctx, name).is_some()
}

/// `get_alias_description($name)` (`Util::aliasSummary()`): the alias's description in
/// bold and its first ten items, or `None` when there is no such alias.
pub fn alias_description(ctx: &Context, name: &str) -> Option<String> {
    let content = ctx
        .models
        .node_content(r"OPNsense\Firewall\Alias", ctx)
        .ok()
        .flatten()
        .unwrap_or_default();
    alias_summaries(&content)
        .into_iter()
        .find(|(found, _)| found == name)
        .map(|(_, summary)| summary)
}

/// `is_port($port)` (`Util::isPort($port, false)`): one port, 1 to 65535 without leading
/// zeros, or a service name from `/etc/services`; never a range.
pub fn is_port(system: &SystemFiles, port: &str) -> bool {
    let number = php::filter_int(port)
        && php::ctype_digit(port)
        && port
            .parse::<u32>()
            .is_ok_and(|port| (1..=65535).contains(&port));
    !port.contains(':') && (number || is_service_name(port, system))
}

/// `is_portrange($portrange)`: two ports around one `:`, in either order.
pub fn is_portrange(system: &SystemFiles, range: &str) -> bool {
    let ports: Vec<&str> = range.split(':').collect();
    ports.len() == 2 && ports.iter().all(|port| is_port(system, port))
}

/// `is_portoralias($port)`: a port alias with content (`Util::isPortAlias()`), or a port.
pub fn is_portoralias(ctx: &Context, port: &str) -> bool {
    let port_alias = alias_by_name(ctx, port).is_some_and(|alias| {
        field(&alias, "type") == "port" && !php::empty(&field(&alias, "content"))
    });
    port_alias || is_port(ctx.system, port)
}

/// `is_ipaddroralias($ipaddr)`: an alias that can be used (`Util::isAlias($name, true)`: a
/// port alias only with content), or an address.
pub fn is_ipaddroralias(ctx: &Context, address: &str) -> bool {
    let usable = alias_by_name(ctx, address).is_some_and(|alias| {
        !(field(&alias, "type") == "port" && php::empty(&field(&alias, "content")))
    });
    usable || is_ipaddr(address)
}

/// `is_ipaddrv4()`: what `long2ip(ip2long())` gives back unchanged.
pub fn is_ipaddrv4(text: &str) -> bool {
    text.parse::<std::net::Ipv4Addr>()
        .is_ok_and(|address| address.to_string() == text)
}

/// `is_ipaddrv6()`: an IPv6 address, a link-local one with its `%zone`.
pub fn is_ipaddrv6(text: &str) -> bool {
    let address = match text.split_once('%') {
        Some((address, _)) if is_linklocal(address) => address,
        _ => text,
    };
    address.contains(':') && !address.contains('/') && address.parse::<std::net::Ipv6Addr>().is_ok()
}

fn is_linklocal(text: &str) -> bool {
    text.parse::<std::net::Ipv6Addr>()
        .is_ok_and(|address| address.segments()[0] & 0xffc0 == 0xfe80)
}

/// `is_ipaddr()`: an IPv4 or an IPv6 address.
pub fn is_ipaddr(text: &str) -> bool {
    is_ipaddrv4(text) || is_ipaddrv6(text)
}

/// `is_specialnet($net)`: `any`, `(self)`, an enabled interface's network, or its address
/// (`<name>ip`) when it isn't virtual.
pub fn is_specialnet(doc: &Document, net: &str) -> bool {
    let loose = |a: &str| php::loose_eq(a.as_bytes(), net.as_bytes());
    if loose("any") || loose("(self)") {
        return true;
    }
    legacy_config_get_enabled_interfaces(doc)
        .iter()
        .any(|(name, iface)| {
            loose(name) || (iface.get("virtual").is_none() && loose(&format!("{name}ip")))
        })
}

/// `get_specialnets($only_enabled)`: `any`, the firewall, and each interface's network and
/// (when it isn't virtual) address, its description escaped by `htmlspecialchars()`.
pub fn specialnets(doc: &Document, catalog: &Catalog, only_enabled: bool) -> Vec<(String, String)> {
    let mut nets = vec![
        ("any".to_string(), catalog.gettext("any").to_string()),
        (
            "(self)".to_string(),
            catalog.gettext("This Firewall").to_string(),
        ),
    ];
    let interfaces = if only_enabled {
        legacy_config_get_enabled_interfaces(doc)
    } else {
        legacy_config_get_interfaces(doc, None)
    };
    for (name, iface) in &interfaces {
        let descr = php::htmlspecialchars(
            iface
                .get("descr")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        );
        nets.push((name.clone(), format!("{descr} {}", catalog.gettext("net"))));
        if iface.get("virtual").is_none() {
            nets.push((
                format!("{name}ip"),
                format!("{descr} {}", catalog.gettext("address")),
            ));
        }
    }
    nets
}

/// `get_tos_values($blank_label)`: no change, the named classes, the DSCP classes, then
/// every value from `0x0` to `0xff`.
pub fn tos_values(catalog: &Catalog, blank_label: &str) -> Vec<(String, String)> {
    let mut values = vec![(String::new(), blank_label.to_string())];
    for name in [
        "lowdelay",
        "critical",
        "inetcontrol",
        "netcontrol",
        "throughput",
        "reliability",
    ] {
        values.push((name.to_string(), catalog.gettext(name).to_string()));
    }
    values.push(("ef".to_string(), "EF".to_string()));
    for class in [11, 12, 13, 21, 22, 23, 31, 32, 33, 41, 42, 43] {
        values.push((format!("af{class}"), format!("AF{class}")));
    }
    for class in 0..=7 {
        values.push((format!("cs{class}"), format!("CS{class}")));
    }
    for value in 0..=255 {
        values.push((format!("0x{value:x}"), format!("0x{value:02X}")));
    }
    values
}

/// `get_protocols()`: the common protocols, then each one `/etc/protocols` names with a
/// number above zero, upper-cased, not an IPv6 extension header and not already listed.
pub fn protocols(system: &SystemFiles) -> Vec<String> {
    let mut protocols: Vec<String> = [
        "any", "TCP", "UDP", "TCP/UDP", "ICMP", "ESP", "AH", "GRE", "IGMP", "PIM", "OSPF",
    ]
    .map(String::from)
    .to_vec();
    let extensions = [
        "IPV6-ROUTE",
        "IPV6-FRAG",
        "IPV6-OPTS",
        "IPV6-NONXT",
        "MOBILITY-HEADER",
    ];
    for line in system.protocols().split('\n') {
        if line.starts_with('#') {
            continue;
        }
        let parts = php::split_whitespace_runs(line);
        let above_zero = parts
            .get(1)
            .is_some_and(|number| match php::numeric_value(number) {
                Some(value) => value > php::Number::Int(0),
                // A string that isn't a number is compared with "0" as a string.
                None => number.as_bytes() > b"0".as_slice(),
            });
        if parts.len() >= 4 && above_zero {
            let protocol = parts[0].trim().to_uppercase();
            if !extensions.contains(&protocol.as_str()) && !protocols.contains(&protocol) {
                protocols.push(protocol);
            }
        }
    }
    protocols
}

/// guiconfig.inc's `$wkports`: each well-known port once, at its first service's place,
/// labelled with its last service's name (`PortField::getWellKnown()` as
/// `$wkports[$port] = sprintf('%s (%s)', strtoupper($service), $port)` fills it).
pub fn wkports() -> Vec<(String, String)> {
    let mut ports: Vec<(String, String)> = Vec::new();
    for (service, port) in crate::fields::well_known_services() {
        let label = format!("{} ({port})", service.to_uppercase());
        match ports
            .iter_mut()
            .find(|(known, _)| *known == port.to_string())
        {
            Some(entry) => entry.1 = label,
            None => ports.push((port.to_string(), label)),
        }
    }
    ports
}
