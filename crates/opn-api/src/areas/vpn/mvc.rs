//! `ApiMutableModelControllerBase` for the VPN models: searchBase, getBase,
//! addBase, setBase, delBase, toggleBase, and the settings get/set pair.
//! Storage and validation go through the model engine (`grid::ArrayApi`).

use opn_model::{ArrayItem, Bound, Catalog, Document, Model, NodeValue};
use serde_json::{json, Map, Value};

use super::meta::{flat_row, get_nodes, leaf_text, set_leaf, Ctx, MKind, Meta};
use super::php::{natcasecmp, sort_param, text, J};
use crate::App;

/// One PHP model class: its XML under the models root and its class name.
#[derive(Clone, Copy)]
pub struct Mdl {
    pub file: &'static str,
    pub class: &'static str,
}

pub const OPENVPN: Mdl = Mdl { file: "OPNsense/OpenVPN/OpenVPN.xml", class: "OPNsense.OpenVPN.OpenVPN" };
pub const EXPORT: Mdl = Mdl { file: "OPNsense/OpenVPN/Export.xml", class: "OPNsense.OpenVPN.Export" };
pub const IPSEC: Mdl = Mdl { file: "OPNsense/IPsec/IPsec.xml", class: "OPNsense.IPsec.IPsec" };
pub const SWANCTL: Mdl = Mdl { file: "OPNsense/IPsec/Swanctl.xml", class: "OPNsense.IPsec.Swanctl" };
pub const WG_SERVER: Mdl = Mdl { file: "OPNsense/Wireguard/Server.xml", class: "OPNsense.Wireguard.Server" };
pub const WG_CLIENT: Mdl = Mdl { file: "OPNsense/Wireguard/Client.xml", class: "OPNsense.Wireguard.Client" };
pub const WG_GENERAL: Mdl = Mdl { file: "OPNsense/Wireguard/General.xml", class: "OPNsense.Wireguard.General" };

pub struct Loaded {
    pub model: Model,
    pub meta: Meta,
    pub document: Document,
    pub bound: Bound,
}

pub fn load(app: &App, mdl: Mdl) -> Result<Loaded, String> {
    let model = super::meta::load_model(mdl.file)?;
    let meta = Meta::load(mdl.file)?;
    let document = crate::load_config(app)?;
    let mut bound = model.bind(&document);
    decorate(mdl, &model, &document, &mut bound);
    Ok(Loaded { model, meta, document, bound })
}

pub fn failed(message: String) -> Value {
    json!({"result": "failed", "errorMessage": message})
}

/// Volatile fields the PHP field classes fill in after loading.
pub fn decorate(mdl: Mdl, model: &Model, document: &Document, bound: &mut Bound) {
    match mdl.class {
        "OPNsense.Wireguard.Server" => {
            let Ok(mut items) = model.array(bound, "servers.server").cloned() else {
                return;
            };
            for item in items.iter_mut() {
                let instance = leaf_text(&item.children, "instance");
                set_leaf(&mut item.children, "cnfFilename", &format!("/usr/local/etc/wireguard/wg{instance}.conf"));
                set_leaf(&mut item.children, "statFilename", &format!("/usr/local/etc/wireguard/wg{instance}.stat"));
                set_leaf(&mut item.children, "interface", &format!("wg{instance}"));
            }
            let _ = model.replace_items(bound, "servers.server", items);
        }
        "OPNsense.Wireguard.Client" => {
            let Ok(servers) = super::meta::load_model(WG_SERVER.file) else {
                return;
            };
            let server_bound = servers.bind(document);
            let server_items = servers.array(&server_bound, "servers.server").cloned().unwrap_or_default();
            let Ok(mut items) = model.array(bound, "clients.client").cloned() else {
                return;
            };
            for item in items.iter_mut() {
                let owners: Vec<String> = server_items
                    .iter()
                    .filter(|server| leaf_text(&server.children, "peers").split(',').any(|peer| peer == item.uuid))
                    .map(|server| server.uuid.clone())
                    .collect();
                if !owners.is_empty() {
                    set_leaf(&mut item.children, "servers", &owners.join(","));
                }
            }
            let _ = model.replace_items(bound, "clients.client", items);
        }
        "OPNsense.IPsec.Swanctl" => {
            let children = model.array(bound, "children.child").cloned().unwrap_or_default();
            let Ok(mut connections) = model.array(bound, "Connections.Connection").cloned() else {
                return;
            };
            for connection in connections.iter_mut() {
                for key in ["local_ts", "remote_ts"] {
                    let mut values: Vec<String> = Vec::new();
                    for child in children.iter().filter(|child| leaf_text(&child.children, "enabled") == "1" && leaf_text(&child.children, "connection") == connection.uuid) {
                        let value = leaf_text(&child.children, key);
                        if !values.contains(&value) {
                            values.push(value);
                        }
                    }
                    if !values.is_empty() {
                        set_leaf(&mut connection.children, key, &values.join(","));
                    }
                }
            }
            let _ = model.replace_items(bound, "Connections.Connection", connections);
            for path in ["SPDs.SPD", "VTIs.VTI"] {
                if let Ok(mut items) = model.array(bound, path).cloned() {
                    for item in items.iter_mut() {
                        set_leaf(&mut item.children, "origin", if path == "SPDs.SPD" { "spd" } else { "vti" });
                    }
                    let _ = model.replace_items(bound, path, items);
                }
            }
        }
        _ => {}
    }
}

