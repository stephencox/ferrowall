//! System pages ported from the PHP GUI. See `areas/mod.rs` for the contract:
//! return `Some(response)` for an action this area owns, `None` otherwise.
//!
//! One submodule per menu group; each `answer` mirrors the 26.7 controller
//! it replaces (paths, verbs, JSON keys and the configd events it sends).

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{Map, Value};

use super::Request;
use crate::App;

mod access;
mod admin;
mod authservers;
mod backup;
pub(crate) use backup::save_config;
pub(crate) use general::picture as general_picture;
mod config;
mod crash;
mod crl;
mod cron;
mod defaults;
mod diagnostics;
mod firmware;
mod general;
mod ha;
mod legacy;
mod logs;
mod misc;
mod model;
mod mschap;
mod routing;
mod settings;
pub(crate) use settings::{md5_hex, tunable_static_keys};
pub(crate) use authservers::{portal_authenticate, portal_group_allowed};
mod trust;
mod trust_store;
mod wizard;

/// `ApiMutableModelControllerBase::getAction` (`[$internalModelName =>
/// getModel()->getNodes()]`) for the controllers whose pages never call it,
/// so no area answers it: `(module, controller, model, internalModelName)`.
/// Models the generic engine cannot build as PHP does answer `get` in their
/// own areas from their item builders: auth/priv, core/tunables,
/// firewall/group, firewall/filter, npt, one_to_one and interfaces/assignment.
const GENERIC_GET: &[(&str, &str, &str, &str)] = &[
    ("captiveportal", "settings", "OPNsense/CaptivePortal/CaptivePortal.xml", "zone"),
    ("captiveportal", "template", "OPNsense/CaptivePortal/CaptivePortal.xml", "template"),
    ("dhcrelay", "settings", "OPNsense/DHCRelay/DHCRelay.xml", "dhcrelay"),
    ("diagnostics", "lvtemplate", "OPNsense/Diagnostics/Lvtemplate.xml", "lvtemplate"),
    ("firewall", "category", "OPNsense/Firewall/Category.xml", "category"),
    ("firewall", "d_nat", "OPNsense/Firewall/DNat.xml", "DNat"),
    ("ipsec", "connections", "OPNsense/IPsec/Swanctl.xml", "swanctl"),
    ("interfaces", "bridge_settings", "OPNsense/Interfaces/Bridge.xml", "bridge"),
    ("interfaces", "gif_settings", "OPNsense/Interfaces/Gif.xml", "gif"),
    ("interfaces", "gre_settings", "OPNsense/Interfaces/Gre.xml", "gre"),
    ("interfaces", "lagg_settings", "OPNsense/Interfaces/Lagg.xml", "lagg"),
    ("interfaces", "loopback_settings", "OPNsense/Interfaces/Loopback.xml", "loopback"),
    ("interfaces", "neighbor_settings", "OPNsense/Interfaces/Neighbor.xml", "neighbor"),
    ("interfaces", "vip_settings", "OPNsense/Interfaces/Vip.xml", "vip"),
    ("interfaces", "vlan_settings", "OPNsense/Interfaces/Vlan.xml", "vlan"),
    ("interfaces", "vxlan_settings", "OPNsense/Interfaces/VxLan.xml", "vxlan"),
    ("radvd", "settings", "OPNsense/Radvd/Radvd.xml", "radvd"),
    ("routes", "routes", "OPNsense/Routes/Route.xml", "route"),
    ("routing", "settings", "OPNsense/Routing/Gateways.xml", "gateways"),
    ("trafficshaper", "settings", "OPNsense/TrafficShaper/TrafficShaper.xml", "ts"),
    ("wireguard", "client", "OPNsense/Wireguard/Client.xml", "client"),
    ("wireguard", "server", "OPNsense/Wireguard/Server.xml", "server"),
];

/// `getModel()->getNodes()` of a whole model under `name`, for areas that
/// replace some parts with their own builders.
pub(crate) fn container(app: &App, model_rel: &str, name: &str) -> Value {
    model::get_container(app, model_rel, name)
}

