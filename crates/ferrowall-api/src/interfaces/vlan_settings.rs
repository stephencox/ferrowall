//! `controllers/OPNsense/Interfaces/Api/VlanSettingsController.php`: VLAN devices.
//!
//! A new VLAN is named `vlan0<N>` (`qinq0<N>` on another VLAN) unless a name is given; a
//! renamed or deleted one leaves its old device in `/tmp/.vlans.removed` for
//! `interface vlan configure` to destroy. A VLAN carrying a QinQ, or assigned as an interface,
//! keeps its name and can't be deleted.

use std::future::Future;
use std::pin::Pin;

use ferrowall_model::Backend;
use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use super::{append_line, assigned, device_names, param};
use crate::base::api_mutable_model_controller_base::{
    failed, Edit, Failure, ModelController, Outcome, Saving,
};
use crate::mvc::router::{Call, Endpoints, Reply};

const VLAN: ModelController = ModelController {
    class: r"OPNsense\Interfaces\Vlan",
    name: "vlan",
    save_requires_admin: false,
};

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("interfaces", "vlan_settings", "get", |call| {
        Box::pin(VLAN.get(call))
    });
    api.route("interfaces", "vlan_settings", "set", |call| {
        Box::pin(VLAN.set(call))
    });
    api.route("interfaces", "vlan_settings", "search_item", |call| {
        Box::pin(search(call))
    });
    api.route("interfaces", "vlan_settings", "get_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(VLAN.get_base(call, "vlan", "vlan", uuid))
    });
    api.route("interfaces", "vlan_settings", "add_item", |call| {
        Box::pin(VLAN.edit(call, |edit| {
            let name = generate_name(edit, None);
            edit.add_base(
                "vlan",
                "vlan",
                &Saving::default(),
                Some(&json!({ "vlanif": name })),
            )
        }))
    });
    api.route("interfaces", "vlan_settings", "set_item", set_item);
    api.route("interfaces", "vlan_settings", "del_item", del_item);
    api.route("interfaces", "vlan_settings", "reconfigure", |call| {
        Box::pin(reconfigure(call))
    });
}

/// `searchItemAction()`: the base's rows by device, an assigned device shown with its
/// interface's description.
async fn search(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        let names = device_names(&doc);
        let mut result = VLAN.search_value(state, call, "vlan", None, Some("vlanif"))?;
        for row in result["rows"].as_array_mut().into_iter().flatten() {
            let device = row["vlanif"].as_str().unwrap_or_default().to_string();
            if let Some((_, name)) = names.iter().find(|(found, _)| *found == device) {
                row["vlanif"] = json!(format!("{device} [{name}]"));
            }
        }
        Ok(result)
    })
    .await
}

/// A field of the posted `vlan`.
fn posted(call: &Call, name: &str) -> String {
    crate::php::string(&call.post["vlan"][name])
}

/// The stored VLANs' `(if, vlanif)`.
fn devices(edit: &Edit) -> Vec<(String, String)> {
    edit.model
        .get_node_by_reference("vlan")
        .into_iter()
        .flat_map(|vlans| vlans.items())
        .map(|(_, vlan)| {
            let value = |tag: &str| {
                vlan.child(tag)
                    .map(|f| f.value().to_string())
                    .unwrap_or_default()
            };
            (value("if"), value("vlanif"))
        })
        .collect()
}

/// `generateVlanIfName($current)`: the name given; a stored legacy `<if>_vlan<tag>` kept;
/// a current new-style name of the same kind kept; else the next number of its prefix.
fn generate_name(edit: &Edit, current: Option<&str>) -> String {
    let parent = posted(edit.call, "if");
    let prefix = if parent.contains("vlan") {
        "qinq"
    } else {
        "vlan"
    };
    let given = posted(edit.call, "vlanif");
    if !crate::php::empty_text(&given) {
        return given;
    }
    let legacy = format!("{parent}_vlan{}", posted(edit.call, "tag"));
    if let Some(current) = current {
        if current == legacy {
            return legacy;
        }
        if !current.contains("_vlan") && current.starts_with(prefix) {
            return current.to_string();
        }
    }
    let highest = devices(edit)
        .into_iter()
        .filter_map(|(_, device)| {
            let digits = device.strip_prefix(prefix)?;
            let numbered = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
            // `(int)filter_var($name, FILTER_SANITIZE_NUMBER_INT)`
            numbered.then(|| digits.parse::<u64>().unwrap_or(0))
        })
        .max()
        .unwrap_or(0);
    // "intentionally insert "0" between prefix and index"
    format!("{prefix}0{}", highest + 1)
}