/// `ArrayField::sortedBy` + `UIModelGrid::fetch` + `searchBase`.
pub struct Search<'a> {
    pub path: &'a str,
    pub fields: Option<&'a [&'a str]>,
    pub default_sort: Option<&'a str>,
    pub filter: Option<&'a dyn Fn(&ArrayItem) -> bool>,
    /// Items PHP adds as static children (legacy SPD / VTI entries).
    pub statics: Vec<ArrayItem>,
}

impl<'a> Search<'a> {
    pub fn new(path: &'a str) -> Self {
        Search { path, fields: None, default_sort: None, filter: None, statics: Vec::new() }
    }
}

pub fn search(app: &App, mdl: Mdl, spec: Search, body: Option<&Value>) -> Value {
    let loaded = match load(app, mdl) {
        Ok(loaded) => loaded,
        Err(message) => return failed(message),
    };
    search_loaded(&loaded, mdl, spec, body)
}

pub fn search_loaded(loaded: &Loaded, mdl: Mdl, spec: Search, body: Option<&Value>) -> Value {
    let ctx = Ctx::new(&loaded.document, &loaded.model, &loaded.meta, &loaded.bound, mdl.class);
    let Some(meta) = loaded.meta.item(spec.path) else {
        return json!({"rows": [], "rowCount": 0, "total": 0, "current": 1});
    };
    let mut items = spec.statics.clone();
    items.extend(loaded.model.array(&loaded.bound, spec.path).cloned().unwrap_or_default());
    let int = |name: &str, default: i64| -> i64 {
        match body.and_then(|body| body.get(name)) {
            Some(Value::Number(number)) => number.as_i64().unwrap_or(default),
            Some(Value::String(value)) => value.trim().parse().unwrap_or(0),
            _ => default,
        }
    };
    let per_page = int("rowCount", -1);
    let current = int("current", 1);
    let (sort_key, ascending) = match sort_param(body) {
        Some((key, ascending)) => (Some(key), ascending),
        None => (spec.default_sort.map(str::to_string), true),
    };
    let mut rows: Vec<(ArrayItem, Vec<(String, String)>)> = items
        .into_iter()
        .map(|item| {
            let mut row = Vec::new();
            flat_row(&ctx, spec.path, meta, &item.children, "", &mut row);
            (item, row)
        })
        .collect();
    if let Some(key) = &sort_key {
        let lookup = |row: &Vec<(String, String)>| -> String {
            row.iter()
                .find(|(name, _)| name == &format!("%{key}"))
                .or_else(|| row.iter().find(|(name, _)| name == key))
                .map(|(_, value)| value.clone())
                .unwrap_or_default()
        };
        if meta.iter().any(|node| &node.name == key) {
            rows.sort_by(|left, right| {
                let order = natcasecmp(&lookup(&left.1), &lookup(&right.1)).then_with(|| left.0.uuid.cmp(&right.0.uuid));
                if ascending {
                    order
                } else {
                    order.reverse()
                }
            });
        }
    }
    let tokens: Vec<String> = text(body.and_then(|body| body.get("searchPhrase"))).split(' ').filter(|token| !token.is_empty()).map(str::to_lowercase).collect();
    let fields: Vec<String> = match spec.fields {
        Some(fields) => fields.iter().map(|field| field.to_string()).collect(),
        None => meta.iter().filter(|node| !matches!(node.kind, MKind::Array(_))).map(|node| node.name.clone()).collect(),
    };
    let mut fields = fields;
    if tokens.iter().any(|token| is_uuid(token)) && !fields.iter().any(|field| field == "uuid") {
        fields.push("uuid".into());
    }
    let mut out = Vec::new();
    let mut index: i64 = 0;
    for (item, row) in rows {
        if let Some(filter) = spec.filter {
            if !filter(&item) {
                continue;
            }
        }
        let mut full = vec![("uuid".to_string(), item.uuid.clone())];
        full.extend(row);
        let found = tokens.iter().all(|token| {
            fields.iter().any(|field| {
                let value = full
                    .iter()
                    .find(|(name, _)| name == &format!("%{field}"))
                    .or_else(|| full.iter().find(|(name, _)| name == field))
                    .map(|(_, value)| value.clone())
                    .unwrap_or_default();
                !value.is_empty() && value.to_lowercase().contains(token.as_str())
            })
        });
        if !found {
            continue;
        }
        if ((out.len() as i64) < per_page && index >= per_page * (current - 1)) || per_page == -1 {
            let mut map = Map::new();
            for (key, value) in full {
                map.insert(key, Value::String(value));
            }
            out.push(Value::Object(map));
        }
        index += 1;
    }
    json!({"rows": out, "rowCount": out.len(), "total": index, "current": current})
}

