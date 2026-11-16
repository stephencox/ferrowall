//! `OPNsense\IDS\Api`: SettingsController (general, installed rules,
//! rulesets, user rules, policies, policy rules) and ServiceController.

use serde_json::{json, Map, Value};

use super::ctl::{self, sorted, GridDef};
use super::mvc::{item_leaf, set_item_leaf, Ctx, Session};
use super::service::{self, run};
use super::{configdp, service_action};
use crate::areas::Request;
use crate::App;

pub const MODEL: &str = "OPNsense/IDS/IDS.xml";

const GRIDS: &[GridDef] = &[
    sorted("user_rule", "rule", "userDefinedRules.rule", "description"),
    sorted("policy", "policy", "policies.policy", "description"),
    sorted("policy_rule", "rule", "rules.rule", "sid"),
];

pub async fn answer(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    match request.controller {
        "settings" => settings(app, request, action).await,
        "service" => service_controller(app, request, action).await,
        _ => None,
    }
}

async fn configd_json(app: &App, event: &str) -> Value {
    serde_json::from_str(run(app, event).await.trim()).unwrap_or(Value::Null)
}

async fn settings(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    Some(match action {
        "get" => {
            if !request.is_get {
                return Some(json!([]));
            }
            let Ok(session) = Session::open(app, MODEL) else { return Some(json!([])) };
            let mut ctx = Ctx::new(&session.doc);
            ctx.prefetch(app, &session.mvc).await;
            json!({"ids": {"general": session.nodes_at(&ctx, "general")}})
        }
        "set" => ctl::set(app, MODEL, "ids", request).await,
        "search_installed_rules" => search_installed_rules(app, request).await,
        "get_rule_info" => rule_info(app, request.arg(0).unwrap_or(""), false).await,
        "list_rule_metadata" => {
            let mut data = configd_json(app, "ids list rulemetadata").await;
            // PHP `$data != null`: an empty array counts as null too.
            let Some(map) = data.as_object_mut().filter(|map| !map.is_empty()) else { return Some(json!([])) };
            let mut matched = vec![json!("__manual__")];
            if let Ok(session) = Session::open(app, MODEL) {
                for policy in session.items("policies.policy") {
                    let description = item_leaf(&policy, "description");
                    if !super::mvc::php_empty(&item_leaf(&policy, "enabled")) && !description.is_empty() {
                        matched.push(json!(description));
                    }
                }
            }
            map.insert("matched_policy".into(), json!(matched));
            data
        }
        "list_rulesets" => super::mvc::search_recordset(installable(app).await, &ctl::params(request), Some("description")),
        "get_ruleset" => {
            let id = request.arg(0).unwrap_or("");
            installable(app).await.into_iter().find(|rule| rule["filename"] == id).unwrap_or(json!([]))
        }
        "set_ruleset" => set_ruleset(app, request).await,
        "toggle_ruleset" => toggle_ruleset(app, request).await,
        "get_rulesetproperties" => ruleset_properties(app).await,
        "set_rulesetproperties" => set_ruleset_properties(app, request).await,
        "toggle_rule" => toggle_rule(app, request.is_get, request.arg(0).unwrap_or(""), request.arg(1)).await,
        "set_rule" => set_rule(app, request).await,
        "check_policy_rule" => {
            let count = Session::open(app, MODEL).map(|session| session.items("rules.rule").len()).unwrap_or(0);
            if count > 100 {
                json!({"status": "warning", "count": count, "message": "We strongly advise to use policies instead of single rule based changes to limit the size of the configuration. A list of all manual changes can be revised in the policy editor (available <a href='/ui/ids/policy#rules'> here </a>)"})
            } else {
                json!({"status": "ok", "count": count})
            }
        }
        _ => return ctl::standard(app, request, action, MODEL, None, GRIDS).await,
    })
}

/// The `rules.rule` override for a sid: (enabled, action) when present.
fn rule_override(session: &Session, sid: &str) -> Option<(String, String)> {
    if sid.is_empty() {
        return None;
    }
    session.items("rules.rule").into_iter().find(|item| item_leaf(item, "sid") == sid).map(|item| (item_leaf(&item, "enabled"), item_leaf(&item, "action")))
}

