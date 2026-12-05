//! `IDS/Api/SettingsController.php`: the general settings (`get` answers only `general`),
//! the installed rules through configd's `ids query rules` with the model's adjustments laid
//! over them, a rule's details, the rules' metadata, the installable rulesets and their
//! properties, the rule toggles, and the base's actions over the user defined rules, the
//! policies and the rule adjustments (searched with their rule info).

use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::{param, query, IDS};
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{
    with_context, Edit, Failure, ModelController, Outcome,
};
use crate::base::search_recordset_base::{posted_int, search_recordset_base};
use crate::mvc::response::htmlspecialchars_quotes;
use crate::mvc::router::{required, Call, Endpoints, Reply};
use crate::AppState;
use ferrowall_model::{Config, Context, Error, Model};

/// The base's actions over one array: its path, its post field, and its search's sort.
macro_rules! array_routes {
    ($api:expr, $name:literal, $path:literal, $field:literal, $sort:literal) => {
        $api.route("ids", "settings", concat!("search_", $name), |call| {
            Box::pin(IDS.search_base(call, $path, None, Some($sort)))
        });
        $api.route("ids", "settings", concat!("get_", $name), |call| {
            let uuid = param(&call, 0);
            Box::pin(IDS.get_base(call, $field, $path, uuid))
        });
        $api.route("ids", "settings", concat!("add_", $name), |call| {
            Box::pin(IDS.add_base(call, $field, $path))
        });
        $api.route("ids", "settings", concat!("set_", $name), |call| {
            let Some(uuid) = required(&call) else {
                return Box::pin(async { Reply::not_found() });
            };
            Box::pin(IDS.set_base(call, $field, $path, Some(uuid)))
        });
        $api.route("ids", "settings", concat!("del_", $name), |call| {
            let Some(uuid) = required(&call) else {
                return Box::pin(async { Reply::not_found() });
            };
            Box::pin(IDS.del_base(call, $path, uuid))
        });
        $api.route("ids", "settings", concat!("toggle_", $name), |call| {
            let Some(uuid) = required(&call) else {
                return Box::pin(async { Reply::not_found() });
            };
            let enabled = param(&call, 1);
            Box::pin(IDS.toggle_base(call, $path, uuid, enabled))
        });
    };
}

