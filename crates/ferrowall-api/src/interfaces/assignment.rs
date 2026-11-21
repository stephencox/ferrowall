//! `controllers/OPNsense/Interfaces/Api/AssignmentController.php`: Interfaces: Assignments,
//! over `OPNsense\Interfaces\NetworkInterface`.
//!
//! A removed or relinked interface only becomes a todo when saved; `reconfigure` has
//! `interface apply` reset them first, then, under the lock, removes the deleted ones (and
//! their rules) and relinks the others in `config.xml`, and reloads the filter.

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
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("interfaces", "assignment", "search_item", |call| {
        Box::pin(ASSIGNMENT.search_base(call, "interface", None, None))
    });
    api.route("interfaces", "assignment", "get_item", |call| {
        let name = param(&call, 0);
        Box::pin(ASSIGNMENT.get_base(call, "interface", "interface", name))
    });
    api.route("interfaces", "assignment", "add_item", |call| {
        Box::pin(ASSIGNMENT.add_base(call, "interface", "interface"))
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

/// `reconfigureAction()`: `interface apply` first, then each todo carried into the config
/// under the lock, the todo removed and the filter reloaded.
async fn reconfigure(call: Call) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({ "status": "failed" }));
    }
    let state = std::sync::Arc::clone(&call.state);
    let applied =
        tokio::task::spawn_blocking(move || state.configd.configd_run("interface apply")).await;
    if !matches!(&applied, Ok(Ok(answer)) if answer.trim() == "OK") {
        return Reply::Json(StatusCode::OK, json!({ "status": "failed" }));
    }
    ASSIGNMENT
        .edit(call, |edit| -> Outcome {
            let (_, _, state, _, _) = edit.parts();
            let tmp = state.system.tmp_dir().to_path_buf();
            let todos = network_interface::pending(&tmp);
            let doc = edit.document();
            for (name, todo) in &todos {
                let exists = doc
                    .root
                    .child("interfaces")
                    .is_some_and(|interfaces| interfaces.child(name).is_some());
                if !exists {
                    continue;
                }
                match todo["pending_action"].as_str() {
                    Some("delete") => {
                        clean_rules(doc, name);
                        if let Some(interfaces) = doc.root.child_mut("interfaces") {
                            interfaces.children.retain(|node| {
                                !matches!(node, ferrowall_model::Node::Element(found) if found.name == *name)
                            });
                        }
                    }
                    Some("relink") => {
                        let device = crate::php::string(&todo["pending_if"]);
                        if let Some(node) = doc
                            .root
                            .child_mut("interfaces")
                            .and_then(|interfaces| interfaces.child_mut(name))
                        {
                            match node.child_mut("if") {
                                Some(found) => found.set_text(&device),
                                None => node.append_element("if").set_text(&device),
                            }
                        }
                    }
                    _ => {}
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
