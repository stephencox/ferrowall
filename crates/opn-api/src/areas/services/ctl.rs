//! Controller-level helpers: one call per PHP action, opening the model,
//! taking the config lock for writes, and answering PHP's JSON.

use serde_json::{json, Map, Value};

use super::mvc::{Ctx, Filter, Session};
use crate::areas::Request;
use crate::App;

/// One `search/get/add/set/del/toggle<Noun>` family of a settings controller.
pub struct GridDef {
    /// Action suffix in snake case (`host_override`).
    pub noun: &'static str,
    /// POST field / `getBase` key (`host`).
    pub key: &'static str,
    /// Model path of the ArrayField (`hosts.host`).
    pub path: &'static str,
    /// `searchBase` field list, `None` for all.
    pub fields: Option<&'static [&'static str]>,
    /// `searchBase` default sort field.
    pub sort: Option<&'static str>,
}

pub const fn grid(noun: &'static str, key: &'static str, path: &'static str) -> GridDef {
    GridDef { noun, key, path, fields: None, sort: None }
}

pub const fn sorted(noun: &'static str, key: &'static str, path: &'static str, sort: &'static str) -> GridDef {
    GridDef { noun, key, path, fields: None, sort: Some(sort) }
}

fn failed(message: String) -> Value {
    json!({"result": "failed", "errorMessage": message})
}

pub async fn get(app: &App, rel: &str, name: &str, is_get: bool) -> Value {
    if !is_get {
        return json!([]);
    }
    let session = match Session::open(app, rel) {
        Ok(session) => session,
        Err(message) => return failed(message),
    };
    let mut ctx = Ctx::new(&session.doc);
    ctx.prefetch(app, &session.mvc).await;
    json!({name: session.nodes(&ctx)})
}

pub async fn set(app: &App, rel: &str, name: &str, request: &Request<'_>) -> Value {
    if request.is_get {
        return json!({"result": "failed"});
    }
    // Dnsmasq/Unbound validation asks `service list` which DNS ports are taken, when
    // the service is enabled and its enable/port field changes.
    let wanted = super::checks::needs_services(rel) && {
        let _guard = app.inner.gate.lock().expect("lock");
        Session::open(app, rel).is_ok_and(|session| super::checks::port_check_due(&session, name, request.body))
    };
    let services = if wanted {
        let reply = crate::configd::run(&app.inner.configd_socket, "service list").await.unwrap_or_default();
        serde_json::from_str::<Value>(reply.trim()).ok()
    } else {
        None
    };
    let _guard = app.inner.gate.lock().expect("lock");
    match Session::open(app, rel) {
        Ok(mut session) => {
            session.services = services;
            session.set_action(app, name, request.body)
        }
        Err(message) => failed(message),
    }
}

/// The POST body merged with the query string, as PHP's `$request->get()` sees both.
pub fn params(request: &Request<'_>) -> Value {
    let mut map = request.body.and_then(Value::as_object).cloned().unwrap_or_default();
    if let Some(query) = request.uri.query() {
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let key = decode(key);
            let value = decode(value);
            if let Some(base) = key.strip_suffix("[]") {
                let entry = map.entry(base.to_string()).or_insert_with(|| json!([]));
                if let Some(list) = entry.as_array_mut() {
                    list.push(Value::String(value));
                }
            } else if let Some((base, sub)) = key.strip_suffix(']').and_then(|key| key.split_once('[')) {
                let entry = map.entry(base.to_string()).or_insert_with(|| json!({}));
                if let Some(object) = entry.as_object_mut() {
                    object.insert(sub.to_string(), Value::String(value));
                }
            } else {
                map.entry(key).or_insert(Value::String(value));
            }
        }
    }
    Value::Object(map)
}

