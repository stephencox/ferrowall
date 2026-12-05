//! `models/OPNsense/Dnsmasq/Dnsmasq.php`: `init()` (the volatile `dns_port`, 53 when no port
//! is set) and `performValidation()`'s own checks after the fields': DHCP hosts' addresses
//! (unique, one IPv4), host overrides needing a name and an address, CNAMEs in use or
//! overlapping a host, a top-level wildcard with an ipset, the DHCP ranges' domains,
//! families, constructors, static mode and router advertisements, the DHCP options' choice
//! and values, and the port another DNS service uses.

use std::collections::HashMap;

use crate::fields::Context;
use crate::firewall::util::{is_ipv4_address, is_ipv6_address};
use crate::validation::Message;
use crate::{php, Field};

pub const CLASS: &str = r"OPNsense\Dnsmasq\Dnsmasq";

fn value<'a>(node: &'a Field, tag: &str) -> &'a str {
    node.child(tag).map_or("", Field::value)
}

/// `isEmpty()`.
fn empty(node: &Field, tag: &str) -> bool {
    php::empty(value(node, tag))
}

/// `getValues()` of a list: the comma-separated items that aren't empty.
fn values<'a>(node: &'a Field, tag: &str) -> Vec<&'a str> {
    value(node, tag)
        .split(',')
        .filter(|item| !item.is_empty())
        .collect()
}

fn items<'a>(root: &'a Field, tag: &str) -> Vec<&'a Field> {
    root.child(tag)
        .map(|array| array.items().map(|(_, item)| item).collect())
        .unwrap_or_default()
}

/// `strlen($this->port) ? (string)$this->port : '53'`.
fn dns_port(root: &Field) -> String {
    let port = value(root, "port");
    if port.is_empty() {
        "53".into()
    } else {
        port.into()
    }
}

/// `init()`: `dns_port` from `port`.
pub fn init(root: &mut Field) {
    let port = dns_port(root);
    if let Some(field) = root.child_mut("dns_port") {
        field.set_value(&port);
    }
}

struct Messages<'a> {
    ctx: &'a Context<'a>,
    out: Vec<Message>,
}

impl Messages<'_> {
    fn push(&mut self, field: String, message: &str) {
        let message = self.ctx.catalog.gettext(message).to_string();
        self.out.push(Message { field, message });
    }

    fn push_formatted(&mut self, field: String, format: &str, arg: &str) {
        let message = php::sprintf(self.ctx.catalog.gettext(format), &[arg]);
        self.out.push(Message { field, message });
    }
}

