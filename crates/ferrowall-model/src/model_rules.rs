//! The checks a model class's own `performValidation()` adds after its fields' own, for the
//! classes that override it here in the model layer.

use crate::fields::Context;
use crate::validation::Message;
use crate::Field;

/// The messages `class`'s own `performValidation()` adds over `root`.
pub(crate) fn validation(class: &str, root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    match class {
        r"OPNsense\Auth\User" => users(root, ctx, full),
        r"OPNsense\Routing\GatewayGroups" => gateway_groups(root, ctx, full),
        r"OPNsense\Routing\Gateways" => gateways(root, ctx, full),
        r"OPNsense\Routes\Route" => routes(root, ctx, full),
        r"OPNsense\Core\InitialSetup" => crate::initial_setup::validation(root, ctx),
        r"OPNsense\Interfaces\Bridge" => crate::interfaces::bridges(root, ctx, full),
        r"OPNsense\Interfaces\Gif" => crate::interfaces::tunnels(root, ctx, full, "gif"),
        r"OPNsense\Interfaces\Gre" => crate::interfaces::tunnels(root, ctx, full, "gre"),
        r"OPNsense\Interfaces\Lagg" => crate::interfaces::laggs(root, ctx, full),
        crate::network_interface::CLASS => crate::network_interface::validation(root, ctx, full),
        r"OPNsense\Interfaces\Vip" => crate::interfaces::vips(root, ctx, full),
        r"OPNsense\Interfaces\Vlan" => crate::interfaces::vlans(root, ctx, full),
        r"OPNsense\Interfaces\VxLan" => crate::interfaces::vxlans(root, ctx, full),
        r"OPNsense\Interfaces\Wlan" => crate::interfaces::wlans(root, ctx, full),
        r"OPNsense\Firewall\Alias" => crate::firewall::alias::validation(root, ctx, full),
        crate::firewall::filter::CLASS => crate::firewall::filter::validation(root, ctx, full),
        crate::firewall::dnat::CLASS => crate::firewall::dnat::validation(root, ctx, full),
        crate::openvpn::CLASS => crate::openvpn::validation(root, ctx, full),
        crate::ipsec::SWANCTL => crate::ipsec::swanctl_validation(root, ctx, full),
        crate::ipsec::IPSEC => crate::ipsec::ipsec_validation(root, ctx, full),
        crate::unbound::UNBOUND => crate::unbound::validation(root, ctx, full),
        crate::netflow::CLASS => crate::netflow::validation(root, ctx, full),
        crate::radvd::CLASS => crate::radvd::validation(root, ctx, full),
        crate::dhcrelay::CLASS => crate::dhcrelay::validation(root, ctx, full),
        crate::dnsmasq::CLASS => crate::dnsmasq::validation(root, ctx, full),
        crate::monit::CLASS => crate::monit::validation(root, ctx, full),
        crate::kea::DHCPV4 => crate::kea::validation_v4(root, ctx, full),
        crate::kea::DHCPV6 => crate::kea::validation_v6(root, ctx, full),
        r"OPNsense\TrafficShaper\TrafficShaper" => {
            crate::trafficshaper::validation(root, ctx, full)
        }
        _ => Vec::new(),
    }
}

/// What `class`'s own `performValidation()` stores in the model as it validates.
pub(crate) fn derive(class: &str, root: &mut Field, ctx: &Context, full: bool) {
    if class == crate::ipsec::IPSEC {
        crate::ipsec::ipsec_derive(root, ctx, full);
    }
    if class == crate::monit::CLASS {
        crate::monit::derive(root, full);
    }
}

/// What setting values does to the rest of `class`'s model besides those fields (an
/// Unbound host override's aliases, kept in the model's own list): for the item at
/// `reference`, or for the whole model without one.
pub(crate) fn reflect(class: &str, root: &mut Field, reference: Option<&str>) {
    if class != crate::unbound::UNBOUND {
        return;
    }
    match reference {
        None => crate::unbound::reflect_aliases(root, None),
        Some(reference) => {
            if let Some(uuid) = reference.strip_prefix("hosts.host.") {
                crate::unbound::reflect_aliases(root, Some(uuid));
            }
        }
    }
}