pub(super) fn routes(api: &mut Endpoints) {
    api.route("ids", "settings", "get", |call| Box::pin(get(call)));
    api.route("ids", "settings", "set", |call| Box::pin(IDS.set(call)));
    api.route("ids", "settings", "search_installed_rules", |call| {
        Box::pin(read(call, search_installed_rules))
    });
    api.route("ids", "settings", "get_rule_info", |call| {
        Box::pin(read(call, |state, call, model, ctx| {
            let sid = param(call, 0).unwrap_or_default();
            Ok(rule_info(state, model, ctx, &sid))
        }))
    });
    api.route("ids", "settings", "list_rule_metadata", |call| {
        Box::pin(read(call, list_rule_metadata))
    });
    api.route("ids", "settings", "list_rulesets", |call| {
        Box::pin(read(call, |state, call, model, _| {
            let mut model = model.clone();
            let rules = installable_rules(state, &mut model);
            Ok(search_recordset_base(
                &call.post,
                &Value::Array(rules),
                None,
                Some("description"),
                None,
            ))
        }))
    });
    api.route("ids", "settings", "get_ruleset", |call| {
        Box::pin(read(call, |state, call, model, _| {
            let id = param(call, 0).unwrap_or_default();
            let mut model = model.clone();
            Ok(installable_rules(state, &mut model)
                .into_iter()
                .find(|rule| crate::php::loose_eq(&crate::php::string(&rule["filename"]), &id))
                .unwrap_or_else(|| json!([])))
        }))
    });
    api.route("ids", "settings", "set_ruleset", |call| {
        let filename = param(&call, 0).unwrap_or_default();
        Box::pin(IDS.edit(call, move |edit| set_ruleset(edit, &filename)))
    });
    api.route("ids", "settings", "toggle_ruleset", |call| {
        let filenames = param(&call, 0).unwrap_or_default();
        let enabled = param(&call, 1);
        Box::pin(IDS.edit(call, move |edit| {
            toggle_ruleset(edit, &filenames, enabled.as_deref())
        }))
    });
    api.route("ids", "settings", "get_rulesetproperties", |call| {
        Box::pin(read(call, ruleset_properties))
    });
    api.route("ids", "settings", "set_rulesetproperties", |call| {
        Box::pin(IDS.edit(call, set_ruleset_properties))
    });
    api.route("ids", "settings", "toggle_rule", |call| {
        let sids = param(&call, 0).unwrap_or_default();
        let enabled = param(&call, 1).map(Value::String);
        Box::pin(IDS.edit(call, move |edit| {
            if edit.call.method != Method::POST {
                return Ok(json!([]));
            }
            toggle_rule(edit, &sids, enabled.as_ref())
        }))
    });
    api.route("ids", "settings", "set_rule", |call| {
        let sid = param(&call, 0).unwrap_or_default();
        Box::pin(IDS.edit(call, move |edit| set_rule(edit, &sid)))
    });
    api.route("ids", "settings", "search_policy_rule", |call| {
        Box::pin(read(call, |_, call, model, ctx| {
            let mut model = model.clone();
            ferrowall_model::ids::query_rule_info(&mut model, ctx)?;
            ModelController::search_loaded(&model, ctx, call, "rules.rule", None, Some("sid"), None)
        }))
    });
    api.route("ids", "settings", "check_policy_rule", |call| {
        Box::pin(check_policy_rule(call))
    });
    array_routes!(
        api,
        "user_rule",
        "userDefinedRules.rule",
        "rule",
        "description"
    );
    array_routes!(api, "policy", "policies.policy", "policy", "description");
    array_routes!(api, "policy_rule", "rules.rule", "rule", "sid");
}

type Reader = fn(&AppState, &Call, &Model, &Context) -> Outcome;

/// A read over the stored model.
async fn read(call: Call, reader: Reader) -> Reply {
    ModelController::run(call, move |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        with_context(state, &doc, &call.catalog, |ctx| {
            let model = IDS.load(state, ctx)?;
            reader(state, call, &model, ctx)
        })
    })
    .await
}

/// `getAction()` with `getModelNodes()`: only `general`, for a GET.
async fn get(call: Call) -> Reply {
    read(call, |_, call, model, ctx| {
        if call.method != Method::GET {
            return Ok(json!([]));
        }
        let general = model
            .get_node_by_reference("general")
            .map(|general| general.get_nodes(ctx))
            .unwrap_or_default();
        Ok(json!({"ids": {"general": general}}))
    })
    .await
}

fn configd(state: &AppState, event: &str) -> String {
    use ferrowall_model::Backend;
    state.configd.configd_run(event).unwrap_or_default()
}

/// PHP 8's `ksort()` of string keys that aren't numbers: byte order.
fn ksort_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.as_bytes().cmp(b.as_bytes())
}

/// `json_decode($answer, true)` as an object, `None` for anything else.
fn decoded(answer: &str) -> Option<Map<String, Value>> {
    // json_decode(…, true): an object without keys (or keyed 0, 1, …) is a PHP list.
    match serde_json::from_str::<Value>(answer).map(crate::php::assoc) {
        Ok(Value::Object(object)) => Some(object),
        _ => None,
    }
}

/// `$filter->sanitize($value, "string")` of a posted value: htmlspecialchars() of text, of
/// each item of a list; PHP's TypeError (`None`) for a list inside a list.
fn sanitized_string(value: &Value) -> Option<String> {
    match value {
        Value::Array(items) => {
            for item in items {
                if matches!(item, Value::Array(_) | Value::Object(_)) {
                    return None;
                }
            }
            Some("Array".into())
        }
        Value::Object(items) => {
            for item in items.values() {
                if matches!(item, Value::Array(_) | Value::Object(_)) {
                    return None;
                }
            }
            Some("Array".into())
        }
        other => Some(htmlspecialchars_quotes(&crate::php::string(other))),
    }
}

