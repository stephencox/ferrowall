//! What `Diagnostics/Api/PingController.php` and `PacketCaptureController.php` share: a job
//! is set up by `set` (its settings validated, then left as `<uuid>.json` in the job
//! directory for configd), then started, stopped and removed by configd, and listed by it.

use std::future::Future;
use std::pin::Pin;

use hyper::Method;
use serde_json::{json, Value};

use super::interface::decoded;
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{Edit, Outcome};
use crate::base::search_recordset_base::search_recordset_base;
use crate::mvc::response::php_json_encode;
use crate::mvc::router::{Call, Reply};
use crate::php;

pub type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

/// One kind of job: its directory under the temp directory and its configd actions.
pub struct Jobs {
    /// `/tmp/ping`, `/tmp/captures`.
    pub dir: &'static str,
    /// `interface ping`, `interface capture`.
    pub configd: &'static str,
}

pub fn param(call: &Call, at: usize) -> String {
    call.route.params.get(at).cloned().unwrap_or_default()
}

/// The settings as the job file holds them: each value that is a list of options (an
/// `OptionField`'s) as the selected keys joined with commas.
fn job_settings(nodes: &Value) -> Value {
    let Value::Object(nodes) = nodes else {
        return nodes.clone();
    };
    let joined = nodes
        .iter()
        .map(|(key, value)| {
            let value = match value {
                Value::Object(options) => json!(options
                    .iter()
                    .filter(|(_, option)| !php::empty(option.get("selected")))
                    .map(|(option, _)| option.as_str())
                    .collect::<Vec<_>>()
                    .join(",")),
                Value::Array(options) => json!(options
                    .iter()
                    .enumerate()
                    .filter(|(_, option)| !php::empty(option.get("selected")))
                    .map(|(at, _)| at.to_string())
                    .collect::<Vec<_>>()
                    .join(",")),
                other => other.clone(),
            };
            (key.clone(), value)
        })
        .collect();
    Value::Object(joined)
}

impl Jobs {
    /// `setAction()`: once valid, a new job's settings in `<dir>/<uuid>.json`.
    pub fn set(&self, edit: &mut Edit) -> Outcome {
        let mut result = edit.set_action()?;
        if result["result"] == "failed" {
            return Ok(result);
        }
        let uuid = ferrowall_model::generate_uuid();
        result["result"] = json!("ok");
        result["uuid"] = json!(uuid);
        let nodes = edit
            .model
            .get_node_by_reference("settings")
            .map(|settings| settings.get_nodes(edit.ctx))
            .unwrap_or_else(|| json!({}));
        let (_, _, state, _, _) = edit.parts();
        let dir = state
            .system
            .tmp_dir()
            .join(self.dir.trim_start_matches("/tmp/"));
        // `@mkdir()` and `file_put_contents()`: PHP carries on whatever they make of it.
        let _ = std::fs::create_dir(&dir);
        let _ = std::fs::write(
            dir.join(format!("{uuid}.json")),
            php_json_encode(&job_settings(&nodes), false),
        );
        Ok(result)
    }

    /// `startAction`, `stopAction`, `removeAction($jobid)`: on a POST, configd's answer when
    /// it has one.
    pub async fn command(&self, call: Call, command: &str) -> Reply {
        if call.method != Method::POST {
            return Reply::from_php(Some(json!({ "status": "failed" })));
        }
        let action = configdp(&format!("{} {command}", self.configd), &[&param(&call, 0)]);
        Reply::from_php(Some(payload(decoded(&call, &action).await)))
    }

    /// `searchJobsAction()`: configd's jobs, searched as any record set.
    pub async fn search_jobs(&self, call: Call) -> Reply {
        let data = decoded(&call, &format!("{} list", self.configd)).await;
        let records = if php::empty(Some(&data)) || php::empty(data.get("jobs")) {
            json!([])
        } else {
            data["jobs"].clone()
        };
        Reply::Json(
            hyper::StatusCode::OK,
            search_recordset_base(&call.post, &records, None, None, None),
        )
    }
}

/// configd's decoded answer, or `{"status": "failed"}` for an empty one (`!empty()`).
pub fn payload(answer: Value) -> Value {
    if php::empty(Some(&answer)) {
        json!({ "status": "failed" })
    } else {
        answer
    }
}
