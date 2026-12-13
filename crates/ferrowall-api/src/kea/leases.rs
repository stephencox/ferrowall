//! `Kea/Api/LeasesController.php` with `Leases4Controller` and `Leases6Controller`: configd's
//! leases (`kea list leases4|leases6`) searched as a record set, each given its interface's
//! name and description, its vendor (`interface list macdb`), whether a reservation holds it
//! and sort keys; with the counts and the interfaces seen; and `del_lease/<ips>`.

use std::collections::HashMap;

use hyper::Method;
use serde_json::{json, Map, Value};

use crate::backend::{configdp, PerRequest};
use crate::base::api_mutable_model_controller_base::{parameter, Failure, ModelController};
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::php;
use crate::AppState;
use ferrowall_model::{Backend, Config, Error};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("kea", "leases4", "search", |call| {
        Box::pin(search(call, "kea list leases4"))
    });
    api.route("kea", "leases6", "search", |call| {
        Box::pin(search(call, "kea list leases6"))
    });
    api.route("kea", "leases4", "del_lease", |call| {
        Box::pin(del_lease(call))
    });
    api.route("kea", "leases6", "del_lease", |call| {
        Box::pin(del_lease(call))
    });
}

/// What is a TypeError in PHP (an offset read on a string, a string where an array must
/// be, an array where a string must be): api.php answers it as a 500. PHP's warnings (an
/// undefined key, an offset on null) fall outside OPNsense's error_reporting and carry on.
fn type_error(what: &str) -> Failure {
    Failure::Other(Error::Model(format!("kea leases: {what}")))
}

/// `$byteSortKey`: each byte as three decimal digits, joined by dots; nothing for `false`.
pub(crate) fn byte_sort_key(bytes: Option<Vec<u8>>) -> String {
    bytes
        .map(|bytes| {
            bytes
                .iter()
                .map(|byte| format!("{byte:03}"))
                .collect::<Vec<_>>()
                .join(".")
        })
        .unwrap_or_default()
}

/// `@inet_pton()`.
pub(crate) fn inet_pton(address: &str) -> Option<Vec<u8>> {
    match address.parse::<std::net::IpAddr>().ok()? {
        std::net::IpAddr::V4(v4) => Some(v4.octets().to_vec()),
        std::net::IpAddr::V6(v6) => Some(v6.octets().to_vec()),
    }
}

/// `@hex2bin()`: `false` for an odd length or a character that isn't hex.
pub(crate) fn hex2bin(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}

/// A record's field `str_replace(':', '', ...)` reads: as text (null as nothing); an array
/// goes on to a string function, a TypeError.
fn field(record: &Map<String, Value>, key: &str) -> Result<String, Failure> {
    match record.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::Array(_) | Value::Object(_)) => Err(type_error(&format!("{key} is an array"))),
        Some(value) => Ok(php::string(value)),
    }
}

/// `$ifmap`: each configured interface by its device, its description (else its name in
/// capitals) and its name; a later interface on the same device wins.
pub(crate) fn interface_map(state: &AppState) -> Result<HashMap<String, (String, String)>, Error> {
    let doc = Config::open(&state.config_path)?.document;
    let mut ifmap = HashMap::new();
    if let Some(interfaces) = doc.root.child("interfaces") {
        for interface in interfaces.elements() {
            let device = interface.child("if").map(|e| e.text()).unwrap_or_default();
            let descr = interface
                .child("descr")
                .map(|e| e.text())
                .filter(|descr| !descr.is_empty() && descr != "0")
                .unwrap_or_else(|| interface.name.to_uppercase());
            ifmap.insert(device, (descr, interface.name.clone()));
        }
    }
    Ok(ifmap)
}

/// The search's tallies: `stats` and the interfaces seen, by name.
#[derive(Default)]
struct Seen {
    active: u64,
    inactive: u64,
    total: u64,
    interfaces: Vec<(String, String)>,
}

/// One record as the loop leaves it: counted, given its interface, vendor, lease type and
/// sort keys. A null (or false) record becomes an array as the fields are set on it; any
/// other scalar can't take them, and an offset read on a string is a TypeError.
fn enrich(
    record: Value,
    ifmap: &HashMap<String, (String, String)>,
    mac_db: &Value,
    seen: &mut Seen,
) -> Result<Value, Failure> {
    let mut record = match record {
        Value::Object(record) => record,
        Value::Null | Value::Bool(false) => Map::new(),
        _ => return Err(type_error("a record that can't be an array")),
    };
    seen.total += 1;
    // $record['state'] === 0
    let state = record.get("state").cloned().unwrap_or(Value::Null);
    if state.is_i64() && state.as_i64() == Some(0) {
        seen.active += 1;
    } else {
        seen.inactive += 1;
    }
    if matches!(record.get("if"), Some(Value::Array(_) | Value::Object(_))) {
        return Err(type_error("if is an array"));
    }
    let device = record.get("if").map(php::string).unwrap_or_default();
    let (descr, name) = match ifmap.get(&device) {
        Some((descr, name)) if !php::empty(record.get("if")) => {
            match seen.interfaces.iter_mut().find(|(known, _)| known == name) {
                Some(entry) => entry.1 = descr.clone(),
                None => seen.interfaces.push((name.clone(), descr.clone())),
            }
            (descr.clone(), name.clone())
        }
        _ => (String::new(), String::new()),
    };
    record.insert("if_descr".into(), json!(descr));
    record.insert("if_name".into(), json!(name));
    let hwaddr = field(&record, "hwaddr")?.replace(':', "");
    let vendor: String = hwaddr.chars().take(6).collect::<String>().to_uppercase();
    let mac_info = mac_db.get(&vendor).cloned().unwrap_or(json!(""));
    record.insert("mac_info".into(), mac_info);
    let reserved = php::empty(record.get("is_reserved"));
    record.insert(
        "lease_type".into(),
        json!(if reserved { "dynamic" } else { "static" }),
    );
    // (string) of an array is "Array" (a warning), which inet_pton() can't read.
    let address = record.get("address").map(php::string).unwrap_or_default();
    let client_id = field(&record, "client_id")?.replace(':', "");
    let duid = field(&record, "duid")?.replace(':', "");
    record.insert(
        "sort_address".into(),
        json!(byte_sort_key(inet_pton(&address))),
    );
    record.insert("sort_hwaddr".into(), json!(byte_sort_key(hex2bin(&hwaddr))));
    record.insert(
        "sort_client_id".into(),
        json!(byte_sort_key(hex2bin(&client_id))),
    );
    record.insert("sort_duid".into(), json!(byte_sort_key(hex2bin(&duid))));
    Ok(Value::Object(record))
}

