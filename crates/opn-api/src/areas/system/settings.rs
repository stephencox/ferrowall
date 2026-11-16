//! System: Settings: Tunables (`Core\Api\TunablesController`), Logging
//! (`Syslog\Api\SettingsController` + `ServiceController`) and Snapshots
//! (`Core\Api\SnapshotsController`).

use axum::response::Response;
use serde_json::{json, Map, Value};

use super::model::{self, Op};
use super::{configd_json, configd_text, configdp, param_text, reply, search_recordset, settings_set, user_exception, value_text};
use crate::areas::Request;
use crate::App;

const TUNABLES: &str = "OPNsense/Core/Tunables.xml";
const SYSLOG: &str = "OPNsense/Syslog/Syslog.xml";

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    let uuid = request.arg(0).unwrap_or("");
    let empty = json!({});
    let body = request.body.unwrap_or(&empty);
    let post = !request.is_get;
    let value = match (request.module, request.controller, request.action) {
        ("core", "tunables", "search_item") => {
            let current = configd_json(app, "system sysctl gather").await.unwrap_or_else(|| json!({}));
            let defaults = configd_json(app, "system sysctl defaults").await.unwrap_or_else(|| json!({}));
            let mut rows = tunable_rows(app, &current, &defaults);
            // searchBase("item", null, "sysctl"): no item has a `sysctl` field, so
            // `sortedBy()` ksorts on the bare item key (uuid or md5) with
            // SORT_NATURAL | SORT_FLAG_CASE.
            rows.sort_by(|left, right| strnatcasecmp(&left.get("uuid").map(value_text).unwrap_or_default(), &right.get("uuid").map(value_text).unwrap_or_default()));
            model::page(request, rows, None)
        }
        ("core", "tunables", "get") if request.args.is_empty() => {
            // getAction: every item as the grid builds it (static defaults keyed by md5).
            let current = configd_json(app, "system sysctl gather").await.unwrap_or_else(|| json!({}));
            let defaults = configd_json(app, "system sysctl defaults").await.unwrap_or_else(|| json!({}));
            let mut items = serde_json::Map::new();
            for row in tunable_rows(app, &current, &defaults) {
                let uuid = row.get("uuid").map(value_text).unwrap_or_default();
                let fields: serde_json::Map<String, Value> =
                    ["tunable", "value", "descr", "default_value", "type"].iter().map(|key| (key.to_string(), row.get(*key).cloned().unwrap_or_else(|| json!("")))).collect();
                items.insert(uuid, Value::Object(fields));
            }
            json!({"sysctl": {"item": if items.is_empty() { json!([]) } else { Value::Object(items) }}})
        }
        ("core", "tunables", "get_item") => {
            let current = configd_json(app, "system sysctl gather").await.unwrap_or_else(|| json!({}));
            let defaults = configd_json(app, "system sysctl defaults").await.unwrap_or_else(|| json!({}));
            let rows = tunable_rows(app, &current, &defaults);
            match rows.into_iter().find(|row| row.get("uuid").map(value_text).as_deref() == Some(uuid)).filter(|_| !uuid.is_empty() && !is_uuid(uuid)) {
                // A static default (md5 key): presented as a new item holding its values.
                Some(row) => {
                    let mut fresh = model::get_item(app, TUNABLES, "item", "sysctl", None);
                    for key in ["tunable", "value", "descr", "default_value", "type"] {
                        fresh["sysctl"][key] = row.get(key).cloned().unwrap_or_else(|| json!(""));
                    }
                    fresh
                }
                None => model::get_item(app, TUNABLES, "item", "sysctl", request.arg(0)),
            }
        }
        ("core", "tunables", "set_item") if post => {
            let target = if is_uuid(uuid) { uuid.to_string() } else { fresh_uuid(TUNABLES, "item") };
            model::mutate(app, TUNABLES, "item", "sysctl", Op::Set(&target, body))
        }
        ("core", "tunables", "add_item") if post => model::mutate(app, TUNABLES, "item", "sysctl", Op::Add(body)),
        ("core", "tunables", "del_item") if post => model::mutate(app, TUNABLES, "item", "", Op::Del(uuid)),
        ("core", "tunables", "reconfigure") => {
            if post {
                let login = configd_text(app, &configdp("service restart", &["login"])).await.trim().to_lowercase();
                let sysctl = configd_text(app, &configdp("service restart", &["sysctl"])).await.trim().to_lowercase();
                json!({"status": if login == "ok" && sysctl == "ok" { "ok" } else { "failed" }})
            } else {
                json!({"status": "failed"})
            }
        }
        ("core", "tunables", "reset") => {
            if post { reset_tunables(app) } else { json!({"status": "failed"}) }
        }
        ("syslog", "settings", "get") => model::get_container(app, SYSLOG, "syslog"),
        ("syslog", "settings", "set") => settings_set(app, request, SYSLOG, "syslog"),
        ("syslog", "settings", "search_destinations") => model::search(app, request, SYSLOG, "destinations.destination", Some("description"), None, None),
        ("syslog", "settings", "get_destination") => model::get_item(app, SYSLOG, "destinations.destination", "destination", request.arg(0)),
        ("syslog", "settings", "set_destination") if post => model::mutate(app, SYSLOG, "destinations.destination", "destination", Op::Set(uuid, body)),
        ("syslog", "settings", "add_destination") if post => model::mutate(app, SYSLOG, "destinations.destination", "destination", Op::Add(body)),
        ("syslog", "settings", "del_destination") if post => model::mutate(app, SYSLOG, "destinations.destination", "", Op::Del(uuid)),
        ("syslog", "settings", "toggle_destination") if post => model::mutate(app, SYSLOG, "destinations.destination", "", Op::Toggle(uuid, request.arg(1), "enabled")),
        ("syslog", "service", "status") => syslog_status(app).await,
        ("syslog", "service", "reconfigure") => {
            if !post {
                return Some(reply(json!({"status": "failed"})));
            }
            // ApiMutableServiceControllerBase::reconfigureAction, no forced restart.
            let enabled = syslog_enabled(app);
            if !enabled {
                configd_text(app, "'syslog' stop").await;
            }
            let rendered = configd_text(app, &configdp("template reload", &["OPNsense/Syslog"])).await;
            if rendered.trim() != "OK" {
                return Some(reply(user_exception("Template generation failed for internal service \"syslog\". See backend log for details.", "Configuration exception")));
            }
            if enabled {
                if syslog_status(app).await["status"] != "running" {
                    configd_text(app, "'syslog' start").await;
                } else {
                    configd_text(app, "'syslog' reload").await;
                }
            }
            json!({"status": "ok"})
        }
        ("syslog", "service", action @ ("start" | "stop" | "restart")) => {
            if post {
                let text = configd_text(app, &format!("'syslog' {action}")).await;
                json!({"response": text})
            } else {
                json!({"response": []})
            }
        }
        ("syslog", "service", "reset") => {
            if post && configd_text(app, "syslog reset").await.trim() == "OK" {
                json!({"status": "ok"})
            } else {
                json!({"status": "failed"})
            }
        }
        ("syslog", "service", "stats") => {
            let stats = configd_text(app, "syslog stats").await;
            let destinations = crate::load_config(app).map(|document| syslog_destinations(&document)).unwrap_or_default();
            syslog_stats(request, &stats, &destinations)
        }
        ("core", "snapshots", action) => return snapshots(app, request, action).await.map(reply),
        _ => return None,
    };
    Some(reply(value))
}

