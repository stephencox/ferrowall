//! `www/firewall_scrub.php`: Firewall: Settings: Normalization. The GET is the general
//! settings, the scrub rules (`$config['filter']['scrub']['rule']`) with their interfaces,
//! sources and destinations described, the saved message (`?savemsg=`) and the apply box while
//! the filter is dirty. The POST is the page's `act`: `edit` (the general settings), `del`,
//! `del_x`, `move` and `toggle`, each marking the filter dirty
//! (`/var/lib/php/tmp/filter.dirty`, which the stock pages read too), or `apply`, which
//! reloads the filter and clears the marker.

use ferrowall_model::filter_inc::{
    alias_description, is_alias, move_config_list_items, specialnets,
};
use ferrowall_model::interfaces_inc::{
    config_section, legacy_config_get_interfaces, set_config_section,
};
use ferrowall_model::{Document, Error};
use serde_json::{json, Map, Value};

use super::legacy::{Page, Saved, Step, Visit, Write};
use super::legacy_util::{empty, is_subsystem_dirty, list, text};

pub const PAGE: Page = Page {
    name: "firewall_scrub.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// The general settings, each `enabled` in `<system>` when on.
const GENERAL: [&str; 3] = ["scrubnodf", "scrubrnid", "scrub_interface_disable"];

/// `config_read_array('filter', 'scrub', 'rule')`: the rules, in their order.
pub(super) fn scrub_rules(doc: &Document) -> Vec<Value> {
    let rules = config_section(doc, "filter")
        .get("scrub")
        .and_then(|scrub| scrub.get("rule"))
        .cloned();
    match rules {
        Some(Value::Array(items)) => items,
        Some(Value::Object(entries)) => entries.into_values().collect(),
        _ => Vec::new(),
    }
}

/// `$a_scrub = …; write_config()`: the rules back in `<filter><scrub>`.
pub(super) fn put_scrub_rules(doc: &mut Document, rules: Vec<Value>) {
    let mut filter = match config_section(doc, "filter") {
        Value::Object(entries) => entries,
        _ => Map::new(),
    };
    // `$config['filter']['scrub']['rule'] = …`: the section stays where it is.
    let scrub = filter.entry("scrub").or_insert(Value::Null);
    if !scrub.is_object() {
        *scrub = Value::Object(Map::new());
    }
    if let Value::Object(entries) = scrub {
        entries.insert("rule".into(), Value::Array(rules));
    }
    set_config_section(doc, "filter", &Value::Object(filter));
}

/// `isset($list[$key])` for a posted key: the position, when the text is that integer key as
/// PHP spells it.
pub(super) fn list_key(key: &str, count: usize) -> Option<usize> {
    key.parse::<usize>()
        .ok()
        .filter(|index| index.to_string() == key && *index < count)
}

pub(super) fn field(rule: &Value, key: &str) -> String {
    rule.get(key).map(crate::php::string).unwrap_or_default()
}

/// A source or destination cell: an alias (named, its summary as the title, a link to its
/// editor), an interface's network or address (its label), or the text as it is.
pub(super) fn network_cell(
    ctx: &ferrowall_model::Context,
    nets: &[(String, String)],
    not: bool,
    value: &str,
) -> Value {
    if is_alias(ctx, value) {
        return json!({
            "not": not, "value": value, "kind": "alias",
            "title": alias_description(ctx, value).unwrap_or_default(),
        });
    }
    match nets
        .iter()
        .find(|(key, label)| key == value && !crate::php::empty_text(label))
    {
        Some((_, label)) => json!({"not": not, "value": value, "kind": "net", "label": label}),
        None => json!({"not": not, "value": value, "kind": "address"}),
    }
}

/// The interfaces a rule names (`a,b`), each by its description, the ones not configured
/// left out.
pub(super) fn interface_descrs(doc: &Document, names: &str) -> String {
    let configured = legacy_config_get_interfaces(doc, None);
    names
        .split(',')
        .filter_map(|name| configured.get(name))
        .map(|iface| field(iface, "descr"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let doc = &*visit.doc;
    let system = config_section(doc, "system");
    let gettext = |msgid| visit.catalog.gettext(msgid).to_string();
    let dirty = is_subsystem_dirty(visit.state.system.php_tmp_dir(), "filter");
    let rules = crate::base::api_mutable_model_controller_base::with_fresh_context(
        visit.state,
        doc,
        visit.catalog,
        |ctx| {
            let nets = specialnets(doc, visit.catalog, false);
            scrub_rules(doc)
                .iter()
                .enumerate()
                .map(|(id, rule)| {
                    json!({
                        "id": id,
                        "disabled": !empty(rule.get("disabled")),
                        "interfaces": interface_descrs(doc, &field(rule, "interface")),
                        "src": network_cell(ctx, &nets, !empty(rule.get("srcnot")), &field(rule, "src")),
                        "dst": network_cell(ctx, &nets, !empty(rule.get("dstnot")), &field(rule, "dst")),
                        "descr": field(rule, "descr"),
                    })
                })
                .collect::<Vec<_>>()
        },
    );
    let mut answer = Map::new();
    for name in GENERAL {
        answer.insert(name.into(), json!(!empty(system.get(name))));
    }
    answer.insert(
        "savemsg".into(),
        if empty(visit.query.get("savemsg")) {
            Value::Null
        } else {
            json!(gettext(
                "The settings have been applied and the rules are now reloading in the background."
            ))
        },
    );
    answer.insert("dirty".into(), json!(dirty));
    answer.insert(
        "apply".into(),
        if dirty {
            json!(gettext("The firewall rule configuration has been changed.<br />You must apply the changes in order for them to take effect."))
        } else {
            Value::Null
        },
    );
    answer.insert("rules".into(), Value::Array(rules));
    Ok(Value::Object(answer))
}

/// A save that marks the filter dirty and sends the browser back to the list.
pub(super) fn saved_dirty(visit: &Visit, location: &str, subsystem: &str) -> Saved {
    Saved::Page {
        answer: json!({ "result": "saved", "location": location }),
        write: Some(Write::Default),
        steps: vec![Step::file(
            visit
                .state
                .system
                .php_tmp_dir()
                .join(format!("{subsystem}.dirty")),
            String::new(),
            0o644,
        )],
    }
}

pub(super) fn unchanged() -> Saved {
    Saved::Page {
        answer: json!({ "result": "unchanged" }),
        write: None,
        steps: Vec::new(),
    }
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let mut rules = scrub_rules(visit.doc);
    let act = text(post, "act");
    let id = list_key(&text(post, "id"), rules.len());
    let selected = list(post, "rule");
    if act == "edit" {
        let mut system = match config_section(visit.doc, "system") {
            Value::Object(entries) => entries,
            _ => Map::new(),
        };
        for name in GENERAL {
            if empty(post.get(name)) {
                system.shift_remove(name);
            } else {
                system.insert(name.into(), json!("enabled"));
            }
        }
        set_config_section(visit.doc, "system", &Value::Object(system));
        return saved_dirty(visit, "/firewall_scrub.php", "filter");
    }
    if post.get("apply").is_some_and(|value| !value.is_null()) {
        // 26.7.10: `if (write_config())` ("misuse write to check for write access"), then the
        // reload and the marker cleared.
        return Saved::Page {
            answer: json!({ "result": "saved", "location": "/firewall_scrub.php?savemsg=yes" }),
            write: Some(Write::Default),
            steps: vec![
                Step::configd("filter reload", &[]),
                Step::remove(visit.state.system.php_tmp_dir().join("filter.dirty")),
            ],
        };
    }
    match act.as_str() {
        "del" if id.is_some() => {
            rules.remove(id.unwrap_or_default());
        }
        "del_x" if !selected.is_empty() => {
            let count = rules.len();
            let gone: Vec<usize> = selected
                .iter()
                .filter_map(|key| list_key(key, count))
                .collect();
            rules = rules
                .into_iter()
                .enumerate()
                .filter(|(index, _)| !gone.contains(index))
                .map(|(_, rule)| rule)
                .collect();
        }
        "move" if !selected.is_empty() => {
            // A target that isn't a rule moves the selection to the end.
            let target = id.unwrap_or(rules.len()).to_string();
            rules = move_config_list_items(&rules, &target, Some(&selected))
                .into_iter()
                .flatten()
                .collect();
        }
        "toggle" if id.is_some() => {
            let rule = &mut rules[id.unwrap_or_default()];
            if let Value::Object(entries) = rule {
                if entries
                    .get("disabled")
                    .is_some_and(|value| !value.is_null())
                {
                    entries.shift_remove("disabled");
                } else {
                    entries.insert("disabled".into(), json!(true));
                }
            }
        }
        _ => return unchanged(),
    }
    put_scrub_rules(visit.doc, rules);
    saved_dirty(visit, "/firewall_scrub.php", "filter")
}
