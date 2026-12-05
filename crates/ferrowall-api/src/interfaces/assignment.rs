//! `controllers/OPNsense/Interfaces/Api/AssignmentController.php`: Interfaces: Assignments,
//! over `OPNsense\Interfaces\NetworkInterface`.
//!
//! A changed, removed or relinked interface only becomes a todo when saved (26.7.10: with its
//! settings as `pending`); `reconfigure` has `interface apply` carry them out first, then,
//! under the lock, removes the deleted ones (and their rules), writes the others' settings
//! into `config.xml`, and reloads the filter. `pending` says whether a todo is waiting.

use std::os::unix::fs::OpenOptionsExt;

use ferrowall_model::network_interface;
use ferrowall_model::{Backend, Document, Element};
use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use super::param;
use crate::base::api_mutable_model_controller_base::{Edit, Failure, ModelController, Outcome};
use crate::mvc::router::{Call, Endpoints, Reply};

const ASSIGNMENT: ModelController = ModelController {
    class: network_interface::CLASS,
    name: "interface",
    save_requires_admin: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("interfaces", "assignment", "get", |call| {
        Box::pin(ASSIGNMENT.get(call))
    });
    api.route("interfaces", "assignment", "set", |call| {
        Box::pin(ASSIGNMENT.set(call))
    });
    api.route("interfaces", "assignment", "search_item", |call| {
        Box::pin(ASSIGNMENT.search_base(call, "interface", None, None))
    });
    api.route("interfaces", "assignment", "get_item", |call| {
        let name = param(&call, 0);
        Box::pin(ASSIGNMENT.get_base(call, "interface", "interface", name))
    });
    api.route("interfaces", "assignment", "add_item", |call| {
        Box::pin(add_item(call))
    });
    api.route("interfaces", "assignment", "set_item", |call| {
        let name = param(&call, 0);
        Box::pin(ASSIGNMENT.set_base(call, "interface", "interface", name))
    });
    api.route("interfaces", "assignment", "del_item", |call| {
        let names = param(&call, 0).unwrap_or_default();
        Box::pin(del_item(call, names))
    });
    api.route("interfaces", "assignment", "reconfigure", |call| {
        Box::pin(reconfigure(call))
    });
    api.route("interfaces", "assignment", "pending", |call| {
        Box::pin(async move {
            let todo = network_interface::todo_file(call.state.system.php_tmp_dir());
            let status = if todo.exists() { "pending" } else { "ok" };
            Reply::Json(StatusCode::OK, json!({ "status": status }))
        })
    });
}

/// The interfaces' keys as the config holds them.
fn assigned(document: &Document) -> Vec<String> {
    document
        .root
        .child("interfaces")
        .into_iter()
        .flat_map(Element::elements)
        .map(|node| node.name.clone())
        .collect()
}

/// `addItemAction()`: `addBase()`, its uuid the new interface's key once saved (26.7.10's
/// `serializeToConfig()` gives the node its `optN` as its uuid).
async fn add_item(call: Call) -> Reply {
    ASSIGNMENT
        .edit(call, |edit| -> Outcome {
            let before = assigned(edit.document());
            let mut answer = edit.add_base(
                "interface",
                "interface",
                &crate::base::api_mutable_model_controller_base::Saving::default(),
                None,
            )?;
            if answer["result"] == "saved" {
                if let Some(key) = assigned(edit.document())
                    .into_iter()
                    .find(|key| !before.contains(key))
                {
                    answer["uuid"] = json!(key);
                }
            }
            Ok(answer)
        })
        .await
}

/// The sections whose members may name an interface, and the message for one that does.
const MEMBERSHIPS: [(&str, &str); 4] = [
    (
        "ifgroups/ifgroupentry",
        "The interface is part of a group. Please remove it from the group to continue",
    ),
    (
        "bridges/bridged",
        "The interface is part of a bridge. Please remove it from the bridge to continue",
    ),
    (
        "gres/gre",
        "The interface is part of a gre tunnel. Please delete the tunnel to continue",
    ),
    (
        "gifs/gif",
        "The interface is part of a gif tunnel. Please delete the tunnel to continue",
    ),
];

