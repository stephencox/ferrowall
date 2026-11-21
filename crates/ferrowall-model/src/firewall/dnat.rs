//! `models/OPNsense/Firewall/DNat.php`: `performValidation()`'s own checks of the port
//! forwards.

use super::util::{is_ip_address, is_subnet};
use crate::fields::Context;
use crate::php;
use crate::validation::Message;
use crate::Field;

pub const CLASS: &str = r"OPNsense\Firewall\DNat";

fn value(rule: &Field, path: &str) -> String {
    rule.find(path)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

/// `DNat::performValidation()`'s own messages, after the fields' own.
pub(crate) fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    let Some(rules) = root.child("rule") else {
        return messages;
    };
    let mut add = |rule: &Field, path: &str, msgid: &str| {
        messages.push(Message {
            field: format!("{}.{path}", rule.state.reference),
            message: ctx.catalog.gettext(msgid).to_string(),
        });
    };
    for (_, rule) in rules.items() {
        if !full && !rule.is_changed() {
            continue;
        }
        let protocol = value(rule, "protocol");
        for port in ["source.port", "destination.port", "local-port"] {
            if !php::empty(&value(rule, port))
                && !["tcp", "udp", "tcp/udp"].contains(&protocol.as_str())
            {
                add(
                    rule,
                    port,
                    "Ports are only valid for TCP or UDP type rules.",
                );
            }
        }
        let ipprotocol = value(rule, "ipprotocol");
        for address in ["source.network", "destination.network", "target"] {
            let network = value(rule, address);
            let family = if network.contains(':') {
                "inet6"
            } else {
                "inet"
            };
            if (is_subnet(&network) || is_ip_address(&network))
                && ["inet", "inet6"].contains(&ipprotocol.as_str())
                && ipprotocol != family
            {
                add(
                    rule,
                    address,
                    "Address type should match selected TCP/IP protocol version.",
                );
            }
        }
        let nordr = !php::empty(&value(rule, "nordr"));
        if nordr && !php::empty(&value(rule, "target")) {
            add(rule, "target", "Target must be empty when No RDR is set.");
        }
        if nordr && !php::empty(&value(rule, "local-port")) {
            add(rule, "local-port", "Port must be empty when No RDR is set.");
        }
    }
    messages
}
