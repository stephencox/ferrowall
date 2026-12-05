//! `controllers/OPNsense/IPsec/Api/ConnectionsController.php`: the connections, a copy taking
//! the original's locals, remotes and children while it has none, a delete taking its own
//! with it; the locals, remotes and children, a search filtered and a new item's connection
//! preselected by `connection`; IPsec's enable switch (`<ipsec><enable>`); swanctl.conf.

use ferrowall_model::{Backend, Config};
use hyper::Method;
use serde_json::{json, Map, Value};

use super::param;
use crate::base::api_mutable_model_controller_base::{failed, parameter, ModelController};
use crate::mvc::router::{Call, Endpoints};

/// `$internalModelClass` Swanctl, `$internalModelName` `swanctl`.
pub(super) const SWANCTL: ModelController = ModelController {
    class: ferrowall_model::ipsec::SWANCTL,
    name: "swanctl",
    save_requires_admin: false,
};

const CONNECTIONS: &str = "Connections.Connection";

/// What a connection owns: its locals, remotes and children.
const OWNED: [&str; 3] = ["locals.local", "remotes.remote", "children.child"];

/// The search, get, set, add, toggle and delete of the locals, remotes or children: the
/// route names' suffix, the post field, the path and the searched fields.
macro_rules! parts {
    ($api:expr, $name:literal, $post:literal, $path:literal, $fields:expr) => {
        $api.route("ipsec", "connections", concat!("search_", $name), |call| {
            Box::pin(ModelController::run(call, |state, call| {
                search_part(state, call, $path, $fields)
            }))
        });
        $api.route("ipsec", "connections", concat!("get_", $name), |call| {
            Box::pin(ModelController::run(call, |state, call| {
                get_part(state, call, $post, $path)
            }))
        });
        $api.route("ipsec", "connections", concat!("set_", $name), |call| {
            let uuid = param(&call, 0);
            Box::pin(SWANCTL.set_base(call, $post, $path, uuid))
        });
        $api.route("ipsec", "connections", concat!("add_", $name), |call| {
            Box::pin(SWANCTL.add_base(call, $post, $path))
        });
        $api.route("ipsec", "connections", concat!("toggle_", $name), |call| {
            let (uuid, enabled) = (param(&call, 0).unwrap_or_default(), param(&call, 1));
            Box::pin(SWANCTL.toggle_base(call, $path, uuid, enabled))
        });
        $api.route("ipsec", "connections", concat!("del_", $name), |call| {
            let uuid = param(&call, 0).unwrap_or_default();
            Box::pin(SWANCTL.del_base(call, $path, uuid))
        });
    };
}

/// `$this->request->get('connection')`, when not empty.
fn connection_of(call: &Call) -> Option<String> {
    parameter(call, "connection")
        .map(|value| crate::php::string(&value))
        .filter(|value| !crate::php::empty_text(value))
}

/// The value of an item's `connection`.
fn owner(item: &ferrowall_model::Field) -> String {
    item.child("connection")
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("ipsec", "connections", "get", |call| {
        Box::pin(SWANCTL.get(call))
    });
    api.route("ipsec", "connections", "set", |call| {
        Box::pin(SWANCTL.set(call))
    });
    connections(api);
    parts!(
        api,
        "local",
        "local",
        "locals.local",
        &["description", "round", "auth", "enabled"]
    );
    parts!(
        api,
        "remote",
        "remote",
        "remotes.remote",
        &["description", "round", "auth", "enabled"]
    );
    parts!(
        api,
        "child",
        "child",
        "children.child",
        &["description", "enabled", "local_ts", "remote_ts"]
    );
    api.route("ipsec", "connections", "is_enabled", |call| {
        Box::pin(ModelController::run(call, |state, _| {
            let doc = Config::open(&state.config_path)?.document;
            let enabled = doc
                .root
                .child("ipsec")
                .is_some_and(|ipsec| ipsec.child("enable").is_some());
            Ok(json!({ "enabled": enabled }))
        }))
    });
    api.route("ipsec", "connections", "toggle", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            toggle_ipsec(state, call, param(call, 0))
        }))
    });
    api.route("ipsec", "connections", "swanctl", |call| {
        Box::pin(ModelController::run(call, |state, _| {
            let answer = state
                .configd
                .configd_run("ipsec get swanctl")
                .unwrap_or_default();
            let answer: Value = serde_json::from_str(&answer).unwrap_or(Value::Null);
            Ok(
                if answer.get("error").is_some_and(|error| !error.is_null()) {
                    json!({ "status": "failed", "message": answer["message"] })
                } else {
                    json!({ "status": "success", "content": answer["content"] })
                },
            )
        }))
    });
}

