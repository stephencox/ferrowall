//! `controllers/OPNsense/Firewall/Api/AliasController.php`: the aliases.
//!
//! A rename rewrites every rule and nesting alias that names the old one in the same save
//! (`Alias::refactor()`), and the alias checks see the rename while they validate, as PHP's
//! `Util` does once the model is attached to it. An alias still in use isn't deleted. Apply
//! reloads the filter and refreshes the URL tables, PHP's messages failing it.

use ferrowall_model::fields::Field;
use ferrowall_model::firewall::alias as model;
use ferrowall_model::{Backend, Config, Document, Error, Model};
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::param;
use crate::base::api_mutable_model_controller_base::{
    failed, parameter, with_context, Failure, ModelController, Outcome, Saving,
};
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::AppState;

const ALIAS: ModelController = ModelController {
    class: r"OPNsense\Firewall\Alias",
    name: "alias",
    save_requires_admin: false,
};

const ITEMS: &str = "aliases.alias";

pub(super) fn routes(api: &mut Endpoints) {
    api.route("firewall", "alias", "search_item", |call| {
        Box::pin(search(call))
    });
    api.route("firewall", "alias", "get_item", |call| {
        Box::pin(get_item(call))
    });
    api.route("firewall", "alias", "set_item", |call| {
        Box::pin(set_item(call))
    });
    api.route("firewall", "alias", "add_item", |call| {
        Box::pin(ALIAS.add_base(call, "alias", ITEMS))
    });
    api.route("firewall", "alias", "del_item", |call| {
        Box::pin(del_item(call))
    });
    api.route("firewall", "alias", "toggle_item", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        let enabled = param(&call, 1);
        Box::pin(ALIAS.toggle_base(call, ITEMS, uuid, enabled))
    });
    api.route("firewall", "alias", "get_alias_u_u_i_d", |call| {
        Box::pin(read(call, |state, call| {
            let name = param(call, 0).unwrap_or_default();
            loaded(state, call, |model, _| Ok(alias_uuid(model, &name)))
        }))
    });
    api.route("firewall", "alias", "list_categories", |call| {
        Box::pin(read(call, |state, call| {
            loaded(state, call, list_categories)
        }))
    });
    api.route("firewall", "alias", "list_countries", |call| {
        Box::pin(read(call, |state, call| Ok(list_countries(state, call))))
    });
    api.route("firewall", "alias", "list_user_groups", |call| {
        Box::pin(read(call, |state, _| {
            let doc = Config::open(&state.config_path)?.document;
            Ok(Value::Object(user_groups(&doc)))
        }))
    });
    api.route("firewall", "alias", "list_network_aliases", |call| {
        Box::pin(read(call, |state, call| {
            loaded(state, call, |model, _| Ok(network_aliases(model)))
        }))
    });
    api.route("firewall", "alias", "reconfigure", |call| {
        Box::pin(reconfigure(call))
    });
    api.route("firewall", "alias", "get", |call| Box::pin(ALIAS.get(call)));
    api.route("firewall", "alias", "set", |call| Box::pin(ALIAS.set(call)));
    api.route("firewall", "alias", "get_table_size", |call| {
        Box::pin(async move {
            crate::diagnostics::firewall::or_nothing(
                read(call, |state, _| {
                    let answer = state
                        .configd
                        .configd_run("filter diag table_size")
                        .unwrap_or_default();
                    Ok(serde_json::from_str(&answer).unwrap_or(Value::Null))
                })
                .await,
            )
        })
    });
    api.route("firewall", "alias", "get_geo_i_p", |call| {
        Box::pin(get_geoip(call))
    });
    api.route("firewall", "alias", "set_geo_i_p", |call| {
        Box::pin(set_geoip(call))
    });
    api.route("firewall", "alias", "update", |call| Box::pin(update(call)));
    api.route("firewall", "alias", "export", |call| Box::pin(export(call)));
    api.route("firewall", "alias", "import", |call| Box::pin(import(call)));
}

async fn read(
    call: Call,
    action: impl FnOnce(&AppState, &Call) -> Outcome + Send + 'static,
) -> Reply {
    ModelController::run(call, action).await
}

