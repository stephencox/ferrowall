//! `controllers/OPNsense/Firewall/Api/SourceNatController.php`: the Source NAT mode (kept
//! by the Filter model in the legacy `nat.outbound.mode`) and the rules: the manual ones in
//! hybrid and advanced mode, the automatic ones the PHP works out from the interfaces (shown
//! only, in automatic and hybrid mode, whatever category is picked), and the rule actions.

use ferrowall_model::{Backend, Config, Document, Element};
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::filter_base::{self, requested_categories, split, Networks, RuleSet, FILTER};
use super::param;
use crate::base::api_mutable_model_controller_base::{with_context, ModelController};
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::{Call, Endpoints, Reply};

const PATH: &str = "snatrules.rule";

const RULES: RuleSet = RuleSet {
    controller: FILTER,
    path: PATH,
    categories: Some(PATH),
};

const META: &[&str] = &[
    "source_net",
    "source_port",
    "destination_net",
    "destination_port",
    "target",
    "target_port",
];

pub(super) fn routes(api: &mut Endpoints) {
    api.route("firewall", "source_nat", "get", |call| Box::pin(get(call)));
    api.route("firewall", "source_nat", "set", |call| Box::pin(set(call)));
    api.route("firewall", "source_nat", "search_rule", |call| {
        Box::pin(search(call))
    });
    api.route("firewall", "source_nat", "get_rule", |call| {
        let uuid = param(&call, 0);
        Box::pin(RULES.get(call, uuid))
    });
    api.route("firewall", "source_nat", "set_rule", |call| {
        let uuid = param(&call, 0);
        Box::pin(FILTER.set_base(call, "rule", PATH, uuid))
    });
    api.route("firewall", "source_nat", "add_rule", |call| {
        Box::pin(FILTER.add_base(call, "rule", PATH))
    });
    api.route("firewall", "source_nat", "del_rule", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(FILTER.del_base(call, PATH, uuid))
    });
    api.route("firewall", "source_nat", "toggle_rule", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        let enabled = param(&call, 1);
        Box::pin(FILTER.toggle_base(call, PATH, uuid, enabled))
    });
    api.route("firewall", "source_nat", "move_rule_before", |call| {
        let selected = param(&call, 0).unwrap_or_default();
        let target = param(&call, 1).unwrap_or_default();
        Box::pin(RULES.move_before(call, selected, target, None))
    });
    api.route("firewall", "source_nat", "toggle_rule_log", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        let log = param(&call, 1).unwrap_or_default();
        Box::pin(RULES.toggle_log(call, uuid, log))
    });
    api.route("firewall", "source_nat", "download_rules", |call| {
        Box::pin(RULES.download(call, &[], &[]))
    });
    api.route("firewall", "source_nat", "upload_rules", |call| {
        Box::pin(RULES.upload(call, &[], &[]))
    });
    api.route("firewall", "source_nat", "list_categories", |call| {
        Box::pin(RULES.list_categories(call))
    });
    api.route(
        "firewall",
        "source_nat",
        "list_network_select_options",
        |call| Box::pin(filter_base::network_options(call)),
    );
    api.route(
        "firewall",
        "source_nat",
        "list_port_select_options",
        |call| Box::pin(filter_base::port_options(call)),
    );
    api.route("firewall", "source_nat", "apply", |call| {
        Box::pin(filter_base::apply(call))
    });
}

/// `getAction()` (26.7.10): the model's `general` nodes, whatever the method.
async fn get(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        with_context(state, &doc, &call.catalog, |ctx| {
            let model = FILTER.load(state, ctx)?;
            let general = model
                .get_node_by_reference("general")
                .map_or(Value::Null, |node| node.get_nodes(ctx));
            Ok(json!({ "filter": { "general": general } }))
        })
    })
    .await
}

/// `setAction()`: the posted `filter.general` validated, then saved without the model's
/// own validation (the mode goes to `nat.outbound.mode`).
async fn set(call: Call) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({ "result": "failed" }));
    }
    FILTER
        .edit(call, |edit| {
            let posted = edit
                .call
                .post
                .get("filter")
                .and_then(|filter| filter.get("general"))
                .cloned()
                .unwrap_or_else(|| json!([]));
            if let Some(general) = edit.model.get_node_by_reference_mut("general") {
                general.set_nodes(&posted)?;
            }
            let result = edit.validate(Some("general"), Some("filter.general"));
            if !crate::php::empty(result.get("result")) {
                return Ok(Value::Object(result));
            }
            edit.save_unvalidated()
        })
        .await
}

