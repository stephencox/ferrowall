//! `controllers/OPNsense/Interfaces/Api/VipSettingsController.php`: Virtual IPs: Settings.
//!
//! The page edits a VIP's address as one `network` (`subnet/bits`), which the controller
//! splits for the model and joins for the page, with the model's messages for either part
//! shown on it. A VIP a NAT rule uses keeps its address and can't be deleted, nor a CARP
//! VIP an alias still shares a VHID with; a VIP moved or deleted leaves its old address in
//! `/tmp/delete_vip_<uuid>.todo` for `interface vip configure` to remove.

use std::future::Future;
use std::io::Write;
use std::pin::Pin;

use ferrowall_model::interfaces::where_used;
use ferrowall_model::Backend;
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::param;
use crate::base::api_mutable_model_controller_base::{
    failed, Edit, Failure, ModelController, Outcome, Saving,
};
use crate::mvc::router::{Call, Endpoints, Reply};

const VIP: ModelController = ModelController {
    class: r"OPNsense\Interfaces\Vip",
    name: "vip",
    save_requires_admin: false,
};

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("interfaces", "vip_settings", "get", |call| {
        Box::pin(VIP.get(call))
    });
    api.route("interfaces", "vip_settings", "set", |call| {
        Box::pin(VIP.set(call))
    });
    api.route("interfaces", "vip_settings", "search_item", search_item);
    api.route("interfaces", "vip_settings", "get_item", get_item);
    api.route("interfaces", "vip_settings", "add_item", |call| {
        Box::pin(VIP.edit(call, |edit| {
            let overlay = overlay(edit.call);
            let answer = edit.add_base("vip", "vip", &Saving::default(), overlay.as_ref())?;
            Ok(network_messages(answer))
        }))
    });
    api.route("interfaces", "vip_settings", "set_item", set_item);
    api.route("interfaces", "vip_settings", "del_item", del_item);
    api.route("interfaces", "vip_settings", "get_unused_vhid", |call| {
        Box::pin(VIP.edit(call, |edit| Ok(unused_vhid(edit))))
    });
    api.route("interfaces", "vip_settings", "reconfigure", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            if call.method != Method::POST {
                return Ok(json!({ "status": "failed" }));
            }
            let answer = state
                .configd
                .configd_run("interface vip configure")
                .unwrap_or_default();
            Ok(json!({ "status": answer.trim().to_lowercase() }))
        }))
    });
}

/// `getVipOverlay()`: the posted `network` as `subnet` and `subnet_bits`; without one, both
/// cleared unless both were posted themselves (26.7.10).
fn overlay(call: &Call) -> Option<Value> {
    let network = crate::php::string(&call.post["vip"]["network"]);
    if crate::php::empty_text(&network) {
        let posted = |name: &str| !crate::php::empty(call.post["vip"].get(name));
        return (!posted("subnet") || !posted("subnet_bits"))
            .then(|| json!({ "subnet": "", "subnet_bits": "" }));
    }
    let (subnet, bits) = network.split_once('/').unwrap_or((&network, ""));
    Some(json!({ "subnet": subnet, "subnet_bits": bits }))
}

/// `handleFormValidations()`: the messages of `subnet` and `subnet_bits` moved to
/// `network`, as a list.
fn network_messages(mut answer: Value) -> Value {
    let Some(validations) = answer.get_mut("validations").and_then(Value::as_object_mut) else {
        return answer;
    };
    for field in ["vip.subnet", "vip.subnet_bits"] {
        let Some(moved) = validations.shift_remove(field) else {
            continue;
        };
        let network = validations
            .entry("vip.network")
            .or_insert_with(|| json!([]));
        if !network.is_array() {
            *network = json!([network.clone()]);
        }
        if let Some(list) = network.as_array_mut() {
            match moved {
                Value::Array(messages) => list.extend(messages),
                message => list.push(message),
            }
        }
    }
    answer
}

/// `getUnusedVhidAction()`: the first of 1 to 255 no VIP has.
fn unused_vhid(edit: &Edit) -> Value {
    let used: Vec<String> = items(edit)
        .iter()
        .map(|(_, item)| value(item, "vhid"))
        .filter(|vhid| !crate::php::empty_text(vhid))
        .collect();
    (1..=255)
        .find(|vhid: &u32| !used.contains(&vhid.to_string()))
        .map_or_else(
            || json!({ "status": "not_found" }),
            |vhid| json!({ "vhid": vhid, "status": "ok" }),
        )
}

fn items(edit: &Edit) -> Vec<(String, Map<String, Value>)> {
    edit.model
        .get_node_by_reference("vip")
        .into_iter()
        .flat_map(|vips| vips.items())
        .map(|(uuid, item)| {
            let fields = item
                .items()
                .map(|(tag, field)| (tag.to_string(), json!(field.value())))
                .collect();
            (uuid.to_string(), fields)
        })
        .collect()
}

fn value(item: &Map<String, Value>, tag: &str) -> String {
    item.get(tag).map(crate::php::string).unwrap_or_default()
}

/// The address a moved or deleted VIP leaves for the apply, a link-local one with its
/// interface.
fn todo_address(item: &Map<String, Value>) -> String {
    let subnet = value(item, "subnet");
    if ferrowall_model::is_link_local(&subnet) {
        format!("{subnet}@{}", value(item, "interface"))
    } else {
        subnet
    }
}