/// The items at `path` (`bridges/bridged`): the children `bridged` of `bridges`.
fn items<'a>(document: &'a Document, path: &'a str) -> Vec<&'a Element> {
    let (section, tag) = path.split_once('/').unwrap_or((path, ""));
    document
        .root
        .child(section)
        .into_iter()
        .flat_map(|found| found.children_named(tag))
        .collect()
}

fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// Whether `node`'s `members` or `if` name `name` (a VIP's `_vip<n>` taken off).
fn names(node: &Element, name: &str) -> bool {
    ["members", "if"].iter().any(|tag| {
        text(node, tag)
            .split(',')
            .filter(|member| !member.is_empty())
            .any(|member| member.split("_vip").next() == Some(name))
    })
}

/// `delItemAction($ifnames)`: refused for an interface in a group, bridge or tunnel, or
/// locked, checked as PHP orders them (each kind of membership, then the lock, per name).
async fn del_item(call: Call, names_posted: String) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({ "status": "failed" }));
    }
    ASSIGNMENT
        .edit(call, move |edit| -> Outcome {
            for (path, message) in MEMBERSHIPS {
                for name in names_posted.split(',') {
                    refuse_if_used(edit, path, message, name)?;
                }
            }
            edit.del_base("interface", &names_posted)
        })
        .await
}

fn refuse_if_used(edit: &mut Edit, path: &str, message: &str, name: &str) -> Result<(), Failure> {
    let catalog = edit.ctx.catalog;
    let doc = edit.document();
    if items(doc, path).iter().any(|node| names(node, name)) {
        return Err(Failure::User {
            message: catalog.gettext(message).to_string(),
            title: ferrowall_model::sprintf(catalog.gettext("[%s] in use"), &[name]),
        });
    }
    let locked = doc
        .root
        .child("interfaces")
        .and_then(|interfaces| interfaces.child(name))
        .is_some_and(|node| !crate::php::empty_text(&text(node, "lock")));
    if locked {
        return Err(Failure::User {
            message: catalog
                .gettext("Interface locked, unset lock first before removal")
                .to_string(),
            title: catalog.gettext("locked").to_string(),
        });
    }
    Ok(())
}

/// The rule sections `cleanRules()` goes through, as paths of their rules.
const RULES: [&str; 7] = [
    "filter/rule",
    "nat/rule",
    "nat/outbound/rule",
    "OPNsense/Firewall/Filter/rules/rule",
    "OPNsense/Firewall/Filter/snatrules/rule",
    "OPNsense/Firewall/Filter/npt/rule",
    "OPNsense/Firewall/Filter/onetoone/rule",
];

/// `cleanRules($ifname)`: a rule on that interface alone goes; one on others too keeps them.
fn clean_rules(document: &mut Document, name: &str) {
    for path in RULES {
        let mut parts: Vec<&str> = path.split('/').collect();
        let tag = parts.pop().unwrap_or_default();
        let Some(section) = parts
            .iter()
            .try_fold(&mut document.root, |element, part| element.child_mut(part))
        else {
            continue;
        };
        section.children.retain_mut(|node| {
            let ferrowall_model::Node::Element(rule) = node else {
                return true;
            };
            if rule.name != tag {
                return true;
            }
            let interfaces = text(rule, "interface");
            let listed: Vec<&str> = interfaces.split(',').collect();
            if !listed.contains(&name) {
                return true;
            }
            let rest: Vec<&str> = listed.into_iter().filter(|found| *found != name).collect();
            if rest.is_empty() {
                return false;
            }
            if let Some(interface) = rule.child_mut("interface") {
                interface.set_text(&rest.join(","));
            }
            true
        });
    }
}

