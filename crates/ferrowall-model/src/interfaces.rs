//! The checks the Interfaces models' own `performValidation()` adds: `Vlan`, `Lagg`, `Bridge`,
//! `Gif` and `Gre` (which share theirs), `VxLan` and `Vip`.

use crate::fields::interfaces::{config_interfaces, text};
use crate::fields::Context;
use crate::php;
use crate::validation::Message;
use crate::Field;

/// A field's value, or `""` when the item has no such field (PHP's `(string)` of null).
fn value(item: &Field, tag: &str) -> String {
    item.child(tag).map(Field::display).unwrap_or_default()
}

fn message(ctx: &Context, field: String, text: &str) -> Message {
    Message {
        field,
        message: ctx.catalog.gettext(text).to_string(),
    }
}

/// `BaseListField::getValues()`: the chosen values.
fn values(item: &Field, tag: &str) -> Vec<String> {
    value(item, tag)
        .split(',')
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

/// The items of `root`'s array `name` that changed (every one with `full`).
fn changed<'a>(root: &'a Field, name: &str, full: bool) -> Vec<&'a Field> {
    root.child(name)
        .into_iter()
        .flat_map(|array| array.items().map(|(_, item)| item))
        .filter(|item| full || item.is_changed())
        .collect()
}

/// `Vlan::performValidation()`: a device name of the right prefix and form, and no VLAN on
/// itself (nor on the name it had before this save).
pub(crate) fn vlans(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let stored = ctx.document.root.child("vlans");
    let previous: Vec<(String, String)> = stored
        .iter()
        .flat_map(|vlans| vlans.elements())
        .filter_map(|vlan| Some((vlan.attr("uuid")?.to_string(), text(vlan, "vlanif"))))
        .collect();
    let mut messages = Vec::new();
    let Some(array) = root.child("vlan") else {
        return messages;
    };
    for (uuid, item) in array.items() {
        for (tag, node) in item.items() {
            if !(full || node.is_changed()) || !matches!(tag, "vlanif" | "if") {
                continue;
            }
            let key = &node.state.reference;
            let (device, parent, tag_value) =
                (value(item, "vlanif"), value(item, "if"), value(item, "tag"));
            if tag == "vlanif" {
                let prefix = if parent.contains("vlan") {
                    "qinq"
                } else {
                    "vlan"
                };
                if device == format!("{parent}_vlan{tag_value}") {
                    continue;
                }
                if !device.starts_with(prefix) {
                    messages.push(Message {
                        field: key.clone(),
                        message: php::sprintf(
                            ctx.catalog
                                .gettext("The device name prefix \"%s\" is required."),
                            &[prefix],
                        ),
                    });
                } else if !numbered(&device, prefix) {
                    messages.push(Message {
                        field: key.clone(),
                        message: php::sprintf(
                            ctx.catalog.gettext(
                                "Only a maximum of 15 characters is allowed starting with \"%s0\" \
                                 combined with numeric characters and dots, e.g. \"%s0.1.104\".",
                            ),
                            &[prefix, prefix],
                        ),
                    });
                }
            }
            // The `if` case, which `vlanif` falls through to.
            let before = previous
                .iter()
                .find(|(stored, _)| stored == uuid)
                .map(|(_, name)| name.as_str())
                .unwrap_or_default();
            if parent == device || before == parent {
                messages.push(message(
                    ctx,
                    key.clone(),
                    "VLAN can not be assigned to itself.",
                ));
            }
        }
    }
    messages
}

/// `/^{$prefix}0([0-9\.]){1,10}$/`.
fn numbered(device: &str, prefix: &str) -> bool {
    let rest = device
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix('0'));
    rest.is_some_and(|rest| {
        (1..=10).contains(&rest.len())
            && rest
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'.')
    })
}

