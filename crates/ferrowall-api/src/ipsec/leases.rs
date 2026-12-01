//! `controllers/OPNsense/IPsec/Api/LeasesController.php`: the pools' address leases
//! (`ipsec list leases`), filtered by the `pool`s asked for, and the pools themselves.

use serde_json::{json, Value};

use super::status::{configd_json, empty};
use crate::base::api_mutable_model_controller_base::{parameter, ModelController};
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::Endpoints;

pub(super) fn routes(api: &mut Endpoints) {
    api.route("ipsec", "leases", "search", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            let data = configd_json(state, "ipsec list leases");
            let records = if !empty(&data) && !empty(&data["leases"]) {
                data["leases"].clone()
            } else {
                json!([])
            };
            // `in_array($record['pool'], $pools)` for the `pool`s asked for.
            let pools: Option<Vec<Value>> = parameter(call, "pool")
                .filter(|pools| !empty(pools))
                .map(|pools| match pools {
                    Value::Array(list) => list,
                    Value::Object(map) => map.into_iter().map(|(_, value)| value).collect(),
                    other => vec![other],
                });
            let mut keep = |record: &mut serde_json::Map<String, Value>| {
                pools.as_ref().is_none_or(|pools| {
                    let pool = record
                        .get("pool")
                        .map(crate::php::string)
                        .unwrap_or_default();
                    pools
                        .iter()
                        .any(|wanted| crate::php::loose_eq(&crate::php::string(wanted), &pool))
                })
            };
            Ok(search_recordset_base(
                &call.post,
                &records,
                None,
                None,
                Some(&mut keep),
            ))
        }))
    });
    api.route("ipsec", "leases", "pools", |call| {
        Box::pin(ModelController::run(call, |state, _| {
            let data = configd_json(state, "ipsec list leases");
            Ok(if !empty(&data) && !empty(&data["pools"]) {
                data
            } else {
                json!({ "pools": [] })
            })
        }))
    });
}