/// PHP's `strnatcasecmp()` (`strnatcmp_ex` with case folding): leading zeros
/// are skipped, digit runs compare by length then value, or digit by digit
/// when one starts with `0`.
fn strnatcasecmp(left: &str, right: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (a, b) = (left.as_bytes(), right.as_bytes());
    if a.is_empty() || b.is_empty() {
        return a.len().cmp(&b.len());
    }
    let digit = |bytes: &[u8], at: usize| at < bytes.len() && bytes[at].is_ascii_digit();
    let (mut i, mut j) = (0usize, 0usize);
    while a[i] == b'0' && digit(a, i + 1) {
        i += 1;
    }
    while b[j] == b'0' && digit(b, j + 1) {
        j += 1;
    }
    loop {
        while i < a.len() && a[i].is_ascii_whitespace() {
            i += 1;
        }
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        let (mut ca, mut cb) = (a.get(i).copied().unwrap_or(0), b.get(j).copied().unwrap_or(0));
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let fractional = ca == b'0' || cb == b'0';
            let mut bias = Ordering::Equal;
            let result = loop {
                let (da, db) = (digit(a, i), digit(b, j));
                if !da && !db {
                    break if fractional { Ordering::Equal } else { bias };
                }
                if !da {
                    break Ordering::Less;
                }
                if !db {
                    break Ordering::Greater;
                }
                let order = a[i].cmp(&b[j]);
                if order != Ordering::Equal {
                    if fractional {
                        break order;
                    }
                    if bias == Ordering::Equal {
                        bias = order;
                    }
                }
                i += 1;
                j += 1;
            };
            if result != Ordering::Equal {
                return result;
            }
            match (i >= a.len(), j >= b.len()) {
                (true, true) => return Ordering::Equal,
                (true, false) => return Ordering::Less,
                (false, true) => return Ordering::Greater,
                _ => {
                    ca = a[i];
                    cb = b[j];
                }
            }
        }
        let order = ca.to_ascii_uppercase().cmp(&cb.to_ascii_uppercase());
        if order != Ordering::Equal {
            return order;
        }
        i += 1;
        j += 1;
        match (i >= a.len(), j >= b.len()) {
            (true, true) => return Ordering::Equal,
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
    }
}