/// `Lagg::performValidation()`: no member is used by another LAGG, and the primary member
/// is one of the members.
pub(crate) fn laggs(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut used: Vec<(String, usize)> = Vec::new();
    if let Some(all) = root.find("lagg") {
        for (_, item) in all.items() {
            for member in value(item, "members").split(',') {
                match used.iter_mut().find(|(name, _)| name == member) {
                    Some(entry) => entry.1 += 1,
                    None => used.push((member.to_string(), 1)),
                }
            }
        }
    }
    let mut messages = Vec::new();
    for item in changed(root, "lagg", full) {
        let primary = value(item, "primary_member");
        let members: Vec<String> = value(item, "members")
            .split(',')
            .map(str::to_string)
            .collect();
        let shared: Vec<&str> = members
            .iter()
            .filter(|member| {
                used.iter()
                    .any(|(name, count)| name == *member && *count > 1)
            })
            .map(String::as_str)
            .collect();
        if !shared.is_empty() {
            messages.push(Message {
                field: format!("{}.members", item.state.reference),
                message: php::sprintf(
                    ctx.catalog
                        .gettext("Members %s are already used in other laggs."),
                    &[&shared.join(",")],
                ),
            });
        }
        if !php::empty(&primary) && !members.contains(&primary) {
            messages.push(Message {
                field: format!("{}.primary_member", item.state.reference),
                message: php::sprintf(
                    ctx.catalog.gettext("Primary member %s not in member list."),
                    &[&primary],
                ),
            });
        }
    }
    messages
}

/// `Bridge::performValidation()`: the span port isn't a member, and every per-port setting
/// names members only.
pub(crate) fn bridges(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    for item in changed(root, "bridged", full) {
        let key = &item.state.reference;
        let members = values(item, "members");
        let span = value(item, "span");
        if !span.is_empty() && members.contains(&span) {
            messages.push(message(
                ctx,
                format!("{key}.span"),
                "Span interface cannot be part of the bridge.",
            ));
        }
        for section in [
            "stp", "edge", "autoedge", "ptp", "autoptp", "static", "private",
        ] {
            if values(item, section)
                .iter()
                .any(|port| !members.contains(port))
            {
                messages.push(message(
                    ctx,
                    format!("{key}.{section}"),
                    "Contains non bridge members.",
                ));
            }
        }
    }
    messages
}

/// `Gif::performValidation()` and `Gre::performValidation()` over the items of `array`: the
/// remote end of the link and of the tunnel are of the local end's address family.
pub(crate) fn tunnels(root: &Field, ctx: &Context, full: bool, array: &str) -> Vec<Message> {
    let family = |address: &str| {
        if address.contains(':') {
            "inet6"
        } else {
            "inet"
        }
    };
    let mut messages = Vec::new();
    for item in changed(root, array, full) {
        let key = &item.state.reference;
        let local = value(item, "local-addr");
        if php::is_ip_address(&local) && family(&local) != family(&value(item, "remote-addr")) {
            messages.push(message(
                ctx,
                format!("{key}.remote-addr"),
                "The remote address family has to match the one used in local.",
            ));
        }
        if family(&value(item, "tunnel-local-addr")) != family(&value(item, "tunnel-remote-addr")) {
            messages.push(message(
                ctx,
                format!("{key}.tunnel-remote-addr"),
                "The remote address family has to match the one used in local.",
            ));
        }
    }
    messages
}

/// `VxLan::performValidation()`: a remote address or a multicast group, not both; a device
/// only with a group, and then one is needed.
pub(crate) fn vxlans(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    for item in changed(root, "vxlan", full) {
        let key = &item.state.reference;
        let group = !php::empty(&value(item, "vxlangroup"));
        let remote = !php::empty(&value(item, "vxlanremote"));
        let device = !php::empty(&value(item, "vxlandev"));
        if group == remote {
            messages.push(message(
                ctx,
                format!("{key}.vxlanremote"),
                "Remote address -or- Multicast group has to be specified",
            ));
            messages.push(message(
                ctx,
                format!("{key}.vxlangroup"),
                "Multicast group -or- Remote address has to be specified",
            ));
        }
        if remote && device {
            messages.push(message(
                ctx,
                format!("{key}.vxlandev"),
                "Remote address is specified, Device must be None",
            ));
        }
        if group && !device {
            messages.push(message(
                ctx,
                format!("{key}.vxlandev"),
                "Multicast group is specified, a Device must also be specified",
            ));
        }
    }
    messages
}