/// The `action` option list of the rule template, as getNodeData().
async fn action_options(app: &App, session: &Session) -> Value {
    let mut ctx = Ctx::new(&session.doc);
    ctx.prefetch(app, &session.mvc).await;
    session.get_base(&ctx, "rule", "rules.rule", None).pointer("/rule/action").cloned().unwrap_or(json!({}))
}

fn json_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

async fn search_installed_rules(app: &App, request: &Request<'_>) -> Value {
    if request.is_get {
        return json!([]);
    }
    let body = request.body.and_then(Value::as_object).cloned().unwrap_or_default();
    let per_page = body.get("rowCount").map(json_text).and_then(|text| text.parse::<i64>().ok()).unwrap_or(9999);
    let current = body.get("current").map(json_text).and_then(|text| text.parse::<i64>().ok()).unwrap_or(1);
    let sanitize = |text: &str| text.chars().filter(|ch| ch.is_alphanumeric() || " ,._-:/*@".contains(*ch)).collect::<String>();
    let sort = match body.get("sort").and_then(Value::as_object).filter(|map| !map.is_empty()) {
        Some(map) => {
            let order = if map.values().next().and_then(Value::as_str) == Some("desc") { "desc" } else { "asc" };
            map.keys().map(|key| format!("{} {order} ", sanitize(key))).collect::<Vec<_>>().join(",")
        }
        None => "sid".to_string(),
    };
    let phrase = body.get("searchPhrase").map(json_text).unwrap_or_default();
    let mut search = if phrase.is_empty() { String::new() } else { format!("msg,source,sid/\"*{}\"", sanitize(&phrase)) };
    for (key, value) in &body {
        if !["current", "rowCount", "sort", "searchPhrase"].contains(&key.as_str()) {
            search.push_str(&format!(" {}/\"{}\" ", key, json_text(value)));
        }
    }
    let limit = per_page.to_string();
    let offset = ((current - 1) * per_page).to_string();
    let mut data = configd_json(app, &configdp("ids query rules", &[&limit, &offset, &search, &sort])).await;
    let Some(rows) = data.get_mut("rows").and_then(Value::as_array_mut) else { return json!([]) };
    if let Ok(session) = Session::open(app, MODEL) {
        let options = action_options(app, &session).await;
        for row in rows.iter_mut() {
            let sid = json_text(&row["sid"]);
            let (enabled, action) = match rule_override(&session, &sid) {
                Some((enabled, action)) => (json!(enabled), action),
                None => (row["enabled"].clone(), json_text(&row["action"])),
            };
            let label = options.get(&action).and_then(|option| option.get("value")).and_then(Value::as_str).map(String::from).unwrap_or(action);
            row["enabled"] = enabled;
            row["action"] = json!(label.to_lowercase());
        }
    }
    let count = rows.len();
    json!({"rows": data["rows"], "rowCount": count, "total": data["total_rows"], "current": current})
}

async fn rule_info(app: &App, sid: &str, plain: bool) -> Value {
    if sid.is_empty() {
        return json!([]);
    }
    let data = configd_json(app, &configdp("ids query rules", &["1", "0", &format!("sid/{sid}")])).await;
    let Some(mut row) = data.get("rows").and_then(Value::as_array).and_then(|rows| rows.first()).cloned() else { return json!([]) };
    let Ok(session) = Session::open(app, MODEL) else { return row };
    let options = action_options(app, &session).await;
    let (enabled, action) = match rule_override(&session, sid) {
        Some((enabled, action)) => (json!(enabled), action),
        None => (row["enabled"].clone(), json_text(&row["action"])),
    };
    row["enabled"] = enabled;
    if plain {
        row["action"] = json!(action);
    } else {
        let mut list = options.as_object().cloned().unwrap_or_default();
        if list.contains_key(&action) || rule_override(&session, sid).is_some() {
            for (key, option) in list.iter_mut() {
                option["selected"] = json!(i32::from(*key == action));
            }
        }
        row["action"] = Value::Object(list);
    }
    if let Some(reference) = row.get("reference").and_then(Value::as_str).filter(|text| !text.is_empty()).map(String::from) {
        let mut html = String::new();
        for line in reference.split('\n').map(str::trim) {
            let (url, label) = if let Some(rest) = line.strip_prefix("url,") {
                (format!("https://{rest}"), rest.to_string())
            } else if let Some(rest) = line.strip_prefix("cve,") {
                (format!("https://cve.mitre.org/cgi-bin/cvename.cgi?name={rest}"), rest.to_string())
            } else {
                continue;
            };
            html.push_str(&format!("<small><a href=\"{url}\" target=\"_blank\">{label}</a></small><br/>"));
        }
        row["reference_html"] = json!(html);
    }
    row
}

