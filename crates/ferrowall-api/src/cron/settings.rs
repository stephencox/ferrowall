//! `controllers/OPNsense/Cron/Api/SettingsController.php`: the base's actions over
//! `OPNsense\Cron\Cron`, with `setJob` and `delJob` guarding the jobs other services register.

use std::future::Future;
use std::pin::Pin;

use ferrowall_model::sprintf;
use hyper::Method;
use serde_json::{json, Map, Value};

use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{failed, Edit, Failure, ModelController};
use crate::mvc::router::{Call, Endpoints, Reply};

pub(crate) const CRON: ModelController = ModelController {
    class: r"OPNsense\Cron\Cron",
    name: "job",
    save_requires_admin: false,
};

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub fn routes(api: &mut Endpoints) {
    api.route("cron", "settings", "get", |call| Box::pin(CRON.get(call)));
    api.route("cron", "settings", "set", |call| Box::pin(CRON.set(call)));
    api.route("cron", "settings", "get_job", get_job);
    api.route("cron", "settings", "set_job", set_job);
    api.route("cron", "settings", "add_job", |call| {
        Box::pin(CRON.add_base(call, "job", "jobs.job"))
    });
    api.route("cron", "settings", "del_job", del_job);
    api.route("cron", "settings", "toggle_job", toggle_job);
    api.route("cron", "settings", "search_jobs", |call| {
        Box::pin(CRON.search_base(call, "jobs.job", None, Some("description")))
    });
}

fn param(call: &Call, at: usize) -> Option<String> {
    call.route.params.get(at).cloned()
}

fn get_job(call: Call) -> Action {
    let uuid = param(&call, 0);
    Box::pin(CRON.get_base(call, "job", "jobs.job", uuid))
}

fn toggle_job(call: Call) -> Action {
    let (uuids, enabled) = (param(&call, 0).unwrap_or_default(), param(&call, 1));
    Box::pin(CRON.toggle_base(call, "jobs.job", uuids, enabled))
}

/// A job's field as text, empty when it has none.
fn text(edit: &Edit, reference: &str, field: &str) -> String {
    edit.model
        .get_node_by_reference(&format!("{reference}.{field}"))
        .map(|node| node.state.value.clone())
        .unwrap_or_default()
}

fn posted<'a>(job: &'a Value, field: &str) -> &'a str {
    job.get(field).and_then(Value::as_str).unwrap_or("")
}

/// `setJobAction()`: a job another service registered keeps its command and parameters;
/// then the model's messages for the changed fields, with the job's reference as `job`.
fn set_job(call: Call) -> Action {
    let uuid = param(&call, 0);
    Box::pin(CRON.edit(call, move |edit| {
        let job = match edit.call.post.get("job") {
            Some(job) if edit.call.method == Method::POST => job.clone(),
            _ => return Ok(failed()),
        };
        let Some(uuid) = uuid.filter(|uuid| !uuid.is_empty()) else {
            return Ok(failed());
        };
        let reference = format!("jobs.job.{uuid}");
        if edit.model.get_node_by_reference(&reference).is_none() {
            return Ok(failed());
        }
        let mut validations = Map::new();
        if text(edit, &reference, "origin") != "cron" {
            let catalog = &edit.call.catalog;
            if posted(&job, "command") != text(edit, &reference, "command") {
                validations.insert(
                    "job.command".into(),
                    json!(catalog.gettext(
                        "This item has been created by another service, command and parameter may not be changed."
                    )),
                );
            }
            let parameters = text(edit, &reference, "parameters");
            if posted(&job, "parameters") != parameters {
                validations.insert(
                    "job.parameters".into(),
                    json!(sprintf(
                        catalog.gettext("This item has been created by another service, command and parameter may not be changed. (was: %s)"),
                        &[&parameters],
                    )),
                );
            }
        }
        if let Some(node) = edit.model.get_node_by_reference_mut(&reference) {
            node.set_nodes(&job)?;
        }
        for message in edit.model.perform_validation(edit.ctx, false) {
            validations.insert(
                message.field.replace(&reference, "job"),
                json!(message.message),
            );
        }
        if validations.is_empty() {
            return edit.save();
        }
        Ok(json!({"result": "failed", "validations": validations}))
    }))
}

/// `delJobAction()`: an unknown job is `failed`; a job of origin `cron` goes; one another
/// service registered goes only when configd no longer knows its command.
fn del_job(call: Call) -> Action {
    let uuid = param(&call, 0).unwrap_or_default();
    if uuid.is_empty() {
        return Box::pin(CRON.del_base(call, "jobs.job", uuid));
    }
    Box::pin(CRON.edit(call, move |edit| {
        let reference = format!("jobs.job.{uuid}");
        if edit.model.get_node_by_reference(&reference).is_none() {
            return Ok(json!({"result": "failed"}));
        }
        if text(edit, &reference, "origin") != "cron" {
            let command = text(edit, &reference, "command");
            let found = edit
                .ctx
                .backend
                .configd_run(&configdp("configd lookup", &[&command]))
                .unwrap_or_default();
            if found.trim() == "OK" {
                return Err(Failure::user(
                    edit.call
                        .catalog
                        .gettext("Cannot delete this automatically registered cron job."),
                ));
            }
        }
        edit.del_base("jobs.job", &uuid)
    }))
}
