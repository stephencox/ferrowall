//! `Core/Api/SystemController::statusAction` and `dismissStatusAction`: the
//! system status shown by the header's status dot on every stock page
//! (opnsense_status.js), filled by configd's `system status`.

use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};

use super::super::Request;
use crate::App;

/// `SystemStatusCode::toValueNameArray()`.
fn code_name(code: i64) -> &'static str {
    match code {
        -1 => "ERROR",
        0 => "WARNING",
        1 => "NOTICE",
        _ => "OK",
    }
}

fn escapeshellarg(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// The status text configd answers, as `json_decode(trim(...), true)` objects.
async fn statuses(app: &App, event: &str) -> Option<Map<String, Value>> {
    let reply = crate::configd::run(&app.inner.configd_socket, event).await.ok()?;
    match serde_json::from_str(reply.trim()).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

fn may_open(app: &App, location: &str) -> bool {
    match crate::session_user() {
        Some(user) => crate::user_may_access(app, &user, location, crate::client_addr()),
        None => true,
    }
}

/// `sprintf(gettext('%s minute ago'))` and friends: the largest unit that fits.
pub(super) fn age_text(age: i64) -> Option<String> {
    if age < 0 {
        return None;
    }
    let (count, unit) = if age < 60 {
        (age, "second")
    } else if age < 60 * 60 {
        (age / 60, "minute")
    } else if age < 60 * 60 * 24 {
        (age / (60 * 60), "hour")
    } else if age < 60 * 60 * 24 * 7 {
        (age / (60 * 60 * 24), "day")
    } else if age < 60 * 60 * 24 * 30 {
        (age / (60 * 60 * 24 * 7), "week")
    } else if age < 60 * 60 * 24 * 365 {
        (age / (60 * 60 * 24 * 30), "month")
    } else {
        (age / (60 * 60 * 24 * 365), "year")
    };
    Some(if count == 1 { format!("{count} {unit} ago") } else { format!("{count} {unit}s ago") })
}

fn int(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        Some(Value::Bool(true)) => 1,
        _ => 0,
    }
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(text)) => !text.is_empty() && text != "0",
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
        Some(Value::Bool(true)) => true,
    }
}

