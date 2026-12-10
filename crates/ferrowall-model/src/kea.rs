//! `models/OPNsense/Kea/KeaDhcpv4.php` and `KeaDhcpv6.php`: their own `performValidation()`
//! (per changed reservation, subnet and PD pool, every one in full) and KeaDhcpv4's
//! `setNodes()`, which first fills each autocollecting subnet's router, DNS and NTP options
//! with the first interface address inside it.

use serde_json::Value;

use crate::fields::kea::check_subnet;
use crate::fields::Context;
use crate::firewall::util::{cidr_to_range, is_ip_in_cidr, is_ipv6_address, is_subnet_strict};
use crate::validation::Message;
use crate::{idassoc, php, Field, Model};

pub const DHCPV4: &str = r"OPNsense\Kea\KeaDhcpv4";
pub const DHCPV6: &str = r"OPNsense\Kea\KeaDhcpv6";

fn value<'a>(node: &'a Field, path: &str) -> &'a str {
    path.split('.')
        .try_fold(node, |node, tag| node.child(tag))
        .map_or("", Field::value)
}

/// `isEmpty()`: PHP's `empty()` of the value.
fn empty(node: &Field, path: &str) -> bool {
    php::empty(value(node, path))
}

fn items<'a>(root: &'a Field, path: &str) -> Vec<(&'a str, &'a Field)> {
    path.split('.')
        .try_fold(root, |node, tag| node.child(tag))
        .map(|array| array.items().collect())
        .unwrap_or_default()
}

/// `getNodeByReference("<path>.<uuid>")`.
fn item<'a>(root: &'a Field, path: &str, uuid: &str) -> Option<&'a Field> {
    items(root, path)
        .into_iter()
        .find(|(key, _)| !uuid.is_empty() && *key == uuid)
        .map(|(_, item)| item)
}

/// `general.interfaces->getValues()`.
fn general_interfaces(root: &Field) -> Vec<&str> {
    value(root, "general.interfaces")
        .split(',')
        .filter(|name| !name.is_empty())
        .collect()
}

struct Messages<'a> {
    ctx: &'a Context<'a>,
    out: Vec<Message>,
}

impl Messages<'_> {
    fn push(&mut self, field: String, message: &str) {
        self.out.push(Message {
            field,
            message: self.ctx.catalog.gettext(message).to_string(),
        });
    }

    fn push_formatted(&mut self, field: String, format: &str, args: &[&str]) {
        let message = php::sprintf(self.ctx.catalog.gettext(format), args);
        self.out.push(Message { field, message });
    }
}

/// `isIPv6PrefixInPrefix($child, $parent)`.
fn is_ipv6_prefix_in_prefix(child: &str, parent: &str) -> bool {
    if !is_subnet_strict(child) || !is_subnet_strict(parent) {
        return false;
    }
    let (child_address, child_bits) = child.split_once('/').unwrap_or_default();
    let (parent_address, parent_bits) = parent.split_once('/').unwrap_or_default();
    if !is_ipv6_address(child_address) || !is_ipv6_address(parent_address) {
        return false;
    }
    if php::intval(child_bits) < php::intval(parent_bits) {
        return false;
    }
    is_ip_in_cidr(child_address, parent)
}

/// KeaDhcpv4's `performValidation()` after the base's.
pub fn validation_v4(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Messages {
        ctx,
        out: Vec::new(),
    };
    for (_, reservation) in items(root, "reservations.reservation") {
        if !full && !reservation.is_changed() {
            continue;
        }
        let key = &reservation.state.reference;
        let subnet = item(root, "subnets.subnet4", value(reservation, "subnet"))
            .map_or("", |subnet| value(subnet, "subnet"));
        if !is_ip_in_cidr(value(reservation, "ip_address"), subnet) {
            messages.push(
                format!("{key}.ip_address"),
                "Address not in specified subnet",
            );
        }
        let client_id = empty(reservation, "client_id");
        let hw_address = empty(reservation, "hw_address");
        if !client_id && !hw_address {
            messages.push(
                format!("{key}.hw_address"),
                "Either a client ID or a MAC address should be specified, but not both",
            );
        } else if client_id && hw_address {
            messages.push(
                format!("{key}.hw_address"),
                "Either a client ID or a MAC address should be specified.",
            );
        }
    }
    let interfaces = general_interfaces(root);
    for (_, subnet) in items(root, "subnets.subnet4") {
        if !full && !subnet.is_changed() {
            continue;
        }
        let key = &subnet.state.reference;
        if !empty(subnet, "interface") && !interfaces.contains(&value(subnet, "interface")) {
            messages.push(
                format!("{key}.interface"),
                "Interface is not selected in the general settings.",
            );
        }
    }
    messages.out
}

/// KeaDhcpv6's `performValidation()` after the base's.
pub fn validation_v6(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Messages {
        ctx,
        out: Vec::new(),
    };
    reservations_v6(root, full, &mut messages);
    subnets_v6(root, ctx, full, &mut messages);
    pd_pools_v6(root, ctx, full, &mut messages);
    messages.out
}

