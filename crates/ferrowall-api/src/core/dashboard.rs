//! `controllers/OPNsense/Core/Api/DashboardController.php` (26.7.10): the widgets the user
//! may place (the installed `www/js/widgets/Metadata/*.xml`, kept when the module file is
//! there and every endpoint is open to the user), the user's own layout (the User model's
//! `dashboard` JsonField) or the default one, saving and resetting it (even for a read-only
//! user), the box's picture, and the product information feed.

use hyper::Method;
use serde_json::{json, Map, Value};

use crate::base::api_mutable_model_controller_base::{Failure, ModelController, Outcome};
use crate::mvc::router::{Call, Endpoints};
use crate::{php, AppState};
use ferrowall_model::Backend;
use ferrowall_model::{Document, Element};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("core", "dashboard", "get_dashboard", |call| {
        Box::pin(ModelController::run(call, get_dashboard))
    });
    api.route("core", "dashboard", "get_defaults", |call| {
        Box::pin(ModelController::run(call, get_defaults))
    });
    api.route("core", "dashboard", "save_widgets", |call| {
        Box::pin(save_widgets(call))
    });
    api.route("core", "dashboard", "restore_defaults", |call| {
        Box::pin(restore_defaults(call))
    });
    api.route("core", "dashboard", "product_info_feed", |call| {
        Box::pin(ModelController::run(call, product_info_feed))
    });
    api.route("core", "dashboard", "picture", |call| {
        Box::pin(ModelController::run(call, picture))
    });
}

/// `JsonField::$maxsize`.
const MAX_SIZE: usize = 1024 * 1024;

/// `getUserName()`: the signed-in user, or the API key's owner.
fn user_name(call: &Call) -> &str {
    call.user.as_ref().map_or("", |user| user.name.as_str())
}

/// `getDefaultDashboard()`, the services widget's width a string as PHP has it.
fn default_dashboard() -> Value {
    json!({
        "options": [],
        "widgets": [
            {"id": "systeminformation", "x": 0, "y": 0, "w": 2},
            {"id": "memory", "x": 2, "y": 0},
            {"id": "disk", "x": 3, "y": 0},
            {"id": "interfacestatistics", "x": 4, "y": 0, "w": 4},
            {"id": "firewall", "x": 8, "y": 0, "w": 4},
            {"id": "gateways", "x": 2, "y": 1, "w": 2},
            {"id": "interfaces", "x": 4, "y": 1, "w": 4},
            {"id": "services", "x": 4, "y": 2, "w": "4"},
            {"id": "traffic", "x": 8, "y": 1, "w": 4},
            {"id": "cpu", "x": 0, "y": 1, "w": 2},
            {"id": "announcements", "x": 2, "y": 2, "w": 2},
        ]
    })
}