/// The model loaded from the stored config, for an action that reads it.
fn loaded(
    state: &AppState,
    call: &Call,
    action: impl FnOnce(&Model, &ferrowall_model::Context) -> Outcome,
) -> Outcome {
    let doc = Config::open(&state.config_path)?.document;
    with_context(state, &doc, &call.catalog, |ctx| {
        let model = ALIAS.load(state, ctx)?;
        action(&model, ctx)
    })
}

/// The aliases, the stored ones and the dynamic ones (`iterateItems()`), by key.
fn aliases(model: &Model) -> Vec<(&str, &Field)> {
    model
        .get_node_by_reference(ITEMS)
        .map(|array| array.items().collect())
        .unwrap_or_default()
}

fn value(item: &Field, name: &str) -> String {
    item.child(name)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

/// A request value as a list (`$this->request->get($name)`); `None` when it's empty.
fn requested(call: &Call, name: &str) -> Result<Option<Vec<String>>, Error> {
    match parameter(call, name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(list)) if list.is_empty() => Ok(None),
        Some(Value::String(text)) if crate::php::empty_text(&text) => Ok(None),
        Some(Value::Array(list)) => Ok(Some(list.iter().map(crate::php::string).collect())),
        Some(Value::Object(map)) => Ok(Some(map.values().map(crate::php::string).collect())),
        // in_array() and array_intersect() refuse anything but an array.
        Some(_) => Err(Error::Model(format!("{name}: an array is required"))),
    }
}

/// `searchItemAction()`: the aliases by name, filtered by type and category, each row with
/// its categories' uuids and an OpenVPN group alias's group names for its ids.
async fn search(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let types = requested(call, "type")?;
        let categories = requested(call, "category")?;
        let filter = move |record: &Field| {
            let kind = value(record, "type");
            let by_type = types.as_ref().is_none_or(|types| types.contains(&kind));
            let by_category = categories.as_ref().is_none_or(|wanted| {
                value(record, "categories")
                    .split(',')
                    .any(|uuid| wanted.iter().any(|category| category == uuid))
            });
            by_type && by_category
        };
        let mut result =
            ALIAS.search_filtered(state, call, ITEMS, None, Some("name"), Some(&filter))?;
        let doc = Config::open(&state.config_path)?.document;
        let groups = user_groups(&doc);
        loaded(state, call, |model, _| {
            let items = aliases(model);
            for row in result["rows"].as_array_mut().into_iter().flatten() {
                let uuid = row["uuid"].as_str().unwrap_or_default().to_string();
                let item = items
                    .iter()
                    .find(|(key, _)| *key == uuid)
                    .map(|(_, item)| *item);
                let stored = item
                    .map(|item| value(item, "categories"))
                    .unwrap_or_default();
                row["categories_uuid"] = if crate::php::empty_text(&stored) {
                    json!([])
                } else {
                    json!(stored.split(',').collect::<Vec<_>>())
                };
                if item.is_some_and(|item| value(item, "type") == "authgroup") {
                    let content = crate::php::string(&row["content"]);
                    let names: Vec<String> = content
                        .split(',')
                        .filter_map(|gid| {
                            groups
                                .get(gid)
                                .map(|group| crate::php::string(&group["name"]))
                        })
                        .collect();
                    row["content"] = json!(names.join(","));
                }
            }
            Ok(result)
        })
    })
    .await
}

