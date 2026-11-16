//! Firewall: Settings: Schedules — the legacy `firewall_schedule.php` and
//! `firewall_schedule_edit.php` (26.7) as a small JSON API.
//!
//! - `GET|POST /api/firewall/schedule/search_schedule`: the list page.
//! - `GET /api/firewall/schedule/get_schedule[/<id>][?dup=<id>]`: the edit page's form.
//! - `POST /api/firewall/schedule/add_schedule`, `set_schedule/<id>`: the edit page's
//!   POST (same validation; saves sorted by name, then `filter reload` as `filter_configure()`).
//! - `POST /api/firewall/schedule/del_schedule/<id>`: the list page's delete (refused while a
//!   legacy filter rule uses the schedule; no reload, as PHP).
//!
//! `<id>` is the index in `<schedules>`, as PHP's `id=`.

use axum::response::Response;
use opn_model::{Document, Element};
use serde_json::{json, Value};

use super::mvc::{self, ok};
use crate::areas::Request;
use crate::App;

const DAYS: [&str; 7] = ["Mon", "Tues", "Wed", "Thur", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December",
];

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "firewall" || request.controller != "schedule" {
        return None;
    }
    let query = mvc::query_and_body(request.uri, None);
    match request.action {
        "search_schedule" => {
            let doc = mvc::load_doc(app).ok()?;
            ok(search(&doc, &local_now()))
        }
        "get_schedule" => {
            let doc = mvc::load_doc(app).ok()?;
            let dup = query.get("dup").and_then(Value::as_str).map(str::to_string);
            let name = query.get("name").and_then(Value::as_str).map(str::to_string);
            ok(get(&doc, request.arg(0), dup.as_deref(), name.as_deref()))
        }
        "add_schedule" | "set_schedule" => {
            if request.is_get {
                return ok(json!({"result": "failed"}));
            }
            let id = if request.action == "set_schedule" { request.arg(0) } else { None };
            let result = save(app, id, request.body.and_then(|b| b.get("schedule")));
            if result["result"] == "saved" {
                // filter_configure()
                mvc::configd(app, "filter reload").await;
            }
            ok(result)
        }
        "del_schedule" => {
            if request.is_get {
                return ok(json!({"result": "failed"}));
            }
            ok(delete(app, request.arg(0).unwrap_or("")))
        }
        _ => None,
    }
}

fn schedules(doc: &Document) -> Vec<&Element> {
    doc.root.child("schedules").map(|s| s.children_named("schedule").collect()).unwrap_or_default()
}

fn text(element: &Element, name: &str) -> String {
    element.child(name).map(|n| n.text()).unwrap_or_default()
}

/// Local wall clock: ISO weekday (1 = Monday), minutes since midnight, day, month.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub weekday: u32,
    pub minutes: u32,
    pub day: u32,
    pub month: u32,
}

/// The firewall's local time (`date`, as PHP's `date()` uses the system zone).
fn local_now() -> Now {
    let output = std::process::Command::new("date").arg("+%u %H %M %d %m").output().ok();
    let text = output.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let parts: Vec<u32> = text.split_whitespace().filter_map(|p| p.parse().ok()).collect();
    match parts.as_slice() {
        [weekday, hour, minute, day, month] => Now { weekday: *weekday, minutes: hour * 60 + minute, day: *day, month: *month },
        _ => Now { weekday: 0, minutes: 0, day: 0, month: 0 },
    }
}

fn clock(value: &str) -> Option<u32> {
    let (hour, minute) = value.trim().split_once(':')?;
    Some(hour.trim().parse::<u32>().ok()? * 60 + minute.trim().parse::<u32>().ok()?)
}

/// `filter_get_time_based_rule_status($schedule)`.
pub fn is_active(schedule: &Element, now: &Now) -> bool {
    for range in schedule.children_named("timerange") {
        let hour = text(range, "hour");
        let mut matched = true;
        if !hour.is_empty() {
            let mut parts = hour.split('-');
            let start = parts.next().and_then(clock);
            let stop = parts.next().and_then(clock);
            matched = matches!((start, stop), (Some(start), Some(stop)) if now.minutes >= start && now.minutes < stop);
        }
        if !matched {
            continue;
        }
        let position = text(range, "position");
        if !position.is_empty() {
            if position.split(',').any(|day| day.trim().parse::<u32>().ok() == Some(now.weekday)) {
                return true;
            }
        } else {
            let months: Vec<String> = text(range, "month").split(',').map(str::to_string).collect();
            let days: Vec<String> = text(range, "day").split(',').map(str::to_string).collect();
            if months.len() != days.len() {
                continue;
            }
            for (month, day) in months.iter().zip(&days) {
                if day.trim().parse::<u32>().ok() == Some(now.day) && month.trim().parse::<u32>().ok() == Some(now.month) {
                    return true;
                }
            }
        }
    }
    false
}

