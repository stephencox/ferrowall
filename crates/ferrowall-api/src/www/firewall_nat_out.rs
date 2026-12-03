//! `www/firewall_nat_out.php`: Firewall: NAT: Outbound, the legacy rules' page (shown while
//! legacy outbound rules exist). The GET is the mode (automatic when none is stored), the
//! apply box while the NAT is dirty, the manual rules described as the page describes them,
//! and for automatic and hybrid mode the automatic rules, whose interfaces the filter plugin
//! system knows (the firewall helper's `outbound`). The POST is the page's actions in its
//! order: `apply` (written, the filter reloaded, the NAT and filter markers cleared, the page
//! shown again), the mode's `save`, then `act`'s `del`, `del_x`, `toggle_enable` and
//! `toggle_disable` (each posted index set, rule or not, as on 26.7: upstream-php-bugs.md
//! #48), `move` and `toggle`. The mode is stored as posted (#47).

use ferrowall_model::filter_inc::{
    alias_description, is_alias, is_specialnet, move_config_list_items, specialnets,
};
use ferrowall_model::interfaces_inc::{
    config_section, convert_friendly_interface_to_friendly_descr, set_config_section,
};
use ferrowall_model::{sprintf, Document, Error};
use serde_json::{json, Map, Value};

use super::firewall_schedule::list_of;
use super::firewall_scrub::{field, list_key, saved_dirty, unchanged};
use super::legacy::{Page, Saved, Step, Visit, Write};
use super::legacy_util::{
    clear_subsystem_dirty, empty, is_ipaddrv4, is_subsystem_dirty, list, text,
};

