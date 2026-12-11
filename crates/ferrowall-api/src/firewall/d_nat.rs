//! `controllers/OPNsense/Firewall/Api/DNatController.php`: the port forwards (the DNat model,
//! over the legacy `<nat><rule>` elements). 26.7.10: the rule's audit is stamped by the base
//! (`setAuditMetadata()`), as for the other rule types. The list is sorted by sequence, with
//! the anti-lockout rules first; the toggle works on `disabled`.

use ferrowall_model::{Backend, Config};
use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use super::filter_base::{self, requested_categories, split, Networks, RuleSet};
use super::param;
use crate::base::api_mutable_model_controller_base::{failed, with_context, ModelController};
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::{Call, Endpoints, Reply};

const DNAT: ModelController = ModelController {
    class: r"OPNsense\Firewall\DNat",
    name: "DNat",
    save_requires_admin: false,
};

const PATH: &str = "rule";

const RULES: RuleSet = RuleSet {
    controller: DNAT,
    path: PATH,
    categories: Some(PATH),
};

const META: &[&str] = &[
    "source.network",
    "source.port",
    "destination.network",
    "destination.port",
    "target",
    "local-port",
];

/// `$export_ignore_extra`: what a port-forward export and import leave out besides the base's
/// (26.7.11 adds the legacy rules' `created` stamp).
const EXPORT_EXTRA: &[&str] = &[
    "associated-rule-id",
    "categories",
    "created",
    "destination.address",
    "source.address",
];

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("firewall", "d_nat", "get", |call| Box::pin(DNAT.get(call)));
    api.route("firewall", "d_nat", "set", |call| Box::pin(DNAT.set(call)));
    api.route("firewall", "d_nat", "search_rule", |call| {
        Box::pin(search(call))
    });
    api.route("firewall", "d_nat", "get_rule", |call| {
        let uuid = param(&call, 0);
        Box::pin(RULES.get(call, uuid))
    });
    api.route("firewall", "d_nat", "set_rule", |call| {
        let uuid = param(&call, 0);
        Box::pin(DNAT.set_base(call, "rule", PATH, uuid))
    });
    api.route("firewall", "d_nat", "add_rule", |call| {
        Box::pin(DNAT.add_base(call, "rule", PATH))
    });
    api.route("firewall", "d_nat", "del_rule", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(DNAT.del_base(call, PATH, uuid))
    });
    api.route("firewall", "d_nat", "toggle_rule", |call| {
        let uuid = param(&call, 0);
        let disabled = param(&call, 1);
        Box::pin(toggle(call, uuid, disabled))
    });
    api.route("firewall", "d_nat", "move_rule_before", |call| {
        let selected = param(&call, 0).unwrap_or_default();
        let target = param(&call, 1).unwrap_or_default();
        Box::pin(RULES.move_before(call, selected, target, None))
    });
    api.route("firewall", "d_nat", "toggle_rule_log", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        let log = param(&call, 1).unwrap_or_default();
        Box::pin(RULES.toggle_log(call, uuid, log))
    });
    api.route("firewall", "d_nat", "download_rules", |call| {
        Box::pin(RULES.download(call, EXPORT_EXTRA, &[]))
    });
    api.route("firewall", "d_nat", "upload_rules", |call| {
        Box::pin(RULES.upload(call, EXPORT_EXTRA, &[]))
    });
    api.route("firewall", "d_nat", "list_categories", |call| {
        Box::pin(RULES.list_categories(call))
    });
    api.route("firewall", "d_nat", "list_network_select_options", |call| {
        Box::pin(filter_base::network_options(call))
    });
    api.route("firewall", "d_nat", "list_port_select_options", |call| {
        Box::pin(filter_base::port_options(call))
    });
    api.route("firewall", "d_nat", "apply", |call| {
        Box::pin(filter_base::apply(call))
    });
}

