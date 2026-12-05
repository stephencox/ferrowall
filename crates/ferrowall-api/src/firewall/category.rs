//! `controllers/OPNsense/Firewall/Api/CategoryController.php`: the rule categories.
//!
//! A rename rewrites the legacy rules' category lists in the same save; a category a legacy
//! rule names, or whose uuid an MVC item holds (safe delete), isn't deleted. The list
//! downloads and uploads as CSV, matched by name.

use ferrowall_model::firewall::category as model;
use hyper::Method;
use serde_json::{json, Value};

use super::param;
use crate::base::api_mutable_model_controller_base::{Failure, ModelController, Saving};
use crate::base::csv;
use crate::mvc::router::{Call, Endpoints, Reply};

const CATEGORY: ModelController = ModelController {
    class: r"OPNsense\Firewall\Category",
    name: "category",
    save_requires_admin: false,
};

const ITEMS: &str = "categories.category";

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("firewall", "category", "get", |call| {
        Box::pin(CATEGORY.get(call))
    });
    api.route("firewall", "category", "set", |call| {
        Box::pin(CATEGORY.set(call))
    });
    api.route("firewall", "category", "search_item", |call| {
        Box::pin(search(call))
    });
    api.route("firewall", "category", "get_item", |call| {
        let uuid = param(&call, 0);
        Box::pin(CATEGORY.get_base(call, "category", ITEMS, uuid))
    });
    api.route("firewall", "category", "add_item", |call| {
        Box::pin(CATEGORY.add_base(call, "category", ITEMS))
    });
    api.route("firewall", "category", "set_item", |call| {
        Box::pin(set_item(call))
    });
    api.route("firewall", "category", "del_item", |call| {
        Box::pin(del_item(call))
    });
    api.route("firewall", "category", "download", |call| {
        Box::pin(download(call))
    });
    api.route("firewall", "category", "upload", |call| {
        Box::pin(upload(call))
    });
}

/// `searchItemAction($add_empty)`: the categories by name, "(No Category)" first when asked.
async fn search(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let mut result = CATEGORY.search_value(state, call, ITEMS, None, Some("name"))?;
        if !crate::php::empty_text(&param(call, 0).unwrap_or_default()) {
            if let Some(Value::Array(rows)) = result.get_mut("rows") {
                rows.insert(
                    0,
                    json!({
                        "uuid": "",
                        "name": call.catalog.gettext("(No Category)"),
                        "auto": "",
                        "color": "",
                    }),
                );
            }
        }
        Ok(result)
    })
    .await
}

/// `setItemAction($uuid)`: a rename refactored into the legacy rules, then the base's set.
async fn set_item(call: Call) -> Reply {
    let uuid = param(&call, 0);
    CATEGORY
        .edit(call, move |edit| {
            let reference = format!("{ITEMS}.{}", uuid.clone().unwrap_or_default());
            let old = edit
                .model
                .get_node_by_reference(&reference)
                .and_then(|item| item.child("name"))
                .map(|name| name.value().to_string());
            let posted = edit
                .call
                .post
                .get("category")
                .filter(|_| edit.call.method == Method::POST);
            if let (Some(old), Some(posted)) = (old, posted) {
                let new = crate::php::string(&posted["name"]);
                if new != old {
                    model::refactor(edit.document(), &old, &new);
                }
            }
            edit.set_base("category", ITEMS, uuid.as_deref(), &Saving::default(), None)
        })
        .await
}

/// `delItemAction($uuid)`: refused while a legacy rule names it, then the safe delete.
async fn del_item(call: Call) -> Reply {
    let uuid = param(&call, 0).unwrap_or_default();
    CATEGORY
        .edit(call, move |edit| {
            let name = edit
                .model
                .get_node_by_reference(&format!("{ITEMS}.{uuid}"))
                .and_then(|item| item.child("name"))
                .map(|name| name.value().to_string())
                .filter(|name| !name.is_empty());
            if name.is_some_and(|name| model::is_used(edit.ctx.document, &name)) {
                return Err(Failure::User {
                    message: edit
                        .ctx
                        .catalog
                        .gettext("Cannot delete a category which is still in use.")
                        .into(),
                    title: edit.ctx.catalog.gettext("Category in use").into(),
                });
            }
            edit.del_base_safe(ITEMS, &uuid)
        })
        .await
}

/// `downloadAction()`: the stored categories but their `auto`, as CSV.
async fn download(call: Call) -> Reply {
    if call.method != Method::GET {
        return Reply::Text(hyper::StatusCode::OK, String::new());
    }
    let text = ModelController::run(call, |state, call| {
        let doc = ferrowall_model::Config::open(&state.config_path)?.document;
        crate::base::api_mutable_model_controller_base::with_context(
            state,
            &doc,
            &call.catalog,
            |ctx| {
                let model = CATEGORY.load(state, ctx)?;
                let records: Vec<Vec<(String, String)>> = model
                    .get_node_by_reference(ITEMS)
                    .into_iter()
                    .flat_map(|array| array.items())
                    .filter(|(_, item)| !item.state.is_static)
                    .map(|(_, item)| {
                        item.items()
                            .filter(|(tag, _)| *tag != "auto")
                            .map(|(tag, field)| (tag.to_string(), field.value().to_string()))
                            .collect()
                    })
                    .collect();
                Ok(json!(csv::export(&records)))
            },
        )
    })
    .await;
    match text {
        Reply::Json(_, Value::String(text)) => csv::reply(text).await,
        other => other,
    }
}

/// `uploadAction()`: the posted CSV imported by name.
async fn upload(call: Call) -> Reply {
    let payload = call
        .post
        .get("payload")
        .filter(|_| call.method == Method::POST)
        .map(crate::php::string);
    let Some(payload) = payload else {
        return Reply::Json(hyper::StatusCode::OK, json!({ "status": "failed" }));
    };
    CATEGORY
        .edit(call, move |edit| {
            edit.import_csv(ITEMS, &payload, &["name"])
        })
        .await
}