/// `TunableField::getStaticChildren()` keys: md5 of each default not stored.
pub async fn tunable_static_keys(app: &App) -> Vec<String> {
    let current = configd_json(app, "system sysctl gather").await.unwrap_or_else(|| json!({}));
    let defaults = configd_json(app, "system sysctl defaults").await.unwrap_or_else(|| json!({}));
    tunable_rows(app, &current, &defaults).into_iter().map(|row| row.get("uuid").map(value_text).unwrap_or_default()).filter(|uuid| !is_uuid(uuid)).collect()
}

fn is_uuid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5
}

fn fresh_uuid(model_rel: &str, items: &str) -> String {
    crate::load_feature(model_rel).ok().and_then(|model| model.new_item(items).ok()).map(|(uuid, _)| uuid).unwrap_or_default()
}

/// `searchBase("item")` over `TunableField`: stored items enriched from
/// `sysctl gather`/`defaults`, plus the defaults not stored (keyed md5(name)).
fn tunable_rows(app: &App, current: &Value, defaults: &Value) -> Vec<Map<String, Value>> {
    let Ok(loaded) = model::Loaded::open(app, TUNABLES) else { return Vec::new() };
    let context = model::Context::from_document(&loaded.real);
    let mut rows = model::rows(&loaded.model, &loaded.view, "item", &context);
    let mut hidden: Vec<String> = Vec::new();
    let pick = |source: &Value, key: &str, field: &str| source.get(key).and_then(|item| item.get(field)).map(value_text).unwrap_or_default();
    for row in &mut rows {
        if row.get("value").map(value_text).as_deref() == Some("default") {
            row.insert("value".into(), json!(""));
        }
        let tunable = row.get("tunable").map(value_text).unwrap_or_default();
        for (field, source_field) in [("type", "type"), ("descr", "description")] {
            if row.get(field).map(value_text).unwrap_or_default().is_empty() {
                let value = pick(current, &tunable, source_field);
                let value = if value.is_empty() { pick(defaults, &tunable, source_field) } else { value };
                row.insert(field.into(), json!(value));
            }
        }
        if defaults.get(&tunable).is_some() {
            row.insert("default_value".into(), json!(pick(defaults, &tunable, "default")));
            hidden.push(tunable);
        }
    }
    if let Some(map) = defaults.as_object() {
        for (key, item) in map {
            if hidden.contains(key) || item.get("optional").is_some_and(|value| !matches!(value, Value::Null | Value::Bool(false))) {
                continue;
            }
            let fill = |field: &str, fallback: &str| {
                let own = item.get(field).map(value_text).unwrap_or_default();
                if own.is_empty() && current.get(key).is_some() { pick(current, key, fallback) } else { own }
            };
            let mut row = Map::new();
            row.insert("uuid".into(), json!(md5_hex(key.as_bytes())));
            row.insert("tunable".into(), json!(key));
            row.insert("value".into(), json!(fill("value", "value")));
            row.insert("descr".into(), json!(fill("description", "description")));
            row.insert("default_value".into(), json!(item.get("default").map(value_text).unwrap_or_default()));
            row.insert("type".into(), json!(fill("type", "type")));
            rows.push(row);
        }
    }
    rows
}

