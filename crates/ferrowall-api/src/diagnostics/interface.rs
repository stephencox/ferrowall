//! `controllers/OPNsense/Diagnostics/Api/InterfaceController.php`'s route table:
//! `getRoutes` and `delRoute`. Its other actions belong to the Interfaces area.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use crate::backend::configdp;
use crate::mvc::request::parse_str;
use crate::mvc::router::{Call, Reply};
use crate::php;

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

/// `getInterfaceNames()`: each device by its interface's description, or its key in
/// capitals.
async fn interface_names(call: &Call) -> HashMap<String, String> {
    let mut names = HashMap::new();
    if let Ok(doc) = call.state.document().await {
        if let Some(interfaces) = doc.root.child("interfaces") {
            for node in interfaces.elements() {
                let device = node
                    .child("if")
                    .map(ferrowall_model::Element::text)
                    .unwrap_or_default();
                let descr = node
                    .child("descr")
                    .map(ferrowall_model::Element::text)
                    .unwrap_or_default();
                let name = if descr.is_empty() {
                    node.name.to_uppercase()
                } else {
                    descr
                };
                names.insert(device, name);
            }
        }
    }
    names
}

/// `getRoutesAction()`: the routes, numeric unless `resolve` is asked for, each with its
/// interface's description and an `id` of destination and gateway.
pub fn get_routes(call: Call) -> Action {
    Box::pin(async move {
        let resolve = call
            .post
            .get("resolve")
            .cloned()
            .or_else(|| parse_str(&call.query).get("resolve").cloned());
        let event = if php::empty(resolve.as_ref()) {
            "interface routes list -n json"
        } else {
            "interface routes list json"
        };
        let answer = call
            .state
            .configd
            .run_async(event)
            .await
            .unwrap_or_default();
        let mut table: Option<Value> = serde_json::from_str(&answer).ok();
        if let Some(Value::Array(_) | Value::Object(_)) = &table {
            let names = interface_names(&call).await;
            let entries: Vec<&mut Value> = match table.as_mut() {
                Some(Value::Array(list)) => list.iter_mut().collect(),
                Some(Value::Object(map)) => map.values_mut().collect(),
                _ => Vec::new(),
            };
            for entry in entries {
                let Value::Object(entry) = entry else {
                    continue;
                };
                let netif = php::string(entry.get("netif").unwrap_or(&Value::Null));
                let description = names.get(&netif).cloned().unwrap_or_default();
                entry.insert("intf_description".into(), json!(description));
                let id = format!(
                    "{},{}",
                    php::string(entry.get("destination").unwrap_or(&Value::Null)),
                    php::string(entry.get("gateway").unwrap_or(&Value::Null))
                );
                entry.insert("id".into(), json!(id));
            }
        }
        Reply::from_php(table)
    })
}

/// `delRouteAction()`: on a POST with both, `interface route del <destination> <gateway>`,
/// tags stripped, answering configd's message.
pub fn del_route(call: Call) -> Action {
    Box::pin(async move {
        let posted = |name: &str| {
            call.post
                .get(name)
                .map(|value| php::strip_tags(&php::string(value)))
        };
        let (Some(destination), Some(gateway)) = (posted("destination"), posted("gateway")) else {
            return Reply::Json(StatusCode::OK, json!({"message": "error"}));
        };
        if call.method != Method::POST {
            return Reply::Json(StatusCode::OK, json!({"message": "error"}));
        }
        let answer = call
            .state
            .configd
            .run_async(&configdp("interface route del", &[&destination, &gateway]))
            .await
            .unwrap_or_default();
        Reply::Json(StatusCode::OK, json!({"message": answer.trim()}))
    })
}