/// `toggleRuleAction($uuid, $disabled)`: `disabled` set to 0 or 1 as given, or flipped,
/// answered `Enabled` or `Disabled`, and saved unvalidated.
async fn toggle(call: Call, uuid: Option<String>, disabled: Option<String>) -> Reply {
    if call.method != Method::POST || uuid.is_none() {
        return Reply::Json(StatusCode::OK, failed());
    }
    let uuid = uuid.unwrap_or_default();
    DNAT.edit(call, move |edit| {
        let reference = format!("{PATH}.{uuid}.disabled");
        let Some(field) = edit.model.get_node_by_reference_mut(&reference) else {
            return Ok(failed());
        };
        let value = match disabled.as_deref() {
            Some(wanted @ ("0" | "1")) => wanted.to_string(),
            _ if field.value() == "1" => "0".into(),
            _ => "1".into(),
        };
        field.set_value(&value);
        let answer = if crate::php::empty_text(field.value()) {
            "Enabled"
        } else {
            "Disabled"
        };
        edit.save_unvalidated()?;
        Ok(json!({ "result": answer }))
    })
    .await
}

/// `getAutomaticDestinationNatRules()` (26.7.10): configd's `filter list
/// automatic_destination_nat` (`{provider: [rule…]}`) as rows, numbered across providers,
/// each named by its interface's description (an empty one stays empty; a missing one is
/// the key in capitals), in the automatic group (100000).
fn automatic_rules(doc: &ferrowall_model::Document, answer: &str) -> Vec<Value> {
    let decoded: Value = serde_json::from_str(answer).unwrap_or(Value::Null);
    let Value::Object(providers) = decoded else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    let mut sequence = 1;
    for (provider, rules) in &providers {
        let rules: Vec<&Value> = match rules {
            Value::Array(items) => items.iter().collect(),
            Value::Object(entries) => entries.values().collect(),
            _ => Vec::new(),
        };
        for rule in rules {
            let get = |key: &str| rule.get(key).filter(|value| !value.is_null());
            let text = |key: &str| get(key).cloned().unwrap_or(json!(""));
            let either = |flat: &str, nested: &str, part: &str| {
                get(flat)
                    .or_else(|| {
                        rule.get(nested)
                            .and_then(|inner| inner.get(part))
                            .filter(|v| !v.is_null())
                    })
                    .cloned()
                    .unwrap_or(json!(""))
            };
            let set = |key: &str| {
                if crate::php::empty(get(key)) {
                    "0"
                } else {
                    "1"
                }
            };
            let interface = get("interface").map(crate::php::string).unwrap_or_default();
            // `(string)($config->interfaces->{$interface}->descr ?? strtoupper($interface))`
            let descr = doc
                .root
                .child("interfaces")
                .and_then(|found| found.child(&interface))
                .and_then(|found| found.child("descr"))
                .map_or_else(|| interface.to_uppercase(), ferrowall_model::Element::text);
            let ipprotocol = get("ipprotocol")
                .map(crate::php::string)
                .unwrap_or_default();
            let family = match ipprotocol.as_str() {
                "inet" => "IPv4",
                "inet6" => "IPv6",
                _ => "*",
            };
            let protocol = get("protocol").map(crate::php::string).unwrap_or_default();
            rows.push(json!({
                "uuid": format!("automatic_{provider}_{sequence}"),
                "ipprotocol": text("ipprotocol"),
                "%ipprotocol": family,
                "protocol": text("protocol"),
                "%protocol": protocol.to_uppercase(),
                "disabled": "0",
                "nordr": set("nordr"),
                "interface": interface,
                "%interface": descr,
                "source.network": either("from", "source", "network"),
                "source.port": either("from_port", "source", "port"),
                "source.not": set("from_not"),
                "destination.network": either("to", "destination", "network"),
                "destination.port": either("to_port", "destination", "port"),
                "destination.not": set("to_not"),
                "target": text("target"),
                "local-port": text("localport"),
                "natreflection": text("natreflection"),
                "descr": text("descr"),
                "is_automatic": true,
                "ref": text("#ref"),
                "sort_order": format!("100000.0{sequence:06}"),
                "prio_group": "100000",
            }));
            sequence += 1;
        }
    }
    rows
}

