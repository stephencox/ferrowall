//! `OPNsense\Radvd\Api`: SettingsController (entries) and ServiceController
//! (`reconfigure` runs `radvd configure`; status uses the base class).

use serde_json::{json, Value};

use super::ctl::{self, grid, GridDef};
use super::service::run;
use super::service_action;
use crate::areas::Request;
use crate::App;

pub const MODEL: &str = "OPNsense/Radvd/Radvd.xml";

const GRIDS: &[GridDef] = &[grid("entry", "entries", "entries")];

pub async fn answer(app: &App, request: &Request<'_>, action: &str) -> Option<Value> {
    match request.controller {
        "settings" => ctl::standard(app, request, action, MODEL, None, GRIDS).await,
        "service" if action == "reconfigure" => Some(if request.is_get {
            json!({"status": "failed"})
        } else {
            run(app, "radvd configure").await;
            json!({"status": "ok"})
        }),
        "service" => service_action(app, request, action).await,
        _ => None,
    }
}
