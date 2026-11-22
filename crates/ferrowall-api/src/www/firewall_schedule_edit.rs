//! `www/firewall_schedule_edit.php`: a schedule. The GET is the schedule (`?name=`, `?id=`,
//! or a copy, `?dup=`), whether its name is read-only (`is_schedule_inuse()`: a legacy or an
//! MVC rule names it, for one being edited), its ranges as the page lists them (their days,
//! times, description and the hidden `schedule<n>` the page's script edits), and the page's
//! calendar: twelve months from this one, each day with the ISO week and weekday the script
//! toggles. The POST is the page's checks in its order, the ranges read from `schedule<n>`,
//! `starttime<n>`, `stoptime<n>` and `timedescr<n>`, then the write, `schedule_sort()` and
//! `filter_configure()`. Nothing stops a post renaming a schedule in use: the name is only
//! read-only in the browser (upstream-php-bugs.md).

use ferrowall_model::{sprintf, Document, Error};
use jiff::civil::Date;
use serde_json::{json, Map, Value};

use super::firewall_schedule::{
    dates_text, int, list_of, now, put_schedules, schedules, weekdays_text,
};
use super::firewall_scrub::{field, list_key};
use super::legacy::{Page, Saved, Step, Visit, Write};
use super::legacy_util::{empty, text};

pub const PAGE: Page = Page {
    name: "firewall_schedule_edit.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// `is_schedule_inuse($schedule)`: a legacy or an MVC filter rule names it.
fn is_schedule_inuse(doc: &Document, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let legacy =
        list_of(ferrowall_model::interfaces_inc::config_section(doc, "filter").get("rule"))
            .into_iter()
            .map(|rule| field(&rule, "sched"));
    let mvc = doc
        .root
        .child("OPNsense")
        .and_then(|node| node.child("Firewall"))
        .and_then(|node| node.child("Filter"))
        .and_then(|node| node.child("rules"))
        .into_iter()
        .flat_map(|rules| rules.elements())
        .filter(|rule| rule.name == "rule")
        .map(|rule| {
            rule.child("sched")
                .map(ferrowall_model::Element::text)
                .unwrap_or_default()
        });
    legacy
        .chain(mvc)
        .any(|sched| !crate::php::empty_text(&sched) && crate::php::loose_eq(&sched, name))
}

/// PHP's `date("w")`-based position: 1 for Monday to 7 for Sunday.
fn position(date: Date) -> i8 {
    date.weekday().to_monday_one_offset()
}

/// `ltrim(date("W"), "0")`: the ISO-8601 week of the year.
fn week(date: Date) -> i8 {
    date.iso_week_date().week()
}

/// `date("F")`: the month's English name (`date()` isn't translated).
fn english_month(month: i8) -> &'static str {
    super::firewall_schedule::MONTHS[usize::try_from(month - 1).unwrap_or(0)]
}

/// The page's calendar: twelve months from this one, each as the page lays its weeks out
/// (blank cells before the first day, a row ended on Sunday or after the last day).
fn calendar(today: Date) -> Vec<Value> {
    let mut months = Vec::new();
    let (mut year, mut month) = (today.year(), today.month());
    for _ in 0..12 {
        let first = Date::new(year, month, 1).unwrap_or(today);
        let start = position(first);
        let mut rows: Vec<Vec<Value>> = Vec::new();
        let mut row: Vec<Value> = Vec::new();
        let mut day: i8 = 1;
        let mut slot: i8 = 1;
        let mut printed = false;
        let last = first.days_in_month();
        while day <= last {
            if start == slot || printed {
                let date = Date::new(year, month, day).unwrap_or(first);
                let id = format!("w{}p{slot}", week(date));
                row.push(json!({
                    "id": id,
                    "day": day,
                    "toggle": format!("{id}-m{month}d{day}"),
                }));
                day += 1;
                printed = true;
            } else {
                row.push(Value::Null);
            }
            if slot == 7 || day > last {
                slot = 1;
                rows.push(std::mem::take(&mut row));
            } else {
                slot += 1;
            }
        }
        let short_year = year % 100;
        months.push(json!({
            "value": month.to_string(),
            "label": format!("{}_{short_year:02}", english_month(month)),
            "title": format!("{}_{year}", english_month(month)),
            "weeks": rows,
        }));
        if month == 12 {
            month = 1;
            year += 1;
        } else {
            month += 1;
        }
    }
    months
}

