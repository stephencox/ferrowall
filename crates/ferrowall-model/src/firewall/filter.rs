//! `models/OPNsense/Firewall/Filter.php`: `performValidation()`'s own checks of the filter,
//! Source NAT, NPTv6 and One-to-One rules, and `serializeToConfig()`'s save of the Source NAT
//! mode to the legacy `nat.outbound.mode`.

use super::util::{is_ip_address, is_subnet};
use crate::fields::Context;
use crate::php;
use crate::validation::Message;
use crate::{Document, Element, Field};

pub const CLASS: &str = r"OPNsense\Firewall\Filter";

const PORT_PROTOCOLS: [&str; 3] = ["TCP", "UDP", "TCP/UDP"];

/// `(string)$rule->$tag`: empty for a field the rule doesn't have.
fn value(rule: &Field, tag: &str) -> String {
    rule.child(tag)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

/// `!empty((string)$rule->$tag)`.
fn set(rule: &Field, tag: &str) -> bool {
    !php::empty(&value(rule, tag))
}

/// `$rule->$tag->__reference`.
fn reference(rule: &Field, tag: &str) -> String {
    format!("{}.{tag}", rule.state.reference)
}

struct Messages<'a> {
    ctx: &'a Context<'a>,
    list: Vec<Message>,
}

impl Messages<'_> {
    fn add(&mut self, rule: &Field, tag: &str, msgid: &str) {
        self.list.push(Message {
            field: reference(rule, tag),
            message: self.ctx.catalog.gettext(msgid).to_string(),
        });
    }
}

/// "inet6" for a value with a colon, else "inet".
fn family(address: &str) -> &'static str {
    if address.contains(':') {
        "inet6"
    } else {
        "inet"
    }
}

fn is_address(network: &str) -> bool {
    is_subnet(network) || is_ip_address(network)
}

/// `TrafficShaper::fetchAllTargets()`: each enabled pipe's and queue's uuid and type.
fn shaper_targets(ctx: &Context) -> Vec<(String, &'static str)> {
    let content = ctx
        .models
        .node_content(r"OPNsense\TrafficShaper\TrafficShaper", ctx)
        .ok()
        .flatten()
        .unwrap_or_default();
    let mut targets = Vec::new();
    for (path, kind) in [("/pipes/pipe", "dnpipe"), ("/queues/queue", "dnqueue")] {
        let Some(items) = content.pointer(path).and_then(serde_json::Value::as_object) else {
            continue;
        };
        for (uuid, item) in items {
            let enabled = item.get("enabled").and_then(serde_json::Value::as_str);
            if !php::empty(enabled.unwrap_or_default()) {
                targets.push((uuid.clone(), kind));
            }
        }
    }
    targets
}

/// The checks filter and Source NAT rules share.
fn common(rule: &Field, out: &mut Messages) {
    let protocol = value(rule, "protocol");
    let port_protocol = PORT_PROTOCOLS.contains(&protocol.as_str());
    if set(rule, "source_port") && !port_protocol {
        out.add(
            rule,
            "source_port",
            "Source ports are only valid for tcp or udp type rules.",
        );
    }
    if set(rule, "destination_port") && !port_protocol {
        out.add(
            rule,
            "destination_port",
            "Destination ports are only valid for tcp or udp type rules.",
        );
    }
    let ipprotocol = value(rule, "ipprotocol");
    let destination = value(rule, "destination_net");
    if is_address(&destination)
        && !php::loose_eq(family(&destination).as_bytes(), ipprotocol.as_bytes())
    {
        out.add(
            rule,
            "destination_net",
            "Destination address type should match selected TCP/IP protocol version.",
        );
    }
    let source = value(rule, "source_net");
    if is_address(&source) && !php::loose_eq(family(&source).as_bytes(), ipprotocol.as_bytes()) {
        out.add(
            rule,
            "source_net",
            "Source address type should match selected TCP/IP protocol version.",
        );
    }
    for tag in ["source_net", "destination_net"] {
        let network = value(rule, tag);
        if network.contains(',') && network.split(',').any(|part| part == "any") {
            out.add(rule, tag, "Any can not be combined with other aliases");
        }
    }
    if rule.child("icmptype").is_some() && set(rule, "icmptype") && protocol != "ICMP" {
        out.add(rule, "icmptype", "Option only applies to ICMP packets");
    }
    if rule.child("icmp6type").is_some() && set(rule, "icmp6type") && protocol != "IPV6-ICMP" {
        out.add(
            rule,
            "icmp6type",
            "Option only applies to IPV6-ICMP packets",
        );
    }
    if source.contains(',') && value(rule, "source_not") == "1" {
        out.add(
            rule,
            "source_not",
            "Inverting sources is only allowed for single targets to avoid mis-interpretations",
        );
    }
    if destination.contains(',') && value(rule, "destination_not") == "1" {
        out.add(
            rule,
            "destination_not",
            "Inverting destinations is only allowed for single targets to avoid mis-interpretations",
        );
    }
    let interface = value(rule, "interface");
    if set(rule, "interfacenot") && (interface.split(',').count() != 1 || php::empty(&interface)) {
        out.add(
            rule,
            "interfacenot",
            "Inverting interfaces is only allowed for single targets to avoid mis-interpretations",
        );
    }
    if !["TCP", "TCP/UDP"].contains(&protocol.as_str()) {
        for tag in [
            "statetimeout",
            "max-src-conn",
            "tcpflags1",
            "tcpflags2",
            "tcpflags_any",
            "max-src-conn-rate",
            "max-src-conn-rates",
            "overload",
        ] {
            if set(rule, tag) {
                out.add(
                    rule,
                    tag,
                    "Invalid option for other than TCP protocol choices.",
                );
            }
        }
    }
}

