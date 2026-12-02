//! `controllers/OPNsense/Wireguard/Api/ClientController.php`: the peers. A peer's
//! instances are the instances' own `peers` lists (the peer's `servers` is volatile,
//! `ClientField` fills it), so setting, adding and deleting a peer edits those lists too,
//! written in the same save as the peer and only when it is saved; a generated PSK; the
//! instances' names for the grid's filter.

use hyper::Method;
use serde_json::{json, Value};

use super::{param, CLIENT, SERVER};
use crate::base::api_mutable_model_controller_base::{
    parameter, Failure, Hooked, ModelController, Saving,
};
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::php;
use crate::AppState;
use ferrowall_model::{Backend, Context, Document, Error};

const CLIENTS: &str = "clients.client";

pub(super) fn routes(api: &mut Endpoints) {
    api.route("wireguard", "client", "psk", |call| Box::pin(psk(call)));
    api.route("wireguard", "client", "list_servers", |call| {
        Box::pin(list_servers(call))
    });
    api.route("wireguard", "client", "search_client", |call| {
        Box::pin(search_client(call))
    });
    api.route("wireguard", "client", "get_client", |call| {
        let uuid = param(&call, 0);
        Box::pin(CLIENT.get_base(call, "client", CLIENTS, uuid))
    });
    api.route("wireguard", "client", "add_client", |call| {
        Box::pin(set_client(call, None))
    });
    api.route("wireguard", "client", "set_client", |call| {
        let uuid = param(&call, 0);
        Box::pin(set_client(call, Some(uuid)))
    });
    api.route("wireguard", "client", "del_client", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(del_client(call, uuid))
    });
    api.route("wireguard", "client", "toggle_client", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        let enabled = param(&call, 1);
        Box::pin(CLIENT.toggle_base(call, CLIENTS, uuid, enabled))
    });
}

/// `pskAction()`: configd's key, trimmed, whatever the method.
async fn psk(call: Call) -> Reply {
    ModelController::run(call, |state, _| {
        let answer = state
            .configd
            .configd_run("wireguard gen_psk")
            .unwrap_or_default();
        Ok(json!({ "psk": php::trim(&answer), "status": "ok" }))
    })
    .await
}

/// `listServersAction()`: each instance's uuid and name, for a GET.
async fn list_servers(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::GET {
            return Ok(json!({ "status": "failed" }));
        }
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        crate::base::api_mutable_model_controller_base::with_context(
            state,
            &doc,
            &call.catalog,
            |ctx| {
                let servers = SERVER.load(state, ctx)?;
                let rows: Vec<Value> = servers
                    .get_node_by_reference("servers.server")
                    .map(|array| {
                        array
                            .items()
                            .map(|(uuid, node)| {
                                let name = node.child("name").map(|n| n.value()).unwrap_or("");
                                json!({ "uuid": uuid, "name": name })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(json!({ "rows": rows, "status": "ok" }))
            },
        )
    })
    .await
}

/// `searchClientAction()`: the peers, only those on one of the posted `servers` when that
/// isn't empty (`array_intersect()` of the peer's `servers` with it). `servers` that isn't
/// a list fails as PHP's `array_intersect()` does, once there is a peer to filter.
async fn search_client(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let servers = parameter(call, "servers");
        let wanted: Option<Vec<String>> = match &servers {
            _ if php::empty(servers.as_ref()) => None,
            Some(Value::Array(list)) => Some(list.iter().map(php::string).collect()),
            Some(Value::Object(map)) => Some(map.values().map(php::string).collect()),
            _ => Some(Vec::new()),
        };
        let scalar =
            wanted.is_some() && !matches!(servers, Some(Value::Array(_) | Value::Object(_)));
        let failed = std::sync::atomic::AtomicBool::new(false);
        let filter = |record: &ferrowall_model::fields::Field| {
            if scalar {
                failed.store(true, std::sync::atomic::Ordering::Relaxed);
                return false;
            }
            match &wanted {
                None => true,
                Some(wanted) => record
                    .child("servers")
                    .map_or("", |servers| servers.value())
                    .split(',')
                    .any(|server| wanted.iter().any(|want| want == server)),
            }
        };
        let answer = CLIENT.search_filtered(state, call, CLIENTS, None, None, Some(&filter))?;
        if failed.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Failure::Other(Error::Model(
                "array_intersect(): Argument #2 must be of type array".into(),
            )));
        }
        Ok(answer)
    })
    .await
}