/// A stored range as the page lists it: its days described (", " between runs), its times,
/// its description, and the `schedule<n>` text the script edits (each date as the calendar
/// cell of this year's date, or the weekday positions).
fn range_row(catalog: &ferrowall_model::gettext::Catalog, range: &Value, year: i16) -> Value {
    let hour = field(range, "hour");
    let (start, stop) = match hour.rfind('-') {
        Some(at) => (hour[..at].to_string(), hour[at + 1..].to_string()),
        None => (String::new(), String::new()),
    };
    let (label, days) = if empty(range.get("month")) {
        let positions = field(range, "position");
        (weekdays_text(catalog, &positions, ", "), positions)
    } else {
        let (months, days) = (field(range, "month"), field(range, "day"));
        let day_list: Vec<&str> = days.split(',').collect();
        let cells: Vec<String> = months
            .split(',')
            .enumerate()
            .map(|(at, month)| {
                let day = day_list.get(at).copied().unwrap_or("");
                // `mktime(0, 0, 0, $month, $day, date("Y"))`: out-of-range parts roll over; a
                // date beyond what a calendar holds (a crafted month or day) has no cell.
                let date = Date::new(year, 1, 1).ok().and_then(|start| {
                    let span = jiff::Span::new()
                        .try_months(int(month).saturating_sub(1))
                        .and_then(|span| span.try_days(int(day).saturating_sub(1)))
                        .ok()?;
                    start.checked_add(span).ok()
                });
                match date {
                    Some(date) => format!("w{}p{}-m{month}d{day}", week(date), position(date)),
                    None => format!("w0p0-m{month}d{day}"),
                }
            })
            .collect();
        (dates_text(catalog, &months, &days, ", "), cells.join(","))
    };
    json!({
        "label": label,
        "start": start,
        "stop": stop,
        "descr": field(range, "rangedescr"),
        "days": days,
    })
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let list = schedules(visit.doc);
    let query = |key: &str| list_key(&text(&visit.query, key), list.len());
    let wanted = text(&visit.query, "name");
    let (id, from) = if !empty(visit.query.get("name")) {
        let found = list
            .iter()
            .position(|schedule| crate::php::loose_eq(&field(schedule, "name"), &wanted));
        (found, found)
    } else if let Some(dup) = query("dup") {
        (None, Some(dup))
    } else {
        let id = query("id");
        (id, id)
    };
    let schedule = from.map(|at| list[at].clone()).unwrap_or(Value::Null);
    let name = field(&schedule, "name");
    let today = now(visit.doc);
    let ranges: Vec<Value> = list_of(schedule.get("timerange"))
        .iter()
        .filter(|range| !empty(Some(range)))
        .map(|range| range_row(visit.catalog, range, today.year()))
        .collect();
    Ok(json!({
        "id": id,
        "in_use": id.is_some() && is_schedule_inuse(visit.doc, &name),
        "pconfig": {"name": schedule.get("name"), "descr": schedule.get("descr")},
        "ranges": ranges,
        "months": calendar(today.date()),
        "current_month": today.month().to_string(),
    }))
}

/// PHP's `substr($text, $start, $length)` over bytes, a negative length counting from the
/// end; nothing when the start is past the end.
fn substr(text: &str, start: i64, length: Option<i64>) -> String {
    let bytes = text.as_bytes();
    let count = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
    let from = if start < 0 {
        (count + start).max(0)
    } else {
        start
    };
    if from > count {
        return String::new();
    }
    let to = match length {
        None => count,
        Some(length) if length < 0 => count + length,
        Some(length) => (from + length).min(count),
    };
    if to <= from {
        return String::new();
    }
    let (from, to) = (
        usize::try_from(from).unwrap_or(0),
        usize::try_from(to).unwrap_or(0),
    );
    String::from_utf8_lossy(&bytes[from..to]).into_owned()
}

/// A posted `schedule<n>`'s dates (`m<month>d<day>`, comma-separated) as the page stores
/// them: the months and the days, each comma-separated.
fn parse_dates(posted: &str) -> (String, String) {
    let mut months = Vec::new();
    let mut days = Vec::new();
    for selection in posted
        .split(',')
        .filter(|selection| !crate::php::empty_text(selection))
    {
        // `strpos()` is false (0 in the arithmetic) when the letter isn't there.
        let at = |letter: char| {
            selection
                .find(letter)
                .map_or(0, |at| i64::try_from(at).unwrap_or(0))
        };
        let (month, day) = (at('m'), at('d'));
        months.push(substr(selection, month + 1, Some(day - month - 1)));
        days.push(substr(selection, day + 1, None));
    }
    (months.join(","), days.join(","))
}

