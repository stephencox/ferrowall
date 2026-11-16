//! Firewall: Settings. On 26.7 `/ui/firewall/settings` does not exist; the
//! same settings live on two legacy pages, ported here as JSON:
//!
//! - `/system_advanced_firewall.php` (Advanced):
//!   `GET /api/firewall/advanced/get`, `POST /api/firewall/advanced/set {advanced: {...}}`.
//!   A save runs `cron restart`, `service restart sysctl` and `filter reload`
//!   (`system_cron_configure()`, `system_sysctl_configure()`, `filter_configure()`).
//! - `/firewall_scrub.php` + `firewall_scrub_edit.php` (Normalization):
//!   `GET /api/firewall/scrub/get`, `POST set_general`, `GET get_rule[/<id>][?dup=<id>]`,
//!   `POST add_rule`, `set_rule/<id>`, `del_rule/<ids>`, `toggle_rule/<id>`,
//!   `move_rule/<id> {rules: [...]}`, `apply`. Edits mark the `filter` subsystem
//!   dirty (`/tmp/filter.dirty`, the same marker PHP uses) until `apply` runs `filter reload`.

use std::path::PathBuf;

use axum::response::Response;
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::mvc::{self, ok};
use crate::areas::Request;
use crate::App;

const WELL_KNOWN: &str = include_str!("wellknown.json");

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "firewall" {
        return None;
    }
    match request.controller {
        "advanced" => advanced(app, request).await,
        "scrub" => scrub(app, request).await,
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// config helpers (PHP array semantics on config.xml)

fn node<'a>(doc: &'a Document, path: &[&str]) -> Option<&'a Element> {
    path.iter().try_fold(&doc.root, |node, step| node.child(step))
}

fn value(doc: &Document, path: &[&str]) -> Option<String> {
    node(doc, path).map(Element::text)
}

/// PHP `empty()` on a config value: missing, "" and "0" are empty.
fn php_empty(value: Option<&str>) -> bool {
    matches!(value, None | Some("") | Some("0"))
}

fn element_mut<'a>(doc: &'a mut Document, path: &[&str]) -> &'a mut Element {
    path.iter().fold(&mut doc.root, |node, step| node.child_mut(step))
}

fn set_value(doc: &mut Document, path: &[&str], text: &str) {
    element_mut(doc, path).set_text(text);
}

fn unset(doc: &mut Document, path: &[&str]) {
    let (leaf, parent) = path.split_last().expect("path");
    let mut node = Some(&mut doc.root);
    for step in parent {
        node = node.and_then(|n| n.child_where_mut(step, |_| true));
    }
    if let Some(parent) = node {
        parent.retain_elements(|e| e.name != *leaf);
    }
}

