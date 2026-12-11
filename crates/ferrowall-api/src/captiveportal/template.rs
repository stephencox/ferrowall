//! `CaptivePortal/Api/TemplateController.php`: the templates searched by name and file id,
//! deleted (26.7.11: refused while a zone uses one), downloaded (configd's `fetch_template` as a
//! zip, the default one without a file id), and saved: by name (an upsert) or by uuid, the
//! posted zip (base64, read in the browser) stripped by configd's `strip_template` of the
//! default files (from a 0600 file under the GUI's temporary directory, the only place the
//! script reads), then the model validated and saved. A refusal answers the name and
//! configd's error (26.7.11's script: "Not a zip file" for content that isn't one), `null`
//! when the script gave no answer.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;

use hyper::{Method, StatusCode};
use serde_json::{json, Value};

use super::{param, TEMPLATES};
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{failed, read_only_refusal, Edit, Outcome};
use crate::mvc::router::{required, Call, Endpoints, Reply};

const PATH: &str = "templates.template";

pub(super) fn routes(api: &mut Endpoints) {
    // The base's getAction() and setAction(), inherited.
    api.route("captiveportal", "template", "get", |call| {
        Box::pin(TEMPLATES.get(call))
    });
    api.route("captiveportal", "template", "set", |call| {
        Box::pin(TEMPLATES.set(call))
    });
    api.route("captiveportal", "template", "search_templates", |call| {
        Box::pin(TEMPLATES.search_base(call, PATH, Some(&["name", "fileid"]), Some("name")))
    });
    api.route("captiveportal", "template", "del_template", |call| {
        let Some(uuid) = required(&call) else {
            return Box::pin(async { Reply::not_found() });
        };
        // 26.7.11's `$internalModelUseSafeDelete`: a template a zone uses is refused.
        Box::pin(async move {
            if call.method != Method::POST {
                return Reply::Json(StatusCode::OK, failed());
            }
            TEMPLATES
                .edit(call, move |edit| edit.del_base_safe(PATH, &uuid))
                .await
        })
    });
    api.route("captiveportal", "template", "get_template", |call| {
        Box::pin(get_template(call))
    });
    api.route("captiveportal", "template", "save_template", |call| {
        Box::pin(save_template(call))
    });
}

/// `getTemplateAction($fileid)`: configd's template (its file id letters and digits only,
/// `default` without one) as a zip download; nothing when configd's answer isn't JSON.
async fn get_template(call: Call) -> Reply {
    let fileid = param(&call, 0).map_or_else(
        || "default".to_string(),
        |id| id.chars().filter(char::is_ascii_alphanumeric).collect(),
    );
    let answer = call
        .state
        .configd
        .run_async(&configdp("captiveportal fetch_template", &[&fileid]))
        .await
        .unwrap_or_default();
    let Ok(result) = serde_json::from_str::<Value>(&answer) else {
        return Reply::Text(StatusCode::OK, String::new());
    };
    if result.is_null() {
        return Reply::Text(StatusCode::OK, String::new());
    }
    let payload =
        crate::php::base64_decode(&crate::php::string(&result["payload"])).unwrap_or_default();
    let (sender, chunks) = tokio::sync::mpsc::channel(1);
    let _ = sender.send(bytes::Bytes::from(payload)).await;
    Reply::Stream(crate::mvc::stream::Streamed {
        headers: vec![
            ("content-type", "application/octet-stream".into()),
            (
                "content-disposition",
                format!("attachment; filename=template_{fileid}.zip"),
            ),
        ],
        chunks,
    })
}

/// A posted value through Phalcon's `striptags` filter.
fn posted(call: &Call, name: &str) -> String {
    crate::php::strip_tags(&crate::php::string(
        call.post.get(name).unwrap_or(&Value::Null),
    ))
}

/// `saveTemplateAction()`: on a POST with a name (otherwise nothing).
async fn save_template(call: Call) -> Reply {
    if call.method != Method::POST || call.post.get("name").is_none() {
        return Reply::Text(StatusCode::OK, String::new());
    }
    if let Some(refused) = read_only_refusal(&call) {
        return refused;
    }
    TEMPLATES.edit(call, save).await
}

fn save(edit: &mut Edit) -> Outcome {
    let content = posted(edit.call, "content");
    let name = posted(edit.call, "name");
    let reference = if edit.call.post.get("uuid").is_some() {
        let uuid = posted(edit.call, "uuid");
        let reference = format!("{PATH}.{uuid}");
        if edit.model.get_node_by_reference(&reference).is_none() {
            return Ok(json!({"error": "node not found"}));
        }
        reference
    } else {
        ferrowall_model::captiveportal::template_by_name(&mut edit.model, &name)?
    };
    let stored = edit
        .model
        .get_node_by_reference(&format!("{reference}.content"))
        .map(|field| field.value().to_string())
        .unwrap_or_default();
    if content.len() > 20 || stored.is_empty() {
        let uuid = reference.rsplit('.').next().unwrap_or_default();
        let path = edit
            .state()
            .system
            .php_tmp_dir()
            .join(format!("cp_{uuid}.tmp"));
        let written = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)
            .and_then(|mut file| file.write_all(content.as_bytes()));
        if let Err(err) = written {
            return Err(ferrowall_model::Error::Io(err).into());
        }
        let answer = {
            use ferrowall_model::Backend;
            edit.state()
                .configd
                .configd_run(&configdp(
                    "captiveportal strip_template",
                    &[&path.to_string_lossy()],
                ))
                .unwrap_or_default()
        };
        let _ = std::fs::remove_file(&path);
        match serde_json::from_str::<Value>(&answer) {
            Ok(Value::Object(result)) if !result.contains_key("error") => {
                let payload = crate::php::string(result.get("payload").unwrap_or(&Value::Null));
                if let Some(field) = edit
                    .model
                    .get_node_by_reference_mut(&format!("{reference}.content"))
                {
                    field.set_value(&payload);
                }
            }
            Ok(Value::Object(result)) => {
                return Ok(json!({"name": name, "error": result.get("error")}));
            }
            _ => return Ok(json!({"name": name, "error": Value::Null})),
        }
    }
    if let Some(field) = edit
        .model
        .get_node_by_reference_mut(&format!("{reference}.name"))
    {
        field.set_value(&name);
    }
    let saved_name = edit
        .model
        .get_node_by_reference(&format!("{reference}.name"))
        .map(|field| field.value().to_string())
        .unwrap_or_default();
    let messages: Vec<String> = edit
        .model
        .perform_validation(edit.ctx, false)
        .into_iter()
        .map(|message| message.message)
        .collect();
    if !messages.is_empty() {
        return Ok(json!({"name": saved_name, "error": messages.join("\n")}));
    }
    edit.save()?;
    Ok(json!({"name": saved_name}))
}
