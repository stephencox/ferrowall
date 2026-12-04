//! `TrafficShaper/Api/SettingsController.php`: the base's actions over pipes, queues and
//! rules (deletes refused for items in use, `$internalModelUseSafeDelete`); a new pipe or
//! queue numbered as the model numbers it (`newPipeNumber()`, `newQueueNumber()`), a new or
//! copied rule's sequence one past the highest; pipes and queues as CSV, both ways.

use ferrowall_model::trafficshaper::{max_rule_sequence, new_number};
use hyper::Method;
use serde_json::{json, Value};

use super::{param, SHAPER};
use crate::base::api_mutable_model_controller_base::{with_context, Saving};
use crate::base::csv;
use crate::mvc::router::{Call, Endpoints, Reply};

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("trafficshaper", "settings", "get", |call| {
        Box::pin(SHAPER.get(call))
    });
    api.route("trafficshaper", "settings", "set", |call| {
        Box::pin(SHAPER.set(call))
    });
    let route = |api: &mut Endpoints, action: &str, handler: crate::mvc::router::Handler| {
        api.route("trafficshaper", "settings", action, handler);
    };
    route(api, "search_pipes", |call| {
        Box::pin(SHAPER.search_base(call, PIPES, None, Some("number")))
    });
    route(api, "search_queues", |call| {
        Box::pin(SHAPER.search_base(call, QUEUES, None, Some("number")))
    });
    route(api, "search_rules", |call| {
        Box::pin(SHAPER.search_base(call, RULES, None, Some("sequence")))
    });
    route(api, "get_pipe", |call| {
        let uuid = param(&call, 0);
        Box::pin(SHAPER.get_base(call, "pipe", PIPES, uuid))
    });
    route(api, "get_queue", |call| {
        let uuid = param(&call, 0);
        Box::pin(SHAPER.get_base(call, "queue", QUEUES, uuid))
    });
    route(api, "get_rule", |call| Box::pin(get_rule(call)));
    route(api, "set_pipe", |call| {
        let uuid = param(&call, 0);
        Box::pin(SHAPER.set_base(call, "pipe", PIPES, uuid))
    });
    route(api, "set_queue", |call| {
        let uuid = param(&call, 0);
        Box::pin(SHAPER.set_base(call, "queue", QUEUES, uuid))
    });
    route(api, "set_rule", |call| {
        let uuid = param(&call, 0);
        Box::pin(SHAPER.set_base(call, "rule", RULES, uuid))
    });
    route(api, "add_pipe", |call| {
        Box::pin(add_numbered(call, "pipe", PIPES))
    });
    route(api, "add_queue", |call| {
        Box::pin(add_numbered(call, "queue", QUEUES))
    });
    route(api, "add_rule", |call| {
        Box::pin(SHAPER.edit(call, |edit| {
            edit.add_base(
                "rule",
                RULES,
                &Saving::default(),
                Some(&json!({ "origin": "TrafficShaper" })),
            )
        }))
    });
    route(api, "del_pipe", |call| Box::pin(delete(call, PIPES)));
    route(api, "del_queue", |call| Box::pin(delete(call, QUEUES)));
    route(api, "del_rule", |call| Box::pin(delete(call, RULES)));
    route(api, "toggle_pipe", |call| Box::pin(toggle(call, PIPES)));
    route(api, "toggle_queue", |call| Box::pin(toggle(call, QUEUES)));
    route(api, "toggle_rule", |call| Box::pin(toggle(call, RULES)));
    route(api, "download_pipes", |call| {
        Box::pin(download(call, PIPES))
    });
    route(api, "download_queues", |call| {
        Box::pin(download(call, QUEUES))
    });
    route(api, "upload_pipes", |call| Box::pin(upload(call, PIPES)));
    route(api, "upload_queues", |call| Box::pin(upload(call, QUEUES)));
}

const PIPES: &str = "pipes.pipe";
const QUEUES: &str = "queues.queue";
const RULES: &str = "rules.rule";

/// `delBase()` with `$internalModelUseSafeDelete`: refused while the item is in use.
async fn delete(call: Call, path: &'static str) -> Reply {
    let uuid = param(&call, 0).unwrap_or_default();
    SHAPER
        .edit(call, move |edit| edit.del_base_safe(path, &uuid))
        .await
}