/// `resetAction`: the `<sysctl>` items of the factory config replace the current ones.
fn reset_tunables(app: &App) -> Value {
    let path = std::path::Path::new("/usr/local/etc/config.xml");
    let Ok(factory) = opn_model::Document::load_file(path) else {
        return json!({"status": "no_default"});
    };
    let items: Vec<opn_model::Element> = factory.root.child("sysctl").map(|sysctl| sysctl.children_named("item").cloned().collect()).unwrap_or_default();
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else { return json!({"status": "failed"}) };
    let sysctl = document.root.child_mut("sysctl");
    sysctl.retain_elements(|element| element.name != "item");
    for item in items {
        let slot = sysctl.append_element("item");
        *slot = item;
        if slot.attr("uuid").is_none() {
            slot.set_attr("uuid", fresh_uuid(TUNABLES, "item"));
        }
    }
    match crate::store_config(app, &document) {
        Ok(()) => json!({"status": "ok"}),
        Err(_) => json!({"status": "failed"}),
    }
}

fn syslog_enabled(app: &App) -> bool {
    let value = crate::load_config(app).ok().and_then(|document| {
        document.root.child("OPNsense").and_then(|node| node.child("Syslog")).and_then(|node| node.child("general")).and_then(|node| node.child("enabled")).map(|node| node.text())
    });
    value.as_deref() != Some("0")
}

/// `statusAction` of the service controller.
async fn syslog_status(app: &App) -> Value {
    let response = configd_text(app, "'syslog' status").await;
    let enabled = syslog_enabled(app);
    let status = if response.find("not running").is_some_and(|at| at > 0) {
        if enabled { "stopped" } else { "disabled" }
    } else if response.find("is running").is_some_and(|at| at > 0) {
        "running"
    } else if !enabled {
        "disabled"
    } else {
        "unknown"
    };
    json!({"status": status, "widget": {"caption_restart": "Restart", "caption_start": "Start", "caption_stop": "Stop"}})
}

fn syslog_destinations(document: &opn_model::Document) -> Vec<(String, String)> {
    document
        .root
        .child("OPNsense")
        .and_then(|node| node.child("Syslog"))
        .and_then(|node| node.child("destinations"))
        .map(|node| node.children_named("destination").map(|dest| (format!("d_{}", dest.attr("uuid").unwrap_or("").replace('-', "")), dest.child("description").map(|d| d.text()).unwrap_or_default())).collect())
        .unwrap_or_default()
}

