//! `controllers/OPNsense/Interfaces/Api/WirelessSettingsController.php` (26.7.11): Interfaces:
//! Wireless, the clones of `OPNsense\Interfaces\Wlan` posted as `wireless`.
//!
//! A clone saved without a device name gets the first free `<radio>_wlan<N>` (from 1, by
//! the radio's other clones); one assigned to an interface isn't deleted; `reconfigure`
//! answers `interface wlan configure` in lower case and registers the interfaces. A posted
//! device name (`wireless.cloneif`) is dropped before an add or set, as 26.7.11's
//! `unset($_POST['wireless']['cloneif'])` drops it (upstream row 76, fixed there).

use ferrowall_model::{Backend, Element};
use hyper::{Method, StatusCode};
use serde_json::json;

use super::param;
use crate::base::api_mutable_model_controller_base::{
    failed, Failure, Hooked, ModelController, Saving,
};
use crate::mvc::router::{Call, Endpoints, Reply};

const MODEL: ModelController = ModelController {
    class: r"OPNsense\Interfaces\Wlan",
    name: "wireless",
    save_requires_admin: false,
};

/// `unset($_POST['wireless']['cloneif'])`: the device name is the controller's to choose.
fn without_clone_name(mut call: Call) -> Call {
    if let Some(wireless) = call
        .post
        .get_mut("wireless")
        .and_then(|w| w.as_object_mut())
    {
        wireless.shift_remove("cloneif");
    }
    call
}

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("interfaces", "wireless_settings", "get", |call| {
        Box::pin(MODEL.get(call))
    });
    api.route("interfaces", "wireless_settings", "set", |call| {
        Box::pin(MODEL.set(call))
    });
    api.route("interfaces", "wireless_settings", "search_item", |call| {
        Box::pin(MODEL.search_base(call, "clone", None, None))
    });
    api.route("interfaces", "wireless_settings", "get_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(MODEL.get_base(call, "wireless", "clone", uuid))
    });
    api.route("interfaces", "wireless_settings", "add_item", |call| {
        Box::pin(MODEL.add_base_with(without_clone_name(call), "wireless", "clone", saving()))
    });
    api.route("interfaces", "wireless_settings", "set_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(MODEL.set_base_with(
            without_clone_name(call),
            "wireless",
            "clone",
            uuid,
            saving(),
        ))
    });
    api.route("interfaces", "wireless_settings", "del_item", |call| {
        let uuids = param(&call, 0).unwrap_or_default();
        Box::pin(async move {
            if call.method != Method::POST {
                return Reply::Json(StatusCode::OK, failed());
            }
            MODEL
                .edit(call, move |edit| {
                    for uuid in uuids.split(',') {
                        let Some(device) = edit
                            .model
                            .get_node_by_reference(&format!("clone.{uuid}.cloneif"))
                            .map(|field| field.value().to_string())
                        else {
                            continue;
                        };
                        if let Some(name) = assigned_to(edit.document(), &device) {
                            let catalog = &edit.ctx.catalog;
                            return Err(Failure::User {
                                message: ferrowall_model::sprintf(
                                    catalog.gettext(
                                        "This wireless clone cannot be deleted because it is assigned to interface '%s'.",
                                    ),
                                    &[&name],
                                ),
                                title: catalog.gettext("Wireless").to_string(),
                            });
                        }
                    }
                    edit.del_base("clone", &uuids)
                })
                .await
        })
    });
    api.route("interfaces", "wireless_settings", "reconfigure", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            if call.method != Method::POST {
                return Ok(json!({ "status": "failed" }));
            }
            let answer = state
                .configd
                .configd_run("interface wlan configure")
                .unwrap_or_default();
            crate::base::api_controller_base::run_interface_registration(state);
            Ok(json!({ "status": answer.trim().to_lowercase() }))
        }))
    });
}

fn saving() -> Saving {
    Saving {
        hook: Some(name_clone),
        audit: None,
    }
}

/// The interface (its description, else its key in capitals) whose device is `device`, of
/// every interface in the config.
fn assigned_to(document: &ferrowall_model::Document, device: &str) -> Option<String> {
    document
        .root
        .child("interfaces")
        .into_iter()
        .flat_map(Element::elements)
        .find(|node| node.child("if").map(Element::text).as_deref() == Some(device))
        .map(|node| {
            let descr = node.child("descr").map(Element::text).unwrap_or_default();
            if descr.is_empty() {
                node.name.to_uppercase()
            } else {
                descr
            }
        })
}

/// `setBaseHook()`: a clone without a device name gets `<radio>_wlan<N>`, the first `N` from
/// 1 that none of the radio's other clones has.
fn name_clone(hooked: &mut Hooked) -> Result<(), Failure> {
    let reference = hooked.reference.to_string();
    let Some(node) = hooked.model.get_node_by_reference(&reference) else {
        return Ok(());
    };
    let value = |tag: &str| {
        node.child(tag)
            .map(|field| field.value().to_string())
            .unwrap_or_default()
    };
    if !value("cloneif").is_empty() {
        return Ok(());
    }
    let radio = value("if");
    let own = reference.rsplit('.').next().unwrap_or_default().to_string();
    let names: Vec<String> = hooked
        .model
        .get_node_by_reference("clone")
        .into_iter()
        .flat_map(|array| array.items())
        .filter(|(uuid, clone)| {
            *uuid != own && clone.child("if").map(|field| field.value()) == Some(radio.as_str())
        })
        .map(|(_, clone)| {
            clone
                .child("cloneif")
                .map(|field| field.value().to_string())
                .unwrap_or_default()
        })
        .collect();
    let name = (1..)
        .map(|n| format!("{radio}_wlan{n}"))
        .find(|name| !names.contains(name))
        .unwrap_or_default();
    if let Some(field) = hooked
        .model
        .get_node_by_reference_mut(&format!("{reference}.cloneif"))
    {
        field.set_value(&name);
    }
    Ok(())
}