/// The adjustments laid over an installed rule's row: its enabled state, and its action's
/// plain name in lower case.
fn overlay(model: &Model, ctx: &Context, row: &mut Value) {
    let sid = crate::php::string(&row["sid"]);
    let enabled = row["enabled"].clone();
    row["enabled"] = ferrowall_model::ids::rule_status(model, &sid, enabled);
    let default = crate::php::string(&row["action"]);
    let action = ferrowall_model::ids::rule_action(model, ctx, &sid, &default, true);
    row["action"] = json!(crate::php::string(&action).to_lowercase());
}

/// `searchInstalledRulesAction()`: on a POST, the installed rules configd finds for the
/// grid's page, phrase, sort (every key in the first key's direction, each followed by a
/// space) and any other posted key as a metadata filter, the adjustments laid over them.
fn search_installed_rules(state: &AppState, call: &Call, model: &Model, ctx: &Context) -> Outcome {
    if call.method != Method::POST {
        return Ok(json!([]));
    }
    let post = &call.post;
    let items = posted_int(post, "rowCount", 9999);
    let current = posted_int(post, "current", 1);
    let sort_str = match post.get("sort") {
        Some(Value::Object(sort)) if !sort.is_empty() => {
            let first = sort
                .values()
                .next()
                .map(crate::php::string)
                .unwrap_or_default();
            let order = if first == "desc" { "desc" } else { "asc" };
            sort.keys()
                .map(|key| format!("{} {order} ", query(key)))
                .collect::<Vec<_>>()
                .join(",")
        }
        Some(Value::Array(sort)) if !sort.is_empty() => {
            let first = sort.first().map(crate::php::string).unwrap_or_default();
            let order = if first == "desc" { "desc" } else { "asc" };
            (0..sort.len())
                .map(|key| format!("{key} {order} "))
                .collect::<Vec<_>>()
                .join(",")
        }
        _ => "sid".into(),
    };
    let phrase = match post.get("searchPhrase") {
        Some(Value::Array(_) | Value::Object(_)) => "msg,source,sid/\"*Array\"".to_string(),
        Some(value) if !crate::php::string(value).is_empty() => {
            format!("msg,source,sid/\"*{}\"", query(&crate::php::string(value)))
        }
        _ => String::new(),
    };
    let mut filter = phrase;
    for (key, value) in post.as_object().into_iter().flatten() {
        let key = htmlspecialchars_quotes(key);
        let Some(value) = sanitized_string(value) else {
            return Err(Failure::Other(Error::Model(
                "htmlspecialchars(): Argument #1 ($string) must be of type string, array given"
                    .into(),
            )));
        };
        if !["current", "rowCount", "sort", "searchPhrase"].contains(&key.as_str()) {
            filter.push_str(&format!(" {key}/\"{value}\" "));
        }
    }
    let answer = configd(
        state,
        &configdp(
            "ids query rules",
            &[
                &items.to_string(),
                &((current - 1) * items).to_string(),
                &filter,
                &sort_str,
            ],
        ),
    );
    let Some(mut data) = decoded(&answer).filter(|data| data.contains_key("rows")) else {
        return Ok(json!([]));
    };
    let mut rows = data.shift_remove("rows").unwrap_or(Value::Null);
    if let Value::Array(list) = &mut rows {
        for row in list.iter_mut() {
            overlay(model, ctx, row);
        }
    }
    let count = match &rows {
        Value::Array(list) => list.len(),
        _ => 0,
    };
    Ok(json!({
        "rows": rows,
        "rowCount": count,
        "total": data.get("total_rows").cloned().unwrap_or(Value::Null),
        "current": current,
    }))
}