/// `statsAction`: `syslog stats` as `;` separated rows keyed by md5(line).
fn syslog_stats(request: &Request<'_>, stats: &str, destinations: &[(String, String)]) -> Value {
    let mut fields: Vec<String> = Vec::new();
    let mut records: Vec<(String, Map<String, Value>)> = Vec::new();
    for line in stats.trim().split('\n') {
        let parts: Vec<&str> = line.split(';').collect();
        if fields.is_empty() {
            fields = parts.iter().map(|part| part.to_string()).collect();
            continue;
        }
        let mut record = Map::new();
        record.insert("Description".into(), json!(""));
        for (index, field) in fields.iter().enumerate() {
            record.insert(field.clone(), json!(parts.get(index).copied().unwrap_or("")));
        }
        let source = record.get("SourceId").map(value_text).unwrap_or_default();
        if !source.is_empty() {
            let id = source.split('#').next().unwrap_or("");
            if let Some((_, descr)) = destinations.iter().find(|(key, _)| key == id) {
                record.insert("Description".into(), json!(descr));
            }
        }
        records.push((md5_hex(line.as_bytes()), record));
    }
    let per_page = super::param_int(request, "rowCount", 9999);
    let current = super::param_int(request, "current", 1);
    let phrase = param_text(request, "searchPhrase").unwrap_or_default();
    let keys: Vec<&(String, Map<String, Value>)> = records.iter().filter(|(_, record)| phrase.is_empty() || record.values().any(|value| value_text(value).contains(&phrase))).collect();
    let total = keys.len();
    let offset = ((current - 1) * per_page).max(0) as usize;
    let mut rows: Vec<Value> = keys
        .into_iter()
        .skip(offset)
        .take(per_page.max(0) as usize)
        .map(|(key, record)| {
            let mut item = Map::new();
            item.insert("#".into(), json!(key));
            item.extend(record.clone());
            Value::Object(item)
        })
        .collect();
    if let Some(Value::Object(sort)) = super::param(request, "sort") {
        if let Some((key, order)) = sort.iter().next() {
            let ascending = order.as_str() == Some("asc");
            rows.sort_by(|a, b| {
                let left = a.get(key).map(value_text).unwrap_or_default();
                let right = b.get(key).map(value_text).unwrap_or_default();
                let order = left.cmp(&right);
                if ascending { order } else { order.reverse() }
            });
        }
    }
    json!({"total": total, "rowCount": per_page, "current": current, "rows": rows})
}

