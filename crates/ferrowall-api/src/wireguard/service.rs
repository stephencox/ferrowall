//! `controllers/OPNsense/Wireguard/Api/ServiceController.php`: the service base over
//! `wireguard`, enabled by General's `enabled`, with its own `reconfigure`: the interface
//! registration, the `OPNsense/Wireguard` template and `wireguard configure`, whether
//! WireGuard is on or off (the script stops what is off); and `show`, Status's records
//! (`wireguard show`), named from the instances and peers.

use hyper::Method;
use serde_json::{json, Map, Value};

use super::{CLIENT, GENERAL, SERVER};
use crate::backend::escapeshellarg;
use crate::base::api_mutable_model_controller_base::{
    parameter, with_context, Failure, ModelController,
};
use crate::base::api_mutable_service_controller_base::{Enabled, MutableServiceController};
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::php;
use ferrowall_model::{Backend, Config, Error};

const SERVICE: MutableServiceController = MutableServiceController {
    service: "wireguard",
    model: GENERAL,
    enabled: Enabled::Field("enabled"),
    template: Some("OPNsense/Wireguard"),
    force_restart: false,
    interface_registration: false,
    firewall_reload: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("wireguard", "service", "start", |call| {
        Box::pin(SERVICE.start(call))
    });
    api.route("wireguard", "service", "stop", |call| {
        Box::pin(SERVICE.stop(call))
    });
    api.route("wireguard", "service", "restart", |call| {
        Box::pin(SERVICE.restart(call))
    });
    api.route("wireguard", "service", "status", |call| {
        Box::pin(SERVICE.status(call))
    });
    api.route("wireguard", "service", "reconfigure", |call| {
        Box::pin(reconfigure(call))
    });
    api.route("wireguard", "service", "show", |call| Box::pin(show(call)));
}

/// `reconfigureAction()`: POST only; each configd call's answer is ignored.
async fn reconfigure(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({ "result": "failed" }));
        }
        let configd = &state.configd;
        crate::base::api_controller_base::run_interface_registration(state);
        let _ = configd.configd_run(&format!(
            "template reload {}",
            escapeshellarg("OPNsense/Wireguard")
        ));
        let _ = configd.configd_run("wireguard configure");
        Ok(json!({ "result": "ok" }))
    })
    .await
}

/// `(int)$value`: a number's integer part, a string's leading integer.
fn int(value: &Value) -> i64 {
    match value {
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|f| f as i64))
            .unwrap_or(0),
        Value::Bool(true) => 1,
        Value::String(text) => ferrowall_model::intval(text),
        _ => 0,
    }
}

/// `showAction()`'s pass over the records: each named (`name`) from `names`, the device's
/// and public key's description, when it has a key; its handshake's age and date (null
/// without one); `peer-status` (online up to 300 seconds after a peer's handshake, then
/// stale; offline otherwise); and `ifname`, the device's instance (null for a device no
/// instance owns, PHP's undefined key).
pub(super) fn show_records(
    records: Vec<Value>,
    names: &[(String, String)],
    devices: &[(String, String)],
    now: i64,
    zone: &jiff::tz::TimeZone,
) -> Vec<Value> {
    let found = |list: &[(String, String)], key: &str| {
        list.iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
    };
    records
        .into_iter()
        .map(|record| {
            let Value::Object(mut record) = record else {
                return record;
            };
            let device = record.get("if").map(php::string).unwrap_or_default();
            let mut name = String::new();
            if !php::empty(record.get("public-key")) {
                let key = format!(
                    "{device}-{}",
                    record
                        .get("public-key")
                        .map(php::string)
                        .unwrap_or_default()
                );
                if let Some(found) = found(names, &key).filter(|n| !php::empty_text(n)) {
                    name = found;
                }
            }
            record.insert("name".into(), json!(name));
            let age = if php::empty(record.get("latest-handshake")) {
                record.insert("latest-handshake-age".into(), Value::Null);
                record.insert("latest-handshake-epoch".into(), Value::Null);
                None
            } else {
                let handshake = record.get("latest-handshake").map_or(0, int);
                let age = now - handshake;
                record.insert("latest-handshake-age".into(), json!(age));
                record.insert(
                    "latest-handshake-epoch".into(),
                    json!(php::date_format("Y-m-d H:i:s", handshake, zone)),
                );
                Some(age)
            };
            let status = match age {
                Some(age) if record.get("type") == Some(&json!("peer")) => {
                    if age <= 300 {
                        "online"
                    } else {
                        "stale"
                    }
                }
                _ => "offline",
            };
            record.insert("peer-status".into(), json!(status));
            record.insert(
                "ifname".into(),
                found(devices, &device).map_or(Value::Null, Value::String),
            );
            Value::Object(record)
        })
        .collect()
}

/// The descriptions `showAction()` names records by: each instance by its device and public
/// key, each of its peers by the device and the peer's key; and each device's instance.
type Names = Vec<(String, String)>;