/// `listInstallableRules()`.
async fn installable(app: &App) -> Vec<Value> {
    let data = configd_json(app, "ids list installablerulesets").await;
    let Some(items) = data.get("items").and_then(Value::as_object) else { return Vec::new() };
    let files = Session::open(app, MODEL).map(|session| session.items("files.file")).unwrap_or_default();
    let mut keys: Vec<&String> = items.keys().collect();
    keys.sort();
    keys.into_iter()
        .map(|key| {
            let info = &items[key];
            let filename = json_text(&info["filename"]);
            let url = json_text(&info["documentation_url"]);
            let modified = info.get("modified_local").and_then(Value::as_i64).map(format_date);
            let enabled = files.iter().find(|file| item_leaf(file, "filename") == filename).map(|file| item_leaf(file, "enabled")).unwrap_or_else(|| "0".into());
            json!({
                "description": info["description"],
                "filename": filename,
                "documentation_url": info["documentation_url"],
                "documentation": if url.is_empty() { Value::Null } else { json!(format!("<a href='{url}' target='_new'>{url}</a>")) },
                "modified_local": modified,
                "enabled": enabled,
            })
        })
        .collect()
}

/// `date('Y/m/d G:i', $ts)` in UTC.
fn format_date(timestamp: i64) -> String {
    let days = timestamp.div_euclid(86400);
    let secs = timestamp.rem_euclid(86400);
    let (hour, minute) = (secs / 3600, (secs % 3600) / 60);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}/{month:02}/{day:02} {hour}:{minute:02}")
}

/// `getFileNode($filename)`: the files.file item, created when missing.
fn file_node(session: &mut Session, filename: &str) -> Vec<opn_model::ArrayItem> {
    let mut items = session.items("files.file");
    if !items.iter().any(|item| item_leaf(item, "filename") == filename) {
        if let Some(mut item) = session.new_item("files.file") {
            set_item_leaf(&mut item, "filename", filename);
            items.push(item);
        }
    }
    items
}

async fn set_ruleset(app: &App, request: &Request<'_>) -> Value {
    let filename = request.arg(0).unwrap_or("").to_string();
    if request.is_get {
        return json!({"result": "failed"});
    }
    let data = configd_json(app, "ids list installablerulesets").await;
    if !data.get("items").and_then(Value::as_object).is_some_and(|items| items.contains_key(&filename)) {
        return json!({"result": "failed"});
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut session) = Session::open(app, MODEL) else { return json!({"result": "failed"}) };
    let mut items = file_node(&mut session, &filename);
    let posted = request.body.and_then(Value::as_object).cloned().unwrap_or_default();
    let Some(index) = items.iter().position(|item| item_leaf(item, "filename") == filename) else { return json!({"result": "failed"}) };
    let uuid = items[index].uuid.clone();
    for (key, value) in &posted {
        if key != "filename" && items[index].children.iter().any(|(name, _)| name == key) {
            set_item_leaf(&mut items[index], key, &json_text(value));
        }
    }
    if session.replace("files.file", items).is_err() {
        return json!({"result": "failed"});
    }
    let validations = session.validations_under(&format!("files.file.{uuid}"));
    if !validations.is_empty() {
        return json!({"result": "failed", "validations": validations});
    }
    match session.save(app) {
        Ok(()) => json!({"result": "saved"}),
        Err(message) => json!({"result": "failed", "errorMessage": message}),
    }
}