/// `SnapshotsController`: boot environments through `zfs snapshot *`, notes in `/conf/snapshots/<uuid>.json`.
async fn snapshots(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    let post = !request.is_get;
    let uuid = request.arg(0).unwrap_or("");
    let notes = app.inner.config_path.parent().map(|dir| dir.join("snapshots")).unwrap_or_default();
    let list = || async { configd_json(app, "zfs snapshot list").await.and_then(|value| value.as_array().cloned()).unwrap_or_default() };
    let find = |list: &[Value], field: &str, value: &str| list.iter().find(|record| record.get(field).map(value_text).as_deref() == Some(value)).cloned();
    let valid = |name: &str| name != "." && name != ".." && !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    let write_note = |uuid: &str, note: &str| {
        let _ = std::fs::create_dir_all(&notes);
        let note: String = note.chars().take(8192).collect();
        let _ = std::fs::write(notes.join(format!("{uuid}.json")), json!({"note": note}).to_string());
    };
    let read_note = |uuid: &str| std::fs::read_to_string(notes.join(format!("{uuid}.json"))).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok()).unwrap_or_else(|| json!({"note": ""}));
    let field = |name: &str| request.body.and_then(|body| body.get(name)).map(value_text);
    let value = match action {
        "is_supported" => {
            let result = configd_json(app, "zfs snapshot supported").await;
            json!({"supported": result.is_some_and(|value| value.get("status").map(value_text).as_deref() == Some("OK"))})
        }
        "search" => search_recordset(request, list().await, None, None),
        "get" => {
            let all = list().await;
            match find(&all, "uuid", uuid).filter(|_| !uuid.is_empty()) {
                Some(record) => {
                    let mut merged = read_note(uuid);
                    if let (Some(target), Some(source)) = (merged.as_object_mut(), record.as_object()) {
                        target.extend(source.clone());
                    }
                    merged
                }
                None => json!({"name": chrono_name(), "uuid": ""}),
            }
        }
        "set" => {
            let Some(name) = field("name").filter(|_| post) else { return Some(json!({"status": "failed"})) };
            let all = list().await;
            let current = find(&all, "uuid", uuid);
            let taken = find(&all, "name", &name);
            if current.is_some() {
                write_note(uuid, &field("note").unwrap_or_default());
            }
            match (&current, &taken) {
                (Some(be), _) if be.get("name").map(value_text).as_deref() == Some(name.as_str()) => json!({"status": "ok"}),
                (Some(be), None) if valid(&name) => configd_json(app, &configdp("zfs snapshot rename", &[&be.get("name").map(value_text).unwrap_or_default(), &name])).await.unwrap_or(Value::Null),
                _ => {
                    let message = if taken.is_some() {
                        "A snapshot already exists by this name"
                    } else if !valid(&name) {
                        "Invalid name specified"
                    } else {
                        "Snapshot not found"
                    };
                    json!({"status": "failed", "validations": {"name": message}})
                }
            }
        }
        "add" => {
            if !post {
                return Some(json!({"status": "failed"}));
            }
            let source = field("uuid").unwrap_or_default();
            let name = field("name").unwrap_or_default();
            let all = list().await;
            let mut message = if find(&all, "name", &name).is_some() {
                Some("A snapshot already exists by this name")
            } else if !valid(&name) {
                Some("Invalid name specified")
            } else {
                None
            };
            let mut results = Value::Null;
            if !source.is_empty() && message.is_none() {
                match find(&all, "uuid", &source) {
                    None => message = Some("Snapshot not found"),
                    Some(be) => results = configd_json(app, &configdp("zfs snapshot clone", &[&be.get("name").map(value_text).unwrap_or_default(), &name])).await.unwrap_or(Value::Null),
                }
            } else if message.is_none() {
                results = json!(configd_text(app, &configdp("zfs snapshot create", &[&name])).await);
            }
            match message {
                Some(message) => json!({"status": "failed", "validations": {"name": message}}),
                None => {
                    if let Some(created) = find(&list().await, "name", &name) {
                        let id = created.get("uuid").map(value_text).unwrap_or_default();
                        if !id.is_empty() {
                            write_note(&id, &field("note").unwrap_or_default());
                        }
                    }
                    results
                }
            }
        }
        "del" => {
            if !post {
                return Some(json!({"status": "failed"}));
            }
            let all = list().await;
            match find(&all, "uuid", uuid) {
                None => user_exception("Snapshot not found", "Snapshots"),
                Some(be) if be.get("active").map(value_text).as_deref() != Some("-") => user_exception("Cannot delete active snapshot", "Snapshots"),
                Some(be) => {
                    let _ = std::fs::remove_file(notes.join(format!("{uuid}.json")));
                    configd_json(app, &configdp("zfs snapshot destroy", &[&be.get("name").map(value_text).unwrap_or_default()])).await.unwrap_or(Value::Null)
                }
            }
        }
        "activate" => {
            if !post {
                return Some(json!({"status": "failed"}));
            }
            match find(&list().await, "uuid", uuid) {
                None => user_exception("Snapshot not found", "Snapshots"),
                Some(be) => configd_json(app, &configdp("zfs snapshot activate", &[&be.get("name").map(value_text).unwrap_or_default()])).await.unwrap_or(Value::Null),
            }
        }
        _ => return None,
    };
    Some(value)
}

/// `date('YmdHis')` in local time (the guest runs UTC unless set otherwise).
fn chrono_name() -> String {
    let output = std::process::Command::new("date").arg("+%Y%m%d%H%M%S").output().ok().map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string());
    output.filter(|text| text.len() == 14).unwrap_or_else(|| "19700101000000".into())
}

