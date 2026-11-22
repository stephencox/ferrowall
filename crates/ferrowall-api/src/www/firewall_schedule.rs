//! `www/firewall_schedule.php`: Firewall: Settings: Schedules. The GET is each schedule
//! (`$config['schedules']['schedule']`) with its clock while one of its ranges holds now
//! (`filter_get_time_based_rule_status()`), its ranges described as the page describes them
//! (dates by month, weekdays by name, runs of either joined), and its description. The POST
//! is the delete: refused, with the page's message naming the rule, while a legacy rule uses
//! the schedule. It looks at the legacy rules only, so a schedule only an MVC rule uses is
//! deleted, as on 26.7 (upstream-php-bugs.md).

use ferrowall_model::interfaces_inc::{config_section, set_config_section};
use ferrowall_model::{sprintf, Document, Error};
use serde_json::{json, Map, Value};

use super::firewall_scrub::{field, list_key, unchanged};
use super::legacy::{Page, Saved, Visit, Write};
use super::legacy_util::{empty, text};

pub const PAGE: Page = Page {
    name: "firewall_schedule.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// `$dayArray`, Monday first.
pub(super) const DAYS: [&str; 7] = ["Mon", "Tues", "Wed", "Thur", "Fri", "Sat", "Sun"];

/// `$monthArray`.
pub(super) const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// `config_read_array('schedules', 'schedule')`: the schedules, in their order.
pub(super) fn schedules(doc: &Document) -> Vec<Value> {
    list_of(config_section(doc, "schedules").get("schedule"))
}

/// A list tag's entries (a missing one is none).
pub(super) fn list_of(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::Object(entries)) => entries.values().cloned().collect(),
        _ => Vec::new(),
    }
}

/// `$config['schedules']['schedule'] = …; write_config()`.
pub(super) fn put_schedules(doc: &mut Document, list: Vec<Value>) {
    let mut section = match config_section(doc, "schedules") {
        Value::Object(entries) => entries,
        _ => Map::new(),
    };
    section.insert("schedule".into(), Value::Array(list));
    set_config_section(doc, "schedules", &Value::Object(section));
}

/// `(int)` of a string, as PHP's arithmetic reads one: the leading integer, else 0.
pub(super) fn int(text: &str) -> i64 {
    let body = text.trim_start();
    let (sign, digits) = match body.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, body.strip_prefix('+').unwrap_or(body)),
    };
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    digits[..end].parse::<i64>().map_or(0, |value| sign * value)
}

/// `$number != $text` for the loops' counters: numerically when the text is numeric, else
/// as strings; a missing text (past the list's end) is never equal.
pub(super) fn differs(number: i64, text: Option<&str>) -> bool {
    match text {
        None => true,
        Some(text) if ferrowall_model::is_numeric(text) => text
            .trim()
            .parse::<f64>()
            .ok()
            .is_none_or(|value| value != number as f64),
        Some(text) => number.to_string() != text,
    }
}

/// `$names[$n - 1]`: a name by its 1-based position, nothing when there is none.
pub(super) fn named<'a>(names: &[&'a str], position: i64) -> &'a str {
    usize::try_from(position - 1)
        .ok()
        .and_then(|at| names.get(at))
        .copied()
        .unwrap_or("")
}

/// A range's dates (`month`, `day`) as the pages describe them: each run of consecutive
/// days in one month as `<Month> <first> - <last>`, a lone day as `<Month> <day>`, the runs
/// joined by `separator`.
pub(super) fn dates_text(
    catalog: &ferrowall_model::gettext::Catalog,
    months: &str,
    days: &str,
    separator: &str,
) -> String {
    let months: Vec<&str> = months.split(',').collect();
    let days: Vec<&str> = days.split(',').collect();
    let month_name = |month: &str| catalog.gettext(named(&MONTHS, int(month))).to_string();
    let mut out = String::new();
    let mut first: Option<(&str, &str)> = None;
    let mut printed = false;
    for (at, month) in months.iter().enumerate() {
        let day = days.get(at).copied().unwrap_or("");
        let (first_day, first_month) = *first.get_or_insert((day, month));
        let current = int(day).saturating_add(1);
        let next = days.get(at + 1).copied();
        if differs(current, next) || Some(*month) != months.get(at + 1).copied() {
            if printed {
                out.push_str(separator);
            }
            let current = current.saturating_sub(1);
            if differs(current, Some(first_day)) {
                out.push_str(&format!(
                    "{} {first_day} - {current}",
                    month_name(first_month)
                ));
            } else {
                out.push_str(&format!("{} {day}", month_name(month)));
            }
            first = None;
            printed = true;
        }
    }
    out
}

/// A range's weekdays (`position`, 1 for Monday) as the pages describe them: each run of
/// consecutive days as `<first> - <last>`, a lone day by its name, joined by `separator`.
pub(super) fn weekdays_text(
    catalog: &ferrowall_model::gettext::Catalog,
    positions: &str,
    separator: &str,
) -> String {
    let days: Vec<&str> = positions.split(',').collect();
    let day_name = |position: i64| catalog.gettext(named(&DAYS, position)).to_string();
    let mut out = String::new();
    let mut first: Option<&str> = None;
    let mut printed = false;
    // The counter only moves on a day that isn't empty, as the page's loop has it.
    let mut counter = 0;
    for day in &days {
        if day.is_empty() {
            continue;
        }
        let current_text = days.get(counter).copied().unwrap_or("");
        let first_day = *first.get_or_insert(current_text);
        let current = int(current_text).saturating_add(1);
        if differs(current, days.get(counter + 1).copied()) {
            if printed {
                out.push_str(separator);
            }
            let current = current.saturating_sub(1);
            if differs(current, Some(first_day)) {
                out.push_str(&format!(
                    "{} - {}",
                    day_name(int(first_day)),
                    day_name(current)
                ));
            } else {
                out.push_str(&day_name(int(first_day)));
            }
            first = None;
            printed = true;
        }
        counter += 1;
    }
    out
}