/// `getMetadata()`'s widgets in order: every `Metadata/*.xml` (glob's sorted names) whose
/// root is `metadata`, each child a widget.
fn metadata(state: &AppState) -> Vec<Element> {
    let mut files: Vec<_> = std::fs::read_dir(state.widgets_dir.join("Metadata"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
        .collect();
    files.sort();
    files
        .iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .filter_map(|text| Document::parse(&text).ok())
        .filter(|doc| doc.root.name == "metadata")
        .flat_map(|doc| doc.root.elements().cloned().collect::<Vec<_>>())
        .collect()
}

/// `(string)` of a widget's first child named `name`.
fn text(node: &Element, name: &str) -> String {
    node.child(name).map(Element::text).unwrap_or_default()
}

/// `getAvailableModules()`.
fn available_modules(state: &AppState, call: &Call, doc: &Document) -> Vec<Value> {
    let acl = state.acl();
    let user = user_name(call);
    let open = |url: &str| {
        acl.is_page_accessible(doc, user, call.remote, url, call.should_change_password)
    };
    let mut modules = Vec::new();
    for widget in metadata(state) {
        let filename = text(&widget, "filename");
        let mut link = text(&widget, "link");
        let multiple = widget.child("multiple").is_some();
        let endpoints: Vec<String> = widget
            .child("endpoints")
            .map(|endpoints| {
                endpoints
                    .elements()
                    .filter(|node| node.name == "endpoint")
                    .map(Element::text)
                    .collect()
            })
            .unwrap_or_default();
        if !link.is_empty() && !open(&link) {
            link = String::new();
        }
        if !endpoints.iter().all(|endpoint| open(endpoint)) {
            continue;
        }
        if !state.widgets_dir.join(&filename).is_file() {
            continue;
        }
        let translations: Map<String, Value> = widget
            .child("translations")
            .map(|translations| {
                translations
                    .elements()
                    .map(|node| (node.name.clone(), json!(call.catalog.gettext(&node.text()))))
                    .collect()
            })
            .unwrap_or_default();
        modules.push(json!({
            "id": widget.name,
            "module": filename,
            "link": link,
            "multiple": multiple,
            "translations": php::array(translations),
        }));
    }
    modules
}

/// `filterDashboardWidgets()`: the widgets whose `type ?? id` is a module's id; a layout
/// without a widget list is PHP's TypeError.
fn filter_widgets(mut dashboard: Value, modules: &[Value]) -> Outcome {
    let ids: Vec<&str> = modules
        .iter()
        .filter_map(|module| module["id"].as_str())
        .collect();
    let Some(object) = dashboard.as_object_mut() else {
        return Err(unexpected());
    };
    let widgets: Vec<Value> = match object.get("widgets") {
        Some(Value::Array(list)) => list.clone(),
        Some(Value::Object(map)) => map.values().cloned().collect(),
        _ => return Err(unexpected()),
    };
    let kept: Vec<Value> = widgets
        .into_iter()
        .filter(|widget| {
            let Some(widget) = widget.as_object() else {
                return false;
            };
            let type_id = widget
                .get("type")
                .filter(|value| !value.is_null())
                .or_else(|| widget.get("id"));
            type_id
                .and_then(Value::as_str)
                .is_some_and(|type_id| ids.contains(&type_id))
        })
        .collect();
    object.insert("widgets".into(), Value::Array(kept));
    Ok(dashboard)
}

/// A PHP error: logged, answered as the generic 500.
fn unexpected() -> Failure {
    Failure::Other(ferrowall_model::Error::Model(
        "the dashboard isn't a layout".into(),
    ))
}

/// The user's entry in `system`.
fn user_node<'a>(doc: &'a Document, name: &str) -> Option<&'a Element> {
    doc.root
        .child("system")?
        .elements()
        .find(|node| node.name == "user" && text(node, "name") == name)
}

/// `$node->dashboard->deserialize()`: the layout decoded, nothing when empty or not JSON; a
/// JSON scalar is PHP's TypeError (the method returns an array).
fn saved_dashboard(doc: &Document, name: &str) -> Result<Option<Value>, Failure> {
    let Some(node) = user_node(doc, name) else {
        return Ok(None);
    };
    let stored = text(node, "dashboard");
    if stored.is_empty() {
        return Ok(None);
    }
    let decoded = php::base64_decode(&stored).unwrap_or_default();
    match serde_json::from_slice::<Value>(&decoded) {
        Ok(Value::Null) | Err(_) => Ok(None),
        Ok(value @ (Value::Object(_) | Value::Array(_))) => Ok(Some(php::assoc(value))),
        Ok(_) => Err(unexpected()),
    }
}

/// `getDashboardAction()`.
fn get_dashboard(state: &AppState, call: &Call) -> Outcome {
    let doc = ferrowall_model::Config::open(&state.config_path)?.document;
    let dashboard = saved_dashboard(&doc, user_name(call))?
        .filter(|value| !php::empty(Some(value)))
        .unwrap_or_else(default_dashboard);
    let modules = available_modules(state, call, &doc);
    let dashboard = filter_widgets(dashboard, &modules)?;
    Ok(json!({"modules": modules, "dashboard": dashboard}))
}

/// `getDefaultsAction()`.
fn get_defaults(state: &AppState, call: &Call) -> Outcome {
    let doc = ferrowall_model::Config::open(&state.config_path)?.document;
    let modules = available_modules(state, call, &doc);
    let dashboard = filter_widgets(default_dashboard(), &modules)?;
    Ok(json!({"modules": modules, "dashboard": dashboard}))
}

/// The user's uuid in the User model.
fn user_uuid(edit: &crate::base::api_mutable_model_controller_base::Edit) -> Option<String> {
    let name = user_name(edit.call).to_string();
    edit.model.get_node_by_reference("user").and_then(|array| {
        array
            .items()
            .find(|(_, item)| item.child("name").is_some_and(|node| node.value() == name))
            .map(|(uuid, _)| uuid.to_string())
    })
}

