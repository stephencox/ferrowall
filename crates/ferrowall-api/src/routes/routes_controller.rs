//! `controllers/OPNsense/Routes/Api/RoutesController.php`: the base's actions over
//! `OPNsense\Routes\Route`. A route moved to another network, or deleted, leaves the network
//! it had in `/tmp/delete_route_<uuid>.todo` for rc.routing_configure to remove on apply.

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;

use ferrowall_model::{Backend, Element};
use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use crate::base::api_mutable_model_controller_base::{failed, ModelController};
use crate::mvc::router::{Call, Endpoints, Reply};

const ROUTES: ModelController = ModelController {
    class: r"OPNsense\Routes\Route",
    name: "route",
    save_requires_admin: false,
};

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub fn routes(api: &mut Endpoints) {
    api.route("routes", "routes", "get", |call| Box::pin(ROUTES.get(call)));
    api.route("routes", "routes", "set", |call| Box::pin(ROUTES.set(call)));
    api.route("routes", "routes", "searchroute", |call| {
        Box::pin(ROUTES.search_base(call, "route", None, Some("description")))
    });
    api.route("routes", "routes", "getroute", |call| {
        let uuid = param(&call, 0);
        Box::pin(ROUTES.get_base(call, "route", "route", uuid))
    });
    api.route("routes", "routes", "addroute", |call| {
        Box::pin(ROUTES.add_base(call, "route", "route"))
    });
    api.route("routes", "routes", "setroute", setroute);
    api.route("routes", "routes", "delroute", delroute);
    api.route("routes", "routes", "toggleroute", |call| {
        let (uuids, enabled) = (param(&call, 0).unwrap_or_default(), param(&call, 1));
        Box::pin(ROUTES.toggle_base(call, "route", uuids, enabled))
    });
    api.route("routes", "routes", "reconfigure", |call| {
        Box::pin(reconfigure(call))
    });
}

fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}

/// `/tmp/delete_route_<uuid>.todo`.
fn todo(tmp: &Path, uuid: &str) -> std::path::PathBuf {
    tmp.join(format!("delete_route_{uuid}.todo"))
}

/// The stored route's network (`getBase()`'s `network`, as NetworkField gives it: its value).
fn stored_network(config: &Path, uuid: &str) -> Option<String> {
    let doc = ferrowall_model::Config::open(config).ok()?.document;
    let route = doc
        .root
        .child("staticroutes")?
        .children_named("route")
        .find(|route| route.attr("uuid") == Some(uuid))?;
    Some(
        route
            .child("network")
            .map(Element::text)
            .unwrap_or_default(),
    )
}

/// `setrouteAction($uuid)`: a route posted with another network than it has leaves the one
/// it had for the apply (once: an earlier one not yet applied stays), then `setBase()`.
fn setroute(call: Call) -> Action {
    let uuid = param(&call, 0).unwrap_or_default();
    Box::pin(async move {
        let state = Arc::clone(&call.state);
        let posted = crate::php::string(&call.post["route"]["network"]);
        let at = uuid.clone();
        let noted = tokio::task::spawn_blocking(move || {
            let Some(network) =
                stored_network(&state.config_path, &at).filter(|network| !network.is_empty())
            else {
                return Ok(());
            };
            let file = todo(state.system.tmp_dir(), &at);
            if posted != network && !file.exists() {
                std::fs::write(file, network)?;
            }
            Ok::<(), std::io::Error>(())
        })
        .await;
        if !matches!(noted, Ok(Ok(()))) {
            return Reply::Json(StatusCode::INTERNAL_SERVER_ERROR, failed());
        }
        ROUTES.set_base(call, "route", "route", Some(uuid)).await
    })
}

/// `delrouteAction($uuid)`: `delBase()`, and the network a deleted route had left for the
/// apply.
fn delroute(call: Call) -> Action {
    let uuid = param(&call, 0).unwrap_or_default();
    if call.method != Method::POST {
        return Box::pin(async { Reply::Json(StatusCode::OK, failed()) });
    }
    Box::pin(ROUTES.edit(call, move |edit| {
        let network = edit
            .model
            .get_node_by_reference(&format!("route.{uuid}.network"))
            .map(|network| network.value().to_string())
            .unwrap_or_default();
        let result = edit.del_base("route", &uuid)?;
        if result["result"] == "deleted" {
            let (_, _, state, _, _) = edit.parts();
            std::fs::write(todo(state.system.tmp_dir(), &uuid), network)
                .map_err(|err| ferrowall_model::Error::Model(err.to_string()))?;
        }
        Ok(result)
    }))
}

/// `reconfigureAction()`: the routes configured again, on a POST.
async fn reconfigure(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({ "status": "failed" }));
        }
        let answer = state
            .configd
            .configd_run("interface routes configure")
            .unwrap_or_default();
        let answer = answer.trim();
        let status = if answer == "OK" {
            "ok".to_string()
        } else {
            format!("error reloading routes ({answer})")
        };
        Ok(json!({ "status": status }) as Value)
    })
    .await
}