/// `toggleBase($path, $uuid, $enabled)`.
async fn toggle(call: Call, path: &'static str) -> Reply {
    let uuid = param(&call, 0).unwrap_or_default();
    let enabled = param(&call, 1);
    SHAPER.toggle_base(call, path, uuid, enabled).await
}

/// `addPipeAction()` and `addQueueAction()`: the new item numbered after the stored ones.
async fn add_numbered(call: Call, field: &'static str, path: &'static str) -> Reply {
    SHAPER
        .edit(call, move |edit| {
            let number = edit
                .model
                .get_node_by_reference(path)
                .map_or(10000, new_number);
            edit.add_base(
                field,
                path,
                &Saving::default(),
                Some(&json!({ "origin": "TrafficShaper", "number": number.to_string() })),
            )
        })
        .await
}

/// `getRuleAction($uuid)`: the rule, a new one or a copy (`fetchmode=copy`) with the next
/// sequence.
async fn get_rule(call: Call) -> Reply {
    let uuid = param(&call, 0);
    crate::base::api_mutable_model_controller_base::ModelController::run(
        call,
        move |state, call| {
            let mut result =
                SHAPER.get_value(state, call, "rule", "rules.rule", uuid.as_deref())?;
            let fetchmode = crate::mvc::request::parse_str(&call.query)
                .get("fetchmode")
                .cloned()
                .or_else(|| call.post.get("fetchmode").cloned())
                .map(|value| crate::php::string(&value));
            if uuid.is_none() || fetchmode.as_deref() == Some("copy") {
                let doc = ferrowall_model::Config::open(&state.config_path)?.document;
                let highest = with_context(state, &doc, &call.catalog, |ctx| {
                    let model = SHAPER.load(state, ctx)?;
                    let sequences: Vec<String> = model
                        .get_node_by_reference("rules.rule")
                        .into_iter()
                        .flat_map(|rules| rules.items())
                        .map(|(_, rule)| {
                            rule.child("sequence")
                                .map(|field| field.value().to_string())
                                .unwrap_or_default()
                        })
                        .collect();
                    let sequences: Vec<&str> = sequences.iter().map(String::as_str).collect();
                    Ok::<_, ferrowall_model::Error>(json!(max_rule_sequence(&sequences)))
                })?;
                if let Some(rule) = result.get_mut("rule").and_then(Value::as_object_mut) {
                    let next = highest.as_i64().unwrap_or(0) + 1;
                    rule.insert("sequence".into(), json!(next.to_string()));
                }
            }
            Ok(result)
        },
    )
    .await
}

/// `downloadPipesAction()` and `downloadQueuesAction()`: the stored items as CSV, each
/// with its `@uuid` first.
async fn download(call: Call, path: &'static str) -> Reply {
    if call.method != Method::GET {
        return Reply::Text(hyper::StatusCode::OK, String::new());
    }
    let text = crate::base::api_mutable_model_controller_base::ModelController::run(
        call,
        move |state, call| {
            let doc = ferrowall_model::Config::open(&state.config_path)?.document;
            with_context(state, &doc, &call.catalog, |ctx| {
                let model = SHAPER.load(state, ctx)?;
                let records: Vec<Vec<(String, String)>> =
                    model
                        .get_node_by_reference(path)
                        .into_iter()
                        .flat_map(|array| array.items())
                        .filter(|(_, item)| !item.state.is_static)
                        .map(|(uuid, item)| {
                            std::iter::once(("@uuid".to_string(), uuid.to_string()))
                                .chain(item.items().map(|(tag, field)| {
                                    (tag.to_string(), field.value().to_string())
                                }))
                                .collect()
                        })
                        .collect();
                Ok(json!(csv::export(&records)))
            })
        },
    )
    .await;
    match text {
        Reply::Json(_, Value::String(text)) => csv::reply(text).await,
        other => other,
    }
}

/// `uploadPipesAction()` and `uploadQueuesAction()`: the posted CSV imported by `@uuid`.
async fn upload(call: Call, path: &'static str) -> Reply {
    let payload = call
        .post
        .get("payload")
        .filter(|_| call.method == Method::POST)
        .map(crate::php::string);
    let Some(payload) = payload else {
        return Reply::Json(hyper::StatusCode::OK, json!({ "status": "failed" }));
    };
    SHAPER
        .edit(call, move |edit| {
            edit.import_csv(path, &payload, &["@uuid"])
        })
        .await
}
