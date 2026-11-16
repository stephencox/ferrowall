//! `OPNsense\Unbound\Api`: SettingsController, ServiceController (status and
//! the service buttons; `reconfigure_general` stays in lib.rs), and
//! DiagnosticsController.

use serde_json::{json, Map, Value};

use super::ctl::{self, grid, GridDef};
use super::mvc::{Ctx, Session};
use super::{configdp, service, service_action};
use crate::areas::Request;
use crate::App;

pub const MODEL: &str = "OPNsense/Unbound/Unbound.xml";

const GRIDS: &[GridDef] = &[
    grid("host_alias", "alias", "aliases.alias"),
    grid("acl", "acl", "acls.acl"),
    GridDef { noun: "dnsbl", key: "blocklist", path: "dnsbl.blocklist", fields: Some(&["enabled", "list", "source_net", "description"]), sort: None },
];

fn alias_names(host: &opn_model::ArrayItem, aliases: &[opn_model::ArrayItem]) -> Vec<String> {
    let host_domain = super::mvc::item_leaf(host, "domain");
    aliases
        .iter()
        .filter(|alias| super::mvc::item_leaf(alias, "host") == host.uuid)
        .map(|alias| {
            let (name, domain) = (super::mvc::item_leaf(alias, "hostname"), super::mvc::item_leaf(alias, "domain"));
            let mut text = if name.is_empty() { String::new() } else { format!("{name}.") };
            text.push_str(if domain.is_empty() { &host_domain } else { &domain });
            text
        })
        .collect()
}

/// `AliasReflector::actionPostLoadingEvent`: each host's `aliases` lists its alias rows as FQDNs.
pub fn reflect_aliases(session: &mut Session) {
    let aliases = session.items("aliases.alias");
    let mut hosts = session.items("hosts.host");
    for host in hosts.iter_mut() {
        let value = alias_names(host, &aliases).join(",");
        super::mvc::set_item_leaf(host, "aliases", &value);
    }
    let _ = session.replace("hosts.host", hosts);
}

fn split_host_domain(text: &str) -> (String, String) {
    let text = text.trim().trim_end_matches('.');
    match text.split_once('.') {
        Some((host, domain)) => (host.to_string(), domain.to_string()),
        None => (text.to_string(), String::new()),
    }
}

/// `AliasReflector::setValue`: aliases removed from or added to the list delete or create alias rows.
pub fn apply_alias_reflector(session: &mut Session, host: &opn_model::ArrayItem, posted: Option<&str>) {
    let Some(posted) = posted else { return };
    let mut aliases = session.items("aliases.alias");
    let before = alias_names(host, &aliases);
    let wanted: Vec<String> = posted.split(',').map(str::trim).filter(|item| !item.is_empty()).map(String::from).collect();
    let host_domain = super::mvc::item_leaf(host, "domain");
    let current_domain = session
        .items("hosts.host")
        .into_iter()
        .find(|item| item.uuid == host.uuid)
        .map(|item| super::mvc::item_leaf(&item, "domain"))
        .unwrap_or(host_domain);
    for gone in before.iter().filter(|name| !wanted.contains(name)) {
        let (name, mut domain) = split_host_domain(gone);
        if domain == current_domain {
            domain.clear();
        }
        aliases.retain(|alias| {
            !(super::mvc::item_leaf(alias, "host") == host.uuid
                && super::mvc::item_leaf(alias, "hostname") == name
                && super::mvc::item_leaf(alias, "domain") == domain)
        });
    }
    for added in wanted.iter().filter(|name| !before.contains(name)) {
        let (name, mut domain) = split_host_domain(added);
        if domain == current_domain {
            domain.clear();
        }
        if let Some(mut item) = session.new_item("aliases.alias") {
            for (field, value) in [("enabled", "1"), ("host", host.uuid.as_str()), ("hostname", name.as_str()), ("domain", domain.as_str()), ("description", "")] {
                super::mvc::set_item_leaf(&mut item, field, value);
            }
            aliases.push(item);
        }
    }
    let _ = session.replace("aliases.alias", aliases);
}

