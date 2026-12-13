//! `controllers/OPNsense/Routing/Api/SettingsController.php`: System: Gateways:
//! Configuration. The gateways as the system has them (`gatewaysIndexedByName()`, dynamic
//! ones included) with dpinger's status and the interfaces' subnets, each gateway's form
//! (a legacy or dynamic one by its name), and the base's edits with the deletion checks.

use std::future::Future;
use std::pin::Pin;

use ferrowall_model::routing::{gateways_indexed_by_name, get_default_gw, Included};
use ferrowall_model::{sprintf, Context, Document, Element};
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use crate::base::api_mutable_model_controller_base::{
    failed, with_context, Failure, ModelController,
};
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::www::legacy_util::ip_in_subnet;

pub(super) const GATEWAYS: ModelController = ModelController {
    class: r"OPNsense\Routing\Gateways",
    name: "gateways",
    save_requires_admin: false,
};

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

/// Everything `gatewaysIndexedByName(true, false, true)` includes: disabled and inactive
/// gateways, not the loopbacks.
const LISTED: Included = Included {
    disabled: true,
    localhost: false,
    inactive: true,
};

pub fn routes(api: &mut Endpoints) {
    api.route("routing", "settings", "get", |call| {
        Box::pin(GATEWAYS.get(call))
    });
    api.route("routing", "settings", "set", |call| {
        Box::pin(GATEWAYS.set(call))
    });
    api.route("routing", "settings", "reconfigure", |call| {
        Box::pin(super::reconfigure(call))
    });
    api.route("routing", "settings", "search_gateway", search_gateway);
    api.route("routing", "settings", "get_gateway", get_gateway);
    api.route("routing", "settings", "set_gateway", set_gateway);
    api.route("routing", "settings", "add_gateway", |call| {
        Box::pin(GATEWAYS.add_base(call, "gateway_item", "gateway_item"))
    });
    api.route("routing", "settings", "del_gateway", del_gateway);
    api.route("routing", "settings", "toggle_gateway", toggle_gateway);
}

fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}

use crate::php::{empty, string};

fn text(value: Option<&Value>) -> String {
    value.map(string).unwrap_or_default()
}

fn is_ip(text: &str) -> bool {
    text.parse::<std::net::IpAddr>().is_ok()
}

/// A configd answer as JSON (`json_decode(..., true) ?? []`).
fn decoded(ctx: &Context, action: &str) -> Map<String, Value> {
    match ctx
        .backend
        .configd_run(action)
        .ok()
        .and_then(|answer| serde_json::from_str(&answer).ok())
    {
        Some(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

fn interface<'a>(doc: &'a Document, name: &str) -> Option<&'a Element> {
    doc.root.child("interfaces")?.child(name)
}

fn interface_text(doc: &Document, name: &str, field: &str) -> String {
    interface(doc, name)
        .and_then(|iface| iface.child(field))
        .map(Element::text)
        .unwrap_or_default()
}

/// The `label_class` dpinger's status gives a gateway, `None` when it gives none.
fn status_class(status: &str) -> &'static str {
    if status.contains("down") {
        "fa fa-plug text-danger"
    } else if status.contains("loss") || status.contains("delay") {
        "fa fa-plug text-warning"
    } else if status.contains("none") {
        "fa fa-plug text-success"
    } else {
        "fa fa-plug text-default"
    }
}

/// "warn about misconfigured gateways": a static gateway address outside every subnet its
/// interface has (an interface with a static address of the family only).
fn misconfigured(
    doc: &Document,
    gateway: &Map<String, Value>,
    ifconfig: &Map<String, Value>,
) -> bool {
    if !empty(gateway.get("fargw")) {
        return false;
    }
    let Some(address) = gateway.get("gateway").map(|value| text(Some(value))) else {
        return false;
    };
    if !is_ip(&address) {
        return false;
    }
    let family = text(gateway.get("ipprotocol"));
    let setting = if family == "inet" {
        "ipaddr"
    } else {
        "ipaddrv6"
    };
    let own = interface_text(doc, &text(gateway.get("interface")), setting);
    if own.is_empty() || !is_ip(&own) {
        return false;
    }
    let Some(device) = ifconfig.get(&text(gateway.get("if"))) else {
        return false;
    };
    let key = if family == "inet" { "ipv4" } else { "ipv6" };
    let subnets: Vec<String> = device[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|ip| !empty(ip.get("ipaddr")) && !empty(ip.get("subnetbits")))
        .map(|ip| format!("{}/{}", text(ip.get("ipaddr")), text(ip.get("subnetbits"))))
        .collect();
    subnets.is_empty() || !subnets.iter().any(|subnet| ip_in_subnet(&address, subnet))
}

/// What `searchGatewayAction()` reads besides each gateway: the config, configd's
/// interfaces and gateway status, and the gateways in use as defaults.
struct Listing<'a> {
    doc: &'a Document,
    ifconfig: Map<String, Value>,
    statuses: Map<String, Value>,
    defaults: Vec<String>,
    catalog: &'a ferrowall_model::gettext::Catalog,
}

