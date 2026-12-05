//! `www/services_ntpd.php`: Services: Network Time: General. The GET is the page's
//! `$pconfig`: the stored switches as they are (five of them stored inverted, `kod`,
//! `limited`, `nomodify`, `nopeer` and `notrap`, a "1" when unticked; `query` shown as
//! `noquery`), the leap-second table decoded, the listen interfaces, and the server rows from
//! `system/timeservers` with their prefer, pool, iburst and do-not-use lists (a
//! `*.pool.ntp.org` host is always a pool), with the interfaces the page offers. The POST is
//! the page's checks in its order, its writes in its order (new keys after the stored ones,
//! as PHP's config array writes them back), and `service restart ntpd` and `cron restart`.
//! The server rows are space-joined as posted, so a blank row between two leaves a double
//! space (upstream-php-bugs.md); no rows at all removes `system/timeservers`, which turns
//! NTP off. A leap-second file is read in the browser and posted as `leapfile` (its text),
//! replacing the table. A post PHP stops at with a TypeError (a server list that isn't a
//! list, say) saves nothing and answers no message, as the stock page shows a blank page.

use base64::Engine;
use ferrowall_model::interfaces_inc::get_configured_interface_with_descr;
use ferrowall_model::{Element, Error};
use serde_json::{json, Value};

use super::legacy::{section, set, set_list, unset, Page, Saved, Step, Visit, Write};
use super::legacy_util::{above, below, empty, text};

pub const PAGE: Page = Page {
    name: "services_ntpd.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// `$copy_fields`, in the page's order (the order new keys are written in).
const COPY_FIELDS: [&str; 18] = [
    "clientmode",
    "clockstats",
    "interface",
    "kod",
    "leapsec",
    "limited",
    "logpeer",
    "logsys",
    "loopstats",
    "maxclock",
    "nomodify",
    "nopeer",
    "query",
    "noserve",
    "notrap",
    "orphan",
    "peerstats",
    "statsgraph",
];

/// The switches stored inverted: a "1" when unticked.
const INVERTED: [&str; 5] = ["kod", "limited", "nomodify", "nopeer", "notrap"];

/// The server rows' lists, by their `timeservers_*` name and their `<ntpd>` key.
const LISTS: [&str; 4] = ["noselect", "prefer", "iburst", "ispool"];

/// `explode($separator, $text)` of a value `!empty()` checked: none for an empty one.
fn exploded(text: &str, separator: char) -> Vec<String> {
    if crate::php::empty_text(text) {
        Vec::new()
    } else {
        text.split(separator).map(String::from).collect()
    }
}

/// `preg_match("/\.pool\.ntp\.org$/", $host)`.
pub(crate) fn is_static_pool(host: &str) -> bool {
    host.strip_suffix('\n')
        .unwrap_or(host)
        .ends_with(".pool.ntp.org")
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let ntpd = visit.doc.root.child("ntpd");
    let stored = |key: &str| {
        ntpd.and_then(|section| section.child(key))
            .map(Element::text)
            .unwrap_or_default()
    };
    let mut pconfig = serde_json::Map::new();
    for field in COPY_FIELDS {
        pconfig.insert(field.into(), json!(stored(field)));
    }
    pconfig.insert(
        "noquery".into(),
        json!(crate::php::empty_text(&stored("query"))),
    );
    // base64_decode(chunk_split()): the line breaks it adds are skipped again.
    let leapsec = crate::php::base64_decode(&stored("leapsec")).unwrap_or_default();
    pconfig.insert("leapsec".into(), json!(String::from_utf8_lossy(&leapsec)));
    pconfig.insert(
        "interface".into(),
        json!(exploded(&stored("interface"), ',')),
    );
    pconfig.insert("custom_options".into(), json!(stored("custom_options")));
    let timeservers = visit
        .doc
        .root
        .child("system")
        .and_then(|system| system.child("timeservers"))
        .map(Element::text)
        .unwrap_or_default();
    let mut hosts = Vec::new();
    let mut lists: Vec<Vec<String>> = vec![Vec::new(); LISTS.len()];
    if !crate::php::empty_text(&timeservers) {
        for (at, key) in LISTS.iter().enumerate() {
            lists[at] = exploded(&stored(key), ' ');
        }
        hosts = timeservers.split(' ').map(String::from).collect();
        let pools = &mut lists[3];
        for host in &hosts {
            if is_static_pool(host) && !pools.contains(host) {
                pools.push(host.clone());
            }
        }
    }
    pconfig.insert("timeservers_host".into(), json!(hosts));
    for (key, list) in LISTS.iter().zip(lists) {
        pconfig.insert(format!("timeservers_{key}"), json!(list));
    }
    let interfaces: Vec<Value> = get_configured_interface_with_descr(visit.doc)
        .into_iter()
        .map(|(name, descr)| json!([name, descr]))
        .collect();
    Ok(json!({"pconfig": pconfig, "interfaces": interfaces}))
}

/// `$a_ntpd[$key] = $value` for a posted value: text as it is, `true` as "1", a list as one
/// element per item.
fn assign(ntpd: &mut Element, key: &str, value: &Value) {
    match value {
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(crate::php::string).collect();
            set_list(ntpd, key, &items);
        }
        Value::Object(items) => {
            let items: Vec<String> = items.values().map(crate::php::string).collect();
            set_list(ntpd, key, &items);
        }
        other => set(ntpd, key, &crate::php::string(other)),
    }
}