fn connections(api: &mut Endpoints) {
    api.route("ipsec", "connections", "search_connection", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            SWANCTL.search_value(
                state,
                call,
                CONNECTIONS,
                Some(&[
                    "description",
                    "enabled",
                    "local_addrs",
                    "remote_addrs",
                    "local_ts",
                    "remote_ts",
                    // 26.7.10
                    "version",
                ]),
                None,
            )
        }))
    });
    api.route("ipsec", "connections", "get_connection", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            get_connection(state, call, param(call, 0))
        }))
    });
    api.route("ipsec", "connections", "set_connection", |call| {
        Box::pin(SWANCTL.edit(call, set_connection))
    });
    api.route("ipsec", "connections", "add_connection", |call| {
        Box::pin(SWANCTL.add_base(call, "connection", CONNECTIONS))
    });
    api.route("ipsec", "connections", "toggle_connection", |call| {
        let (uuid, enabled) = (param(&call, 0).unwrap_or_default(), param(&call, 1));
        Box::pin(SWANCTL.toggle_base(call, CONNECTIONS, uuid, enabled))
    });
    api.route("ipsec", "connections", "connection_exists", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            let uuid = param(call, 0).unwrap_or_default();
            let doc = Config::open(&state.config_path)?.document;
            crate::base::api_mutable_model_controller_base::with_context(
                state,
                &doc,
                &call.catalog,
                |ctx| {
                    let model = SWANCTL.load(state, ctx)?;
                    let exists = model
                        .get_node_by_reference(CONNECTIONS)
                        .is_some_and(|array| array.items().any(|(key, _)| key == uuid));
                    Ok(json!({ "exists": exists }))
                },
            )
        }))
    });
    api.route("ipsec", "connections", "del_connection", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(SWANCTL.edit(call, move |edit| {
            if edit.call.method != Method::POST {
                return Ok(failed());
            }
            // Its locals, remotes and children first, each deleted and saved as delBase() does.
            for path in OWNED {
                let owned: Vec<String> = edit
                    .model
                    .get_node_by_reference(path)
                    .map(|array| {
                        array
                            .items()
                            .filter(|(_, item)| crate::php::loose_eq(&owner(item), &uuid))
                            .map(|(key, _)| key.to_string())
                            .collect()
                    })
                    .unwrap_or_default();
                for item in owned {
                    edit.del_base(path, &item)?;
                }
            }
            edit.del_base(CONNECTIONS, &uuid)
        }))
    });
}

/// `getConnectionAction($uuid)`: the base's answer, with `org_uuid` (the uuid asked for) and
/// `uuid`, a fresh one for a new connection or with `fetchmode=copy`.
fn get_connection(
    state: &crate::AppState,
    call: &Call,
    uuid: Option<String>,
) -> crate::base::api_mutable_model_controller_base::Outcome {
    let mut result = SWANCTL.get_value(state, call, "connection", CONNECTIONS, uuid.as_deref())?;
    let uuid = uuid.filter(|uuid| !uuid.is_empty());
    if let Some(Value::Object(connection)) = result.get_mut("connection") {
        if !connection.is_empty() {
            let copy = parameter(call, "fetchmode").map(|value| crate::php::string(&value))
                == Some("copy".to_string());
            connection.insert("org_uuid".into(), json!(uuid));
            let own = match &uuid {
                Some(uuid) if !copy => uuid.clone(),
                _ => ferrowall_model::generate_uuid(),
            };
            connection.insert("uuid".into(), json!(own));
        }
    }
    Ok(result)
}

