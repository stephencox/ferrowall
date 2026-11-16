//! System: Settings: Cron, as the 26.7 `OPNsense\Cron\Api\SettingsController`
//! (an `ApiMutableModelControllerBase` over `jobs.job`) and `ServiceController`.
//! The model is the app's own Cron model (`--model`); `command` is a
//! `ConfigdActionsField` whose options come from `configd actions json`.

use std::collections::BTreeMap;

use axum::response::Response;
use opn_model::{ArrayItem, Bound, Catalog, Document, Model, NodeValue};
use serde_json::{json, Map, Value};

use super::model::{self, Context};
use super::{configd_text, configdp, reply, user_exception, value_text, Request};
use crate::App;

const ITEMS: &str = "jobs.job";

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "cron" {
        return None;
    }
    let post = !request.is_get;
    let uuid = request.arg(0);
    let value = match (request.controller, request.action) {
        ("service", "reconfigure") => {
            if post {
                // PHP ignores the reply of `cron restart`.
                configd_text(app, "cron restart").await;
                json!({"status": "ok"})
            } else {
                json!({"status": "failed"})
            }
        }
        ("settings", "search_jobs" | "searchJobs") => {
            let context = context(app).await;
            let Ok(document) = crate::load_config(app) else {
                return Some(reply(json!({"rows": [], "rowCount": 0, "total": 0, "current": 1})));
            };
            let rows = model::rows(&app.inner.model, &document, ITEMS, &context);
            model::page(request, rows, Some("description"))
        }
        ("settings", "get_job" | "getJob") => get_job(app, uuid, &context(app).await),
        ("settings", "get") => {
            if post {
                json!([])
            } else {
                let context = context(app).await;
                match crate::load_config(app) {
                    Ok(document) => {
                        let bound = app.inner.model.bind(&document);
                        json!({"job": model::php_nodes(&app.inner.model.items, &bound.nodes, &context)})
                    }
                    Err(_) => json!({"job": {}}),
                }
            }
        }
        ("settings", "set") => {
            if !post {
                json!({"result": "failed"})
            } else {
                let posted = request.body.and_then(|body| body.get("job")).and_then(Value::as_object).cloned().unwrap_or_default();
                let catalog = catalog_actions(app).await;
                write(app, |model, document, bound| {
                    let before = bound.clone();
                    Model::apply_map(&model.items, &mut bound.nodes, &posted).map_err(|message| json!({"result": "failed", "errorMessage": message}))?;
                    let validations = changed_issues(model, &before, bound, document, &catalog, "", "job");
                    if validations.is_empty() { Ok(json!({"result": "saved"})) } else { Err(json!({"result": "failed", "validations": validations})) }
                })
            }
        }
        ("settings", "add_job" | "addJob") => {
            let posted = request.body.and_then(|body| body.get("job")).and_then(Value::as_object).cloned();
            match posted.filter(|_| post) {
                None => json!({"result": "failed"}),
                Some(posted) => {
                    let catalog = catalog_actions(app).await;
                    write(app, |model, document, bound| {
                        let before = bound.clone();
                        let (uuid, mut children) = model.new_item(ITEMS).map_err(|_| json!({"result": "failed"}))?;
                        let schema = model.item_schema(ITEMS).map_err(|_| json!({"result": "failed"}))?;
                        Model::apply_map(schema, &mut children, &posted).map_err(|message| json!({"result": "failed", "errorMessage": message}))?;
                        let mut items = model.array(bound, ITEMS).map_err(|_| json!({"result": "failed"}))?.clone();
                        items.push(ArrayItem { uuid: uuid.clone(), children });
                        model.replace_items(bound, ITEMS, items).map_err(|_| json!({"result": "failed"}))?;
                        model.fill_auto_numbers(bound);
                        let prefix = format!("{ITEMS}.{uuid}");
                        let validations = changed_issues(model, &before, bound, document, &catalog, &prefix, "job");
                        if validations.is_empty() { Ok(json!({"result": "saved", "uuid": uuid})) } else { Err(json!({"result": "failed", "validations": validations})) }
                    })
                }
            }
        }
        ("settings", "set_job" | "setJob") => set_job(app, request, uuid).await,
        ("settings", "del_job" | "delJob") => del_job(app, post, uuid.unwrap_or("")).await,
        ("settings", "toggle_job" | "toggleJob") => {
            if !post {
                json!({"result": "failed"})
            } else {
                toggle(app, uuid.unwrap_or(""), request.arg(1))
            }
        }
        _ => return None,
    };
    Some(reply(value))
}

