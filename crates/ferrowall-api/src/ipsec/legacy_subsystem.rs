//! `controllers/OPNsense/IPsec/Api/LegacySubsystemController.php`: whether IPsec is enabled
//! and has unapplied legacy changes (`/var/lib/php/tmp/ipsec.dirty`), and their apply (`ipsec reload`,
//! which clears the marker when it answers `OK`).

use ferrowall_model::{Backend, Config};
use hyper::Method;
use serde_json::json;

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::Endpoints;
use crate::www::legacy_util::{clear_subsystem_dirty, is_subsystem_dirty};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("ipsec", "legacy_subsystem", "status", |call| {
        Box::pin(ModelController::run(call, |state, _| {
            let doc = Config::open(&state.config_path)?.document;
            let enabled = doc
                .root
                .child("ipsec")
                .is_some_and(|ipsec| ipsec.child("enable").is_some());
            Ok(json!({
                "enabled": enabled,
                "isDirty": is_subsystem_dirty(state.system.php_tmp_dir(), "ipsec"),
            }))
        }))
    });
    api.route("ipsec", "legacy_subsystem", "apply_config", |call| {
        Box::pin(ModelController::run(call, |state, call| {
            let mut result = json!({ "status": "failed" });
            if call.method == Method::POST {
                let answer = state
                    .configd
                    .configd_run("ipsec reload")
                    .unwrap_or_default();
                if answer.trim() == "OK" {
                    result["message"] = json!(call
                        .catalog
                        .gettext("The changes have been applied successfully."));
                    result["status"] = json!("ok");
                    clear_subsystem_dirty(state.system.php_tmp_dir(), "ipsec");
                }
            }
            Ok(result)
        }))
    });
}
