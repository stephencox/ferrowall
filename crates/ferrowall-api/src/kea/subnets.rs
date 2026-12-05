//! What Kea's `Dhcpv4Controller.php` and `Dhcpv6Controller.php` share: `getAction()` with
//! the system's hostname as `ha.%this_server_name`, keeping `general`, `lexpire` and `ha`;
//! the subnets (a copy's `subnet_id` the largest plus one), reservations (with their CSV),
//! options and HA peers, every delete refused while the item is in use
//! (`$internalModelUseSafeDelete`).

use hyper::Method;
use serde_json::{json, Value};

use super::{kept, param};
use crate::base::api_mutable_model_controller_base::{
    parameter, with_context, ModelController, Record,
};
use crate::base::csv;
use crate::mvc::router::{Call, Reply};
use crate::php;
use ferrowall_model::firewall::util::is_ip_in_cidr;
use ferrowall_model::Config;

/// The address family a controller serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    V4,
    V6,
}

impl Family {
    pub(super) const fn controller(self) -> ModelController {
        match self {
            Family::V4 => ModelController {
                class: ferrowall_model::kea::DHCPV4,
                name: "dhcpv4",
                save_requires_admin: false,
            },
            Family::V6 => ModelController {
                class: ferrowall_model::kea::DHCPV6,
                name: "dhcpv6",
                save_requires_admin: false,
            },
        }
    }

    /// The subnets' post field and array.
    const fn subnet(self) -> (&'static str, &'static str) {
        match self {
            Family::V4 => ("subnet4", "subnets.subnet4"),
            Family::V6 => ("subnet6", "subnets.subnet6"),
        }
    }

    /// The reservations' search sort, and the key besides `subnet` an upload matches on.
    const fn reservation_key(self) -> &'static str {
        match self {
            Family::V4 => "hw_address",
            Family::V6 => "duid",
        }
    }
}

const RESERVATIONS: &str = "reservations.reservation";
const OPTIONS: &str = "options.option";
const PEERS: &str = "ha_peers.peer";

pub(super) fn not_found() -> Reply {
    Reply::not_found()
}

/// The item kinds both families have: the action name's part, the post field, the array.
fn kind(family: Family, name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "subnet" => Some(family.subnet()),
        "reservation" => Some(("reservation", RESERVATIONS)),
        "option" => Some(("option", OPTIONS)),
        "peer" => Some(("peer", PEERS)),
        _ => None,
    }
}

/// An item action (`search`, `get`, `set`, `add`, `del` of one kind) over `post_field` at
/// `path`. `set` and `del` take a required `$uuid`.
pub(super) async fn item_action(
    call: Call,
    family: Family,
    verb: &str,
    post_field: &'static str,
    path: &'static str,
    sort: Option<&'static str>,
) -> Reply {
    let mdl = family.controller();
    let uuid = param(&call, 0);
    let required = uuid.clone().filter(|uuid| !uuid.is_empty());
    match verb {
        "search" => mdl.search_base(call, path, None, sort).await,
        "get" => mdl.get_base(call, post_field, path, uuid).await,
        "add" => mdl.add_base(call, post_field, path).await,
        "set" => match required {
            Some(uuid) => mdl.set_base(call, post_field, path, Some(uuid)).await,
            None => not_found(),
        },
        "del" => match required {
            Some(uuid) => {
                mdl.edit(call, move |edit| edit.del_base_safe(path, &uuid))
                    .await
            }
            None => not_found(),
        },
        _ => not_found(),
    }
}

/// The actions both families share, by `call.route.action` (PHP method names ignore case):
/// `None` for one this family leaves to its own controller.
pub(super) async fn dispatch(call: Call, family: Family) -> Option<Reply> {
    let action = call.route.action.to_ascii_lowercase();
    let action = action.strip_suffix("action").unwrap_or(&action).to_string();
    match action.as_str() {
        "get" => return Some(get(call, family).await),
        "getsubnet" => {
            let uuid = param(&call, 0);
            return Some(get_subnet(call, family, uuid).await);
        }
        "downloadreservations" => return Some(download_reservations(call, family).await),
        "uploadreservations" => return Some(upload_reservations(call, family).await),
        _ => {}
    }
    for verb in ["search", "get", "set", "add", "del"] {
        let Some(name) = action.strip_prefix(verb) else {
            continue;
        };
        let Some((post_field, path)) = kind(family, name) else {
            continue;
        };
        let sort = match name {
            "subnet" => Some("subnet"),
            "reservation" => Some(family.reservation_key()),
            "option" => Some("option"),
            "peer" => Some("name"),
            _ => None,
        };
        return Some(item_action(call, family, verb, post_field, path, sort).await);
    }
    None
}

/// `getAction()`: `ha.%this_server_name` the system's hostname, then `general`, `lexpire`
/// and `ha` kept.
async fn get(call: Call, family: Family) -> Reply {
    ModelController::run(call, move |state, call| {
        let mdl = family.controller();
        let mut answer = mdl.get_action(state, call)?;
        let hostname = Config::open(&state.config_path)?
            .document
            .root
            .child("system")
            .and_then(|system| system.child("hostname"))
            .map(ferrowall_model::Element::text)
            .unwrap_or_default();
        // $data[name]['ha']['%this_server_name'] = ...: made where the base's answer has none.
        if !answer.get(mdl.name).is_some_and(Value::is_object) {
            answer = json!({ mdl.name: {} });
        }
        let nodes = &mut answer[mdl.name];
        if !nodes.get("ha").is_some_and(Value::is_object) {
            nodes["ha"] = json!({});
        }
        nodes["ha"]["%this_server_name"] = json!(hostname);
        Ok(kept(answer, mdl.name, &["general", "lexpire", "ha"]))
    })
    .await
}