/// `ConfigdActionsField::actionPostLoadingEvent` with the Cron model's filter
/// (`description` matches `/(.){1,255}/`): action name -> description (or
/// the name when there is none), `natcasesort`ed on the label.
pub(super) fn action_options(actions: &Value) -> Vec<(String, String)> {
    let Some(map) = actions.as_object() else { return Vec::new() };
    let mut out: Vec<(String, String)> = map
        .iter()
        .filter_map(|(key, value)| {
            let description = value.get("description");
            if let Some(text) = description {
                // `isset` is false for null; a set value must match the filter.
                if !text.is_null() {
                    // An unanchored `(.){1,255}`: any character but a newline matches.
                    if !value_text(text).chars().any(|c| c != '\n') {
                        return None;
                    }
                }
            }
            let label = description.map(value_text).filter(|text| !text.is_empty()).unwrap_or_else(|| key.clone());
            Some((key.clone(), label))
        })
        .collect();
    out.sort_by(|left, right| crate::natural_cmp(&left.1.to_lowercase(), &right.1.to_lowercase()));
    out
}

async fn actions(app: &App) -> Vec<(String, String)> {
    let text = configd_text(app, "configd actions json").await;
    serde_json::from_str::<Value>(text.trim()).map(|value| action_options(&value)).unwrap_or_default()
}

async fn context(app: &App) -> Context {
    let mut context = crate::load_config(app).map(|document| Context::from_document(&document)).unwrap_or_default();
    context.actions = actions(app).await;
    context
}

/// The known action names for validation. `None` when configd gave no list:
/// PHP then still has its `configdmodelfield.data` cache, so membership is
/// not checked rather than refusing every command.
async fn catalog_actions(app: &App) -> Option<Vec<String>> {
    let names: Vec<String> = actions(app).await.into_iter().map(|(key, _)| key).collect();
    (!names.is_empty()).then_some(names)
}

fn get_job(app: &App, uuid: Option<&str>, context: &Context) -> Value {
    let Ok(document) = crate::load_config(app) else { return json!([]) };
    let model = &app.inner.model;
    let bound = model.bind(&document);
    let Ok(schema) = model.item_schema(ITEMS) else { return json!([]) };
    let children = match uuid {
        Some(uuid) => match model.array(&bound, ITEMS).ok().and_then(|list| list.iter().find(|item| item.uuid == uuid)) {
            Some(item) => item.children.clone(),
            None => return json!([]),
        },
        None => match model.new_item(ITEMS) {
            Ok((_, children)) => children,
            Err(_) => return json!([]),
        },
    };
    json!({"job": model::php_nodes(schema, &children, context)})
}

/// Load, edit, validate and save under the config lock; `Err` is returned as is.
fn write(app: &App, edit: impl FnOnce(&Model, &Document, &mut Bound) -> Result<Value, Value>) -> Value {
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match crate::load_config(app) {
        Ok(document) => document,
        Err(message) => return json!({"result": "failed", "errorMessage": message}),
    };
    let model = &app.inner.model;
    let mut bound = model.bind(&document);
    match edit(model, &document, &mut bound) {
        Ok(result) => {
            model.write(&mut document, &bound);
            match crate::store_config(app, &document) {
                Ok(()) => result,
                Err(message) => json!({"result": "failed", "errorMessage": message}),
            }
        }
        Err(result) => result,
    }
}

fn leaves(nodes: &[(String, NodeValue)], prefix: &str, out: &mut BTreeMap<String, String>) {
    for (name, value) in nodes {
        let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}.{name}") };
        match value {
            NodeValue::Leaf(text) => {
                out.insert(path, text.clone());
            }
            NodeValue::Container(children) => leaves(children, &path, out),
            NodeValue::Array(items) => {
                for item in items {
                    leaves(&item.children, &format!("{path}.{}", item.uuid), out);
                }
            }
        }
    }
}