/// `getItemAction()`: the base's answer, its content listing every other alias (the
/// dynamic ones too) as unselected, and each alias with its description.
async fn get_item(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let uuid = param(call, 0);
        let mut response = ALIAS.get_value(state, call, "alias", ITEMS, uuid.as_deref())?;
        let uuid = uuid.clone();
        loaded(state, call, |model, _| {
            if !response.is_object() {
                response = json!({});
            }
            let alias = response
                .as_object_mut()
                .map(|answer| answer.entry("alias").or_insert_with(|| json!({})))
                .filter(|alias| alias.is_object());
            let Some(alias) = alias.and_then(Value::as_object_mut) else {
                return Ok(response.clone());
            };
            let content = alias.entry("content").or_insert_with(|| json!({}));
            if !content.is_object() {
                *content = json!({});
            }
            let content = content.as_object_mut().expect("an object");
            let mut listed: Vec<(String, String)> = aliases(model)
                .into_iter()
                .map(|(_, item)| (value(item, "name"), value(item, "description")))
                .collect();
            if uuid.as_deref().is_none_or(str::is_empty) {
                // getBase() added the new item to the model aliasIterator() then walks.
                let stored = model.get_node_by_reference(ITEMS).map_or(0, |array| {
                    array
                        .items()
                        .filter(|(_, item)| !item.state.is_static)
                        .count()
                });
                listed.insert(stored, (String::new(), String::new()));
            }
            for (name, description) in listed {
                let entry = content
                    .entry(name.clone())
                    .or_insert_with(|| json!({ "selected": 0, "value": name }));
                entry["description"] = json!(description);
            }
            Ok(response)
        })
    })
    .await
}

/// The locked config as `Util` sees it once `refactor()` has attached the model: the
/// rename done everywhere, the alias's own name included.
fn renamed_view(doc: &Document, call: &Call) -> Option<Document> {
    let (uuid, old, new) = rename(doc, call)?;
    let mut view = doc.clone();
    model::refactor(&mut view, &old, &new);
    let aliases = view.find_or_create("OPNsense/Firewall/Alias/aliases");
    for alias in aliases.elements_mut() {
        if alias.attr("uuid") == Some(uuid.as_str()) {
            if let Some(name) = alias.child_mut("name") {
                name.set_text(&new);
            }
        }
    }
    Some(view)
}

/// The rename a set asks for: the alias's uuid, its stored name and the posted one, when
/// they differ and a name is posted.
fn rename(doc: &Document, call: &Call) -> Option<(String, String, String)> {
    if call.method != Method::POST {
        return None;
    }
    let posted = call.post.get("alias")?;
    let uuid = param(call, 0)?;
    let new = crate::php::string(&posted["name"]);
    if crate::php::empty(posted.get("name")) {
        return None;
    }
    let old = doc
        .find("OPNsense/Firewall/Alias/aliases/alias")
        .into_iter()
        .find(|alias| alias.attr("uuid") == Some(uuid.as_str()))?
        .child("name")
        .map(ferrowall_model::Element::text)?;
    (old != new).then_some((uuid, old, new))
}

/// `setItemAction($uuid)`: a rename refactored into the rules and the nesting aliases, then
/// the base's set.
async fn set_item(call: Call) -> Reply {
    let uuid = param(&call, 0);
    ALIAS
        .edit_seeing(call, renamed_view, move |edit| {
            let (stored, document, _, call, _) = edit.parts();
            if let Some((_, old, new)) = rename(document, call) {
                model::refactor(document, &old, &new);
                refactor_contents(stored, &old, &new);
            }
            edit.set_base("alias", ITEMS, uuid.as_deref(), &Saving::default(), None)
        })
        .await
}

/// `refactor()`'s part over the model: every alias but a GeoIP one that nests `old`.
fn refactor_contents(model: &mut Model, old: &str, new: &str) {
    let Some(array) = model.get_node_by_reference_mut(ITEMS) else {
        return;
    };
    let keys: Vec<String> = array.items().map(|(key, _)| key.to_string()).collect();
    for key in keys {
        let Some(item) = array.child_mut(&key) else {
            continue;
        };
        if value(item, "type") == "geoip" {
            continue;
        }
        if let Some(content) = item.child_mut("content") {
            if let Some(renamed) = model::renamed_in(content.value(), '\n', old, new) {
                content.set_value(&renamed);
            }
        }
    }
}

