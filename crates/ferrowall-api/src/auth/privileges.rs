//! `controllers/OPNsense/Auth/Api/PrivController.php`: each privilege of the ACL with the
//! users and groups holding it, and a privilege given to exactly the users and groups
//! chosen (the volatile `Auth\Priv` model holds the choice; the users and groups keep it).

use std::future::Future;
use std::pin::Pin;

use hyper::Method;
use serde_json::{json, Map, Value};

use super::group::{lock_out_check, GROUP};
use super::user::USER;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};

const PRIV: ModelController = ModelController {
    class: r"OPNsense\Auth\Priv",
    name: "priv",
    save_requires_admin: false,
};

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("auth", "priv", "get", |call| Box::pin(PRIV.get(call)));
    api.route("auth", "priv", "set", |call| Box::pin(PRIV.set(call)));
    api.route("auth", "priv", "search", |call| Box::pin(search(call)));
    api.route("auth", "priv", "get_item", |call| Box::pin(get_item(call)));
    api.route("auth", "priv", "set_item", set_item);
}

fn param(call: &Call) -> String {
    call.route.params.first().cloned().unwrap_or_default()
}

/// A list field's chosen values (`getValues()`).
fn values(field: Option<&ferrowall_model::Field>) -> Vec<String> {
    field
        .map(|field| {
            field
                .value()
                .split(',')
                .filter(|value| !value.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// Each item of `array` (users or groups) with its uuid, name and privileges.
fn holders(model: &ferrowall_model::Model, array: &str) -> Vec<(String, String, Vec<String>)> {
    model
        .get_node_by_reference(array)
        .map(|array| {
            array
                .items()
                .filter(|(_, item)| !item.state.is_static)
                .map(|(uuid, item)| {
                    let name = item
                        .child("name")
                        .map(|name| name.value().to_string())
                        .unwrap_or_default();
                    (uuid.to_string(), name, values(item.child("priv")))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `ACL::getPrivList()`: every privilege by translated name (a stable case-insensitive sort),
/// each with its patterns.
fn privilege_list(
    state: &crate::AppState,
    catalog: &ferrowall_model::gettext::Catalog,
) -> Vec<ferrowall_model::acl::AclEntry> {
    let mut list: Vec<ferrowall_model::acl::AclEntry> =
        ferrowall_model::acl::entries(&state.app_dir.join("models"))
            .into_iter()
            .map(|entry| ferrowall_model::acl::AclEntry {
                name: catalog.gettext(&entry.name).to_string(),
                ..entry
            })
            .collect();
    list.sort_by_key(|entry| entry.name.to_ascii_lowercase());
    list
}

async fn search(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        crate::base::api_mutable_model_controller_base::with_context(
            state,
            &doc,
            &call.catalog,
            |ctx| {
                let users = holders(&USER.load(state, ctx)?, "user");
                let groups = holders(&GROUP.load(state, ctx)?, "group");
                let holding = |list: &[(String, String, Vec<String>)], id: &str| -> Vec<String> {
                    list.iter()
                        .filter(|(_, _, privileges)| {
                            privileges.iter().any(|privilege| privilege == id)
                        })
                        .map(|(_, name, _)| name.clone())
                        .collect()
                };
                let records: Vec<Value> = privilege_list(state, &call.catalog)
                    .into_iter()
                    .map(|entry| {
                        json!({
                            "id": entry.id,
                            "name": entry.name,
                            "match": entry.patterns.unwrap_or_default().join("\n"),
                            "users": holding(&users, &entry.id),
                            "groups": holding(&groups, &entry.id),
                            "authority": entry.authority,
                        })
                    })
                    .collect();
                Ok(crate::base::search_recordset_base::search_recordset_base(
                    &call.post,
                    &Value::Array(records),
                    None,
                    None,
                    None,
                ))
            },
        )
    })
    .await
}

/// `getItemAction($id)`: the model's options, the users and groups holding `id` selected.
async fn get_item(call: Call) -> Reply {
    let id = param(&call);
    ModelController::run(call, move |state, call| {
        if call.method != Method::GET {
            return Ok(json!([]));
        }
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        crate::base::api_mutable_model_controller_base::with_context(
            state,
            &doc,
            &call.catalog,
            |ctx| {
                let model = PRIV.load(state, ctx)?;
                let Value::Object(mut privilege) = model.get_nodes(ctx) else {
                    return Ok(json!([]));
                };
                privilege.insert("id".into(), json!(id));
                for (key, list) in [
                    ("users", holders(&USER.load(state, ctx)?, "user")),
                    ("groups", holders(&GROUP.load(state, ctx)?, "group")),
                ] {
                    let Some(Value::Object(options)) = privilege.get_mut(key) else {
                        continue;
                    };
                    for (uuid, _, privileges) in list {
                        if !privileges.contains(&id) {
                            continue;
                        }
                        if let Some(Value::Object(option)) = options.get_mut(&uuid) {
                            option.insert("selected".into(), json!(1));
                        }
                    }
                }
                Ok(json!({ "priv": Value::Object(privilege) }))
            },
        )
    })
    .await
}

/// `setItemAction($id)`: the chosen users and groups get `id`, the others lose it; then the
/// lock-out check and the save.
fn set_item(call: Call) -> Action {
    let id = param(&call);
    Box::pin(async move {
        if call.method != Method::POST || call.post.get("priv").is_none() {
            return Reply::Json(hyper::StatusCode::OK, json!({"result": "failed"}));
        }
        PRIV.edit(call, move |edit| {
            if let Some(posted) = edit.call.post.get("priv") {
                edit.model.set_nodes(posted)?;
            }
            let result = edit.validate(None, None);
            if !crate::php::empty(result.get("result")) {
                return Ok(Value::Object(result));
            }
            let chosen = |key: &str| values(edit.model.get_node_by_reference(key));
            let (users, groups) = (chosen("users"), chosen("groups"));
            let (_, document, state, call, ctx) = edit.parts();
            for (controller, array, wanted) in [(USER, "user", &users), (GROUP, "group", &groups)] {
                let mut holders_model = controller.load(state, ctx)?;
                let changes: Vec<(String, String)> = holders(&holders_model, array)
                    .into_iter()
                    .filter_map(|(uuid, _, mut privileges)| {
                        let listed = privileges.contains(&id);
                        let picked = wanted.contains(&uuid);
                        if listed && !picked {
                            privileges.retain(|privilege| *privilege != id);
                        } else if !listed && picked {
                            privileges.push(id.clone());
                        } else {
                            return None;
                        }
                        Some((uuid, privileges.join(",")))
                    })
                    .collect();
                for (uuid, privileges) in changes {
                    if let Some(field) =
                        holders_model.get_node_by_reference_mut(&format!("{array}.{uuid}.priv"))
                    {
                        field.set_value(&privileges);
                    }
                }
                holders_model.serialize_to_config(document, ctx, false, true)?;
            }
            lock_out_check(state, call, document, "/api/auth/priv")?;
            edit.save_config()?;
            let mut answer = Map::new();
            answer.insert("result".into(), json!("saved"));
            Ok(Value::Object(answer))
        })
        .await
    })
}