impl Listing<'_> {
    /// A gateway as the grid lists it.
    fn row(&self, mut row: Map<String, Value>) -> Value {
        let name = text(row.get("name"));
        if empty(row.get("uuid")) {
            row.insert("uuid".into(), json!(name));
        }
        // "kept this way to provide a compatible API experience"
        for (key, from) in [
            ("virtual", "virtual"),
            ("disabled", "disabled"),
            ("upstream", "defaultgw"),
        ] {
            let flag = json!(!empty(row.get(from)));
            row.insert(key.into(), flag);
        }
        row.insert("defaultgw".into(), json!(self.defaults.contains(&name)));
        let iface = text(row.get("interface"));
        let descr = interface_text(self.doc, &iface, "descr");
        let descr = if descr.is_empty() {
            iface.to_uppercase()
        } else {
            descr
        };
        row.insert("interface_descr".into(), json!(descr));
        let status = self
            .statuses
            .get(&name)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let shown = status
            .get("status_translated")
            .cloned()
            .unwrap_or_else(|| json!(self.catalog.gettext("Pending")));
        row.insert("status".into(), shown);
        for keyword in ["delay", "stddev", "loss"] {
            row.insert(
                keyword.into(),
                status.get(keyword).cloned().unwrap_or_else(|| json!("~")),
            );
        }
        let class = if !status.is_empty() {
            status_class(&text(status.get("status")))
        } else if empty(row.get("disabled")) && !empty(row.get("monitor_disable")) {
            "fa fa-plug text-success"
        } else {
            "fa fa-plug text-default"
        };
        row.insert("label_class".into(), json!(class));
        let warning = if empty(row.get("is_loopback")) && empty(row.get("if")) {
            Some("No interface attached")
        } else if misconfigured(self.doc, &row, &self.ifconfig) {
            Some("Misconfigured Gateway IP")
        } else {
            None
        };
        if let Some(warning) = warning {
            row.insert("status".into(), json!(self.catalog.gettext(warning)));
            row.insert("label_class".into(), json!("fa fa-plug text-warning"));
        }
        Value::Object(row)
    }
}

/// `searchGatewayAction()`.
fn search_gateway(call: Call) -> Action {
    Box::pin(ModelController::run(call, |state, call| {
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        with_context(call, &doc, |ctx| {
            // Independent reads, asked together.
            ctx.backend
                .prefetch(&["interface list ifconfig", "interface gateways status"]);
            let ifconfig = decoded(ctx, "interface list ifconfig");
            let statuses = decoded(ctx, "interface gateways status");
            let switching = doc
                .root
                .child("system")
                .and_then(|system| system.child("gw_switch_default"))
                .is_some_and(|found| !crate::php::empty_text(&found.text()));
            let down: Vec<String> = statuses
                .values()
                .filter(|status| switching && text(status.get("status")).contains("down"))
                .map(|status| text(status.get("name")))
                .collect();
            let listing = Listing {
                doc: &doc,
                ifconfig,
                defaults: ["inet", "inet6"]
                    .iter()
                    .filter_map(|family| get_default_gw(ctx, &down, family))
                    .map(|gateway| text(gateway.get("name")))
                    .collect(),
                statuses,
                catalog: &call.catalog,
            };
            let rows: Vec<Value> = gateways_indexed_by_name(ctx, LISTED)
                .into_iter()
                .filter_map(|(_, gateway)| match gateway {
                    Value::Object(row) => Some(listing.row(row)),
                    _ => None,
                })
                .collect();
            Ok(search_recordset_base(
                &call.post,
                &Value::Array(rows),
                None,
                None,
                None,
            ))
        })
    }))
}

