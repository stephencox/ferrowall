//! `models/OPNsense/DHCRelay/DHCRelay.php`'s own `performValidation()`: a destination whose
//! servers mix IPv4 and IPv6, and an interface relayed to more than one IPv4 (or IPv6)
//! destination.

use std::collections::HashSet;

use crate::fields::Context;
use crate::validation::Message;
use crate::Field;

pub const CLASS: &str = r"OPNsense\DHCRelay\DHCRelay";

fn value(item: &Field, tag: &str) -> String {
    item.child(tag)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

pub fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    let (mut dst4, mut dst6) = (HashSet::new(), HashSet::new());
    if let Some(destinations) = root.child("destinations") {
        for (uuid, destination) in destinations.items() {
            let Some(server) = destination.child("server") else {
                continue;
            };
            let servers = server.value();
            // One pass over the text for each family's delimiter.
            let v4 = servers.contains('.');
            let v6 = servers.contains(':');
            if (full || server.is_changed()) && v4 && v6 {
                messages.push(Message {
                    field: server.state.reference.clone(),
                    message: ctx
                        .catalog
                        .gettext("You cannot mix address families for destinations.")
                        .into(),
                });
            }
            if v4 {
                dst4.insert(uuid.to_string());
            } else if v6 {
                dst6.insert(uuid.to_string());
            }
        }
    }
    let Some(relays) = root.child("relays") else {
        return messages;
    };
    // The changed relays' interfaces, by the relay's reference (in order).
    let mut changed: Vec<(String, String)> = Vec::new();
    for (_, relay) in relays.items() {
        if let Some(interface) = relay.child("interface") {
            if full || interface.is_changed() {
                let reference = relay.state.reference.clone();
                match changed.iter_mut().find(|(key, _)| *key == reference) {
                    Some(entry) => entry.1 = interface.value().to_string(),
                    None => changed.push((reference, interface.value().to_string())),
                }
            }
        }
    }
    for (reference, interface) in changed {
        let (mut has_v4, mut has_v6) = (0, 0);
        for (_, relay) in relays.items() {
            if value(relay, "interface") == interface {
                let destination = value(relay, "destination");
                if dst4.contains(&destination) {
                    has_v4 += 1;
                }
                if dst6.contains(&destination) {
                    has_v6 += 1;
                }
            }
        }
        let message = if has_v4 > 1 {
            Some("An IPv4 destination for this relay is already set.")
        } else if has_v6 > 1 {
            Some("An IPv6 destination for this relay is already set.")
        } else {
            None
        };
        if let Some(message) = message {
            messages.push(Message {
                field: format!("{reference}.destination"),
                message: ctx.catalog.gettext(message).into(),
            });
        }
    }
    messages
}