pub async fn answer(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    match request.controller {
        "settings" => settings(app, request, action).await,
        "service" => match action {
            // reconfigure_general is ported in lib.rs (`unbound_reconfigure_general`).
            "reconfigure_general" => None,
            "dnsbl" => Some(dnsbl(app, request).await),
            _ => service_action(app, request, action).await,
        },
        "diagnostics" => diagnostics(app, request, action).await,
        _ => None,
    }
}

async fn settings(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    // `__call` maps every *Dot* action onto the *Forward* one with type "dot".
    if let Some((verb, kind)) = action
        .strip_suffix("_forward")
        .map(|verb| (verb, "forward"))
        .or_else(|| action.strip_suffix("_dot").map(|verb| (verb, "dot")))
    {
        let overlay = json!({"type": kind});
        return Some(match verb {
            "search" => {
                let keep = |row: &Map<String, Value>| row.get("type").and_then(Value::as_str) == Some(kind);
                ctl::search(app, MODEL, "dots.dot", None, Some(&keep), request).await
            }
            "get" => ctl::get_item(app, MODEL, "dot", "dots.dot", request.arg(0)).await,
            "add" => ctl::add(app, MODEL, "dot", "dots.dot", request, Some(&overlay)),
            "set" => ctl::set_item(app, MODEL, "dot", "dots.dot", request, Some(&overlay)),
            "del" => ctl::del(app, MODEL, "dots.dot", request),
            "toggle" => ctl::toggle(app, MODEL, "dots.dot", request),
            _ => return None,
        });
    }
    match action {
        "search_host_override" => Some(search_host_override(app, request).await),
        "get_host_override" => Some(ctl::get_item(app, MODEL, "host", "hosts.host", request.arg(0)).await),
        "add_host_override" => Some(ctl::add(app, MODEL, "host", "hosts.host", request, None)),
        "set_host_override" => Some(ctl::set_item(app, MODEL, "host", "hosts.host", request, None)),
        "toggle_host_override" => Some(ctl::toggle(app, MODEL, "hosts.host", request)),
        "del_host_override" => Some(del_host_override(app, request)),
        "search_host_alias" => {
            let host = ctl::params(request).get("host").and_then(Value::as_str).unwrap_or("").to_string();
            let keep = |row: &Map<String, Value>| row.get("host").and_then(Value::as_str) == Some(host.as_str());
            let filter: Option<super::mvc::Filter> = if host.is_empty() { None } else { Some(&keep) };
            Some(ctl::search(app, MODEL, "aliases.alias", None, filter, request).await)
        }
        "get_host_alias" => Some(get_host_alias(app, request).await),
        "get_nameservers" => Some(get_nameservers(app, request).await),
        "update_blocklist" => Some(update_blocklist(app, request).await),
        _ => ctl::standard(app, request, action, MODEL, Some("unbound"), GRIDS).await,
    }
}

/// Host overrides with their aliases as `_children`.
async fn search_host_override(app: &App, request: &Request<'_>) -> Value {
    let mut result = ctl::search(app, MODEL, "hosts.host", None, None, request).await;
    let Ok(session) = Session::open(app, MODEL) else { return result };
    let aliases = session.items("aliases.alias");
    let leaf = |item: &opn_model::ArrayItem, name: &str| {
        item.children
            .iter()
            .find_map(|(key, value)| match value {
                opn_model::NodeValue::Leaf(text) if key == name => Some(text.clone()),
                _ => None,
            })
            .unwrap_or_default()
    };
    if let Some(rows) = result.get_mut("rows").and_then(Value::as_array_mut) {
        for host in rows.iter_mut() {
            let Some(map) = host.as_object_mut() else { continue };
            let template = map.clone();
            map.insert("isAlias".into(), json!(false));
            let uuid = ctl::text(&template, "uuid");
            for alias in aliases.iter().filter(|alias| leaf(alias, "host") == uuid) {
                let mut child = template.clone();
                child.insert("uuid".into(), json!(alias.uuid));
                child.insert("isAlias".into(), json!(true));
                for key in ["enabled", "hostname", "domain", "description"] {
                    child.insert(key.into(), json!(leaf(alias, key)));
                }
                child.shift_remove("aliases");
                let children = map.entry("_children").or_insert_with(|| json!([]));
                if let Some(list) = children.as_array_mut() {
                    list.push(Value::Object(child));
                }
            }
        }
    }
    result
}