fn is_uuid(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    parts.len() == 5
        && [8, 4, 4, 4, 12].iter().zip(&parts).all(|(length, part)| {
            part.len() == *length && part.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
}

/// `getGatewayAction($uuid)`: a gateway without a uuid (legacy or dynamic) by its name, as
/// a new item filled from it (a dynamic one without its address); else the base's.
fn get_gateway(call: Call) -> Action {
    let uuid = param(&call, 0).unwrap_or_default();
    if crate::php::empty_text(&uuid) {
        return Box::pin(GATEWAYS.get_base(call, "gateway_item", "gateway_item", None));
    }
    if is_uuid(&uuid) {
        return Box::pin(GATEWAYS.get_base(call, "gateway_item", "gateway_item", Some(uuid)));
    }
    Box::pin(ModelController::run(call, move |state, call| {
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        with_context(call, &doc, |ctx| {
            let found = gateways_indexed_by_name(ctx, LISTED).get(&uuid).cloned();
            match found.filter(|gateway| !empty(Some(gateway))) {
                Some(mut gateway) => {
                    if !empty(gateway.get("dynamic")) {
                        gateway["gateway"] = Value::Null;
                    }
                    let mut model = GATEWAYS.load(state, ctx)?;
                    let array = model
                        .get_node_by_reference_mut("gateway_item")
                        .ok_or_else(|| ferrowall_model::Error::Model("no gateway_item".into()))?;
                    let node = array.add(None)?;
                    node.set_nodes(&gateway)?;
                    Ok(json!({ "gateway_item": node.get_nodes(ctx) }))
                }
                None => {
                    Ok(GATEWAYS.get_value(state, call, "gateway_item", "gateway_item", None)?)
                }
            }
        })
    }))
}

/// `setGatewayAction($uuid)`: a gateway without a uuid (legacy or dynamic) is stored as a
/// new item.
fn set_gateway(call: Call) -> Action {
    let uuid = param(&call, 0).unwrap_or_default();
    let uuid = if is_uuid(&uuid) {
        uuid
    } else {
        ferrowall_model::generate_uuid()
    };
    Box::pin(GATEWAYS.set_base(call, "gateway_item", "gateway_item", Some(uuid)))
}

/// What refuses a gateway's deletion: an interface, a gateway group or a static route
/// using it, in that order.
fn in_use(
    edit_doc: &Document,
    groups: &ferrowall_model::Model,
    name: &str,
    ctx: &Context,
) -> Option<String> {
    let catalog = ctx.catalog;
    for iface in edit_doc
        .root
        .child("interfaces")
        .into_iter()
        .flat_map(Element::elements)
    {
        if iface
            .child("gateway")
            .map(Element::text)
            .unwrap_or_default()
            == name
        {
            let descr = iface
                .child("descr")
                .map_or_else(|| iface.name.clone(), Element::text);
            return Some(sprintf(
                catalog
                    .gettext("Gateway %s cannot be deleted because it is in use on Interface '%s'"),
                &[name, &descr],
            ));
        }
    }
    let using: Vec<String> = super::group_settings::groups_by_gateway(groups, name);
    if !using.is_empty() {
        return Some(sprintf(
            catalog.gettext(
                "Gateway %s cannot be deleted because it is in use on Gateway Group(s) '%s'",
            ),
            &[name, &using.join(", ")],
        ));
    }
    let routes: Vec<String> = edit_doc
        .root
        .child("staticroutes")
        .into_iter()
        .flat_map(Element::elements)
        .filter(|route| route.elements().next().is_some())
        .filter(|route| {
            route
                .child("gateway")
                .map(Element::text)
                .unwrap_or_default()
                == name
        })
        .map(|route| {
            route
                .child("network")
                .map(Element::text)
                .unwrap_or_default()
        })
        .collect();
    if !routes.is_empty() {
        return Some(sprintf(
            catalog.gettext(
                "Gateway %s cannot be deleted because it is in use on Static Route(s) '%s'",
            ),
            &[name, &routes.join(", ")],
        ));
    }
    None
}

/// `delGatewayAction($uuid)`.
fn del_gateway(call: Call) -> Action {
    let uuid = param(&call, 0).unwrap_or_default();
    if call.method != Method::POST || uuid.is_empty() {
        return Box::pin(async { Reply::Json(StatusCode::OK, failed()) });
    }
    Box::pin(GATEWAYS.edit(call, move |edit| {
        let reference = format!("gateway_item.{uuid}");
        let Some(name) = edit
            .model
            .get_node_by_reference(&reference)
            .and_then(|gateway| gateway.child("name"))
            .map(|name| name.value().to_string())
        else {
            return Ok(failed());
        };
        let (_, document, state, _, ctx) = edit.parts();
        let groups = super::group_settings::GROUPS.load(state, ctx)?;
        if let Some(message) = in_use(document, &groups, &name, ctx) {
            return Err(Failure::user(message));
        }
        edit.del_base("gateway_item", &uuid)
    }))
}

/// `toggleGatewayAction($uuid, $enabled)`: the base's toggle over `disabled`, inverted.
fn toggle_gateway(call: Call) -> Action {
    let (uuid, enabled) = (param(&call, 0).unwrap_or_default(), param(&call, 1));
    if call.method != Method::POST {
        return Box::pin(async { Reply::Json(StatusCode::OK, failed()) });
    }
    Box::pin(GATEWAYS.edit(call, move |edit| {
        let mut result = failed();
        if uuid.is_empty() {
            return Ok(result);
        }
        let Some(node) = edit
            .model
            .get_node_by_reference_mut(&format!("gateway_item.{uuid}.disabled"))
        else {
            return Ok(result);
        };
        let current = node.value().to_string();
        let changed = match enabled.as_deref() {
            Some(enabled @ ("0" | "1")) => {
                let disabled = if enabled == "0" { "1" } else { "0" };
                result["result"] = json!(if disabled == "0" {
                    "Enabled"
                } else {
                    "Disabled"
                });
                node.set_value(disabled);
                current != disabled
            }
            Some(_) => false,
            None if current == "0" => {
                result["result"] = json!("Disabled");
                node.set_value("1");
                true
            }
            None => {
                result["result"] = json!("Enabled");
                node.set_value("0");
                true
            }
        };
        result["changed"] = json!(changed);
        if changed {
            edit.save()?;
        }
        Ok(result)
    }))
}
