//! `www/system_advanced_misc.php`: System: Settings: Miscellaneous. The GET is the page's
//! `$pconfig` and the crypto and thermal modules this system has; the POST is its
//! validation and its writes (power modes, RAM disks, swap, beep), then its steps: the
//! resolver, cron, then powerd and the kernel through the configure helper.
//!
//! The modules are those whose `<name>.ko` is in `/boot/kernel`, read here directly as the
//! page's `file_exists()` does: it runs nothing, so no configd action is needed.

use ferrowall_model::{Element, Error};
use serde_json::{json, Map, Value};

use super::legacy::{isset, section, set, unset, Page, Saved, Step, Visit};
use super::legacy_util::{empty, list, text};
use super::system_advanced_admin::std_save_message;

pub const PAGE: Page = Page {
    name: "system_advanced_misc.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// `crypto_modules()`'s candidates, in its order.
const CRYPTO: [(&str, &str); 4] = [
    ("hifn", "Hifn 7751/7951/7811/7955/7956 Crypto Accelerator"),
    (
        "padlock",
        "Crypto and RNG in VIA C3, C7 and Eden Processors",
    ),
    ("qat", "Intel QuickAssist Technology"),
    ("safe", "SafeNet Crypto Accelerator"),
];

/// `thermal_modules()`'s candidates, in its order.
const THERMAL: [(&str, &str); 2] = [
    ("amdtemp", "AMD K8, K10 and K11 CPU on-die thermal sensor"),
    ("coretemp", "Intel Core* CPU on-die thermal sensor"),
];

/// The candidates whose module this system has, each with its description.
fn available(visit: &Visit, candidates: &[(&str, &str)]) -> Map<String, Value> {
    candidates
        .iter()
        .filter(|(name, _)| visit.state.kernel_dir.join(format!("{name}.ko")).exists())
        .map(|(name, descr)| ((*name).to_string(), json!(visit.catalog.gettext(descr))))
        .collect()
}

fn value(element: Option<&Element>, key: &str) -> Option<String> {
    element
        .and_then(|element| element.child(key))
        .map(Element::text)
}

fn filled(element: Option<&Element>, key: &str) -> Option<String> {
    value(element, key).filter(|value| !value.is_empty() && value != "0")
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let system = visit.doc.root.child("system");
    let isset_in = |key: &str| system.is_some_and(|system| isset(system, key));
    let mut p = Map::new();
    p.insert("powerd_enable".into(), json!(isset_in("powerd_enable")));
    let crypto: Vec<String> = filled(system, "crypto_hardware")
        .map(|value| value.split(',').map(String::from).collect())
        .unwrap_or_default();
    p.insert("crypto_hardware".into(), json!(crypto));
    p.insert(
        "thermal_hardware".into(),
        json!(filled(system, "thermal_hardware")),
    );
    p.insert("use_mfs_var".into(), json!(isset_in("use_mfs_var")));
    p.insert("max_mfs_var".into(), json!(value(system, "max_mfs_var")));
    p.insert("use_mfs_tmp".into(), json!(isset_in("use_mfs_tmp")));
    p.insert("max_mfs_tmp".into(), json!(value(system, "max_mfs_tmp")));
    p.insert("use_swap_file".into(), json!(isset_in("use_swap_file")));
    for key in [
        "powerd_ac_mode",
        "powerd_battery_mode",
        "powerd_normal_mode",
    ] {
        p.insert(
            key.into(),
            json!(filled(system, key).unwrap_or_else(|| "hadp".into())),
        );
    }
    p.insert("disablebeep".into(), json!(isset_in("disablebeep")));
    Ok(json!({
        "pconfig": p,
        "crypto_modules": available(visit, &CRYPTO),
        "thermal_modules": available(visit, &THERMAL),
    }))
}

/// A RAM disk's size: a percentage of memory, when one is given.
fn check_percentage(post: &Value, name: &str, visit: &Visit, errors: &mut Vec<String>) {
    let Some(given) = post.get(name) else {
        return;
    };
    let given = crate::php::string(given);
    if given.is_empty() {
        return;
    }
    match given.trim().parse::<f64>() {
        Ok(number) if number.is_finite() => {
            if !(0.0..=100.0).contains(&number) {
                errors.push(
                    visit
                        .catalog
                        .gettext("Memory usage percentage out of bounds.")
                        .into(),
                );
            }
        }
        _ => errors.push(
            visit
                .catalog
                .gettext("Memory usage percentage is not a number.")
                .into(),
        ),
    }
}

fn validate(visit: &Visit, post: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    let chosen = list(post, "crypto_hardware");
    if !chosen.is_empty() {
        // As the stock page checks it: the chosen names against the modules' descriptions,
        // refused only when every one is a description, so a name is never refused.
        let modules = available(visit, &CRYPTO);
        let descriptions: Vec<String> = modules.values().map(crate::php::string).collect();
        let matching = chosen
            .iter()
            .filter(|name| descriptions.contains(name))
            .count();
        if matching == chosen.len() {
            errors.push(
                visit
                    .catalog
                    .gettext("Please select a valid Cryptographic Accelerator.")
                    .into(),
            );
        }
    }
    check_percentage(post, "max_mfs_var", visit, &mut errors);
    check_percentage(post, "max_mfs_tmp", visit, &mut errors);
    let thermal = text(post, "thermal_hardware");
    if !empty(post.get("thermal_hardware")) && !available(visit, &THERMAL).contains_key(&thermal) {
        errors.push(
            visit
                .catalog
                .gettext("Please select a valid Thermal Hardware Sensor.")
                .into(),
        );
    }
    errors
}

/// `!empty($pconfig[$name])` sets `$system[$name]` to `value`, else unsets it.
fn flag(system: &mut Element, post: &Value, name: &str, value: &str) {
    if empty(post.get(name)) {
        unset(system, name);
    } else {
        set(system, name, value);
    }
}

/// `isset($pconfig[$name]) && $pconfig[$name] != ''` writes it trimmed, else unsets it.
fn size(system: &mut Element, post: &Value, name: &str) {
    match post.get(name).map(crate::php::string) {
        Some(given) if !given.is_empty() => set(system, name, given.trim()),
        _ => unset(system, name),
    }
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let errors = validate(visit, post);
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    let system = section(visit.doc, "system");
    flag(system, post, "powerd_enable", "1");
    for key in [
        "powerd_ac_mode",
        "powerd_battery_mode",
        "powerd_normal_mode",
    ] {
        set(system, key, &text(post, key));
    }
    let crypto = list(post, "crypto_hardware");
    if crypto.is_empty() {
        unset(system, "crypto_hardware");
    } else {
        set(system, "crypto_hardware", &crypto.join(","));
    }
    if empty(post.get("thermal_hardware")) {
        unset(system, "thermal_hardware");
    } else {
        set(system, "thermal_hardware", &text(post, "thermal_hardware"));
    }
    flag(system, post, "use_mfs_var", "1");
    size(system, post, "max_mfs_var");
    flag(system, post, "use_mfs_tmp", "1");
    size(system, post, "max_mfs_tmp");
    // The swap file's size, set explicitly by the page.
    flag(system, post, "use_swap_file", "2048");
    flag(system, post, "disablebeep", "1");
    let (message, args) = std_save_message(visit.doc);
    Saved::Done {
        message,
        args,
        steps: vec![
            Step::pluginctl("dns_reload"),
            Step::configd("cron restart", &[]),
            Step::configure("powerd"),
            Step::configure("kernel"),
        ],
        extra: Map::new(),
    }
}
