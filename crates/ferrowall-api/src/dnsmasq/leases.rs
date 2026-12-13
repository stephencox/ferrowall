//! `Dnsmasq/Api/LeasesController.php`: configd's leases (`dnsmasq list leases`) searched as
//! a record set, each given its interface's name and description and its vendor
//! (`interface list macdb`), marked reserved by a host's client ID (one with a `:`) or MAC,
//! with sort keys (IPv4 before IPv6); filtered by `selected_interfaces` and the posted
//! `selected_protocol`, with the interfaces seen.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Map, Value};

use crate::backend::PerRequest;
use crate::base::api_mutable_model_controller_base::{
    parameter, with_context, Failure, ModelController,
};
use crate::base::search_recordset_base::search_recordset_base;
use crate::kea::leases::{byte_sort_key, hex2bin, inet_pton, interface_map};
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::php;
use ferrowall_model::firewall::util::{is_ipv4_address, is_ipv6_address};
use ferrowall_model::{Backend, Config, Error};

use super::settings::DNSMASQ;

pub(super) fn routes(api: &mut Endpoints) {
    api.route("dnsmasq", "leases", "search", |call| Box::pin(search(call)));
}

fn type_error(what: &str) -> Failure {
    Failure::Other(Error::Model(format!("dnsmasq leases: {what}")))
}

/// `strtolower()` of what PHP reads as text (null as nothing).
fn lower(value: Option<&Value>) -> Result<String, Failure> {
    match value {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::Array(_) | Value::Object(_)) => Err(type_error("an array where text must be")),
        Some(value) => Ok(php::string(value).to_lowercase()),
    }
}

/// The hosts' reserved client IDs (only those with a `:`, so not `*`) and MACs, lowered.
fn reserved(
    state: &crate::AppState,
    call: &Call,
) -> Result<(HashSet<String>, HashSet<String>), Failure> {
    let doc = Config::open(&state.config_path)?.document;
    Ok(with_context(call, &doc, |ctx| {
        let model = DNSMASQ.load(state, ctx)?;
        let mut client_ids = HashSet::new();
        let mut macs = HashSet::new();
        if let Some(hosts) = model.get_node_by_reference("hosts") {
            for (_, host) in hosts.items() {
                let client_id = host.child("client_id").map_or("", |f| f.value());
                if !php::empty(Some(&json!(client_id))) && client_id.contains(':') {
                    client_ids.insert(client_id.to_lowercase());
                }
                let hwaddr = host.child("hwaddr").map_or("", |f| f.value());
                for mac in hwaddr.split(',').filter(|mac| !mac.is_empty()) {
                    macs.insert(mac.to_lowercase());
                }
            }
        }
        Ok::<_, Error>((client_ids, macs))
    })?)
}

/// One record as the loop leaves it: its interface, vendor, reservation marks, lease type
/// and sort keys. A null record becomes an array as fields are set on it; any other scalar
/// can't take them, and an offset read on a string is a TypeError.
fn enrich(
    record: Value,
    ifmap: &HashMap<String, (String, String)>,
    mac_db: &Value,
    reserved: &(HashSet<String>, HashSet<String>),
    interfaces: &mut Vec<(String, String)>,
) -> Result<Value, Failure> {
    let (client_ids, macs) = reserved;
    let mut record = match record {
        Value::Object(record) => record,
        Value::Null | Value::Bool(false) => Map::new(),
        _ => return Err(type_error("a record that can't be an array")),
    };
    if matches!(record.get("if"), Some(Value::Array(_) | Value::Object(_))) {
        return Err(type_error("if is an array"));
    }
    let device = record.get("if").map(php::string).unwrap_or_default();
    let (descr, name) = match ifmap.get(&device) {
        Some((descr, name)) if !php::empty(record.get("if")) => {
            match interfaces.iter_mut().find(|(known, _)| known == name) {
                Some(entry) => entry.1 = descr.clone(),
                None => interfaces.push((name.clone(), descr.clone())),
            }
            (descr.clone(), name.clone())
        }
        _ => (String::new(), String::new()),
    };
    record.insert("if_descr".into(), json!(descr));
    record.insert("if_name".into(), json!(name));
    let hwaddr = lower(record.get("hwaddr"))?;
    let plain_mac = hwaddr.replace(':', "");
    let vendor: String = plain_mac.chars().take(6).collect::<String>().to_uppercase();
    record.insert(
        "mac_info".into(),
        mac_db.get(&vendor).cloned().unwrap_or(json!("")),
    );
    let client_id = lower(record.get("client_id"))?;
    let mut reserved_by = Vec::new();
    if !client_id.is_empty() && client_ids.contains(&client_id) {
        reserved_by.push("client_id");
    }
    if !hwaddr.is_empty() && macs.contains(&hwaddr) {
        reserved_by.push("hwaddr");
    }
    let lease_type = if reserved_by.is_empty() {
        "dynamic"
    } else {
        "static"
    };
    record.insert("is_reserved".into(), json!(reserved_by));
    record.insert("lease_type".into(), json!(lease_type));
    let address = record.get("address").map(php::string).unwrap_or_default();
    let bytes = inet_pton(&address);
    let length = bytes.as_ref().map_or(0, Vec::len);
    record.insert(
        "sort_address".into(),
        json!(format!("{length:02}.{}", byte_sort_key(bytes))),
    );
    record.insert(
        "sort_hwaddr".into(),
        json!(byte_sort_key(hex2bin(&plain_mac))),
    );
    record.insert(
        "sort_client_id".into(),
        json!(byte_sort_key(hex2bin(&client_id.replace(':', "")))),
    );
    Ok(Value::Object(record))
}