/// A posted form value as PHP sees `$_POST[...]` (booleans as "1"/"").
fn posted(map: &Map<String, Value>, key: &str) -> Option<String> {
    match map.get(key)? {
        Value::Null => None,
        Value::Bool(true) => Some("1".into()),
        Value::Bool(false) => Some(String::new()),
        Value::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

fn is_numericint(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

// ---------------------------------------------------------------------------
// Advanced (system_advanced_firewall.php)

fn advanced_get(doc: &Document) -> Value {
    let isset = |path: &[&str]| node(doc, path).is_some();
    let not_empty = |path: &[&str]| !php_empty(value(doc, path).as_deref());
    let or_null = |path: &[&str]| value(doc, path).map(Value::String).unwrap_or(Value::Null);
    let non_empty_or_null = |path: &[&str]| value(doc, path).filter(|v| !php_empty(Some(v))).map(Value::String).unwrap_or(Value::Null);
    json!({
        "disablefilter": not_empty(&["system", "disablefilter"]),
        "optimization": value(doc, &["system", "optimization"]).unwrap_or_else(|| "normal".into()),
        "state-policy": isset(&["system", "state-policy"]),
        "maximumstates": or_null(&["system", "maximumstates"]),
        "maximumfrags": or_null(&["system", "maximumfrags"]),
        "adaptivestart": or_null(&["system", "adaptivestart"]),
        "adaptiveend": or_null(&["system", "adaptiveend"]),
        "noantilockout": isset(&["system", "webgui", "noantilockout"]),
        "aliasesresolveinterval": or_null(&["system", "aliasesresolveinterval"]),
        "checkaliasesurlcert": isset(&["system", "checkaliasesurlcert"]),
        "maximumtableentries": non_empty_or_null(&["system", "maximumtableentries"]),
        "disablereplyto": isset(&["system", "disablereplyto"]),
        "bogonsinterval": non_empty_or_null(&["system", "bogons", "interval"]),
        "schedule_states": isset(&["system", "schedule_states"]),
        "skip_rules_gw_down": isset(&["system", "skip_rules_gw_down"]),
        "lb_use_sticky": isset(&["system", "lb_use_sticky"]),
        "pf_share_forward": isset(&["system", "pf_share_forward"]),
        "pf_disable_force_gw": isset(&["system", "pf_disable_force_gw"]),
        "srctrack": non_empty_or_null(&["system", "srctrack"]),
        "natreflection": php_empty(value(doc, &["system", "disablenatreflection"]).as_deref()),
        "enablebinatreflection": not_empty(&["system", "enablebinatreflection"]),
        "enablenatreflectionhelper": or_null(&["system", "enablenatreflectionhelper"]),
        "bypassstaticroutes": isset(&["filter", "bypassstaticroutes"]),
        "syncookies": or_null(&["system", "syncookies"]),
        "syncookies_adaptstart": or_null(&["system", "syncookies_adaptstart"]),
        "syncookies_adaptend": or_null(&["system", "syncookies_adaptend"]),
        "keepcounters": not_empty(&["system", "keepcounters"]),
        "pfdebug": value(doc, &["system", "pfdebug"]).filter(|v| !php_empty(Some(v))).unwrap_or_else(|| "urgent".into()),
        "no_ipv6_rfc4890_req": isset(&["system", "no_ipv6_rfc4890_req"]),
        "no_port0_block": isset(&["system", "no_port0_block"]),
        "no_sshlockout": isset(&["system", "no_sshlockout"]),
        "no_virusprot": isset(&["system", "no_virusprot"]),
        "logdefaultblock": php_empty(value(doc, &["syslog", "nologdefaultblock"]).as_deref()),
        "logdefaultpass": php_empty(value(doc, &["syslog", "nologdefaultpass"]).as_deref()),
        "logoutboundnat": not_empty(&["syslog", "logoutboundnat"]),
        "logbogons": php_empty(value(doc, &["syslog", "nologbogons"]).as_deref()),
        "logprivatenets": php_empty(value(doc, &["syslog", "nologprivatenets"]).as_deref()),
    })
}

/// The POST branch of system_advanced_firewall.php: errors, or the config written.
pub fn advanced_apply(doc: &mut Document, form: &Map<String, Value>) -> Result<(), Vec<String>> {
    let get = |key: &str| posted(form, key);
    let empty = |key: &str| php_empty(get(key).as_deref());
    let mut errors = Vec::new();
    if empty("adaptivestart") != empty("adaptiveend") {
        errors.push("The Firewall Adaptive values must be set together.".to_string());
    }
    for (key, message) in [
        ("adaptivestart", "The Firewall Adaptive Start value must be an integer."),
        ("adaptiveend", "The Firewall Adaptive End value must be an integer."),
        ("maximumstates", "The Firewall Maximum States value must be an integer."),
        ("maximumfrags", "The Firewall Maximum Frags value must be an integer."),
        ("aliasesresolveinterval", "The Aliases Hostname Resolve Interval value must be an integer."),
        ("maximumtableentries", "The Firewall Maximum Table Entries value must be an integer."),
    ] {
        if !empty(key) && !is_numericint(&get(key).unwrap_or_default()) {
            errors.push(message.to_string());
        }
    }
    if !empty("syncookies") {
        let kind = get("syncookies").unwrap_or_default();
        if kind != "always" && kind != "adaptive" {
            errors.push(format!("Unknown syncookie type {kind}."));
        }
        if kind == "adaptive" && (empty("syncookies_adaptstart") || empty("syncookies_adaptend")) {
            errors.push("Syncookie Adaptive values must be set together.".into());
        }
        if !empty("syncookies_adaptstart") && !is_numericint(&get("syncookies_adaptstart").unwrap_or_default()) {
            errors.push("Syncookie Adaptive Start value must be an integer.".into());
        }
        if !empty("syncookies_adaptend") && !is_numericint(&get("syncookies_adaptend").unwrap_or_default()) {
            errors.push("Syncookie Adaptive End value must be an integer.".into());
        }
        if !empty("syncookies_adaptend") && !empty("syncookies_adaptstart") {
            let start: f64 = get("syncookies_adaptstart").unwrap_or_default().parse().unwrap_or(0.0);
            let end: f64 = get("syncookies_adaptend").unwrap_or_default().parse().unwrap_or(0.0);
            if start < end {
                errors.push("Syncookie Adaptive Start must be a higher value than End.".into());
            }
        }
    }
    if !empty("pfdebug") {
        let level = get("pfdebug").unwrap_or_default();
        if !["none", "urgent", "misc", "loud"].contains(&level.as_str()) {
            errors.push(format!("Unknown debug type {level}."));
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    // flag or unset
    let flags: [(&str, &[&str], &str); 13] = [
        ("pf_share_forward", &["system", "pf_share_forward"], "1"),
        ("pf_disable_force_gw", &["system", "pf_disable_force_gw"], "1"),
        ("lb_use_sticky", &["system", "lb_use_sticky"], "1"),
        ("noantilockout", &["system", "webgui", "noantilockout"], "1"),
        ("no_ipv6_rfc4890_req", &["system", "no_ipv6_rfc4890_req"], "1"),
        ("no_port0_block", &["system", "no_port0_block"], "1"),
        ("no_sshlockout", &["system", "no_sshlockout"], "1"),
        ("no_virusprot", &["system", "no_virusprot"], "1"),
        ("disablefilter", &["system", "disablefilter"], "enabled"),
        ("checkaliasesurlcert", &["system", "checkaliasesurlcert"], "1"),
        ("enablebinatreflection", &["system", "enablebinatreflection"], "yes"),
        ("enablenatreflectionhelper", &["system", "enablenatreflectionhelper"], "yes"),
        ("schedule_states", &["system", "schedule_states"], "1"),
    ];
    for (key, path, text) in flags {
        if !empty(key) {
            set_value(doc, path, text);
        } else {
            unset(doc, path);
        }
    }
    // value or unset
    for (key, path) in [
        ("srctrack", &["system", "srctrack"][..]),
        ("adaptiveend", &["system", "adaptiveend"][..]),
        ("adaptivestart", &["system", "adaptivestart"][..]),
        ("disablereplyto", &["system", "disablereplyto"][..]),
        ("bypassstaticroutes", &["filter", "bypassstaticroutes"][..]),
    ] {
        if !empty(key) {
            set_value(doc, path, &get(key).unwrap_or_default());
        } else {
            unset(doc, path);
        }
    }
    if !empty("skip_rules_gw_down") {
        set_value(doc, &["system", "skip_rules_gw_down"], "1");
    } else {
        unset(doc, &["system", "skip_rules_gw_down"]);
    }
    // setting is inverted on the page
    if empty("natreflection") {
        set_value(doc, &["system", "disablenatreflection"], "yes");
    } else {
        unset(doc, &["system", "disablenatreflection"]);
    }
    if !empty("state-policy") {
        set_value(doc, &["system", "state-policy"], "1");
    } else if !php_empty(value(doc, &["system", "state-policy"]).as_deref()) {
        unset(doc, &["system", "state-policy"]);
    }
    for key in ["optimization", "maximumstates", "maximumfrags", "aliasesresolveinterval", "maximumtableentries"] {
        set_value(doc, &["system", key], &get(key).unwrap_or_default());
    }
    let bogons = get("bogonsinterval").unwrap_or_default();
    if Some(bogons.clone()) != value(doc, &["system", "bogons", "interval"]) {
        set_value(doc, &["system", "bogons", "interval"], &bogons);
    }
    if !empty("syncookies") {
        for key in ["syncookies", "syncookies_adaptstart", "syncookies_adaptend"] {
            set_value(doc, &["system", key], &get(key).unwrap_or_default());
        }
    } else {
        for key in ["syncookies", "syncookies_adaptstart", "syncookies_adaptend"] {
            unset(doc, &["system", key]);
        }
    }
    set_value(doc, &["system", "keepcounters"], if empty("keepcounters") { "" } else { "1" });
    set_value(doc, &["system", "pfdebug"], &get("pfdebug").filter(|v| !v.is_empty()).unwrap_or_default());
    let flag = |on: bool| if on { "1" } else { "" };
    set_value(doc, &["syslog", "nologdefaultblock"], flag(empty("logdefaultblock")));
    set_value(doc, &["syslog", "nologdefaultpass"], flag(empty("logdefaultpass")));
    set_value(doc, &["syslog", "nologbogons"], flag(empty("logbogons")));
    set_value(doc, &["syslog", "nologprivatenets"], flag(empty("logprivatenets")));
    set_value(doc, &["syslog", "logoutboundnat"], flag(!empty("logoutboundnat")));
    Ok(())
}

async fn physmem_mb(app: &App) -> Option<i64> {
    let data = mvc::configd_json(app, "system sysctl values hw.physmem").await?;
    let raw = data.get("hw.physmem")?;
    let bytes: f64 = raw.as_str().map(str::to_string).unwrap_or_else(|| raw.to_string()).trim().parse().ok()?;
    Some((bytes / 1_048_576.0) as i64)
}

async fn advanced(app: &App, request: &Request<'_>) -> Option<Response> {
    match request.action {
        "get" => {
            let doc = mvc::load_doc(app).ok()?;
            let mb = physmem_mb(app).await;
            // filter_default_state_size(), filter_default_table_entries()
            let defaults = json!({
                "maximumstates": mb.map(|mb| mb * 100),
                "maximumtableentries": mb.map(|mb| (mb * 1500).clamp(1_000_000, 10_000_000)),
                "antilockout_interface": antilockout_interface(&doc),
            });
            ok(json!({"advanced": advanced_get(&doc), "defaults": defaults}))
        }
        "set" => {
            if request.is_get {
                return ok(json!({"result": "failed"}));
            }
            let form = request.body.and_then(|b| b.get("advanced")).and_then(Value::as_object).cloned().unwrap_or_default();
            let result = {
                let _guard = app.inner.gate.lock().expect("lock");
                let Ok(mut doc) = mvc::load_doc(app) else {
                    return ok(json!({"result": "failed", "errors": ["config.xml could not be read"]}));
                };
                match advanced_apply(&mut doc, &form) {
                    Ok(()) => match mvc::store_doc(app, &doc) {
                        Ok(()) => json!({"result": "saved", "message": "The changes have been applied successfully."}),
                        Err(message) => json!({"result": "failed", "errors": [message]}),
                    },
                    Err(errors) => json!({"result": "failed", "errors": errors}),
                }
            };
            if result["result"] == "saved" {
                mvc::configd(app, "cron restart").await;
                mvc::configd(app, "service restart sysctl").await;
                mvc::configd(app, "filter reload").await;
            }
            ok(result)
        }
        _ => None,
    }
}

/// The anti-lockout help names WAN when it is the only interface, else LAN.
fn antilockout_interface(doc: &Document) -> &'static str {
    let interfaces = mvc::interfaces(doc);
    let wan_only = interfaces.len() == 1 && interfaces[0].0 == "wan" && interfaces[0].1.child("if").is_some_and(|i| !i.text().is_empty());
    if wan_only {
        "WAN"
    } else {
        "LAN"
    }
}

// ---------------------------------------------------------------------------
// Normalization (firewall_scrub.php, firewall_scrub_edit.php)

const SCRUB_FIELDS: [&str; 19] = [
    "interface", "proto", "srcnot", "src", "srcmask", "dstnot", "dst", "dstmask", "dstport", "no-df", "random-id", "max-mss",
    "min-ttl", "set-tos", "descr", "disabled", "direction", "srcport", "noscrub",
];

fn dirty_marker() -> PathBuf {
    std::env::temp_dir().join("filter.dirty")
}

fn mark_dirty() {
    let _ = std::fs::write(dirty_marker(), "");
}

fn scrub_rules(doc: &Document) -> Vec<Element> {
    node(doc, &["filter", "scrub"]).map(|s| s.children_named("rule").cloned().collect()).unwrap_or_default()
}

fn write_scrub_rules(doc: &mut Document, rules: Vec<Element>) {
    let section = element_mut(doc, &["filter", "scrub"]);
    section.retain_elements(|e| e.name != "rule");
    for rule in rules {
        *section.append_element("rule") = rule;
    }
}

fn el_text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// `get_specialnets()`-style label for a scrub source/destination.
fn net_label(doc: &Document, aliases: &[(String, String)], value: &str) -> Value {
    if let Some((_, description)) = aliases.iter().find(|(name, _)| name == value) {
        return json!({"value": value, "alias": true, "description": description});
    }
    let mut label = match value {
        "any" => Some("any".to_string()),
        "(self)" => Some("This Firewall".to_string()),
        _ => None,
    };
    for (key, iface) in mvc::interfaces(doc) {
        let descr = mvc::if_descr(&key, &iface);
        if value == key {
            label = Some(format!("{descr} net"));
        } else if value == format!("{key}ip") {
            label = Some(format!("{descr} address"));
        }
    }
    json!({"value": value, "alias": false, "label": label.unwrap_or_else(|| value.to_string())})
}

fn alias_list(doc: &Document) -> Vec<(String, String, String)> {
    mvc::all_aliases(&mvc::models_dir(), doc)
        .into_iter()
        .map(|(_, f)| (f.get("name").cloned().unwrap_or_default(), f.get("type").cloned().unwrap_or_default(), f.get("description").cloned().unwrap_or_default()))
        .filter(|(name, _, _)| !name.is_empty())
        .collect()
}

fn scrub_get(doc: &Document) -> Value {
    let aliases: Vec<(String, String)> = alias_list(doc).into_iter().filter(|(_, kind, _)| kind != "port").map(|(n, _, d)| (n, d)).collect();
    let interfaces = mvc::interfaces(doc);
    let rules: Vec<Value> = scrub_rules(doc)
        .iter()
        .enumerate()
        .map(|(id, rule)| {
            let names: Vec<String> = el_text(rule, "interface")
                .split(',')
                .filter_map(|name| interfaces.iter().find(|(key, _)| key == name).map(|(key, iface)| mvc::if_descr(key, iface)))
                .collect();
            json!({
                "id": id.to_string(),
                "disabled": !php_empty(Some(&el_text(rule, "disabled"))),
                "interface": el_text(rule, "interface"),
                "interfaces": names.join(", "),
                "srcnot": !php_empty(Some(&el_text(rule, "srcnot"))),
                "src": net_label(doc, &aliases, &el_text(rule, "src")),
                "dstnot": !php_empty(Some(&el_text(rule, "dstnot"))),
                "dst": net_label(doc, &aliases, &el_text(rule, "dst")),
                "descr": el_text(rule, "descr"),
            })
        })
        .collect();
    json!({
        "general": {
            "scrubnodf": !php_empty(value(doc, &["system", "scrubnodf"]).as_deref()),
            "scrubrnid": !php_empty(value(doc, &["system", "scrubrnid"]).as_deref()),
            "scrub_interface_disable": !php_empty(value(doc, &["system", "scrub_interface_disable"]).as_deref()),
        },
        "rules": rules,
        "dirty": dirty_marker().exists(),
    })
}

fn protocols() -> Vec<String> {
    let mut list: Vec<String> = ["any", "TCP", "UDP", "TCP/UDP", "ICMP", "ESP", "AH", "GRE", "IGMP", "PIM", "OSPF"].iter().map(|s| s.to_string()).collect();
    let skip = ["IPV6-ROUTE", "IPV6-FRAG", "IPV6-OPTS", "IPV6-NONXT", "MOBILITY-HEADER"];
    if let Ok(text) = std::fs::read_to_string("/etc/protocols") {
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 && parts[1].parse::<i64>().unwrap_or(0) > 0 {
                let name = parts[0].trim().to_uppercase();
                if !skip.contains(&name.as_str()) && !list.contains(&name) {
                    list.push(name);
                }
            }
        }
    }
    list
}

fn tos_values() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![("".into(), "Do not change".into())];
    for key in ["lowdelay", "critical", "inetcontrol", "netcontrol", "throughput", "reliability"] {
        out.push((key.into(), key.into()));
    }
    out.push(("ef".into(), "EF".into()));
    for val in [11, 12, 13, 21, 22, 23, 31, 32, 33, 41, 42, 43] {
        out.push((format!("af{val}"), format!("AF{val}")));
    }
    for val in 0..8 {
        out.push((format!("cs{val}"), format!("CS{val}")));
    }
    for val in 0..256 {
        out.push((format!("0x{val:x}"), format!("0x{val:02X}")));
    }
    out
}

/// The edit page: the record (or defaults) plus every option list it renders.
fn scrub_rule_get(doc: &Document, id: Option<&str>, dup: Option<&str>) -> Value {
    let rules = scrub_rules(doc);
    let index = |v: &str| v.parse::<usize>().ok().filter(|i| *i < rules.len());
    let (own, source, after) = match (dup.and_then(index), id.and_then(index)) {
        (Some(dup), _) => (None, Some(dup), Some(dup)),
        (None, Some(id)) => (Some(id), Some(id), None),
        _ => (None, None, None),
    };
    let mut record = Map::new();
    for field in SCRUB_FIELDS {
        let current = source.and_then(|i| rules[i].child(field).map(Element::text));
        record.insert(field.into(), current.map(Value::String).unwrap_or(Value::Null));
    }
    if source.is_none() {
        record.insert("src".into(), json!("any"));
        record.insert("dst".into(), json!("any"));
        record.insert("direction".into(), json!("in"));
    }
    let enabled_ifs: Vec<Value> = mvc::interfaces(doc)
        .into_iter()
        .filter(|(_, iface)| !php_empty(iface.child("enable").map(Element::text).as_deref()))
        .map(|(key, iface)| json!([key.clone(), mvc::if_descr(&key, &iface)]))
        .collect();
    let aliases = alias_list(doc);
    let ports: Vec<Value> = serde_json::from_str::<Value>(WELL_KNOWN).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
    let created = source.and_then(|i| rules[i].child("created")).map(|c| json!({"time": el_text(c, "time"), "username": el_text(c, "username"), "description": el_text(c, "description")}));
    let updated = source.and_then(|i| rules[i].child("updated")).map(|c| json!({"time": el_text(c, "time"), "username": el_text(c, "username"), "description": el_text(c, "description")}));
    json!({
        "id": own.map(|i| i.to_string()),
        "after": after.map(|i| i.to_string()),
        "rule": record,
        "created": created,
        "updated": updated,
        "options": {
            "interfaces": enabled_ifs,
            "protocols": protocols().into_iter().map(|p| json!([p.to_lowercase(), p])).collect::<Vec<_>>(),
            "network_aliases": aliases.iter().filter(|(_, kind, _)| kind != "port" && kind != "internal").map(|(n, _, _)| n.clone()).collect::<Vec<_>>(),
            "port_aliases": aliases.iter().filter(|(_, kind, _)| kind == "port").map(|(n, _, _)| n.clone()).collect::<Vec<_>>(),
            "networks": [["any", "any"]],
            "wellknown": ports,
            "tos": tos_values().into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        }
    })
}

fn is_ipv4(text: &str) -> bool {
    text.parse::<std::net::Ipv4Addr>().is_ok()
}

fn is_ipv6(text: &str) -> bool {
    text.parse::<std::net::Ipv6Addr>().is_ok()
}

fn is_port(text: &str) -> bool {
    text.parse::<u32>().is_ok_and(|p| (1..=65535).contains(&p))
}

fn port_ok(doc: &Document, text: &str) -> bool {
    if text == "any" || is_port(text) {
        return true;
    }
    if let Some((a, b)) = text.split_once(':') {
        if is_port(a) && is_port(b) {
            return true;
        }
    }
    let wellknown = serde_json::from_str::<Value>(WELL_KNOWN).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
    if wellknown.iter().any(|pair| pair.get(0).and_then(Value::as_str) == Some(text)) {
        return true;
    }
    alias_list(doc).iter().any(|(name, kind, _)| name == text && kind == "port")
}

/// The edit page's POST: errors, or the new `<rule>` element.
pub fn scrub_validate(doc: &Document, form: &Map<String, Value>, now: f64) -> Result<Element, Vec<String>> {
    let get = |key: &str| -> String {
        match form.get(key) {
            Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(","),
            _ => posted(form, key).map(|v| v.trim().to_string()).unwrap_or_default(),
        }
    };
    let mut errors = Vec::new();
    for key in ["dstport", "srcport"] {
        let port = get(key);
        if !port.is_empty() && port != "any" && !port_ok(doc, &port) {
            errors.push(format!("{port} doesn't appear to be a valid port number, alias or range"));
        }
    }
    let (src, dst) = (get("src"), get("dst"));
    if is_ipv4(&src) && is_ipv6(&dst) {
        errors.push("You can not use IPv6 addresses in IPv4 rules.".into());
    }
    if is_ipv6(&src) && is_ipv4(&dst) {
        errors.push("You can not use IPv4 addresses in IPv6 rules.".into());
    }
    if is_ipv4(&src) && get("srcmask").parse::<i64>().unwrap_or(0) > 32 {
        errors.push("Invalid subnet mask on IPv4 source".into());
    }
    if is_ipv4(&dst) && get("dstmask").parse::<i64>().unwrap_or(0) > 32 {
        errors.push("Invalid subnet mask on IPv4 destination".into());
    }
    if get("interface").is_empty() {
        errors.push("No interface(s) selected.".into());
    }
    let numeric = |text: &str| text.chars().filter(|c| c.is_ascii_digit() || *c == '-' || *c == '+').collect::<String>() == text;
    let mss = get("max-mss");
    if !php_empty(Some(&mss)) && !numeric(&mss) {
        errors.push("Please specify a valid number for max mss.".into());
    }
    let ttl = get("min-ttl");
    if !php_empty(Some(&ttl)) && (!numeric(&ttl) || !ttl.parse::<i64>().is_ok_and(|t| (0..=255).contains(&t))) {
        errors.push("Please specify a valid number for min ttl (0-255).".into());
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut rule = Element::new("rule");
    for key in SCRUB_FIELDS {
        let text = get(key);
        if key != "noscrub" && !php_empty(Some(&text)) {
            rule.append_element(key).set_text(text.trim());
        }
    }
    rule.child_mut("noscrub").set_text(if php_empty(Some(&get("noscrub"))) { "" } else { "1" });
    *rule.append_element("updated") = revision("updated", now);
    Ok(rule)
}

fn now_seconds() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn revision(name: &str, now: f64) -> Element {
    let mut element = Element::new(name);
    element.append_element("username").set_text(&crate::revision_username());
    element.append_element("time").set_text(&format!("{now:.4}"));
    element.append_element("description").set_text("/firewall_scrub_edit.php made changes");
    element
}

/// `legacy_move_config_list_items($items, $target, $selected)`: the selected
/// items go, in their order, right before `target` (or the end).
pub fn move_items<T: Clone>(items: &[T], target: usize, selected: &[usize]) -> Vec<T> {
    let mut out = Vec::new();
    let moved: Vec<T> = (0..items.len()).filter(|i| selected.contains(i)).map(|i| items[i].clone()).collect();
    for (index, item) in items.iter().enumerate() {
        if index == target {
            out.extend(moved.iter().cloned());
        }
        if !selected.contains(&index) {
            out.push(item.clone());
        }
    }
    if target >= items.len() {
        out.extend(moved);
    }
    out
}

fn ids(value: Option<&Value>) -> Vec<usize> {
    match value {
        Some(Value::Array(items)) => items.iter().filter_map(|v| v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string()))).filter_map(|v| v.parse().ok()).collect(),
        Some(Value::String(text)) => text.split(',').filter_map(|v| v.parse().ok()).collect(),
        _ => Vec::new(),
    }
}

/// Load, change and store config.xml; `change` returns the API answer.
fn edit(app: &App, change: impl FnOnce(&mut Document) -> Result<Value, Value>) -> Value {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut doc) = mvc::load_doc(app) else {
        return json!({"result": "failed"});
    };
    match change(&mut doc) {
        Ok(answer) => match mvc::store_doc(app, &doc) {
            Ok(()) => {
                mark_dirty();
                answer
            }
            Err(message) => json!({"result": "failed", "errors": [message]}),
        },
        Err(answer) => answer,
    }
}

