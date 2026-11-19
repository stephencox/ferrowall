//! `controllers/OPNsense/Core/Api/FirmwareController.php`: the firmware settings (the
//! `OPNsense\Core\Firmware` model and its repository options), the update status and the
//! package lists, and the package actions, each through PHP's configd action and parameters.
//! An action that changes the system is POST only and logged to the audit log as PHP logs it.

mod actions;
mod info;
mod status;

use std::path::Path;

use ferrowall_model::fields::Context;
use ferrowall_model::validation::Message;
use ferrowall_model::{Document, Model};
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::AppState;

pub(crate) const FIRMWARE: ModelController = ModelController {
    class: r"OPNsense\Core\Firmware",
    name: "firmware",
};

pub fn routes(api: &mut Endpoints) {
    api.route("core", "firmware", "get", |call| {
        Box::pin(FIRMWARE.get(call))
    });
    api.route("core", "firmware", "set", |call| Box::pin(set(call)));
    api.route("core", "firmware", "get_options", |call| {
        Box::pin(get_options(call))
    });
    api.route("core", "firmware", "status", |call| {
        Box::pin(status::status(call))
    });
    api.route("core", "firmware", "info", |call| {
        Box::pin(info::info(call))
    });
    actions::routes(api);
}

fn answer(value: Value) -> Reply {
    Reply::Json(StatusCode::OK, value)
}

/// A PHP array as `json_encode()` writes it: an empty one is `[]`.
fn object(map: Map<String, Value>) -> Value {
    if map.is_empty() {
        json!([])
    } else {
        Value::Object(map)
    }
}

/// `$this->getLogger('audit')->notice(...)`: LOG_LOCAL4, ident `audit`.
fn audit(message: &str) {
    use ferrowall_model::syslog::{log, Facility, Severity};
    log(Facility::Local4, Severity::Notice, "audit", message);
}

/// `getUserName()`: the signed-in user, or the API key's owner.
fn user_name(call: &Call) -> &str {
    call.user.as_ref().map_or("", |user| user.name.as_str())
}

/// The route's `n`th parameter, as the action's argument.
fn param(call: &Call, n: usize) -> String {
    call.route.params.get(n).cloned().unwrap_or_default()
}

/// The core's version file (`/usr/local/opnsense/version/core`), as `product` and
/// `opnsense-version` read it.
pub(crate) fn core_version(state: &AppState) -> Value {
    std::fs::read_to_string(&state.version_file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null)
}

/// `formatBytes()`: a size in bytes in the largest binary unit it reaches, one decimal.
fn format_bytes(bytes: f64) -> String {
    let units = [(5, "PiB"), (4, "TiB"), (3, "GiB"), (2, "MiB"), (1, "KiB")];
    for (power, unit) in units {
        let size = 1024f64.powi(power);
        if bytes >= size {
            // sprintf('%.1F'): half away from zero.
            let tenths = (bytes / size * 10.0).round() / 10.0;
            return format!("{tenths:.1}{unit}");
        }
    }
    format!("{}B", crate::php::whole(bytes.trunc()))
}

/// `formatBytes()` of a string: one with anything but digits is already formatted.
fn format_bytes_text(text: &str) -> String {
    if text.bytes().any(|byte| !byte.is_ascii_digit()) {
        return text.to_string();
    }
    format_bytes(text.parse().unwrap_or(0.0))
}

/// `filter_var($value, FILTER_SANITIZE_URL)`: every byte but letters, digits and
/// `$-_.+!*'(),{}|\^~[]`<>#%";/?:@&=` removed; an array gives `false`.
fn sanitize_url(value: &Value) -> Value {
    if value.is_array() || value.is_object() {
        return Value::Bool(false);
    }
    let kept: String = crate::php::string(value)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "$-_.+!*'(),{}|\\^~[]`<>#%\";/?:@&=".contains(*c))
        .collect();
    Value::String(kept)
}

/// `setAction()`: the posted settings, `plugins` dropped and each value URL-sanitized, set,
/// validated, saved; then the package cache flushed and the repositories reloaded.
async fn set(call: Call) -> Reply {
    if call.method != Method::POST {
        return answer(json!({"status": "failure"}));
    }
    FIRMWARE
        .edit(call, |edit| {
            if let Some(Value::Object(posted)) = edit.call.post.get("firmware") {
                let values: Map<String, Value> = posted
                    .iter()
                    .filter(|(key, _)| *key != "plugins")
                    .map(|(key, value)| (key.clone(), sanitize_url(value)))
                    .collect();
                edit.model.set_nodes(&Value::Object(values))?;
            }
            let result = edit.validate(None, None);
            if !crate::php::empty(result.get("result")) {
                let messages: Vec<Value> = match result.get("validations") {
                    Some(Value::Object(validations)) => validations.values().cloned().collect(),
                    _ => vec![json!(edit
                        .call
                        .catalog
                        .gettext("Unkown firmware validation error"))],
                };
                return Ok(json!({"status": "failure", "status_msg": messages}));
            }
            edit.save()?;
            let backend = edit.ctx.backend;
            let _ = backend.configd_run("firmware flush");
            let _ = backend.configd_run("firmware reload");
            Ok(json!({"status": "ok"}))
        })
        .await
}