/// `getRuleInfoAction($sid)`: the installed rule (`sid/<sid>`, the sid as given) with its
/// adjustments (its action as the option list), its references as links, empty values
/// left out, the keys sorted; `[]` when there is none.
fn rule_info(state: &AppState, model: &Model, ctx: &Context, sid: &str) -> Value {
    if crate::php::empty_text(sid) {
        return json!([]);
    }
    let answer = configd(
        state,
        &configdp("ids query rules", &["1", "0", &format!("sid/{sid}")]),
    );
    let Some(first) = decoded(&answer)
        .and_then(|data| data.get("rows").cloned())
        .and_then(|rows| match rows {
            Value::Array(rows) => rows.into_iter().next(),
            _ => None,
        })
    else {
        return json!([]);
    };
    let Value::Object(mut row) = first else {
        return json!([]);
    };
    let sid = crate::php::string(row.get("sid").unwrap_or(&Value::Null));
    let enabled = row.get("enabled").cloned().unwrap_or(Value::Null);
    row.insert(
        "enabled".into(),
        ferrowall_model::ids::rule_status(model, &sid, enabled),
    );
    let default = crate::php::string(row.get("action").unwrap_or(&Value::Null));
    row.insert(
        "action".into(),
        ferrowall_model::ids::rule_action(model, ctx, &sid, &default, false),
    );
    let mut html = String::new();
    let reference = crate::php::string(row.get("reference").unwrap_or(&Value::Null));
    if !reference.is_empty() {
        for line in reference.split('\n') {
            let line: String = line
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || "_._~,/%".contains(*c))
                .collect();
            let (url, shown) = if let Some(rest) = line.strip_prefix("url,") {
                (format!("https://{rest}"), rest.to_string())
            } else if let Some(rest) = line.strip_prefix("cve,") {
                (
                    format!("https://cve.mitre.org/cgi-bin/cvename.cgi?name={rest}"),
                    rest.to_string(),
                )
            } else {
                continue;
            };
            html.push_str(&format!(
                "<small><a href=\"{url}\" target=\"_blank\">{shown}</a></small><br/>"
            ));
        }
    }
    row.insert("reference_html".into(), json!(html));
    row.retain(|_, value| !matches!(value, Value::String(text) if text.is_empty()));
    let mut keys: Vec<String> = row.keys().cloned().collect();
    keys.sort_by(|a, b| ksort_cmp(a, b));
    let sorted: Map<String, Value> = keys
        .into_iter()
        .filter_map(|key| row.shift_remove(&key).map(|value| (key, value)))
        .collect();
    Value::Object(sorted)
}

/// `listRuleMetadataAction()`: configd's metadata with `matched_policy` (`__manual__` and
/// each enabled policy's description), `[]` without rules.
fn list_rule_metadata(state: &AppState, _call: &Call, model: &Model, _ctx: &Context) -> Outcome {
    let answer = configd(state, "ids list rulemetadata");
    let Some(mut data) = decoded(&answer).filter(|data| !data.is_empty()) else {
        return Ok(json!([]));
    };
    let mut matched = vec![json!("__manual__")];
    if let Some(policies) = model.get_node_by_reference("policies.policy") {
        for (_, policy) in policies.items() {
            let value = |tag: &str| {
                policy
                    .child(tag)
                    .map(|f| f.value().to_string())
                    .unwrap_or_default()
            };
            if !crate::php::empty_text(&value("enabled"))
                && !crate::php::empty_text(&value("description"))
            {
                matched.push(json!(value("description")));
            }
        }
    }
    data.insert("matched_policy".into(), Value::Array(matched));
    Ok(Value::Object(data))
}