/// `preg_split('/\s*,\s*/', trim($value), -1, PREG_SPLIT_NO_EMPTY)`.
fn split_values(text: &str) -> Vec<String> {
    let pcre_space = |c: char| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r');
    // trim(): spaces, tabs, newlines, carriage returns, NUL and vertical tabs.
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
        .split(',')
        .map(|item| item.trim_matches(pcre_space).to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

pub fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Messages {
        ctx,
        out: Vec::new(),
    };
    hosts(root, full, &mut messages);
    for domain in items(root, "domainoverrides") {
        if !full && !domain.is_changed() {
            continue;
        }
        if value(domain, "domain") == "*" && !empty(domain, "ipset") {
            messages.push(
                format!("{}.domain", domain.state.reference),
                "Top level wildcard entries are not allowed for Ipset.",
            );
        }
    }
    ranges(root, full, &mut messages);
    options(root, full, &mut messages);
    let changed = |tag: &str| root.child(tag).is_some_and(Field::is_changed);
    if (full || changed("enable") || changed("port")) && !empty(root, "enable") {
        if let Some(description) = crate::unbound::port_user(ctx, "dnsmasq", &dns_port(root)) {
            messages.push_formatted(
                "port".into(),
                "%s is currently using this port.",
                &description,
            );
        }
    }
    messages.out
}

fn hosts(root: &Field, full: bool, messages: &mut Messages) {
    let hosts = items(root, "hosts");
    let is_dhcp = |host: &Field| !empty(host, "hwaddr") || !empty(host, "client_id");
    let mut used_ips: HashMap<String, usize> = HashMap::new();
    let mut fqdns: Vec<String> = Vec::new();
    let mut cnames: HashMap<String, usize> = HashMap::new();
    for host in &hosts {
        if is_dhcp(host) {
            for ip in values(host, "ip") {
                *used_ips.entry(ip.to_string()).or_default() += 1;
            }
        }
        if !empty(host, "host") {
            let mut fqdn = value(host, "host").to_string();
            if !empty(host, "domain") {
                fqdn = format!("{fqdn}.{}", value(host, "domain"));
            }
            fqdns.push(fqdn);
        }
        for cname in values(host, "cnames") {
            *cnames.entry(cname.to_string()).or_default() += 1;
        }
    }
    for host in hosts {
        if !full && !host.is_changed() {
            continue;
        }
        let key = &host.state.reference;
        if is_dhcp(host) {
            let mut ipv4 = 0;
            for ip in values(host, "ip") {
                if !ip.contains(':') {
                    ipv4 += 1;
                }
                // Partial IPv6 addresses can be duplicate.
                if ip.starts_with("::") {
                    continue;
                }
                if used_ips.get(ip).copied().unwrap_or(0) > 1 {
                    messages.push_formatted(
                        format!("{key}.ip"),
                        "'%s' is already used in another DHCP host entry.",
                        ip,
                    );
                }
            }
            if ipv4 > 1 {
                messages.push(
                    format!("{key}.ip"),
                    "For IPv4 dhcp reservations, only a single address is allowed.",
                );
            }
            if empty(host, "host") && empty(host, "ip") {
                let text =
                    "At least a hostname or IP address must be provided for DHCP reservations.";
                messages.push(format!("{key}.host"), text);
                messages.push(format!("{key}.ip"), text);
            }
            if value(host, "host") == "*" {
                messages.push(
                    format!("{key}.host"),
                    "Wildcard entries are not allowed for DHCP reservations.",
                );
            }
        } else if empty(host, "host") || empty(host, "ip") {
            let text = "Both hostname and IP address are required for host overrides.";
            messages.push(format!("{key}.host"), text);
            messages.push(format!("{key}.ip"), text);
        }
        for cname in values(host, "cnames") {
            if cnames.get(cname).copied().unwrap_or(0) > 1 {
                messages.push_formatted(
                    format!("{key}.cnames"),
                    "CNAME '%s' is already in use by a host override.",
                    cname,
                );
            }
            if fqdns.iter().any(|fqdn| fqdn == cname) {
                messages.push_formatted(
                    format!("{key}.cnames"),
                    "CNAME '%s' overlaps with a host and domain combination in a host override.",
                    cname,
                );
            }
        }
    }
}

/// The router advertisement mode combinations more than one mode may make.
const RA_MODE_COMBINATIONS: [&[&str]; 4] = [
    &["ra-names", "slaac"],
    &["ra-names", "ra-stateless"],
    &["slaac", "ra-stateless"],
    &["ra-names", "slaac", "ra-stateless"],
];

fn ranges(root: &Field, full: bool, messages: &mut Messages) {
    let ranges = items(root, "dhcp_ranges");
    let mut domains: HashMap<String, Vec<String>> = HashMap::new();
    for range in &ranges {
        if !empty(range, "domain") {
            domains
                .entry(value(range, "domain").to_string())
                .or_default()
                .push(value(range, "domain_type").to_string());
        }
    }
    for range in ranges {
        if !full && !range.is_changed() {
            continue;
        }
        let key = &range.state.reference;
        let family = |tag: &str| {
            if value(range, tag).contains(':') {
                "inet6"
            } else {
                "inet"
            }
        };
        let (start_inet, end_inet) = (family("start_addr"), family("end_addr"));
        range_domain(range, &domains, key, messages);
        if start_inet != end_inet && !empty(range, "end_addr") {
            messages.push(format!("{key}.end_addr"), "Protocol family doesn't match.");
        }
        if !empty(range, "constructor") {
            if start_inet == "inet" {
                messages.push(
                    format!("{key}.constructor"),
                    "A constructor can only be configured for ipv6.",
                );
            }
            if !value(range, "start_addr").starts_with("::") {
                messages.push(
                    format!("{key}.start_addr"),
                    "A constructor expects a partial address (e.g. ::1).",
                );
            }
            if !empty(range, "end_addr") && !value(range, "end_addr").starts_with("::") {
                messages.push(
                    format!("{key}.end_addr"),
                    "A constructor expects a partial address (e.g. ::1).",
                );
            }
        }
        if !empty(range, "prefix_len") && start_inet != "inet6" {
            messages.push(
                format!("{key}.prefix_len"),
                "Prefix length can only be used for IPv6.",
            );
        }
        let is_static = values(range, "mode").contains(&"static");
        if !empty(range, "end_addr") && is_static {
            messages.push(
                format!("{key}.end_addr"),
                "Static only accepts a starting address.",
            );
        } else if empty(range, "end_addr") && !is_static && start_inet == "inet" {
            messages.push(
                format!("{key}.end_addr"),
                "End address may only be left empty for static ipv4 ranges.",
            );
        }
        if !empty(range, "subnet_mask") && is_static {
            messages.push(
                format!("{key}.subnet_mask"),
                "Static only accepts a starting address.",
            );
        }
        range_ra(range, key, messages);
    }
}

/// A range's domain: its type's needs, and one name used with both types.
fn range_domain(
    range: &Field,
    domains: &HashMap<String, Vec<String>>,
    key: &str,
    messages: &mut Messages,
) {
    let domain_type = value(range, "domain_type");
    if !empty(range, "domain") {
        if domain_type == "range" && empty(range, "end_addr") {
            messages.push(
                    format!("{key}.end_addr"),
                    "Can only configure a domain of type 'Range' when a full range (including end) is specified.",
                );
        }
        if domain_type == "interface" && empty(range, "interface") {
            messages.push(
                format!("{key}.interface"),
                "A domain of type 'Interface' requires an interface to be selected.",
            );
        }
        if let Some(types) = domains.get(value(range, "domain")) {
            if types.iter().any(|t| t == "interface") && types.iter().any(|t| t == "range") {
                messages.push_formatted(
                    format!("{key}.domain"),
                    "The domain '%s' cannot be used with both types 'Interface' and 'Range'.",
                    value(range, "domain"),
                );
            }
        }
    }
}

/// A range's router advertisements: an interface, a /64 or longer, and a known combination.
fn range_ra(range: &Field, key: &str, messages: &mut Messages) {
    if empty(range, "interface") && !empty(range, "ra_mode") {
        messages.push(
            format!("{key}.interface"),
            "Selecting an RA Mode requires an interface.",
        );
    }
    if !empty(range, "ra_mode")
        && !empty(range, "prefix_len")
        && php::floatval(value(range, "prefix_len")) < 64.0
    {
        messages.push(
            format!("{key}.prefix_len"),
            "Prefix length must be at least 64 when router advertisements are used.",
        );
    }
    let modes = values(range, "ra_mode");
    if modes.len() > 1
        && !RA_MODE_COMBINATIONS.iter().any(|combination| {
            modes.iter().all(|mode| combination.contains(mode))
                && combination.iter().all(|mode| modes.contains(mode))
        })
    {
        messages.push(format!("{key}.ra_mode"), "Invalid RA mode combination.");
    }
}

fn options(root: &Field, full: bool, messages: &mut Messages) {
    let loosely_in = |text: &str, list: &[&str]| {
        list.iter()
            .any(|item| php::loose_eq(text.as_bytes(), item.as_bytes()))
    };
    for option in items(root, "dhcp_options") {
        if !full && !option.is_changed() {
            continue;
        }
        let key = &option.state.reference;
        if !empty(option, "option") && !empty(option, "option6") {
            messages.push(
                format!("{key}.option"),
                "'Option' and 'Option6' cannot be selected at the same time.",
            );
        }
        if empty(option, "option") && empty(option, "option6") {
            messages.push(
                format!("{key}.option"),
                "Either 'Option' or 'Option6' is required.",
            );
        }
        if value(option, "type") == "match" && empty(option, "set_tag") {
            messages.push(
                format!("{key}.set_tag"),
                "When type is 'Match', a tag must be set.",
            );
        }
        let given = !empty(option, "value");
        if given
            && loosely_in(
                value(option, "option"),
                &["3", "4", "5", "6", "7", "8", "9", "10", "11"],
            )
            && split_values(value(option, "value"))
                .iter()
                .any(|item| !is_ipv4_address(item))
        {
            messages.push(
                format!("{key}.value"),
                "Only IPv4 addresses are allowed for the selected DHCP option.",
            );
        }
        if given && loosely_in(value(option, "option6"), &["22", "23", "31", "34"]) {
            for item in split_values(value(option, "value")) {
                if !is_ipv6_address(item.trim_matches(['[', ']'])) {
                    messages.push(
                        format!("{key}.value"),
                        "Only IPv6 addresses are allowed for the selected DHCPv6 option.",
                    );
                    break;
                } else if !(item.starts_with('[') && item.ends_with(']')) {
                    messages.push(
                        format!("{key}.value"),
                        "Each IPv6 address must be wrapped inside square brackets '[fe80::]'.",
                    );
                    break;
                }
            }
        }
    }
}
