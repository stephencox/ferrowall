//! `controllers/OPNsense/Core/Api/InitialSetupController.php`: System: Configuration:
//! Wizard. The base's `get` and `set` over the volatile `OPNsense\Core\InitialSetup` (filled
//! from the config by its `init()`); `configure` validates and saves as `set` does, then
//! writes the wizard's answers into the config (`updateConfig()`, ferrowall_model::
//! initial_setup), drops the first-boot trigger, and reloads every service, detached;
//! `abort` only drops the trigger.

use std::future::Future;
use std::pin::Pin;

use ferrowall_model::{Element, Node};
use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use crate::base::api_mutable_model_controller_base::{read_only_refusal, Edit, ModelController};
use crate::mvc::router::{Call, Endpoints, Reply};

const WIZARD: ModelController = ModelController {
    class: r"OPNsense\Core\InitialSetup",
    name: "wizard",
    save_requires_admin: false,
};

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub fn routes(api: &mut Endpoints) {
    api.route("core", "initial_setup", "get", |call| {
        Box::pin(WIZARD.get(call))
    });
    api.route("core", "initial_setup", "set", |call| {
        Box::pin(WIZARD.set(call))
    });
    api.route("core", "initial_setup", "configure", configure);
    api.route("core", "initial_setup", "abort", abort);
}

fn has_trigger(edit: &mut Edit) -> bool {
    edit.document()
        .root
        .child("trigger_initial_wizard")
        .is_some()
}

fn drop_trigger(edit: &mut Edit) {
    edit.document()
        .root
        .children
        .retain(|node| !matches!(node, Node::Element(Element { name, .. }) if name == "trigger_initial_wizard"));
}

/// `configureAction()`.
fn configure(call: Call) -> Action {
    if call.method != Method::POST {
        return Box::pin(async {
            Reply::Json(
                StatusCode::OK,
                crate::base::api_mutable_model_controller_base::failed(),
            )
        });
    }
    Box::pin(WIZARD.edit(call, |edit| {
        // `parent::setAction()`.
        if let Some(values) = edit.call.post.get("wizard") {
            edit.model.set_nodes(values)?;
        }
        let result = edit.validate(None, None);
        if result.get("result") != Some(&json!("")) {
            return Ok(Value::Object(result));
        }
        edit.save_unvalidated()?;
        // `updateConfig()`, then its own save.
        let (model, document, state, _, ctx) = edit.parts();
        let password = model
            .get_node_by_reference("password")
            .map(|field| field.value().to_string())
            .unwrap_or_default();
        let hash = (!crate::php::empty_text(&password)).then(|| {
            crate::auth::password::hash(&password, crate::auth::user::compliance(document))
        });
        let wizard = model.fields().clone();
        // Drops the first-boot trigger too, so the controller's own check finds none.
        ferrowall_model::initial_setup::update_config(
            &wizard,
            document,
            ctx,
            &state.app_dir.join("models"),
            hash.as_deref(),
        )?;
        edit.save_config()?;
        let (_, _, state, _, _) = edit.parts();
        let _ = state.configd.run_detached("service reload delay");
        Ok(json!({ "status": "done" }))
    }))
}

/// `abortAction()`: the first-boot trigger dropped, on a POST (refused for a read-only user).
fn abort(call: Call) -> Action {
    let post = call.method == Method::POST;
    if post {
        if let Some(refused) = read_only_refusal(&call) {
            return Box::pin(async move { refused });
        }
    }
    Box::pin(WIZARD.edit(call, move |edit| {
        if post && has_trigger(edit) {
            drop_trigger(edit);
            edit.save_config()?;
        }
        Ok(json!({ "result": "done" }))
    }))
}
