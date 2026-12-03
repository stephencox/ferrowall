//! `models/OPNsense/Firewall/Alias.php`: where an alias is used, renaming it everywhere, and
//! the names `Util::isAlias()` knows. Like the PHP, these read the config as it is stored:
//! the legacy sections, the MVC rules, and the stored aliases.

use super::{children_at, children_at_mut, text};
use crate::fields::Context;
use crate::php;
use crate::{Document, Element};

/// `getAliasSource()`: each section that names aliases, and the field in its items.
const SOURCES: &[(&[&str], &[&str])] = &[
    (&["filter", "rule"], &["source", "address"]),
    (&["filter", "rule"], &["source", "network"]),
    (&["filter", "rule"], &["source", "port"]),
    (&["filter", "rule"], &["destination", "address"]),
    (&["filter", "rule"], &["destination", "network"]),
    (&["filter", "rule"], &["destination", "port"]),
    (&["filter", "scrub", "rule"], &["dst"]),
    (&["filter", "scrub", "rule"], &["src"]),
    (&["filter", "scrub", "rule"], &["dstport"]),
    (&["filter", "scrub", "rule"], &["srcport"]),
    (&["nat", "rule"], &["source", "address"]),
    (&["nat", "rule"], &["source", "network"]),
    (&["nat", "rule"], &["source", "port"]),
    (&["nat", "rule"], &["destination", "address"]),
    (&["nat", "rule"], &["destination", "network"]),
    (&["nat", "rule"], &["destination", "port"]),
    (&["nat", "rule"], &["target"]),
    (&["nat", "rule"], &["local-port"]),
    (&["nat", "outbound", "rule"], &["source", "network"]),
    (&["nat", "outbound", "rule"], &["sourceport"]),
    (&["nat", "outbound", "rule"], &["destination", "address"]),
    (&["nat", "outbound", "rule"], &["destination", "network"]),
    (&["nat", "outbound", "rule"], &["dstport"]),
    (&["nat", "outbound", "rule"], &["target"]),
    (
        &["OPNsense", "Firewall", "Filter", "onetoone", "rule"],
        &["source_net"],
    ),
    (
        &["OPNsense", "Firewall", "Filter", "onetoone", "rule"],
        &["destination_net"],
    ),
    (
        &["OPNsense", "Firewall", "Filter", "rules", "rule"],
        &["source_net"],
    ),
    (
        &["OPNsense", "Firewall", "Filter", "rules", "rule"],
        &["source_port"],
    ),
    (
        &["OPNsense", "Firewall", "Filter", "rules", "rule"],
        &["destination_net"],
    ),
    (
        &["OPNsense", "Firewall", "Filter", "rules", "rule"],
        &["destination_port"],
    ),
    (
        &["OPNsense", "Firewall", "Filter", "snatrules", "rule"],
        &["source_net"],
    ),
    (
        &["OPNsense", "Firewall", "Filter", "snatrules", "rule"],
        &["source_port"],
    ),
    (
        &["OPNsense", "Firewall", "Filter", "snatrules", "rule"],
        &["destination_net"],
    ),
    (
        &["OPNsense", "Firewall", "Filter", "snatrules", "rule"],
        &["destination_port"],
    ),
    (
        &["OPNsense", "Firewall", "Filter", "snatrules", "rule"],
        &["target"],
    ),
];

/// Where the stored aliases are.
const ALIASES: &[&str] = &["OPNsense", "Firewall", "Alias", "aliases", "alias"];

/// The field's element in an item, as `$node->a->b` reaches it.
fn field<'a>(item: &'a Element, path: &[&str]) -> Option<&'a Element> {
    path.iter()
        .try_fold(item, |element, name| element.child(name))
}

fn field_mut<'a>(item: &'a mut Element, path: &[&str]) -> Option<&'a mut Element> {
    path.iter()
        .try_fold(item, |element, name| element.child_mut(name))
}

/// `searchConfig($name)`: each item whose field lists `name` (comma separated), as its
/// reference (`filter.rule.0/source.address`) and the item.
fn search_config<'a>(doc: &'a Document, name: &str) -> Vec<(String, &'a Element)> {
    let mut found = Vec::new();
    for (section, path) in SOURCES {
        for (index, item) in children_at(&doc.root, section).into_iter().enumerate() {
            let value = field(item, path).map(Element::text).unwrap_or_default();
            if value.split(',').any(|listed| listed == name) {
                let reference = format!("{}.{index}/{}", section.join("."), path.join("."));
                found.push((reference, item));
            }
        }
    }
    found
}

/// `$alias->content->getNodeData()`'s keys: the content split at newlines.
fn content_items(alias: &Element) -> Vec<String> {
    text(alias, "content")
        .split('\n')
        .map(String::from)
        .collect()
}

