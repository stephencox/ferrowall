//! `controllers/OPNsense/Routing/Api/GroupSettingsController.php`: System: Gateways: Group.
//! The base's edits over `OPNsense\Routing\GatewayGroups`; the search lists each tier's
//! gateways with dpinger's status, and a group something refers to is not deleted.

use std::future::Future;
use std::pin::Pin;

use ferrowall_model::{sprintf, Backend, Element, Model};
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use crate::base::api_mutable_model_controller_base::{failed, Failure, ModelController};
use crate::mvc::router::{Call, Endpoints, Reply};

pub(super) const GROUPS: ModelController = ModelController {
    class: r"OPNsense\Routing\GatewayGroups",
    name: "gateway_group",
    save_requires_admin: false,
};

const TIERS: [&str; 5] = ["item", "item2", "item3", "item4", "item5"];

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub fn routes(api: &mut Endpoints) {
    api.route("routing", "group_settings", "reconfigure", |call| {
        Box::pin(super::reconfigure(call))
    });
    api.route("routing", "group_settings", "search", search);
    api.route("routing", "group_settings", "get", |call| {
        let uuid = call.route.params.first().cloned();
        Box::pin(GROUPS.get_base(call, "gateway_group", "gateway_group", uuid))
    });
    api.route("routing", "group_settings", "set", |call| {
        let uuid = call.route.params.first().cloned();
        Box::pin(GROUPS.set_base(call, "gateway_group", "gateway_group", uuid))
    });
    api.route("routing", "group_settings", "add", |call| {
        Box::pin(GROUPS.add_base(call, "gateway_group", "gateway_group"))
    });
    api.route("routing", "group_settings", "del", del);
}

fn tier_names(group: &ferrowall_model::Field, tier: &str) -> Vec<String> {
    group
        .child(tier)
        .map(|field| field.value().split(',').map(str::to_string).collect())
        .unwrap_or_else(|| vec![String::new()])
}

/// `gatewayGroupsByGateway($gwname)`: the names of the groups with the gateway in a tier.
pub(super) fn groups_by_gateway(groups: &Model, gateway: &str) -> Vec<String> {
    let Some(array) = groups.get_node_by_reference("gateway_group") else {
        return Vec::new();
    };
    array
        .items()
        .filter(|(_, group)| {
            TIERS
                .iter()
                .flat_map(|tier| tier_names(group, tier))
                .any(|name| !crate::php::empty_text(&name) && name == gateway)
        })
        .map(|(_, group)| {
            group
                .child("name")
                .map(|name| name.value().to_string())
                .unwrap_or_default()
        })
        .collect()
}

/// `searchAction()`: the base's rows, each with its tiers' gateways and their status
/// (`label` from it), or "Disabled or inactive" for a gateway dpinger doesn't report.
fn search(call: Call) -> Action {
    Box::pin(ModelController::run(call, |state, call| {
        let mut statuses: Map<String, Value> = state
            .configd
            .configd_run("interface gateways status")
            .ok()
            .and_then(|answer| serde_json::from_str(&answer).ok())
            .and_then(|answer: Value| answer.as_object().cloned())
            .unwrap_or_default();
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        let tiers: Vec<(String, Vec<Vec<String>>)> =
            crate::base::api_mutable_model_controller_base::with_context(
                state,
                &doc,
                &call.catalog,
                |ctx| -> Result<_, Failure> {
                    let model = GROUPS.load(state, ctx)?;
                    Ok(model
                        .get_node_by_reference("gateway_group")
                        .into_iter()
                        .flat_map(|array| array.items())
                        .map(|(_, group)| {
                            let name = group
                                .child("name")
                                .map(|name| name.value().to_string())
                                .unwrap_or_default();
                            (
                                name,
                                TIERS.iter().map(|tier| tier_names(group, tier)).collect(),
                            )
                        })
                        .collect())
                },
            )?;
        let mut result = GROUPS.search_value(state, call, "gateway_group", None, None)?;
        for row in result["rows"].as_array_mut().into_iter().flatten() {
            let name = row["name"].as_str().unwrap_or_default().to_string();
            // `$config[$group['name']]`: the last group of that name.
            let Some((_, group_tiers)) = tiers.iter().rev().find(|(found, _)| *found == name)
            else {
                continue;
            };
            let mut gateways = Map::new();
            for (at, names) in group_tiers.iter().enumerate() {
                let mut listed = Vec::new();
                for gateway in names
                    .iter()
                    .filter(|gateway| !crate::php::empty_text(gateway))
                {
                    let entry = match statuses.get_mut(gateway).and_then(Value::as_object_mut) {
                        Some(status) => {
                            let said = status
                                .get("status")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string();
                            let label = if said.contains("down") {
                                "danger"
                            } else if said.contains("loss") || said.contains("delay") {
                                "warning"
                            } else if said.contains("none") {
                                "success"
                            } else {
                                "default"
                            };
                            status.insert("label".into(), json!(label));
                            Value::Object(status.clone())
                        }
                        None => {
                            let entry = json!({
                                "name": gateway,
                                "label": "danger",
                                "status_translated": call.catalog.gettext("Disabled or inactive"),
                            });
                            statuses.insert(gateway.clone(), entry.clone());
                            entry
                        }
                    };
                    listed.push(entry);
                }
                gateways.insert((at + 1).to_string(), Value::Array(listed));
            }
            row["gateways"] = Value::Object(gateways);
        }
        Ok(result)
    }))
}

/// `//*[text() = '<name>']` named `gateway`: each element referring to the group, as its
/// parent (what refers).
fn referring<'a>(element: &'a Element, name: &str, found: &mut Vec<&'a Element>) {
    for child in element.elements() {
        if child.name == "gateway" && child.text() == name {
            found.push(element);
        }
        referring(child, name, found);
    }
}

/// `delAction($uuids)`: refused for a group anything refers to by a `gateway` element.
fn del(call: Call) -> Action {
    let uuids = call.route.params.first().cloned().unwrap_or_default();
    if call.method != Method::POST {
        return Box::pin(async { Reply::Json(StatusCode::OK, failed()) });
    }
    Box::pin(GROUPS.edit(call, move |edit| {
        for uuid in uuids.split(',').filter(|uuid| !uuid.is_empty()) {
            let Some(name) = edit
                .model
                .get_node_by_reference(&format!("gateway_group.{uuid}"))
                .and_then(|group| group.child("name"))
                .map(|name| name.value().to_string())
            else {
                continue;
            };
            let mut found = Vec::new();
            let (_, document, _, call, _) = edit.parts();
            referring(&document.root, &name, &mut found);
            if let Some(parent) = found.first() {
                let descr = ["description", "descr", "name"]
                    .iter()
                    .filter_map(|key| parent.child(key).map(Element::text))
                    .find(|text| !crate::php::empty_text(text))
                    .unwrap_or_default();
                return Err(Failure::user(sprintf(
                    call.catalog
                        .gettext("Gateway group %s in use by %s %s (%s)"),
                    &[
                        &name,
                        &parent.name,
                        &descr,
                        parent.attr("uuid").unwrap_or_default(),
                    ],
                )));
            }
        }
        edit.del_base("gateway_group", &uuids)
    }))
}