/// `delItemAction($uuids)`: refused at the first alias still in use, with every use; else
/// the base's delete.
async fn del_item(call: Call) -> Reply {
    let uuids = param(&call, 0).unwrap_or_default();
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, failed());
    }
    ALIAS
        .edit(call, move |edit| {
            for uuid in uuids.split(',').filter(|_| !uuids.is_empty()) {
                let Some(item) = edit.model.get_node_by_reference(&format!("{ITEMS}.{uuid}"))
                else {
                    continue;
                };
                let name = value(item, "name");
                let uses = model::where_used(edit.ctx.document, &name);
                if uses.is_empty() {
                    continue;
                }
                let listed: String = uses
                    .iter()
                    .map(|(reference, description)| {
                        crate::php::htmlspecialchars_noquotes(&format!(
                            "\n[{reference}] {description}"
                        ))
                    })
                    .collect();
                let message = ferrowall_model::sprintf(
                    edit.ctx
                        .catalog
                        .gettext("Cannot delete alias %s. Currently in use by %s"),
                    &[&name, &listed],
                );
                return Err(Failure::User {
                    message,
                    title: edit.ctx.catalog.gettext("Alias in use").to_string(),
                });
            }
            edit.del_base(ITEMS, &uuids)
        })
        .await
}

/// `getAliasUUIDAction($name)`: the uuid of the alias of that name, or nothing.
fn alias_uuid(model: &Model, name: &str) -> Value {
    aliases(model)
        .into_iter()
        .find(|(_, item)| value(item, "name") == name)
        .map_or_else(|| json!([]), |(key, _)| json!({ "uuid": key }))
}

/// `listCategoriesAction()`: each category with how many aliases use it, in natural order
/// of name.
fn list_categories(model: &Model, ctx: &ferrowall_model::Context) -> Outcome {
    let mut used: Map<String, Value> = Map::new();
    for (_, item) in aliases(model) {
        let categories = value(item, "categories");
        if crate::php::empty_text(&categories) {
            continue;
        }
        for category in categories.split(',') {
            let count = used.get(category).and_then(Value::as_i64).unwrap_or(0);
            used.insert(category.to_string(), json!(count + 1));
        }
    }
    let content = ctx
        .models
        .node_content(r"OPNsense\Firewall\Category", ctx)?
        .unwrap_or(Value::Null);
    let mut rows: Vec<Value> = content
        .pointer("/categories/category")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(uuid, category)| {
            json!({
                "uuid": uuid,
                "name": crate::php::string(&category["name"]),
                "color": crate::php::string(&category["color"]),
                "used": used.get(uuid).cloned().unwrap_or(json!(0)),
            })
        })
        .collect();
    // array_multisort(..., SORT_ASC, SORT_NATURAL, ...), a tie by the rows that follow.
    rows.sort_by(|a, b| {
        ferrowall_model::strnatcmp(
            &crate::php::string(&a["name"]),
            &crate::php::string(&b["name"]),
        )
    });
    Ok(json!({ "rows": rows }))
}

/// `listCountriesAction()`: `XK` (Kosovo, "missing from iana's list"; 26.7.10 in place of
/// Maxmind's `EU`), then each country of the contrib ISO 3166 table with the region its
/// first zone gives it.
fn list_countries(state: &AppState, call: &Call) -> Value {
    let read = |name: &str| {
        std::fs::read_to_string(state.contrib_dir.join("iana").join(name)).unwrap_or_default()
    };
    let mut result = Map::new();
    result.insert(
        "XK".into(),
        json!({ "name": call.catalog.gettext("Kosovo"), "region": "Europe" }),
    );
    for line in read("tzdata-iso3166.tab").split('\n') {
        let line = crate::php::trim(line);
        if line.len() > 3 && !line.starts_with('#') {
            let code: String = line.chars().take(2).collect();
            let name = crate::php::trim(line.get(2..).unwrap_or_default());
            result.insert(code, json!({ "name": name, "region": null }));
        }
    }
    for line in read("tzdata-zone.tab").split('\n') {
        if line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        let code = parts.first().copied().unwrap_or_default();
        if crate::php::empty_text(code) || code.len() != 2 {
            continue;
        }
        let zone = parts.get(2).copied().unwrap_or_default();
        if crate::php::empty_text(zone) || !zone.contains('/') {
            continue;
        }
        if let Some(country) = result.get_mut(code) {
            if !crate::php::empty(Some(&*country)) && crate::php::empty(country.get("region")) {
                country["region"] = json!(zone.split('/').next().unwrap_or_default());
            }
        }
    }
    Value::Object(result)
}