pub fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => out.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                match std::str::from_utf8(&bytes[index + 1..index + 3]).ok().and_then(|hex| u8::from_str_radix(hex, 16).ok()).ok_or(()) {
                    Ok(byte) => {
                        out.push(byte);
                        index += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            other => out.push(other),
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub async fn search(app: &App, rel: &str, path: &str, fields: Option<&[&str]>, filter: Option<Filter<'_>>, request: &Request<'_>) -> Value {
    search_sorted(app, rel, path, fields, None, filter, request).await
}

pub async fn search_sorted(app: &App, rel: &str, path: &str, fields: Option<&[&str]>, sort: Option<&str>, filter: Option<Filter<'_>>, request: &Request<'_>) -> Value {
    let session = match Session::open(app, rel) {
        Ok(session) => session,
        Err(message) => return failed(message),
    };
    let mut ctx = Ctx::new(&session.doc);
    ctx.prefetch(app, &session.mvc).await;
    let spec = super::mvc::SearchSpec { path, fields, default_sort: sort };
    super::mvc::search_rows(&ctx, &session.mvc, &session.bound, spec, filter, &params(request))
}

pub async fn get_item(app: &App, rel: &str, key: &str, path: &str, uuid: Option<&str>) -> Value {
    let session = match Session::open(app, rel) {
        Ok(session) => session,
        Err(message) => return failed(message),
    };
    let mut ctx = Ctx::new(&session.doc);
    ctx.prefetch(app, &session.mvc).await;
    session.get_base(&ctx, key, path, uuid)
}

pub fn add(app: &App, rel: &str, key: &str, path: &str, request: &Request<'_>, overlay: Option<&Value>) -> Value {
    if request.is_get {
        return json!({"result": "failed"});
    }
    let _guard = app.inner.gate.lock().expect("lock");
    match Session::open(app, rel) {
        Ok(mut session) => session.add_base(app, key, path, request.body, overlay),
        Err(message) => failed(message),
    }
}

pub fn set_item(app: &App, rel: &str, key: &str, path: &str, request: &Request<'_>, overlay: Option<&Value>) -> Value {
    if request.is_get {
        return json!({"result": "failed"});
    }
    let _guard = app.inner.gate.lock().expect("lock");
    match Session::open(app, rel) {
        Ok(mut session) => session.set_base(app, key, path, request.arg(0).unwrap_or(""), request.body, overlay),
        Err(message) => failed(message),
    }
}

pub fn del(app: &App, rel: &str, path: &str, request: &Request<'_>) -> Value {
    if request.is_get {
        return json!({"result": "failed"});
    }
    let _guard = app.inner.gate.lock().expect("lock");
    match Session::open(app, rel) {
        Ok(mut session) => session.del_base(app, path, request.arg(0).unwrap_or("")),
        Err(message) => failed(message),
    }
}

/// `delBase` with `$internalModelUseSafeDelete`: refuse while another node refers to the uuid.
pub fn del_safe(app: &App, rel: &str, path: &str, request: &Request<'_>) -> Value {
    if request.is_get {
        return json!({"result": "failed"});
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let mut session = match Session::open(app, rel) {
        Ok(session) => session,
        Err(message) => return failed(message),
    };
    let uuids = request.arg(0).unwrap_or("");
    for uuid in uuids.split(',').filter(|uuid| !uuid.is_empty()) {
        if !uuid.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-') {
            return json!({"errorMessage": "Invalid input token provided", "errorTitle": "Invalid token"});
        }
        let usages = super::mvc::value_in_use(&session.doc, uuid);
        if !usages.is_empty() {
            let item = session.items(path).into_iter().find(|item| item.uuid == uuid);
            let name = item
                .map(|item| {
                    ["description", "descr", "name"]
                        .iter()
                        .map(|key| super::mvc::item_leaf(&item, key))
                        .find(|text| !text.is_empty())
                        .unwrap_or_else(|| uuid.to_string())
                })
                .unwrap_or_else(|| uuid.to_string());
            let message: String = usages.iter().map(|line| format!("{line}\n")).collect();
            return json!({"errorMessage": message, "errorTitle": format!("Item {path} {{{name}}} in use by:")});
        }
    }
    session.del_base(app, path, uuids)
}

pub fn toggle(app: &App, rel: &str, path: &str, request: &Request<'_>) -> Value {
    if request.is_get {
        return json!({"result": "failed"});
    }
    let _guard = app.inner.gate.lock().expect("lock");
    match Session::open(app, rel) {
        Ok(mut session) => session.toggle_base(app, path, request.arg(0).unwrap_or(""), request.arg(1)),
        Err(message) => failed(message),
    }
}

/// The standard actions of a settings controller: `get`, `set`, and each grid family.
pub async fn standard(app: &App, request: &Request<'_>, action: &str, rel: &str, name: Option<&str>, grids: &[GridDef]) -> Option<Value> {
    standard_with(app, request, action, rel, name, grids, false).await
}

/// `safe`: `$internalModelUseSafeDelete`.
pub async fn standard_with(app: &App, request: &Request<'_>, action: &str, rel: &str, name: Option<&str>, grids: &[GridDef], safe: bool) -> Option<Value> {
    if let Some(name) = name {
        match action {
            "get" => return Some(get(app, rel, name, request.is_get).await),
            "set" => return Some(set(app, rel, name, request).await),
            _ => {}
        }
    }
    let (verb, noun) = action.split_once('_')?;
    let def = grids.iter().find(|def| def.noun == noun)?;
    Some(match verb {
        "search" => search_sorted(app, rel, def.path, def.fields, def.sort, None, request).await,
        "get" => get_item(app, rel, def.key, def.path, request.arg(0)).await,
        "add" => add(app, rel, def.key, def.path, request, None),
        "set" => set_item(app, rel, def.key, def.path, request, None),
        "del" if safe => del_safe(app, rel, def.path, request),
        "del" => del(app, rel, def.path, request),
        "toggle" => toggle(app, rel, def.path, request),
        _ => return None,
    })
}

/// PHP routes `searchHostOverride` and `search_host_override` to the same action.
pub fn snake(action: &str) -> String {
    let mut out = String::new();
    for ch in action.chars() {
        if ch.is_ascii_uppercase() {
            if !out.is_empty() {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

/// A string field of a JSON object (PHP `getPost('x')` as a string).
pub fn text(map: &Map<String, Value>, key: &str) -> String {
    match map.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}