fn num(list: &[String], index: usize) -> Option<i64> {
    list.get(index).and_then(|v| v.trim().parse().ok())
}

/// The list page's "Day(s)" text for one time range (lines PHP joins with `<br />`).
pub fn friendly_days(range: &Element) -> Vec<String> {
    let mut lines = Vec::new();
    let month = text(range, "month");
    if !month.is_empty() {
        let months: Vec<String> = month.split(',').map(str::to_string).collect();
        let days: Vec<String> = text(range, "day").split(',').map(str::to_string).collect();
        let mut first: Option<(i64, i64)> = None;
        for index in 0..months.len() {
            let (Some(this_month), Some(day)) = (num(&months, index), num(&days, index)) else { continue };
            if first.is_none() {
                first = Some((day, this_month));
            }
            let next_day = num(&days, index + 1);
            let next_month = months.get(index + 1);
            if Some(day + 1) != next_day || Some(&months[index]) != next_month {
                let (first_day, first_month) = first.unwrap_or((day, this_month));
                let name = |m: i64| MONTHS.get((m - 1).max(0) as usize).copied().unwrap_or("");
                if day != first_day {
                    lines.push(format!("{} {first_day} - {day}", name(first_month)));
                } else {
                    lines.push(format!("{} {day}", name(this_month)));
                }
                first = None;
            }
        }
    } else {
        let positions: Vec<String> = text(range, "position").split(',').map(str::to_string).collect();
        let mut first: Option<i64> = None;
        for index in 0..positions.len() {
            let Some(day) = num(&positions, index) else { continue };
            if first.is_none() {
                first = Some(day);
            }
            if Some(day + 1) != num(&positions, index + 1) {
                let first_day = first.unwrap_or(day);
                let name = |d: i64| DAYS.get((d - 1).max(0) as usize).copied().unwrap_or("");
                if day != first_day {
                    lines.push(format!("{} - {}", name(first_day), name(day)));
                } else {
                    lines.push(name(first_day).to_string());
                }
                first = None;
            }
        }
    }
    lines
}

fn split_hour(hour: &str) -> (String, String) {
    match hour.rfind('-') {
        Some(at) => (hour[..at].to_string(), hour[at + 1..].to_string()),
        None => (hour.to_string(), String::new()),
    }
}

fn range_json(range: &Element) -> Value {
    let (start, stop) = split_hour(&text(range, "hour"));
    json!({
        "position": text(range, "position"),
        "month": text(range, "month"),
        "day": text(range, "day"),
        "hour": text(range, "hour"),
        "starttime": start,
        "stoptime": stop,
        "rangedescr": text(range, "rangedescr"),
        "days": friendly_days(range),
    })
}

pub fn search(doc: &Document, now: &Now) -> Value {
    let rows: Vec<Value> = schedules(doc)
        .iter()
        .enumerate()
        .map(|(id, schedule)| {
            json!({
                "id": id.to_string(),
                "name": text(schedule, "name"),
                "descr": text(schedule, "descr"),
                "active": is_active(schedule, now),
                "timerange": schedule.children_named("timerange").map(range_json).collect::<Vec<_>>(),
            })
        })
        .collect();
    let total = rows.len();
    json!({"rows": rows, "rowCount": total, "total": total, "current": 1})
}

/// `is_schedule_inuse()`: legacy and MVC filter rules naming the schedule.
fn is_in_use(doc: &Document, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let legacy = doc.root.child("filter").map(|f| f.children_named("rule").collect::<Vec<_>>()).unwrap_or_default();
    let mvc = ["OPNsense", "Firewall", "Filter", "rules"]
        .iter()
        .try_fold(&doc.root, |node, step| node.child(step))
        .map(|rules| rules.children_named("rule").collect::<Vec<_>>())
        .unwrap_or_default();
    legacy.iter().chain(mvc.iter()).any(|rule| text(rule, "sched") == name)
}