/// `listInstallableRules()`: configd's installable rulesets by filename (ksort), each with
/// its local file's time (`Y/m/d G:i`) and its file node's enabled state (the node added to
/// the model in memory when missing).
fn installable_rules(state: &AppState, model: &mut Model) -> Vec<Value> {
    let answer = configd(state, "ids list installablerulesets");
    let Some(items) = decoded(&answer).and_then(|data| match data.get("items") {
        Some(Value::Object(items)) => Some(items.clone()),
        _ => None,
    }) else {
        return Vec::new();
    };
    let mut names: Vec<&String> = items.keys().collect();
    names.sort_by(|a, b| ksort_cmp(a, b));
    let mut result = Vec::new();
    for name in names {
        let info = &items[name];
        let modified = match &info["modified_local"] {
            Value::Null => Value::Null,
            value => json!(super::ymd_gi(
                state,
                crate::php::string(value)
                    .trim()
                    .parse::<f64>()
                    .unwrap_or(0.0) as i64
            )),
        };
        let filename = crate::php::string(&info["filename"]);
        let enabled = ferrowall_model::ids::file_node(model, &filename)
            .ok()
            .and_then(|reference| model.get_node_by_reference(&format!("{reference}.enabled")))
            .map(|field| field.value().to_string())
            .unwrap_or_default();
        result.push(json!({
            "description": info["description"],
            "filename": info["filename"],
            "documentation_url": info["documentation_url"],
            "modified_local": modified,
            "enabled": enabled,
        }));
    }
    result
}

/// The installable rulesets' answer, `None` when it isn't usable.
fn installable(state: &AppState) -> Option<Map<String, Value>> {
    decoded(&configd(state, "ids list installablerulesets"))
}

/// `setRulesetAction($filename)`: a ruleset configd lists, its file node given the post
/// (any field, its filename too), validated and saved.
fn set_ruleset(edit: &mut Edit, filename: &str) -> Outcome {
    if edit.call.method != Method::POST {
        return Ok(json!({"result": "failed"}));
    }
    let listed = installable(edit.state())
        .and_then(|data| data.get("items").cloned())
        .is_some_and(|items| items.get(filename).is_some());
    if !listed {
        return Ok(json!({"result": "failed"}));
    }
    let reference = ferrowall_model::ids::file_node(&mut edit.model, filename)?;
    let post = edit.call.post.clone();
    if let Some(node) = edit.model.get_node_by_reference_mut(&reference) {
        node.set_nodes(&post)?;
    }
    let validations = edit
        .model
        .validate(edit.ctx, Some(&format!("{reference}.")), "", false);
    if !validations.is_empty() {
        let mut result = Map::new();
        result.insert("result".into(), json!("failed"));
        result.insert("validations".into(), validations_map(validations));
        return Ok(Value::Object(result));
    }
    edit.save()
}

fn validations_map(validations: Vec<(String, String)>) -> Value {
    Value::Object(
        validations
            .into_iter()
            .map(|(field, message)| (field, json!(message)))
            .collect(),
    )
}

/// `toggleRulesetAction($filenames, $enabled)`: each listed ruleset's file node set (`0`
/// or `1`) or flipped; `error` once one isn't listed (the others still saved).
fn toggle_ruleset(edit: &mut Edit, filenames: &str, enabled: Option<&str>) -> Outcome {
    let mut status = json!("none");
    if edit.call.method != Method::POST {
        return Ok(json!({"status": status}));
    }
    let items = installable(edit.state()).and_then(|data| data.get("items").cloned());
    let mut updated = 0;
    for filename in filenames.split(',') {
        let listed = items
            .as_ref()
            .is_some_and(|items| items.get(filename).is_some());
        if !listed {
            status = json!("error");
            continue;
        }
        let reference = ferrowall_model::ids::file_node(&mut edit.model, filename)?;
        let Some(node) = edit
            .model
            .get_node_by_reference_mut(&format!("{reference}.enabled"))
        else {
            continue;
        };
        let wanted = enabled.map(str::to_string).unwrap_or_default();
        let value = if crate::php::loose_eq(&wanted, "0") || crate::php::loose_eq(&wanted, "1") {
            wanted
        } else if node.value() == "1" {
            "0".into()
        } else {
            "1".into()
        };
        node.set_value(&value);
        if status != "error" {
            status = json!(node.value());
        }
        updated += 1;
    }
    if updated > 0 {
        edit.save()?;
    }
    Ok(json!({"status": status}))
}

