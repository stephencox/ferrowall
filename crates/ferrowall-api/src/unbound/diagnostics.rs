//! `controllers/OPNsense/Unbound/Api/DiagnosticsController.php`: Unbound's counters, cache
//! and infrastructure dumps, local data, zones and insecure domains, each as configd answers
//! it, and the blocklist tester (`unbound domain test`), its answers named from the model's
//! blocklist types and policies.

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

/// `testBlocklistAction()`: a posted `domain` (and `src`, `127.0.0.1` when not posted)
/// given to `unbound domain test`; each answer's list code named (with its category) from
/// the blocklist types and its policy uuid named by the policy's description. `error` when
/// nothing came back.
async fn test_blocklist(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let failed = json!({"status": "error"});
        if call.method != Method::POST {
            return Ok(failed);
        }
        let Some(domain) = call.post.get("domain").map(php::string) else {
            return Ok(failed);
        };
        let src = call
            .post
            .get("src")
            .map_or_else(|| "127.0.0.1".to_string(), php::string);
        let answer = state
            .configd
            .configd_run(&configdp("unbound domain test", &[&domain, &src]))
            .unwrap_or_default();
        let mut response = match serde_json::from_str::<Value>(&answer).map(php::assoc) {
            Ok(value) if !php::empty(Some(&value)) => value,
            _ => return Ok(failed),
        };
        let doc = Config::open(&state.config_path)?.document;
        let (policies, types) = with_context(state, &doc, &call.catalog, |ctx| {
            let model = UNBOUND.load(state, ctx)?;
            let blocklists = model.get_node_by_reference("dnsbl.blocklist");
            let policies = blocklists.map(|array| array.get_node_content(ctx));
            let types = model
                .get_node_by_reference("dnsbl.blocklist")
                .and_then(|array| array.template_item())
                .and_then(|item| item.child("type"))
                .map(|field| field.node_data(ctx));
            Ok::<_, ferrowall_model::Error>((
                policies.unwrap_or(Value::Null),
                types.unwrap_or(Value::Null),
            ))
        })?;
        let entries: Vec<&mut Map<String, Value>> = match &mut response {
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
            if let Some(code) = entry.get("bl").filter(|bl| !bl.is_null()).cloned() {
                let key = php::string(&code);
                if let Some(optgroup) = types[&key].get("optgroup").filter(|g| !g.is_null()) {
                    entry.insert("category".into(), optgroup.clone());
                }
                let named = types[&key]
                    .get("value")
                    .filter(|value| !value.is_null())
                    .cloned()
                    .unwrap_or(code);
                entry.insert("bl".into(), named);
            }
            if let Some(uuid) = entry.get("uuid").filter(|uuid| !uuid.is_null()) {
                let description = policies[php::string(uuid)]
                    .get("description")
                    .filter(|value| !value.is_null())
                    .cloned()
                    .unwrap_or(json!(""));
                entry.insert("policy".into(), description);
            }
        }
        Ok(response)
    })
    .await
}
