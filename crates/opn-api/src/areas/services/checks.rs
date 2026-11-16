//! Model-level `performValidation()` rules of the services models (the parts
//! the field types do not cover): `Dnsmasq.php`, `DHCRelay.php`,
//! `KeaDhcpv4.php`, `KeaDhcpv6.php`, `Monit.php`, `Radvd.php`, `Unbound.php`.
//!
//! PHP only checks the items whose fields changed; here `scope` says which
//! references the caller is saving, and messages outside it are dropped by the
//! caller's filter anyway. Monit's rule also rewrites a test's type from its
//! condition, so `run` takes the session mutably.

use std::collections::HashMap;
use std::net::IpAddr;

use opn_model::{ArrayItem, NodeValue};
use serde_json::Value;

use super::mvc::Session;

/// `(reference, message)` pairs, appended after the field-level messages.
pub type Issues = Vec<(String, String)>;

/// Models whose rules ask configd for `service list` (the DNS port check).
pub fn needs_services(rel: &str) -> bool {
    rel == super::unbound::MODEL || rel == super::dnsmasq::MODEL
}

/// Whether a `set` of `posted` would run the DNS port check: the service ends up
/// enabled and its enable or port value changes (`isFieldChanged()`).
pub fn port_check_due(session: &Session, name: &str, posted: Option<&Value>) -> bool {
    let unbound = session.mvc.class == "OPNsense.Unbound.Unbound";
    let (enable, port) = if unbound { ("general.enabled", "general.port") } else { ("enable", "port") };
    let Some(root) = posted.and_then(|body| body.get(name)) else { return false };
    let lookup = |path: &str| {
        path.split('.').try_fold(root, |node, step| node.get(step)).map(|value| match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        })
    };
    let new_enable = lookup(enable);
    let new_port = lookup(port);
    let enabled = on(new_enable.as_deref().unwrap_or(&session.value(enable)));
    let differs = |posted: &Option<String>, path: &str| posted.as_ref().is_some_and(|value| *value != session.value(path));
    enabled && (differs(&new_enable, enable) || differs(&new_port, port))
}