/// `getRulesetpropertiesAction()`: each property configd lists, its default or the stored
/// tag's value.
fn ruleset_properties(state: &AppState, _call: &Call, model: &Model, _ctx: &Context) -> Outcome {
    let mut properties = Map::new();
    if let Some(Value::Object(listed)) =
        installable(state).and_then(|data| data.get("properties").cloned())
    {
        for (key, settings) in listed {
            let default = settings
                .get("default")
                .filter(|value| !crate::php::empty(Some(value)));
            let mut value = default.map_or(json!(""), Clone::clone);
            if let Some(tags) = model.get_node_by_reference("fileTags.tag") {
                for (_, tag) in tags.items() {
                    let property = tag
                        .child("property")
                        .map(|f| f.value().to_string())
                        .unwrap_or_default();
                    if property == key {
                        value = json!(tag
                            .child("value")
                            .map(|f| f.value().to_string())
                            .unwrap_or_default());
                    }
                }
            }
            properties.insert(key, value);
        }
    }
    Ok(json!({"properties": properties}))
}

/// `setRulesetpropertiesAction()`: each posted property configd lists stored as a tag (the
/// first with that property, or a new one), the model validated, saved.
fn set_ruleset_properties(edit: &mut Edit) -> Outcome {
    let failed = json!({"result": "failed"});
    if edit.call.method != Method::POST {
        return Ok(failed);
    }
    let Some(posted) = edit.call.post.get("properties").cloned() else {
        return Ok(failed);
    };
    let Some(Value::Object(listed)) =
        installable(edit.state()).and_then(|data| data.get("properties").cloned())
    else {
        return Ok(failed);
    };
    let entries: Vec<(String, Value)> = match posted {
        Value::Object(map) => map.into_iter().collect(),
        Value::Array(list) => list
            .into_iter()
            .enumerate()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
        _ => Vec::new(),
    };
    let mut fields = Vec::new();
    for (key, value) in entries {
        if !listed.contains_key(&key) {
            continue;
        }
        fields.push(json!(key));
        let tags = edit
            .model
            .get_node_by_reference_mut("fileTags.tag")
            .ok_or_else(|| Error::Model("no fileTags.tag".into()))?;
        let found = tags
            .items()
            .find(|(_, tag)| tag.child("property").is_some_and(|f| f.value() == key))
            .map(|(uuid, _)| uuid.to_string());
        let uuid = match found {
            Some(uuid) => uuid,
            None => tags
                .add(None)?
                .attribute("uuid")
                .unwrap_or_default()
                .to_string(),
        };
        if let Some(tag) = tags.find_mut(&uuid) {
            if let Some(field) = tag.child_mut("property") {
                field.set_value(&key);
            }
            if let Some(field) = tag.child_mut("value") {
                field.set_value(&crate::php::string(&value));
            }
        }
    }
    let mut result = Map::new();
    result.insert("result".into(), json!("failed"));
    if !fields.is_empty() {
        result.insert("fields".into(), Value::Array(fields));
    }
    let validations = edit.model.validate(edit.ctx, None, "", false);
    if !validations.is_empty() {
        result.insert("validations".into(), validations_map(validations));
        return Ok(Value::Object(result));
    }
    edit.save()
}

/// `toggleRuleAction($sids, $enabled)`: each installed rule enabled or disabled (flipped
/// without `enabled`; `alert` or `drop` enable with that action), its current action kept;
/// saved when any was.
fn toggle_rule(edit: &mut Edit, sids: &str, enabled: Option<&Value>) -> Outcome {
    let mut updated = 0;
    for sid in sids.split(',') {
        let info = rule_info(edit.state(), &edit.model, edit.ctx, sid);
        let mut action: Option<String> = None;
        if let Some(Value::Object(options)) = info.get("action") {
            for (key, option) in options {
                if !crate::php::empty(option.get("selected")) {
                    action = Some(key.clone());
                }
            }
        }
        if !matches!(&info, Value::Object(map) if !map.is_empty()) {
            continue;
        }
        let state = crate::php::string(info.get("enabled").unwrap_or(&Value::Null));
        let on = match enabled {
            // `$enabled == null`: nothing, "", or the number 0.
            None => !crate::php::loose_eq(&state, "1"),
            Some(value) if loosely_null(value) => !crate::php::loose_eq(&state, "1"),
            Some(value) if crate::php::loose_eq(&crate::php::string(value), "1") => true,
            Some(Value::String(text)) if text == "alert" || text == "drop" => {
                action = Some(text.clone());
                true
            }
            Some(_) => false,
        };
        let action = action.unwrap_or_default();
        if on {
            ferrowall_model::ids::enable_rule(&mut edit.model, sid)?;
        } else {
            ferrowall_model::ids::disable_rule(&mut edit.model, sid)?;
        }
        ferrowall_model::ids::set_action(&mut edit.model, sid, &action)?;
        updated += 1;
    }
    if updated > 0 {
        return edit.save();
    }
    Ok(json!([]))
}

