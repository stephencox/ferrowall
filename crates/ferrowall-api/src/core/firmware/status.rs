//! `statusAction()`: the last update check (`firmware product`'s `product_check`), with
//! every package it would change by name, the sets an upgrade would install, the download
//! size, and the message the page shows for it.

use ferrowall_model::gettext::Catalog;
use ferrowall_model::{sprintf, strnatcasecmp};
use hyper::Method;
use serde_json::{json, Map, Value};

use super::{answer, format_bytes, object};
use crate::mvc::router::{Call, Reply};
use crate::php;

/// `uksort($sorted, 'strnatcasecmp')`, stable as PHP 8's sorts are.
fn sorted(map: Map<String, Value>) -> Map<String, Value> {
    let mut entries: Vec<(usize, (String, Value))> = map.into_iter().enumerate().collect();
    crate::base::zend_sort::zend_sort(&mut entries, |(i, (a, _)), (j, (b, _))| {
        strnatcasecmp(a, b).then(i.cmp(j))
    });
    entries.into_iter().map(|(_, entry)| entry).collect()
}

fn field(record: &Value, key: &str) -> Value {
    record.get(key).cloned().unwrap_or(Value::Null)
}

/// `empty($value[$key]) ? gettext('N/A') : $value[$key]`.
fn or_na(record: &Value, key: &str, na: &str) -> Value {
    if php::empty(record.get(key)) {
        json!(na)
    } else {
        field(record, key)
    }
}

/// Each package of `$pkg_type`, as the switch in `statusAction()` lists it.
fn listed(kind: &str, value: &Value, catalog: &Catalog) -> Option<Map<String, Value>> {
    let na = catalog.gettext("N/A");
    let pairs: Vec<(&str, Value)> = match kind {
        "downgrade_packages" => vec![
            ("reason", json!(catalog.gettext("downgrade"))),
            ("old", field(value, "current_version")),
            ("new", field(value, "new_version")),
            ("name", field(value, "name")),
            ("repository", field(value, "repository")),
        ],
        "new_packages" => vec![
            ("new", field(value, "version")),
            ("reason", json!(catalog.gettext("new"))),
            ("name", field(value, "name")),
            ("repository", field(value, "repository")),
            ("old", json!(na)),
        ],
        "reinstall_packages" => vec![
            ("reason", json!(catalog.gettext("reinstall"))),
            ("new", field(value, "version")),
            ("old", field(value, "version")),
            ("repository", field(value, "repository")),
            ("name", field(value, "name")),
        ],
        "remove_packages" => vec![
            ("reason", json!(catalog.gettext("obsolete"))),
            ("new", json!(na)),
            ("old", field(value, "version")),
            ("name", field(value, "name")),
            ("repository", field(value, "repository")),
        ],
        "upgrade_packages" => upgrade(value, catalog),
        _ => return None,
    };
    Some(
        pairs
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

fn upgrade(value: &Value, catalog: &Catalog) -> Vec<(&'static str, Value)> {
    vec![
        ("reason", json!(catalog.gettext("upgrade"))),
        (
            "old",
            or_na(value, "current_version", catalog.gettext("N/A")),
        ),
        ("new", field(value, "new_version")),
        ("repository", field(value, "repository")),
        ("name", field(value, "name")),
    ]
}

fn records(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(list)) => list.clone(),
        Some(Value::Object(map)) => map.values().cloned().collect(),
        _ => Vec::new(),
    }
}

/// `!empty($size) && is_numeric($size)`: the number it adds.
fn numeric(value: Option<&Value>) -> f64 {
    if php::empty(value) {
        return 0.0;
    }
    match value {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        Some(Value::String(text)) => text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
            .unwrap_or(0.0),
        _ => 0.0,
    }
}

/// `preg_match('/\s*(\d+)\s*([a-z])/i', $size)`: the first number followed by a unit letter.
fn sized(text: &str) -> Option<(f64, u8)> {
    let bytes = text.as_bytes();
    (0..bytes.len()).find_map(|start| {
        let mut at = start;
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        let digits = at;
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        if at == digits {
            return None;
        }
        let number: f64 = text[digits..at].parse().ok()?;
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        let unit = *bytes.get(at)?;
        unit.is_ascii_alphabetic()
            .then(|| (number, unit.to_ascii_lowercase()))
    })
}