/// `strtotime("H:MM")` today, in the firewall's time zone; `None` (PHP's false) for a time it
/// can't read.
fn today_at(text: &str, now: &jiff::Zoned) -> Option<i64> {
    let (hour, minute) = text.trim().split_once(':')?;
    let (hour, minute): (i8, i8) = (hour.parse().ok()?, minute.parse().ok()?);
    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) {
        return None;
    }
    now.date()
        .at(hour, minute, 0, 0)
        .to_zoned(now.time_zone().clone())
        .ok()
        .map(|at| at.timestamp().as_second())
}

/// `filter_get_time_based_rule_status($schedule)`: whether one of its ranges holds now (its
/// hours, then its weekday or today's date).
pub(super) fn active(schedule: &Value, now: &jiff::Zoned) -> bool {
    if empty(Some(schedule)) {
        return true;
    }
    let seconds = now.timestamp().as_second();
    for range in list_of(schedule.get("timerange")) {
        let hour = field(&range, "hour");
        let matched = if empty(range.get("hour")) {
            true
        } else {
            let mut parts = hour.split('-');
            let start = today_at(parts.next().unwrap_or(""), now).unwrap_or(0);
            // `$now < false` never holds.
            let stop = today_at(parts.next().unwrap_or(""), now);
            seconds >= start && stop.is_some_and(|stop| seconds < stop)
        };
        if !matched {
            continue;
        }
        if !empty(range.get("position")) {
            let weekday = i64::from(now.weekday().to_monday_one_offset());
            if field(&range, "position")
                .split(',')
                .any(|day| !differs(weekday, Some(day)))
            {
                return true;
            }
        } else {
            let months: Vec<String> = field(&range, "month")
                .split(',')
                .map(String::from)
                .collect();
            let days: Vec<String> = field(&range, "day").split(',').map(String::from).collect();
            if days.len() != months.len() {
                continue;
            }
            let today = format!("{:02}{:02}", now.day(), now.month());
            if days
                .iter()
                .zip(&months)
                .any(|(day, month)| format!("{:02}{:02}", int(day), int(month)) == today)
            {
                return true;
            }
        }
    }
    false
}

/// The firewall's local time now (guiconfig.inc's `date_default_timezone_set()`).
pub(super) fn now(doc: &Document) -> jiff::Zoned {
    jiff::Timestamp::now().to_zoned(crate::php::config_timezone(doc))
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let now = now(visit.doc);
    let rows: Vec<Value> = schedules(visit.doc)
        .iter()
        .enumerate()
        .map(|(id, schedule)| {
            let ranges: Vec<Value> = list_of(schedule.get("timerange"))
                .iter()
                .filter(|range| !empty(Some(range)))
                .map(|range| {
                    let days = if empty(range.get("month")) {
                        weekdays_text(visit.catalog, &field(range, "position"), "<br />")
                    } else {
                        dates_text(visit.catalog, &field(range, "month"), &field(range, "day"), "<br />")
                    };
                    let hour = field(range, "hour");
                    let (start, stop) = match hour.rfind('-') {
                        Some(at) => (&hour[..at], &hour[at + 1..]),
                        None => ("", ""),
                    };
                    json!({"days": days, "time": format!("{start}-{stop}"), "descr": field(range, "rangedescr")})
                })
                .collect();
            json!({
                "id": id,
                "name": field(schedule, "name"),
                "active": active(schedule, &now),
                "ranges": ranges,
                "descr": field(schedule, "descr"),
            })
        })
        .collect();
    Ok(json!({ "schedules": rows }))
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let mut list = schedules(visit.doc);
    let Some(id) = list_key(&text(post, "id"), list.len()).filter(|_| text(post, "act") == "del")
    else {
        return unchanged();
    };
    let name = field(&list[id], "name");
    let filter = config_section(visit.doc, "filter");
    // `$rule['sched'] == $name`: a rule without one counts only for an unnamed schedule.
    let referenced = list_of(filter.get("rule"))
        .into_iter()
        .find(|rule| match rule.get("sched") {
            None | Some(Value::Null) => name.is_empty(),
            Some(_) => crate::php::loose_eq(&field(rule, "sched"), &name),
        });
    if let Some(rule) = referenced {
        return Saved::Page {
            answer: json!({
                "result": "unchanged",
                "savemsg": sprintf(
                    visit.catalog.gettext("Cannot delete Schedule. Currently in use by %s"),
                    &[&field(&rule, "descr")],
                ),
            }),
            write: None,
            steps: Vec::new(),
        };
    }
    list.remove(id);
    put_schedules(visit.doc, list);
    Saved::Page {
        answer: json!({ "result": "saved", "location": "/firewall_schedule.php" }),
        write: Some(Write::Default),
        steps: Vec::new(),
    }
}
