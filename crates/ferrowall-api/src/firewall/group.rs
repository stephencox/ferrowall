//! `controllers/OPNsense/Firewall/Api/GroupController.php`: the interface groups.
//!
//! A rename rewrites the rules that use the group (their interfaces, networks and NAT
//! targets) in the same save, and then registers the interfaces again; a group a rule uses
//! isn't deleted. Apply registers the groups as interfaces and reloads the filter.

use ferrowall_model::firewall::group as model;
use ferrowall_model::Backend;
use hyper::Method;
use serde_json::json;

use super::param;
use crate::base::api_mutable_model_controller_base::{Failure, ModelController, Saving};
use crate::mvc::router::{Call, Endpoints, Reply};

const GROUP: ModelController = ModelController {
    class: r"OPNsense\Firewall\Group",
    name: "group",
    save_requires_admin: false,
};

const ITEMS: &str = "ifgroupentry";

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("firewall", "group", "get", |call| Box::pin(GROUP.get(call)));
    api.route("firewall", "group", "set", |call| Box::pin(GROUP.set(call)));
    api.route("firewall", "group", "search_item", |call| {
        Box::pin(GROUP.search_base(call, ITEMS, None, Some("ifname")))
    });
    api.route("firewall", "group", "get_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(GROUP.get_base(call, "group", ITEMS, uuid))
    });
    api.route("firewall", "group", "add_item", |call| {
        Box::pin(GROUP.add_base(call, "group", ITEMS))
    });
    api.route("firewall", "group", "set_item", |call| {
        Box::pin(set_item(call))
    });
    api.route("firewall", "group", "del_item", |call| {
        Box::pin(del_item(call))
    });
    api.route("firewall", "group", "reconfigure", |call| {
        Box::pin(reconfigure(call))
    });
}

/// `setItemAction($uuid)`: a rename refactored into the rules, the base's set, then (when
/// a rule changed, whatever the save did) the interface registration (26.7.10:
/// `runInterfaceRegistration()`, which also refreshes the assignable devices).
async fn set_item(call: Call) -> Reply {
    let uuid = param(&call, 0);
    GROUP
        .edit(call, move |edit| {
            let reference = format!("{ITEMS}.{}", uuid.clone().unwrap_or_default());
            let old = edit
                .model
                .get_node_by_reference(&reference)
                .and_then(|item| item.child("ifname"))
                .map(|name| name.value().to_string());
            let posted = edit
                .call
                .post
                .get("group")
                .filter(|_| edit.call.method == Method::POST);
            let mut refactored = false;
            if let (Some(old), Some(posted)) = (old, posted) {
                let new = crate::php::string(&posted["ifname"]);
                if new != old {
                    refactored = model::refactor(edit.document(), &old, &new);
                }
            }
            let result = edit.set_base("group", ITEMS, uuid.as_deref(), &Saving::default(), None);
            if refactored {
                let (_, _, state, _, _) = edit.parts();
                crate::base::api_controller_base::run_interface_registration(state);
            }
            result
        })
        .await
}

/// `delItemAction($uuids)`: every listed group (comma-separated) checked first, the first one
/// in use refusing the whole delete with every rule that uses it; else the base's delete of
/// them all. An empty list (PHP's `empty()`, `"0"` too) checks nothing.
async fn del_item(call: Call) -> Reply {
    let uuids = param(&call, 0).unwrap_or_default();
    GROUP
        .edit(call, move |edit| {
            let listed: Vec<&str> = if crate::php::empty_text(&uuids) {
                Vec::new()
            } else {
                uuids.split(',').collect()
            };
            for uuid in listed {
                let name = edit
                    .model
                    .get_node_by_reference(&format!("{ITEMS}.{uuid}"))
                    .and_then(|item| item.child("ifname"))
                    .map(|name| name.value().to_string())
                    .filter(|name| !name.is_empty());
                let uses = name
                    .map(|name| model::where_used(edit.ctx.document, &name))
                    .unwrap_or_default();
                if !uses.is_empty() {
                    let listed: String = uses
                        .iter()
                        .map(|(path, description)| {
                            crate::php::htmlspecialchars_noquotes(&format!(
                                "\n[{path}] {description}"
                            ))
                        })
                        .collect();
                    return Err(Failure::User {
                        message: ferrowall_model::sprintf(
                            edit.ctx
                                .catalog
                                .gettext("Cannot delete group. Currently in use by %s"),
                            &[&listed],
                        ),
                        title: edit.ctx.catalog.gettext("Group in use").into(),
                    });
                }
            }
            edit.del_base(ITEMS, &uuids)
        })
        .await
}

/// `reconfigureAction()`: the groups registered as interfaces, the filter reloaded.
async fn reconfigure(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({ "status": "failed" }));
        }
        // configdRun() answers '' for a step that fails, and PHP carries on.
        crate::base::api_controller_base::run_interface_registration(state);
        state
            .configd
            .configd_run("filter reload skip_alias")
            .unwrap_or_default();
        Ok(json!({ "status": "ok" }))
    })
    .await
}