/// The download size: each comma-separated `<number><unit>` in binary units.
/// The update's size: every listed package's numeric size, of every kind (26.7.11), and
/// the numbers of `download_size`.
fn update_size(response: &Map<String, Value>) -> f64 {
    let packages: f64 = [
        "new_packages",
        "reinstall_packages",
        "upgrade_packages",
        "downgrade_packages",
        "remove_packages",
    ]
    .iter()
    .flat_map(|kind| records(response.get(*kind)))
    .map(|listing| numeric(listing.get("size")))
    .sum();
    let download_size = if php::empty(response.get("download_size")) {
        "0".to_string()
    } else {
        php::string(&response["download_size"])
    };
    packages + download(&download_size)
}

fn download(size: &str) -> f64 {
    size.split(',')
        .filter_map(sized)
        .map(|(number, unit)| {
            let power = match unit {
                b'p' => 5,
                b't' => 4,
                b'g' => 3,
                b'm' => 2,
                b'k' => 1,
                _ => 0,
            };
            1024f64.powi(power) * number
        })
        .sum()
}

pub(super) async fn status(call: Call) -> Reply {
    let configd = &call.state.configd;
    if call.method == Method::POST {
        // A synchronous check before the result is read.
        let _ = configd.run_async("firmware probe").await;
    }
    let product = configd
        .run_async("firmware product")
        .await
        .unwrap_or_default();
    let product: Value = serde_json::from_str(product.trim()).unwrap_or(Value::Null);
    answer(respond(&call.catalog, product))
}

/// `$value == null`: null, or an empty array.
fn is_null(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::Array(list)) => list.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
        Some(Value::Bool(flag)) => !flag,
        Some(Value::String(text)) => text.is_empty(),
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
    }
}

fn respond(catalog: &Catalog, product: Value) -> Value {
    if is_null(Some(&product)) {
        return json!({
            "status_msg": catalog.gettext("Firmware status check was aborted internally. Please try again."),
            "status": "error",
        });
    }
    if is_null(product.get("product_check")) {
        return json!({
            "product": product,
            "status_msg": catalog.gettext("Firmware status requires to check for update first to provide more information."),
            "status": "none",
        });
    }
    let mut response = match product.get("product_check") {
        Some(Value::Object(check)) => check.clone(),
        _ => Map::new(),
    };
    response.insert("product".into(), product.clone());
    let update_size = update_size(&response);
    let mut packages = Map::new();
    for kind in [
        "new_packages",
        "reinstall_packages",
        "upgrade_packages",
        "downgrade_packages",
        "remove_packages",
    ] {
        for value in records(response.get(kind)) {
            if let Some(entry) = listed(kind, &value, catalog) {
                packages.insert(php::string(&field(&value, "name")), Value::Object(entry));
            }
        }
    }
    let packages = sorted(packages);
    let mut active_count = packages.len();
    response.insert("all_packages".into(), object(packages));
    let mut active_size = update_size;
    let mut active_status = "update";
    let mut upgrade_size = 0.0;
    let mut sets = Map::new();
    for value in records(response.get("upgrade_sets")) {
        upgrade_size += numeric(value.get("size"));
        let entry: Map<String, Value> = upgrade(&value, catalog)
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect();
        sets.insert(php::string(&field(&value, "name")), Value::Object(entry));
    }
    let sets = sorted(sets);
    let set_count = sets.len();
    response.insert("all_sets".into(), object(sets));
    if active_count == 0 {
        active_count = set_count;
        active_size = upgrade_size;
        active_status = "upgrade";
    }
    let (message, status) = message(
        catalog,
        &response,
        &product,
        active_count,
        active_size,
        active_status,
    );
    if status == "update" || status == "upgrade" {
        response.insert("status_msg".into(), json!(message));
        let reboot = match status {
            "update" => "needs_reboot",
            _ => "upgrade_needs_reboot",
        };
        let reboots = response
            .get(reboot)
            .is_some_and(|value| php::loose_eq(&php::string(value), "1"));
        let mut text = message;
        if reboots {
            text = format!(
                "{text} {}",
                catalog.gettext("This update requires a reboot.")
            );
        }
        response.insert("status_msg".into(), json!(text));
        response.insert(
            "status_reboot".into(),
            json!(if reboots { "1" } else { "0" }),
        );
    } else {
        response.insert("status_msg".into(), json!(message));
    }
    response.insert("status".into(), json!(status));
    Value::Object(response)
}

