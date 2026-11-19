//! `infoAction()`: the product's name and version, every package (the repository's and the
//! installed ones, by name), the plugins (installed, offered, or configured but missing),
//! each with its tier, the changelogs newest first, and the product.

use ferrowall_model::strnatcasecmp;
use serde_json::{json, Map, Value};

use super::{answer, format_bytes_text};
use crate::mvc::router::{Call, Reply};
use crate::php;

const KEYS: [&str; 9] = [
    "name",
    "version",
    "comment",
    "flatsize",
    "locked",
    "automatic",
    "license",
    "repository",
    "origin",
];

/// `opnsense-version -nv`: the core's name and version, read from its version file as the
/// script reads them (reading runs nothing, so no configd action is needed).
fn version(state: &crate::AppState) -> [String; 2] {
    let core: Value = std::fs::read_to_string(&state.version_file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    let text = |key: &str| core.get(key).map(php::string).unwrap_or_default();
    let line = format!("{} {}", text("CORE_NAME"), text("CORE_VERSION"));
    let line = line.trim();
    let mut parts = line.split(' ');
    let mut next = || {
        parts
            .next()
            .filter(|part| !php::empty(Some(&json!(part))))
            .map_or_else(|| "unknown".to_string(), String::from)
    };
    [next(), next()]
}

fn lines(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.trim()
        .split('\n')
        .map(|line| line.split("|||").collect())
}

/// A package line as `infoAction()` reads it: empty values `N/A`, the size formatted.
fn package(fields: &[&str], na: &str) -> Map<String, Value> {
    KEYS.iter()
        .zip(fields)
        .map(|(key, value)| {
            let value = if php::empty(Some(&json!(value))) {
                na.to_string()
            } else if *key == "flatsize" {
                format_bytes_text(value)
            } else {
                (*value).to_string()
            };
            ((*key).to_string(), json!(value))
        })
        .collect()
}

fn text(record: &Map<String, Value>, key: &str) -> String {
    record.get(key).map(php::string).unwrap_or_default()
}

/// A stable `uasort()`/`uksort()` by `key`, as PHP 8 sorts.
fn sort_by_key(
    map: Map<String, Value>,
    key: impl Fn(&str, &Value) -> String,
) -> Vec<(String, Value)> {
    let mut entries: Vec<(usize, String, (String, Value))> = map
        .into_iter()
        .enumerate()
        .map(|(index, (name, value))| (index, key(&name, &value), (name, value)))
        .collect();
    crate::base::zend_sort::zend_sort(&mut entries, |(i, a, _), (j, b, _)| {
        strnatcasecmp(a, b).then(i.cmp(j))
    });
    entries.into_iter().map(|(_, _, entry)| entry).collect()
}

struct Lists {
    packages: Map<String, Value>,
    plugins: Map<String, Value>,
}

/// The remote then the local packages: a local one replaces the remote one where it stood,
/// marked provided; the `os-` ones are the plugins (a remote `-devel` one only on a
/// development product).
fn packages(remote: &str, local: &str, configured: &[String], devel: bool, na: &str) -> Lists {
    let mut lists = Lists {
        packages: Map::new(),
        plugins: Map::new(),
    };
    for (kind, listing) in [("remote", remote), ("local", local)] {
        for fields in lines(listing) {
            if fields.len() != KEYS.len() {
                continue;
            }
            let mut record = package(&fields, na);
            let name = text(&record, "name");
            let provided = kind == "remote" || lists.packages.contains_key(&name);
            record.insert("provided".into(), json!(if provided { "1" } else { "0" }));
            record.insert(
                "installed".into(),
                json!(if kind == "local" { "1" } else { "0" }),
            );
            let path = format!(
                "{}/{}",
                text(&record, "repository"),
                text(&record, "origin")
            );
            record.insert("path".into(), json!(path));
            let wanted = configured.iter().any(|plugin| php::loose_eq(&name, plugin))
                || php::loose_eq(&text(&record, "automatic"), "1");
            record.insert("configured".into(), json!(if wanted { "1" } else { "0" }));
            lists
                .packages
                .insert(name.clone(), Value::Object(record.clone()));
            let parts: Vec<&str> = name.split('-').collect();
            let offered = kind == "local" || devel || parts.last() != Some(&"devel");
            if parts.first() == Some(&"os") && offered {
                lists.plugins.insert(name, Value::Object(record));
            }
        }
    }
    lists
}

/// A configured plugin that is neither installed nor offered.
fn missing(name: &str, na: &str) -> Value {
    let mut record: Map<String, Value> = KEYS
        .iter()
        .map(|key| ((*key).to_string(), json!(na)))
        .collect();
    record.insert("path".into(), json!(na));
    record.insert("configured".into(), json!("1"));
    record.insert("installed".into(), json!("0"));
    record.insert("provided".into(), json!("0"));
    record.insert("name".into(), json!(name));
    Value::Object(record)
}

/// PHP's truthiness of a `'0'`/`'1'` string.
fn truthy(record: &Value, key: &str) -> bool {
    !php::empty(record.get(key))
}

fn plugins(
    mut plugins: Map<String, Value>,
    configured: &[String],
    tiers: &Map<String, Value>,
    na: &str,
) -> Vec<Value> {
    for name in configured {
        if !plugins.contains_key(name) {
            plugins.insert(name.clone(), missing(name, na));
        }
    }
    let ordered = sort_by_key(plugins, |_, plugin| {
        let first = if truthy(plugin, "configured") && !truthy(plugin, "installed") {
            "0"
        } else {
            "1"
        };
        let second = if truthy(plugin, "installed") {
            "0"
        } else {
            "1"
        };
        let name = plugin.get("name").map(php::string).unwrap_or_default();
        format!("{first}{second}{name}")
    });
    ordered
        .into_iter()
        .map(|(_, mut plugin)| {
            // The lowest tier, unless a trusted repository offers it.
            let mut tier = json!("4");
            let repository = plugin
                .get("repository")
                .map(php::string)
                .unwrap_or_default();
            let trusted = ["OPNsense", "SunnyValley"]
                .iter()
                .any(|name| php::loose_eq(&repository, name));
            if trusted
                && php::loose_eq(
                    &plugin.get("provided").map(php::string).unwrap_or_default(),
                    "1",
                )
            {
                let name = plugin.get("name").map(php::string).unwrap_or_default();
                tier = tiers.get(&name).cloned().unwrap_or(Value::Null);
            }
            if let Value::Object(record) = &mut plugin {
                record.insert("tier".into(), tier);
            }
            plugin
        })
        .collect()
}

fn development(version: &str) -> bool {
    let mut parts = version.splitn(3, '.');
    let numeric = |part: Option<&str>| {
        part.is_some_and(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    };
    let (major, minor) = (parts.next(), parts.next());
    numeric(major)
        && numeric(minor)
        && parts
            .next()
            .and_then(|rest| rest.bytes().next())
            .is_some_and(|byte| byte.is_ascii_alphabetic())
}

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// `date_parse()`'s year, month and day for the forms a changelog's date takes (`2026-07-30`,
/// `July 30, 2026`, `30 Jul 2026`, an RFC 2822 date); 0 where it finds none.
fn date_parse(date: &str) -> (i64, i64, i64) {
    let bytes = date.as_bytes();
    let mut tokens: Vec<(usize, usize)> = Vec::new();
    let mut start = None;
    for (at, byte) in bytes.iter().enumerate().chain([(bytes.len(), &b' ')]) {
        match (byte.is_ascii_alphanumeric(), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                tokens.push((from, at));
                start = None;
            }
            _ => {}
        }
    }
    let token = |(from, to): (usize, usize)| &date[from..to];
    let before = |from: usize| from.checked_sub(1).map(|at| bytes[at]);
    let after = |to: usize| bytes.get(to).copied();
    // ISO: three numbers joined by `-`.
    if let [first, second, third, ..] = tokens.as_slice() {
        if token(*first).len() == 4 && after(first.1) == Some(b'-') && after(second.1) == Some(b'-')
        {
            let number = |t| token(t).parse().unwrap_or(0);
            return (number(*first), number(*second), number(*third));
        }
    }
    let mut year = 0;
    let mut month = 0;
    let mut day = 0;
    for &(from, to) in &tokens {
        let word = token((from, to));
        let timed = before(from) == Some(b':') || after(to) == Some(b':');
        let signed = matches!(before(from), Some(b'+' | b'-'));
        if word.bytes().all(|b| b.is_ascii_digit()) {
            if word.len() == 4 && year == 0 && !signed && !timed {
                year = word.parse().unwrap_or(0);
            } else if word.len() <= 2 && day == 0 && !timed {
                day = word.parse().unwrap_or(0);
            }
        } else if month == 0 && word.len() >= 3 {
            let lower = word.to_ascii_lowercase();
            if let Some(index) = MONTHS.iter().position(|name| lower.starts_with(name)) {
                month = i64::try_from(index).unwrap_or(0) + 1;
            }
        }
    }
    (year, month, day)
}

/// The changelogs, development ones only on a development product, dates as ISO, newest
/// first.
fn changelogs(listed: &str, product_version: &str) -> Value {
    let decoded: Value = serde_json::from_str(listed.trim()).unwrap_or(Value::Null);
    let entries: Vec<Value> = match decoded {
        Value::Array(list) => list,
        Value::Object(map) => map.into_iter().map(|(_, entry)| entry).collect(),
        _ => return json!([]),
    };
    let devel = development(product_version);
    let mut kept: Vec<(usize, Value)> = entries
        .into_iter()
        .filter(|entry| {
            devel || !development(&entry.get("version").map(php::string).unwrap_or_default())
        })
        .map(|mut entry| {
            let date = entry.get("date").map(php::string).unwrap_or_default();
            let (year, month, day) = date_parse(&date);
            if let Value::Object(record) = &mut entry {
                record.insert(
                    "date".into(),
                    json!(format!("{year:04}-{month:02}-{day:02}")),
                );
            }
            entry
        })
        .enumerate()
        .collect();
    let date = |entry: &Value| entry.get("date").map(php::string).unwrap_or_default();
    crate::base::zend_sort::zend_sort(&mut kept, |(i, a), (j, b)| {
        date(b).cmp(&date(a)).then(i.cmp(j))
    });
    Value::Array(kept.into_iter().map(|(_, entry)| entry).collect())
}

fn tiers(text: &str) -> Map<String, Value> {
    lines(text)
        .filter(|fields| fields.len() == 3)
        .map(|fields| (fields[0].to_string(), json!(fields[2])))
        .collect()
}

pub(super) async fn info(call: Call) -> Reply {
    let state = &call.state;
    let configured: Vec<String> = ferrowall_model::Config::open(&state.config_path)
        .ok()
        .and_then(|config| {
            let text = config
                .document
                .root
                .child("system")?
                .child("firmware")?
                .child("plugins")?
                .text();
            (!php::empty(Some(&json!(text)))).then(|| text.split(',').map(String::from).collect())
        })
        .unwrap_or_default();
    let [product_id, product_version] = version(state);
    let devel = {
        let parts: Vec<&str> = product_id.split('-').collect();
        parts.len() == 2 && parts[1] == "devel"
    };
    let configd = &state.configd;
    let tiers = tiers(
        &configd
            .run_async("firmware tiers")
            .await
            .unwrap_or_default(),
    );
    let remote = configd
        .run_async("firmware remote")
        .await
        .unwrap_or_default();
    let local = configd
        .run_async("firmware local")
        .await
        .unwrap_or_default();
    let na = call.catalog.gettext("N/A");
    let lists = packages(&remote, &local, &configured, devel, na);
    let package: Vec<Value> = sort_by_key(lists.packages, |name, _| name.to_string())
        .into_iter()
        .map(|(_, record)| record)
        .collect();
    let plugin = plugins(lists.plugins, &configured, &tiers, na);
    let changelog = changelogs(
        &configd
            .run_async("firmware changelog list")
            .await
            .unwrap_or_default(),
        &product_version,
    );
    let product: Value = serde_json::from_str(
        configd
            .run_async("firmware product")
            .await
            .unwrap_or_default()
            .trim(),
    )
    .ok()
    .filter(|product: &Value| !product.is_null() && product != &json!([]))
    .unwrap_or_else(|| json!([]));
    answer(json!({
        "product_id": product_id,
        "product_version": product_version,
        "package": package,
        "plugin": plugin,
        "changelog": changelog,
        "product": product,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changelog_dates_read_as_date_parse_reads_them() {
        assert_eq!(date_parse("2026-07-30"), (2026, 7, 30));
        assert_eq!(date_parse("July 30, 2026"), (2026, 7, 30));
        assert_eq!(
            date_parse("Thu, 27 Nov 2026 10:00:00 +0100"),
            (2026, 11, 27)
        );
        assert_eq!(date_parse("nothing"), (0, 0, 0));
    }

    #[test]
    fn a_development_version_has_a_letter_after_the_minor() {
        assert!(development("27.1.a"));
        assert!(!development("26.7"));
        assert!(!development("26.7.1"));
    }
}