/// `setConnectionAction($uuid)`: without a uuid in the path, the posted `uuid` (and
/// `org_uuid`, the connection it copies); after a save, the original's locals, remotes and
/// children copied to it where it has none, saved without validation.
fn set_connection(
    edit: &mut crate::base::api_mutable_model_controller_base::Edit,
) -> crate::base::api_mutable_model_controller_base::Outcome {
    let mut uuid = param(edit.call, 0).filter(|uuid| !uuid.is_empty());
    let mut copy = None;
    if uuid.is_none() {
        if let Some(Value::Object(post)) = edit.call.post.get("connection") {
            let posted = post
                .get("uuid")
                .map(crate::php::string)
                .filter(|value| !crate::php::empty_text(value));
            if posted.is_some() {
                uuid = posted;
                copy = post.get("org_uuid").map(crate::php::string);
            }
        }
    }
    let saving = crate::base::api_mutable_model_controller_base::Saving::default();
    let result = edit.set_base("connection", CONNECTIONS, uuid.as_deref(), &saving, None)?;
    let (Some(copy), Some(uuid)) = (copy.filter(|copy| !crate::php::empty_text(copy)), uuid) else {
        return Ok(result);
    };
    if result["result"] == json!("failed") {
        return Ok(result);
    }
    let mut changed = false;
    for path in OWNED {
        let Some(array) = edit.model.get_node_by_reference(path) else {
            continue;
        };
        let mut originals: Vec<Map<String, Value>> = Vec::new();
        let mut has_children = false;
        for (_, item) in array.items() {
            let own = owner(item);
            if crate::php::loose_eq(&own, &copy) {
                originals.push(
                    item.items()
                        .map(|(key, field)| (key.to_string(), json!(field.display())))
                        .collect(),
                );
            } else if crate::php::loose_eq(&own, &uuid) {
                has_children = true;
            }
        }
        if has_children {
            continue;
        }
        for mut record in originals {
            record.insert("connection".into(), json!(uuid));
            let array = edit
                .model
                .get_node_by_reference_mut(path)
                .ok_or_else(|| ferrowall_model::Error::Model(format!("no {path}")))?;
            array.add(None)?.set_nodes(&Value::Object(record))?;
            changed = true;
        }
    }
    if changed {
        edit.save_unvalidated()?;
    }
    Ok(result)
}

/// `searchBase($path, $fields, 'description', connectionFilter())`.
fn search_part(
    state: &crate::AppState,
    call: &Call,
    path: &str,
    fields: &[&str],
) -> crate::base::api_mutable_model_controller_base::Outcome {
    let connection = connection_of(call);
    let filter = move |item: &ferrowall_model::Field| {
        connection
            .as_deref()
            .is_none_or(|connection| crate::php::loose_eq(&owner(item), connection))
    };
    SWANCTL.search_filtered(
        state,
        call,
        path,
        Some(fields),
        Some("description"),
        Some(&filter),
    )
}

/// `wrapDefaults(getBase(...))`: with a `connection` asked for, that connection selected in
/// the item's options and every other one not.
fn get_part(
    state: &crate::AppState,
    call: &Call,
    post_field: &str,
    path: &str,
) -> crate::base::api_mutable_model_controller_base::Outcome {
    let mut result = SWANCTL.get_value(state, call, post_field, path, param(call, 0).as_deref())?;
    if let Some(connection) = connection_of(call) {
        if let Some(Value::Object(options)) = result
            .get_mut(post_field)
            .and_then(|item| item.get_mut("connection"))
        {
            for (key, option) in options.iter_mut() {
                option["selected"] = json!(i32::from(*key == connection));
            }
        }
    }
    Ok(result)
}

/// `toggleAction($enabled)`: on a POST, `<ipsec><enable>` set to `enabled` (`0` or `1`, as
/// PHP's `==` compares them), or flipped, and the config saved.
fn toggle_ipsec(
    state: &crate::AppState,
    call: &Call,
    enabled: Option<String>,
) -> crate::base::api_mutable_model_controller_base::Outcome {
    if call.method != Method::POST {
        return Ok(json!({ "status": "failed" }));
    }
    // 26.7.10: a read-only user is refused.
    crate::base::api_mutable_model_controller_base::throw_read_only(state, call)?;
    let mut config = Config::open(&state.config_path)?;
    config.lock()?;
    let present = config
        .document
        .root
        .child("ipsec")
        .is_some_and(|ipsec| ipsec.child("enable").is_some());
    let enabled = enabled.unwrap_or_default();
    let on = if crate::php::loose_eq(&enabled, "0") || crate::php::loose_eq(&enabled, "1") {
        crate::php::loose_eq(&enabled, "1")
    } else {
        !present
    };
    if on {
        let ipsec = config.document.find_or_create("ipsec");
        match ipsec.child_mut("enable") {
            Some(enable) => enable.set_text("1"),
            None => ipsec.append_element("enable").set_text("1"),
        }
    } else if present {
        if let Some(ipsec) = config.document.root.child_mut("ipsec") {
            ipsec.children.retain(
                |node| !matches!(node, ferrowall_model::Node::Element(e) if e.name == "enable"),
            );
        }
    }
    config.save(&call.revision(None))?;
    Ok(json!({ "status": "ok" }))
}