/// The page's checks of the name, in its order.
fn name_errors(visit: &Visit, name: &str, list: &[Value], id: Option<usize>) -> Vec<String> {
    let gettext = |msgid| visit.catalog.gettext(msgid).to_string();
    let mut errors = Vec::new();
    if name.eq_ignore_ascii_case("lan") {
        errors.push(gettext("Schedule may not be named LAN."));
    }
    if name.eq_ignore_ascii_case("wan") {
        errors.push(gettext("Schedule may not be named WAN."));
    }
    if crate::php::empty_text(name) {
        errors.push(gettext("Schedule may not use a blank name."));
    }
    // PCRE's `$` also matches before a final newline.
    let checked = name.strip_suffix('\n').unwrap_or(name);
    let valid = (1..=32).contains(&checked.len())
        && checked
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    if !valid {
        errors.push(sprintf(
            &gettext("The schedule name must be less than 32 characters long and may only consist of the following characters: %s"),
            &["a-z, A-Z, 0-9, _"],
        ));
    }
    if list
        .iter()
        .enumerate()
        .any(|(at, schedule)| Some(at) != id && field(schedule, "name") == name)
    {
        errors.push(gettext("A Schedule with this name already exists."));
    }
    errors
}

/// The ranges the page posts (`schedule<n>` and its times, for n below 99), each time
/// checked in the page's order; a range with a bad time is left out.
fn posted_ranges(visit: &Visit, post: &Value, errors: &mut Vec<String>) -> Vec<Value> {
    let gettext = |msgid| visit.catalog.gettext(msgid).to_string();
    let time = |text: &str| {
        text.strip_suffix('\n')
            .unwrap_or(text)
            .split_once(':')
            .is_some_and(|(hours, minutes)| {
                !hours.is_empty()
                    && !minutes.is_empty()
                    && hours.bytes().all(|byte| byte.is_ascii_digit())
                    && minutes.bytes().all(|byte| byte.is_ascii_digit())
            })
    };
    let mut ranges = Vec::new();
    for x in 0..99 {
        if empty(post.get(format!("schedule{x}").as_str())) {
            continue;
        }
        let (start, stop) = (
            text(post, &format!("starttime{x}")),
            text(post, &format!("stoptime{x}")),
        );
        if !time(&start) {
            errors.push(sprintf(&gettext("Invalid start time - '%s'"), &[&start]));
            continue;
        }
        if !time(&stop) {
            errors.push(sprintf(&gettext("Invalid stop time - '%s'"), &[&stop]));
            continue;
        }
        let days = text(post, &format!("schedule{x}"));
        let mut range = Map::new();
        if days.contains('-') {
            let (months, days) = parse_dates(&days);
            range.insert("month".into(), json!(months));
            range.insert("day".into(), json!(days));
        } else {
            range.insert("position".into(), json!(days));
        }
        range.insert("hour".into(), json!(format!("{start}-{stop}")));
        range.insert(
            "rangedescr".into(),
            post.get(format!("timedescr{x}").as_str())
                .cloned()
                .unwrap_or(Value::Null),
        );
        ranges.push(Value::Object(range));
    }
    ranges
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let gettext = |msgid| visit.catalog.gettext(msgid).to_string();
    let mut list = schedules(visit.doc);
    let id = list_key(&text(post, "id"), list.len());
    let name = text(post, "name");
    let mut errors = name_errors(visit, &name, &list, id);
    let ranges = posted_ranges(visit, post, &mut errors);
    if ranges.is_empty() {
        errors.push(gettext(
            "The schedule must have at least one time range configured.",
        ));
    }
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    let schedule = json!({
        "name": post.get("name").cloned().unwrap_or(Value::Null),
        "descr": post.get("descr").cloned().unwrap_or(Value::Null),
        "timerange": ranges,
    });
    match id {
        Some(id) => list[id] = schedule,
        None => list.push(schedule),
    }
    // `schedule_sort()`: by name, `strcmp()`.
    list.sort_by(|a, b| field(a, "name").as_bytes().cmp(field(b, "name").as_bytes()));
    put_schedules(visit.doc, list);
    Saved::Page {
        answer: json!({ "result": "saved", "location": "/firewall_schedule.php" }),
        write: Some(Write::Default),
        steps: vec![Step::configd("filter reload", &[])],
    }
}