async fn toggle_ruleset(app: &App, request: &Request<'_>) -> Value {
    if request.is_get {
        return json!({"status": "none"});
    }
    let data = configd_json(app, "ids list installablerulesets").await;
    let known = data.get("items").and_then(Value::as_object).cloned().unwrap_or_default();
    let enabled = request.arg(1);
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut session) = Session::open(app, MODEL) else { return json!({"status": "none"}) };
    let mut status = "none".to_string();
    let mut count = 0;
    for filename in request.arg(0).unwrap_or("").split(',') {
        if !known.contains_key(filename) {
            status = "error".into();
            continue;
        }
        let mut items = file_node(&mut session, filename);
        let Some(item) = items.iter_mut().find(|item| item_leaf(item, "filename") == filename) else { continue };
        let next = match enabled {
            Some(flag @ ("0" | "1")) => flag.to_string(),
            _ if item_leaf(item, "enabled") == "1" => "0".into(),
            _ => "1".into(),
        };
        set_item_leaf(item, "enabled", &next);
        if status != "error" {
            status = next;
        }
        let _ = session.replace("files.file", items);
        count += 1;
    }
    if count > 0 {
        let _ = session.save(app);
    }
    json!({"status": status})
}

async fn ruleset_properties(app: &App) -> Value {
    let data = configd_json(app, "ids list installablerulesets").await;
    let tags = Session::open(app, MODEL).map(|session| session.items("fileTags.tag")).unwrap_or_default();
    let mut properties = Map::new();
    for (key, settings) in data.get("properties").and_then(Value::as_object).cloned().unwrap_or_default() {
        let default = settings.get("default").map(json_text).filter(|text| !text.is_empty()).unwrap_or_default();
        let value = tags.iter().find(|tag| item_leaf(tag, "property") == key).map(|tag| item_leaf(tag, "value")).unwrap_or(default);
        properties.insert(key, json!(value));
    }
    json!({"properties": properties})
}

async fn set_ruleset_properties(app: &App, request: &Request<'_>) -> Value {
    let Some(posted) = request.body.and_then(|body| body.get("properties")).and_then(Value::as_object).filter(|_| !request.is_get).cloned() else {
        return json!({"result": "failed"});
    };
    let data = configd_json(app, "ids list installablerulesets").await;
    let Some(known) = data.get("properties").and_then(Value::as_object).cloned() else { return json!({"result": "failed"}) };
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut session) = Session::open(app, MODEL) else { return json!({"result": "failed"}) };
    let mut items = session.items("fileTags.tag");
    let mut fields = Vec::new();
    for (key, value) in posted {
        if !known.contains_key(&key) {
            continue;
        }
        fields.push(key.clone());
        let index = match items.iter().position(|tag| item_leaf(tag, "property") == key) {
            Some(index) => index,
            None => {
                let Some(item) = session.new_item("fileTags.tag") else { continue };
                items.push(item);
                items.len() - 1
            }
        };
        set_item_leaf(&mut items[index], "property", &key);
        set_item_leaf(&mut items[index], "value", &json_text(&value));
    }
    let _ = session.replace("fileTags.tag", items);
    let validations = session.all_validations();
    if !validations.is_empty() {
        return json!({"result": "failed", "fields": fields, "validations": validations});
    }
    match session.save(app) {
        Ok(()) => json!({"result": "saved"}),
        Err(message) => json!({"result": "failed", "errorMessage": message}),
    }
}

/// `getRule($sid)`: the rules.rule item for a sid, created when missing; returns its index.
fn rule_item(session: &Session, items: &mut Vec<opn_model::ArrayItem>, sid: &str) -> Option<usize> {
    if let Some(index) = items.iter().position(|item| item_leaf(item, "sid") == sid) {
        return Some(index);
    }
    let mut item = session.new_item("rules.rule")?;
    set_item_leaf(&mut item, "sid", sid);
    items.push(item);
    Some(items.len() - 1)
}