/// Whether `class`'s own `performValidation()` stores anything (`derive()` does work).
pub(crate) fn derives(class: &str) -> bool {
    class == crate::ipsec::IPSEC || class == crate::monit::CLASS
}

/// `User::performValidation()`, for each changed user (every one with `full`): the scope
/// can't be changed from its default, a system user keeps its name, and every user has a
/// password (or a scrambled one).
fn users(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    let Some(users) = root.child("user") else {
        return messages;
    };
    for (_, user) in users.items() {
        if !full && !user.is_changed() {
            continue;
        }
        let value = |tag: &str| {
            user.child(tag)
                .map(|field| field.value().to_string())
                .unwrap_or_default()
        };
        let key = &user.state.reference;
        let changed = |tag: &str| user.child(tag).is_some_and(Field::is_changed);
        let scope_is_default = user.child("scope").is_some_and(|scope| {
            crate::php::loose_eq(scope.state.default.as_bytes(), scope.value().as_bytes())
        });
        if changed("scope") && !scope_is_default {
            messages.push(Message {
                field: format!("{key}.scope"),
                message: ctx.catalog.gettext("Scope can not be changed.").into(),
            });
        }
        if value("scope") == "system" && changed("name") {
            messages.push(Message {
                field: format!("{key}.name"),
                message: ctx
                    .catalog
                    .gettext("The name of a system user can not be changed.")
                    .into(),
            });
        }
        if crate::php::empty(&value("password")) && crate::php::empty(&value("scrambled_password"))
        {
            messages.push(Message {
                field: format!("{key}.password"),
                message: ctx.catalog.gettext("A password is required").into(),
            });
        }
    }
    messages
}