/// `getAutomaticOutboundNatRules()` (26.7.10): from configd's `filter list
/// automatic_source_nat` (`{pf: {interface: {network: label}}}`, what the last filter
/// reload made), for each interface an ISAKMP rule and a catch-all rule from its networks,
/// named by the interface's description (an empty one stays empty; a missing one is the
/// key in capitals). Shown only: the backend makes its own.
pub fn automatic_rules(
    doc: &Document,
    answer: &str,
    catalog: &ferrowall_model::gettext::Catalog,
) -> Vec<Value> {
    let decoded: Value = serde_json::from_str(answer).unwrap_or(Value::Null);
    let mut rows = Vec::new();
    let mut sequence = 1;
    let Some(Value::Object(interfaces)) = decoded.get("pf") else {
        return rows;
    };
    for (interface, networks) in interfaces {
        // `(string)($config->interfaces->{$if}->descr ?? strtoupper($if))`
        let descr = doc
            .root
            .child("interfaces")
            .and_then(|found| found.child(interface))
            .and_then(|found| found.child("descr"))
            .map_or_else(|| interface.to_uppercase(), Element::text);
        let source_net = match networks {
            Value::Object(entries) => entries.keys().cloned().collect::<Vec<_>>().join(","),
            Value::Array(items) => (0..items.len())
                .map(|index| index.to_string())
                .collect::<Vec<_>>()
                .join(","),
            _ => String::new(),
        };
        rows.push(json!({
            "uuid": format!("automatic_isakmp_{interface}"),
            "enabled": "1",
            "sequence": sequence.to_string(),
            "interface": interface,
            "%interface": descr,
            "ipprotocol": "inet",
            "%ipprotocol": "IPv4",
            "protocol": "any",
            "source_net": source_net,
            "destination_port": "500",
            "staticnatport": "1",
            "description": catalog.gettext("Auto created rule for ISAKMP"),
            "is_automatic": true,
            "sort_order": format!("500000.0{sequence:06}"),
            "prio_group": "500000",
        }));
        sequence += 1;
        rows.push(json!({
            "uuid": format!("automatic_{interface}"),
            "enabled": "1",
            "sequence": sequence.to_string(),
            "interface": interface,
            "%interface": descr,
            "ipprotocol": "inet",
            "%ipprotocol": "IPv4",
            "protocol": "any",
            "source_net": source_net,
            "staticnatport": "0",
            "description": catalog.gettext("Auto created rule"),
            "is_automatic": true,
            "sort_order": format!("500000.0{sequence:06}"),
            "prio_group": "500000",
        }));
        sequence += 1;
    }
    rows
}

/// `searchRuleAction()`: by mode, the manual rules (as `getNodeContent()` gives them) and
/// the automatic ones, in a requested category (the automatic ones always), sorted by
/// `sort_order`; the rows returned then get their colours and their networks' and ports'
/// alias details.
async fn search(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        with_context(state, &doc, &call.catalog, |ctx| {
            let model = FILTER.load(state, ctx)?;
            let mode = model
                .get_node_by_reference("general.snat_mode")
                .map(|field| field.value().to_string())
                .unwrap_or_default();
            let mut records: Vec<Value> = Vec::new();
            if matches!(mode.as_str(), "hybrid" | "advanced") {
                if let Some(rules) = model.get_node_by_reference(PATH) {
                    for (uuid, rule) in rules.items() {
                        let mut record = Map::new();
                        record.insert("uuid".into(), json!(uuid));
                        if let Value::Object(content) = rule.get_node_content(ctx) {
                            record.extend(content);
                        }
                        records.push(Value::Object(record));
                    }
                }
            }
            if matches!(mode.as_str(), "automatic" | "hybrid") {
                let answer = state
                    .configd
                    .configd_run("filter list automatic_source_nat")
                    .unwrap_or_default();
                records.extend(automatic_rules(&doc, &answer, &call.catalog));
            }
            let wanted = requested_categories(call);
            let mut filter = |record: &mut Map<String, Value>| {
                let ids = split(&Value::Object(record.clone()), "categories");
                // "Always show the automatic rules, even when a category is selected"
                !crate::php::empty(record.get("is_automatic"))
                    || wanted.is_empty()
                    || ids.iter().any(|id| wanted.contains(id))
            };
            let mut result = search_recordset_base(
                &call.post,
                &Value::Array(records),
                None,
                Some("sort_order"),
                Some(&mut filter),
            );
            // 26.7.10 decorates only the rows returned, after the search: a phrase no longer
            // matches a category name or an alias' details.
            let networks = Networks::new(ctx, &call.catalog);
            if let Some(Value::Array(rows)) = result.get_mut("rows") {
                for row in rows.iter_mut() {
                    let Value::Object(record) = row else { continue };
                    let ids = split(&Value::Object(record.clone()), "categories");
                    let names: Vec<&str> = ids.iter().map(String::as_str).collect();
                    record.insert(
                        "category_colors".into(),
                        filter_base::category_colors(ctx, &names),
                    );
                    for field in META {
                        let value = record
                            .get(*field)
                            .map(crate::php::string)
                            .unwrap_or_default();
                        if !crate::php::empty_text(&value) {
                            record.insert(format!("alias_meta_{field}"), networks.meta(&value));
                        }
                    }
                }
            }
            Ok(result)
        })
    })
    .await
}