/// The connection and repository errors in PHP's order, then the update count.
fn message(
    catalog: &Catalog,
    response: &Map<String, Value>,
    product: &Value,
    count: usize,
    size: f64,
    active: &'static str,
) -> (String, &'static str) {
    let is = |key: &str, value: &str| {
        response
            .get(key)
            .is_some_and(|found| php::loose_eq(&php::string(found), value))
    };
    let has = |key: &str| response.contains_key(key);
    let text = |msgid: &str| catalog.gettext(msgid).to_string();
    let subscription = product
        .get("product_mirror")
        .is_some_and(|mirror| php::string(mirror).contains("${SUBSCRIPTION}"));
    let error = |message: String| (message, "error");
    if is("connection", "unresolved") {
        return error(text("No address record found for the selected mirror."));
    }
    if is("connection", "unauthenticated") {
        return error(text("Could not authenticate the selected mirror."));
    }
    if is("connection", "misconfigured") {
        return error(text("The current package configuration is invalid."));
    }
    if has("connection") && !is("connection", "ok") {
        return error(text(
            "An error occurred while connecting to the selected mirror.",
        ));
    }
    if is("repository", "untrusted") {
        return error(text("Could not verify the repository fingerprint."));
    }
    if is("repository", "forbidden") {
        return error(if subscription {
            text("The provided subscription is either invalid or expired. Please make sure the input is correct. Otherwise contact sales or visit the online shop to obtain a valid one.")
        } else {
            text("The repository did not grant access.")
        });
    }
    if is("repository", "revoked") {
        return error(text("The repository fingerprint has been revoked."));
    }
    if is("repository", "unsigned") {
        return error(text("The repository has no fingerprint."));
    }
    if is("repository", "incomplete") {
        let target = response
            .get("product_target")
            .map(php::string)
            .unwrap_or_default();
        return error(sprintf(
            catalog.gettext("The release type \"%s\" is not available on this repository."),
            &[&target],
        ));
    }
    if has("repository") && !is("repository", "ok") {
        return error(if subscription {
            let name = product
                .get("product_name")
                .map(php::string)
                .unwrap_or_default();
            let abi = response
                .get("product_abi")
                .map(php::string)
                .unwrap_or_default();
            sprintf(
                catalog.gettext("The matching %s %s series does not yet exist. Images are available to switch this installation to the latest business edition."),
                &[&name, &abi],
            )
        } else {
            text("Could not find the repository on the selected mirror.")
        });
    }
    if count == 0 {
        return (
            text("There are no updates available on the selected mirror."),
            "none",
        );
    }
    let msgid = if count == 1 {
        "There is %s update available, total download size is %s."
    } else {
        "There are %s updates available, total download size is %s."
    };
    (
        sprintf(
            catalog.gettext(msgid),
            &[&count.to_string(), &format_bytes(size)],
        ),
        active,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_update_size_counts_every_package_kind_and_the_download() {
        // 26.7.11: each package of every kind with a numeric size counts, not only upgrades.
        let response = serde_json::json!({
            "new_packages": [{"name": "a", "size": 100}],
            "reinstall_packages": [{"name": "b", "size": "50"}],
            "upgrade_packages": [{"name": "c", "size": 25}],
            "downgrade_packages": [{"name": "d", "size": 5}],
            "remove_packages": [{"name": "e", "size": "x"}],
            "download_size": "1 KiB",
        });
        assert_eq!(update_size(response.as_object().unwrap()), 1204.0);
    }

    #[test]
    fn the_download_size_reads_each_number_and_unit() {
        assert_eq!(
            download("12MiB, 300 KiB, 2 G"),
            12.0 * 1_048_576.0 + 300.0 * 1024.0 + 2.0 * 1_073_741_824.0
        );
        assert_eq!(download("0"), 0.0);
        assert_eq!(download("1.5 MiB"), 5.0 * 1_048_576.0);
        assert_eq!(download("500"), 0.0);
    }
}