/// `saveWidgetsAction()`: on a POST with `widgets`, the whole POST kept as the user's layout
/// (`json_encode()`, base64), past `JsonField::$maxsize` a UserException; saved without the
/// read-only check, on purpose.
async fn save_widgets(call: Call) -> crate::mvc::router::Reply {
    let failed =
        || crate::mvc::router::Reply::Json(hyper::StatusCode::OK, json!({"result": "failed"}));
    let has_widgets = call
        .post
        .get("widgets")
        .is_some_and(|widgets| !widgets.is_null());
    if call.method != Method::POST || !has_widgets {
        return failed();
    }
    let encoded = ferrowall_model::json::encode(&php::assoc(call.post.clone()), false);
    crate::auth::user::USER
        .edit(call, move |edit| {
            let Some(uuid) = user_uuid(edit) else {
                return Ok(json!({"result": "failed"}));
            };
            if encoded.len() > MAX_SIZE {
                return Err(Failure::user(
                    edit.ctx.catalog.gettext("Dashboard size limit reached"),
                ));
            }
            let value =
                base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &encoded);
            if let Some(field) = edit
                .model
                .get_node_by_reference_mut(&format!("user.{uuid}.dashboard"))
            {
                field.set_value(&value);
            }
            Ok(if edit.save_ignoring_read_only()? {
                json!({"result": "saved"})
            } else {
                json!({"result": "failed"})
            })
        })
        .await
}

/// `restoreDefaultsAction()`: on a POST, the user's layout emptied, saved without the
/// read-only check.
async fn restore_defaults(call: Call) -> crate::mvc::router::Reply {
    if call.method != Method::POST {
        return crate::mvc::router::Reply::Json(hyper::StatusCode::OK, json!({"result": "failed"}));
    }
    crate::auth::user::USER
        .edit(call, move |edit| {
            let Some(uuid) = user_uuid(edit) else {
                return Ok(json!({"result": "failed"}));
            };
            if let Some(field) = edit
                .model
                .get_node_by_reference_mut(&format!("user.{uuid}.dashboard"))
            {
                field.set_value("");
            }
            Ok(if edit.save_ignoring_read_only()? {
                json!({"result": "saved"})
            } else {
                json!({"result": "failed"})
            })
        })
        .await
}

/// `productInfoFeedAction()`: configd's `firmware feed` (opnsense.org's RSS) read as
/// SimpleXML does: each `item` of the first `channel`, five fields as text.
fn product_info_feed(state: &AppState, _call: &Call) -> Outcome {
    let output = state
        .configd
        .configd_run("firmware feed")
        .unwrap_or_default();
    Ok(json!({"items": feed_items(&output)}))
}

/// The feed's items, nothing when it isn't XML or has no channel.
fn feed_items(output: &str) -> Vec<Value> {
    let Ok(payload) = Document::parse(output) else {
        return Vec::new();
    };
    let Some(channel) = payload.root.child("channel") else {
        return Vec::new();
    };
    channel
        .elements()
        .filter(|node| node.name == "item")
        .map(|node| {
            json!({
                "title": text(node, "title"),
                "description": text(node, "description"),
                "link": text(node, "link"),
                "pubDate": text(node, "pubDate"),
                "guid": text(node, "guid"),
            })
        })
        .collect()
}

/// `pictureAction()`: the box's picture (`system/picture`, base64) with its MIME type when
/// its strictly decoded bytes are a GIF, JPEG or PNG to `getimagesizefromstring()`.
fn picture(state: &AppState, _call: &Call) -> Outcome {
    let failed = json!({"result": "failed"});
    let doc = ferrowall_model::Config::open(&state.config_path)?.document;
    let Some(system) = doc.root.child("system") else {
        return Ok(failed);
    };
    let picture = text(system, "picture");
    if php::empty_text(&picture) || php::empty_text(&text(system, "picture_filename")) {
        return Ok(failed);
    }
    let mime = ferrowall_model::base64_decode_strict(&picture)
        .and_then(|data| php::image_type(&data))
        .map(php::ImageType::mime);
    Ok(match mime {
        Some(mime) => json!({"result": "ok", "mime": mime, "picture": picture}),
        None => failed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_feed_skips_what_isnt_an_item() {
        let rss = "<?xml version=\"1.0\"?><rss><channel><title>t</title>\
                   <item><title>A</title><guid>1</guid></item></channel></rss>";
        assert_eq!(
            feed_items(rss),
            vec![json!({"title": "A", "description": "", "link": "", "pubDate": "", "guid": "1"})]
        );
        assert!(feed_items("<rss/>").is_empty());
        assert!(feed_items("not xml").is_empty());
    }
}
