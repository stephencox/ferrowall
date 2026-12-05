//! `controllers/OPNsense/Core/Api/TunablesController.php`: the base's actions over
//! `OPNsense\Core\Tunables` under the name `sysctl`, with `setItem` turning a default tunable
//! (keyed by the md5 of its name) into a stored one, `reset` to the factory tunables and
//! `reconfigure` restarting login and sysctl.

use std::future::Future;
use std::pin::Pin;

use ferrowall_model::{generate_uuid, Document, Element};
use hyper::{Method, StatusCode};
use serde_json::json;

use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{Failure, ModelController};
use crate::mvc::router::{Call, Endpoints, Reply};

const TUNABLES: ModelController = ModelController {
    class: r"OPNsense\Core\Tunables",
    name: "sysctl",
    save_requires_admin: false,
};

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("core", "tunables", "get", |call| {
        Box::pin(TUNABLES.get(call))
    });
    api.route("core", "tunables", "set", |call| {
        Box::pin(TUNABLES.set(call))
    });
    api.route("core", "tunables", "search_item", |call| {
        Box::pin(TUNABLES.search_base(call, "item", None, Some("sysctl")))
    });
    api.route("core", "tunables", "get_item", |call| {
        let uuid = param(&call);
        Box::pin(TUNABLES.get_base(call, "sysctl", "item", uuid))
    });
    api.route("core", "tunables", "set_item", set_item);
    api.route("core", "tunables", "add_item", |call| {
        Box::pin(TUNABLES.add_base(call, "sysctl", "item"))
    });
    api.route("core", "tunables", "del_item", |call| {
        let uuid = param(&call).unwrap_or_default();
        Box::pin(TUNABLES.del_base(call, "item", uuid))
    });
    api.route("core", "tunables", "reset", reset);
    api.route("core", "tunables", "reconfigure", reconfigure);
}

fn param(call: &Call) -> Option<String> {
    call.route.params.first().cloned()
}

/// `setItemAction()`: a key that isn't a uuid (a default's md5) is saved under a new uuid.
fn set_item(call: Call) -> Action {
    let mut uuid = param(&call);
    if call.method == Method::POST && uuid.as_deref().unwrap_or("").split('-').count() != 5 {
        uuid = Some(generate_uuid());
    }
    Box::pin(TUNABLES.set_base(call, "sysctl", "item", uuid))
}

/// The factory config's tunables, as `toArrayFromFile($default_xml, ['item'])` lists them:
/// each item's fields by tag.
fn factory_items(document: &Document) -> Vec<Vec<(String, String)>> {
    document
        .find("sysctl")
        .into_iter()
        .flat_map(|sysctl| sysctl.children_named("item"))
        .map(|item: &Element| {
            item.elements()
                .map(|field| (field.name.clone(), field.text()))
                .collect()
        })
        .collect()
}

/// `resetAction()`: on a POST, the model back to its defaults with the factory config's
/// tunables added, and saved; `no_default` without a factory config.
fn reset(call: Call) -> Action {
    Box::pin(async move {
        if call.method != Method::POST {
            return Reply::Json(StatusCode::OK, json!({"status": "failed"}));
        }
        let Ok(factory) = std::fs::read_to_string(&call.state.config_default) else {
            return Reply::Json(StatusCode::OK, json!({"status": "no_default"}));
        };
        TUNABLES
            .edit(call, move |edit| {
                let items = factory_items(&Document::parse(&factory)?);
                edit.default_model()?;
                for fields in items {
                    let array = edit
                        .model
                        .get_node_by_reference_mut("item")
                        .ok_or_else(|| Failure::user("no item"))?;
                    let node = array.add(None)?;
                    for (key, value) in fields {
                        // `$node->$key = ...` on a field the item hasn't: BaseField::__set().
                        let field = node.child_mut(&key).ok_or_else(|| {
                            Failure::user(format!("{key} not an attribute of item"))
                        })?;
                        field.set_value(&value);
                    }
                }
                edit.save()?;
                Ok(json!({"status": "ok"}))
            })
            .await
    })
}

/// `reconfigureAction()`: login and sysctl both read the tunables, so both restart.
fn reconfigure(call: Call) -> Action {
    Box::pin(async move {
        if call.method != Method::POST {
            return Reply::Json(StatusCode::OK, json!({"status": "failed"}));
        }
        let mut ok = true;
        for service in ["login", "sysctl"] {
            let answer = call
                .state
                .configd
                .run_async(&configdp("service restart", &[service]))
                .await
                .unwrap_or_default();
            ok &= answer.trim().eq_ignore_ascii_case("ok");
        }
        Reply::Json(
            StatusCode::OK,
            json!({"status": if ok { "ok" } else { "failed" }}),
        )
    })
}
