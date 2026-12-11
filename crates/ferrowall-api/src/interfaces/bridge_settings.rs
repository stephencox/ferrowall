//! `controllers/OPNsense/Interfaces/Api/BridgeSettingsController.php`: bridge devices.
//!
//! A new bridge takes the first free `bridge<N>` and keeps it when set; one assigned as an
//! interface can't be deleted.

use std::future::Future;
use std::pin::Pin;

use ferrowall_model::Backend;
use hyper::{Method, StatusCode};
use serde_json::json;

use super::{assigned_as, first_free, param, stored};
use crate::base::api_mutable_model_controller_base::{failed, Failure, ModelController, Saving};
use crate::mvc::router::{Call, Endpoints, Reply};

const BRIDGE: ModelController = ModelController {
    class: r"OPNsense\Interfaces\Bridge",
    name: "bridge",
    save_requires_admin: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("interfaces", "bridge_settings", "get", |call| {
        Box::pin(BRIDGE.get(call))
    });
    api.route("interfaces", "bridge_settings", "set", |call| {
        Box::pin(BRIDGE.set(call))
    });
    api.route("interfaces", "bridge_settings", "search_item", |call| {
        Box::pin(BRIDGE.search_base(call, "bridged", None, Some("descr")))
    });
    api.route("interfaces", "bridge_settings", "get_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(BRIDGE.get_base(call, "bridge", "bridged", uuid))
    });
    api.route("interfaces", "bridge_settings", "add_item", |call| {
        Box::pin(BRIDGE.edit(call, |edit| {
            let device = first_free(edit, "bridged", "bridgeif", "bridge");
            let overlay = json!({ "bridgeif": device });
            edit.add_base("bridge", "bridged", &Saving::default(), Some(&overlay))
        }))
    });
    api.route("interfaces", "bridge_settings", "set_item", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(BRIDGE.edit(call, move |edit| {
            // "not allowed to change bridge interface name"
            let overlay = stored(edit, &format!("bridged.{uuid}.bridgeif"))
                .map(|device| json!({ "bridgeif": device }));
            edit.set_base(
                "bridge",
                "bridged",
                Some(&uuid),
                &Saving::default(),
                overlay.as_ref(),
            )
        }))
    });
    api.route("interfaces", "bridge_settings", "del_item", del_item);
    api.route("interfaces", "bridge_settings", "reconfigure", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            if call.method != Method::POST {
                return Ok(json!({ "status": "failed" }));
            }
            let _ = state.configd.configd_run("interface bridge configure");
            crate::base::api_controller_base::run_interface_registration(state);
            Ok(json!({ "status": "ok" }))
        }))
    });
}

/// `delItemAction($uuids)`: every listed bridge (comma-separated) checked first, the first
/// one an interface is assigned to refusing the whole delete; else the base's delete of them
/// all. An empty list (PHP's `empty()`, `"0"` too) checks nothing.
fn del_item(call: Call) -> Pin<Box<dyn Future<Output = Reply> + Send>> {
    let uuids = param(&call, 0).unwrap_or_default();
    if call.method != Method::POST {
        return Box::pin(async { Reply::Json(StatusCode::OK, failed()) });
    }
    Box::pin(BRIDGE.edit(call, move |edit| {
        let listed: Vec<&str> = if crate::php::empty_text(&uuids) {
            Vec::new()
        } else {
            uuids.split(',').collect()
        };
        for uuid in listed {
            if let Some(device) = stored(edit, &format!("bridged.{uuid}.bridgeif")) {
                if let Some((key, text)) = assigned_as(edit.document(), &device) {
                    return Err(Failure::User {
                        message: ferrowall_model::sprintf(
                            edit.ctx
                                .catalog
                                .gettext("Cannot delete bridge. Currently in use by [%s] %s"),
                            &[&key, &text],
                        ),
                        title: edit.ctx.catalog.gettext("Bridge in use").to_string(),
                    });
                }
            }
        }
        edit.del_base("bridged", &uuids)
    }))
}