/// `Vip::getInterfaceDeviceType()`: the device of interface `name` without its number
/// (`vtnet0` is `vtnet`, `l2tp` stays whole), or `mismatch` for no such interface.
fn device_type(ctx: &Context, name: &str) -> String {
    config_interfaces(ctx.document)
        .into_iter()
        .find(|(key, _)| *key == name)
        .map_or_else(
            || "mismatch".to_string(),
            |(_, node)| {
                let device = text(node, "if");
                // `preg_replace('/(?<=..)[0-9].*$/', '', $device)`
                let cut = device
                    .char_indices()
                    .skip(2)
                    .find(|(_, character)| character.is_ascii_digit())
                    .map_or(device.len(), |(at, _)| at);
                device[..cut].to_string()
            },
        )
}

const VIRTUAL_TYPES: [&str; 6] = ["lo", "ipsec", "l2tp", "ppp", "pppoe", "pptp"];

/// The fields whose change has `Vip::performValidation()` check an item.
const VIP_FIELDS: [&str; 8] = [
    "mode",
    "subnet",
    "subnet_bits",
    "password",
    "vhid",
    "interface",
    "peer",
    "peer6",
];

/// A VIP's address for the uniqueness check: a link-local one with its interface.
fn scoped_address(item: &Field) -> String {
    let subnet = value(item, "subnet");
    if php::is_link_local(&subnet) {
        format!("{subnet}@{}", value(item, "interface"))
    } else {
        subnet
    }
}

/// `Vip::performValidation()`, for each VIP with a changed address, mode, password, VHID,
/// interface or peer (every one with `full`).
pub(crate) fn vips(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let items: Vec<(&str, &Field)> = root
        .child("vip")
        .map(|array| array.items().collect())
        .unwrap_or_default();
    let addresses: Vec<(&str, String)> = items
        .iter()
        .map(|(_, item)| (item.state.reference.as_str(), scoped_address(item)))
        .collect();
    // The first CARP VIP of each interface and VHID.
    let mut carp: Vec<(String, &Field)> = Vec::new();
    for (_, item) in &items {
        let vhid_key = format!("{}_{}", value(item, "interface"), value(item, "vhid"));
        if value(item, "mode") == "carp" && !carp.iter().any(|(key, _)| *key == vhid_key) {
            carp.push((vhid_key, item));
        }
    }
    let mut messages = Vec::new();
    for (_, item) in &items {
        let touched = VIP_FIELDS.iter().any(|tag| {
            item.child(tag)
                .is_some_and(|field| full || field.is_changed())
        });
        if !touched {
            continue;
        }
        check_address(item, ctx, &mut messages);
        check_mode(item, ctx, &carp, &mut messages);
        let key = item.state.reference.as_str();
        let address = scoped_address(item);
        for (other, found) in &addresses {
            if *other != key && *found == address {
                messages.push(message(
                    ctx,
                    format!("{key}.subnet"),
                    "Address already assigned.",
                ));
            }
        }
    }
    messages
}