/// Source NAT's own: its target.
fn source_nat(rule: &Field, out: &mut Messages) {
    let target = value(rule, "target");
    if target == "any" {
        out.add(rule, "target", "Target address cannot be any.");
    }
    let ipprotocol = value(rule, "ipprotocol");
    if is_address(&target) && !php::loose_eq(family(&target).as_bytes(), ipprotocol.as_bytes()) {
        out.add(
            rule,
            "target",
            "Target address type should match selected TCP/IP protocol version.",
        );
    }
    let target_port = value(rule, "target_port");
    if !php::empty(&target_port) && !PORT_PROTOCOLS.contains(&value(rule, "protocol").as_str()) {
        out.add(
            rule,
            "target_port",
            "Target ports are only valid for tcp or udp type rules.",
        );
    }
    if !php::empty(&target_port)
        && crate::filter_inc::is_alias(out.ctx, &target_port)
        && crate::filter_inc::port_alias(out.ctx, &target_port).len() != 1
    {
        out.add(
            rule,
            "target_port",
            "Target port aliases must resolve to exactly one port or port range.",
        );
    }
    if set(rule, "endpoint-independent") && value(rule, "protocol") != "UDP" {
        out.add(
            rule,
            "endpoint-independent",
            "Endpoint Independent NAT is only available for UDP.",
        );
    }
    if set(rule, "poolopts_sourcehashkey") && value(rule, "poolopts") != "source-hash" {
        out.add(
            rule,
            "poolopts_sourcehashkey",
            "Source Hash Key is only valid for Source Hash type.",
        );
    }
}

/// The adaptive timeouts, one message at most.
fn adaptive(rule: &Field, out: &mut Messages) {
    let start = value(rule, "adaptivestart");
    let end = value(rule, "adaptiveend");
    let max = value(rule, "max");
    if php::empty(&max) && (start == "0" || end == "0") {
        out.add(
            rule,
            "max",
            "Disabling adaptive timeouts is only supported in combination with a configured maximum number of states for the same rule.",
        );
    } else if (start == "0") ^ (end == "0") {
        out.add(
            rule,
            "adaptivestart",
            "Adaptive timeouts must be disabled together.",
        );
    } else if !php::empty(&start) ^ !php::empty(&end) {
        out.add(
            rule,
            "adaptivestart",
            "The adaptive timeouts values must be set together.",
        );
    } else if !php::empty(&max) && !php::empty(&end) && php::intval(&max) > php::intval(&end) {
        out.add(
            rule,
            "adaptiveend",
            "The value of adaptive.end must be greater than the Max states value.",
        );
    } else if !php::empty(&start) && !php::empty(&end) && php::intval(&start) > php::intval(&end) {
        out.add(
            rule,
            "adaptiveend",
            "The value of adaptive.end must be greater than adaptive.start value.",
        );
    }
}

