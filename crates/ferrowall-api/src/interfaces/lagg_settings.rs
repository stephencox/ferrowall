//! `controllers/OPNsense/Interfaces/Api/LaggSettingsController.php`: LAGG devices.
//!
//! A new LAGG takes the first free `lagg<N>`, and keeps its device name when set. Each save
//! leaves the device in `/tmp/.lagg.todo` (mode 0750) for `interface lagg configure`. A LAGG
//! that an interface or a VLAN uses can't be deleted.

use std::future::Future;
use std::os::unix::fs::PermissionsExt;
use std::pin::Pin;

use ferrowall_model::Backend;
use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use super::{append_line, param};
use crate::base::api_mutable_model_controller_base::{
    failed, Edit, Failure, ModelController, Outcome, Saving,
};
use crate::mvc::router::{Call, Endpoints, Reply};

const LAGG: ModelController = ModelController {
    class: r"OPNsense\Interfaces\Lagg",
    name: "lagg",
};

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub(super) fn routes(api: &mut Endpoints) {
    api.route("interfaces", "lagg_settings", "search_item", |call| {
        Box::pin(LAGG.search_base(call, "lagg", None, Some("descr")))
    });
    api.route("interfaces", "lagg_settings", "get_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(LAGG.get_base(call, "lagg", "lagg", uuid))
    });
    api.route("interfaces", "lagg_settings", "add_item", |call| {
        Box::pin(LAGG.edit(call, add_item))
    });
    api.route("interfaces", "lagg_settings", "set_item", set_item);
    api.route("interfaces", "lagg_settings", "del_item", del_item);
    api.route("interfaces", "lagg_settings", "reconfigure", |call| {
        Box::pin(reconfigure(call))
    });
}

/// `stashUpdate($laggif)`.
fn stash(edit: &mut Edit, device: &str) -> Result<(), Failure> {
    let (_, _, state, _, _) = edit.parts();
    let path = state.system.tmp_dir().join(".lagg.todo");
    append_line(&path, device)
        .and_then(|()| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o750)))
        .map_err(|err| Failure::Other(ferrowall_model::Error::Model(err.to_string())))
}

fn devices(edit: &Edit) -> Vec<String> {
    edit.model
        .get_node_by_reference("lagg")
        .into_iter()
        .flat_map(|laggs| laggs.items())
        .map(|(_, lagg)| {
            lagg.child("laggif")
                .map(|f| f.value().to_string())
                .unwrap_or_default()
        })
        .collect()
}

/// `addItemAction()`: the first free `lagg<N>`.
fn add_item(edit: &mut Edit) -> Outcome {
    let taken = devices(edit);
    let device = (0..)
        .map(|at| format!("lagg{at}"))
        .find(|name| !taken.contains(name))
        .unwrap_or_default();
    let result = edit.add_base(
        "lagg",
        "lagg",
        &Saving::default(),
        Some(&json!({ "laggif": device })),
    )?;
    if result["result"] != "failed" {
        stash(edit, &device)?;
    }
    Ok(result)
}

/// `setItemAction($uuid)`: a stored LAGG keeps its device name.
fn set_item(call: Call) -> Action {
    let uuid = param(&call, 0).unwrap_or_default();
    Box::pin(LAGG.edit(call, move |edit| {
        let stored = edit
            .model
            .get_node_by_reference(&format!("lagg.{uuid}.laggif"))
            .map(|name| name.value().to_string());
        let overlay = stored.as_ref().map(|name| json!({ "laggif": name }));
        let result = edit.set_base(
            "lagg",
            "lagg",
            Some(&uuid),
            &Saving::default(),
            overlay.as_ref(),
        )?;
        if result["result"] != "failed" {
            let device =
                stored.unwrap_or_else(|| crate::php::string(&edit.call.post["lagg"]["laggif"]));
            stash(edit, &device)?;
        }
        Ok(result)
    }))
}

/// What uses `device`: each interface (`interfaces.<key>`) and VLAN (its device), with its
/// description. A VLAN without one shows the last interface's key, as PHP's reuse of `$key`
/// leaves it.
fn uses(edit: &mut Edit, device: &str) -> Vec<(String, String)> {
    let doc = edit.document();
    let text = |node: &ferrowall_model::Element, name: &str| {
        node.child(name).map(|e| e.text()).unwrap_or_default()
    };
    let mut found = Vec::new();
    let mut last_key = String::new();
    for node in doc
        .root
        .child("interfaces")
        .iter()
        .flat_map(|i| i.elements())
    {
        last_key = node.name.clone();
        if text(node, "if") == device {
            let descr = text(node, "descr");
            let label = if crate::php::empty_text(&descr) {
                node.name.clone()
            } else {
                descr
            };
            found.push((format!("interfaces.{}", node.name), label));
        }
    }
    for vlan in doc
        .root
        .child("vlans")
        .iter()
        .flat_map(|v| v.children_named("vlan"))
    {
        if text(vlan, "if") == device {
            let descr = text(vlan, "descr");
            let label = if crate::php::empty_text(&descr) {
                last_key.clone()
            } else {
                descr
            };
            found.push((text(vlan, "vlanif"), label));
        }
    }
    found
}

/// `delItemAction($uuids)`: refused while anything uses the LAGG.
fn del_item(call: Call) -> Action {
    let uuids = param(&call, 0).unwrap_or_default();
    if call.method != Method::POST {
        return Box::pin(async { Reply::Json(StatusCode::OK, failed()) });
    }
    Box::pin(LAGG.edit(call, move |edit| -> Outcome {
        let mut removed = Vec::new();
        for uuid in uuids.split(',').filter(|_| !uuids.is_empty()) {
            let device = edit
                .model
                .get_node_by_reference(&format!("lagg.{uuid}.laggif"))
                .map(|name| name.value().to_string())
                .unwrap_or_default();
            let used = uses(edit, &device);
            if !used.is_empty() {
                let listed: String = used
                    .iter()
                    .map(|(key, label)| {
                        crate::php::htmlspecialchars_noquotes(&format!("\n[{key}] {label}"))
                    })
                    .collect();
                return Err(Failure::User {
                    message: ferrowall_model::sprintf(
                        edit.ctx
                            .catalog
                            .gettext("Cannot delete LAGG. Currently in use by %s"),
                        &[&listed],
                    ),
                    title: edit.ctx.catalog.gettext("LAGG in use").to_string(),
                });
            }
            removed.push(device);
        }
        let result: Value = edit.del_base("lagg", &uuids)?;
        // PHP checks the last device read only.
        if result["result"] != "failed"
            && removed
                .last()
                .is_some_and(|last| !crate::php::empty_text(last))
        {
            for device in removed {
                stash(edit, &device)?;
            }
        }
        Ok(result)
    }))
}

/// `reconfigureAction()`: `interface lagg configure`, on a POST.
async fn reconfigure(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({ "status": "failed" }));
        }
        let _ = state.configd.configd_run("interface lagg configure");
        Ok(json!({ "status": "ok" }))
    })
    .await
}