fn reservations_v6(root: &Field, full: bool, messages: &mut Messages) {
    for (_, reservation) in items(root, "reservations.reservation") {
        if !full && !reservation.is_changed() {
            continue;
        }
        let key = &reservation.state.reference;
        let mut subnet = "";
        if let Some(node) = item(root, "subnets.subnet6", value(reservation, "subnet")) {
            if !empty(node, "dynamic_prefix") {
                messages.push(
                    format!("{key}.subnet"),
                    "Reservations cannot be assigned to dynamic prefix subnets.",
                );
                continue;
            }
            subnet = value(node, "subnet");
        }
        let address = value(reservation, "ip_address");
        if !is_ip_in_cidr(address, subnet) && !php::empty(address) {
            messages.push(
                format!("{key}.ip_address"),
                "Address not in specified subnet",
            );
        }
        let prefix = value(reservation, "prefix");
        if !is_ipv6_prefix_in_prefix(prefix, subnet) && !php::empty(prefix) {
            messages.push(format!("{key}.prefix"), "Prefix not in specified subnet");
        }
        if php::empty(address) && php::empty(prefix) {
            messages.push(
                format!("{key}.ip_address"),
                "Either an IP address or a Prefix should be specified.",
            );
        }
        let duid = empty(reservation, "duid");
        let hw_address = empty(reservation, "hw_address");
        if !duid && !hw_address {
            messages.push(
                format!("{key}.duid"),
                "Either a DUID or an MAC address should be specified, but not both",
            );
        } else if duid && hw_address {
            messages.push(
                format!("{key}.duid"),
                "Either a DUID or an MAC address should be specified.",
            );
        }
        if !hw_address && !empty(reservation, "option") {
            messages.push(
                format!("{key}.option"),
                "Custom DHCP options on reservations require a DUID reservation.",
            );
        }
    }
}

fn subnets_v6(root: &Field, ctx: &Context, full: bool, messages: &mut Messages) {
    let interfaces = general_interfaces(root);
    let subnets = items(root, "subnets.subnet6");
    for (uuid, subnet) in &subnets {
        if !full && !subnet.is_changed() {
            continue;
        }
        let key = &subnet.state.reference;
        let interface = value(subnet, "interface");
        let dynamic = !empty(subnet, "dynamic_prefix");
        if !interfaces.contains(&interface) {
            messages.push(
                format!("{key}.interface"),
                "Interface is not selected in the general settings.",
            );
        }
        if dynamic {
            if !empty(subnet, "pools") {
                messages.push(
                    format!("{key}.pools"),
                    "Pools cannot be configured when dynamic prefix is enabled, they are automatically generated.",
                );
            }
        } else {
            for pool in check_subnet(value(subnet, "pools"), value(subnet, "subnet")) {
                messages.push_formatted(
                    format!("{key}.pools"),
                    "Pool \"%s\" not in specified subnet.",
                    &[&pool],
                );
            }
        }
        if !dynamic && empty(subnet, "subnet") {
            messages.push(
                format!("{key}.subnet"),
                "Subnet is required when dynamic prefix is disabled.",
            );
        }
        if dynamic && !empty(subnet, "subnet") {
            messages.push(
                format!("{key}.subnet"),
                "Subnet must be empty when dynamic prefix is enabled.",
            );
        }
        if dynamic {
            let another = subnets.iter().any(|(_, other)| {
                other.state.reference != *key
                    && !empty(other, "dynamic_prefix")
                    && value(other, "interface") == interface
            });
            if another {
                messages.push(
                    format!("{key}.interface"),
                    "Only one dynamic prefix subnet may be configured per interface.",
                );
            }
            let pd_pools = items(root, "pd_pools.pd_pool")
                .into_iter()
                .filter(|(_, pool)| value(pool, "subnet") == *uuid)
                .count();
            if pd_pools > 1 {
                messages.push(
                    format!("{key}.dynamic_prefix"),
                    "Only one PD pool may be configured for a dynamic prefix subnet.",
                );
            }
            if idassoc::prefix(ctx, interface).is_none() {
                messages.push(
                    format!("{key}.dynamic_prefix"),
                    "Interface has no identity association prefix configuration.",
                );
            }
        }
        if !empty(subnet, "option_data_autocollect") {
            if !empty(subnet, "option_data.dns_servers") {
                messages.push(
                    format!("{key}.option_data.dns_servers"),
                    "DNS servers must be empty when option data autocollect is enabled.",
                );
            }
            if !empty(subnet, "option_data.domain_search") {
                messages.push(
                    format!("{key}.option_data.domain_search"),
                    "Domain search must be empty when option data autocollect is enabled.",
                );
            }
        }
    }
}

/// The length a dynamic PD pool splits its interface's allocated prefix into
/// (`splitIPv6Prefix($prefix_allocated)[1]`'s), when the prefix can be split.
fn split_length(prefix: &str) -> Option<i64> {
    if !is_subnet_strict(prefix) {
        return None;
    }
    let (address, length) = prefix.split_once('/')?;
    let child = php::intval(length) + 1;
    (is_ipv6_address(address) && child <= 128).then_some(child)
}