/// The generic `get` of [`GENERIC_GET`]; consulted after every area declined.
pub fn generic_get(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.action != "get" || !request.args.is_empty() {
        return None;
    }
    let (_, _, model_rel, name) = GENERIC_GET.iter().find(|(module, controller, _, _)| *module == request.module && *controller == request.controller)?;
    Some(Json(model::get_container(app, model_rel, name)).into_response())
}

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if let Some(response) = logs::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = misc::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = admin::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = general::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = crash::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = cron::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = backup::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = defaults::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = wizard::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = config::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = crl::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = trust::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = settings::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = authservers::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = access::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = routing::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = ha::answer(app, request).await {
        return Some(response);
    }
    if let Some(response) = firmware::answer(app, request).await {
        return Some(response);
    }
    diagnostics::answer(app, request).await
}

/// A JSON reply, as PHP's `ApiControllerBase` encodes an array.
pub(super) fn reply(value: Value) -> Response {
    Json(value).into_response()
}

/// A plain body with a content type (export and download actions).
pub(super) fn attachment(kind: &str, filename: Option<&str>, body: impl Into<String>) -> Response {
    let mut response = (StatusCode::OK, body.into()).into_response();
    let headers = response.headers_mut();
    if let Ok(value) = kind.parse() {
        headers.insert(header::CONTENT_TYPE, value);
    }
    if let Some(name) = filename {
        if let Ok(value) = format!("attachment; filename={name}").parse() {
            headers.insert(header::CONTENT_DISPOSITION, value);
        }
    }
    response
}

/// `Backend::configdpRun`: each parameter is appended with `escapeshellarg`.
pub(crate) fn configdp(event: &str, params: &[&str]) -> String {
    let mut out = event.to_string();
    for param in params {
        out.push(' ');
        out.push_str(&format!("'{}'", param.replace('\'', "'\\''")));
    }
    out
}

/// `Backend::configdRun`: the reply text. An "Execute error" reply and a
/// socket failure are PHP's empty string; "Action not allowed" is returned
/// as text, as PHP returns it.
pub(super) async fn configd_text(app: &App, event: &str) -> String {
    match crate::configd::run(&app.inner.configd_socket, event).await {
        Ok(text) => text,
        Err(text) if text.contains("Action not allowed") => text,
        Err(_) => String::new(),
    }
}

/// `configdRun($event, true)`: a detached run (`&` prefix); the reply is the message uuid.
pub(super) async fn configd_detached(app: &App, event: &str) -> String {
    configd_text(app, &format!("&{event}")).await.trim().to_string()
}

/// `json_decode(configdRun(...), true)`; `None` is PHP's `null`.
pub(super) async fn configd_json(app: &App, event: &str) -> Option<Value> {
    decode(&configd_text(app, event).await)
}

pub(super) fn decode(body: &str) -> Option<Value> {
    serde_json::from_str::<Value>(body.trim()).ok().map(php_floats)
}

/// PHP decodes `1.0` as a float and `json_encode` writes it back as `1`.
pub(crate) fn php_floats(value: Value) -> Value {
    match value {
        Value::Number(number) if !number.is_i64() && !number.is_u64() => match number.as_f64() {
            Some(float) if float.fract() == 0.0 && float.abs() < 1e17 => Value::from(float as i64),
            _ => Value::Number(number),
        },
        Value::Array(items) => Value::Array(items.into_iter().map(php_floats).collect()),
        Value::Object(map) => Value::Object(map.into_iter().map(|(key, item)| (key, php_floats(item))).collect()),
        other => other,
    }
}

/// `$this->request->get($name)`: a POST body field, else the query string.
pub(super) fn param(request: &Request<'_>, name: &str) -> Option<Value> {
    if let Some(value) = request.body.and_then(|body| body.get(name)) {
        return Some(value.clone());
    }
    let query = request.uri.query()?;
    let mut list = Vec::new();
    let mut single = None;
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = url_decode(key);
        let value = Value::String(url_decode(value));
        if key == name {
            single = Some(value);
        } else if key == format!("{name}[]") {
            list.push(value);
        }
    }
    if !list.is_empty() {
        return Some(Value::Array(list));
    }
    single
}