/// `implode($separator, $value)`: PHP's TypeError (`None`) unless it is a list.
fn implode(value: Option<&Value>, separator: &str) -> Option<String> {
    let items: Vec<String> = match value? {
        Value::Array(items) => items.iter().map(crate::php::string).collect(),
        Value::Object(items) => items.values().map(crate::php::string).collect(),
        _ => return None,
    };
    Some(items.join(separator))
}

/// What PHP's `trim()` takes off.
fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
}

/// The page's own range check: set, and below `low`, above `high` or not a number.
fn out_of_range(post: &Value, name: &str, low: i64, high: i64) -> bool {
    if empty(post.get(name)) {
        return false;
    }
    let value = text(post, name);
    below(&value, low) || above(&value, high) || !ferrowall_model::is_numeric(&value)
}

fn validate(visit: &Visit, post: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    if out_of_range(post, "orphan", 0, 15) {
        errors.push(
            visit
                .catalog
                .gettext("Orphan mode must be a value between 0..15")
                .to_string(),
        );
    }
    // The page checks the number first here, which comes to the same.
    if out_of_range(post, "maxclock", 2, 99) {
        errors.push(
            visit
                .catalog
                .gettext("Maxclock value must be a value between 2..99")
                .to_string(),
        );
    }
    let previous = visit
        .doc
        .root
        .child("ntpd")
        .and_then(|ntpd| ntpd.child("custom_options"))
        .map(Element::text)
        .filter(|text| !crate::php::empty_text(text))
        .unwrap_or_default();
    let changed = match post.get("custom_options") {
        Some(Value::Array(_) | Value::Object(_)) => true,
        posted => !crate::php::loose_eq(
            &previous,
            &posted
                .map(crate::php::string)
                .unwrap_or_default()
                .replace("\r\n", "\n"),
        ),
    };
    // userIsAdmin(): the page-all privilege.
    if changed
        && !visit
            .state
            .acl()
            .has_privilege(visit.doc, visit.user, "page-all", visit.remote)
    {
        errors.push(visit.catalog.gettext("Advanced options may only be edited by system administrators due to the increased possibility of privilege escalation.").to_string());
    }
    errors
}

/// Where PHP stops with a TypeError before `write_config()`: nothing saved, no message.
fn type_error() -> Saved {
    Saved::Page {
        answer: json!({"result": "failed", "input_errors": []}),
        write: None,
        steps: Vec::new(),
    }
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let errors = validate(visit, post);
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    let mut pconfig = post.as_object().cloned().unwrap_or_default();
    for field in INVERTED {
        let unticked = empty(pconfig.get(field));
        pconfig.insert(field.into(), json!(unticked));
    }
    pconfig.insert("query".into(), json!(empty(pconfig.get("noquery"))));
    let pconfig = Value::Object(pconfig);
    let Some(hosts) = implode(pconfig.get("timeservers_host"), " ") else {
        return type_error();
    };
    let mut joined = Vec::new();
    for key in LISTS {
        let value = pconfig.get(format!("timeservers_{key}").as_str());
        if empty(value) {
            joined.push(None);
        } else {
            match implode(value, " ") {
                Some(list) => joined.push(Some(trim(&list).to_string())),
                None => return type_error(),
            }
        }
    }
    let interface = if empty(pconfig.get("interface")) {
        None
    } else {
        match implode(pconfig.get("interface"), ",") {
            Some(list) => Some(list),
            None => return type_error(),
        }
    };
    let leapsec_text = match pconfig.get("leapsec") {
        Some(value) if !empty(Some(value)) => match value {
            Value::Array(_) | Value::Object(_) => return type_error(),
            other => Some(crate::php::string(other)),
        },
        _ => None,
    };
    let ntpd = section(visit.doc, "ntpd");
    for field in COPY_FIELDS {
        match pconfig.get(field) {
            Some(value) if !empty(Some(value)) => assign(ntpd, field, value),
            _ => unset(ntpd, field),
        }
    }
    for (key, list) in LISTS.iter().zip(&joined) {
        match list {
            Some(list) if !crate::php::empty_text(list) => set(ntpd, key, list),
            _ => unset(ntpd, key),
        }
    }
    match &interface {
        Some(list) if !crate::php::empty_text(list) => set(ntpd, "interface", list),
        _ => unset(ntpd, "interface"),
    }
    let engine = base64::engine::general_purpose::STANDARD;
    match &leapsec_text {
        Some(table) => set(ntpd, "leapsec", &engine.encode(table)),
        None => unset(ntpd, "leapsec"),
    }
    match pconfig.get("custom_options") {
        Some(value) if !empty(Some(value)) => match value {
            Value::Array(items) => {
                let items: Vec<String> = items
                    .iter()
                    .map(|item| crate::php::string(item).replace("\r\n", "\n"))
                    .collect();
                set_list(ntpd, "custom_options", &items);
            }
            other => set(
                ntpd,
                "custom_options",
                &crate::php::string(other).replace("\r\n", "\n"),
            ),
        },
        _ => unset(ntpd, "custom_options"),
    }
    // A leap-second file, read in the browser: its text, whatever the table said.
    if let Some(Value::String(file)) = pconfig.get("leapfile") {
        set(ntpd, "leapsec", &engine.encode(file));
    }
    let system = section(visit.doc, "system");
    let hosts = trim(&hosts);
    if crate::php::empty_text(hosts) {
        unset(system, "timeservers");
    } else {
        set(system, "timeservers", hosts);
    }
    Saved::Page {
        answer: json!({"result": "saved"}),
        write: Some(Write::Described("Updated NTP Server Settings".into())),
        steps: vec![
            Step::configd("service restart ntpd", &[]),
            Step::configd("cron restart", &[]),
        ],
    }
}
