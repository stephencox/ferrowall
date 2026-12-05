//! `controllers/OPNsense/Core/Api/SystemController.php`: Power's reboot and halt (configd's
//! `system reboot` / `system halt`, started detached), and the system status every page's
//! header reads (`opnsense_status.js`) with its dismissal. The statuses themselves are
//! OPNsense's: configd's `system status [path]` runs `scripts/system/status.php` over the
//! `OPNsense\System\Status\*` classes; this is the controller's part (the translations, the
//! ACL filter on an entry's page, the top status, the order and the age).

use hyper::Method;
use serde_json::{json, Map, Value};

use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{
    parameter, throw_read_only, Failure, ModelController,
};
use crate::base::controller_root::now;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::{php, AppState};
use ferrowall_model::gettext::Catalog;

pub(super) fn routes(api: &mut Endpoints) {
    api.route("core", "system", "halt", |call| {
        Box::pin(power(call, "system halt"))
    });
    api.route("core", "system", "reboot", |call| {
        Box::pin(power(call, "system reboot"))
    });
    api.route("core", "system", "status", |call| {
        Box::pin(ModelController::run(call, status))
    });
    api.route("core", "system", "dismiss_status", |call| {
        Box::pin(ModelController::run(call, dismiss_status))
    });
}

/// `haltAction()` and `rebootAction()`: on a POST, `configdRun($event, true)` (its answer
/// unread) and `ok`; otherwise `failed`.
async fn power(call: Call, event: &'static str) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(hyper::StatusCode::OK, json!({"status": "failed"}));
    }
    let state = std::sync::Arc::clone(&call.state);
    let _ = tokio::task::spawn_blocking(move || state.configd.run_detached(event)).await;
    Reply::Json(hyper::StatusCode::OK, json!({"status": "ok"}))
}

/// `SystemStatusCode`'s names by value (`toValueNameArray()`).
fn code_name(code: &Value) -> Value {
    match code.as_i64() {
        Some(-1) => json!("ERROR"),
        Some(0) => json!("WARNING"),
        Some(1) => json!("NOTICE"),
        Some(2) => json!("OK"),
        _ => Value::Null,
    }
}

/// An entry's age as `statusAction()` words it: seconds, minutes, hours, days, weeks, months
/// (30 days) or years, the singular for 1; nothing for a time in the future.
pub(crate) fn age(catalog: &Catalog, age: i64) -> Option<String> {
    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    let (count, one, many) = if age < 0 {
        return None;
    } else if age < MINUTE {
        (age, "%s second ago", "%s seconds ago")
    } else if age < HOUR {
        (age / MINUTE, "%s minute ago", "%s minutes ago")
    } else if age < DAY {
        (age / HOUR, "%s hour ago", "%s hours ago")
    } else if age < 7 * DAY {
        (age / DAY, "%s day ago", "%s days ago")
    } else if age < 30 * DAY {
        (age / (7 * DAY), "%s week ago", "%s weeks ago")
    } else if age < 365 * DAY {
        (age / (30 * DAY), "%s month ago", "%s months ago")
    } else {
        (age / (365 * DAY), "%s year ago", "%s years ago")
    };
    let format = catalog.gettext(if count == 1 { one } else { many });
    Some(ferrowall_model::sprintf(format, &[&count.to_string()]))
}

/// configd's statuses (`json_decode(…, true)`) as name → entry, in its order; `None` for an
/// answer that is no array.
fn statuses(answer: &str) -> Option<Vec<(String, Value)>> {
    match serde_json::from_str::<Value>(answer.trim())
        .ok()
        .map(php::assoc)?
    {
        Value::Object(map) => Some(map.into_iter().collect()),
        Value::Array(list) => Some(
            list.into_iter()
                .enumerate()
                .map(|(at, entry)| (at.to_string(), entry))
                .collect(),
        ),
        _ => None,
    }
}

/// `isPageAccessible($this->getUserName(), $location)`.
fn accessible(
    state: &AppState,
    call: &Call,
    doc: &ferrowall_model::Document,
    location: &str,
) -> bool {
    let user = call.user.as_ref().map_or("", |user| user.name.as_str());
    state.acl().is_page_accessible(
        doc,
        user,
        call.remote,
        location,
        call.should_change_password,
    )
}