async fn toggle_rule(app: &App, is_get: bool, sids: &str, enabled: Option<&str>) -> Value {
    if is_get {
        return json!([]);
    }
    let mut infos = Vec::new();
    for sid in sids.split(',').filter(|sid| !sid.is_empty()) {
        infos.push((sid.to_string(), rule_info(app, sid, false).await));
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut session) = Session::open(app, MODEL) else { return json!([]) };
    let mut items = session.items("rules.rule");
    let mut count = 0;
    for (sid, info) in infos {
        if !info.is_object() {
            continue;
        }
        let mut action = info["action"].as_object().and_then(|map| map.iter().find(|(_, option)| option["selected"] == 1 || option["selected"] == "1").map(|(key, _)| key.clone())).unwrap_or_default();
        let current = json_text(&info["enabled"]);
        let state = match enabled {
            None => if current == "1" { "0" } else { "1" },
            Some("1") => "1",
            Some("alert") => {
                action = "alert".into();
                "1"
            }
            Some("drop") => {
                action = "drop".into();
                "1"
            }
            Some(_) => "0",
        };
        let Some(index) = rule_item(&session, &mut items, &sid) else { continue };
        set_item_leaf(&mut items[index], "enabled", state);
        set_item_leaf(&mut items[index], "action", &action);
        count += 1;
    }
    if count == 0 {
        return json!([]);
    }
    let _ = session.replace("rules.rule", items);
    match session.save(app) {
        Ok(()) => json!({"result": "saved"}),
        Err(message) => json!({"result": "failed", "errorMessage": message}),
    }
}

async fn set_rule(app: &App, request: &Request<'_>) -> Value {
    let sid = request.arg(0).unwrap_or("").to_string();
    let Some(body) = request.body.and_then(Value::as_object).filter(|body| !request.is_get && body.contains_key("action")).cloned() else {
        return json!({"result": "failed"});
    };
    if let Some(enabled) = body.get("enabled") {
        let flag = json_text(enabled);
        toggle_rule(app, false, &sid, Some(flag.as_str())).await;
    }
    let info = rule_info(app, &sid, false).await;
    if !info.is_object() {
        return json!({"result": "failed"});
    }
    let action: String = json_text(&body["action"]).chars().filter(|ch| *ch != '<' && *ch != '>').collect();
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut session) = Session::open(app, MODEL) else { return json!({"result": "failed"}) };
    let mut items = session.items("rules.rule");
    let Some(index) = rule_item(&session, &mut items, &sid) else { return json!({"result": "failed"}) };
    set_item_leaf(&mut items[index], "action", &action);
    let uuid = items[index].uuid.clone();
    let _ = session.replace("rules.rule", items);
    // `BaseModel::validate()` checks the changed fields only: this rule's override.
    let prefix = format!("rules.rule.{uuid}");
    let validations: serde_json::Map<String, Value> =
        session.validations_under(&prefix).into_iter().map(|(key, message)| (if key.is_empty() { prefix.clone() } else { format!("{prefix}.{key}") }, message)).collect();
    if !validations.is_empty() {
        return json!({"result": "failed", "validations": validations});
    }
    match session.save(app) {
        Ok(()) => json!({"result": "saved"}),
        Err(message) => json!({"result": "failed", "errorMessage": message}),
    }
}