/// `searchRuleAction()` (26.7.10): the stored rules flattened (`getFlatNodes()`: each
/// field by its dotted name, with `%name` where its description differs), sorted into the
/// interface group (400000), or 600000 when none of the interfaces they name exists; then
/// the automatic ones from configd; all searched together (in a requested category), sorted
/// by `sort_order` and paged, and only the rows returned get their colours and their
/// networks' and ports' alias details.
async fn search(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        let answer = state
            .configd
            .configd_run("filter list automatic_destination_nat")
            .unwrap_or_default();
        with_context(state, &doc, &call.catalog, |ctx| {
            let model = DNAT.load(state, ctx)?;
            let mut records: Vec<Value> = Vec::new();
            for (uuid, rule) in model
                .get_node_by_reference(PATH)
                .into_iter()
                .flat_map(|array| array.items())
                .filter(|(_, rule)| !rule.state.is_static)
            {
                let mut record = serde_json::Map::new();
                record.insert("uuid".into(), json!(uuid));
                let prefix = format!("{}.", rule.state.reference);
                for field in rule.flat_nodes() {
                    let name = field
                        .state
                        .reference
                        .strip_prefix(&prefix)
                        .unwrap_or(&field.state.reference)
                        .to_string();
                    let value = field.value().to_string();
                    let description = field.description(ctx);
                    record.insert(name.clone(), json!(value));
                    if !crate::php::loose_eq(&value, &description) {
                        record.insert(format!("%{name}"), json!(description));
                    }
                }
                let interfaces = record
                    .get("interface")
                    .map(crate::php::string)
                    .filter(|value| !value.is_empty())
                    .map(|value| value.split(',').map(str::to_string).collect::<Vec<_>>())
                    .unwrap_or_default();
                let exists = interfaces.iter().any(|interface| {
                    doc.root
                        .child("interfaces")
                        .is_some_and(|found| found.child(interface).is_some())
                });
                let priority = if !interfaces.is_empty() && !exists {
                    600_000
                } else {
                    400_000
                };
                let sequence = record
                    .get("sequence")
                    .map(crate::php::string)
                    .unwrap_or_default();
                let sequence: i64 = crate::php::whole(crate::php::number(Some(&json!(sequence))))
                    .parse()
                    .unwrap_or(0);
                record.insert(
                    "sort_order".into(),
                    json!(format!("{priority}.0{sequence:06}")),
                );
                record.insert("prio_group".into(), json!(priority.to_string()));
                records.push(Value::Object(record));
            }
            records.extend(automatic_rules(&doc, &answer));
            let wanted = requested_categories(call);
            let mut filter = |record: &mut serde_json::Map<String, Value>| {
                let ids = split(&Value::Object(record.clone()), "categories");
                wanted.is_empty() || ids.iter().any(|id| wanted.contains(id))
            };
            let mut result = search_recordset_base(
                &call.post,
                &Value::Array(records),
                None,
                Some("sort_order"),
                Some(&mut filter),
            );
            let networks = Networks::new(ctx, &call.catalog);
            if let Some(Value::Array(rows)) = result.get_mut("rows") {
                for row in rows.iter_mut() {
                    let ids = split(row, "categories");
                    let names: Vec<&str> = ids.iter().map(String::as_str).collect();
                    let colors = filter_base::category_colors(ctx, &names);
                    let Value::Object(row) = row else { continue };
                    row.insert("category_colors".into(), colors);
                    for field in META {
                        let value = row.get(*field).map(crate::php::string).unwrap_or_default();
                        if !crate::php::empty_text(&value) {
                            row.insert(format!("alias_meta_{field}"), networks.meta(&value));
                        }
                    }
                }
            }
            Ok(result)
        })
    })
    .await
}