/// `statusAction()`.
fn status(state: &AppState, call: &Call) -> Result<Value, Failure> {
    let t = |text: &str| call.catalog.gettext(text).to_string();
    let mut response = json!({
        "metadata": {
            "system": {"status": 2, "message": t("No pending messages"), "title": t("System")},
            "translations": {"dialogTitle": t("System Status"), "dialogCloseButton": t("Close")},
            "subsystems": [],
        }
    });
    let path = parameter(call, "path")
        .map(|value| php::string(&value))
        .unwrap_or_default();
    let answer = state
        .configd
        .php_answer(&configdp("system status", &[&path]));
    // `if ($statuses)`: an empty list (or no answer) leaves the metadata alone.
    let Some(listed) = statuses(&answer).filter(|listed| !listed.is_empty()) else {
        return Ok(response);
    };
    let doc = ferrowall_model::Config::open(&state.config_path)?.document;
    let mut kept: Vec<(String, Map<String, Value>)> = Vec::new();
    for (name, entry) in listed {
        let mut entry = match entry {
            Value::Object(entry) => entry,
            _ => Map::new(),
        };
        let text = |key: &str, entry: &Map<String, Value>| {
            php::string(entry.get(key).unwrap_or(&Value::Null))
        };
        let message = t(&text("message", &entry));
        entry.insert("message".into(), json!(message));
        let title = if php::empty(entry.get("title")) {
            String::new()
        } else {
            t(&text("title", &entry))
        };
        entry.insert("title".into(), json!(title));
        entry.shift_remove("scope");
        let code = code_name(entry.get("statusCode").unwrap_or(&Value::Null));
        entry.insert("status".into(), code);
        if !php::empty(entry.get("location"))
            && !accessible(state, call, &doc, &text("location", &entry))
        {
            continue;
        }
        kept.push((name, entry));
    }
    // The top status: the lowest code among the entries that aren't banners.
    let mut codes: Vec<i64> = kept
        .iter()
        .filter(|(_, entry)| php::empty(entry.get("isBanner")))
        .filter_map(|(_, entry)| entry.get("statusCode").and_then(Value::as_i64))
        .collect();
    codes.sort_unstable();
    response["metadata"]["system"]["status"] =
        code_name(&json!(codes.first().copied().unwrap_or(2)));
    // uasort() on statusCode, priority the tie breaker (a stable sort, as PHP 8's).
    let number = |entry: &Map<String, Value>, key: &str| {
        entry.get(key).and_then(Value::as_f64).unwrap_or(0.0)
    };
    kept.sort_by(|(_, a), (_, b)| {
        number(a, "statusCode")
            .partial_cmp(&number(b, "statusCode"))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                number(a, "priority")
                    .partial_cmp(&number(b, "priority"))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    let now = now();
    for (_, entry) in &mut kept {
        if php::empty(entry.get("timestamp")) {
            continue;
        }
        let stamp = entry.get("timestamp").and_then(Value::as_i64).unwrap_or(0);
        if let Some(words) = age(&call.catalog, now - stamp) {
            entry.insert("age".into(), json!(words));
        }
    }
    response["subsystems"] = if kept.is_empty() {
        json!([])
    } else {
        Value::Object(
            kept.into_iter()
                .map(|(name, entry)| (name, Value::Object(entry)))
                .collect(),
        )
    };
    Ok(response)
}

/// `dismissStatusAction()`: a listed, dismissable entry whose page the user may open is
/// dismissed through configd (`system dismiss status <name>`, answering `OK`).
fn dismiss_status(state: &AppState, call: &Call) -> Result<Value, Failure> {
    let failed = json!({"status": "failed"});
    let Some(subject) = call
        .post
        .get("subject")
        .filter(|_| call.method == Method::POST)
    else {
        return Ok(failed);
    };
    throw_read_only(state, call)?;
    let subject = php::string(subject);
    // array_key_exists() on what json_decode() gave: no array is PHP's TypeError.
    let listed = statuses(&state.configd.php_answer("system status")).ok_or_else(|| {
        Failure::Other(ferrowall_model::Error::Model(
            "array_key_exists(): Argument #2 ($array) must be of type array".into(),
        ))
    })?;
    let Some((_, entry)) = listed.iter().find(|(name, _)| *name == subject) else {
        return Ok(failed);
    };
    let location = entry
        .get("location")
        .filter(|location| !php::empty(Some(location)));
    let Some(location) = location else {
        return Ok(failed);
    };
    let doc = ferrowall_model::Config::open(&state.config_path)?.document;
    if !accessible(state, call, &doc, &php::string(location)) {
        return Ok(failed);
    }
    let answer = state
        .configd
        .php_answer(&format!("system dismiss status {subject}"));
    if answer.trim() == "OK" {
        return Ok(json!({"status": "ok"}));
    }
    Ok(failed)
}

#[cfg(test)]
mod tests {
    use super::age;
    use ferrowall_model::gettext::Catalog;

    #[test]
    fn age_reads_as_php() {
        let english = Catalog::english();
        let day = 86_400;
        for (seconds, words) in [
            (0, "0 seconds ago"),
            (1, "1 second ago"),
            (59, "59 seconds ago"),
            (60, "1 minute ago"),
            (3_599, "59 minutes ago"),
            (3_600, "1 hour ago"),
            (day - 1, "23 hours ago"),
            (day, "1 day ago"),
            (7 * day, "1 week ago"),
            (29 * day, "4 weeks ago"),
            (30 * day, "1 month ago"),
            (364 * day, "12 months ago"),
            (365 * day, "1 year ago"),
            (2 * 365 * day, "2 years ago"),
        ] {
            assert_eq!(age(english, seconds).as_deref(), Some(words), "{seconds}");
        }
        assert_eq!(age(english, -5), None);
    }
}
