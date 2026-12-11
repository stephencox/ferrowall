//! `controllers/OPNsense/Unbound/Api/DiagnosticsController.php`: Unbound's counters, cache
//! and infrastructure dumps, local data, zones and insecure domains, each as configd answers
//! it, and the blocklist tester (`unbound domain test`, 26.7.11: several domains, one row
//! each), its blocklists named from the model's blocklist types.

use hyper::Method;
use serde_json::{json, Map, Value};

use super::UNBOUND;
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{with_context, ModelController};
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::php;
use ferrowall_model::{Backend, Config};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("unbound", "diagnostics", "stats", |call| {
        Box::pin(stats(call))
    });
    api.route("unbound", "diagnostics", "dumpcache", |call| {
        Box::pin(dump(call, "unbound dumpcache"))
    });
    api.route("unbound", "diagnostics", "dumpinfra", |call| {
        Box::pin(dump(call, "unbound dumpinfra"))
    });
    api.route("unbound", "diagnostics", "listlocaldata", |call| {
        Box::pin(dump(call, "unbound listlocaldata"))
    });
    api.route("unbound", "diagnostics", "listlocalzones", |call| {
        Box::pin(dump(call, "unbound listlocalzones"))
    });
    api.route("unbound", "diagnostics", "listinsecure", |call| {
        Box::pin(dump(call, "unbound listinsecure"))
    });
    api.route("unbound", "diagnostics", "test_blocklist", |call| {
        Box::pin(test_blocklist(call))
    });
}

/// `$result != null`: PHP's loose comparison, which `false`, `0`, `""` and `[]` also meet.
fn loosely_null(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => true,
        Value::Number(number) => number.as_f64() == Some(0.0),
        Value::String(text) => text.is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(items) => items.is_empty(),
        Value::Bool(true) => false,
    }
}

/// `statsAction()`: `unbound stats` decoded as it is, `failed` when it decodes to nothing
/// (or to anything `!= null` rejects).
async fn stats(call: Call) -> Reply {
    ModelController::run(call, |state, _| {
        let answer = state
            .configd
            .configd_run("unbound stats")
            .unwrap_or_default();
        Ok(
            match serde_json::from_str::<Value>(&answer).map(php::assoc) {
                Ok(data) if !loosely_null(&data) => json!({"status": "ok", "data": data}),
                _ => json!({"status": "failed"}),
            },
        )
    })
    .await
}

/// The dump and list actions: configd's trimmed answer decoded, `failed` when it isn't
/// JSON (a decoded `null` too).
async fn dump(call: Call, action: &'static str) -> Reply {
    ModelController::run(call, move |state, _| {
        let answer = state.configd.configd_run(action).unwrap_or_default();
        Ok(
            match serde_json::from_str::<Value>(php::trim(&answer)).map(php::assoc) {
                Ok(data) if !data.is_null() => json!({"status": "ok", "data": data}),
                _ => json!({"status": "failed"}),
            },
        )
    })
    .await
}

/// `testBlocklistAction()` (26.7.11): `unbound domain test` with the posted domains (the
/// script splits them on commas) and source (none: an empty word, the script's default), each
/// domain's answer one row: its policy's fields merged in, the blocklist named by the model's
/// type (with its category), and the domain. Not a POST or no domain: `{"status":"error"}`.
async fn test_blocklist(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let failed = json!({"status": "error"});
        if call.method != Method::POST {
            return Ok(failed);
        }
        let Some(domain) = call.post.get("domain").map(php::string) else {
            return Ok(failed);
        };
        let src = call.post.get("src").map(php::string).unwrap_or_default();
        let answer = state
            .configd
            .configd_run(&configdp("unbound domain test", &[&domain, &src]))
            .unwrap_or_default();
        // `json_decode(…, true) ?? []`
        let result = serde_json::from_str::<Value>(&answer)
            .map(php::assoc)
            .unwrap_or(Value::Null);
        let doc = Config::open(&state.config_path)?.document;
        let types = with_context(state, &doc, &call.catalog, |ctx| {
            let model = UNBOUND.load(state, ctx)?;
            Ok::<_, ferrowall_model::Error>(
                model
                    .get_node_by_reference("dnsbl.blocklist")
                    .and_then(|array| array.template_item())
                    .and_then(|item| item.child("type"))
                    .map(|field| field.node_data(ctx))
                    .unwrap_or(Value::Null),
            )
        })?;
        let entries: Vec<(Value, Value)> = match result {
            Value::Object(entries) => entries
                .into_iter()
                .map(|(key, value)| (php::key_value(&key), value))
                .collect(),
            Value::Array(items) => items
                .into_iter()
                .enumerate()
                .map(|(at, value)| (json!(at), value))
                .collect(),
            _ => Vec::new(),
        };
        let mut domains = Vec::new();
        for (domain, response) in entries {
            // `if (!is_array($response)) continue;`
            let mut response: Map<String, Value> = match response {
                Value::Object(fields) => fields,
                Value::Array(items) => items
                    .into_iter()
                    .enumerate()
                    .map(|(at, value)| (at.to_string(), value))
                    .collect(),
                _ => continue,
            };
            if let Some(Value::Object(policy)) = response.get_mut("policy") {
                if let Some(code) = policy.get("bl").filter(|bl| !bl.is_null()).cloned() {
                    let key = php::string(&code);
                    if let Some(optgroup) = types[&key].get("optgroup").filter(|g| !g.is_null()) {
                        policy.insert("category".into(), optgroup.clone());
                    }
                    let named = types[&key]
                        .get("value")
                        .filter(|value| !value.is_null())
                        .cloned()
                        .unwrap_or(code);
                    policy.insert("bl".into(), named);
                }
            }
            // `array_merge($response, $response['policy'])`, then the policy itself unset. The
            // script writes the policy as an object; a list one (renumbered by array_merge in
            // PHP) never comes and stays as it is here.
            if let Some(Value::Object(policy)) = response.get("policy").cloned() {
                for (key, value) in policy {
                    response.insert(key, value);
                }
                response.shift_remove("policy");
            }
            response.insert("domain".into(), domain);
            domains.push(Value::Object(response));
        }
        Ok(Value::Array(domains))
    })
    .await
}
