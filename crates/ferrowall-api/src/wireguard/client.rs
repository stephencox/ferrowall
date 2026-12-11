//! `controllers/OPNsense/Wireguard/Api/ClientController.php`: the peers. A peer's
//! instances are the instances' own `peers` lists (the peer's `servers` is volatile,
//! `ClientField` fills it), so setting, adding and deleting a peer edits those lists too,
//! written in the same save as the peer and only when it is saved; a generated PSK; the
//! instances' names for the grid's filter.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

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
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("wireguard", "client", "get", |call| {
        Box::pin(super::CLIENT.get(call))
    });
    api.route("wireguard", "client", "set", |call| {
        Box::pin(super::CLIENT.set(call))
    });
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
        // `$uuid` is a required argument: without one there is no action to call.
        match param(&call, 0).filter(|uuid| !uuid.is_empty()) {
            Some(uuid) => Box::pin(set_client(call, Some(uuid))),
            None => Box::pin(async {
                Reply::Error(
                    hyper::StatusCode::NOT_FOUND,
                    json!({ "errorMessage": "Endpoint not found" }),
                )
            }),
        }
    });
    api.route("wireguard", "client", "del_client", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(del_client(call, uuid))
    });
    api.route("wireguard", "client", "get_client_builder", |call| {
        Box::pin(CLIENT.get_base(call, "configbuilder", CLIENTS, None))
    });
    api.route("wireguard", "client", "add_client_builder", |call| {
        Box::pin(add_client_builder(call))
    });
    api.route("wireguard", "client", "get_server_info", |call| {
        let uuid = param(&call, 0);
        Box::pin(get_server_info(call, uuid))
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

/// `setClientAction($uuid)`, and `addClientAction()` (`uuid` `None`): when `$uuid` is
/// `empty()` (none, or `0`) a new peer's uuid is made first, and answered when it saved.
async fn set_client(call: Call, uuid: Option<String>) -> Reply {
    let adding = uuid.as_deref().is_none_or(php::empty_text);
    let uuid = match uuid {
        Some(uuid) if !adding => Some(uuid),
        _ if call.method == Method::POST && !php::empty(call.post.get("client")) => {
            Some(ferrowall_model::generate_uuid())
        }
        _ => None,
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

/// `delClientAction($uuid)`: for a POST, each peer `$uuid` lists dropped from every instance
/// listing one, then the base's delete, which saves both only when it deleted.
async fn del_client(call: Call, uuid: String) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(hyper::StatusCode::OK, json!({ "result": "failed" }));
    }
    CLIENT
        .edit(call, move |edit| {
            // 26.7.11: every listed peer (`explode(',', $uuid)`) dropped from each instance
            // that lists one of them (`array_intersect()`/`array_diff()`, string equality).
            let uuids: Vec<String> = uuid.split(',').map(String::from).collect();
            let (_, doc, state, _, ctx) = edit.parts();
            edit_servers(state, ctx, doc, |_, peers| {
                peers.iter().any(|peer| uuids.contains(peer)).then(|| {
                    peers
                        .iter()
                        .filter(|peer| !uuids.contains(peer))
                        .cloned()
                        .collect()
                })
            })?;
            edit.del_base(CLIENTS, &uuid)
        })
        .await
}

/// `addClientBuilderAction()` (Store and generate next): a new peer, its uuid added last to
/// the first instance whose uuid is the posted `server` (none when no instance is), saved
/// as the base's set saves `configbuilder`. Its answer carries no uuid.
async fn add_client_builder(call: Call) -> Reply {
    let uuid = (call.method == Method::POST && !php::empty(call.post.get("configbuilder")))
        .then(ferrowall_model::generate_uuid);
    CLIENT
        .edit(call, move |edit| {
            let saving = Saving {
                hook: Some(builder_hook),
                audit: None,
            };
            edit.set_base("configbuilder", CLIENTS, uuid.as_deref(), &saving, None)
        })
        .await
}

/// `addClientBuilderAction()`'s edit of the chosen instance.
fn builder_hook(hooked: &mut Hooked) -> Result<(), Failure> {
    let peer = hooked
        .reference
        .strip_prefix("clients.client.")
        .unwrap_or_default()
        .to_string();
    let server = hooked
        .call
        .post
        .get("configbuilder")
        .and_then(|builder| builder.get("server"))
        .filter(|server| !server.is_null())
        .map(php::string);
    let mut done = false;
    edit_servers(hooked.state, hooked.ctx, hooked.document, |key, peers| {
        if done
            || !server
                .as_deref()
                .is_some_and(|server| php::loose_eq(key, server))
        {
            return None;
        }
        done = true;
        let mut peers = peers.to_vec();
        peers.push(peer.clone());
        Some(peers)
    })
}

/// `inet_ntop(inet_pton($address))`: the address as PHP writes it back; `None` for one that
/// doesn't parse (`any`), PHP's `false`, which no generated address equals.
fn canonical(address: &str) -> Option<String> {
    address
        .parse::<IpAddr>()
        .ok()
        .map(|address| address.to_string())
}

/// `getServerInfoAction($uuid)`: for a GET naming an instance, its endpoint, DNS, MTU and
/// public key, and `address`: in its first IPv4 and first IPv6 tunnel subnet (in the order
/// listed), the first address neither the instance nor its peers use, each as a host
/// prefix, joined with `,`.
async fn get_server_info(call: Call, uuid: Option<String>) -> Reply {
    ModelController::run(call, move |state, call| {
        let mut result = serde_json::Map::new();
        result.insert("status".into(), json!("failed"));
        if call.method != Method::GET {
            return Ok(Value::Object(result));
        }
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        crate::base::api_mutable_model_controller_base::with_context(
            state,
            &doc,
            &call.catalog,
            |ctx| {
                let servers = SERVER.load(state, ctx)?;
                let clients = CLIENT.load(state, ctx)?;
                let uuid = uuid.unwrap_or_default();
                let Some(array) = servers.get_node_by_reference("servers.server") else {
                    return Ok(Value::Object(result));
                };
                let Some((_, node)) = array.items().find(|(key, _)| php::loose_eq(key, &uuid))
                else {
                    return Ok(Value::Object(result));
                };
                let value = |name: &str| node.child(name).map_or("", |field| field.value());
                // 26.7.10 adds the instance's `allowed_ips`.
                for name in ["endpoint", "peer_dns", "allowed_ips", "mtu", "pubkey"] {
                    result.insert(name.into(), json!(value(name)));
                }
                // `$subnets[$proto]`: each family's first, in the order they are listed.
                let mut subnets: Vec<String> = Vec::new();
                let mut used: Vec<String> = Vec::new();
                for address in listed(value("tunneladdress")) {
                    let v6 = address.contains(':');
                    if !subnets.iter().any(|subnet| subnet.contains(':') == v6) {
                        subnets.push(address.clone());
                    }
                    used.extend(canonical(address.split('/').next().unwrap_or_default()));
                }
                for peer in listed(value("peers")) {
                    let reference = format!("clients.client.{peer}");
                    if let Some(found) = clients.get_node_by_reference(&reference) {
                        let addresses = found.child("tunneladdress").map_or("", |f| f.value());
                        for address in listed(addresses) {
                            used.extend(canonical(address.split('/').next().unwrap_or_default()));
                        }
                    }
                }
                let mut free = Vec::new();
                for subnet in &subnets {
                    for address in cidr_range(subnet) {
                        let address = address.map_err(|()| {
                            Failure::Other(Error::Model(
                                "Unsupported operand types: string | bool".into(),
                            ))
                        })?;
                        let text = address.to_string();
                        if !used.contains(&text) {
                            let prefix = if address.is_ipv6() { 128 } else { 32 };
                            free.push(format!("{text}/{prefix}"));
                            break;
                        }
                    }
                }
                result.insert("address".into(), json!(free.join(",")));
                result.insert("status".into(), json!("ok"));
                Ok(Value::Object(result))
            },
        )
    })
    .await
}

/// `Util::cidrRangeIterator($cidr)`: nothing for what isn't a subnet; from the network's own
/// address, IPv4 without the network and broadcast addresses below /31; IPv6 for at most
/// 2^32 addresses, failing (`Err`) at the 65,537th, where PHP's `dechex($i)` gets a fifth
/// digit and the `|` meets `false`.
pub(super) fn cidr_range(cidr: &str) -> Box<dyn Iterator<Item = Result<IpAddr, ()>>> {
    let empty = || Box::new(std::iter::empty()) as Box<dyn Iterator<Item = Result<IpAddr, ()>>>;
    if !ferrowall_model::firewall::util::is_subnet(cidr) {
        return empty();
    }
    let Some((address, bits)) = cidr.split_once('/') else {
        return empty();
    };
    let bits = u32::try_from(ferrowall_model::intval(bits)).unwrap_or(0);
    match address.parse::<IpAddr>() {
        Ok(IpAddr::V4(address)) => {
            let size = 32 - bits.min(32);
            let mask =
                u32::try_from((u64::from(u32::MAX) << size) & u64::from(u32::MAX)).unwrap_or(0);
            let start = u32::from(address) & mask;
            let count = 1u64 << size;
            let (first, stop) = if bits >= 31 {
                (0, count)
            } else {
                (1, count - 1)
            };
            Box::new((first..stop).map(move |i| {
                let host = u32::try_from(i).unwrap_or(0);
                Ok(IpAddr::V4(Ipv4Addr::from(start | host)))
            }))
        }
        Ok(IpAddr::V6(address)) => {
            let size = 128 - bits.min(128);
            let mask = u128::MAX.checked_shl(size).unwrap_or(0);
            let start = u128::from(address) & mask;
            let count = 1u64 << size.min(32);
            Box::new((0..count).map_while(move |i| {
                // One error, then nothing: PHP's generator ends with the TypeError.
                match i {
                    0..=0xffff => Some(Ok(IpAddr::V6(Ipv6Addr::from(start | u128::from(i))))),
                    0x10000 => Some(Err(())),
                    _ => None,
                }
            }))
        }
        Err(_) => empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::cidr_range;
    use serde_json::{json, Value};

    /// What PHP's iterator yielded for `cidr`, from `from` on, up to `count` of them: each
    /// address, or the error that stopped it and where.
    fn walk(cidr: &str, from: usize, count: usize) -> Vec<Value> {
        let mut found = Vec::new();
        for (index, address) in cidr_range(cidr).enumerate().take(from + count) {
            match address {
                Ok(address) if index >= from => found.push(json!(address.to_string())),
                Ok(_) => {}
                Err(()) => {
                    found.push(json!({ "error": "TypeError", "at": index }));
                    break;
                }
            }
        }
        found
    }

    #[test]
    fn cidr_range_iterates_as_php_does() {
        let recorded: Value = serde_json::from_str(
            &std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("testdata/goldens/cidr_range.json"),
            )
            .unwrap(),
        )
        .unwrap();
        for (cidr, expected) in recorded.as_object().unwrap() {
            let all = walk(cidr, 0, 300);
            let first: Vec<Value> = all.iter().take(8).cloned().collect();
            assert_eq!(json!(first), expected["first"], "{cidr}: first");
            assert_eq!(json!(all.len()), expected["count"], "{cidr}: count");
            if let Some(later) = expected.get("at_65534") {
                assert_eq!(json!(walk(cidr, 65534, 4)), *later, "{cidr}: at 65534");
            }
        }
    }
}