/// PHP's `$value == null`: null, false, 0, "" and an empty list.
fn loosely_null(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => true,
        Value::Number(number) => number.as_f64() == Some(0.0),
        Value::String(text) => text.is_empty(),
        Value::Array(list) => list.is_empty(),
        Value::Object(map) => map.is_empty(),
        Value::Bool(true) => false,
    }
}

/// `setRuleAction($sid)`: with `action` posted, `enabled` (as an integer) through
/// toggleRule first — where 0 counts as no value and flips the rule — then the action set,
/// the model validated and saved.
fn set_rule(edit: &mut Edit, sid: &str) -> Outcome {
    let failed = json!({"result": "failed"});
    if edit.call.method != Method::POST || edit.call.post.get("action").is_none() {
        return Ok(failed);
    }
    if edit.call.post.get("enabled").is_some() {
        let enabled = json!(posted_int(&edit.call.post, "enabled", 0));
        toggle_rule(edit, sid, Some(&enabled))?;
    }
    let info = rule_info(edit.state(), &edit.model, edit.ctx, sid);
    let action = crate::php::strip_tags(&crate::php::string(&edit.call.post["action"]));
    if !matches!(&info, Value::Object(map) if !map.is_empty()) {
        return Ok(failed);
    }
    ferrowall_model::ids::set_action(&mut edit.model, sid, &action)?;
    let validations = edit.model.validate(edit.ctx, None, "", false);
    if !validations.is_empty() {
        return Ok(json!({"result": "failed", "validations": validations_map(validations)}));
    }
    edit.save()
}

/// `checkPolicyRuleAction()`: how many adjustments there are, with the advice above 100;
/// its JSON written as `json_encode()` writes it (slashes escaped, nothing else).
async fn check_policy_rule(call: Call) -> Reply {
    let state = std::sync::Arc::clone(&call.state);
    let catalog = std::sync::Arc::clone(&call.catalog);
    let counted = tokio::task::spawn_blocking(move || -> Result<usize, Error> {
        let doc = Config::open(&state.config_path)?.document;
        with_context(&state, &doc, &catalog, |ctx| {
            let model = IDS.load(&state, ctx)?;
            Ok(model
                .get_node_by_reference("rules.rule")
                .map_or(0, |rules| rules.items().count()))
        })
    })
    .await;
    let Ok(Ok(count)) = counted else {
        return Reply::Json(StatusCode::INTERNAL_SERVER_ERROR, json!([]));
    };
    let mut result = Map::new();
    result.insert("status".into(), json!("ok"));
    result.insert("count".into(), json!(count));
    if count > 100 {
        result.insert("status".into(), json!("warning"));
        result.insert(
            "message".into(),
            json!(ferrowall_model::sprintf(
                call.catalog.gettext("We strongly advise to use policies instead of single rule based changes to limit the size of the configuration. A list of all manual changes can be revised in the policy editor (available %s here %s)"),
                &["<a href='/ui/ids/policy#rules'>", "</a>"],
            )),
        );
    }
    super::raw_json(crate::mvc::response::php_json_encode(
        &Value::Object(result),
        false,
    ))
    .await
}