/// `$selected_interfaces` as the filter reads it: none for an empty one; text is a TypeError
/// in in_array(), once there is a record to filter.
fn selected(call: &Call, any_records: bool) -> Result<Vec<String>, Failure> {
    Ok(match parameter(call, "selected_interfaces") {
        None => Vec::new(),
        Some(value) if php::empty(Some(&value)) => Vec::new(),
        Some(Value::Array(list)) => list.iter().map(php::string).collect(),
        Some(Value::Object(map)) => map.values().map(php::string).collect(),
        Some(_) if any_records => return Err(type_error("selected_interfaces isn't an array")),
        Some(_) => Vec::new(),
    })
}

/// `searchAction()`.
async fn search(call: Call, fetch: &'static str) -> Reply {
    ModelController::run(call, move |state, call| {
        let configd = call.configd();
        let configd = PerRequest::new(&configd);
        // Independent reads, asked together.
        configd.prefetch(&[fetch, "interface list macdb"]);
        let answer = configd.configd_run(fetch).unwrap_or_default();
        // json_decode(...) ?? [], then $leases['records'] ?? [].
        let records = serde_json::from_str::<Value>(&answer)
            .ok()
            .and_then(|leases| leases.get("records").cloned())
            .unwrap_or(json!([]));
        let mac_db: Value = serde_json::from_str(
            &configd
                .configd_run("interface list macdb")
                .unwrap_or_default(),
        )
        .unwrap_or(json!({}));
        let ifmap = interface_map(state)?;
        let entries: Vec<(String, Value)> = match records {
            Value::Array(list) => list
                .into_iter()
                .enumerate()
                .map(|(at, record)| (at.to_string(), record))
                .collect(),
            Value::Object(map) => map.into_iter().collect(),
            // foreach over anything else warns and does nothing.
            _ => Vec::new(),
        };
        let mut seen = Seen::default();
        let mut rows = Map::new();
        for (key, record) in entries {
            rows.insert(key, enrich(record, &ifmap, &mac_db, &mut seen)?);
        }
        let wanted = selected(call, !rows.is_empty())?;
        let mut filter = |record: &mut Map<String, Value>| {
            let name = record.get("if_name").map(php::string).unwrap_or_default();
            wanted.is_empty() || wanted.contains(&name)
        };
        let mut response = search_recordset_base(
            &call.post,
            &Value::Object(rows),
            Some(&[
                "if_descr",
                "address",
                "prefix_len",
                "type",
                "duid",
                "iaid",
                "hwaddr",
                "mac_info",
                "client_id",
                "valid_lifetime",
                "expire",
                "hostname",
                "state",
                "lease_type",
            ]),
            Some("sort_address"),
            Some(&mut filter),
        );
        response["stats"] =
            json!({"active": seen.active, "inactive": seen.inactive, "total": seen.total});
        response["interfaces"] = if seen.interfaces.is_empty() {
            json!([])
        } else {
            Value::Object(
                seen.interfaces
                    .into_iter()
                    .map(|(name, descr)| (name, json!(descr)))
                    .collect(),
            )
        };
        Ok(response)
    })
    .await
}

/// `delLeaseAction($ips)`: `kea delete lease` with the comma-separated addresses; a
/// `UserException` for an answer that isn't a non-empty array, and for one naming failures.
async fn del_lease(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let message =
            |text: &str| json!({"status": "error", "message": call.catalog.gettext(text)});
        if call.method != Method::POST {
            return Ok(message("Invalid request method"));
        }
        let ips = call.route.params.first().cloned().unwrap_or_default();
        if ips.is_empty() || ips == "0" {
            return Ok(message("Missing lease IP parameter"));
        }
        let answer = state
            .configd
            .configd_run(&configdp("kea delete lease", &[&ips]))
            .unwrap_or_default();
        let user = |text: String| Failure::User {
            message: text,
            title: String::new(),
        };
        let results = match serde_json::from_str::<Value>(&answer) {
            Ok(value @ (Value::Array(_) | Value::Object(_))) if !php::empty(Some(&value)) => value,
            _ => {
                return Err(user(
                    call.catalog.gettext("Invalid backend response").to_string(),
                ))
            }
        };
        let failed = results.get("failed");
        if !php::empty(failed) {
            let names: Vec<String> = match failed {
                Some(Value::Array(list)) => list.iter().map(php::string).collect(),
                Some(Value::Object(map)) => map.values().map(php::string).collect(),
                // implode() of something that isn't an array is a TypeError.
                _ => return Err(type_error("failed isn't an array")),
            };
            return Err(user(ferrowall_model::sprintf(
                call.catalog.gettext("Failed to delete lease(s): %s"),
                &[&names.join(", ")],
            )));
        }
        Ok(json!({"status": "ok"}))
    })
    .await
}