/// MD5 (RFC 1321), for PHP's `md5()` keys.
pub(crate) fn md5_hex(input: &[u8]) -> String {
    const S: [u32; 64] = [7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32).collect();
    let mut message = input.to_vec();
    let bits = (input.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bits.to_le_bytes());
    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    for chunk in message.chunks(64) {
        let m: Vec<u32> = chunk.chunks(4).map(|word| u32::from_le_bytes([word[0], word[1], word[2], word[3]])).collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    [a0, b0, c0, d0].iter().flat_map(|word| word.to_le_bytes()).map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::system::testing::app_with;
    use crate::tests::{fake_configd, send};

    fn reply(event: &str) -> &'static str {
        match event {
            "system sysctl gather" => r#"{"net.inet.ip.forwarding":{"value":"1","type":"w","description":"Enable IP forwarding"}}"#,
            "system sysctl defaults" => r#"{"net.inet.ip.forwarding":{"default":"1"},"kern.randompid":{"default":"1","description":"Random PID"}}"#,
            "syslog stats" => "SourceName;SourceId;SourceInstance;State;Type;Number\ndst;d_11112222333344445555666677778888#0;;a;processed;12",
            "service restart 'login'" | "service restart 'sysctl'" => "OK\n",
            "zfs snapshot list" => r#"[{"uuid":"u1","name":"default","active":"NR"},{"uuid":"u2","name":"old","active":"-"}]"#,
            "zfs snapshot supported" => r#"{"status":"OK"}"#,
            _ => r#"{"status":"ok"}"#,
        }
    }

    #[test]
    fn md5_matches_php() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"The quick brown fox jumps over the lazy dog"), "9e107d9d372bb6826bd81d3542a419d6");
    }

    #[test]
    fn php_natural_order_of_item_keys() {
        // the item order the 26.7 guest's tunables search returned (58 stored items)
        let php: Vec<String> = serde_json::from_str(include_str!("../../../testdata/system/tunables-search-order.json")).unwrap();
        let mut sorted = php.clone();
        sorted.reverse();
        sorted.sort_by(|a, b| strnatcasecmp(a, b));
        assert_eq!(sorted, php);
        assert_eq!(strnatcasecmp("a10", "a9"), std::cmp::Ordering::Greater);
        assert_eq!(strnatcasecmp("5d3c-x", "50ab-y"), std::cmp::Ordering::Less);
        assert_eq!(strnatcasecmp("ABC", "abc"), std::cmp::Ordering::Equal);
    }

    #[tokio::test]
    async fn tunables_merge_defaults_and_snapshots_guard_the_active_one() {
        let (socket, seen, thread) = fake_configd(reply, 9);
        let config = r#"<opnsense><sysctl version="1.0.1"><item uuid="11111111-2222-4333-8444-555555555555"><tunable>net.inet.ip.forwarding</tunable><value>default</value><descr/></item></sysctl><OPNsense><Syslog version="1.0.2"><general><enabled>1</enabled></general><destinations><destination uuid="11112222-3333-4444-5555-666677778888"><enabled>1</enabled><description>remote</description></destination></destinations></Syslog></OPNsense></opnsense>"#;
        let (app, dir) = app_with(config, socket);
        let found = send(&app, "POST", "/api/core/tunables/search_item", r#"{"current":1,"rowCount":-1}"#).await;
        let rows = found["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 2, "{found}");
        let stored = rows.iter().find(|row| row["tunable"] == "net.inet.ip.forwarding").unwrap();
        assert_eq!(stored["value"], "", "'default' reads as empty");
        assert_eq!(stored["descr"], "Enable IP forwarding");
        assert_eq!(stored["default_value"], "1");
        let static_row = rows.iter().find(|row| row["tunable"] == "kern.randompid").unwrap();
        assert_eq!(static_row["uuid"], md5_hex(b"kern.randompid"));
        let applied = send(&app, "POST", "/api/core/tunables/reconfigure", "{}").await;
        assert_eq!(applied, json!({"status": "ok"}));
        let stats = send(&app, "POST", "/api/syslog/service/stats", "{}").await;
        assert_eq!(stats["rows"][0]["Description"], "remote");
        let active = send(&app, "POST", "/api/core/snapshots/del/u1", "{}").await;
        assert_eq!(active["errorMessage"], "Cannot delete active snapshot");
        assert_eq!(send(&app, "GET", "/api/core/snapshots/is_supported", "").await, json!({"supported": true}));
        thread.join().unwrap();
        let events = seen.lock().unwrap().clone();
        assert!(events.contains(&"service restart 'login'".to_string()) && events.contains(&"service restart 'sysctl'".to_string()), "{events:?}");
        assert!(!events.iter().any(|event| event.starts_with("zfs snapshot destroy")));
        let _ = std::fs::remove_dir_all(dir);
    }
}