/// Deleting a host override deletes its aliases first.
fn del_host_override(app: &App, request: &Request<'_>) -> Value {
    if request.is_get {
        return json!({"result": "failed"});
    }
    let uuid = request.arg(0).unwrap_or("");
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut session) = Session::open(app, MODEL) else { return json!({"result": "failed"}) };
    let linked: Vec<String> = session
        .items("aliases.alias")
        .into_iter()
        .filter(|alias| alias.children.iter().any(|(key, value)| key == "host" && *value == opn_model::NodeValue::Leaf(uuid.to_string())))
        .map(|alias| alias.uuid)
        .collect();
    for alias in linked {
        session.del_base(app, "aliases.alias", &alias);
    }
    session.del_base(app, "hosts.host", uuid)
}

/// A new alias preselects the host passed as `?host=`.
async fn get_host_alias(app: &App, request: &Request<'_>) -> Value {
    let uuid = request.arg(0);
    let mut result = ctl::get_item(app, MODEL, "alias", "aliases.alias", uuid).await;
    let host = ctl::params(request).get("host").and_then(Value::as_str).unwrap_or("").to_string();
    if uuid.is_none_or(str::is_empty) && !host.is_empty() {
        if let Some(options) = result.pointer_mut("/alias/host").and_then(Value::as_object_mut) {
            for (key, option) in options.iter_mut() {
                option["selected"] = json!(i32::from(*key == host));
            }
        }
    }
    result
}

async fn get_nameservers(app: &App, request: &Request<'_>) -> Value {
    if request.is_get {
        let reply = service::run(app, "system list nameservers").await;
        if let Ok(value) = serde_json::from_str::<Value>(reply.trim()) {
            if !value.is_null() {
                return value;
            }
        }
    }
    json!({"message": "Unable to run configd action"})
}

async fn update_blocklist(app: &App, request: &Request<'_>) -> Value {
    let failed = json!({"status": "failed"});
    let Some(body) = request.body.and_then(Value::as_object).filter(|_| !request.is_get) else { return failed };
    if !(body.contains_key("domain") && body.contains_key("type") && body.contains_key("uuid")) {
        return failed;
    }
    let (domain, kind, uuid) = (ctl::text(body, "domain"), ctl::text(body, "type"), ctl::text(body, "uuid"));
    if kind != "allowlists" && kind != "blocklists" {
        return failed;
    }
    {
        let _guard = app.inner.gate.lock().expect("lock");
        let Ok(mut session) = Session::open(app, MODEL) else { return failed };
        let Some(item) = session.items("dnsbl.blocklist").into_iter().find(|item| item.uuid == uuid) else { return failed };
        let leaf = |name: &str| {
            item.children
                .iter()
                .find_map(|(key, value)| match value {
                    opn_model::NodeValue::Leaf(text) if key == name => Some(text.clone()),
                    _ => None,
                })
                .unwrap_or_default()
        };
        let value = domain.trim_end_matches('.').to_string();
        let existing: Vec<String> = leaf(&kind).split(',').map(String::from).collect();
        if existing.contains(&value) {
            return failed;
        }
        let remove = |csv: String| csv.split(',').filter(|part| *part != value).collect::<Vec<_>>().join(",");
        let mut patch = Map::new();
        let allow = leaf("allowlists");
        let block = leaf("blocklists");
        if kind == "allowlists" && block.split(',').any(|part| part == value) {
            patch.insert("blocklists".into(), json!(remove(block)));
        } else if kind == "blocklists" && allow.split(',').any(|part| part == value) {
            patch.insert("allowlists".into(), json!(remove(allow)));
        }
        let mut list: Vec<String> = existing.into_iter().filter(|part| !part.is_empty()).collect();
        list.push(value);
        patch.insert(kind.clone(), json!(list.join(",")));
        let body = json!({"blocklist": patch});
        let saved = session.set_base(app, "blocklist", "dnsbl.blocklist", &uuid, Some(&body), None);
        if saved["result"] != "saved" {
            return failed;
        }
    }
    let action = if kind == "allowlists" { "allow" } else { "block" };
    let status = service::run(app, &configdp("unbound dnsblquick", &[&uuid, &domain, action])).await.trim().to_string();
    if status != "OK" && status.contains("99") {
        return json!({
            "status": "failed",
            "errorTitle": "Blocklist error",
            "errorMessage": "The action was successfully applied, but could not be loaded into Unbound because another update process is already active. Please re-apply the Unbound blocklists settings manually.",
        });
    }
    json!({"status": status})
}