/// The VLANs built on `device`.
fn children(edit: &Edit, device: &str) -> usize {
    devices(edit)
        .iter()
        .filter(|(parent, _)| parent == device)
        .count()
}

/// The stored `vlanif` of `uuid`, `None` for no such VLAN (or an empty name, PHP's
/// `!= null`).
fn stored_name(edit: &Edit, uuid: &str) -> Option<String> {
    edit.model
        .get_node_by_reference(&format!("vlan.{uuid}.vlanif"))
        .map(|name| name.value().to_string())
        .filter(|name| !name.is_empty())
}

fn refused(field: &str, message: &str, edit: &Edit) -> Value {
    json!({
        "result": "failed",
        "validations": { field: edit.ctx.catalog.gettext(message) },
    })
}

/// `setItemAction($uuid)`.
fn set_item(call: Call) -> Action {
    let uuid = param(&call, 0).unwrap_or_default();
    Box::pin(VLAN.edit(call, move |edit| {
        let old = stored_name(edit, &uuid);
        let new = generate_name(edit, old.as_deref());
        let renamed = old.as_ref().is_some_and(|old| *old != new);
        if renamed && children(edit, old.as_deref().unwrap_or_default()) > 0 {
            return Ok(refused(
                "vlan.vlanif",
                "This VLAN cannot be deleted because it is used in QinQ interfaces.",
                edit,
            ));
        }
        if renamed && assigned(edit.document(), old.as_deref().unwrap_or_default()) {
            let tag = edit
                .model
                .get_node_by_reference(&format!("vlan.{uuid}.tag"))
                .map(|tag| tag.value().to_string())
                .unwrap_or_default();
            return Ok(if posted(edit.call, "tag") != tag {
                refused(
                    "vlan.tag",
                    "Interface is assigned and you cannot change the VLAN tag while assigned.",
                    edit,
                )
            } else {
                refused(
                    "vlan.vlanif",
                    "Interface is assigned and you cannot change the device name while assigned.",
                    edit,
                )
            });
        }
        let overlay = json!({ "vlanif": new });
        let result = edit.set_base(
            "vlan",
            "vlan",
            Some(&uuid),
            &Saving::default(),
            Some(&overlay),
        )?;
        if result["result"] != "failed" && old.as_deref() != Some(new.as_str()) {
            note_removed(edit, old.as_deref().unwrap_or_default())?;
        }
        Ok(result)
    }))
}

/// "store interface name for apply action"
fn note_removed(edit: &mut Edit, device: &str) -> Result<(), Failure> {
    let (_, _, state, _, _) = edit.parts();
    append_line(&state.system.tmp_dir().join(".vlans.removed"), device)
        .map_err(|err| Failure::Other(ferrowall_model::Error::Model(err.to_string())))
}

/// `delItemAction($uuids)`: refused for a VLAN carrying a QinQ or assigned as an interface.
fn del_item(call: Call) -> Action {
    let uuids = param(&call, 0).unwrap_or_default();
    if call.method != Method::POST {
        return Box::pin(async { Reply::Json(StatusCode::OK, failed()) });
    }
    Box::pin(VLAN.edit(call, move |edit| -> Outcome {
        let mut removed = Vec::new();
        for uuid in uuids.split(',').filter(|_| !uuids.is_empty()) {
            let old = stored_name(edit, uuid);
            let device = old.clone().unwrap_or_default();
            if children(edit, &device) > 0 {
                return Err(Failure::user(edit.ctx.catalog.gettext(
                    "This VLAN cannot be deleted because it is used in QinQ interfaces.",
                )));
            }
            if old.is_some() && assigned(edit.document(), &device) {
                return Err(Failure::user(edit.ctx.catalog.gettext(
                    "This VLAN cannot be deleted because it is assigned as an interface.",
                )));
            }
            removed.push(device);
        }
        let result = edit.del_base("vlan", &uuids)?;
        if result["result"] != "failed" {
            for device in removed {
                note_removed(edit, &device)?;
            }
        }
        Ok(result)
    }))
}

/// `reconfigureAction()`: `interface vlan configure`'s answer, trimmed and in lower case.
async fn reconfigure(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({ "status": "failed" }));
        }
        let answer = state
            .configd
            .configd_run("interface vlan configure")
            .unwrap_or_default();
        crate::base::api_controller_base::run_interface_registration(state);
        Ok(json!({ "status": answer.trim().to_lowercase() }))
    })
    .await
}