async fn scrub(app: &App, request: &Request<'_>) -> Option<Response> {
    let post = !request.is_get;
    let query = mvc::query_and_body(request.uri, None);
    let body = request.body.cloned().unwrap_or_else(|| json!({}));
    let result = match request.action {
        "get" => scrub_get(&mvc::load_doc(app).ok()?),
        "get_rule" => {
            let doc = mvc::load_doc(app).ok()?;
            scrub_rule_get(&doc, request.arg(0), query.get("dup").and_then(Value::as_str))
        }
        "set_general" if post => {
            let general = body.get("general").and_then(Value::as_object).cloned().unwrap_or_default();
            edit(app, |doc| {
                for key in ["scrubnodf", "scrubrnid", "scrub_interface_disable"] {
                    if !php_empty(posted(&general, key).as_deref()) {
                        set_value(doc, &["system", key], "enabled");
                    } else {
                        unset(doc, &["system", key]);
                    }
                }
                Ok(json!({"result": "saved"}))
            })
        }
        "add_rule" | "set_rule" if post => {
            let form = body.get("rule").and_then(Value::as_object).cloned().unwrap_or_default();
            let id = if request.action == "set_rule" { request.arg(0) } else { None };
            let after = body.get("after").and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string())));
            edit(app, |doc| {
                let mut rules = scrub_rules(doc);
                let now = now_seconds();
                let mut rule = scrub_validate(doc, &form, now).map_err(|errors| json!({"result": "failed", "errors": errors}))?;
                let id = id.and_then(|v| v.parse::<usize>().ok()).filter(|i| *i < rules.len());
                match id {
                    Some(index) => {
                        if let Some(created) = rules[index].child("created").cloned() {
                            *rule.append_element("created") = created;
                        }
                        rules[index] = rule;
                    }
                    None => {
                        *rule.append_element("created") = revision("created", now);
                        match after.and_then(|v| v.parse::<usize>().ok()).filter(|i| *i < rules.len()) {
                            Some(after) => rules.insert(after + 1, rule),
                            None => rules.push(rule),
                        }
                    }
                }
                write_scrub_rules(doc, rules);
                Ok(json!({"result": "saved"}))
            })
        }
        "del_rule" if post => {
            let selected = ids(request.arg(0).map(|v| Value::String(v.to_string())).as_ref().or(body.get("rules")));
            edit(app, |doc| {
                let rules = scrub_rules(doc);
                if !selected.iter().any(|i| *i < rules.len()) {
                    return Err(json!({"result": "failed"}));
                }
                let kept = rules.into_iter().enumerate().filter(|(i, _)| !selected.contains(i)).map(|(_, r)| r).collect();
                write_scrub_rules(doc, kept);
                Ok(json!({"result": "deleted"}))
            })
        }
        "toggle_rule" if post => {
            let index = request.arg(0).and_then(|v| v.parse::<usize>().ok());
            edit(app, |doc| {
                let mut rules = scrub_rules(doc);
                let Some(rule) = index.and_then(|i| rules.get_mut(i)) else {
                    return Err(json!({"result": "failed"}));
                };
                let disabled = rule.child("disabled").is_some();
                if disabled {
                    rule.retain_elements(|e| e.name != "disabled");
                } else {
                    rule.child_mut("disabled").set_text("1");
                }
                write_scrub_rules(doc, rules);
                Ok(json!({"result": if disabled { "Enabled" } else { "Disabled" }}))
            })
        }
        "move_rule" if post => {
            let selected = ids(body.get("rules"));
            edit(app, |doc| {
                let rules = scrub_rules(doc);
                if selected.is_empty() {
                    return Err(json!({"result": "failed"}));
                }
                let target = request.arg(0).and_then(|v| v.parse::<usize>().ok()).filter(|i| *i < rules.len()).unwrap_or(rules.len());
                write_scrub_rules(doc, move_items(&rules, target, &selected));
                Ok(json!({"result": "saved"}))
            })
        }
        "apply" if post => {
            mvc::configd(app, "filter reload").await;
            let _ = std::fs::remove_file(dirty_marker());
            json!({"status": "ok", "message": "The settings have been applied and the rules are now reloading in the background."})
        }
        "set_general" | "add_rule" | "set_rule" | "del_rule" | "toggle_rule" | "move_rule" | "apply" => json!({"result": "failed"}),
        _ => return None,
    };
    ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::firewall::mvc::tests::test_app;
    use crate::tests::send;

    #[tokio::test]
    async fn advanced_reads_defaults_and_validates_like_php() {
        let (app, dir) = test_app();
        let got = send(&app, "GET", "/api/firewall/advanced/get", "").await;
        assert_eq!(got["advanced"]["optimization"], "normal", "{got}");
        assert_eq!(got["advanced"]["pfdebug"], "urgent");
        assert_eq!(got["advanced"]["natreflection"], true);
        assert_eq!(got["advanced"]["logdefaultblock"], true);
        assert_eq!(got["advanced"]["maximumstates"], Value::Null);
        let bad = send(&app, "POST", "/api/firewall/advanced/set", r#"{"advanced":{"adaptivestart":"10","maximumstates":"x","syncookies":"adaptive","pfdebug":"loud"}}"#).await;
        assert_eq!(bad["result"], "failed");
        assert_eq!(bad["errors"][0], "The Firewall Adaptive values must be set together.", "{bad}");
        assert_eq!(bad["errors"][1], "The Firewall Maximum States value must be an integer.");
        assert_eq!(bad["errors"][2], "Syncookie Adaptive values must be set together.");
        let mut form = got["advanced"].as_object().unwrap().clone();
        form.insert("maximumstates".into(), json!("200000"));
        form.insert("no_sshlockout".into(), json!(true));
        form.insert("logdefaultpass".into(), json!(true));
        form.insert("natreflection".into(), json!(false));
        let saved = send(&app, "POST", "/api/firewall/advanced/set", &json!({"advanced": form}).to_string()).await;
        assert_eq!(saved["result"], "saved", "{saved}");
        let config = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(config.contains("<maximumstates>200000</maximumstates>"), "{config}");
        assert!(config.contains("<no_sshlockout>1</no_sshlockout>"));
        assert!(config.contains("<disablenatreflection>yes</disablenatreflection>"));
        let again = send(&app, "GET", "/api/firewall/advanced/get", "").await;
        assert_eq!(again["advanced"]["no_sshlockout"], true);
        assert_eq!(again["advanced"]["logdefaultpass"], true);
        assert_eq!(again["advanced"]["natreflection"], false);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn move_puts_selected_before_target() {
        assert_eq!(move_items(&["a", "b", "c", "d"], 1, &[3]), vec!["a", "d", "b", "c"]);
        assert_eq!(move_items(&["a", "b", "c", "d"], 4, &[0, 2]), vec!["b", "d", "a", "c"]);
    }

    #[tokio::test]
    async fn scrub_rules_add_toggle_move_delete() {
        let (app, dir) = test_app();
        let bad = send(&app, "POST", "/api/firewall/scrub/add_rule", r#"{"rule":{"src":"10.0.0.1","dst":"::1","min-ttl":"300"}}"#).await;
        assert_eq!(bad["errors"], json!(["You can not use IPv6 addresses in IPv4 rules.", "No interface(s) selected.", "Please specify a valid number for min ttl (0-255)."]), "{bad}");
        for name in ["agent-firewall-test-1", "agent-firewall-test-2"] {
            let body = json!({"rule": {"interface": ["lan"], "src": "any", "dst": "any", "direction": "in", "max-mss": "1400", "descr": name}});
            assert_eq!(send(&app, "POST", "/api/firewall/scrub/add_rule", &body.to_string()).await["result"], "saved");
        }
        let listed = send(&app, "GET", "/api/firewall/scrub/get", "").await;
        assert_eq!(listed["rules"][0]["interfaces"], "LAN", "{listed}");
        assert_eq!(listed["rules"][0]["src"]["label"], "any");
        assert_eq!(listed["dirty"], true);
        assert_eq!(send(&app, "POST", "/api/firewall/scrub/toggle_rule/0", "{}").await["result"], "Disabled");
        assert_eq!(send(&app, "POST", "/api/firewall/scrub/move_rule/0", r#"{"rules":["1"]}"#).await["result"], "saved");
        let moved = send(&app, "GET", "/api/firewall/scrub/get", "").await;
        assert_eq!(moved["rules"][0]["descr"], "agent-firewall-test-2", "{moved}");
        assert_eq!(moved["rules"][1]["disabled"], true);
        let edit = send(&app, "GET", "/api/firewall/scrub/get_rule/1", "").await;
        assert_eq!(edit["rule"]["max-mss"], "1400", "{edit}");
        assert_eq!(edit["options"]["interfaces"][0][0], "lan");
        assert_eq!(send(&app, "POST", "/api/firewall/scrub/del_rule/0,1", "{}").await["result"], "deleted");
        let general = send(&app, "POST", "/api/firewall/scrub/set_general", r#"{"general":{"scrubnodf":"1"}}"#).await;
        assert_eq!(general["result"], "saved");
        let config = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(config.contains("<scrubnodf>enabled</scrubnodf>"), "{config}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
