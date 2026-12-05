//! `models/OPNsense/Unbound/Unbound.php`'s own code: its `performValidation()`, its
//! `getHostAliases()`, and what AliasReflector's `setValue()` does to the model's aliases.

use serde_json::{json, Value};

use crate::fields::Context;
use crate::validation::Message;
use crate::{php, Document, Field};

pub const UNBOUND: &str = r"OPNsense\Unbound\Unbound";

/// One `aliases.alias` item as stored in `config.xml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredAlias {
    pub(crate) host: String,
    pub(crate) hostname: String,
    pub(crate) domain: String,
}

/// The stored `aliases.alias` items, in order: what `getHostAliases()` reads while the
/// model loads.
pub(crate) fn stored_aliases(document: &Document) -> Vec<StoredAlias> {
    let text = |element: &crate::Element, tag: &str| {
        element
            .child(tag)
            .map(crate::Element::text)
            .unwrap_or_default()
    };
    document
        .find("OPNsense/unboundplus/aliases")
        .into_iter()
        .flat_map(|aliases| aliases.children_named("alias"))
        .map(|alias| StoredAlias {
            host: text(alias, "host"),
            hostname: php_trim(&text(alias, "hostname")).to_string(),
            domain: text(alias, "domain"),
        })
        .collect()
}

/// `splitHostDomain()`: the name without blanks and trailing dots, split at its first dot.
fn split_host_domain(name: &str) -> (String, String) {
    let name = php_trim(name).trim_end_matches('.');
    match name.find('.') {
        None => (name.to_string(), String::new()),
        Some(dot) => (name[..dot].to_string(), name[dot + 1..].to_string()),
    }
}

/// PHP's `trim()` with its default characters.
fn php_trim(value: &str) -> &str {
    value.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
}

/// A decoded JSON scalar as PHP's string cast has it (`null` and `false` empty).
fn json_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(true) => "1".into(),
        _ => String::new(),
    }
}

/// `empty()` of a decoded JSON value.
fn json_empty(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => true,
        Value::Array(items) => items.is_empty(),
        Value::Object(items) => items.is_empty(),
        Value::Number(number) => number.as_f64() == Some(0.0),
        Value::String(text) => php::empty(text),
        Value::Bool(true) => false,
    }
}

/// `array_filter(array_map('trim', ...))`: the trimmed names that aren't empty (`"0"` is).
fn names<'a>(items: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    items
        .into_iter()
        .map(php_trim)
        .filter(|name| !php::empty(name))
        .map(String::from)
        .collect()
}

/// `AliasReflector::setValue()` for the host override at `only` (its uuid), or for every
/// host after values were set on the whole model: where a host's `aliases` differs from what
/// loading found, the aliases it no longer names are deleted and those it newly names are
/// added (enabled, pointing at the host, the domain left empty when it is the host's own),
/// each as PHP adds it, even where the host already has the same one. Run once per set, as
/// PHP's `setValue()` runs once.
pub fn reflect_aliases(root: &mut Field, only: Option<&str>) {
    let Some(hosts) = root.find("hosts.host") else {
        return;
    };
    let mut plans: Vec<(String, String, Vec<String>, Vec<String>)> = Vec::new();
    for (uuid, host) in hosts.items() {
        if only.is_some_and(|wanted| wanted != uuid) {
            continue;
        }
        let Some(field) = host.child("aliases") else {
            continue;
        };
        let loaded = field.post_load_value().unwrap_or_default();
        let separator = ",";
        if field.state.value == loaded.join(separator) {
            continue;
        }
        let wanted = names(field.state.value.split(separator));
        let before = names(loaded.iter().map(String::as_str));
        // `array_diff()` both ways, in each list's own order.
        let to_delete: Vec<String> = before
            .iter()
            .filter(|name| !wanted.contains(name))
            .cloned()
            .collect();
        let to_add: Vec<String> = wanted
            .iter()
            .filter(|name| !before.contains(name))
            .cloned()
            .collect();
        if to_delete.is_empty() && to_add.is_empty() {
            continue;
        }
        let domain = host
            .child("domain")
            .map(|domain| domain.state.value.clone())
            .unwrap_or_default();
        plans.push((uuid.to_string(), domain, to_delete, to_add));
    }
    let Some(aliases) = root.find_mut("aliases.alias") else {
        return;
    };
    for (uuid, domain, to_delete, to_add) in plans {
        let own = |name: &str| {
            let (host, alias_domain) = split_host_domain(name);
            let alias_domain = if alias_domain == domain {
                String::new()
            } else {
                alias_domain
            };
            (host, alias_domain)
        };
        let of_host = |aliases: &Field| -> Vec<(String, String, String)> {
            aliases
                .items()
                .filter(|(_, alias)| value(alias, "host") == uuid)
                .map(|(key, alias)| {
                    (
                        key.to_string(),
                        value(alias, "hostname"),
                        value(alias, "domain"),
                    )
                })
                .collect()
        };
        for name in &to_delete {
            let (host, alias_domain) = own(name);
            for (key, hostname, stored_domain) in of_host(aliases) {
                if hostname == host && stored_domain == alias_domain {
                    aliases.del(&key);
                }
            }
        }
        for name in &to_add {
            let (host, alias_domain) = own(name);
            if let Ok(item) = aliases.add(None) {
                // A host override's own fields are plain; set_nodes() can't fail on them.
                let _ = item.set_nodes(&json!({
                    "enabled": "1",
                    "host": uuid,
                    "hostname": host,
                    "domain": alias_domain,
                    "description": "",
                }));
            }
        }
    }
}