/// `statusAction`, from `configd system status <path>` and the current time.
pub(super) fn build_status(raw: Option<Map<String, Value>>, now: i64, may_open: &dyn Fn(&str) -> bool) -> Value {
    let mut response = json!({
        "metadata": {
            "system": {"status": "OK", "message": "No pending messages", "title": "System"},
            "translations": {"dialogTitle": "System Status", "dialogCloseButton": "Close"},
            "subsystems": [],
        }
    });
    let Some(raw) = raw.filter(|map| !map.is_empty()) else {
        return response;
    };
    let mut kept: Vec<(String, Map<String, Value>)> = Vec::new();
    for (name, status) in raw {
        let Value::Object(mut status) = status else { continue };
        status.shift_remove("scope");
        let code = int(status.get("statusCode"));
        status.insert("status".into(), json!(code_name(code)));
        let location = status.get("location").and_then(Value::as_str).unwrap_or("").to_string();
        if !location.is_empty() && !may_open(&location) {
            continue;
        }
        kept.push((name, status));
    }
    // The dot shows the worst non-banner status; none is OK.
    let worst = kept
        .iter()
        .filter(|(_, status)| !truthy(status.get("isBanner")))
        .map(|(_, status)| int(status.get("statusCode")))
        .min()
        .unwrap_or(2);
    response["metadata"]["system"]["status"] = json!(code_name(worst));
    // uasort: status code, then priority; stable for ties.
    kept.sort_by_key(|(_, status)| (int(status.get("statusCode")), int(status.get("priority"))));
    let mut subsystems = Map::new();
    for (name, mut status) in kept {
        if truthy(status.get("timestamp")) {
            if let Some(age) = age_text(now - int(status.get("timestamp"))) {
                status.insert("age".into(), json!(age));
            }
        }
        subsystems.insert(name, Value::Object(status));
    }
    // PHP's empty array is `[]`.
    response["subsystems"] = if subsystems.is_empty() { json!([]) } else { Value::Object(subsystems) };
    response
}

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if (request.module, request.controller) != ("core", "system") {
        return None;
    }
    match request.action {
        "status" => {
            let path = request.query("path").map(|value| crate::percent_decode(&value)).unwrap_or_default();
            let raw = statuses(app, &format!("system status {}", escapeshellarg(&path))).await;
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
            Some(Json(build_status(raw, now, &|location| may_open(app, location))).into_response())
        }
        "dismissstatus" | "dismiss_status" => {
            let subject = request.body.and_then(|body| body.get("subject")).and_then(Value::as_str).unwrap_or("");
            if request.is_get || subject.is_empty() {
                return Some(Json(json!({"status": "failed"})).into_response());
            }
            let system = statuses(app, "system status").await.unwrap_or_default();
            let location = system.get(subject).and_then(|item| item.get("location")).and_then(Value::as_str).unwrap_or("");
            let readonly = crate::session_user().is_some_and(|user| {
                crate::load_config(app).is_ok_and(|document| crate::acl::has_privilege(&document, &user, "user-config-readonly"))
            });
            if !location.is_empty() && (may_open(app, location) || !readonly) {
                let reply = crate::configd::run(&app.inner.configd_socket, &format!("system dismiss status {subject}")).await.unwrap_or_default();
                if reply.trim() == "OK" {
                    return Some(Json(json!({"status": "ok"})).into_response());
                }
            }
            Some(Json(json!({"status": "failed"})).into_response())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_matches_php_for_the_crash_reporter() {
        // The guest's `configctl system status /ui/core/dashboard`.
        let raw: Value = serde_json::from_str(r#"{"crashreporter":{"title":"Crash Reporter","statusCode":-1,"message":"An issue was detected and can be reviewed using the firmware crash reporter.","location":"\/crash_reporter.php","timestamp":1794738832,"persistent":false,"isBanner":false,"priority":10,"scope":[]}}"#).unwrap();
        let body = build_status(raw.as_object().cloned(), 1794738832 + 3700, &|_| true);
        let php: Value = serde_json::from_str(r#"{"metadata":{"system":{"status":"ERROR","message":"No pending messages","title":"System"},"translations":{"dialogTitle":"System Status","dialogCloseButton":"Close"},"subsystems":[]},"subsystems":{"crashreporter":{"title":"Crash Reporter","statusCode":-1,"message":"An issue was detected and can be reviewed using the firmware crash reporter.","location":"/crash_reporter.php","timestamp":1794738832,"persistent":false,"isBanner":false,"priority":10,"status":"ERROR","age":"1 hour ago"}}}"#).unwrap();
        assert_eq!(serde_json::to_string(&body).unwrap(), serde_json::to_string(&php).unwrap());
        // A page the user may not open is dropped; nothing left is OK.
        let hidden = build_status(raw.as_object().cloned(), 0, &|_| false);
        assert_eq!(hidden["subsystems"], json!([]));
        assert_eq!(hidden["metadata"]["system"]["status"], "OK");
    }

    #[test]
    fn banners_do_not_colour_the_dot_and_sorting_follows_code_then_priority() {
        let raw: Value = serde_json::from_str(r#"{"a":{"statusCode":1,"priority":5},"b":{"statusCode":-1,"isBanner":true,"priority":1},"c":{"statusCode":0,"priority":9},"d":{"statusCode":0,"priority":2}}"#).unwrap();
        let body = build_status(raw.as_object().cloned(), 0, &|_| true);
        assert_eq!(body["metadata"]["system"]["status"], "WARNING");
        let order: Vec<&String> = body["subsystems"].as_object().unwrap().keys().collect();
        assert_eq!(order, ["b", "d", "c", "a"]);
        assert_eq!(age_text(1).as_deref(), Some("1 second ago"));
        assert_eq!(age_text(59).as_deref(), Some("59 seconds ago"));
        assert_eq!(age_text(86400 * 8).as_deref(), Some("1 week ago"));
        assert_eq!(age_text(-5), None);
    }
}