/// A stored list as PHP reads it: `array_filter(explode(',', $value))`, which drops empty
/// entries and `"0"`.
fn listed(value: &str) -> Vec<String> {
    value
        .split(',')
        .filter(|entry| !php::empty_text(entry))
        .map(String::from)
        .collect()
}

/// `(new Server())->servers->server->iterateItems()`, each instance's `peers` given to
/// `change` (its uuid and the listed peers), which answers the new list or `None` to leave
/// it; then `$mdl->serializeToConfig(false, true)` into `doc`.
pub(super) fn edit_servers(
    state: &AppState,
    ctx: &Context,
    doc: &mut Document,
    mut change: impl FnMut(&str, &[String]) -> Option<Vec<String>>,
) -> Result<(), Failure> {
    let mut servers = SERVER.load(state, ctx)?;
    if let Some(array) = servers.get_node_by_reference_mut("servers.server") {
        let uuids: Vec<String> = array.items().map(|(uuid, _)| uuid.to_string()).collect();
        for uuid in uuids {
            let Some(field) = array
                .child_mut(&uuid)
                .and_then(|node| node.child_mut("peers"))
            else {
                continue;
            };
            if let Some(peers) = change(&uuid, &listed(field.value())) {
                field.set_value(&peers.join(","));
            }
        }
    }
    servers.serialize_to_config(doc, ctx, false, true)?;
    Ok(())
}

/// The peer's instances as `setClientAction()` reads them from the posted `client`.
fn posted_servers(call: &Call) -> Vec<String> {
    let servers = call
        .post
        .get("client")
        .and_then(|client| client.get("servers"));
    if php::empty(servers) {
        return Vec::new();
    }
    servers
        .map(php::string)
        .unwrap_or_default()
        .split(',')
        .map(String::from)
        .collect()
}

/// `in_array($needle, $list)`: PHP's loose comparison.
fn in_array(needle: &str, list: &[String]) -> bool {
    list.iter().any(|entry| php::loose_eq(needle, entry))
}

/// `setClientAction()`'s edit of the instances, run by the save once the peer validated:
/// the peer dropped from the instances not posted, added (last) to those posted.
fn link_hook(hooked: &mut Hooked) -> Result<(), Failure> {
    if hooked.call.method != Method::POST || php::empty(hooked.call.post.get("client")) {
        return Ok(());
    }
    let peer = hooked
        .reference
        .strip_prefix("clients.client.")
        .unwrap_or_default()
        .to_string();
    let servers = posted_servers(hooked.call);
    edit_servers(hooked.state, hooked.ctx, hooked.document, |key, peers| {
        let listed = in_array(&peer, peers);
        let wanted = in_array(key, &servers);
        if listed && !wanted {
            Some(peers.iter().filter(|p| **p != peer).cloned().collect())
        } else if !listed && wanted {
            let mut peers = peers.to_vec();
            peers.push(peer.clone());
            Some(peers)
        } else {
            None
        }
    })
}

/// `setClientAction($uuid)`, and `addClientAction()` (`uuid` `None`): a new peer's uuid is
/// made first, and answered when it saved.
async fn set_client(call: Call, uuid: Option<Option<String>>) -> Reply {
    let adding = uuid.is_none();
    let uuid = match uuid {
        Some(uuid) => uuid,
        None if call.method == Method::POST && !php::empty(call.post.get("client")) => {
            Some(ferrowall_model::generate_uuid())
        }
        None => None,
    };
    CLIENT
        .edit(call, move |edit| {
            let saving = Saving {
                hook: Some(link_hook),
                audit: None,
            };
            let mut result = edit.set_base("client", CLIENTS, uuid.as_deref(), &saving, None)?;
            if adding && result["result"] == "saved" {
                result["uuid"] = json!(uuid);
            }
            Ok(result)
        })
        .await
}

/// `delClientAction($uuid)`: for a POST, `$uuid` (as given, a list too) dropped from every
/// instance listing it, then the base's delete, which saves both only when it deleted.
async fn del_client(call: Call, uuid: String) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(hyper::StatusCode::OK, json!({ "result": "failed" }));
    }
    CLIENT
        .edit(call, move |edit| {
            let (_, doc, state, _, ctx) = edit.parts();
            edit_servers(state, ctx, doc, |_, peers| {
                in_array(&uuid, peers)
                    .then(|| peers.iter().filter(|p| **p != uuid).cloned().collect())
            })?;
            edit.del_base(CLIENTS, &uuid)
        })
        .await
}