async fn service_controller(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    let status_failed = json!({"status": "failed"});
    Some(match action {
        "reconfigure" => {
            if request.is_get {
                return Some(status_failed);
            }
            let ids = service::service("ids")?;
            let run_status = ids.status(app).await;
            let enabled = ids.enabled(app);
            if run_status["status"] == "running" && !enabled {
                run(app, "'ids' stop").await;
            }
            let template = run(app, "template reload OPNsense/IDS").await.trim().to_string();
            let status = if template == "OK" {
                if enabled {
                    let rules = run(app, "ids install rules").await.trim().to_string();
                    if rules == "OK" {
                        let verb = if run_status["status"] == "running" { "restart" } else { "start" };
                        ids.action(app, false, verb).await["response"].clone()
                    } else {
                        json!(format!("error installing ids rules ({rules})"))
                    }
                } else {
                    json!("OK")
                }
            } else {
                json!(format!("error generating ids template ({template})"))
            };
            json!({"status": status})
        }
        "update_rules" => {
            if request.is_get {
                return Some(status_failed);
            }
            if run(app, "template reload OPNsense/IDS").await.trim() != "OK" {
                return Some(json!({"status": "template error"}));
            }
            let event = if request.arg(0).is_some() { "&ids update" } else { "ids update" };
            json!({"status": run(app, event).await})
        }
        "reload_rules" => {
            if request.is_get {
                return Some(status_failed);
            }
            if run(app, "template reload OPNsense/IDS").await.trim() != "OK" {
                return Some(json!({"status": "template error"}));
            }
            json!({"status": run(app, "ids reload").await})
        }
        "query_alerts" => {
            if request.is_get {
                return Some(json!([]));
            }
            let body = request.body.and_then(Value::as_object).cloned().unwrap_or_default();
            let per_page = body.get("rowCount").map(json_text).and_then(|text| text.parse::<i64>().ok()).unwrap_or(9999);
            let current = body.get("current").map(json_text).and_then(|text| text.parse::<i64>().ok()).unwrap_or(1);
            let phrase = body.get("searchPhrase").map(json_text).unwrap_or_default();
            let search = if phrase.is_empty() {
                String::new()
            } else {
                let tag: String = phrase.chars().filter(|ch| ch.is_alphanumeric() || " ,._-:/*@".contains(*ch)).collect();
                format!("alert,alert_action,src_ip,dest_ip/\"*{tag}*\"")
            };
            let fileid = body.get("fileid").map(json_text).filter(|text| !text.is_empty()).map(|text| text.parse::<i64>().unwrap_or(-1).to_string()).unwrap_or_default();
            let limit = per_page.to_string();
            let offset = ((current - 1) * per_page).to_string();
            let mut result = configd_json(app, &configdp("ids query alerts", &[&limit, &offset, &search, &fileid])).await;
            let Some(map) = result.as_object_mut() else { return Some(json!([])) };
            let count = map.get("rows").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
            let total = map.shift_remove("total_rows").unwrap_or(Value::Null);
            map.insert("rowCount".into(), json!(count));
            map.insert("total".into(), total);
            map.insert("current".into(), json!(current));
            result
        }
        "get_alert_info" => {
            let id: String = request.arg(0).unwrap_or("").chars().filter(char::is_ascii_digit).collect();
            let fileid = request.arg(1).unwrap_or("");
            let result = configd_json(app, &configdp("ids query alerts", &["1", "0", &format!("filepos/{id}"), fileid])).await;
            result.get("rows").and_then(Value::as_array).and_then(|rows| rows.first()).cloned().unwrap_or(json!([]))
        }
        "get_alert_logs" => {
            let result = configd_json(app, "ids list alertlogs").await;
            match result.as_array() {
                Some(list) => json!(list
                    .iter()
                    .map(|log| {
                        let mut log = log.clone();
                        if let Some(modified) = log.get("modified").and_then(|value| value.as_i64().or_else(|| value.as_str().and_then(|text| text.parse().ok()))) {
                            log["modified"] = json!(format_date(modified));
                        }
                        log
                    })
                    .collect::<Vec<_>>()),
                None => json!([]),
            }
        }
        "drop_alert_log" => {
            if request.is_get {
                return Some(status_failed);
            }
            let filename = request.body.and_then(|body| body.get("filename")).map(json_text).unwrap_or_default();
            if filename.is_empty() {
                return Some(status_failed);
            }
            let base = filename.rsplit('/').next().unwrap_or("").to_string();
            run(app, &configdp("ids drop alertlog", &[&base])).await;
            json!({"status": "ok"})
        }
        _ => return service_action(app, request, action).await,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn php_date_format() {
        assert_eq!(super::format_date(0), "1970/01/01 0:00");
        assert_eq!(super::format_date(1_763_164_800 + 3600 * 13 + 60 * 5), "2025/11/15 13:05");
    }
}