/// The network and broadcast checks of CARP and IP alias VIPs, and Proxy ARP's.
fn check_address(item: &Field, ctx: &Context, messages: &mut Vec<Message>) {
    let key = &item.state.reference;
    let subnet = value(item, "subnet");
    let bits = value(item, "subnet_bits");
    let network = format!("{subnet}/{bits}");
    match value(item, "mode").as_str() {
        "carp" | "ipalias" => {
            let Ok(address) = subnet.parse::<std::net::Ipv4Addr>() else {
                return;
            };
            let bits = php::intval(&bits);
            if !php::is_subnet(&network) || bits > 30 {
                return;
            }
            let mask = if bits == 0 {
                0
            } else {
                u32::MAX << (32 - bits)
            };
            let address = u32::from(address);
            let network_address = std::net::Ipv4Addr::from(address & mask).to_string();
            let broadcast = std::net::Ipv4Addr::from((address & mask) | !mask).to_string();
            if subnet == network_address {
                messages.push(message(
                    ctx,
                    format!("{key}.subnet"),
                    "You cannot use the network address.",
                ));
            } else if subnet == broadcast {
                messages.push(message(
                    ctx,
                    format!("{key}.subnet"),
                    "You cannot use the broadcast address.",
                ));
            }
        }
        "proxyarp" => {
            if php::is_subnet(&network) && !php::is_subnet_strict(&network) {
                messages.push(message(
                    ctx,
                    format!("{key}.subnet"),
                    "Only strict subnets are allowed for Proxy ARP types (e.g. 192.168.0.0/24, \
                     192.168.1.1/32).",
                ));
            }
            if VIRTUAL_TYPES.contains(&device_type(ctx, &value(item, "interface")).as_str()) {
                messages.push(message(
                    ctx,
                    format!("{key}.mode"),
                    "The current interface type does not support this mode.",
                ));
            }
        }
        _ => {}
    }
}

/// A CARP VIP's interface, password, VHID and peers, and an IP alias's VHID.
fn check_mode(item: &Field, ctx: &Context, carp: &[(String, &Field)], messages: &mut Vec<Message>) {
    let key = &item.state.reference;
    let interface = value(item, "interface");
    let vhid = value(item, "vhid");
    let first = carp
        .iter()
        .find(|(found, _)| *found == format!("{interface}_{vhid}"))
        .map(|(_, first)| *first);
    let on_virtual = VIRTUAL_TYPES.contains(&device_type(ctx, &interface).as_str());
    match value(item, "mode").as_str() {
        "carp" => {
            if on_virtual {
                messages.push(message(
                    ctx,
                    format!("{key}.mode"),
                    "The current interface type does not support this mode.",
                ));
            }
            if php::empty(&value(item, "password")) {
                messages.push(message(
                    ctx,
                    format!("{key}.password"),
                    "You must specify a CARP password that is shared between the two VHID members.",
                ));
            }
            if php::empty(&vhid) {
                messages.push(message(
                    ctx,
                    format!("{key}.vhid"),
                    "A VHID must be selected for this CARP VIP.",
                ));
            } else if let Some(first) = first.filter(|first| first.state.reference != *key) {
                messages.push(Message {
                    field: format!("{key}.vhid"),
                    message: php::sprintf(
                        ctx.catalog.gettext(
                            "VHID %s is already in use on interface %s. Pick a unique number on \
                             this interface.",
                        ),
                        &[&vhid, &value(first, "interface")],
                    ),
                });
            }
            // A unicast peer of the other address family.
            let peer = if value(item, "subnet").contains(':') {
                "peer"
            } else {
                "peer6"
            };
            if !php::empty(&value(item, peer)) {
                messages.push(message(
                    ctx,
                    format!("{key}.{peer}"),
                    "An (unicast) address can only be configured for the same protocol family.",
                ));
            }
        }
        "ipalias" => {
            if on_virtual && !php::empty(&vhid) {
                messages.push(message(
                    ctx,
                    format!("{key}.vhid"),
                    "The current interface type does not support this mode.",
                ));
            } else if !php::empty(&vhid)
                && first.is_none_or(|first| value(first, "interface") != interface)
            {
                messages.push(Message {
                    field: format!("{key}.vhid"),
                    message: php::sprintf(
                        ctx.catalog.gettext(
                            "VHID %s must be defined on interface %s as a CARP VIP first.",
                        ),
                        &[&vhid, &interface],
                    ),
                });
            }
        }
        _ => {}
    }
}