pub fn run(session: &mut Session, scope: &dyn Fn(&str) -> bool) -> Issues {
    let class = session.mvc.class.clone();
    match class.as_str() {
        "OPNsense.Dnsmasq.Dnsmasq" => dnsmasq(session, scope),
        "OPNsense.DHCRelay.DHCRelay" => dhcrelay(session, scope),
        "OPNsense.Kea.KeaDhcpv4" => kea4(session, scope),
        "OPNsense.Kea.KeaDhcpv6" => kea6(session, scope),
        "OPNsense.Monit.Monit" => monit(session, scope),
        "OPNsense.Radvd.Radvd" => radvd(session, scope),
        "OPNsense.Unbound.Unbound" => unbound(session, scope),
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------- helpers

/// A leaf of an item by dotted path (`option_data.dns_servers`), `""` when absent.
fn leaf(children: &[(String, NodeValue)], path: &str) -> String {
    let mut nodes = children;
    let steps: Vec<&str> = path.split('.').collect();
    for (index, step) in steps.iter().enumerate() {
        let Some((_, value)) = nodes.iter().find(|(name, _)| name == step) else { return String::new() };
        match value {
            NodeValue::Leaf(text) if index + 1 == steps.len() => return text.clone(),
            NodeValue::Container(inner) => nodes = inner,
            _ => return String::new(),
        }
    }
    String::new()
}

fn set_leaf(children: &mut [(String, NodeValue)], name: &str, value: &str) {
    if let Some((_, NodeValue::Leaf(text))) = children.iter_mut().find(|(key, _)| key == name) {
        *text = value.to_string();
    }
}

/// `getValues()` of a list field: the non-empty comma separated entries.
fn values(text: &str) -> Vec<String> {
    text.split(',').filter(|part| !part.is_empty()).map(str::to_string).collect()
}

/// `Util::isIPInCIDR()`.
fn in_cidr(address: &str, cidr: &str) -> bool {
    let Some((network, bits)) = cidr.split_once('/') else { return false };
    let Ok(bits) = bits.parse::<u32>() else { return false };
    match (address.parse::<IpAddr>(), network.parse::<IpAddr>()) {
        (Ok(IpAddr::V4(addr)), Ok(IpAddr::V4(net))) if bits <= 32 => {
            let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
            u32::from(addr) & mask == u32::from(net) & mask
        }
        (Ok(IpAddr::V6(addr)), Ok(IpAddr::V6(net))) if bits <= 128 => {
            let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
            u128::from(addr) & mask == u128::from(net) & mask
        }
        _ => false,
    }
}

/// `Util::isIPv6PrefixInPrefix($prefix, $subnet)`: the prefix sits inside the subnet and is no shorter.
fn prefix_in_prefix(prefix: &str, subnet: &str) -> bool {
    let (Some((addr, len)), Some((_, outer))) = (prefix.split_once('/'), subnet.split_once('/')) else { return false };
    let (Ok(len), Ok(outer)) = (len.parse::<u32>(), outer.parse::<u32>()) else { return false };
    addr.parse::<std::net::Ipv6Addr>().is_ok() && len >= outer && in_cidr(addr, subnet)
}

/// `Util::cidrToRange()` first address for an IPv6 prefix, with whether the address is that first one.
fn v6_prefix_start(cidr: &str) -> Option<(u128, bool)> {
    let (addr, bits) = cidr.split_once('/')?;
    let bits: u32 = bits.parse().ok()?;
    if bits > 128 {
        return None;
    }
    let addr: std::net::Ipv6Addr = addr.parse().ok()?;
    let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
    let value = u128::from(addr);
    Some((value & mask, value & mask == value))
}

fn ipv4(text: &str) -> bool {
    text.parse::<std::net::Ipv4Addr>().is_ok()
}

fn ipv6(text: &str) -> bool {
    text.parse::<std::net::Ipv6Addr>().is_ok()
}

/// `isFieldChanged()` of a top-level leaf: the posted value differs from the stored one.
fn changed(session: &Session, path: &str) -> bool {
    let stored = session.mvc.model.bind(&session.doc);
    leaf(&stored.nodes, path) != session.value(path)
}

fn in_scope(scope: &dyn Fn(&str) -> bool, reference: &str) -> bool {
    scope(reference) || scope(&format!("{reference}.x"))
}

/// The DNS port check of Dnsmasq/Unbound: another service listening on `port`.
fn port_in_use(session: &Session, own: &str, port: &str) -> Option<String> {
    let services = session.services.as_ref()?.as_array()?;
    for service in services {
        let Some(ports) = service.get("dns_ports").and_then(Value::as_array) else { continue };
        let name = service.get("name").and_then(Value::as_str).unwrap_or("");
        if name != own && ports.iter().any(|entry| entry.as_str() == Some(port)) {
            let description = service.get("description").and_then(Value::as_str).unwrap_or("");
            return Some(format!("{description} is currently using this port."));
        }
    }
    None
}

// ---------------------------------------------------------------- Dnsmasq

fn dnsmasq(session: &mut Session, scope: &dyn Fn(&str) -> bool) -> Issues {
    let mut out = Issues::new();
    let hosts = session.items("hosts");
    let mut used_ips: HashMap<String, usize> = HashMap::new();
    let mut fqdns: HashMap<String, bool> = HashMap::new();
    let mut cnames: HashMap<String, usize> = HashMap::new();
    for host in &hosts {
        let c = &host.children;
        if !leaf(c, "hwaddr").is_empty() || !leaf(c, "client_id").is_empty() {
            for ip in values(&leaf(c, "ip")) {
                *used_ips.entry(ip).or_default() += 1;
            }
        }
        if !leaf(c, "host").is_empty() {
            let mut fqdn = leaf(c, "host");
            if !leaf(c, "domain").is_empty() {
                fqdn = format!("{fqdn}.{}", leaf(c, "domain"));
            }
            fqdns.insert(fqdn, true);
        }
        for cname in values(&leaf(c, "cnames")) {
            *cnames.entry(cname).or_default() += 1;
        }
    }
    let ranges = session.items("dhcp_ranges");
    let mut domains: HashMap<String, Vec<String>> = HashMap::new();
    for range in &ranges {
        let domain = leaf(&range.children, "domain");
        if !domain.is_empty() {
            domains.entry(domain).or_default().push(leaf(&range.children, "domain_type"));
        }
    }
    for host in &hosts {
        let key = format!("hosts.{}", host.uuid);
        if !in_scope(scope, &key) {
            continue;
        }
        let c = &host.children;
        let is_dhcp = !leaf(c, "hwaddr").is_empty() || !leaf(c, "client_id").is_empty();
        let ips = values(&leaf(c, "ip"));
        if is_dhcp {
            let mut v4 = 0;
            for ip in &ips {
                v4 += usize::from(!ip.contains(':'));
                if ip.starts_with("::") {
                    continue;
                }
                if used_ips.get(ip).copied().unwrap_or(0) > 1 {
                    out.push((format!("{key}.ip"), format!("'{ip}' is already used in another DHCP host entry.")));
                }
            }
            if v4 > 1 {
                out.push((format!("{key}.ip"), "For IPv4 dhcp reservations, only a single address is allowed.".into()));
            }
            if leaf(c, "host").is_empty() && ips.is_empty() {
                let text = "At least a hostname or IP address must be provided for DHCP reservations.";
                out.push((format!("{key}.host"), text.into()));
                out.push((format!("{key}.ip"), text.into()));
            }
            if leaf(c, "host") == "*" {
                out.push((format!("{key}.host"), "Wildcard entries are not allowed for DHCP reservations.".into()));
            }
        } else if leaf(c, "host").is_empty() || ips.is_empty() {
            let text = "Both hostname and IP address are required for host overrides.";
            out.push((format!("{key}.host"), text.into()));
            out.push((format!("{key}.ip"), text.into()));
        }
        for cname in values(&leaf(c, "cnames")) {
            if cnames.get(&cname).copied().unwrap_or(0) > 1 {
                out.push((format!("{key}.cnames"), format!("CNAME '{cname}' is already in use by a host override.")));
            }
            if fqdns.contains_key(&cname) {
                out.push((format!("{key}.cnames"), format!("CNAME '{cname}' overlaps with a host and domain combination in a host override.")));
            }
        }
    }
    for domain in session.items("domainoverrides") {
        let key = format!("domainoverrides.{}", domain.uuid);
        if in_scope(scope, &key) && leaf(&domain.children, "domain") == "*" && !leaf(&domain.children, "ipset").is_empty() {
            out.push((format!("{key}.domain"), "Top level wildcard entries are not allowed for Ipset.".into()));
        }
    }
    for range in &ranges {
        let key = format!("dhcp_ranges.{}", range.uuid);
        if !in_scope(scope, &key) {
            continue;
        }
        out.extend(dnsmasq_range(&key, &range.children, &domains));
    }
    for option in session.items("dhcp_options") {
        let key = format!("dhcp_options.{}", option.uuid);
        if in_scope(scope, &key) {
            out.extend(dnsmasq_option(&key, &option.children));
        }
    }
    let enable = session.value("enable");
    if (scope("enable") && changed(session, "enable")) || (scope("port") && changed(session, "port")) {
        let port = session.value("port");
        let port = if port.is_empty() { "53".to_string() } else { port };
        if !enable.is_empty() && enable != "0" {
            if let Some(message) = port_in_use(session, "dnsmasq", &port) {
                out.push(("port".into(), message));
            }
        }
    }
    out
}

fn dnsmasq_range(key: &str, c: &[(String, NodeValue)], domains: &HashMap<String, Vec<String>>) -> Issues {
    let mut out = Issues::new();
    let start = leaf(c, "start_addr");
    let end = leaf(c, "end_addr");
    let start_inet = if start.contains(':') { "inet6" } else { "inet" };
    let end_inet = if end.contains(':') { "inet6" } else { "inet" };
    let domain = leaf(c, "domain");
    if !domain.is_empty() {
        let kind = leaf(c, "domain_type");
        if kind == "range" && end.is_empty() {
            out.push((format!("{key}.end_addr"), "Can only configure a domain of type 'Range' when a full range (including end) is specified.".into()));
        }
        if kind == "interface" && leaf(c, "interface").is_empty() {
            out.push((format!("{key}.interface"), "A domain of type 'Interface' requires an interface to be selected.".into()));
        }
        if let Some(types) = domains.get(&domain) {
            if types.iter().any(|kind| kind == "interface") && types.iter().any(|kind| kind == "range") {
                out.push((format!("{key}.domain"), format!("The domain '{domain}' cannot be used with both types 'Interface' and 'Range'.")));
            }
        }
    }
    if start_inet != end_inet && !end.is_empty() {
        out.push((format!("{key}.end_addr"), "Protocol family doesn't match.".into()));
    }
    if !leaf(c, "constructor").is_empty() {
        if start_inet == "inet" {
            out.push((format!("{key}.constructor"), "A constructor can only be configured for ipv6.".into()));
        }
        if !start.starts_with("::") {
            out.push((format!("{key}.start_addr"), "A constructor expects a partial address (e.g. ::1).".into()));
        }
        if !end.is_empty() && !end.starts_with("::") {
            out.push((format!("{key}.end_addr"), "A constructor expects a partial address (e.g. ::1).".into()));
        }
    }
    let prefix_len = leaf(c, "prefix_len");
    if !prefix_len.is_empty() && start_inet != "inet6" {
        out.push((format!("{key}.prefix_len"), "Prefix length can only be used for IPv6.".into()));
    }
    let is_static = values(&leaf(c, "mode")).iter().any(|mode| mode == "static");
    if !end.is_empty() && is_static {
        out.push((format!("{key}.end_addr"), "Static only accepts a starting address.".into()));
    } else if end.is_empty() && !is_static && start_inet == "inet" {
        out.push((format!("{key}.end_addr"), "End address may only be left empty for static ipv4 ranges.".into()));
    }
    if !leaf(c, "subnet_mask").is_empty() && is_static {
        out.push((format!("{key}.subnet_mask"), "Static only accepts a starting address.".into()));
    }
    let ra_modes = values(&leaf(c, "ra_mode"));
    if leaf(c, "interface").is_empty() && !ra_modes.is_empty() {
        out.push((format!("{key}.interface"), "Selecting an RA Mode requires an interface.".into()));
    }
    if !ra_modes.is_empty() && !prefix_len.is_empty() && prefix_len.trim().parse::<f64>().unwrap_or(0.0) < 64.0 {
        out.push((format!("{key}.prefix_len"), "Prefix length must be at least 64 when router advertisements are used.".into()));
    }
    if ra_modes.len() > 1 {
        let combos: [&[&str]; 4] = [&["ra-names", "slaac"], &["ra-names", "ra-stateless"], &["slaac", "ra-stateless"], &["ra-names", "slaac", "ra-stateless"]];
        let valid = combos.iter().any(|combo| ra_modes.iter().all(|mode| combo.contains(&mode.as_str())) && combo.iter().all(|mode| ra_modes.iter().any(|have| have == mode)));
        if !valid {
            out.push((format!("{key}.ra_mode"), "Invalid RA mode combination.".into()));
        }
    }
    out
}

fn dnsmasq_option(key: &str, c: &[(String, NodeValue)]) -> Issues {
    let mut out = Issues::new();
    let option = leaf(c, "option");
    let option6 = leaf(c, "option6");
    if !option.is_empty() && !option6.is_empty() {
        out.push((format!("{key}.option"), "'Option' and 'Option6' cannot be selected at the same time.".into()));
    }
    if option.is_empty() && option6.is_empty() {
        out.push((format!("{key}.option"), "Either 'Option' or 'Option6' is required.".into()));
    }
    if leaf(c, "type") == "match" && leaf(c, "set_tag").is_empty() {
        out.push((format!("{key}.set_tag"), "When type is 'Match', a tag must be set.".into()));
    }
    let value = leaf(c, "value");
    let entries: Vec<String> = value.trim().split(',').map(|part| part.trim().to_string()).filter(|part| !part.is_empty()).collect();
    if !value.is_empty() && ["3", "4", "5", "6", "7", "8", "9", "10", "11"].contains(&option.as_str()) && entries.iter().any(|entry| !ipv4(entry)) {
        out.push((format!("{key}.value"), "Only IPv4 addresses are allowed for the selected DHCP option.".into()));
    }
    if !value.is_empty() && ["22", "23", "31", "34"].contains(&option6.as_str()) {
        for entry in &entries {
            if !ipv6(entry.trim_matches(['[', ']'])) {
                out.push((format!("{key}.value"), "Only IPv6 addresses are allowed for the selected DHCPv6 option.".into()));
                break;
            } else if !(entry.starts_with('[') && entry.ends_with(']')) {
                out.push((format!("{key}.value"), "Each IPv6 address must be wrapped inside square brackets '[fe80::]'.".into()));
                break;
            }
        }
    }
    out
}

// ---------------------------------------------------------------- DHCRelay

fn dhcrelay(session: &mut Session, scope: &dyn Fn(&str) -> bool) -> Issues {
    let mut out = Issues::new();
    let mut dst4: Vec<String> = Vec::new();
    let mut dst6: Vec<String> = Vec::new();
    for dest in session.items("destinations") {
        let server = leaf(&dest.children, "server");
        let (v4, v6) = (server.contains('.'), server.contains(':'));
        let key = format!("destinations.{}.server", dest.uuid);
        if scope(&key) && v4 && v6 {
            out.push((key, "You cannot mix address families for destinations.".into()));
        }
        if v4 {
            dst4.push(dest.uuid.clone());
        } else if v6 {
            dst6.push(dest.uuid.clone());
        }
    }
    let relays = session.items("relays");
    for relay in &relays {
        let reference = format!("relays.{}", relay.uuid);
        if !scope(&format!("{reference}.interface")) {
            continue;
        }
        let interface = leaf(&relay.children, "interface");
        let (mut has_v4, mut has_v6) = (0, 0);
        for other in &relays {
            if leaf(&other.children, "interface") == interface {
                let destination = leaf(&other.children, "destination");
                has_v4 += usize::from(dst4.contains(&destination));
                has_v6 += usize::from(dst6.contains(&destination));
            }
        }
        if has_v4 > 1 {
            out.push((format!("{reference}.destination"), "An IPv4 destination for this relay is already set.".into()));
        } else if has_v6 > 1 {
            out.push((format!("{reference}.destination"), "An IPv6 destination for this relay is already set.".into()));
        }
    }
    out
}

// ---------------------------------------------------------------- Kea

fn kea4(session: &mut Session, scope: &dyn Fn(&str) -> bool) -> Issues {
    let mut out = Issues::new();
    let subnets = session.items("subnets.subnet4");
    for reservation in session.items("reservations.reservation") {
        let key = format!("reservations.reservation.{}", reservation.uuid);
        if !in_scope(scope, &key) {
            continue;
        }
        let c = &reservation.children;
        let subnet_uuid = leaf(c, "subnet");
        let subnet = subnets.iter().find(|item| item.uuid == subnet_uuid).map(|item| leaf(&item.children, "subnet")).unwrap_or_default();
        if !in_cidr(&leaf(c, "ip_address"), &subnet) {
            out.push((format!("{key}.ip_address"), "Address not in specified subnet".into()));
        }
        let (client_id, hw_address) = (leaf(c, "client_id"), leaf(c, "hw_address"));
        if !client_id.is_empty() && !hw_address.is_empty() {
            out.push((format!("{key}.hw_address"), "Either a client ID or a MAC address should be specified, but not both".into()));
        } else if client_id.is_empty() && hw_address.is_empty() {
            out.push((format!("{key}.hw_address"), "Either a client ID or a MAC address should be specified.".into()));
        }
    }
    out
}

fn on(text: &str) -> bool {
    !text.is_empty() && text != "0"
}

fn kea6(session: &mut Session, scope: &dyn Fn(&str) -> bool) -> Issues {
    let mut out = Issues::new();
    let subnets = session.items("subnets.subnet6");
    let subnet_of = |uuid: &str| subnets.iter().find(|item| item.uuid == uuid);
    for reservation in session.items("reservations.reservation") {
        let key = format!("reservations.reservation.{}", reservation.uuid);
        if !in_scope(scope, &key) {
            continue;
        }
        let c = &reservation.children;
        let mut subnet = String::new();
        if let Some(node) = subnet_of(&leaf(c, "subnet")) {
            if on(&leaf(&node.children, "dynamic_prefix")) {
                out.push((format!("{key}.subnet"), "Reservations cannot be assigned to dynamic prefix subnets.".into()));
                continue;
            }
            subnet = leaf(&node.children, "subnet");
        }
        let (ip, prefix) = (leaf(c, "ip_address"), leaf(c, "prefix"));
        if !in_cidr(&ip, &subnet) && !ip.is_empty() {
            out.push((format!("{key}.ip_address"), "Address not in specified subnet".into()));
        }
        if !prefix_in_prefix(&prefix, &subnet) && !prefix.is_empty() {
            out.push((format!("{key}.prefix"), "Prefix not in specified subnet".into()));
        }
        if ip.is_empty() && prefix.is_empty() {
            out.push((format!("{key}.ip_address"), "Either an IP address or a Prefix should be specified.".into()));
        }
        let (duid, hw_address) = (leaf(c, "duid"), leaf(c, "hw_address"));
        if !duid.is_empty() && !hw_address.is_empty() {
            out.push((format!("{key}.duid"), "Either a DUID or an MAC address should be specified, but not both".into()));
        } else if duid.is_empty() && hw_address.is_empty() {
            out.push((format!("{key}.duid"), "Either a DUID or an MAC address should be specified.".into()));
        }
    }
    let interfaces = values(&session.value("general.interfaces"));
    let pd_pools = session.items("pd_pools.pd_pool");
    let document = &session.doc;
    let idassoc = |name: &str| super::idassoc::prefix(document, name, &super::idassoc::autoconf_prefix);
    for subnet in &subnets {
        let key = format!("subnets.subnet6.{}", subnet.uuid);
        if !in_scope(scope, &key) {
            continue;
        }
        let c = &subnet.children;
        if !interfaces.contains(&leaf(c, "interface")) {
            out.push((format!("{key}.interface"), "Interface is not selected in the general settings.".into()));
        }
        let dynamic = on(&leaf(c, "dynamic_prefix"));
        let cidr = leaf(c, "subnet");
        if !dynamic && cidr.is_empty() {
            out.push((format!("{key}.subnet"), "Subnet is required when dynamic prefix is disabled.".into()));
        }
        if dynamic && !cidr.is_empty() {
            out.push((format!("{key}.subnet"), "Subnet must be empty when dynamic prefix is enabled.".into()));
        }
        if dynamic {
            let clash = subnets.iter().any(|other| other.uuid != subnet.uuid && on(&leaf(&other.children, "dynamic_prefix")) && leaf(&other.children, "interface") == leaf(c, "interface"));
            if clash {
                out.push((format!("{key}.interface"), "Only one dynamic prefix subnet may be configured per interface.".into()));
            }
            if pd_pools.iter().filter(|pool| leaf(&pool.children, "subnet") == subnet.uuid).count() > 1 {
                out.push((format!("{key}.dynamic_prefix"), "Only one PD pool may be configured for a dynamic prefix subnet.".into()));
            }
            if idassoc(&leaf(c, "interface")).is_none() {
                out.push((format!("{key}.dynamic_prefix"), "Interface has no identity association prefix configuration.".into()));
            }
        }
        if on(&leaf(c, "option_data_autocollect")) {
            if !leaf(c, "option_data.dns_servers").is_empty() {
                out.push((format!("{key}.option_data.dns_servers"), "DNS servers must be empty when option data autocollect is enabled.".into()));
            }
            if !leaf(c, "option_data.domain_search").is_empty() {
                out.push((format!("{key}.option_data.domain_search"), "Domain search must be empty when option data autocollect is enabled.".into()));
            }
        }
    }
    for pool in &pd_pools {
        let key = format!("pd_pools.pd_pool.{}", pool.uuid);
        if !in_scope(scope, &key) {
            continue;
        }
        out.extend(kea6_pd_pool(&key, pool, &pd_pools, &subnets, &idassoc));
    }
    out
}

fn kea6_pd_pool(
    key: &str,
    pool: &ArrayItem,
    pools: &[ArrayItem],
    subnets: &[ArrayItem],
    idassoc: &dyn Fn(&str) -> Option<super::idassoc::Prefix>,
) -> Issues {
    let mut out = Issues::new();
    let c = &pool.children;
    let dynamic_subnet = |uuid: &str| subnets.iter().find(|item| item.uuid == uuid).is_some_and(|item| on(&leaf(&item.children, "dynamic_prefix")));
    let subnet_uuid = leaf(c, "subnet");
    if dynamic_subnet(&subnet_uuid) {
        if pools.iter().any(|other| other.uuid != pool.uuid && leaf(&other.children, "subnet") == subnet_uuid) {
            out.push((format!("{key}.subnet"), "Only one PD pool may be configured for a dynamic prefix subnet.".into()));
        }
        if !leaf(c, "prefix").is_empty() {
            out.push((format!("{key}.prefix"), "Prefix must be empty when attached to a dynamic prefix subnet.".into()));
        }
        if !leaf(c, "prefix_len").is_empty() {
            out.push((format!("{key}.prefix_len"), "Prefix length must be empty when attached to a dynamic prefix subnet.".into()));
        }
        let interface = subnets.iter().find(|item| item.uuid == subnet_uuid).map(|item| leaf(&item.children, "interface")).unwrap_or_default();
        let allocated = idassoc(&interface).map(|prefix| prefix.allocated).filter(|allocated| !allocated.is_empty());
        if let Some((_, second)) = allocated.as_deref().and_then(super::idassoc::split_ipv6_prefix) {
            let pd_len: i64 = second.split_once('/').and_then(|(_, len)| len.parse().ok()).unwrap_or(0);
            let delegated = leaf(c, "delegated_len").trim().parse::<i64>().unwrap_or(0);
            if pd_len > 64 {
                out.push((
                    format!("{key}.delegated_len"),
                    format!(
                        "Dynamic prefix \"{}\" is too small to create a non-overlapping PD pool, split prefix length would be \"{pd_len}\".",
                        allocated.unwrap_or_default()
                    ),
                ));
            } else if delegated < pd_len {
                out.push((
                    format!("{key}.delegated_len"),
                    format!("Delegated length {delegated} must be longer than or equal to dynamic PD pool prefix length {pd_len}."),
                ));
            }
        }
        return out;
    }
    let prefix_len = leaf(c, "prefix_len");
    if prefix_len.is_empty() {
        out.push((format!("{key}.prefix_len"), "Prefix length is required.".into()));
        return out;
    }
    let as_int = |text: &str| text.trim().parse::<i64>().unwrap_or(0);
    if as_int(&prefix_len) > as_int(&leaf(c, "delegated_len")) {
        out.push((format!("{key}.delegated_len"), "Delegated length must be longer than or equal to prefix length".into()));
    }
    let cidr = format!("{}/{prefix_len}", leaf(c, "prefix"));
    let Some((start, strict)) = v6_prefix_start(&cidr) else {
        out.push((format!("{key}.prefix"), "Invalid Prefix specified".into()));
        return out;
    };
    if !strict {
        out.push((format!("{key}.prefix"), "Invalid Pool boundaries, offered address is not the first address in the prefix.".into()));
    }
    let first = std::net::Ipv6Addr::from(start).to_string();
    for other in pools {
        if other.uuid == pool.uuid || dynamic_subnet(&leaf(&other.children, "subnet")) {
            continue;
        }
        let other_cidr = format!("{}/{}", leaf(&other.children, "prefix"), leaf(&other.children, "prefix_len"));
        let Some((other_start, _)) = v6_prefix_start(&other_cidr) else { continue };
        if in_cidr(&std::net::Ipv6Addr::from(other_start).to_string(), &cidr) || in_cidr(&first, &other_cidr) {
            out.push((format!("{key}.prefix"), "Pool overlaps with an existing one.".into()));
        }
    }
    out
}

// ---------------------------------------------------------------- Monit

/// `$serviceTestMapping`.
const SERVICE_TESTS: &[(&str, &[&str])] = &[
    ("process", &["Existence", "ProcessResource", "ProcessDiskIO", "UID", "GID", "PID", "PPID", "Uptime", "Connection", "Custom"]),
    ("file", &["Existence", "FileChecksum", "Timestamp", "FileSize", "FileContent", "Permisssion", "UID", "GID", "Custom"]),
    ("fifo", &["Existence", "Timestamp", "Permisssion", "UID", "GID", "Custom"]),
    ("filesystem", &["Existence", "FilesystemMountFlags", "SpaceUsage", "InodeUsage", "DiskIO", "Permisssion", "Custom"]),
    ("directory", &["Existence", "Timestamp", "Permisssion", "UID", "GID", "Custom"]),
    ("host", &["NetworkPing", "Connection", "Custom"]),
    ("system", &["SystemResource", "Uptime", "Custom"]),
    ("custom", &["ProgramStatus", "Custom"]),
    ("network", &["NetworkInterface", "Custom"]),
];

/// `$conditionPatterns`, in PHP's iteration order.
const CONDITIONS: &[(&str, &[&str])] = &[
    ("Existence", &["exist", "not exist"]),
    ("SystemResource", &["loadavg (1min)", "loadavg (5min)", "loadavg (15min)", "cpu usage", "cpu user usage", "cpu system usage", "cpu wait usage", "memory usage", "swap usage"]),
    ("ProcessResource", &["cpu", "total cpu", "threads", "children", "memory usage", "total memory usage"]),
    ("ProcessDiskIO", &["disk read rate", "disk write rate"]),
    ("FileChecksum", &["failed md5 checksum", "changed md5 checksum", "failed checksum expect"]),
    ("Timestamp", &["access time", "modification time", "change time", "timestamp", "changed access time", "changed modification time", "changed change time", "changed timestamp"]),
    ("FileSize", &["size", "changed size"]),
    ("FileContent", &["content =", "content !="]),
    ("FilesystemMountFlags", &["changed fsflags"]),
    ("SpaceUsage", &["space", "space free"]),
    ("InodeUsage", &["inodes", "inodes free"]),
    ("DiskIO", &["read rate", "write rate", "service time"]),
    ("Permisssion", &["failed permission", "changed permission"]),
    ("UID", &["failed uid"]),
    ("GID", &["failed uid"]),
    ("PID", &["changed pid"]),
    ("PPID", &["changed ppid"]),
    ("Uptime", &["uptime"]),
    ("ProgramStatus", &["status", "changed status"]),
    ("NetworkInterface", &["failed link", "changed link capacity", "saturation", "upload", "download"]),
    ("NetworkPing", &["failed ping", "failed ping4", "failed ping6"]),
    ("Connection", &["failed host", "failed port", "failed unixsocket"]),
];

/// `Monit::getTestType()`: the test type of the longest matching operand.
pub fn test_type(condition: &str) -> &'static str {
    let mut condition = condition.to_string();
    while condition.contains("  ") || condition.contains("\t") || condition.contains('\n') {
        let squeezed = condition.split_whitespace().collect::<Vec<_>>().join(" ");
        if squeezed == condition {
            break;
        }
        condition = squeezed;
    }
    let (mut length, mut operand, mut found) = (0, "", "Custom");
    for (kind, operands) in CONDITIONS {
        for candidate in *operands {
            if condition.starts_with(candidate) && candidate.len() > length {
                length = candidate.len();
                operand = candidate;
                found = kind;
            }
        }
    }
    if operand == "memory usage" {
        let percent = condition.trim_end().ends_with('%') || regex_percent(&condition);
        found = if percent { "SystemResource" } else { "ProcessResource" };
    }
    found
}

/// `preg_match('/^.*\spercent|%\s*$/', $condition)`: "<whitespace>percent" anywhere, or a trailing `%`.
fn regex_percent(condition: &str) -> bool {
    condition.char_indices().any(|(index, ch)| ch.is_whitespace() && condition[index + ch.len_utf8()..].starts_with("percent"))
}

fn monit(session: &mut Session, scope: &dyn Fn(&str) -> bool) -> Issues {
    let mut out = Issues::new();
    for alert in session.items("alert") {
        let key = format!("alert.{}", alert.uuid);
        let c = &alert.children;
        if on(&leaf(c, "noton")) && leaf(c, "events").is_empty() {
            for field in ["noton", "events"] {
                if scope(&format!("{key}.{field}")) {
                    out.push((format!("{key}.{field}"), "At least one event should be selected when using an inverted selection.".into()));
                }
            }
        }
    }
    let services = session.items("service");
    let related = |uuid: &str| services.iter().any(|service| values(&leaf(&service.children, "tests")).iter().any(|test| test == uuid));
    let mut tests = session.items("test");
    let mut changed = false;
    for test in tests.iter_mut() {
        let key = format!("test.{}", test.uuid);
        if !in_scope(scope, &key) {
            continue;
        }
        let name = leaf(&test.children, "name");
        let current = leaf(&test.children, "type");
        let condition = leaf(&test.children, "condition");
        let kind = test_type(&condition);
        if kind != "Custom" && kind != current && related(&test.uuid) {
            out.push((format!("{key}.condition"), format!("Condition '{condition}' would change the type of the test '{name}' but it is linked to a service.")));
        } else if kind != current {
            set_leaf(&mut test.children, "type", kind);
            changed = true;
        }
    }
    if changed {
        let _ = session.replace("test", tests.clone());
    }
    for service in &services {
        let key = format!("service.{}", service.uuid);
        if !in_scope(scope, &key) {
            continue;
        }
        let c = &service.children;
        let kind = leaf(c, "type");
        if let Some((_, allowed)) = SERVICE_TESTS.iter().find(|(name, _)| *name == kind) {
            for uuid in values(&leaf(c, "tests")) {
                if let Some(test) = tests.iter().find(|test| test.uuid == uuid) {
                    let test_kind = leaf(&test.children, "type");
                    if !allowed.contains(&test_kind.as_str()) {
                        let label = monit_type_label(session, &test_kind);
                        out.push((format!("{key}.tests"), format!("Test {} with type {label} not allowed for this service type", leaf(&test.children, "name"))));
                    }
                }
            }
        }
        let empty = |name: &str| leaf(c, name).is_empty();
        if kind == "process" && empty("pidfile") && empty("match") {
            out.push((format!("{key}.pidfile"), "Please set at least one of Pidfile or Match.".into()));
            out.push((format!("{key}.match"), "Please set at least one of Pidfile or Match.".into()));
        }
        if empty("address") && kind == "host" {
            out.push((format!("{key}.address"), "Address is mandatory for 'Remote Host' checks.".into()));
        } else if empty("address") && kind == "network" && empty("interface") {
            out.push((format!("{key}.address"), "Please set at least one of Address or Interface.".into()));
        }
        if empty("interface") && kind == "network" && empty("address") {
            out.push((format!("{key}.interface"), "Please set at least one of Address or Interface.".into()));
        }
        if empty("path") && ["file", "fifo", "filesystem", "directory"].contains(&kind.as_str()) {
            out.push((format!("{key}.path"), "Path is mandatory.".into()));
        }
    }
    out
}

/// `$test->type->getNodeData()[type]['value']`: the option label of a test type.
fn monit_type_label(session: &Session, kind: &str) -> String {
    let Ok(schema) = session.mvc.model.item_schema("test") else { return kind.to_string() };
    schema
        .iter()
        .find(|node| node.name == "type")
        .and_then(|node| match &node.kind {
            opn_model::NodeKind::Leaf(spec) => spec.options.iter().find(|(key, _)| key == kind).map(|(_, label)| label.clone()),
            _ => None,
        })
        .unwrap_or_else(|| kind.to_string())
}

// ---------------------------------------------------------------- Radvd

fn radvd(session: &mut Session, scope: &dyn Fn(&str) -> bool) -> Issues {
    let mut out = Issues::new();
    for entry in session.items("entries") {
        let key = format!("entries.{}", entry.uuid);
        if !in_scope(scope, &key) {
            continue;
        }
        let c = &entry.children;
        let base6 = leaf(c, "Base6Interface");
        if !base6.is_empty() && base6 == leaf(c, "interface") {
            out.push((format!("{key}.Base6Interface"), "Constructor cannot be the same as interface.".into()));
        }
        let nat64 = leaf(c, "nat64prefix");
        if let Some((_, size)) = nat64.split_once('/') {
            if !["32", "40", "48", "56", "64", "96"].contains(&size) {
                out.push((format!("{key}.nat64prefix"), "Prefix size must be one of 32, 40, 48, 56, 64 or 96.".into()));
            }
        }
        let as_int = |text: &str| text.trim().parse::<i64>().unwrap_or(0);
        let ra_max = as_int(&leaf(c, "MaxRtrAdvInterval"));
        let (minimum, maximum) = radvd_bounds(session);
        if ra_max < minimum || ra_max > maximum {
            continue;
        }
        let allowed = (ra_max as f64 * 0.75).floor() as i64;
        if as_int(&leaf(c, "MinRtrAdvInterval")) > allowed {
            out.push((format!("{key}.MinRtrAdvInterval"), format!("Value cannot be greater than {allowed}.")));
        }
        let lifetime = leaf(c, "AdvDefaultLifetime");
        if !lifetime.is_empty() {
            let lifetime = as_int(&lifetime);
            if lifetime < ra_max || lifetime > 9000 {
                out.push((format!("{key}.AdvDefaultLifetime"), format!("Value must be between {ra_max} and 9000 seconds.")));
            }
        }
    }
    out
}

/// `MaxRtrAdvInterval` MinimumValue/MaximumValue from the model.
fn radvd_bounds(session: &Session) -> (i64, i64) {
    let found = session.mvc.model.item_schema("entries").ok().and_then(|schema| {
        schema.iter().find(|node| node.name == "MaxRtrAdvInterval").and_then(|node| match &node.kind {
            opn_model::NodeKind::Leaf(spec) => Some((spec.minimum, spec.maximum)),
            _ => None,
        })
    });
    match found {
        Some((min, max)) => (min.unwrap_or(4), max.unwrap_or(1800)),
        None => (4, 1800),
    }
}

// ---------------------------------------------------------------- Unbound

fn unbound(session: &mut Session, scope: &dyn Fn(&str) -> bool) -> Issues {
    let mut out = Issues::new();
    let enabled = session.value("general.enabled");
    if ((scope("general.enabled") && changed(session, "general.enabled")) || (scope("general.port") && changed(session, "general.port"))) && on(&enabled) {
        if let Some(message) = port_in_use(session, "unbound", &session.value("general.port")) {
            out.push(("general.port".into(), message));
        }
    }
    for blocklist in session.items("dnsbl.blocklist") {
        let reference = format!("dnsbl.blocklist.{}.source_nets", blocklist.uuid);
        if !in_scope(scope, &format!("dnsbl.blocklist.{}", blocklist.uuid)) {
            continue;
        }
        let nets = leaf(&blocklist.children, "source_nets");
        let mut sizes: Vec<Option<String>> = Vec::new();
        let mut protos: Vec<&str> = Vec::new();
        for net in nets.split(',') {
            let size = net.split('/').nth(1).map(str::to_string);
            if !sizes.contains(&size) {
                sizes.push(size);
            }
            // strpos($x, ':') == false: a ':' at offset 0 counts as "not found" too.
            let proto = if net.find(':').unwrap_or(0) == 0 { "inet" } else { "inet6" };
            if !protos.contains(&proto) {
                protos.push(proto);
            }
        }
        if sizes.len() > 1 {
            out.push((reference.clone(), "All offered networks should be equally sized to avoid overlaps.".into()));
        }
        if protos.len() > 1 {
            out.push((reference, "All offered networks should use the same IP protocol.".into()));
        }
    }
    for host in session.items("hosts.host") {
        let key = format!("hosts.host.{}", host.uuid);
        if in_scope(scope, &key) && leaf(&host.children, "hostname").ends_with('.') {
            out.push((format!("{key}.hostname"), "A valid hostname must be specified.".into()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monit_test_type_follows_the_longest_operand() {
        assert_eq!(test_type("cpu usage is greater than 99%"), "SystemResource");
        assert_eq!(test_type("cpu is greater than 50%"), "ProcessResource");
        assert_eq!(test_type("memory usage is greater than 75%"), "SystemResource");
        assert_eq!(test_type("memory usage > 300 MB"), "ProcessResource");
        assert_eq!(test_type("memory usage > 30 percent"), "SystemResource");
        assert_eq!(test_type("failed  ping4"), "NetworkPing");
        assert_eq!(test_type("not exist"), "Existence");
        assert_eq!(test_type("something else"), "Custom");
    }

    #[test]
    fn dnsmasq_range_rules() {
        let row = |pairs: &[(&str, &str)]| pairs.iter().map(|(key, value)| (key.to_string(), NodeValue::Leaf(value.to_string()))).collect::<Vec<_>>();
        let domains = HashMap::new();
        let issues = dnsmasq_range("dhcp_ranges.x", &row(&[("start_addr", "10.0.0.10"), ("end_addr", ""), ("mode", "")]), &domains);
        assert_eq!(issues, vec![("dhcp_ranges.x.end_addr".to_string(), "End address may only be left empty for static ipv4 ranges.".to_string())]);
        let issues = dnsmasq_range("r", &row(&[("start_addr", "::10"), ("end_addr", "10.0.0.1"), ("ra_mode", "slaac,ra-only"), ("interface", "lan")]), &domains);
        assert!(issues.contains(&("r.end_addr".to_string(), "Protocol family doesn't match.".to_string())));
        assert!(issues.contains(&("r.ra_mode".to_string(), "Invalid RA mode combination.".to_string())));
    }

    #[test]
    fn dnsmasq_option_rules() {
        let row = |pairs: &[(&str, &str)]| pairs.iter().map(|(key, value)| (key.to_string(), NodeValue::Leaf(value.to_string()))).collect::<Vec<_>>();
        assert_eq!(dnsmasq_option("o", &row(&[("option", "6"), ("value", "192.0.2.1, 192.0.2.2")])), Vec::new());
        assert_eq!(
            dnsmasq_option("o", &row(&[("option", "6"), ("value", "dns.example")])),
            vec![("o.value".to_string(), "Only IPv4 addresses are allowed for the selected DHCP option.".to_string())]
        );
        assert_eq!(
            dnsmasq_option("o", &row(&[("option6", "23"), ("value", "fe80::1")])),
            vec![("o.value".to_string(), "Each IPv6 address must be wrapped inside square brackets '[fe80::]'.".to_string())]
        );
        assert_eq!(dnsmasq_option("o", &row(&[]))[0].1, "Either 'Option' or 'Option6' is required.");
    }

    #[test]
    fn kea6_dynamic_pd_pool_checks_the_identity_association() {
        let item = |uuid: &str, pairs: &[(&str, &str)]| ArrayItem {
            uuid: uuid.into(),
            children: pairs.iter().map(|(key, value)| (key.to_string(), NodeValue::Leaf(value.to_string()))).collect(),
        };
        let subnets = [item("s", &[("dynamic_prefix", "1"), ("interface", "lan")])];
        let pool = item("p", &[("subnet", "s"), ("delegated_len", "60")]);
        let pools = [pool.clone()];
        let with = |allocated: &'static str| {
            move |name: &str| {
                (name == "lan").then(|| super::super::idassoc::Prefix {
                    on_link: String::new(),
                    allocated: allocated.into(),
                    associated: String::new(),
                    valid: true,
                    source: "wan".into(),
                })
            }
        };
        // A /62 splits into /63s: delegated 60 is shorter.
        assert_eq!(
            kea6_pd_pool("k", &pool, &pools, &subnets, &with("2001:db8:1234:4::/62")),
            vec![("k.delegated_len".to_string(), "Delegated length 60 must be longer than or equal to dynamic PD pool prefix length 63.".to_string())]
        );
        // A single /64 cannot be split into PD pools.
        assert_eq!(
            kea6_pd_pool("k", &pool, &pools, &subnets, &with("dead:beef::/64")),
            vec![(
                "k.delegated_len".to_string(),
                "Dynamic prefix \"dead:beef::/64\" is too small to create a non-overlapping PD pool, split prefix length would be \"65\".".to_string()
            )]
        );
        // No identity association: nothing to compare against.
        assert_eq!(kea6_pd_pool("k", &pool, &pools, &subnets, &|_| None), Vec::new());
    }

    #[test]
    fn prefixes() {
        assert!(prefix_in_prefix("fd00:0:0:1::/64", "fd00::/48"));
        assert!(!prefix_in_prefix("fd00::/40", "fd00::/48"));
        assert_eq!(v6_prefix_start("fd00::1/64").map(|(_, strict)| strict), Some(false));
        assert_eq!(v6_prefix_start("fd00::/64").map(|(_, strict)| strict), Some(true));
        assert!(v6_prefix_start("bogus/64").is_none());
    }
}
