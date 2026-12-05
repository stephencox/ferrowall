//! `controllers/OPNsense/Unbound/Api/OverviewController.php`: Reporting: Unbound DNS. Whether
//! statistics and blocklists are on, the query counts over time (`unbound qstats rolling` or
//! `clients`), the totals and top domains (`totals`), the query log (`details`, searched as
//! a record set), the policies, and the reset of the statistics.

use hyper::Method;
use serde_json::{json, Map, Value};

use super::{param, UNBOUND};
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{
    parameter, with_context, ModelController, Outcome,
};
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::php;
use crate::AppState;
use ferrowall_model::firewall::util::is_ip_address;
use ferrowall_model::{Backend, Config, Context, Model};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("unbound", "overview", "is_enabled", |call| {
        Box::pin(is_enabled(call))
    });
    api.route("unbound", "overview", "is_block_list_enabled", |call| {
        Box::pin(is_block_list_enabled(call))
    });
    api.route("unbound", "overview", "rolling", |call| {
        Box::pin(rolling(call))
    });
    api.route("unbound", "overview", "totals", |call| {
        Box::pin(totals(call))
    });
    api.route("unbound", "overview", "search_queries", |call| {
        Box::pin(search_queries(call))
    });
    api.route("unbound", "overview", "get_policies", |call| {
        Box::pin(get_policies(call))
    });
    api.route("unbound", "overview", "reset", |call| Box::pin(reset(call)));
}

/// Runs `work` over the stored Unbound model, as the controller's constructor loads it.
fn with_model<T>(
    state: &AppState,
    call: &Call,
    work: impl FnOnce(&Model, &Context) -> T,
) -> Result<T, crate::base::api_mutable_model_controller_base::Failure> {
    let doc = Config::open(&state.config_path)?.document;
    Ok(with_context(state, &doc, &call.catalog, |ctx| {
        let model = UNBOUND.load(state, ctx)?;
        Ok::<_, ferrowall_model::Error>(work(&model, ctx))
    })?)
}

/// The blocklist types' options (`getTemplateNode()->type->getNodeData()`) and the
/// policies' content (`getNodeContent()`).
fn types_and_policies(model: &Model, ctx: &Context) -> (Value, Value) {
    let Some(blocklists) = model.get_node_by_reference("dnsbl.blocklist") else {
        return (Value::Null, Value::Null);
    };
    let types = blocklists
        .template_item()
        .and_then(|item| item.child("type"))
        .map_or(Value::Null, |field| field.node_data(ctx));
    (types, blocklists.get_node_content(ctx))
}

/// `isEnabledAction()`: `general.stats` as `getNodes()` gives it.
async fn is_enabled(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let stats = with_model(state, call, |model, ctx| {
            model.get_nodes(ctx)["general"]["stats"].clone()
        })?;
        Ok(json!({"enabled": stats}))
    })
    .await
}

/// `isBlockListEnabledAction()` (deprecated upstream, still there): whether any policy is
/// enabled.
async fn is_block_list_enabled(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let enabled = with_model(state, call, |model, ctx| {
            model
                .get_node_by_reference("dnsbl.blocklist")
                .map(|array| array.get_nodes(ctx))
                .and_then(|nodes| nodes.as_object().cloned())
                .is_some_and(|items| {
                    items
                        .values()
                        .any(|item| !php::empty(Some(&item["enabled"])))
                })
        })?;
        Ok(json!({"enabled": enabled}))
    })
    .await
}

/// `filter_var($text, FILTER_SANITIZE_NUMBER_INT)`: only digits, `+` and `-` kept.
fn sanitize_number_int(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '+' | '-'))
        .collect()
}

/// `RollingAction($timeperiod, $clients = '0')`: a minute's interval for a period of 1
/// hour, else ten minutes; per client when `clients` isn't empty. configd's answer decoded,
/// `[]` when it isn't JSON.
async fn rolling(call: Call) -> Reply {
    let Some(period) = param(&call, 0) else {
        return missing_parameter();
    };
    let clients = param(&call, 1).unwrap_or_else(|| "0".into());
    ModelController::run(call, move |state, _| {
        let interval = if php::loose_eq(&sanitize_number_int(&period), "1") {
            "60"
        } else {
            "600"
        };
        let kind = if php::empty_text(&clients) {
            "rolling"
        } else {
            "clients"
        };
        let answer = state
            .configd
            .configd_run(&configdp(
                &format!("unbound qstats {kind}"),
                &[interval, &period],
            ))
            .unwrap_or_default();
        Ok(decoded_or_empty(&answer))
    })
    .await
}

/// `json_decode($response, true) ?? []`.
fn decoded_or_empty(answer: &str) -> Value {
    match serde_json::from_str::<Value>(answer) {
        Ok(Value::Null) | Err(_) => json!([]),
        Ok(value) => php::assoc(value),
    }
}