/// `getSubnetAction()`: the base's, and with `fetchmode=copy` (for a subnet found, or a new
/// one) its `subnet_id` the largest plus one, as a number; a new one's own number counts.
async fn get_subnet(call: Call, family: Family, uuid: Option<String>) -> Reply {
    ModelController::run(call, move |state, call| {
        let mdl = family.controller();
        let (key, path) = family.subnet();
        let mut result = mdl.get_value(state, call, key, path, uuid.as_deref())?;
        let copy = parameter(call, "fetchmode").is_some_and(|mode| mode == json!("copy"));
        let found = !php::empty(result.get(key));
        if copy && found {
            let doc = Config::open(&state.config_path)?.document;
            let largest = with_context(state, &doc, &call.catalog, |ctx| {
                let model = mdl.load(state, ctx)?;
                Ok::<_, ferrowall_model::Error>(
                    model
                        .get_node_by_reference(path)
                        .map(|subnets| {
                            subnets
                                .items()
                                .map(|(_, subnet)| {
                                    ferrowall_model::intval(
                                        subnet.child("subnet_id").map_or("", |id| id.value()),
                                    )
                                })
                                .fold(0, i64::max)
                        })
                        .unwrap_or(0),
                )
            })?;
            // getBase() without a uuid added the new item to the controller's model, which
            // the loop then sees: its own number counts too.
            let own = ferrowall_model::intval(&php::string(&result[key]["subnet_id"]));
            result[key]["subnet_id"] = json!(largest.max(own) + 1);
        }
        Ok(result)
    })
    .await
}

/// `downloadReservationsAction()`: on a GET, the reservations as CSV without `subnet`
/// (`asRecordSet(false, ['subnet'])`); anything else answers nothing.
async fn download_reservations(call: Call, family: Family) -> Reply {
    if call.method != Method::GET {
        return Reply::Text(hyper::StatusCode::OK, String::new());
    }
    let reply = ModelController::run(call, move |state, call| {
        let mdl = family.controller();
        let doc = Config::open(&state.config_path)?.document;
        with_context(state, &doc, &call.catalog, |ctx| {
            let model = mdl.load(state, ctx)?;
            let records: Vec<Record> = model
                .get_node_by_reference(RESERVATIONS)
                .map(|reservations| {
                    reservations
                        .items()
                        .map(|(_, reservation)| {
                            reservation
                                .recursive_leaves()
                                .into_iter()
                                .filter(|(name, _)| name != "subnet")
                                .map(|(name, field)| (name, field.value().to_string()))
                                .collect()
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(json!(csv::export(&records)))
        })
    })
    .await;
    match reply {
        Reply::Json(_, Value::String(text)) => csv::reply(text).await,
        other => other,
    }
}

/// `uploadReservationsAction()`: a posted `payload` imported into the reservations keyed on
/// the family's key and `subnet`, each record's subnet the last stored one (by its text)
/// holding its `ip_address`.
async fn upload_reservations(call: Call, family: Family) -> Reply {
    family
        .controller()
        .edit(call, move |edit| {
            if edit.call.method != Method::POST {
                return Ok(json!({"status": "failed"}));
            }
            let Some(payload) = edit.call.post.get("payload").cloned() else {
                return Ok(json!({"status": "failed"}));
            };
            let (_, path) = family.subnet();
            // $subnets[(string)$node->subnet] = $key: by text, a later one winning.
            let mut subnets: Vec<(String, String)> = Vec::new();
            if let Some(stored) = edit.model.get_node_by_reference(path) {
                for (uuid, subnet) in stored.items() {
                    let text = subnet.child("subnet").map_or("", |field| field.value());
                    match subnets.iter_mut().find(|(known, _)| known == text) {
                        Some(entry) => entry.1 = uuid.to_string(),
                        None => subnets.push((text.to_string(), uuid.to_string())),
                    }
                }
            }
            let seek = move |record: &mut Record| {
                let address = record
                    .iter()
                    .find(|(name, _)| name == "ip_address")
                    .map(|(_, value)| value.clone())
                    .unwrap_or_default();
                if address.is_empty() || address == "0" {
                    return;
                }
                let mut matched = None;
                for (subnet, uuid) in &subnets {
                    if is_ip_in_cidr(&address, subnet) {
                        matched = Some(uuid.clone());
                    }
                }
                if let Some(uuid) = matched {
                    match record.iter_mut().find(|(name, _)| name == "subnet") {
                        Some(entry) => entry.1 = uuid,
                        None => record.push(("subnet".to_string(), uuid)),
                    }
                }
            };
            edit.import_csv_with(
                RESERVATIONS,
                &php::string(&payload),
                &[family.reservation_key(), "subnet"],
                &seek,
            )
        })
        .await
}