/// What the apply never keeps: the advanced DHCP settings the page doesn't offer.
const REMOVED: [&str; 4] = [
    "adv_dhcp6_config_advanced",
    "adv_dhcp6_config_file_override",
    "adv_dhcp_config_advanced",
    "adv_dhcp_config_file_override",
];

/// `reconfigureAction()` (26.7.10): refused to a read-only user; the todo locked while it
/// runs; `interface apply` first, then each todo carried into the config under the lock (a
/// deleted interface removed with its rules; any other given its pending settings, the keys
/// it no longer has removed), the todo removed and the filter reloaded.
async fn reconfigure(call: Call) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({ "status": "failed" }));
    }
    if let Some(refused) = crate::base::api_mutable_model_controller_base::read_only_refusal(&call)
    {
        return refused;
    }
    // "lock status file while processing" (FileObject 'a+', 0660): rc.newwanip's
    // interfaces_merge_pending() reads it while this holds it.
    let todo = network_interface::todo_file(call.state.system.php_tmp_dir());
    let held = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o660)
        .open(&todo)
        .and_then(|file| file.lock().map(|()| file));
    let Ok(_held) = held else {
        return Reply::Json(StatusCode::OK, json!({ "status": "failed" }));
    };
    let state = std::sync::Arc::clone(&call.state);
    let applied =
        tokio::task::spawn_blocking(move || state.configd.configd_run("interface apply")).await;
    if !matches!(&applied, Ok(Ok(answer)) if answer.trim() == "OK") {
        return Reply::Json(StatusCode::OK, json!({ "status": "failed" }));
    }
    ASSIGNMENT
        .edit(call, |edit| -> Outcome {
            let (_, _, state, _, _) = edit.parts();
            let tmp = state.system.php_tmp_dir().to_path_buf();
            let todos = network_interface::pending(&tmp);
            let pending: Vec<(String, serde_json::Map<String, Value>)> = todos
                .keys()
                .filter_map(|name| {
                    edit.model
                        .get_node_by_reference(&format!("interface.{name}"))
                        .map(|item| (name.clone(), network_interface::to_legacy(item, true)))
                })
                .collect();
            let doc = edit.document();
            for (name, todo) in &todos {
                let exists = doc
                    .root
                    .child("interfaces")
                    .is_some_and(|interfaces| interfaces.child(name).is_some());
                if !exists {
                    continue;
                }
                if todo["pending_action"].as_str() == Some("delete") {
                    clean_rules(doc, name);
                    if let Some(interfaces) = doc.root.child_mut("interfaces") {
                        interfaces.children.retain(|node| {
                            !matches!(node, ferrowall_model::Node::Element(found) if found.name == *name)
                        });
                    }
                    continue;
                }
                // "update pending changes"
                let Some((_, settings)) = pending.iter().find(|(found, _)| found == name) else {
                    continue;
                };
                let Some(node) = doc
                    .root
                    .child_mut("interfaces")
                    .and_then(|interfaces| interfaces.child_mut(name))
                else {
                    continue;
                };
                let mut removals: Vec<String> = REMOVED.iter().map(|key| key.to_string()).collect();
                removals.extend(
                    node.elements()
                        .map(|child| child.name.clone())
                        .filter(|key| !settings.contains_key(key)),
                );
                node.children.retain(|child| {
                    !matches!(child, ferrowall_model::Node::Element(found) if removals.contains(&found.name))
                });
                for (key, value) in settings {
                    let text = crate::php::string(value);
                    match node.child_mut(key) {
                        Some(found) => found.set_text(&text),
                        None => node.append_element(key).set_text(&text),
                    }
                }
            }
            edit.save_config()?;
            network_interface::flush(&tmp)
                .map_err(|err| Failure::Other(ferrowall_model::Error::Model(err.to_string())))?;
            // "exec filter reload after doing accounting", detached as PHP runs it.
            let (_, _, state, _, _) = edit.parts();
            let _ = state.configd.run_detached("filter reload skip_alias");
            Ok(json!({ "status": "ok" }) as Value)
        })
        .await
}