/// An action called without the parameter its PHP method requires: the dispatcher finds no
/// action to call, which api.php answers as an unknown endpoint.
fn missing_parameter() -> Reply {
    Reply::Error(
        hyper::StatusCode::NOT_FOUND,
        json!({"errorMessage": "Endpoint not found"}),
    )
}

/// Each blocked domain's list code named, and given its category, from the types.
fn name_lists(entry: &mut Map<String, Value>, types: &Value) {
    let code = entry.get("blocklist").cloned().unwrap_or(Value::Null);
    let key = php::string(&code);
    if let Some(group) = types[&key].get("optgroup").filter(|g| !g.is_null()) {
        entry.insert("category".into(), group.clone());
    }
    let named = types[&key]
        .get("value")
        .filter(|value| !value.is_null())
        .cloned()
        .unwrap_or(code);
    entry.insert("blocklist".into(), named);
}

/// `totalsAction($maximum)`: `unbound qstats totals`, each top blocked domain's list
/// named; `[]` when configd's answer isn't a JSON object or list.
async fn totals(call: Call) -> Reply {
    let Some(maximum) = param(&call, 0) else {
        return missing_parameter();
    };
    ModelController::run(call, move |state, call| {
        let answer = state
            .configd
            .configd_run(&configdp("unbound qstats totals", &[&maximum]))
            .unwrap_or_default();
        let mut parsed = match serde_json::from_str::<Value>(&answer).map(php::assoc) {
            Ok(value @ (Value::Object(_) | Value::Array(_))) => value,
            _ => return Ok(json!([])),
        };
        let (types, _) = with_model(state, call, types_and_policies)?;
        if let Some(Value::Object(blocked)) = parsed.get_mut("top_blocked") {
            for entry in blocked.values_mut().filter_map(Value::as_object_mut) {
                name_lists(entry, &types);
            }
        }
        Ok(parsed)
    })
    .await
}

/// `searchQueriesAction()`: the queries of one client in a time slot (`qstats query`) when
/// the request names a client by IP address and its `timeStart` and `timeEnd` are ints (the
/// JSON numbers overview.volt's drill-down posts; text never is), else the last 1000
/// (`qstats details`); each named and given the front end's colour status (0 passed, 1
/// local or cached, 2 an rcode other than NOERROR, 3 blocked, 4 dropped), searched as a
/// record set.
async fn search_queries(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let client = parameter(call, "client")
            .map(|value| php::string(&value))
            .filter(|client| is_ip_address(client));
        // `is_int()`: a JSON number without a fraction; a query string's text never is.
        let int = |name: &str| match parameter(call, name) {
            Some(Value::Number(number)) if number.is_i64() || number.is_u64() => {
                Some(number.to_string())
            }
            _ => None,
        };
        let action = match (client, int("timeStart"), int("timeEnd")) {
            (Some(client), Some(start), Some(end)) => {
                configdp("unbound qstats query", &[&client, &start, &end])
            }
            _ => configdp("unbound qstats details", &["1000"]),
        };
        let answer = state.configd.configd_run(&action).unwrap_or_default();
        let mut parsed = decoded_or_empty(&answer);
        let (types, policies) = with_model(state, call, types_and_policies)?;
        let entries: Vec<&mut Map<String, Value>> = match &mut parsed {
            Value::Object(entries) => entries
                .values_mut()
                .filter_map(Value::as_object_mut)
                .collect(),
            Value::Array(entries) => entries
                .iter_mut()
                .filter_map(Value::as_object_mut)
                .collect(),
            _ => Vec::new(),
        };
        for entry in entries {
            name_lists(entry, &types);
            let uuid = entry.get("uuid").map(php::string).unwrap_or_default();
            let policy = policies[&uuid]
                .get("description")
                .filter(|value| !value.is_null())
                .cloned()
                .unwrap_or(json!(""));
            entry.insert("policy".into(), policy);
            let text = |key: &str| entry.get(key).map(php::string);
            let status = match text("action").as_deref() {
                Some("Block") => 3,
                Some("Drop") => 4,
                _ if matches!(
                    text("source").as_deref(),
                    Some("Local" | "Local-data" | "Cache")
                ) =>
                {
                    1
                }
                _ if text("rcode").unwrap_or_default() != "NOERROR" => 2,
                _ => 0,
            };
            entry.insert("status".into(), json!(status));
        }
        Ok(search_recordset_base(&call.post, &parsed, None, None, None))
    })
    .await
}

/// `getPoliciesAction()`: the policies' content.
async fn get_policies(call: Call) -> Reply {
    ModelController::run(call, |state, call| -> Outcome {
        let (_, policies) = with_model(state, call, types_and_policies)?;
        Ok(policies)
    })
    .await
}

/// `resetAction()`: on a POST, `unbound qstats reset`'s answer as it is.
async fn reset(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({"status": "failed"}));
        }
        let answer = state
            .configd
            .configd_run("unbound qstats reset")
            .unwrap_or_default();
        Ok(json!({"status": answer}))
    })
    .await
}