/// `BaseModel::performValidation()` only checks fields that changed; messages
/// under `prefix` are renamed to `key` (`str_replace($node->__reference, $post_field, ...)`).
fn changed_issues(model: &Model, before: &Bound, after: &Bound, document: &Document, actions: &Option<Vec<String>>, prefix: &str, key: &str) -> BTreeMap<String, Value> {
    let mut old = BTreeMap::new();
    leaves(&before.nodes, "", &mut old);
    let mut new = BTreeMap::new();
    leaves(&after.nodes, "", &mut new);
    let mut catalog = Catalog::from_document(document);
    catalog.configd_actions = actions.clone();
    let mut out = BTreeMap::new();
    for issue in model.validate_with(after, &catalog) {
        if old.get(&issue.reference) == new.get(&issue.reference) {
            continue;
        }
        let name = if prefix.is_empty() {
            format!("{key}.{}", issue.reference)
        } else if let Some(rest) = issue.reference.strip_prefix(prefix) {
            format!("{key}{rest}")
        } else {
            issue.reference.clone()
        };
        out.entry(name).or_insert(Value::String(issue.message));
    }
    out
}

async fn set_job(app: &App, request: &Request<'_>, uuid: Option<&str>) -> Value {
    let posted = request.body.and_then(|body| body.get("job")).and_then(Value::as_object).cloned();
    let (Some(posted), Some(uuid), false) = (posted, uuid, request.is_get) else {
        return json!({"result": "failed"});
    };
    let catalog = catalog_actions(app).await;
    let uuid = uuid.to_string();
    let response = write(app, |model, document, bound| {
        let before = bound.clone();
        let mut items = model.array(bound, ITEMS).map_err(|_| json!({"result": "failed"}))?.clone();
        let schema = model.item_schema(ITEMS).map_err(|_| json!({"result": "failed"}))?;
        let Some(item) = items.iter_mut().find(|item| item.uuid == uuid) else {
            return Err(json!({"result": "failed"}));
        };
        let field = |name: &str| crate::leaf(&item.children, name).to_string();
        let mut validations = BTreeMap::new();
        if field("origin") != "cron" {
            let posted_text = |name: &str| posted.get(name).map(value_text).unwrap_or_default();
            if posted_text("command") != field("command") {
                validations.insert("job.command".to_string(), json!("This item has been created by another service, command and parameter may not be changed."));
            }
            if posted_text("parameters") != field("parameters") {
                validations.insert(
                    "job.parameters".to_string(),
                    json!(format!("This item has been created by another service, command and parameter may not be changed. (was: {})", field("parameters"))),
                );
            }
        }
        Model::apply_map(schema, &mut item.children, &posted).map_err(|message| json!({"result": "failed", "errorMessage": message}))?;
        model.replace_items(bound, ITEMS, items).map_err(|_| json!({"result": "failed"}))?;
        let prefix = format!("{ITEMS}.{uuid}");
        for (key, message) in changed_issues(model, &before, bound, document, &catalog, &prefix, "job") {
            validations.insert(key, message);
        }
        if validations.is_empty() { Ok(json!({"result": "saved"})) } else { Err(json!({"result": "failed", "validations": validations})) }
    });
    response
}

async fn del_job(app: &App, post: bool, uuid: &str) -> Value {
    if uuid.is_empty() {
        return json!({"result": "failed"});
    }
    let node = crate::load_config(app).ok().and_then(|document| {
        let bound = app.inner.model.bind(&document);
        app.inner.model.array(&bound, ITEMS).ok().and_then(|list| list.iter().find(|item| item.uuid == uuid).map(|item| (crate::leaf(&item.children, "origin").to_string(), crate::leaf(&item.children, "command").to_string())))
    });
    let may_delete = match &node {
        Some((origin, _)) if origin == "cron" => true,
        // A missing node reads as null in PHP: `configd lookup ''`.
        other => {
            let command = other.as_ref().map(|(_, command)| command.as_str()).unwrap_or("");
            configd_text(app, &configdp("configd lookup", &[command])).await.trim() != "OK"
        }
    };
    if !may_delete {
        return user_exception("Cannot delete this automatically registered cron job.", "");
    }
    if !post {
        return json!({"result": "failed"});
    }
    let wanted: Vec<String> = uuid.split(',').filter(|id| !id.is_empty()).map(str::to_string).collect();
    let mut result = json!({"result": "failed"});
    let mut changed = false;
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else { return result };
    let model = &app.inner.model;
    let mut bound = model.bind(&document);
    let Ok(mut items) = model.array(&bound, ITEMS).cloned() else { return result };
    for id in &wanted {
        let before = items.len();
        items.retain(|item| &item.uuid != id);
        if items.len() < before {
            changed = true;
            result = json!({"result": "deleted"});
        } else {
            result = json!({"result": "not found"});
        }
    }
    if changed {
        if model.replace_items(&mut bound, ITEMS, items).is_err() {
            return json!({"result": "failed"});
        }
        model.write(&mut document, &bound);
        if let Err(message) = crate::store_config(app, &document) {
            return json!({"result": "failed", "errorMessage": message});
        }
    }
    result
}

