//! `controllers/OPNsense/Firewall/Api/SourceNatController.php`: the Source NAT mode (kept
//! by the Filter model in the legacy `nat.outbound.mode`) and the rules: the manual ones in
//! hybrid and advanced mode, the automatic ones the PHP works out from the interfaces (shown
//! only, in automatic and hybrid mode, whatever category is picked), and the rule actions.

use ferrowall_model::{Config, Document, Element};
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

const VOLATILE: &[&str] = &["sort_order", "prio_group"];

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
        Box::pin(RULES.move_before(call, selected, target))
    });
    api.route("firewall", "source_nat", "toggle_rule_log", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        let log = param(&call, 1).unwrap_or_default();
        Box::pin(RULES.toggle_log(call, uuid, log))
    });
    api.route("firewall", "source_nat", "download_rules", |call| {
        Box::pin(RULES.download(call, VOLATILE, &[]))
    });
    api.route("firewall", "source_nat", "upload_rules", |call| {
        Box::pin(RULES.upload(call, VOLATILE, &[]))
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

/// `getAction()`: the base's answer cut down to `general` (null when the base answered
/// nothing, as it does to anything but a GET).
async fn get(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let data = FILTER.get_action(state, call)?;
        let general = data
            .get("filter")
            .and_then(|filter| filter.get("general"))
            .cloned()
            .unwrap_or(Value::Null);
        Ok(json!({ "filter": { "general": general } }))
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

/// `getAutomaticOutboundNatRules()`: for each interface with an IPv4 address (static, or
/// DHCP or PPPoE) that looks like an uplink (DHCP, PPPoE, or a gateway) and isn't OpenVPN,
/// an ISAKMP rule and a catch-all rule from every other such interface's network to its
/// address. Shown only: the backend makes its own.
pub fn automatic_rules(doc: &Document, catalog: &ferrowall_model::gettext::Catalog) -> Vec<Value> {
    let mut sources: Vec<String> = Vec::new();
    let mut uplinks: Vec<(String, String)> = Vec::new();
    for interface in doc
        .root
        .child("interfaces")
        .into_iter()
        .flat_map(Element::elements)
    {
        let text = |name: &str| interface.child(name).map(Element::text).unwrap_or_default();
        let (ipaddr, gateway, device) = (text("ipaddr"), text("gateway"), text("if"));
        let mut descr = text("descr");
        if descr.is_empty() {
            descr = interface.name.to_uppercase();
        }
        let dynamic = matches!(ipaddr.as_str(), "dhcp" | "pppoe");
        if !dynamic && !ferrowall_model::firewall::util::is_ipv4_address(&ipaddr) {
            continue;
        }
        let uplink = dynamic || (!gateway.is_empty() && gateway != "none");
        if uplink && !device.starts_with("ovpn") {
            uplinks.push((interface.name.clone(), descr));
        } else {
            sources.push(interface.name.clone());
        }
    }
    let source_net = sources.join(",");
    let mut rows = Vec::new();
    let mut sequence = 1;
    for (interface, descr) in uplinks {
        for (uuid, port, static_port, description) in [
            (
                format!("automatic_isakmp_{interface}"),
                "500",
                "1",
                catalog.gettext("Auto created rule for ISAKMP"),
            ),
            (
                format!("automatic_{interface}"),
                "",
                "0",
                catalog.gettext("Auto created rule"),
            ),
        ] {
            rows.push(json!({
                "uuid": uuid,
                "enabled": "1",
                "nonat": "0",
                "nosync": "0",
                "sequence": sequence.to_string(),
                "interface": interface,
                "%interface": descr,
                "ipprotocol": "inet",
                "%ipprotocol": "IPv4",
                "protocol": "any",
                "%protocol": "*",
                "source_net": source_net,
                "source_not": "0",
                "source_port": "",
                "destination_net": "any",
                "destination_not": "0",
                "destination_port": port,
                "target": format!("{interface}ip"),
                "target_port": "",
                "staticnatport": static_port,
                "log": "0",
                "categories": "",
                "tag": "",
                "tagged": "",
                "description": description,
                "is_automatic": true,
                "sort_order": format!("500000.0{sequence:06}"),
                "prio_group": "500000",
            }));
            sequence += 1;
        }
    }
    rows
}

/// `searchRuleAction()`: by mode, the manual rules (as `getNodeContent()` gives them) and
/// the automatic ones, each with its colours and its networks' and ports' alias details, in
/// a requested category (the automatic ones always), sorted by `sort_order`.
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
                records.extend(automatic_rules(&doc, &call.catalog));
            }
            let wanted = requested_categories(call);
            let networks = Networks::new(ctx, &call.catalog);
            let mut filter = |record: &mut Map<String, Value>| {
                let row = Value::Object(record.clone());
                let ids = split(&row, "categories");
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
                !crate::php::empty(record.get("is_automatic"))
                    || wanted.is_empty()
                    || ids.iter().any(|id| wanted.contains(id))
            };
            Ok(search_recordset_base(
                &call.post,
                &Value::Array(records),
                None,
                Some("sort_order"),
                Some(&mut filter),
            ))
        })
    })
    .await
}