pub const PAGE: Page = Page {
    name: "firewall_nat_out.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// `config_read_array('nat', 'outbound', 'rule')`.
pub(super) fn outbound_rules(doc: &Document) -> Vec<Value> {
    list_of(
        config_section(doc, "nat")
            .get("outbound")
            .and_then(|outbound| outbound.get("rule")),
    )
}

/// `$config['nat']['outbound']`, changed by `edit` and written back.
pub(super) fn with_outbound(doc: &mut Document, edit: impl FnOnce(&mut Map<String, Value>)) {
    let mut nat = match config_section(doc, "nat") {
        Value::Object(entries) => entries,
        _ => Map::new(),
    };
    let outbound = nat.entry("outbound").or_insert(Value::Null);
    if !outbound.is_object() {
        *outbound = Value::Object(Map::new());
    }
    if let Value::Object(entries) = outbound {
        edit(entries);
    }
    set_config_section(doc, "nat", &Value::Object(nat));
}

pub(super) fn put_outbound_rules(doc: &mut Document, rules: Vec<Value>) {
    with_outbound(doc, |outbound| {
        outbound.insert("rule".into(), Value::Array(rules));
    });
}

/// The stored mode, `automatic` when there is none (the page sets that in memory only).
fn mode(doc: &Document) -> String {
    let nat = config_section(doc, "nat");
    match nat
        .get("outbound")
        .and_then(|outbound| outbound.get("mode"))
    {
        None | Some(Value::Null) => "automatic".into(),
        Some(value) => crate::php::string(value),
    }
}

fn alias_cell(ctx: &ferrowall_model::Context, value: &str, shown: &str) -> Value {
    json!({
        "kind": "alias",
        "value": value,
        "label": shown,
        "title": alias_description(ctx, value).unwrap_or_default(),
    })
}

fn text_cell(shown: &str) -> Value {
    json!({ "kind": "text", "label": shown })
}

/// A rule's source or destination cell: an alias, an interface's network or address by its
/// label, or the text (the firewall's own name for `(self)`, `*` for any destination).
fn network(
    ctx: &ferrowall_model::Context,
    nets: &[(String, String)],
    side: &Value,
    destination: bool,
) -> Value {
    let network = field(side, "network");
    let mut cell = if side.get("network").is_some() && is_alias(ctx, &network) {
        alias_cell(ctx, &network, &network)
    } else if is_specialnet(ctx.document, &network) {
        let label = nets
            .iter()
            .find(|(key, _)| *key == network)
            .map(|(_, label)| label.clone());
        text_cell(&label.unwrap_or_default())
    } else if destination {
        text_cell(&if side.get("any").is_some() {
            "*".to_string()
        } else {
            field(side, "address")
        })
    } else if network == "(self)" {
        text_cell(ctx.catalog.gettext("This Firewall"))
    } else {
        text_cell(&network)
    };
    if let Value::Object(entries) = &mut cell {
        entries.insert("not".into(), json!(side.get("not").is_some()));
    }
    cell
}

/// A port cell: `*` for none, an alias, or the port, after the protocol (`tcp/`).
fn port(ctx: &ferrowall_model::Context, rule: &Value, key: &str) -> Value {
    let value = field(rule, key);
    let mut cell = if empty(rule.get(key)) {
        text_cell("*")
    } else if is_alias(ctx, &value) {
        alias_cell(ctx, &value, &value)
    } else {
        text_cell(&value)
    };
    if let Value::Object(entries) = &mut cell {
        let protocol = if empty(rule.get("protocol")) {
            String::new()
        } else {
            format!("{}/", field(rule, "protocol"))
        };
        entries.insert("protocol".into(), json!(protocol));
    }
    cell
}

/// The NAT address cell: no NAT, the interface's address, a network's label, the other
/// subnet, or the target; an alias as itself, an interface address (`$interface_names`) by
/// its name.
fn nat_address(
    ctx: &ferrowall_model::Context,
    nets: &[(String, String)],
    names: &[(String, String)],
    rule: &Value,
) -> Value {
    let target = field(rule, "target");
    let shown = if rule.get("nonat").is_some() {
        "<I>NO NAT</I>".to_string()
    } else if empty(rule.get("target")) {
        ctx.catalog.gettext("Interface address").to_string()
    } else if is_specialnet(ctx.document, &target) {
        nets.iter()
            .find(|(key, _)| *key == target)
            .map(|(_, label)| label.clone())
            .unwrap_or_default()
    } else if target == "other-subnet" {
        format!(
            "{}/{}",
            field(rule, "targetip"),
            field(rule, "targetip_subnet")
        )
    } else {
        target.clone()
    };
    if rule.get("target").is_some() && is_alias(ctx, &target) {
        alias_cell(ctx, &target, &shown)
    } else if let Some((_, name)) = names
        .iter()
        .find(|(address, name)| *address == shown && !name.is_empty())
    {
        text_cell(name)
    } else {
        text_cell(&shown)
    }
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let doc = &*visit.doc;
    let catalog = visit.catalog;
    let mode = mode(doc);
    let dirty = is_subsystem_dirty(visit.state.system.php_tmp_dir(), "natconf");
    // `$interface_names`: each interface's IPv4 address, as "<descr> address".
    let names: Vec<(String, String)> = config_section(doc, "interfaces")
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, iface)| is_ipaddrv4(&field(iface, "ipaddr")))
        .map(|(name, iface)| {
            let descr = if empty(iface.get("descr")) {
                name.clone()
            } else {
                field(iface, "descr")
            };
            (
                field(iface, "ipaddr"),
                sprintf(catalog.gettext("%s address"), &[&descr]),
            )
        })
        .collect();
    let muted_mode = mode == "disabled" || mode == "automatic";
    let rules = crate::base::api_mutable_model_controller_base::with_context(
        visit.state,
        doc,
        catalog,
        |ctx| {
            let nets = specialnets(doc, catalog, false);
            outbound_rules(doc)
            .iter()
            .enumerate()
            .map(|(id, rule)| {
                let disabled = rule.get("disabled").is_some_and(|value| !value.is_null());
                let nat = nat_address(ctx, &nets, &names, rule);
                json!({
                    "id": id,
                    "disabled": disabled,
                    "muted": muted_mode || disabled,
                    "category": field(rule, "category"),
                    "interface": convert_friendly_interface_to_friendly_descr(doc, &field(rule, "interface")).unwrap_or_default(),
                    "source": network(ctx, &nets, rule.get("source").unwrap_or(&Value::Null), false),
                    "sourceport": port(ctx, rule, "sourceport"),
                    "destination": network(ctx, &nets, rule.get("destination").unwrap_or(&Value::Null), true),
                    "dstport": port(ctx, rule, "dstport"),
                    "nat_address": nat["label"].clone(),
                    "nat_address_cell": nat,
                    "nat_port": if empty(rule.get("natport")) { "*".to_string() } else { field(rule, "natport") },
                    "static_port": catalog.gettext(if rule.get("staticnatport").is_some() { "YES" } else { "NO" }),
                    "descr": field(rule, "descr"),
                })
            })
            .collect::<Vec<_>>()
        },
    );
    let automatic = if mode == "automatic" || mode == "hybrid" {
        let answer: Value = serde_json::from_str(&visit.configd("ferrowall firewall outbound"))
            .unwrap_or(Value::Null);
        let strings = |key: &str| -> Vec<String> {
            answer[key]
                .as_array()
                .into_iter()
                .flatten()
                .map(crate::php::string)
                .collect()
        };
        let mut sources: Vec<String> = strings("interfaces")
            .iter()
            .map(|descr| sprintf(catalog.gettext("%s networks"), &[descr]))
            .collect();
        sources.extend(strings("networks"));
        json!({ "sources": sources.join(", "), "uplinks": strings("uplinks") })
    } else {
        Value::Null
    };
    Ok(json!({
        "mode": mode,
        "dirty": dirty,
        "apply": if dirty {
            json!(format!(
                "{}<br />{}",
                catalog.gettext("The NAT configuration has been changed."),
                catalog.gettext("You must apply the changes in order for them to take effect.")
            ))
        } else {
            Value::Null
        },
        "rules": rules,
        "automatic": automatic,
    }))
}