fn pd_pools_v6(root: &Field, ctx: &Context, full: bool, messages: &mut Messages) {
    let pools = items(root, "pd_pools.pd_pool");
    for (_, pool) in &pools {
        if !full && !pool.is_changed() {
            continue;
        }
        let key = &pool.state.reference;
        let subnet_uuid = value(pool, "subnet");
        if let Some(subnet) = item(root, "subnets.subnet6", subnet_uuid)
            .filter(|subnet| !empty(subnet, "dynamic_prefix"))
        {
            if pools.iter().any(|(_, other)| {
                other.state.reference != *key && value(other, "subnet") == subnet_uuid
            }) {
                messages.push(
                    format!("{key}.subnet"),
                    "Only one PD pool may be configured for a dynamic prefix subnet.",
                );
            }
            if !empty(pool, "prefix") {
                messages.push(
                    format!("{key}.prefix"),
                    "Prefix must be empty when attached to a dynamic prefix subnet.",
                );
            }
            if !empty(pool, "prefix_len") {
                messages.push(
                    format!("{key}.prefix_len"),
                    "Prefix length must be empty when attached to a dynamic prefix subnet.",
                );
            }
            let allocated = idassoc::prefix(ctx, value(subnet, "interface"))
                .map(|prefix| prefix.allocated)
                .unwrap_or_default();
            if let Some(length) = split_length(&allocated) {
                let delegated = php::intval(value(pool, "delegated_len"));
                if length > 64 {
                    messages.push_formatted(
                        format!("{key}.delegated_len"),
                        "Dynamic prefix \"%s\" is too small to create a non-overlapping PD pool, split prefix length would be \"%d\".",
                        &[&allocated, &length.to_string()],
                    );
                } else if delegated < length {
                    messages.push_formatted(
                        format!("{key}.delegated_len"),
                        "Delegated length %d must be longer than or equal to dynamic PD pool prefix length %d.",
                        &[&delegated.to_string(), &length.to_string()],
                    );
                }
            }
            continue;
        }
        if empty(pool, "prefix_len") {
            messages.push(format!("{key}.prefix_len"), "Prefix length is required.");
            continue;
        }
        if php::intval(value(pool, "prefix_len")) > php::intval(value(pool, "delegated_len")) {
            messages.push(
                format!("{key}.delegated_len"),
                "Delegated length must be longer than or equal to prefix length",
            );
        }
        let subnet = format!("{}/{}", value(pool, "prefix"), value(pool, "prefix_len"));
        let Some((first, _)) = cidr_to_range(&subnet) else {
            messages.push(format!("{key}.prefix"), "Invalid Prefix specified");
            continue;
        };
        if !is_subnet_strict(&subnet) {
            messages.push(
                format!("{key}.prefix"),
                "Invalid Pool boundaries, offered address is not the first address in the prefix.",
            );
        }
        for (_, other) in &pools {
            if other.state.reference == *key {
                continue;
            }
            if item(root, "subnets.subnet6", value(other, "subnet"))
                .is_some_and(|subnet| !empty(subnet, "dynamic_prefix"))
            {
                continue;
            }
            let other_subnet = format!("{}/{}", value(other, "prefix"), value(other, "prefix_len"));
            let Some((other_first, _)) = cidr_to_range(&other_subnet) else {
                continue;
            };
            if is_ip_in_cidr(&other_first, &subnet) || is_ip_in_cidr(&first, &other_subnet) {
                messages.push(
                    format!("{key}.prefix"),
                    "Pool overlaps with an existing one.",
                );
            }
        }
    }
}

/// KeaDhcpv4's `setNodes()` before the base's: each subnet with `option_data_autocollect`
/// gets the system domain as its domain name (26.7.11), and the first address of
/// `interface list ifconfig` (decoded) inside it as its router, DNS and NTP server. Call it
/// before a model-wide `set_nodes()`.
pub fn autocollect(model: &mut Model, ifconfig: &Value, document: &crate::Document) {
    let domain = document
        .root
        .child("system")
        .and_then(|system| system.child("domain"))
        .map(crate::Element::text)
        .unwrap_or_default();
    let addresses: Vec<&str> = ifconfig
        .as_object()
        .into_iter()
        .flat_map(|interfaces| interfaces.values())
        .flat_map(|details| details["ipv4"].as_array().into_iter().flatten())
        .filter_map(|net| net["ipaddr"].as_str())
        .collect();
    let Some(subnets) = model.get_node_by_reference_mut("subnets.subnet4") else {
        return;
    };
    for subnet in subnets.items_mut() {
        if empty(subnet, "option_data_autocollect") {
            continue;
        }
        if let Some(option) = subnet
            .child_mut("option_data")
            .and_then(|options| options.child_mut("domain_name"))
        {
            option.set_value(&domain);
        }
        let cidr = value(subnet, "subnet").to_string();
        let Some(host) = addresses
            .iter()
            .find(|address| is_ip_in_cidr(address, &cidr))
        else {
            continue;
        };
        for field in ["routers", "domain_name_servers", "ntp_servers"] {
            if let Some(option) = subnet
                .child_mut("option_data")
                .and_then(|options| options.child_mut(field))
            {
                option.set_value(host);
            }
        }
    }
}