async fn dnsbl(app: &App, request: &Request<'_>) -> Value {
    if request.is_get {
        return json!({"status": "failed"});
    }
    service::run(app, "template reload OPNsense/Unbound/*").await;
    json!({"status": service::run(app, "unbound dnsbl").await})
}

async fn diagnostics(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    let event = match action {
        "stats" => "unbound stats",
        "dumpcache" => "unbound dumpcache",
        "dumpinfra" => "unbound dumpinfra",
        "listlocaldata" => "unbound listlocaldata",
        "listlocalzones" => "unbound listlocalzones",
        "listinsecure" => "unbound listinsecure",
        "test_blocklist" => return Some(test_blocklist(app, request).await),
        _ => return None,
    };
    let reply = service::run(app, event).await;
    Some(match serde_json::from_str::<Value>(reply.trim()) {
        Ok(data) if !data.is_null() => json!({"status": "ok", "data": data}),
        _ => json!({"status": "failed"}),
    })
}

async fn test_blocklist(app: &App, request: &Request<'_>) -> Value {
    let error = json!({"status": "error"});
    let Some(body) = request.body.and_then(Value::as_object).filter(|_| !request.is_get) else { return error };
    if !body.contains_key("domain") {
        return error;
    }
    let src = body.get("src").map(|_| ctl::text(body, "src")).unwrap_or_else(|| "127.0.0.1".into());
    let reply = service::run(app, &configdp("unbound domain test", &[&ctl::text(body, "domain"), &src])).await;
    let Ok(mut response) = serde_json::from_str::<Value>(reply.trim()) else { return error };
    let empty = match &response {
        Value::Object(map) => map.is_empty(),
        Value::Array(list) => list.is_empty(),
        Value::Null => true,
        _ => false,
    };
    if empty {
        return error;
    }
    let Ok(session) = Session::open(app, MODEL) else { return response };
    let mut ctx = Ctx::new(&session.doc);
    ctx.prefetch(app, &session.mvc).await;
    let types = session.get_base(&ctx, "blocklist", "dnsbl.blocklist", None).pointer("/blocklist/type").cloned().unwrap_or(Value::Null);
    let policies = session.items("dnsbl.blocklist");
    let entries: Vec<&mut Value> = match &mut response {
        Value::Object(map) => map.values_mut().collect(),
        Value::Array(list) => list.iter_mut().collect(),
        _ => Vec::new(),
    };
    for entry in entries {
        let Some(map) = entry.as_object_mut() else { continue };
        if let Some(bl) = map.get("bl").and_then(Value::as_str).map(String::from) {
            if let Some(group) = types.get(&bl).and_then(|option| option.get("optgroup")).cloned() {
                map.insert("category".into(), group);
            }
            let label = types.get(&bl).and_then(|option| option.get("value")).cloned().unwrap_or(json!(bl));
            map.insert("bl".into(), label);
        }
        if let Some(uuid) = map.get("uuid").and_then(Value::as_str).map(String::from) {
            let description = policies
                .iter()
                .find(|item| item.uuid == uuid)
                .and_then(|item| {
                    item.children.iter().find_map(|(key, value)| match value {
                        opn_model::NodeValue::Leaf(text) if key == "description" => Some(text.clone()),
                        _ => None,
                    })
                })
                .unwrap_or_default();
            map.insert("policy".into(), json!(description));
        }
    }
    response
}