/// `toggleBase("jobs.job", $uuids, $enabled)`.
fn toggle(app: &App, uuids: &str, enabled: Option<&str>) -> Value {
    let wanted: Vec<&str> = uuids.split(',').filter(|id| !id.is_empty()).collect();
    if wanted.len() > 1 && enabled.is_none() {
        return user_exception("Toggle with a list of items in only supported for explicit actions [0,1]", "Toggle");
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else { return json!({"result": "failed"}) };
    let model = &app.inner.model;
    let mut bound = model.bind(&document);
    let Ok(mut items) = model.array(&bound, ITEMS).cloned() else { return json!({"result": "failed"}) };
    let mut result = Map::new();
    result.insert("result".into(), json!("failed"));
    for uuid in wanted {
        let Some(item) = items.iter_mut().find(|item| item.uuid == uuid) else { continue };
        let Some((_, NodeValue::Leaf(text))) = item.children.iter_mut().find(|(name, _)| name == "enabled") else { continue };
        result.insert("changed".into(), json!(true));
        match enabled {
            Some(value @ ("0" | "1")) => {
                result.insert("result".into(), json!(if value == "1" { "Enabled" } else { "Disabled" }));
                result.insert("changed".into(), json!(text.as_str() != value));
                *text = value.to_string();
            }
            Some(_) => {
                result.insert("changed".into(), json!(false));
                break;
            }
            None if text == "1" => {
                result.insert("result".into(), json!("Disabled"));
                *text = "0".into();
            }
            None => {
                result.insert("result".into(), json!("Enabled"));
                *text = "1".into();
            }
        }
    }
    if result.get("changed") == Some(&json!(true)) {
        if model.replace_items(&mut bound, ITEMS, items).is_err() {
            return json!({"result": "failed"});
        }
        model.write(&mut document, &bound);
        if let Err(message) = crate::store_config(app, &document) {
            return json!({"result": "failed", "errorMessage": message});
        }
    }
    Value::Object(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{fake_configd, send};

    const ACTIONS: &str = include_str!("../../../testdata/system/configd_actions_json.txt");

    fn reply_for(event: &str) -> &'static str {
        match event {
            "configd actions json" => ACTIONS,
            "configd lookup 'system remote backup'" | "configd lookup 'unbound reload'" => "OK\n",
            "cron restart" => "OK\n",
            _ => "ERR\n",
        }
    }

    fn app(socket: std::path::PathBuf) -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("opn-cron-area-{}", crate::tests::uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.xml");
        std::fs::write(&path, include_str!("../../../../../fixtures/config.xml")).unwrap();
        let model = Model::parse(include_str!("../../../../../fixtures/Cron.xml")).unwrap();
        (App::with_socket(path, model, socket), dir)
    }

    #[test]
    fn options_follow_the_description_filter_and_natcasesort() {
        let options = action_options(&serde_json::from_str(ACTIONS).unwrap());
        assert!(options.iter().any(|(key, label)| key == "system remote backup" && label == "Remote backup"));
        assert!(!options.iter().any(|(key, _)| key == "service reload delay"), "an empty description is filtered out");
        let labels: Vec<String> = options.iter().map(|(_, label)| label.to_lowercase()).collect();
        let mut sorted = labels.clone();
        sorted.sort_by(|a, b| crate::natural_cmp(a, b));
        assert_eq!(labels, sorted);
        assert_eq!(options.first().map(|(key, _)| key.as_str()), Some("firmware auto-update"), "matches PHP's first option");
    }

    #[tokio::test]
    async fn jobs_round_trip_like_the_php_controller() {
        let (socket, seen, _server) = fake_configd(reply_for, 64);
        let (app, dir) = app(socket);

        let fresh = send(&app, "GET", "/api/cron/settings/get_job", "{}").await;
        assert_eq!(fresh["job"]["origin"], "cron");
        assert_eq!(fresh["job"]["command"]["system remote backup"], json!({"value": "Remote backup", "selected": 0}));
        assert!(fresh["job"]["command"].get("").is_none(), "command is required: no blank entry");

        let added = send(&app, "POST", "/api/cron/settings/add_job", r#"{"job":{"minutes":"*/5","command":"system remote backup","description":"agent-f1-test"}}"#).await;
        assert_eq!(added["result"], "saved");
        let uuid = added["uuid"].as_str().unwrap().to_string();

        let bad = send(&app, "POST", "/api/cron/settings/add_job", r#"{"job":{"minutes":"99","command":"no such action","description":"bad"}}"#).await;
        assert_eq!(bad["result"], "failed");
        assert!(bad["validations"]["job.minutes"].as_str().unwrap().contains("0 and 59"));
        assert_eq!(bad["validations"]["job.command"], "Select a command from the list.");

        let found = send(&app, "POST", "/api/cron/settings/search_jobs", r#"{"current":1,"rowCount":-1,"searchPhrase":"agent-f1"}"#).await;
        assert_eq!(found["total"], 1);
        assert_eq!(found["rows"][0]["%command"], "Remote backup");
        assert_eq!(found["rows"][0]["command"], "system remote backup");

        let set = send(&app, "POST", &format!("/api/cron/settings/set_job/{uuid}"), r#"{"job":{"description":"agent-f1-test2"}}"#).await;
        assert_eq!(set, json!({"result": "saved"}));
        let missing = send(&app, "POST", "/api/cron/settings/set_job/00000000-0000-4000-8000-000000000000", r#"{"job":{"description":"x"}}"#).await;
        assert_eq!(missing, json!({"result": "failed"}));

        let off = send(&app, "POST", &format!("/api/cron/settings/toggle_job/{uuid}/0"), "{}").await;
        assert_eq!(off, json!({"result": "Disabled", "changed": true}));
        let again = send(&app, "POST", &format!("/api/cron/settings/toggle_job/{uuid}/0"), "{}").await;
        assert_eq!(again, json!({"result": "Disabled", "changed": false}));
        let flip = send(&app, "POST", &format!("/api/cron/settings/toggle_job/{uuid}"), "{}").await;
        assert_eq!(flip, json!({"result": "Enabled", "changed": true}));

        // A registered job (origin is not cron) whose action exists cannot be deleted
        // nor have its command changed.
        let registered = "22222222-2222-4222-8222-222222222222";
        let stored = send(&app, "GET", &format!("/api/cron/settings/get_job/{registered}"), "{}").await;
        let selected = stored["job"]["command"].as_object().unwrap().iter().find(|(_, item)| item["selected"] == 1).map(|(key, _)| key.clone()).unwrap();
        let locked = send(&app, "POST", &format!("/api/cron/settings/set_job/{registered}"), r#"{"job":{"command":"cron restart","parameters":""}}"#).await;
        assert_eq!(locked["result"], "failed");
        assert!(locked["validations"]["job.command"].as_str().unwrap().contains("created by another service"));
        let denied = send(&app, "POST", &format!("/api/cron/settings/del_job/{registered}"), "{}").await;
        assert_eq!(selected, "unbound reload");
        assert_eq!(denied["errorMessage"], "Cannot delete this automatically registered cron job.");

        let deleted = send(&app, "POST", &format!("/api/cron/settings/del_job/{uuid}"), "{}").await;
        assert_eq!(deleted, json!({"result": "deleted"}));
        let gone = send(&app, "POST", &format!("/api/cron/settings/del_job/{uuid}"), "{}").await;
        assert_eq!(gone, json!({"result": "not found"}));

        assert_eq!(send(&app, "GET", "/api/cron/service/reconfigure", "{}").await, json!({"status": "failed"}));
        assert_eq!(send(&app, "POST", "/api/cron/service/reconfigure", "{}").await, json!({"status": "ok"}));
        let events = seen.lock().unwrap().clone();
        assert!(events.contains(&"cron restart".to_string()), "{events:?}");
        assert!(events.contains(&"configd lookup 'unbound reload'".to_string()), "{events:?}");
        let text = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(!text.contains("agent-f1-test"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