/// ISO week (1..53) and ISO weekday (1 = Monday) of a date this year, for the
/// `wXpY-mMdD` day tokens the edit page posts back.
fn iso_week(year: i64, month: i64, day: i64) -> (i64, i64) {
    fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }
    let days = days_from_civil(year, month, day);
    let weekday = (days + 3).rem_euclid(7) + 1; // 1970-01-01 was a Thursday
    let thursday = days - weekday + 4;
    let thursday_year = {
        // civil year of `thursday`
        let z = thursday + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        yoe + era * 400 + i64::from(m <= 2)
    };
    let week = (thursday - days_from_civil(thursday_year, 1, 1)) / 7 + 1;
    (week, weekday)
}

fn current_year() -> i64 {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    // civil year from days since epoch
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    yoe + era * 400 + i64::from(m <= 2)
}

/// The edit page's hidden `schedule<N>` value for a stored range.
fn range_tokens(range: &Element) -> String {
    let month = text(range, "month");
    if month.is_empty() {
        return text(range, "position");
    }
    let year = current_year();
    let months: Vec<String> = month.split(',').map(str::to_string).collect();
    let days: Vec<String> = text(range, "day").split(',').map(str::to_string).collect();
    months
        .iter()
        .zip(&days)
        .filter_map(|(m, d)| {
            let (m, d) = (m.trim().parse::<i64>().ok()?, d.trim().parse::<i64>().ok()?);
            let (week, pos) = iso_week(year, m, d);
            Some(format!("w{week}p{pos}-m{m}d{d}"))
        })
        .collect::<Vec<_>>()
        .join(",")
}