/// `$selected_interfaces` as the filter reads it: none for an empty one; text is a TypeError
/// in in_array(), once there is a record to filter.
fn wanted_interfaces(selected: Option<&Value>, any_records: bool) -> Result<Vec<String>, Failure> {
    let strings = |values: Vec<&Value>| {
        values
            .into_iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect()
    };
    Ok(match selected {
        None | Some(Value::Null) => Vec::new(),
        Some(value) if php::empty(Some(value)) => Vec::new(),
        Some(Value::Array(list)) => strings(list.iter().collect()),
        Some(Value::Object(map)) => strings(map.values().collect()),
        Some(_) if any_records => return Err(type_error("selected_interfaces isn't an array")),
        Some(_) => Vec::new(),
    })
}

/// The interfaces seen, by name (`[]` without any, as PHP encodes an empty array).
fn interfaces_answer(interfaces: Vec<(String, String)>) -> Value {
    if interfaces.is_empty() {
        return json!([]);
    }
    Value::Object(
        interfaces
            .into_iter()
            .map(|(name, descr)| (name, json!(descr)))
            .collect(),
    )
}

async fn search(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let selected = parameter(call, "selected_interfaces");
        let protocol = call
            .post
            .get("selected_protocol")
            .cloned()
            .unwrap_or(json!(""));
        let configd = call.configd();
        let configd = PerRequest::new(&configd);
        // Independent reads, asked together.
        configd.prefetch(&[
            "dnsmasq list leases",
            "interface list ifconfig",
            "interface list macdb",
        ]);
        let leases: Value = serde_json::from_str(
            &configd
                .configd_run("dnsmasq list leases")
                .unwrap_or_default(),
        )
        .unwrap_or(Value::Null);
        // Asked, and decoded, as PHP does; nothing uses it.
        let _ = configd.configd_run("interface list ifconfig");
        let mac_db: Value = serde_json::from_str(
            &configd
                .configd_run("interface list macdb")
                .unwrap_or_default(),
        )
        .unwrap_or(json!({}));
        let ifmap = interface_map(state)?;
        let mut interfaces: Vec<(String, String)> = Vec::new();
        // !empty($leases) && isset($leases['records']), then foreach over them.
        let entries: Vec<(String, Value)> = match leases.get("records") {
            Some(Value::Array(list)) if !php::empty(Some(&leases)) => list
                .iter()
                .cloned()
                .enumerate()
                .map(|(at, record)| (at.to_string(), record))
                .collect(),
            Some(Value::Object(map)) => map.clone().into_iter().collect(),
            _ => Vec::new(),
        };
        let reserved = reserved(state, call)?;
        let mut rows = Map::new();
        for (key, record) in entries {
            rows.insert(
                key,
                enrich(record, &ifmap, &mac_db, &reserved, &mut interfaces)?,
            );
        }
        let wanted = wanted_interfaces(selected.as_ref(), !rows.is_empty())?;
        let any_interface = php::empty(selected.as_ref());
        let protocol = if php::empty(Some(&protocol)) {
            None
        } else {
            Some(php::string(&protocol))
        };
        let mut filter = |record: &mut Map<String, Value>| {
            let name = record.get("if_name").map(php::string).unwrap_or_default();
            let address = record.get("address").map(php::string).unwrap_or_default();
            let interface_match = any_interface || wanted.contains(&name);
            let protocol_match = match protocol.as_deref() {
                None => true,
                Some("ipv4") => is_ipv4_address(&address),
                Some(_) => is_ipv6_address(&address),
            };
            interface_match && protocol_match
        };
        let mut response = search_recordset_base(
            &call.post,
            &Value::Object(rows),
            Some(&[
                "if_descr",
                "address",
                "hwaddr",
                "mac_info",
                "iaid",
                "client_id",
                "expire",
                "hostname",
                "lease_type",
            ]),
            Some("sort_address"),
            Some(&mut filter),
        );
        response["interfaces"] = interfaces_answer(interfaces);
        Ok(response)
    })
    .await
}
