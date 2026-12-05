//! `controllers/OPNsense/Kea/Api`: the Control Agent and DDNS settings, the DHCPv4 and
//! DHCPv6 subnets, reservations, options, HA peers and (v6) PD pools, the service, and both
//! families' leases.

mod ctrl_agent;
mod ddns;
mod dhcpv4;
mod dhcpv6;
pub(crate) mod leases;
mod service;
pub mod subnets;

use serde_json::{Map, Value};

use crate::mvc::router::{Call, Endpoints};

pub fn routes(api: &mut Endpoints) {
    ctrl_agent::routes(api);
    ddns::routes(api);
    dhcpv4::routes(api);
    dhcpv6::routes(api);
    service::routes(api);
    leases::routes(api);
}

fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}

/// A Kea controller's `getAction()`: the base's answer under `name` keeping only `keep`, in
/// that order. A section the answer lacks (the base answers `[]` to anything but a GET)
/// reads as null: PHP's undefined-key warning is outside OPNsense's error_reporting.
fn kept(answer: Value, name: &str, keep: &[&str]) -> Value {
    let nodes = answer.get(name);
    let sections: Map<String, Value> = keep
        .iter()
        .map(|section| {
            let value = nodes
                .and_then(|nodes| nodes.get(*section))
                .cloned()
                .unwrap_or(Value::Null);
            (section.to_string(), value)
        })
        .collect();
    let mut result = Map::new();
    result.insert(name.to_string(), Value::Object(sections));
    Value::Object(result)
}