fn is_uuid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5 && [8, 4, 4, 4, 12].iter().zip(&parts).all(|(len, part)| part.len() == *len && part.chars().all(|ch| ch.is_ascii_hexdigit()))
}

/// `getBase($key, $path, $uuid)`; an unknown uuid is PHP's empty array.
pub fn get(app: &App, mdl: Mdl, key: &str, path: &str, uuid: Option<&str>) -> J {
    let loaded = match load(app, mdl) {
        Ok(loaded) => loaded,
        Err(message) => return J::from_value(&failed(message)),
    };
    get_loaded(&loaded, mdl, key, path, uuid).unwrap_or(J::Arr(Vec::new()))
}

pub fn get_loaded(loaded: &Loaded, mdl: Mdl, key: &str, path: &str, uuid: Option<&str>) -> Option<J> {
    let ctx = Ctx::new(&loaded.document, &loaded.model, &loaded.meta, &loaded.bound, mdl.class);
    let meta = loaded.meta.item(path)?;
    let children = match uuid.filter(|uuid| !uuid.is_empty()) {
        Some(uuid) => loaded.model.array(&loaded.bound, path).ok()?.iter().find(|item| item.uuid == uuid)?.children.clone(),
        None => loaded.model.new_item(path).ok()?.1,
    };
    Some(J::Obj(vec![(key.to_string(), get_nodes(&ctx, path, meta, &children))]))
}

/// `getAction()` of a settings controller: `{root: getNodes()}`, optionally only some sections.
pub fn settings_get(app: &App, mdl: Mdl, root: &str, sections: Option<&[&str]>) -> J {
    let loaded = match load(app, mdl) {
        Ok(loaded) => loaded,
        Err(message) => return J::from_value(&failed(message)),
    };
    let ctx = Ctx::new(&loaded.document, &loaded.model, &loaded.meta, &loaded.bound, mdl.class);
    let nodes: Vec<(String, NodeValue)> = match sections {
        Some(names) => loaded.bound.nodes.iter().filter(|(name, _)| names.contains(&name.as_str())).cloned().collect(),
        None => loaded.bound.nodes.clone(),
    };
    let nodes = match sections {
        Some(names) => names.iter().filter_map(|name| nodes.iter().find(|(key, _)| key == name).cloned()).collect(),
        None => nodes,
    };
    J::Obj(vec![(root.to_string(), get_nodes(&ctx, "", &loaded.meta.nodes, &nodes))])
}

/// Run a write against config.xml under the gate and store it when `result` says so.
pub fn write<F>(app: &App, mdl: Mdl, change: F) -> Value
where
    F: FnOnce(&Model, &mut Document) -> Value,
{
    let _guard = app.inner.gate.lock().expect("lock");
    let model = match super::meta::load_model(mdl.file) {
        Ok(model) => model,
        Err(message) => return failed(message),
    };
    let mut document = match crate::load_config(app) {
        Ok(document) => document,
        Err(message) => return failed(message),
    };
    let result = change(&model, &mut document);
    let wrote = matches!(result.get("result").and_then(Value::as_str), Some("saved") | Some("deleted") | Some("Enabled") | Some("Disabled"));
    let changed = result.get("changed").and_then(Value::as_bool).unwrap_or(true);
    if wrote && changed {
        if let Err(message) = crate::store_config(app, &document) {
            return failed(message);
        }
    }
    result
}

pub fn posted<'a>(body: Option<&'a Value>, key: &str) -> Option<&'a Map<String, Value>> {
    body.and_then(|body| body.get(key)).and_then(Value::as_object)
}