fn descriptions(
    state: &crate::AppState,
    call: &Call,
    doc: &ferrowall_model::Document,
) -> Result<(Names, Names), Failure> {
    with_context(state, doc, &call.catalog, |ctx| {
        let clients = CLIENT.load(state, ctx)?;
        let servers = SERVER.load(state, ctx)?;
        let value = |node: &ferrowall_model::Field, name: &str| {
            node.child(name)
                .map(|f| f.value().to_string())
                .unwrap_or_default()
        };
        let peers: Vec<(String, String, String)> = clients
            .get_node_by_reference("clients.client")
            .map(|array| {
                array
                    .items()
                    .map(|(uuid, node)| {
                        (uuid.to_string(), value(node, "name"), value(node, "pubkey"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut names: Vec<(String, String)> = Vec::new();
        let mut devices: Vec<(String, String)> = Vec::new();
        let put = |list: &mut Vec<(String, String)>, key: String, name: String| match list
            .iter_mut()
            .find(|(found, _)| *found == key)
        {
            Some(slot) => slot.1 = name,
            None => list.push((key, name)),
        };
        if let Some(array) = servers.get_node_by_reference("servers.server") {
            for (_, server) in array.items() {
                let device = value(server, "interface");
                let name = value(server, "name");
                put(
                    &mut names,
                    format!("{device}-{}", value(server, "pubkey")),
                    name.clone(),
                );
                for peer in value(server, "peers").split(',') {
                    if let Some((_, peer_name, key)) = peers.iter().find(|(uuid, ..)| uuid == peer)
                    {
                        put(&mut names, format!("{device}-{key}"), peer_name.clone());
                    }
                }
                put(&mut devices, device, name);
            }
        }
        Ok::<_, Failure>((names, devices))
    })
}

/// `showAction()`: `wireguard show`'s records (none when it answers none), as
/// `show_records()` makes them, then the base's recordset search, keeping those whose type
/// is in the request's `type` when it isn't empty. A `type` that isn't a list fails as
/// PHP's `in_array()` does once there is a record to filter (#54).
async fn show(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let payload: Value = state
            .configd
            .configd_run("wireguard show")
            .ok()
            .and_then(|answer| serde_json::from_str(&answer).ok())
            .unwrap_or(Value::Null);
        let records: Vec<Value> = match payload.get("records") {
            Some(Value::Array(list)) if !php::empty(Some(&payload)) => list.clone(),
            Some(Value::Object(map)) if !map.is_empty() => map.values().cloned().collect(),
            _ => Vec::new(),
        };
        let doc = Config::open(&state.config_path)?.document;
        let (names, devices) = descriptions(state, call, &doc)?;
        let zone = php::config_timezone(&doc);
        let records = show_records(
            records,
            &names,
            &devices,
            crate::base::controller_root::now(),
            &zone,
        );
        let types = parameter(call, "type");
        let wanted: Option<Vec<String>> = match &types {
            _ if php::empty(types.as_ref()) => None,
            Some(Value::Array(list)) => Some(list.iter().map(php::string).collect()),
            Some(Value::Object(map)) => Some(map.values().map(php::string).collect()),
            _ => Some(Vec::new()),
        };
        let scalar = wanted.is_some() && !matches!(types, Some(Value::Array(_) | Value::Object(_)));
        if scalar && !records.is_empty() {
            return Err(Failure::Other(Error::Model(
                "in_array(): Argument #2 ($haystack) must be of type array".into(),
            )));
        }
        let mut filter = |record: &mut Map<String, Value>| match &wanted {
            None => true,
            Some(wanted) => {
                let kind = record.get("type").map(php::string).unwrap_or_default();
                wanted.iter().any(|want| php::loose_eq(&kind, want))
            }
        };
        Ok(search_recordset_base(
            &call.post,
            &Value::Array(records),
            None,
            None,
            wanted.is_some().then_some(&mut filter as &mut _),
        ))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::show_records;
    use serde_json::json;

    const NOW: i64 = 1_796_200_000;

    fn peer(handshake: i64) -> serde_json::Value {
        json!({"if": "wg0", "type": "peer", "public-key": "K", "latest-handshake": handshake})
    }

    /// `showAction()` over records PHP's own `time()` would see at `NOW`: a peer is online
    /// up to 300 seconds after its handshake, stale after, offline without one; dates in the
    /// box's timezone.
    #[test]
    fn handshakes_answer_as_php_does_with_the_clock_fixed() {
        let names = vec![("wg0-K".to_string(), "peer".to_string())];
        let devices = vec![("wg0".to_string(), "instance".to_string())];
        let zone = jiff::tz::TimeZone::get("Pacific/Auckland").unwrap();
        let records = show_records(
            vec![peer(NOW - 300), peer(NOW - 301), peer(0)],
            &names,
            &devices,
            NOW,
            &zone,
        );
        let fields = |at: usize, name: &str| records[at][name].clone();
        assert_eq!(fields(0, "latest-handshake-age"), json!(300));
        assert_eq!(fields(0, "peer-status"), json!("online"));
        assert_eq!(fields(1, "latest-handshake-age"), json!(301));
        assert_eq!(fields(1, "peer-status"), json!("stale"));
        assert_eq!(fields(2, "latest-handshake-age"), json!(null));
        assert_eq!(fields(2, "latest-handshake-epoch"), json!(null));
        assert_eq!(fields(2, "peer-status"), json!("offline"));
        // 1796199700 is 2026-12-02 08:21:40 UTC, 21:21:40 in Auckland (NZDT).
        assert_eq!(
            fields(0, "latest-handshake-epoch"),
            json!("2026-12-02 21:21:40")
        );
        assert_eq!(fields(0, "name"), json!("peer"));
        assert_eq!(fields(0, "ifname"), json!("instance"));
    }
}