/// `file_put_contents("/tmp/delete_vip_{$uuid}.todo", $addr . PHP_EOL, FILE_APPEND)`.
fn leave_for_apply(edit: &mut Edit, uuid: &str, address: &str) -> Result<(), Failure> {
    let (_, _, state, _, _) = edit.parts();
    let path = state
        .system
        .tmp_dir()
        .join(format!("delete_vip_{uuid}.todo"));
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(format!("{address}\n").as_bytes()))
        .map_err(|err| Failure::Other(ferrowall_model::Error::Model(err.to_string())))
}

fn uses(edit: &mut Edit, address: &str) -> Vec<String> {
    let catalog = edit.ctx.catalog;
    where_used(edit.document(), catalog, address)
}

/// `searchItemAction()`: by description, only the posted `mode`s when given.
fn search_item(call: Call) -> Action {
    let modes: Vec<String> = match &call.post["mode"] {
        Value::Array(modes) => modes.iter().map(crate::php::string).collect(),
        Value::Null => Vec::new(),
        one => vec![crate::php::string(one)],
    };
    Box::pin(ModelController::run(call, move |state, call| {
        let wanted = |item: &ferrowall_model::fields::Field| {
            modes.is_empty()
                || modes.iter().any(|mode| {
                    item.child("mode")
                        .is_some_and(|found| found.value() == mode)
                })
        };
        VIP.search_filtered(state, call, "vip", None, Some("descr"), Some(&wanted))
    }))
}

/// `getItemAction($uuid)`: the address as `network`.
fn get_item(call: Call) -> Action {
    let uuid = param(&call, 0);
    Box::pin(ModelController::run(call, move |state, call| {
        let mut answer = VIP.get_value(state, call, "vip", "vip", uuid.as_deref())?;
        // A VIP that isn't there is `[]`, which has no `vip` to index.
        let Some(vip) = answer.get_mut("vip").and_then(Value::as_object_mut) else {
            return Ok(answer);
        };
        let subnet = vip
            .get("subnet")
            .map(crate::php::string)
            .unwrap_or_default();
        let network = if crate::php::empty_text(&subnet) {
            String::new()
        } else {
            let bits = vip
                .get("subnet_bits")
                .map(crate::php::string)
                .unwrap_or_default();
            format!("{subnet}/{bits}")
        };
        vip.insert("network".into(), json!(network));
        vip.shift_remove("subnet");
        vip.shift_remove("subnet_bits");
        Ok(answer)
    }))
}

/// `setItemAction($uuid)`: refused while a NAT rule uses the old address.
fn set_item(call: Call) -> Action {
    let uuid = param(&call, 0).unwrap_or_default();
    Box::pin(VIP.edit(call, move |edit| -> Outcome {
        let stored = items(edit)
            .into_iter()
            .find(|(found, _)| *found == uuid)
            .map(|(_, item)| item);
        let network = crate::php::string(&edit.call.post["vip"]["network"]);
        let subnet = network.split('/').next().unwrap_or_default().to_string();
        let interface = crate::php::string(&edit.call.post["vip"]["interface"]);
        if let Some(stored) = &stored {
            if subnet != value(stored, "subnet") {
                let used = uses(edit, &value(stored, "subnet"));
                if !used.is_empty() {
                    // "we can not validate previous values from the model"
                    let shown: Vec<String> = used.into_iter().take(2).collect();
                    return Ok(json!({
                        "result": "failed",
                        "validations": { "vip.network": shown },
                    }));
                }
            }
        }
        let overlay = overlay(edit.call);
        let answer = network_messages(edit.set_base(
            "vip",
            "vip",
            Some(&uuid),
            &Saving::default(),
            overlay.as_ref(),
        )?);
        // 26.7.10: the old address is left for the apply only once the save validated.
        if !crate::php::empty(answer.get("validations")) {
            return Ok(answer);
        }
        if let Some(stored) = &stored {
            if subnet != value(stored, "subnet") || interface != value(stored, "interface") {
                leave_for_apply(edit, &uuid, &todo_address(stored))?;
            }
        }
        Ok(answer)
    }))
}

/// `delItemAction($uuids)`.
fn del_item(call: Call) -> Action {
    let uuids = param(&call, 0).unwrap_or_default();
    if call.method != Method::POST {
        return Box::pin(async { Reply::Json(StatusCode::OK, failed()) });
    }
    Box::pin(VIP.edit(call, move |edit| -> Outcome {
        let all = items(edit);
        let mut removed = Vec::new();
        for uuid in uuids.split(',').filter(|_| !uuids.is_empty()) {
            let Some((_, item)) = all.iter().find(|(found, _)| found == uuid) else {
                continue;
            };
            let used = uses(edit, &value(item, "subnet"));
            if !used.is_empty() {
                let shown: Vec<String> = used.into_iter().take(5).collect();
                return Err(Failure::User {
                    message: shown.join("<br/>"),
                    title: edit.ctx.catalog.gettext("Item in use by").to_string(),
                });
            }
            if value(item, "mode") == "carp" {
                let vhid = value(item, "vhid");
                let shared = all
                    .iter()
                    .any(|(_, other)| value(other, "mode") == "ipalias" && value(other, "vhid") == vhid);
                if shared {
                    return Err(Failure::User {
                        message: ferrowall_model::sprintf(
                            edit.ctx.catalog.gettext(
                                "Cannot delete CARP Virtual IP, IP Alias with VHID Group %s still exists.",
                            ),
                            &[&vhid],
                        ),
                        title: edit.ctx.catalog.gettext("Error").to_string(),
                    });
                }
            }
            removed.push((uuid.to_string(), todo_address(item)));
        }
        let answer = edit.del_base("vip", &uuids)?;
        if answer["result"] == "deleted" {
            for (uuid, address) in removed {
                leave_for_apply(edit, &uuid, &address)?;
            }
        }
        Ok(answer)
    }))
}