/// `whereUsed($name)`: each reference that uses the alias, with the item's description (a
/// nesting alias's name when it has none).
pub fn where_used(doc: &Document, name: &str) -> Vec<(String, String)> {
    let mut result: Vec<(String, String)> = Vec::new();
    let mut put = |key: String, value: String| match result.iter_mut().find(|(k, _)| *k == key) {
        Some((_, old)) => *old = value,
        None => result.push((key, value)),
    };
    for (reference, item) in search_config(doc, name) {
        put(reference, text(item, "descr"));
    }
    for alias in children_at(&doc.root, ALIASES) {
        if matches!(text(alias, "type").as_str(), "geoip" | "urltable") {
            continue;
        }
        if content_items(alias).iter().any(|item| item == name) {
            let uuid = alias.attr("uuid").unwrap_or_default();
            let description = text(alias, "description");
            let shown = if php::empty(&description) {
                text(alias, "name")
            } else {
                description
            };
            put(format!("aliases.alias.{uuid}"), shown);
        }
    }
    result
}

/// The list (split at `separator`) when it names `old`: its duplicates dropped
/// (`array_unique()`) and the first `old` replaced by `new`, as `refactor()` rewrites it.
pub fn renamed_in(list: &str, separator: char, old: &str, new: &str) -> Option<String> {
    if !list.split(separator).any(|item| item == old) {
        return None;
    }
    let mut items: Vec<&str> = Vec::new();
    for item in list.split(separator) {
        if !items.contains(&item) {
            items.push(item);
        }
    }
    if let Some(at) = items.iter().position(|item| *item == old) {
        items[at] = new;
    }
    Some(items.join(&separator.to_string()))
}

/// `refactor($oldname, $newname)`: every reference in the legacy sections and the MVC rules,
/// and every alias that nests it (but GeoIP ones), renamed.
pub fn refactor(doc: &mut Document, old: &str, new: &str) {
    for (section, path) in SOURCES {
        for item in children_at_mut(&mut doc.root, section) {
            let Some(element) = field_mut(item, path) else {
                continue;
            };
            if let Some(renamed) = renamed_in(&element.text(), ',', old, new) {
                element.set_text(&renamed);
            }
        }
    }
    for alias in children_at_mut(&mut doc.root, ALIASES) {
        if text(alias, "type") == "geoip" {
            continue;
        }
        let Some(content) = alias.child_mut("content") else {
            continue;
        };
        if let Some(renamed) = renamed_in(&content.text(), '\n', old, new) {
            content.set_text(&renamed);
        }
    }
}

/// The names `Util::isAlias()` finds: the stored aliases, then the dynamic ones.
pub fn names(ctx: &Context) -> Vec<String> {
    let mut names: Vec<String> = children_at(&ctx.document.root, ALIASES)
        .into_iter()
        .map(|alias| text(alias, "name"))
        .collect();
    names.extend(
        super::dynamic_aliases::collect(ctx)
            .into_iter()
            .map(|(name, _)| name),
    );
    names
}

/// `performValidation()`'s own checks, for each changed alias (every one with `full`): a URL
/// alias's credentials for its authentication type, and a port alias's content.
pub(crate) fn validation(
    root: &crate::fields::Field,
    ctx: &Context,
    full: bool,
) -> Vec<crate::validation::Message> {
    static TOKEN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        // PCRE's `$` also matches before a final newline.
        regex::Regex::new(r"^[A-Za-z0-9\-_.]+\n?$").expect("the pattern is valid")
    });
    let mut messages = Vec::new();
    let Some(aliases) = root
        .child("aliases")
        .and_then(|aliases| aliases.child("alias"))
    else {
        return messages;
    };
    for (_, alias) in aliases.items() {
        if !full && !alias.is_changed() {
            continue;
        }
        let value = |tag: &str| {
            alias
                .child(tag)
                .map(|field| field.value().to_string())
                .unwrap_or_default()
        };
        let (username, password) = (value("username"), value("password"));
        let empty = crate::php::empty;
        let message = match value("authtype").as_str() {
            "Basic" if empty(&username) || empty(&password) => {
                Some("Please provide a username and password when Basic auth is selected")
            }
            "Bearer" if empty(&password) => {
                Some("Please provide an API token when Bearer auth is selected")
            }
            "Bearer" if password.len() > 512 => Some("Invalid token length"),
            "Bearer" if !TOKEN.is_match(&password) => Some("Illegal characters in token"),
            "Header" if empty(&username) || empty(&password) => {
                Some("Please provide a header key and value when Header auth is selected")
            }
            "Header" if username.len() > 255 => Some("Invalid key length"),
            "Header" if password.len() > 512 => Some("Invalid value length"),
            "Header" if !TOKEN.is_match(&username) => Some("Illegal characters in key"),
            "Header" if !TOKEN.is_match(&password) => Some("Illegal characters in value"),
            _ => None,
        };
        if let Some(message) = message {
            messages.push(crate::validation::Message {
                field: format!("{}.authtype", alias.state.reference),
                message: ctx.catalog.gettext(message).into(),
            });
        }
        if value("type") == "port" && empty(&value("content")) {
            messages.push(crate::validation::Message {
                field: format!("{}.content", alias.state.reference),
                message: ctx
                    .catalog
                    .gettext("The selected alias type requires content.")
                    .into(),
            });
        }
    }
    messages
}