/// `listUserGroupsAction()`: the system groups but `all`, by gid in `ksort()`'s order.
fn user_groups(doc: &Document) -> Map<String, Value> {
    let mut groups: Vec<(String, Value)> = doc
        .root
        .child("system")
        .into_iter()
        .flat_map(|system| system.children_named("group"))
        .filter_map(|group| {
            let field = |name: &str| {
                group
                    .child(name)
                    .map(ferrowall_model::Element::text)
                    .unwrap_or_default()
            };
            let name = field("name");
            (name != "all").then(|| {
                let gid = field("gid");
                (gid.clone(), json!({ "name": name, "gid": gid }))
            })
        })
        .collect();
    groups.sort_by(|(a, _), (b, _)| ferrowall_model::compare_keys(a, b));
    let mut result = Map::new();
    for (gid, group) in groups {
        result.insert(gid, group);
    }
    result
}

/// `listNetworkAliasesAction()`: the aliases that are neither external nor ports, by name
/// in `ksort()`'s order.
fn network_aliases(model: &Model) -> Value {
    let mut found: Vec<(String, Value)> = Vec::new();
    for (_, item) in aliases(model) {
        if matches!(value(item, "type").as_str(), "external" | "port") {
            continue;
        }
        let name = value(item, "name");
        let entry = json!({ "name": name, "description": value(item, "description") });
        match found.iter_mut().find(|(key, _)| *key == name) {
            Some((_, old)) => *old = entry,
            None => found.push((name, entry)),
        }
    }
    found.sort_by(|(a, _), (b, _)| ferrowall_model::compare_keys(a, b));
    Value::Object(found.into_iter().collect())
}

/// `reconfigureAction()`: the filter reloaded without its tables, the templates written,
/// the tables refreshed (their messages failing the call), then cron restarted.
async fn reconfigure(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({ "status": "failed" }));
        }
        let configd = &state.configd;
        // configdRun() answers '' for a step that fails, and PHP carries on.
        configd
            .configd_run("filter reload skip_alias")
            .unwrap_or_default();
        configd
            .configd_run("template reload OPNsense/Filter")
            .unwrap_or_default();
        let refreshed = configd
            .configd_run("filter refresh_aliases")
            .unwrap_or_default();
        let answer: Value = serde_json::from_str(&refreshed).unwrap_or(Value::Null);
        let messages: Vec<String> = answer["messages"]
            .as_array()
            .map(|messages| messages.iter().map(crate::php::string).collect())
            .unwrap_or_default();
        if !messages.is_empty() {
            return Err(Failure::User {
                message: messages.join("\n"),
                title: call.catalog.gettext("Alias").to_string(),
            });
        }
        configd.run_detached("cron restart").unwrap_or_default();
        Ok(json!({ "status": "ok" }))
    })
    .await
}

/// `getGeoIPAction()`: the GeoIP settings, how many aliases use GeoIP, whether the firmware
/// mirror is a subscription one, and `filter geoip stats` merged in.
async fn get_geoip(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::GET {
            return Ok(json!([]));
        }
        let doc = Config::open(&state.config_path)?.document;
        loaded(state, call, |model, ctx| {
            let mut geoip = match model
                .get_node_by_reference("geoip")
                .map(|node| node.get_nodes(ctx))
            {
                Some(Value::Object(nodes)) => nodes,
                _ => Map::new(),
            };
            let usages = aliases(model)
                .into_iter()
                .filter(|(_, item)| value(item, "type") == "geoip")
                .count();
            geoip.insert("usages".into(), json!(usages));
            let mirror = doc
                .find("system/firmware/mirror")
                .first()
                .map(|mirror| mirror.text())
                .unwrap_or_default();
            if !crate::php::empty_text(&mirror) {
                geoip.insert(
                    "subscription".into(),
                    json!(mirror.contains("opnsense-update.deciso.com")),
                );
            }
            geoip.insert("address_count".into(), json!(0));
            let stats = state
                .configd
                .configd_run("filter geoip stats")
                .unwrap_or_default();
            if let Ok(Value::Object(stats)) = serde_json::from_str::<Value>(&stats) {
                // array_merge(): string keys replace in place, new ones follow.
                for (key, stat) in stats {
                    geoip.insert(key, stat);
                }
            }
            Ok(json!({ "alias": { "geoip": geoip } }))
        })
    })
    .await
}