pub fn get(doc: &Document, id: Option<&str>, dup: Option<&str>, name: Option<&str>) -> Value {
    let list = schedules(doc);
    let by_index = |value: &str| value.parse::<usize>().ok().filter(|i| *i < list.len());
    let (own_id, source) = if let Some(name) = name.filter(|n| !n.is_empty()) {
        let found = list.iter().position(|s| text(s, "name") == name);
        (found, found)
    } else if let Some(dup) = dup.and_then(by_index) {
        (None, Some(dup))
    } else if let Some(index) = id.and_then(by_index) {
        (Some(index), Some(index))
    } else {
        (None, None)
    };
    let schedule = source.map(|index| list[index]);
    let name_value = schedule.map(|s| text(s, "name")).unwrap_or_default();
    let ranges: Vec<Value> = schedule
        .map(|s| {
            s.children_named("timerange")
                .map(|range| {
                    let (start, stop) = split_hour(&text(range, "hour"));
                    json!({
                        "schedule": range_tokens(range),
                        "starttime": start,
                        "stoptime": stop,
                        "timedescr": text(range, "rangedescr"),
                        "days": friendly_days(range),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "id": own_id.map(|i| i.to_string()),
        "in_use": own_id.is_some() && is_in_use(doc, &name_value),
        "schedule": {
            "name": name_value,
            "descr": schedule.map(|s| text(s, "descr")).unwrap_or_default(),
            "timerange": ranges,
        }
    })
}

fn field<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn time_ok(value: &str) -> bool {
    let Some((hour, minute)) = value.split_once(':') else { return false };
    !hour.is_empty() && !minute.is_empty() && hour.chars().all(|c| c.is_ascii_digit()) && minute.chars().all(|c| c.is_ascii_digit())
}

/// The edit page's POST: validate, build the `<schedule>`, keep the list sorted by name.
fn save(app: &App, id: Option<&str>, posted: Option<&Value>) -> Value {
    let posted = posted.cloned().unwrap_or_else(|| json!({}));
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut doc) = mvc::load_doc(app) else {
        return json!({"result": "failed", "errors": ["config.xml could not be read"]});
    };
    let count = schedules(&doc).len();
    let id = id.and_then(|v| v.parse::<usize>().ok()).filter(|i| *i < count);
    let name = field(&posted, "name").to_string();
    let mut errors: Vec<String> = Vec::new();
    if name.to_lowercase() == "lan" {
        errors.push("Schedule may not be named LAN.".into());
    }
    if name.to_lowercase() == "wan" {
        errors.push("Schedule may not be named WAN.".into());
    }
    if name.is_empty() {
        errors.push("Schedule may not use a blank name.".into());
    }
    let name_ok = (1..=32).contains(&name.chars().count()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !name_ok {
        errors.push("The schedule name must be less than 32 characters long and may only consist of the following characters: a-z, A-Z, 0-9, _".into());
    }
    if schedules(&doc).iter().enumerate().any(|(index, s)| Some(index) != id && text(s, "name") == name) {
        errors.push("A Schedule with this name already exists.".into());
    }
    let mut ranges: Vec<Vec<(String, String)>> = Vec::new();
    let posted_ranges = posted.get("timerange").and_then(Value::as_array).cloned().unwrap_or_default();
    for range in posted_ranges.iter().take(99) {
        let days = field(range, "schedule");
        if days.is_empty() {
            continue;
        }
        let (start, stop) = (field(range, "starttime"), field(range, "stoptime"));
        if !time_ok(start) {
            errors.push(format!("Invalid start time - '{start}'"));
            continue;
        }
        if !time_ok(stop) {
            errors.push(format!("Invalid stop time - '{stop}'"));
            continue;
        }
        let mut parts: Vec<(String, String)> = Vec::new();
        if !days.contains('-') {
            parts.push(("position".into(), days.to_string()));
        } else {
            let mut months = Vec::new();
            let mut daylist = Vec::new();
            for token in days.split(',').filter(|t| !t.is_empty()) {
                let (Some(m), Some(d)) = (token.find('m'), token.find('d')) else { continue };
                months.push(token.get(m + 1..d).unwrap_or("").to_string());
                daylist.push(token.get(d + 1..).unwrap_or("").to_string());
            }
            parts.push(("month".into(), months.join(",")));
            parts.push(("day".into(), daylist.join(",")));
        }
        parts.push(("hour".into(), format!("{start}-{stop}")));
        parts.push(("rangedescr".into(), field(range, "timedescr").to_string()));
        ranges.push(parts);
    }
    if ranges.is_empty() {
        errors.push("The schedule must have at least one time range configured.".into());
    }
    if !errors.is_empty() {
        return json!({"result": "failed", "errors": errors});
    }
    let mut schedule = Element::new("schedule");
    schedule.append_element("name").set_text(&name);
    schedule.append_element("descr").set_text(field(&posted, "descr"));
    for parts in &ranges {
        let range = schedule.append_element("timerange");
        for (key, value) in parts {
            range.append_element(key).set_text(value);
        }
    }
    let section = doc.root.child_mut("schedules");
    let mut list: Vec<Element> = section.children_named("schedule").cloned().collect();
    match id {
        Some(index) => list[index] = schedule,
        None => list.push(schedule),
    }
    list.sort_by_key(|item| text(item, "name"));
    section.retain_elements(|e| e.name != "schedule");
    for item in list {
        *section.append_element("schedule") = item;
    }
    if let Err(message) = mvc::store_doc(app, &doc) {
        return json!({"result": "failed", "errors": [message]});
    }
    json!({"result": "saved"})
}

fn delete(app: &App, id: &str) -> Value {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut doc) = mvc::load_doc(app) else {
        return json!({"result": "failed"});
    };
    let list: Vec<Element> = schedules(&doc).into_iter().cloned().collect();
    let Some(index) = id.parse::<usize>().ok().filter(|i| *i < list.len()) else {
        return json!({"result": "failed"});
    };
    let name = text(&list[index], "name");
    // the list page only looks at legacy filter rules
    if let Some(rule) = doc.root.child("filter").and_then(|f| f.children_named("rule").find(|rule| text(rule, "sched") == name)) {
        return json!({"result": "failed", "message": format!("Cannot delete Schedule. Currently in use by {}", text(rule, "descr"))});
    }
    let section = doc.root.child_mut("schedules");
    section.retain_elements(|e| e.name != "schedule");
    for (position, item) in list.into_iter().enumerate() {
        if position != index {
            *section.append_element("schedule") = item;
        }
    }
    if let Err(message) = mvc::store_doc(app, &doc) {
        return json!({"result": "failed", "message": message});
    }
    json!({"result": "deleted"})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::firewall::mvc::tests::test_app;
    use crate::tests::send;

    fn range(xml: &str) -> Element {
        Document::parse(xml).unwrap().root
    }

    #[test]
    fn friendly_days_match_the_list_page() {
        assert_eq!(friendly_days(&range("<timerange><position>1,2,3,5</position><hour>8:00-17:00</hour></timerange>")), vec!["Mon - Wed", "Fri"]);
        assert_eq!(friendly_days(&range("<timerange><month>11,11,12</month><day>15,16,1</day></timerange>")), vec!["November 15 - 16", "December 1"]);
    }

    #[test]
    fn active_status_follows_weekday_and_hours() {
        let schedule = range("<schedule><timerange><position>1,2</position><hour>8:00-17:00</hour></timerange></schedule>");
        assert!(is_active(&schedule, &Now { weekday: 2, minutes: 9 * 60, day: 1, month: 1 }));
        assert!(!is_active(&schedule, &Now { weekday: 3, minutes: 9 * 60, day: 1, month: 1 }));
        assert!(!is_active(&schedule, &Now { weekday: 1, minutes: 17 * 60, day: 1, month: 1 }));
        let dated = range("<schedule><timerange><month>12</month><day>24</day><hour>0:00-23:59</hour></timerange></schedule>");
        assert!(is_active(&dated, &Now { weekday: 4, minutes: 60, day: 24, month: 12 }));
    }

    #[test]
    fn iso_weeks_match_php_date_w() {
        assert_eq!(iso_week(2026, 11, 15), (46, 7));
        assert_eq!(iso_week(2026, 1, 1), (1, 4));
        assert_eq!(iso_week(2027, 1, 1), (53, 5));
    }

    #[tokio::test]
    async fn schedules_validate_save_sorted_and_delete() {
        let (app, dir) = test_app();
        let bad = send(&app, "POST", "/api/firewall/schedule/add_schedule", r#"{"schedule":{"name":"lan","timerange":[]}}"#).await;
        assert_eq!(bad["result"], "failed", "{bad}");
        assert_eq!(bad["errors"][0], "Schedule may not be named LAN.");
        assert_eq!(bad["errors"][1], "The schedule must have at least one time range configured.");
        let time = send(&app, "POST", "/api/firewall/schedule/add_schedule", r#"{"schedule":{"name":"x","timerange":[{"schedule":"1","starttime":"8","stoptime":"9:00"}]}}"#).await;
        assert_eq!(time["errors"][0], "Invalid start time - '8'", "{time}");
        let body = r#"{"schedule":{"name":"zz-agent-firewall-test","descr":"d","timerange":[{"schedule":"1,2,3","starttime":"8:00","stoptime":"17:00","timedescr":"work"},{"schedule":"w52p4-m12d24,w52p5-m12d25","starttime":"0:00","stoptime":"23:59","timedescr":""}]}}"#;
        assert_eq!(send(&app, "POST", "/api/firewall/schedule/add_schedule", body).await["result"], "saved");
        let second = body.replace("zz-agent", "aa-agent");
        assert_eq!(send(&app, "POST", "/api/firewall/schedule/add_schedule", &second).await["result"], "saved");
        let dupe = send(&app, "POST", "/api/firewall/schedule/add_schedule", body).await;
        assert_eq!(dupe["errors"][0], "A Schedule with this name already exists.", "{dupe}");
        let listed = send(&app, "POST", "/api/firewall/schedule/search_schedule", "{}").await;
        assert_eq!(listed["rows"][0]["name"], "aa-agent-firewall-test", "{listed}");
        assert_eq!(listed["rows"][1]["timerange"][0]["days"][0], "Mon - Wed");
        assert_eq!(listed["rows"][1]["timerange"][1]["month"], "12,12");
        assert_eq!(listed["rows"][1]["timerange"][1]["day"], "24,25");
        let got = send(&app, "GET", "/api/firewall/schedule/get_schedule/1", "").await;
        assert_eq!(got["schedule"]["timerange"][0]["schedule"], "1,2,3", "{got}");
        assert_eq!(got["schedule"]["timerange"][0]["starttime"], "8:00");
        assert_eq!(got["in_use"], false);
        let config = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(config.contains("<hour>0:00-23:59</hour>"), "{config}");
        assert_eq!(send(&app, "POST", "/api/firewall/schedule/del_schedule/0", "{}").await["result"], "deleted");
        assert_eq!(send(&app, "POST", "/api/firewall/schedule/del_schedule/0", "{}").await["result"], "deleted");
        let empty = send(&app, "POST", "/api/firewall/schedule/search_schedule", "{}").await;
        assert_eq!(empty["total"], 0, "{empty}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