/// A request parameter as text: arrays are joined with commas, numbers printed.
pub(super) fn param_text(request: &Request<'_>, name: &str) -> Option<String> {
    param(request, name).map(|value| value_text(&value))
}

pub(crate) fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        Value::Bool(flag) => if *flag { "1".into() } else { String::new() },
        Value::Array(items) => items.iter().map(value_text).collect::<Vec<_>>().join(","),
        other => other.to_string(),
    }
}

/// PHP's `(int)` cast of a request parameter (`getPost('x', 'int', default)`).
pub(super) fn param_int(request: &Request<'_>, name: &str, default: i64) -> i64 {
    match param(request, name) {
        Some(Value::Number(number)) => number.as_i64().or_else(|| number.as_f64().map(|f| f as i64)).unwrap_or(default),
        Some(Value::String(text)) => {
            let digits: String = text.trim().chars().enumerate().take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && *c == '-')).map(|(_, c)| c).collect();
            digits.parse().unwrap_or(default)
        }
        _ => default,
    }
}

pub(crate) fn url_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => out.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| (byte as char).to_digit(16);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        out.push((high * 16 + low) as u8);
                        index += 2;
                    }
                    _ => out.push(b'%'),
                }
            }
            byte => out.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `ApiControllerBase::searchRecordsetBase`: search (every whitespace-separated
/// clause must match some field, case-insensitive), natural sort on the
/// posted `sort` key (else `default_sort`), then page by `rowCount`/`current`.
pub(super) fn search_recordset(request: &Request<'_>, records: Vec<Value>, fields: Option<&[&str]>, default_sort: Option<&str>) -> Value {
    let mut records = records;
    let per_page = param_int(request, "rowCount", 9999);
    let per_page = if per_page == -1 { records.len() as i64 } else { per_page };
    let current = param_int(request, "current", 1);
    let phrase = param_text(request, "searchPhrase").unwrap_or_default();
    let clauses: Vec<String> = phrase.split_whitespace().map(str::to_lowercase).collect();
    let mut sort_key = default_sort.map(str::to_string);
    let mut descending = false;
    if let Some(Value::Object(sort)) = param(request, "sort") {
        if let Some((key, order)) = sort.iter().next() {
            sort_key = Some(key.clone());
            descending = order.as_str() != Some("asc");
        }
    }
    if let Some(key) = sort_key.filter(|key| !key.is_empty()) {
        records.sort_by(|left, right| {
            let left = left.get(&key).map(value_text).unwrap_or_default();
            let right = right.get(&key).map(value_text).unwrap_or_default();
            let order = crate::natural_cmp(&left, &right);
            if descending { order.reverse() } else { order }
        });
    }
    let matching: Vec<Value> = records
        .into_iter()
        .filter(|record| {
            clauses.iter().all(|clause| {
                record.as_object().is_some_and(|map| {
                    map.iter().any(|(key, value)| {
                        fields.is_none_or(|fields| fields.contains(&key.as_str())) && flat_text(value).to_lowercase().contains(clause)
                    })
                })
            })
        })
        .collect();
    let total = matching.len();
    let offset = ((current - 1) * per_page).max(0) as usize;
    let rows: Vec<Value> = matching.into_iter().skip(offset).take(per_page.max(0) as usize).collect();
    serde_json::json!({"total": total, "rowCount": rows.len(), "current": current, "rows": rows})
}

/// `array_walk_recursive` + `implode(' ')` for arrays, the text otherwise.
fn flat_text(value: &Value) -> String {
    match value {
        Value::Array(items) => items.iter().map(flat_text).collect::<Vec<_>>().join(" "),
        Value::Object(map) => map.values().map(flat_text).collect::<Vec<_>>().join(" "),
        other => value_text(other),
    }
}

/// `getModel()->getNodes()` under `name`, as `ApiMutableModelControllerBase::getAction`.
pub(super) fn model_get(app: &App, model: &'static str, name: &'static str) -> Value {
    let Json(value) = crate::container_get(app, &crate::ContainerSpec { model, name, sections: None });
    value
}

/// A model's own `performValidation`: (field, message) pairs for the bound values.
pub(super) type ExtraChecks<'a> = dyn Fn(&[(String, opn_model::NodeValue)]) -> Vec<(String, String)> + 'a;

/// `setNodes` + `validate` + `save` for a container model. `extra` adds the
/// model's own `performValidation` messages (field name -> message) on the
/// bound values. Returns the PHP `validations` map on failure.
pub(super) fn model_set(
    app: &App,
    model_rel: &str,
    name: &str,
    posted: &Map<String, Value>,
    extra: &ExtraChecks<'_>,
) -> Result<(), Map<String, Value>> {
    model_set_checked(app, model_rel, name, posted, extra, &[])
}

/// `model_set`, leaving the engine's messages for the fields in `own_checks`
/// out: the caller validates those itself (option lists the engine cannot
/// build, such as `ConfigdPopulateAct` stores).
pub(super) fn model_set_checked(
    app: &App,
    model_rel: &str,
    name: &str,
    posted: &Map<String, Value>,
    extra: &ExtraChecks<'_>,
    own_checks: &[&str],
) -> Result<(), Map<String, Value>> {
    let fail = |message: String| {
        let mut map = Map::new();
        map.insert(name.to_string(), Value::String(message));
        map
    };
    let _guard = app.inner.gate.lock().expect("lock");
    let model = crate::load_feature(model_rel).map_err(fail)?;
    let mut document = crate::load_config(app).map_err(fail)?;
    let before = model.bind(&document);
    let mut bound = model.bind(&document);
    opn_model::Model::apply_map(&model.items, &mut bound.nodes, posted).map_err(fail)?;
    // ApiMutableModelControllerBase::validate(): performValidation() without the full model,
    // so only the fields this save changed (isFieldChanged()) are checked.
    let mounted = super::whole::find_mount(&document.root, &model.mount);
    let changed = super::whole::changed_leaves(&model.items, mounted, &before.nodes, &bound.nodes);
    let catalog = opn_model::Catalog::from_document(&document);
    let issues = model.validate_with(&bound, &catalog).into_iter().filter(|issue| changed.contains(&issue.reference)).collect();
    let mut validations = crate::grouped_validations(name, issues);
    validations.retain(|key, _| !own_checks.iter().any(|field| key == &format!("{name}.{field}")));
    // `extra` is a model's own performValidation() (its own conditions), or for the
    // JsonKeyValueStoreField leaves in `own_checks` their option-list check, a field check
    // that, like every field check, only runs for a changed field.
    for (field, message) in extra(&bound.nodes) {
        if own_checks.contains(&field.as_str()) && !changed.contains(&field) {
            continue;
        }
        validations.entry(format!("{name}.{field}")).or_insert(Value::String(message));
    }
    if !validations.is_empty() {
        return Err(validations);
    }
    model.write(&mut document, &bound);
    crate::store_config(app, &document).map_err(fail)
}

/// A `JsonKeyValueStoreField` leaf of a container model: its path below the
/// model root, `ConfigdPopulateAct`, `SortByValue` and `ValidationMessage`.
pub(super) struct JsonStore {
    pub path: String,
    pub act: String,
    pub by_value: bool,
    pub message: Option<String>,
}

/// The `JsonKeyValueStoreField` leaves (with a `ConfigdPopulateAct`) of a
/// container model, read from the model XML; the model engine leaves them
/// as free text.
pub(super) fn json_stores(model_rel: &str) -> Vec<JsonStore> {
    fn walk(element: &opn_model::Element, prefix: &str, out: &mut Vec<JsonStore>) {
        for child in element.element_children() {
            let path = if prefix.is_empty() { child.name.clone() } else { format!("{prefix}.{}", child.name) };
            match child.attr("type") {
                // JsonKeyValueStoreField and its subclasses (.\GatewayGroupItemField), which carry ConfigdPopulateAct.
                Some(kind) if kind == "JsonKeyValueStoreField" || child.child("ConfigdPopulateAct").is_some() => {
                    let text = |name: &str| child.child(name).map(|node| node.text()).filter(|text| !text.is_empty());
                    if let Some(act) = text("ConfigdPopulateAct") {
                        out.push(JsonStore { path, act, by_value: text("SortByValue").is_some_and(|flag| flag == "Y"), message: text("ValidationMessage") });
                    }
                }
                // An ArrayField's item fields: `<items path>.<field>`.
                Some("ArrayField") => walk(child, &path, out),
                Some(_) => {}
                None => walk(child, &path, out),
            }
        }
    }
    let mut out = Vec::new();
    if let Ok(document) = opn_model::Document::load_file(crate::models_root().join(model_rel)) {
        if let Some(items) = document.root.child("items") {
            walk(items, "", &mut out);
        }
    }
    out
}

/// `JsonKeyValueStoreField::actionPostLoadingEvent`: the configd JSON as
/// (key, label), flat or grouped, sorted by label (`natcasesort`) or key.
pub(super) async fn json_store_options(app: &App, store: &JsonStore) -> Vec<(String, String)> {
    let mut options: Vec<(String, String)> = Vec::new();
    if let Some(Value::Object(map)) = configd_json(app, &store.act).await {
        for (key, value) in map {
            match value {
                Value::Object(group) => options.extend(group.into_iter().map(|(sub, label)| (sub, value_text(&label)))),
                other => options.push((key, value_text(&other))),
            }
        }
    }
    if store.by_value {
        // natcasesort() (stable since PHP 8).
        options.sort_by(|a, b| crate::areas::interfaces::php::strnatcasecmp(&a.1, &b.1));
    } else {
        options.sort_by(|a, b| a.0.cmp(&b.0));
    }
    options
}

/// `getNodes()` of a container model with its `JsonKeyValueStoreField`
/// leaves as option maps (`{key: {value, selected}}`, no blank entry).
pub(super) async fn container_get(app: &App, model_rel: &str, name: &str) -> Value {
    let mut value = model::get_container(app, model_rel, name);
    for store in json_stores(model_rel) {
        let options = json_store_options(app, &store).await;
        let mut cursor = value.get_mut(name);
        let parts: Vec<&str> = store.path.split('.').collect();
        for part in &parts[..parts.len() - 1] {
            cursor = cursor.and_then(|node| node.get_mut(*part));
        }
        let Some(Value::Object(level)) = cursor else { continue };
        let leaf = parts[parts.len() - 1];
        let stored = level.get(leaf).map(value_text).unwrap_or_default();
        let picked: Vec<&str> = stored.split(',').filter(|item| !item.is_empty()).collect();
        level.insert(leaf.to_string(), store_map(&options, &picked));
    }
    value
}

/// `BaseListField::getNodeOptions()`: `{key: {value, selected}}`, or `[]` when
/// configd offers nothing.
fn store_map(options: &[(String, String)], picked: &[&str]) -> Value {
    let mut map = Map::new();
    for (key, label) in options {
        map.insert(key.clone(), serde_json::json!({"value": label, "selected": u8::from(picked.contains(&key.as_str()))}));
    }
    if map.is_empty() { serde_json::json!([]) } else { Value::Object(map) }
}

/// `getBase($key, $items, $uuid)` with the item's `JsonKeyValueStoreField`
/// leaves as configd option maps (gateway lists of a gateway group).
pub(super) async fn item_get(app: &App, model_rel: &str, items: &str, key: &str, uuid: Option<&str>) -> Value {
    let mut value = model::get_item(app, model_rel, items, key, uuid);
    let prefix = format!("{items}.");
    for store in json_stores(model_rel) {
        let Some(rest) = store.path.strip_prefix(&prefix) else { continue };
        let options = json_store_options(app, &store).await;
        let parts: Vec<&str> = rest.split('.').collect();
        let mut cursor = value.get_mut(key);
        for part in &parts[..parts.len() - 1] {
            cursor = cursor.and_then(|node| node.get_mut(*part));
        }
        let Some(Value::Object(level)) = cursor else { continue };
        let leaf = parts[parts.len() - 1];
        let stored = level.get(leaf).map(value_text).unwrap_or_default();
        let picked: Vec<&str> = stored.split(',').filter(|item| !item.is_empty()).collect();
        level.insert(leaf.to_string(), store_map(&options, &picked));
    }
    value
}

/// `setAction` for a container model whose `JsonKeyValueStoreField` leaves
/// are validated against their configd option list (`BaseListField`:
/// "Option [%s] not in list." unless the model has a `ValidationMessage`).
pub(super) async fn container_set(app: &App, request: &Request<'_>, model_rel: &str, name: &str) -> Value {
    if request.is_get {
        return serde_json::json!({"result": "failed"});
    }
    let posted = request.body.and_then(|body| body.get(name)).map(object).unwrap_or_default();
    let stores = json_stores(model_rel);
    let mut own: Vec<(String, String)> = Vec::new();
    for store in &stores {
        let mut cursor = Some(&posted);
        let parts: Vec<&str> = store.path.split('.').collect();
        for part in &parts[..parts.len() - 1] {
            cursor = cursor.and_then(|level| level.get(*part)).and_then(Value::as_object);
        }
        let Some(picked) = cursor.and_then(|level| level.get(parts[parts.len() - 1])).map(value_text) else { continue };
        if picked.is_empty() {
            continue;
        }
        let options = json_store_options(app, store).await;
        if let Some(bad) = picked.split(',').find(|item| !options.iter().any(|(key, _)| key == item)) {
            let message = store.message.clone().unwrap_or_else(|| "Option [%s] not in list.".to_string()).replace("%s", bad);
            own.push((store.path.clone(), message));
        }
    }
    let skip: Vec<&str> = stores.iter().map(|store| store.path.as_str()).collect();
    let checks = move |_: &[(String, opn_model::NodeValue)]| own.clone();
    match model_set_checked(app, model_rel, name, &posted, &checks, &skip) {
        Ok(()) => serde_json::json!({"result": "saved"}),
        Err(validations) => serde_json::json!({"result": "failed", "validations": validations}),
    }
}

/// `ApiMutableModelControllerBase::setAction` for a container model: the
/// posted `name` object is applied, validated and saved.
pub(super) fn settings_set(app: &App, request: &Request<'_>, model: &str, name: &str) -> Value {
    if request.is_get {
        return serde_json::json!({"result": "failed"});
    }
    let posted = request.body.and_then(|body| body.get(name)).map(object).unwrap_or_default();
    match model_set(app, model, name, &posted, &|_| Vec::new()) {
        Ok(()) => serde_json::json!({"result": "saved"}),
        Err(validations) => serde_json::json!({"result": "failed", "validations": validations}),
    }
}

/// A leaf of a bound model level, as text.
pub(super) fn bound_leaf<'a>(nodes: &'a [(String, opn_model::NodeValue)], name: &str) -> &'a str {
    crate::leaf(nodes, name)
}