/// `setGeoIPAction()` (26.7.11): only the posted GeoIP settings (`alias.geoip`) are set,
/// validated under that prefix and saved without the model's own validation; anything else
/// posted is left alone. Not a POST: `{"result":"failed"}`.
async fn set_geoip(call: Call) -> Reply {
    ALIAS
        .edit(call, |edit| {
            {
                let (model, _, _, call, _) = edit.parts();
                if call.method != Method::POST {
                    return Ok(failed());
                }
                let geoip = call
                    .post
                    .get("alias")
                    .and_then(|alias| alias.get("geoip"))
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                model.set_nodes(&json!({ "geoip": geoip }))?;
            }
            let result = edit.validate(Some("geoip"), Some("alias.geoip"));
            if result["result"] == json!("") {
                return edit.save_unvalidated();
            }
            Ok(Value::Object(result))
        })
        .await
}

/// `updateAction($action)`: `filter update` for GeoIP or the bogons, nothing else.
async fn update(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let action = param(call, 0).unwrap_or_default();
        if call.method == Method::POST && matches!(action.as_str(), "geoip" | "bogons") {
            state
                .configd
                .configd_run(&crate::backend::configdp("filter update", &[&action]))
                .unwrap_or_default();
            return Ok(json!({
                "status": "ok",
                "message": call.catalog.gettext("Update completed"),
            }));
        }
        Ok(json!({
            "status": "failed",
            "message": call.catalog.gettext("Error updating action"),
        }))
    })
    .await
}

/// `getRawNodes()`: every value as stored text, containers as objects (the dynamic aliases
/// and the counters too).
fn raw_nodes(node: &Field) -> Value {
    let entries: Map<String, Value> = node
        .items()
        .map(|(key, child)| {
            let value = if child.is_container() {
                raw_nodes(child)
            } else {
                json!(child.value())
            };
            (key.to_string(), value)
        })
        .collect();
    if entries.is_empty() {
        json!([])
    } else {
        Value::Object(entries)
    }
}

/// `exportAction()`: the aliases `ids` names (a list, or comma separated), or the whole
/// model, as the JSON download the page saves.
async fn export(call: Call) -> Reply {
    let state = std::sync::Arc::clone(&call.state);
    let method = call.method.clone();
    let ids = match parameter(&call, "ids") {
        Some(Value::Array(ids)) => ids.iter().map(crate::php::string).collect(),
        Some(ids) if !crate::php::empty(Some(&ids)) => crate::php::string(&ids)
            .split(',')
            .map(String::from)
            .collect(),
        _ => Vec::new(),
    };
    if method != Method::GET && method != Method::POST {
        return Reply::Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            crate::mvc::response::user_exception("Unsupported request type", ""),
        );
    }
    let payload = tokio::task::spawn_blocking(move || {
        loaded(&state, &call, |model, _| {
            Ok(if ids.is_empty() {
                raw_nodes(model.root())
            } else {
                let picked: Map<String, Value> = aliases(model)
                    .into_iter()
                    .filter(|(key, _)| ids.iter().any(|id| id == key))
                    .map(|(key, item)| (key.to_string(), raw_nodes(item)))
                    .collect();
                json!({ "aliases": { "alias": crate::php::array(picked) } })
            })
        })
    })
    .await;
    match payload {
        Ok(Ok(payload)) => {
            let text = crate::mvc::response::php_json_pretty(&payload);
            let (sender, chunks) = tokio::sync::mpsc::channel(1);
            let _ = sender.send(bytes::Bytes::from(text)).await;
            Reply::Stream(crate::mvc::stream::Streamed {
                headers: vec![("content-type", "application/json; charset=UTF-8".into())],
                chunks,
            })
        }
        _ => Reply::Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({ "errorMessage": "Unexpected error, check log for details" }),
        ),
    }
}