/// `Vip::whereUsed($address)`: each NAT rule (outbound or port forward) holding the address,
/// described by its description. Every element whose text is the address is a use, its path
/// read from the top-level section down, and the description the first `description`,
/// `descr` or `name` from its parent up to the section's children.
pub fn where_used(
    document: &crate::Document,
    catalog: &crate::gettext::Catalog,
    address: &str,
) -> Vec<String> {
    // The PHP matches these as patterns, `.` matching any character.
    const RELEVANT: [(&str, &str); 2] = [
        (
            "^nat.outbound.rule.",
            "Address %s referenced by outbound nat rule \"%s\"",
        ),
        ("^nat.rule.", "Address %s referenced by port forward \"%s\""),
    ];
    let mut usages = Vec::new();
    let mut chain = Vec::new();
    uses(
        &document.root,
        &mut chain,
        address,
        &mut |chain, element| {
            let mut path: Vec<&str> = chain
                .iter()
                .skip(1)
                .map(|e: &&crate::Element| e.name.as_str())
                .collect();
            path.push(&element.name);
            let joined = format!("{}\n", path.join("."));
            // From the parent up to the section's children (two levels below the document).
            let description = chain
                .iter()
                .skip(2)
                .rev()
                .find_map(|node| {
                    ["description", "descr", "name"]
                        .iter()
                        .map(|tag| text(node, tag))
                        .find(|found| !php::empty(found))
                })
                .unwrap_or_default();
            for (pattern, message) in RELEVANT {
                let matches = regex::Regex::new(pattern).is_ok_and(|found| found.is_match(&joined));
                if matches {
                    usages.push(php::sprintf(
                        catalog.gettext(message),
                        &[address, &description],
                    ));
                }
            }
        },
    );
    usages
}

/// Calls `found` for each element under `element` whose own text is `address`, with its
/// ancestors from the root.
fn uses<'a>(
    element: &'a crate::Element,
    chain: &mut Vec<&'a crate::Element>,
    address: &str,
    found: &mut dyn FnMut(&[&'a crate::Element], &'a crate::Element),
) {
    chain.push(element);
    for child in element.elements() {
        if child.text() == address {
            found(chain, child);
        }
        uses(child, chain, address, found);
    }
    chain.pop();
}

/// `Wlan::performValidation()`: a clone's radio can't change, and each radio a changed clone
/// is on needs exactly one clone marked for the common settings.
pub(crate) fn wlans(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let clones: Vec<&Field> = root
        .child("clone")
        .into_iter()
        .flat_map(|array| array.items().map(|(_, item)| item))
        .collect();
    let mut commons: Vec<(String, usize)> = Vec::new();
    for clone in &clones {
        let radio = value(clone, "if");
        let marked = usize::from(!php::empty(&value(clone, "use_common")));
        match commons.iter_mut().find(|(found, _)| *found == radio) {
            Some((_, count)) => *count += marked,
            None => commons.push((radio, marked)),
        }
    }
    let mut messages = Vec::new();
    for clone in clones {
        if !full && !clone.is_changed() {
            continue;
        }
        let key = &clone.state.reference;
        let radio = value(clone, "if");
        let initial = clone
            .child("if")
            .map(Field::initial_value)
            .unwrap_or_default();
        if initial != radio {
            messages.push(message(
                ctx,
                format!("{key}.if"),
                "Changing interface binding is not allowed",
            ));
        }
        let count = commons
            .iter()
            .find(|(found, _)| *found == radio)
            .map_or(0, |(_, count)| *count);
        if count != 1 {
            messages.push(message(
                ctx,
                format!("{key}.use_common"),
                "Exactly one device should be marked as used for common settings.",
            ));
        }
    }
    messages
}