/// `addBase`: `{"result": "saved", "uuid"}` or `{"result": "failed", "validations"}`.
pub fn add(app: &App, mdl: Mdl, key: &str, path: &str, body: Option<&Value>) -> Value {
    if posted(body, key).is_none() {
        return json!({"result": "failed"});
    }
    let body = body.cloned().unwrap_or(Value::Null);
    write(app, mdl, |model, document| add_in(model, document, key, path, &body))
}

pub fn add_in(model: &Model, document: &mut Document, key: &str, path: &str, body: &Value) -> Value {
    let body = flat_body(body, key);
    if let Some(failed) = model_checks(model, document, key, path, None, &body) {
        return failed;
    }
    let result = crate::grid::ArrayApi { items: path, key }.add(model, document, &body);
    shape_write(result, true)
}

/// Run `checks::item_issues` on the item as it would be stored; on a hit,
/// answer with those messages merged into the engine's own validations.
fn model_checks(model: &Model, document: &Document, key: &str, path: &str, uuid: Option<&str>, body: &Value) -> Option<Value> {
    let map = body.get(key).and_then(Value::as_object)?;
    let schema = model.item_schema(path).ok()?;
    let bound = model.bind(document);
    let existing = uuid.and_then(|uuid| model.array(&bound, path).ok()?.iter().find(|item| item.uuid == uuid).map(|item| item.children.clone()));
    let mut children = match existing {
        Some(children) => children,
        None => model.new_item(path).ok()?.1,
    };
    Model::apply_map(schema, &mut children, map).ok()?;
    let issues = super::checks::item_issues(&model.mount, path, &children, document);
    if issues.is_empty() {
        return None;
    }
    let mut scratch = document.clone();
    let api = crate::grid::ArrayApi { items: path, key };
    let engine = match uuid {
        Some(uuid) => api.set(model, &mut scratch, uuid, body),
        None => api.add(model, &mut scratch, body),
    };
    let mut validations = engine.get("validations").and_then(Value::as_object).cloned().unwrap_or_default();
    for (field, message) in issues {
        let name = format!("{key}.{field}");
        let entry = validations.entry(name).or_insert(Value::Null);
        *entry = match entry.take() {
            Value::Null => Value::String(message),
            Value::String(first) if first == message => Value::String(first),
            Value::String(first) => json!([first, message]),
            Value::Array(mut list) => {
                if !list.iter().any(|item| item.as_str() == Some(message.as_str())) {
                    list.push(Value::String(message));
                }
                Value::Array(list)
            }
            other => other,
        };
    }
    Some(json!({"result": "failed", "validations": validations}))
}

/// `setBase` (upsert for an unknown but valid uuid): `{"result": "saved"}`.
pub fn set(app: &App, mdl: Mdl, key: &str, path: &str, uuid: &str, body: Option<&Value>) -> Value {
    if posted(body, key).is_none() || uuid.is_empty() {
        return json!({"result": "failed"});
    }
    let body = body.cloned().unwrap_or(Value::Null);
    write(app, mdl, |model, document| set_in(model, document, key, path, uuid, &body))
}

pub fn set_in(model: &Model, document: &mut Document, key: &str, path: &str, uuid: &str, body: &Value) -> Value {
    let body = flat_body(body, key);
    if let Some(failed) = model_checks(model, document, key, path, Some(uuid), &body) {
        return failed;
    }
    let result = crate::grid::ArrayApi { items: path, key }.set(model, document, uuid, &body);
    shape_write(result, false)
}

/// Posted values as the engine takes them: lists joined with `,` like `setNodes` of a select.
fn flat_body(body: &Value, key: &str) -> Value {
    let Some(map) = body.get(key).and_then(Value::as_object) else {
        return body.clone();
    };
    let flat: Map<String, Value> = map
        .iter()
        .map(|(name, value)| {
            let value = match value {
                Value::Array(items) => Value::String(items.iter().map(|item| text(Some(item))).collect::<Vec<_>>().join(",")),
                Value::Number(number) => Value::String(number.to_string()),
                Value::Bool(flag) => Value::String(if *flag { "1".into() } else { "0".into() }),
                Value::Null => Value::String(String::new()),
                other => other.clone(),
            };
            (name.clone(), value)
        })
        .collect();
    json!({ key: flat })
}

fn shape_write(result: Value, keep_uuid: bool) -> Value {
    match result.get("result").and_then(Value::as_str) {
        Some("saved") if keep_uuid => json!({"result": "saved", "uuid": result["uuid"]}),
        Some("saved") => json!({"result": "saved"}),
        _ => {
            let mut out = json!({"result": "failed"});
            if let Some(validations) = result.get("validations") {
                out["validations"] = validations.clone();
            }
            out
        }
    }
}

