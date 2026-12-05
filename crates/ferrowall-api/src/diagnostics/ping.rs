//! `controllers/OPNsense/Diagnostics/Api/PingController.php`: Ping, jobs in `/tmp/ping`
//! run by `interface ping`.

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::Endpoints;

use super::jobs::Jobs;

const MODEL: ModelController = ModelController {
    class: r"OPNsense\Diagnostics\Ping",
    name: "ping",
    save_requires_admin: false,
};

const JOBS: Jobs = Jobs {
    dir: "/tmp/ping",
    configd: "interface ping",
};

pub fn routes(api: &mut Endpoints) {
    api.route("diagnostics", "ping", "get", |call| {
        Box::pin(MODEL.get(call))
    });
    api.route("diagnostics", "ping", "set", |call| {
        Box::pin(MODEL.edit(call, |edit| JOBS.set(edit)))
    });
    api.route("diagnostics", "ping", "start", |call| {
        Box::pin(JOBS.command(call, "start"))
    });
    api.route("diagnostics", "ping", "stop", |call| {
        Box::pin(JOBS.command(call, "stop"))
    });
    api.route("diagnostics", "ping", "remove", |call| {
        Box::pin(JOBS.command(call, "remove"))
    });
    api.route("diagnostics", "ping", "search_jobs", |call| {
        Box::pin(JOBS.search_jobs(call))
    });
}