/// `GatewayGroups::gatewaysInGroup($groupNode)`: the gateways of every tier.
pub(crate) fn gateways_in_group(group: &Field) -> Vec<String> {
    ["item", "item2", "item3", "item4", "item5"]
        .iter()
        .filter_map(|tier| group.child(tier))
        .flat_map(|tier| {
            tier.value()
                .split(',')
                .filter(|name| !crate::php::empty(name))
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// `GatewayGroups::performValidation()`: for each changed group (every one with `full`), its
/// stored name is kept, some tier has a gateway, and no gateway has its name.
fn gateway_groups(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    let Some(groups) = root.child("gateway_group") else {
        return messages;
    };
    let gateways =
        crate::routing::gateways_indexed_by_name(ctx, crate::routing::Included::default());
    let stored = ctx.document.root.child("gateways");
    for (uuid, group) in groups.items() {
        if !full && !group.is_changed() {
            continue;
        }
        let key = &group.state.reference;
        let new = group
            .child("name")
            .map(|name| name.value().to_string())
            .unwrap_or_default();
        for old in stored
            .into_iter()
            .flat_map(|gateways| gateways.children_named("gateway_group"))
        {
            if old.attr("uuid") == Some(uuid)
                && old
                    .child("name")
                    .map(crate::Element::text)
                    .unwrap_or_default()
                    != new
            {
                messages.push(Message {
                    field: format!("{key}.name"),
                    message: ctx
                        .catalog
                        .gettext("Changing name on a gateway group is not allowed.")
                        .into(),
                });
            }
        }
        if gateways_in_group(group).is_empty() {
            for tier in ["item", "item2", "item3", "item4", "item5"] {
                messages.push(Message {
                    field: format!("{key}.{tier}"),
                    message: ctx.catalog.gettext("At least one tier must be set.").into(),
                });
            }
        }
        if gateways.contains_key(&new) {
            messages.push(Message {
                field: format!("{key}.name"),
                message: crate::php::sprintf(
                    ctx.catalog.gettext("A gateway group cannot have the same name with a gateway '%s' please choose another name."),
                    &[&new],
                ),
            });
        }
    }
    messages
}

fn message(field: String, text: &str, ctx: &Context) -> Message {
    Message {
        field,
        message: ctx.catalog.gettext(text).into(),
    }
}

/// PHP's `intval()` of a field's text: its leading digits, else 0.
fn intval(text: &str) -> i64 {
    let text = text.trim_start();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    digits.parse::<i64>().map_or(0, |value| sign * value)
}

fn value(item: &Field, tag: &str) -> String {
    item.child(tag)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

/// `validateNameChange()` and `validateDynamicMatch()`: a stored gateway keeps its name,
/// and a dynamic one is only for an interface without a static address of its family.
fn gateway_identity(
    item: &Field,
    uuid: &str,
    stored: &[&crate::Element],
    ctx: &Context,
) -> Vec<Message> {
    let mut messages = Vec::new();
    let key = &item.state.reference;
    let name = value(item, "name");
    for old in stored {
        let old_name = old
            .child("name")
            .map(crate::Element::text)
            .unwrap_or_default();
        if old.attr("uuid") == Some(uuid) && old_name != name {
            messages.push(message(
                format!("{key}.name"),
                "Changing name on a gateway is not allowed.",
                ctx,
            ));
        }
    }
    if value(item, "gateway").parse::<std::net::IpAddr>().is_err() {
        let v4 = value(item, "ipprotocol") == "inet";
        let address = ctx
            .document
            .root
            .child("interfaces")
            .and_then(|interfaces| interfaces.child(&value(item, "interface")))
            .and_then(|iface| iface.child(if v4 { "ipaddr" } else { "ipaddrv6" }))
            .map(crate::Element::text)
            .unwrap_or_default();
        if !address.is_empty() && address.parse::<std::net::IpAddr>().is_ok() {
            messages.push(Message {
                field: format!("{key}.gateway"),
                message: crate::php::sprintf(
                    ctx.catalog.gettext(
                        "Dynamic gateway values cannot be specified for interfaces with a static %s configuration.",
                    ),
                    &[if v4 { "IPv4" } else { "IPv6" }],
                ),
            });
        }
    }
    messages
}

/// The gateway and monitor addresses of the gateway's family, and a monitor no other
/// gateway has (`monitors`: each gateway's, `unique:` without `monitor_noroute`).
fn gateway_addresses(
    item: &Field,
    uuid: &str,
    monitors: &[(String, String)],
    ctx: &Context,
) -> Vec<Message> {
    let mut messages = Vec::new();
    let key = &item.state.reference;
    let family = value(item, "ipprotocol");
    for field in ["gateway", "monitor"] {
        let address = value(item, field);
        if address.is_empty() || address == "dynamic" {
            continue;
        }
        if family == "inet" && address.parse::<std::net::Ipv4Addr>().is_err() {
            messages.push(message(
                format!("{key}.{field}"),
                "Invalid IPv4 address",
                ctx,
            ));
        } else if family == "inet6" && address.parse::<std::net::Ipv6Addr>().is_err() {
            messages.push(message(
                format!("{key}.{field}"),
                "Invalid IPv6 address",
                ctx,
            ));
        } else if field == "monitor" {
            let others: Vec<&str> = monitors
                .iter()
                .filter(|(other, _)| other != uuid)
                .map(|(_, monitor)| monitor.as_str())
                .collect();
            let unique = format!("unique:{address}");
            if others.contains(&unique.as_str())
                || (crate::php::empty(&value(item, "monitor_noroute"))
                    && others.contains(&address.as_str()))
            {
                messages.push(message(
                    format!("{key}.monitor"),
                    "This monitor IP address already exists.",
                    ctx,
                ));
            }
        }
    }
    messages
}

/// The monitor's thresholds as they apply (`calculateCurrent()`): low under high, and a
/// time period of at least twice the probe and loss intervals.
fn gateway_thresholds(item: &Field, ctx: &Context) -> Vec<Message> {
    let mut messages = Vec::new();
    let key = &item.state.reference;
    let current = |property: &str| {
        let own = value(item, property);
        intval(if crate::php::empty(&own) {
            crate::routing::dpinger_default(property)
        } else {
            &own
        })
    };
    if current("latencylow") > current("latencyhigh") {
        messages.push(message(
            format!("{key}.latencyhigh"),
            "The high latency threshold needs to be higher than the low latency threshold.",
            ctx,
        ));
    }
    if current("losslow") > current("losshigh") {
        messages.push(message(
            format!("{key}.losshigh"),
            "The high Packet Loss threshold needs to be higher than the low Packet Loss threshold.",
            ctx,
        ));
    }
    if current("time_period") < 2 * (current("interval") + current("loss_interval")) {
        messages.push(message(
            format!("{key}.time_period"),
            "The time period needs to be at least 2 times the sum of the probe interval and the loss interval.",
            ctx,
        ));
    }
    messages
}

/// `Gateways::performValidation()`: for each changed gateway (every one with `full`), its
/// identity, its addresses, then its thresholds.
fn gateways(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    let Some(items) = root.child("gateway_item") else {
        return messages;
    };
    let monitors: Vec<(String, String)> = items
        .items()
        .filter(|(_, item)| !value(item, "monitor").is_empty())
        .map(|(uuid, item)| {
            let unique = if crate::php::empty(&value(item, "monitor_noroute")) {
                "unique:"
            } else {
                ""
            };
            (
                uuid.to_string(),
                format!("{unique}{}", value(item, "monitor")),
            )
        })
        .collect();
    let stored: Vec<&crate::Element> = ctx
        .document
        .root
        .child("OPNsense")
        .and_then(|opnsense| opnsense.child("Gateways"))
        .map(|gateways| gateways.children_named("gateway_item").collect())
        .unwrap_or_default();
    for (uuid, item) in items.items() {
        if !full && !item.is_changed() {
            continue;
        }
        messages.extend(gateway_identity(item, uuid, &stored, ctx));
        messages.extend(gateway_addresses(item, uuid, &monitors, ctx));
        messages.extend(gateway_thresholds(item, ctx));
    }
    messages
}

/// `Route::performValidation()`: for each changed route (every one with `full`) whose
/// gateway is one of the list's (configd's, as the field offers them), the gateway's family
/// (from the address its label ends with, or the family it names) is the network's; an IPv6
/// gateway may carry an IPv4 network (RFC 5549).
fn routes(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    let Some(routes) = root.child("route") else {
        return messages;
    };
    for (_, route) in routes.items() {
        if !full && !route.is_changed() {
            continue;
        }
        let network_family = if value(route, "network").contains(':') {
            "inet6"
        } else {
            "inet"
        };
        let Some(gateway) = route.child("gateway") else {
            continue;
        };
        let options = gateway.kind.node_data(&gateway.state, ctx);
        let Some(label) = options
            .get(gateway.value())
            .map(|option| option["value"].as_str().unwrap_or_default().to_string())
        else {
            // "an invalid gateway ends up with another validation error"
            continue;
        };
        let address = label
            .rsplit('-')
            .next()
            .unwrap_or_default()
            .trim()
            .to_string();
        let gateway_family = if address == "inet" || address == "inet6" {
            address.clone()
        } else if address.contains(':') {
            "inet6".into()
        } else {
            "inet".into()
        };
        if gateway_family == "inet6" && network_family == "inet" {
            continue;
        }
        if address.is_empty() || gateway_family != network_family {
            messages.push(message(
                gateway.state.reference.clone(),
                "Specify a valid gateway from the list matching the networks ip protocol.",
                ctx,
            ));
        }
    }
    messages
}