fn value(item: &Field, tag: &str) -> String {
    item.child(tag)
        .map(|field| field.state.value.clone())
        .unwrap_or_default()
}

/// `Unbound::performValidation()`'s own checks, after the fields': the port another
/// service's `dns_ports` names (`service list`), a blocklist's source networks of mixed
/// sizes or families, and a host name ending in a dot.
pub fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    port_in_use(root, ctx, full, &mut messages);
    blocklist_networks(root, ctx, full, &mut messages);
    host_names(root, ctx, full, &mut messages);
    messages
}

/// The description of the first service `service list` names, other than `own`, whose
/// `dns_ports` hold `port` (compared loosely, as in_array() does). A service whose
/// `dns_ports` isn't a list is logged and skipped; an answer PHP can't iterate (a warning
/// there) names none. Unbound's and Dnsmasq's `performValidation()` share it.
pub(crate) fn port_user(ctx: &Context, own: &str, port: &str) -> Option<String> {
    let answer = ctx.backend.configd_run("service list").unwrap_or_default();
    let services = match serde_json::from_str::<Value>(&answer) {
        Ok(Value::Array(services)) => services,
        Ok(Value::Object(services)) => services.into_iter().map(|(_, v)| v).collect(),
        _ => Vec::new(),
    };
    for service in services {
        let ports = &service["dns_ports"];
        if json_empty(ports) {
            continue;
        }
        let text = |key: &str| json_text(&service[key]);
        let ports: Vec<&Value> = match ports {
            Value::Array(items) => items.iter().collect(),
            Value::Object(items) => items.values().collect(),
            _ => {
                crate::syslog::log(
                    crate::syslog::Facility::User,
                    crate::syslog::Severity::Error,
                    "opnsense",
                    &format!(
                        "Service {} ({}) reported a faulty \"dns_ports\" entry.",
                        text("description"),
                        text("name")
                    ),
                );
                continue;
            }
        };
        if text("name") != own
            && ports
                .iter()
                .any(|item| php::loose_eq(json_text(item).as_bytes(), port.as_bytes()))
        {
            return Some(text("description"));
        }
    }
    None
}

/// The port another running service lists in its `dns_ports`, checked when Unbound is
/// enabled and its port or switch changed.
fn port_in_use(root: &Field, ctx: &Context, full: bool, messages: &mut Vec<Message>) {
    let general = |tag: &str| root.find(&format!("general.{tag}"));
    let changed = |tag: &str| general(tag).is_some_and(Field::is_changed);
    let enabled = general("enabled")
        .map(|field| field.state.value.clone())
        .unwrap_or_default();
    if (full || changed("enabled") || changed("port")) && !php::empty(&enabled) {
        let port = general("port")
            .map(|field| field.state.value.clone())
            .unwrap_or_default();
        if let Some(description) = port_user(ctx, "unbound", &port) {
            messages.push(Message {
                field: "general.port".into(),
                message: ctx
                    .catalog
                    .gettext("%s is currently using this port.")
                    .replacen("%s", &description, 1),
            });
        }
    }
}

/// A changed policy's source networks of more than one size or family.
fn blocklist_networks(root: &Field, ctx: &Context, full: bool, messages: &mut Vec<Message>) {
    if let Some(blocklists) = root.find("dnsbl.blocklist") {
        for (_, node) in blocklists.items() {
            if !(full || node.is_changed()) {
                continue;
            }
            let Some(nets) = node.child("source_nets") else {
                continue;
            };
            let parts: Vec<&str> = nets.state.value.split(',').collect();
            let mut sizes: Vec<Option<&str>> = Vec::new();
            let mut families: Vec<&str> = Vec::new();
            for part in &parts {
                let size = part.split('/').nth(1);
                if !sizes.contains(&size) {
                    sizes.push(size);
                }
                let family = if part.contains(':') { "inet6" } else { "inet" };
                if !families.contains(&family) {
                    families.push(family);
                }
            }
            if sizes.len() > 1 {
                messages.push(Message {
                    field: nets.state.reference.clone(),
                    message: ctx
                        .catalog
                        .gettext("All offered networks should be equally sized to avoid overlaps.")
                        .into(),
                });
            }
            if families.len() > 1 {
                messages.push(Message {
                    field: nets.state.reference.clone(),
                    message: ctx
                        .catalog
                        .gettext("All offered networks should use the same IP protocol.")
                        .into(),
                });
            }
        }
    }
}

/// A changed host override whose name ends in a dot.
fn host_names(root: &Field, ctx: &Context, full: bool, messages: &mut Vec<Message>) {
    if let Some(hosts) = root.find("hosts.host") {
        for (_, node) in hosts.items() {
            if !(full || node.is_changed()) {
                continue;
            }
            if let Some(hostname) = node.child("hostname") {
                if hostname.state.value.ends_with('.') {
                    messages.push(Message {
                        field: hostname.state.reference.clone(),
                        message: ctx
                            .catalog
                            .gettext("A valid hostname must be specified.")
                            .into(),
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::split_host_domain;

    #[test]
    fn a_name_splits_at_its_first_dot_without_trailing_dots() {
        assert_eq!(
            split_host_domain(" alias-a.lab.internal. "),
            ("alias-a".into(), "lab.internal".into())
        );
        assert_eq!(
            split_host_domain("alias-a."),
            ("alias-a".into(), String::new())
        );
        assert_eq!(split_host_domain(" "), (String::new(), String::new()));
    }
}