/// `Firmware::getRepositoryOptions()`: the mirrors, flavours and release types of every
/// `repositories/*.xml` beside the model, and which of them need a subscription.
pub(crate) fn repository_options(app_dir: &Path) -> Value {
    let dir = app_dir.join("models/OPNsense/Core/repositories");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut lists: [(Map<String, Value>, Vec<Value>); 3] = Default::default();
    let groups = [
        ("families", "family", "name"),
        ("flavours", "flavour", "name"),
        ("mirrors", "mirror", "url"),
    ];
    for file in files {
        let parsed = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| Document::parse(&text).ok())
            .filter(|doc| doc.root.name == "firmware");
        let Some(doc) = parsed else {
            ferrowall_model::syslog::log(
                ferrowall_model::syslog::Facility::Local4,
                ferrowall_model::syslog::Severity::Error,
                "ferrowall",
                &format!("unable to parse firmware file {}", file.display()),
            );
            continue;
        };
        for ((group, item, key), (options, subscribed)) in groups.iter().zip(lists.iter_mut()) {
            let Some(container) = doc.root.child(group) else {
                continue;
            };
            for entry in container.children_named(item) {
                let name = entry.child(key).map(|el| el.text()).unwrap_or_default();
                let description = entry
                    .child("description")
                    .map(|el| el.text())
                    .unwrap_or_default();
                options.insert(name.clone(), json!(description));
                let has = entry.attributes.iter().any(|(attr, value)| {
                    attr == "has_subscription" && value.to_lowercase() == "true"
                });
                if has {
                    subscribed.push(json!(name));
                }
            }
        }
    }
    let [(families, families_sub), (flavours, flavours_sub), (mirrors, mirrors_sub)] = lists;
    json!({
        "families": object(families),
        "families_has_subscription": families_sub,
        "flavours": object(flavours),
        "flavours_has_subscription": flavours_sub,
        "mirrors": object(mirrors),
        "mirrors_has_subscription": mirrors_sub,
    })
}

async fn get_options(call: Call) -> Reply {
    answer(repository_options(&call.state.app_dir))
}

/// `Firmware::performValidation()`'s own checks, after the fields' own: a known release
/// type, and a subscription where the mirror needs one (or a custom mirror has one), in a
/// valid form and with the business type.
pub(crate) fn validation(state: &AppState, model: &Model, ctx: &Context) -> Vec<Message> {
    let options = repository_options(&state.app_dir);
    let value = |name: &str| {
        model
            .get_node_by_reference(name)
            .map(|field| field.value().to_string())
            .unwrap_or_default()
    };
    let (kind, mirror, subscription, flavour) = (
        value("type"),
        value("mirror"),
        value("subscription"),
        value("flavour"),
    );
    let gettext = |text: &str| ctx.catalog.gettext(text).to_string();
    let message = |field: &str, text: String| Message {
        field: field.to_string(),
        message: text,
    };
    let listed = |group: &str, key: &str| options[group].get(key).is_some();
    let subscribed = |group: &str, key: &str| {
        options[group].as_array().is_some_and(|list| {
            list.iter()
                .any(|item| crate::php::loose_eq(&crate::php::string(item), key))
        })
    };
    let mut messages = Vec::new();
    if !listed("families", &kind) {
        messages.push(message(
            "type",
            gettext("Unable to set invalid firmware release type"),
        ));
    }
    let mut validate_subscription = !listed("mirrors", &mirror);
    let mut require_subscription = false;
    if subscribed("mirrors_has_subscription", &mirror) {
        if subscription.is_empty() {
            messages.push(message(
                "subscription",
                gettext("A valid subscription is required for this firmware mirror"),
            ));
        } else {
            validate_subscription = true;
            require_subscription = true;
        }
    }
    if validate_subscription && !subscription.is_empty() {
        if !is_subscription_key(&subscription)
            && subscription != "FILL-IN-YOUR-LICENSE-HERE"
            && subscription != "local"
        {
            messages.push(message(
                "subscription",
                gettext("A valid subscription is required for this firmware mirror"),
            ));
        }
        if !flavour.contains('/') && !subscribed("families_has_subscription", &kind) {
            let first = options["families_has_subscription"]
                .get(0)
                .map(crate::php::string)
                .unwrap_or_default();
            let family = options["families"]
                .get(&first)
                .map(crate::php::string)
                .unwrap_or_default();
            messages.push(message(
                "type",
                ferrowall_model::sprintf(
                    ctx.catalog
                        .gettext("Subscription requires the following type: %s"),
                    &[&family],
                ),
            ));
        }
    } else if !require_subscription && !subscription.is_empty() {
        messages.push(message(
            "subscription",
            gettext("Subscription cannot be set for non-subscription firmware mirror"),
        ));
    }
    messages
}

/// `/^[a-z0-9]{8}(-[a-z0-9]{4}){3}-[a-z0-9]{12}$/i`.
fn is_subscription_key(key: &str) -> bool {
    let parts: Vec<&str> = key.split('-').collect();
    parts.len() == 5
        && parts.iter().zip([8, 4, 4, 4, 12]).all(|(part, length)| {
            part.len() == length && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_format_as_php_formats_them() {
        assert_eq!(format_bytes(0.0), "0B");
        assert_eq!(format_bytes(1023.0), "1023B");
        assert_eq!(format_bytes(1024.0), "1.0KiB");
        assert_eq!(format_bytes(1_310_720.0), "1.3MiB");
        assert_eq!(format_bytes_text("12 MiB"), "12 MiB");
    }

    #[test]
    fn a_url_keeps_only_what_filter_sanitize_url_keeps() {
        assert_eq!(
            sanitize_url(&json!("https://a.example/x y<z>é\"")),
            json!("https://a.example/xy<z>\"")
        );
        assert_eq!(sanitize_url(&json!(["x"])), json!(false));
    }

    #[test]
    fn a_subscription_key_has_phps_form() {
        assert!(is_subscription_key("abcd1234-ab12-CD34-ef56-0123456789ab"));
        assert!(!is_subscription_key("abcd1234-ab12-CD34-ef56-0123456789a"));
        assert!(!is_subscription_key("ab\"c"));
    }
}