/// `importAction()`: each alias of the file set on the alias of its name (or a new one; an
/// internal one skipped), then validated with the aliases as imported, saved only when
/// every one is valid; the messages keyed by the file's own keys.
async fn import(call: Call) -> Reply {
    if call.method != Method::POST {
        return Reply::Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            crate::mvc::response::user_exception("Unsupported request type", ""),
        );
    }
    let data = call.post.get("data").cloned().unwrap_or(Value::Null);
    let entries: Vec<(String, Value)> = match data.pointer("/aliases/alias") {
        Some(Value::Object(entries)) => entries
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        Some(Value::Array(entries)) => entries
            .iter()
            .enumerate()
            .map(|(at, entry)| (at.to_string(), entry.clone()))
            .collect(),
        _ => Vec::new(),
    };
    let mut result = Map::new();
    result.insert("existing".into(), json!(0));
    result.insert("new".into(), json!(0));
    result.insert("status".into(), json!("failed"));
    if entries.is_empty() {
        return Reply::Json(StatusCode::OK, Value::Object(result));
    }
    ALIAS
        .edit(call, move |edit| {
            let mut mapping: Vec<(String, String)> = Vec::new();
            let (model, _, state, call, ctx) = edit.parts();
            for (file_key, content) in &entries {
                let Value::Object(content) = content else {
                    continue;
                };
                let name = crate::php::string(content.get("name").unwrap_or(&Value::Null));
                let kind = crate::php::string(content.get("type").unwrap_or(&Value::Null));
                if crate::php::empty(content.get("name")) || kind == "internal" {
                    continue;
                }
                let found = aliases(model)
                    .into_iter()
                    .find(|(_, item)| value(item, "name") == name)
                    .map(|(key, _)| key.to_string());
                let key = match found {
                    Some(key) => {
                        bump(&mut result, "existing");
                        key
                    }
                    None => {
                        let array = model
                            .get_node_by_reference_mut(ITEMS)
                            .ok_or_else(|| Error::Model(format!("no {ITEMS}")))?;
                        let added = array.add(None)?;
                        bump(&mut result, "new");
                        added.attribute("uuid").unwrap_or_default().to_string()
                    }
                };
                let item = model
                    .get_node_by_reference_mut(&format!("{ITEMS}.{key}"))
                    .ok_or_else(|| Error::Model(format!("no {ITEMS}.{key}")))?;
                for (prop, given) in content {
                    let field = item.child_mut(prop).ok_or_else(|| {
                        Error::Model(format!("{prop} not an attribute of {ITEMS}.{key}"))
                    })?;
                    field.set_value(&crate::php::string(given));
                }
                mapping.retain(|(node, _)| *node != key);
                mapping.push((key, file_key.clone()));
            }
            // Util::attachAliasObject($this->getModel()): the checks see the aliases as
            // imported.
            let mut view = ctx.document.clone();
            model.serialize_to_config(&mut view, ctx, false, true)?;
            let messages = with_context(state, &view, &call.catalog, |seen| {
                model.perform_validation(seen, false)
            });
            let mut validations = Map::new();
            for message in messages {
                let parts: Vec<&str> = message.field.split('.').collect();
                let node = parts.len().checked_sub(2).map_or("", |at| parts[at]);
                let field = parts.last().copied().unwrap_or_default();
                let file_key = mapping
                    .iter()
                    .find(|(key, _)| key == node)
                    .map_or("", |(_, file)| file.as_str());
                validations.insert(format!("{file_key}.{field}"), json!(message.message));
            }
            if validations.is_empty() {
                result.insert("status".into(), json!("ok"));
                edit.save_unvalidated()?;
            } else {
                result.insert("validations".into(), Value::Object(validations));
            }
            Ok(Value::Object(result))
        })
        .await
}

fn bump(result: &mut Map<String, Value>, key: &str) {
    let count = result.get(key).and_then(Value::as_i64).unwrap_or(0);
    result.insert(key.into(), json!(count + 1));
}