/// `delBase`: `deleted`, `not found` for the last unknown uuid, `failed` for no path.
pub fn del(app: &App, mdl: Mdl, path: &str, uuids: &str) -> Value {
    write(app, mdl, |model, document| del_in(model, document, path, uuids))
}

pub fn del_in(model: &Model, document: &mut Document, path: &str, uuids: &str) -> Value {
    let mut bound = model.bind(document);
    let Ok(items) = model.array(&bound, path).cloned() else {
        return json!({"result": "failed"});
    };
    let mut kept = items.clone();
    let mut result = "failed";
    let mut changed = false;
    for uuid in uuids.split(',').filter(|uuid| !uuid.is_empty()) {
        let before = kept.len();
        kept.retain(|item| item.uuid != uuid);
        if kept.len() < before {
            changed = true;
            result = "deleted";
        } else {
            result = "not found";
        }
    }
    if changed {
        if model.replace_items(&mut bound, path, kept).is_err() {
            return json!({"result": "failed"});
        }
        model.write(document, &bound);
        return json!({"result": result});
    }
    json!({"result": result, "changed": false})
}

/// `toggleBase`: `{"result": "Enabled"|"Disabled", "changed": bool}`.
pub fn toggle(app: &App, mdl: Mdl, path: &str, uuids: &str, enabled: Option<&str>) -> Value {
    let list: Vec<&str> = uuids.split(',').filter(|uuid| !uuid.is_empty()).collect();
    if list.len() > 1 && enabled.is_none() {
        return json!({"errorMessage": "Toggle with a list of items in only supported for explicit actions [0,1]", "errorTitle": "Toggle"});
    }
    write(app, mdl, |model, document| {
        let mut bound = model.bind(document);
        let Ok(mut items) = model.array(&bound, path).cloned() else {
            return json!({"result": "failed"});
        };
        let mut result = json!({"result": "failed"});
        for uuid in &list {
            let Some(item) = items.iter_mut().find(|item| item.uuid == *uuid) else {
                continue;
            };
            let current = leaf_text(&item.children, "enabled");
            let next = match enabled {
                Some("0") | Some("1") => enabled.unwrap_or("0").to_string(),
                Some(_) => {
                    result["changed"] = json!(false);
                    break;
                }
                None if current == "1" => "0".to_string(),
                None => "1".to_string(),
            };
            result["changed"] = json!(current != next || enabled.is_none());
            result["result"] = json!(if next == "1" { "Enabled" } else { "Disabled" });
            set_leaf(&mut item.children, "enabled", &next);
        }
        if result["changed"] == json!(true) {
            if model.replace_items(&mut bound, path, items).is_err() {
                return json!({"result": "failed"});
            }
            model.write(document, &bound);
        }
        result
    })
}

/// `setAction()` of a settings controller: validate the whole model, then save.
pub fn settings_set(app: &App, mdl: Mdl, root: &str, body: Option<&Value>) -> Value {
    let Some(map) = posted(body, root).cloned() else {
        return json!({"result": "failed"});
    };
    write(app, mdl, |model, document| {
        let mut bound = model.bind(document);
        let flat = flat_body(&json!({ root: map }), root);
        let map = flat[root].as_object().cloned().unwrap_or_default();
        let nested = nest_flat(&map);
        if let Err(message) = Model::apply_map(&model.items, &mut bound.nodes, &nested) {
            return failed(message);
        }
        let catalog = Catalog::from_document(document);
        let issues = model.validate_with(&bound, &catalog);
        if !issues.is_empty() {
            return json!({"result": "failed", "validations": crate::grouped_validations(root, issues)});
        }
        model.write(document, &bound);
        json!({"result": "saved"})
    })
}

/// Settings posts nest containers as objects; arrays inside them are lists of values.
fn nest_flat(map: &Map<String, Value>) -> Map<String, Value> {
    map.iter()
        .map(|(key, value)| {
            let value = match value {
                Value::Object(inner) => Value::Object(nest_flat(&flatten_lists(inner))),
                other => other.clone(),
            };
            (key.clone(), value)
        })
        .collect()
}

fn flatten_lists(map: &Map<String, Value>) -> Map<String, Value> {
    map.iter()
        .map(|(key, value)| {
            let value = match value {
                Value::Array(items) => Value::String(items.iter().map(|item| text(Some(item))).collect::<Vec<_>>().join(",")),
                Value::Number(number) => Value::String(number.to_string()),
                other => other.clone(),
            };
            (key.clone(), value)
        })
        .collect()
}