/// A thrown `UserException` as the API reports it.
pub(super) fn user_exception(message: &str, title: &str) -> Value {
    serde_json::json!({"errorMessage": message, "errorTitle": title})
}

/// An empty PHP array, which `json_encode` writes as `[]`.
pub(super) fn php_empty() -> Value {
    Value::Array(Vec::new())
}

pub(super) fn object(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

#[cfg(test)]
pub(crate) fn testing_app(config: &str, socket: std::path::PathBuf) -> (App, std::path::PathBuf) {
    testing::app_with(config, socket)
}

#[cfg(test)]
pub(crate) mod testing {
    use opn_model::Model;

    use crate::App;

    /// An app on a temp copy of `config` that talks to `socket`.
    pub(crate) fn app_with(config: &str, socket: std::path::PathBuf) -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("opn-system-{}", crate::tests::uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.xml");
        std::fs::write(&path, config).unwrap();
        let model = Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap();
        (App::with_socket(path, model, socket), dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configdp_quotes_like_escapeshellarg() {
        assert_eq!(configdp("system diag log", &["50", "", "it's"]), "system diag log '50' '' 'it'\\''s'");
    }

    #[test]
    fn url_decode_handles_plus_and_percent() {
        assert_eq!(url_decode("a+b%2Cc%"), "a b,c%");
        assert_eq!(url_decode("%41"), "A");
    }

    #[test]
    fn floats_print_like_php() {
        assert_eq!(php_floats(serde_json::json!({"a": 2.0, "b": [1.5]})), serde_json::json!({"a": 2, "b": [1.5]}));
    }
}