/// `$a_out[$rulei]['disabled'] = $disabled` for each posted index: a rule's flag, or a new
/// entry where there is none (an empty rule after the rules for a number, an element named
/// by the text otherwise).
fn set_disabled(visit: &mut Visit, selected: &[String], disabled: bool) {
    let mut rules = outbound_rules(visit.doc);
    let mut named: Vec<(String, Value)> = Vec::new();
    let mut added: Vec<(i64, usize)> = Vec::new();
    for key in selected {
        let entry = match list_key(key, rules.len()) {
            Some(at) => &mut rules[at],
            None => match key
                .parse::<i64>()
                .ok()
                .filter(|number| number.to_string() == *key)
            {
                Some(number) => {
                    let at = match added.iter().find(|(known, _)| *known == number) {
                        Some((_, at)) => *at,
                        None => {
                            rules.push(Value::Object(Map::new()));
                            added.push((number, rules.len() - 1));
                            rules.len() - 1
                        }
                    };
                    &mut rules[at]
                }
                None => {
                    if !named.iter().any(|(name, _)| name == key) {
                        named.push((key.clone(), Value::Object(Map::new())));
                    }
                    &mut named
                        .iter_mut()
                        .find(|(name, _)| name == key)
                        .map(|(_, value)| value)
                        .expect("added above")
                }
            },
        };
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        if let Value::Object(fields) = entry {
            fields.insert("disabled".into(), json!(disabled));
        }
    }
    with_outbound(visit.doc, |outbound| {
        outbound.insert("rule".into(), Value::Array(rules));
        for (name, value) in named {
            outbound.insert(name, value);
        }
    });
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let mut rules = outbound_rules(visit.doc);
    let act = text(post, "act");
    let id = list_key(&text(post, "id"), rules.len());
    let selected = list(post, "rule");
    let tmp = visit.state.system.php_tmp_dir().to_path_buf();
    if post.get("apply").is_some_and(|value| !value.is_null()) {
        clear_subsystem_dirty(&tmp, "natconf");
        clear_subsystem_dirty(&tmp, "filter");
        return Saved::Page {
            answer: json!({ "result": "saved" }),
            write: Some(Write::Default),
            steps: vec![Step::configd("filter reload", &[])],
        };
    }
    if text(post, "save") == "Save" {
        let posted = post.get("mode").cloned().unwrap_or(Value::Null);
        with_outbound(visit.doc, |outbound| {
            outbound.insert("mode".into(), posted);
        });
        return saved_dirty(visit, "/firewall_nat_out.php", "natconf");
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
        "toggle_enable" | "toggle_disable" if !selected.is_empty() => {
            set_disabled(visit, &selected, act == "toggle_disable");
            return saved_dirty(visit, "/firewall_nat_out.php", "filter");
        }
        "move" if !selected.is_empty() => {
            let target = id.unwrap_or(rules.len()).to_string();
            rules = move_config_list_items(&rules, &target, Some(&selected))
                .into_iter()
                .flatten()
                .collect();
        }
        "toggle" if id.is_some() => {
            if let Value::Object(entries) = &mut rules[id.unwrap_or_default()] {
                if entries
                    .get("disabled")
                    .is_some_and(|value| !value.is_null())
                {
                    entries.shift_remove("disabled");
                } else {
                    entries.insert("disabled".into(), json!(true));
                }
            }
            put_outbound_rules(visit.doc, rules);
            if let Saved::Page { answer, steps, .. } =
                saved_dirty(visit, "/firewall_nat_out.php", "natconf")
            {
                return Saved::Page {
                    answer,
                    write: Some(Write::Described(
                        "Firewall: NAT: Outbound, toggle NAT rule".into(),
                    )),
                    steps,
                };
            }
            return unchanged();
        }
        _ => return unchanged(),
    }
    put_outbound_rules(visit.doc, rules);
    saved_dirty(visit, "/firewall_nat_out.php", "natconf")
}
