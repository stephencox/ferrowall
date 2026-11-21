//! `controllers/OPNsense/Firewall/Api/MigrationController.php`: the Migration assistant's
//! legacy filter rules and outbound NAT rules, as configd lists them (`filter list
//! legacy_rules`, `filter list legacy_outbound_nat`): their count, their CSV export, and the
//! flush that removes them from the config.

use ferrowall_model::config_maintenance::ConfigMaintenance;
use ferrowall_model::Backend;
use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use super::filter_base::FILTER;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::base::csv;
use crate::mvc::router::{Call, Endpoints, Reply};

/// What the two kinds are listed by, and where the config keeps them.
#[derive(Clone, Copy)]
struct Legacy {
    action: &'static str,
    item: &'static str,
}

const RULES: Legacy = Legacy {
    action: "filter list legacy_rules",
    item: "filter.rule",
};

const OUTBOUND: Legacy = Legacy {
    action: "filter list legacy_outbound_nat",
    item: "nat.outbound.rule",
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("firewall", "migration", "count_rules", |call| {
        Box::pin(count_of(call, RULES))
    });
    api.route("firewall", "migration", "download_rules", |call| {
        Box::pin(download_of(call, RULES))
    });
    api.route("firewall", "migration", "flush", |call| {
        Box::pin(flush_of(call, RULES))
    });
    api.route("firewall", "migration", "count_outbound", |call| {
        Box::pin(count_of(call, OUTBOUND))
    });
    api.route("firewall", "migration", "download_outbound", |call| {
        Box::pin(download_of(call, OUTBOUND))
    });
    api.route("firewall", "migration", "flush_outbound", |call| {
        Box::pin(flush_of(call, OUTBOUND))
    });
}

/// `json_decode(configdRun(...) ?? '', true) ?? []`: the records configd lists.
fn listed(state: &crate::AppState, legacy: Legacy) -> Vec<Value> {
    let answer = state.configd.configd_run(legacy.action).unwrap_or_default();
    match serde_json::from_str(&answer) {
        Ok(Value::Array(records)) => records,
        Ok(Value::Object(records)) => records.into_iter().map(|(_, record)| record).collect(),
        _ => Vec::new(),
    }
}

/// `count…Action()`.
async fn count_of(call: Call, legacy: Legacy) -> Reply {
    ModelController::run(call, move |state, _| {
        Ok(json!({ "status": "ok", "count": listed(state, legacy).len() }))
    })
    .await
}

/// `download…Action()`: the records as CSV, to a GET only.
async fn download_of(call: Call, legacy: Legacy) -> Reply {
    if call.method != Method::GET {
        return Reply::Text(StatusCode::OK, String::new());
    }
    let text = ModelController::run(call, move |state, _| {
        let records: Vec<Vec<(String, String)>> = listed(state, legacy)
            .iter()
            .filter_map(Value::as_object)
            .map(|record| {
                record
                    .iter()
                    .map(|(key, value)| (key.clone(), crate::php::string(value)))
                    .collect()
            })
            .collect();
        Ok(json!(csv::export(&records)))
    })
    .await;
    match text {
        Reply::Json(_, Value::String(text)) => csv::reply(text).await,
        other => other,
    }
}

/// `flush…Action()`: to a POST, refused for a read-only user, every legacy item removed
/// (`ConfigMaintenance::delItem()`) and the config saved.
async fn flush_of(call: Call, legacy: Legacy) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({ "status": "failed" }));
    }
    FILTER
        .edit(call, move |edit| {
            ConfigMaintenance::del_item(edit.document(), legacy.item);
            edit.save_config()?;
            Ok(json!({ "status": "ok" }))
        })
        .await
}
