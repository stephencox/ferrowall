//! `Monit/Api/SettingsController.php`: the model's get and set, `get_general` (the general
//! section's nodes with `"result": "ok"`, for any method), and the base's actions over
//! `alert`, `service` and `test` (each posted under its own name). Deletes don't check use:
//! a service keeps naming a deleted test. Every save refuses a user without page-all after
//! its validation (`$internalSaveRequiresAdmin`).

use serde_json::json;

use super::{param, MONIT};
use crate::base::api_mutable_model_controller_base::{with_context, ModelController};
use crate::mvc::router::{required, Endpoints, Reply};

/// The base's actions over one array: its path (= its post field), the fields its search
/// shows and its default sort; `toggle` for the arrays with an `enabled`.
macro_rules! array_routes {
    ($api:expr, $path:literal, $fields:expr, $sort:literal, toggle: $toggle:literal) => {
        $api.route("monit", "settings", concat!("search_", $path), |call| {
            Box::pin(MONIT.search_base(call, $path, Some($fields), Some($sort)))
        });
        $api.route("monit", "settings", concat!("get_", $path), |call| {
            let uuid = param(&call, 0);
            Box::pin(MONIT.get_base(call, $path, $path, uuid))
        });
        $api.route("monit", "settings", concat!("add_", $path), |call| {
            Box::pin(MONIT.add_base(call, $path, $path))
        });
        $api.route("monit", "settings", concat!("del_", $path), |call| {
            let Some(uuid) = required(&call) else {
                return Box::pin(async { Reply::not_found() });
            };
            Box::pin(MONIT.del_base(call, $path, uuid))
        });
        $api.route("monit", "settings", concat!("set_", $path), |call| {
            let Some(uuid) = required(&call) else {
                return Box::pin(async { Reply::not_found() });
            };
            Box::pin(MONIT.set_base(call, $path, $path, Some(uuid)))
        });
        if $toggle {
            $api.route("monit", "settings", concat!("toggle_", $path), |call| {
                let Some(uuid) = required(&call) else {
                    return Box::pin(async { Reply::not_found() });
                };
                let enabled = param(&call, 1);
                Box::pin(MONIT.toggle_base(call, $path, uuid, enabled))
            });
        }
    };
}

pub(super) fn routes(api: &mut Endpoints) {
    api.route("monit", "settings", "get", |call| Box::pin(MONIT.get(call)));
    api.route("monit", "settings", "set", |call| Box::pin(MONIT.set(call)));
    api.route("monit", "settings", "get_general", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            let doc = ferrowall_model::Config::open(&state.config_path)?.document;
            with_context(state, &doc, &call.catalog, |ctx| {
                let model = MONIT.load(state, ctx)?;
                let general = model
                    .get_node_by_reference("general")
                    .map(|general| general.get_nodes(ctx))
                    .unwrap_or_default();
                Ok(json!({"monit": general, "result": "ok"}))
            })
        }))
    });
    array_routes!(
        api,
        "alert",
        &["enabled", "recipient", "noton", "events", "description"],
        "description",
        toggle: true
    );
    array_routes!(
        api,
        "service",
        &["enabled", "name", "type", "description"],
        "name",
        toggle: true
    );
    array_routes!(api, "test", &["name", "condition", "action"], "name", toggle: false);
}