/// A filter rule's own.
fn filter(rule: &Field, targets: &[(String, &'static str)], out: &mut Messages) {
    if set(rule, "received-on") && value(rule, "direction") != "out" {
        out.add(
            rule,
            "received-on",
            "Received-on is only valid for out direction rules.",
        );
    }
    let received_on = value(rule, "received-on");
    if set(rule, "received-on-not")
        && (received_on.split(',').count() != 1 || php::empty(&received_on))
    {
        out.add(
            rule,
            "received-on-not",
            "Inverting received-on interfaces is only allowed for single targets to avoid mis-interpretations",
        );
    }
    adaptive(rule, out);
    if value(rule, "statetype") == "none" {
        for tag in [
            "statetimeout",
            "max",
            "max-src-states",
            "max-src-nodes",
            "adaptivestart",
            "adaptiveend",
            "max-src-conn",
        ] {
            if set(rule, tag) {
                out.add(rule, tag, "Invalid option when statetype is none.");
            }
        }
    }
    if set(rule, "max-src-conn-rate") ^ set(rule, "max-src-conn-rates") {
        let tag = if set(rule, "max-src-conn-rate") {
            "max-src-conn-rates"
        } else {
            "max-src-conn-rate"
        };
        out.add(
            rule,
            tag,
            "Need to specify both a number of connections and a time interval.",
        );
    }
    if set(rule, "tcpflags1") && !set(rule, "tcpflags2") {
        out.add(
            rule,
            "tcpflags2",
            "If you specify TCP flags that should be set you should specify out of which flags as well.",
        );
    }
    if set(rule, "tcpflags1") && set(rule, "tcpflags2") && set(rule, "tcpflags_any") {
        out.add(
            rule,
            "tcpflags_any",
            "If you select any TCP flags, you cannot also select specific ones.",
        );
    }
    if value(rule, "set-prio").is_empty() && !value(rule, "set-prio-low").is_empty() {
        out.add(
            rule,
            "set-prio-low",
            "Set priority for low latency and acknowledgements requires a set priority for normal packets.",
        );
    }
    let (shaper1, shaper2) = (value(rule, "shaper1"), value(rule, "shaper2"));
    if !php::empty(&shaper2) && php::empty(&shaper1) {
        out.add(
            rule,
            "shaper2",
            "A shaper is required when configuring one in the reverse direction.",
        );
    } else if !php::empty(&shaper2) {
        let kind = |uuid: &str| {
            targets
                .iter()
                .find(|(target, _)| target == uuid)
                .map_or("-", |(_, kind)| *kind)
        };
        if kind(&shaper1) != kind(&shaper2) {
            out.add(rule, "shaper2", "Pipes and queues can not be combined.");
        }
    }
    if set(rule, "divert-to") && value(rule, "action") != "pass" {
        out.add(rule, "divert-to", "Divert-to is only valid for pass rules.");
    }
    routing(rule, out);
}

/// A rule's reply-to and gateway: not both, and (26.7.11) either one only with an explicit
/// direction.
fn routing(rule: &Field, out: &mut Messages) {
    let any_direction = value(rule, "direction") == "any";
    if set(rule, "gateway") && set(rule, "replyto") {
        out.add(
            rule,
            "replyto",
            "You can not assign a reply-to destination to a rule that uses a gateway.",
        );
    } else if set(rule, "replyto") && any_direction {
        out.add(
            rule,
            "replyto",
            "Direction must be explicit with rules that specify routing.",
        );
    }
    if set(rule, "gateway") && any_direction {
        out.add(
            rule,
            "gateway",
            "Direction must be explicit with rules that specify routing.",
        );
    }
}

/// `(string)$config->interfaces->$name->$tag`.
fn interface_setting(ctx: &Context, name: &str, tag: &str) -> String {
    ctx.document
        .root
        .child("interfaces")
        .and_then(|all| all.child(name))
        .and_then(|node| node.child(tag))
        .map(Element::text)
        .unwrap_or_default()
}

/// `explode('/', $network . '/' . $default)[1]`.
fn prefix_length(network: &str, default: &str) -> String {
    format!("{network}/{default}")
        .split('/')
        .nth(1)
        .unwrap_or_default()
        .to_string()
}

fn npt(rule: &Field, ctx: &Context, out: &mut Messages) {
    let interface = value(rule, "interface");
    let trackif = value(rule, "trackif");
    if set(rule, "trackif") {
        if set(rule, "destination_net") {
            out.add(
                rule,
                "trackif",
                "A track interface is only allowed without an external prefix.",
            );
        } else if interface_setting(ctx, &interface, "ipaddrv6") != "dhcp6" {
            out.add(
                rule,
                "trackif",
                "The rule interface is not in set to DHCPv6 mode.",
            );
        } else if trackif == interface
            && interface_setting(ctx, &interface, "dhcp6-prefix-id").is_empty()
        {
            out.add(
                rule,
                "trackif",
                "The rule interface requires a prefix ID for association.",
            );
        } else if trackif != interface && {
            let tracked = interface_setting(ctx, &trackif, "track6-interface");
            php::empty(&tracked) || tracked != interface
        } {
            out.add(
                rule,
                "trackif",
                "This interface is not associated with the current rule interface.",
            );
        }
    }
    if set(rule, "destination_net") && set(rule, "source_net") {
        let external = prefix_length(&value(rule, "destination_net"), "128");
        let internal = prefix_length(&value(rule, "source_net"), "128");
        if !php::loose_eq(external.as_bytes(), internal.as_bytes()) {
            out.add(
                rule,
                "destination_net",
                "External subnet should match internal subnet.",
            );
        }
    }
}

fn one_to_one(rule: &Field, out: &mut Messages) {
    // Each address's family and prefix length, by field, in the fields' order.
    let mut families: Vec<(&str, &str)> = Vec::new();
    let mut lengths: Vec<(&str, Option<String>)> = Vec::new();
    for tag in ["source_net", "destination_net", "external"] {
        let network = value(rule, tag);
        let mut length = None;
        if is_address(&network) {
            let found = family(&network);
            families.push((tag, found));
            let default = if found == "inet" { "32" } else { "128" };
            length = Some(prefix_length(&network, default));
        }
        lengths.push((tag, length));
    }
    let mut distinct: Vec<&str> = families.iter().map(|(_, family)| *family).collect();
    distinct.sort_unstable();
    distinct.dedup();
    if distinct.len() > 1 {
        for (tag, _) in &families {
            out.add(rule, tag, "IP protocol families should match.");
        }
    }
    if value(rule, "type") == "binat" && set(rule, "enabled") {
        let length = |name: &str| {
            lengths
                .iter()
                .find(|(tag, _)| *tag == name)
                .and_then(|(_, length)| length.clone())
        };
        if !families.iter().any(|(tag, _)| *tag == "source_net") {
            out.add(
                rule,
                "source_net",
                "For BINAT rules only addresses or subnets are allowed.",
            );
        } else if !loose_eq_nullable(
            length("external").as_deref(),
            length("source_net").as_deref(),
        ) {
            out.add(
                rule,
                "external",
                "External subnet should match internal subnet.",
            );
        }
    }
}

/// PHP's `==` where either side may be null, which equals only `""`.
fn loose_eq_nullable(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => php::loose_eq(a.as_bytes(), b.as_bytes()),
        (None, None) => true,
        (Some(text), None) | (None, Some(text)) => text.is_empty(),
    }
}

/// The items of the array at `path` that are to be checked: changed ones, or all with
/// `full`.
fn checked<'a>(root: &'a Field, path: &str, full: bool) -> Vec<&'a Field> {
    root.find(path)
        .map(|array| {
            array
                .items()
                .map(|(_, item)| item)
                .filter(|item| full || item.is_changed())
                .collect()
        })
        .unwrap_or_default()
}

/// `Filter::performValidation()`'s own messages, after the fields' own.
pub(crate) fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let targets = shaper_targets(ctx);
    let mut out = Messages {
        ctx,
        list: Vec::new(),
    };
    for path in ["rules.rule", "snatrules.rule"] {
        for rule in checked(root, path, full) {
            common(rule, &mut out);
            if rule.child("target").is_some() {
                source_nat(rule, &mut out);
            } else {
                filter(rule, &targets, &mut out);
            }
        }
    }
    for rule in checked(root, "npt.rule", full) {
        npt(rule, ctx, &mut out);
    }
    for rule in checked(root, "onetoone.rule", full) {
        one_to_one(rule, &mut out);
    }
    out.list
}

/// `serializeToConfig()`'s last step: the mode written to `nat.outbound.mode` when it
/// differs from the stored one (SimpleXML creates the elements it needs).
pub(crate) fn save_mode(root: &Field, document: &mut Document) {
    let mode = root
        .find("general.snat_mode")
        .map(|field| field.value().to_string())
        .unwrap_or_default();
    let stored =
        crate::fields::firewall::snat_mode_field::stored_mode(document).unwrap_or_default();
    if stored != mode {
        document.find_or_create("nat/outbound/mode").set_text(&mode);
    }
}
