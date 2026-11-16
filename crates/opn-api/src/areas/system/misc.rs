//! System: Settings: Miscellaneous, the legacy `system_advanced_misc.php`.
//!
//! `GET /api/core/system_advanced_misc/get` is the page load (`pconfig` and
//! the crypto/thermal modules present in /boot/kernel) and
//! `POST /api/core/system_advanced_misc/set` the form post. A save writes
//! what PHP writes and then runs what PHP runs: `system_resolver_configure()`
//! (`dns reload`), `system_cron_configure()` (`cron restart`),
//! `system_powerd_configure()` (stop powerd, start it with the three modes
//! when enabled) and `system_kernel_configure()` (kldload the base modules
//! plus the selected crypto and thermal modules, then /dev/pf permissions).

use axum::response::Response;
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::general::SAVED;
use super::legacy::{self, child_text, flag, isset, list, php_empty, put, put_or_remove, text};
use super::{configd_text, reply, Request};
use crate::App;

const CRYPTO: [(&str, &str); 4] = [
    ("hifn", "Hifn 7751/7951/7811/7955/7956 Crypto Accelerator"),
    ("padlock", "Crypto and RNG in VIA C3, C7 and Eden Processors"),
    ("qat", "Intel QuickAssist Technology"),
    ("safe", "SafeNet Crypto Accelerator"),
];
const THERMAL: [(&str, &str); 2] = [("amdtemp", "AMD K8, K10 and K11 CPU on-die thermal sensor"), ("coretemp", "Intel Core* CPU on-die thermal sensor")];
const BASE_MODULES: [&str; 12] = ["carp", "if_bridge", "if_enc", "if_gif", "if_gre", "if_lagg", "if_tap", "if_tun", "if_vlan", "pf", "pflog", "pfsync"];
pub const POWER_MODES: [(&str, &str); 4] = [("hadp", "Hiadaptive"), ("adp", "Adaptive"), ("min", "Minimum"), ("max", "Maximum")];

/// `crypto_modules()` / `thermal_modules()`: the modules with a `/boot/kernel/<name>.ko`.
fn available(modules: &[(&'static str, &'static str)], exists: &(dyn Fn(&str) -> bool + Sync)) -> Vec<(&'static str, &'static str)> {
    modules.iter().copied().filter(|(name, _)| exists(name)).collect()
}

fn kernel_module(name: &str) -> bool {
    std::path::Path::new(&format!("/boot/kernel/{name}.ko")).exists()
}

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if (request.module, request.controller) != ("core", "system_advanced_misc") {
        return None;
    }
    let value = match request.action {
        "get" => get(app, &kernel_module),
        "set" if !request.is_get => {
            let body = request.body.cloned().unwrap_or(Value::Null);
            set(app, &body, &kernel_module).await
        }
        "set" => json!({"result": "failed"}),
        _ => return None,
    };
    Some(reply(value))
}

fn system(document: &Document) -> Option<&Element> {
    document.root.child("system")
}

fn get(app: &App, exists: &(dyn Fn(&str) -> bool + Sync)) -> Value {
    let Ok(document) = crate::load_config(app) else { return json!({"result": "failed"}) };
    let sys = system(&document);
    let mut p = Map::new();
    p.insert("powerd_enable".into(), json!(isset(sys, "powerd_enable")));
    p.insert("crypto_hardware".into(), json!(child_text(sys, "crypto_hardware").filter(|text| !text.is_empty()).map(|text| text.split(',').map(str::to_string).collect::<Vec<_>>()).unwrap_or_default()));
    p.insert("thermal_hardware".into(), json!(child_text(sys, "thermal_hardware").filter(|text| !text.is_empty())));
    p.insert("use_mfs_var".into(), json!(isset(sys, "use_mfs_var")));
    p.insert("max_mfs_var".into(), json!(child_text(sys, "max_mfs_var")));
    p.insert("use_mfs_tmp".into(), json!(isset(sys, "use_mfs_tmp")));
    p.insert("max_mfs_tmp".into(), json!(child_text(sys, "max_mfs_tmp")));
    p.insert("use_swap_file".into(), json!(isset(sys, "use_swap_file")));
    for mode in ["powerd_ac_mode", "powerd_battery_mode", "powerd_normal_mode"] {
        p.insert(mode.into(), json!(child_text(sys, mode).filter(|text| !text.is_empty()).unwrap_or_else(|| "hadp".into())));
    }
    p.insert("disablebeep".into(), json!(isset(sys, "disablebeep")));
    let pairs = |list: Vec<(&str, &str)>| list.into_iter().map(|(name, descr)| json!([name, format!("{descr} ({name})")])).collect::<Vec<_>>();
    json!({
        "pconfig": p,
        "options": {
            "crypto_hardware": pairs(available(&CRYPTO, exists)),
            "thermal_hardware": pairs(available(&THERMAL, exists)),
            "power_modes": POWER_MODES.iter().map(|(key, label)| json!([key, label])).collect::<Vec<_>>(),
        },
    })
}

fn validate(body: &Value, exists: &(dyn Fn(&str) -> bool + Sync)) -> Vec<String> {
    let mut errors = Vec::new();
    let crypto = list(body, "crypto_hardware");
    if !crypto.is_empty() {
        // PHP intersects the posted names with the module descriptions.
        let descriptions: Vec<&str> = available(&CRYPTO, exists).into_iter().map(|(_, descr)| descr).collect();
        let hits = crypto.iter().filter(|name| descriptions.contains(&name.as_str())).count();
        if hits == crypto.len() {
            errors.push("Please select a valid Cryptographic Accelerator.".into());
        }
    }
    for key in ["max_mfs_var", "max_mfs_tmp"] {
        let value = text(body, key);
        if body.get(key).is_some_and(|value| !value.is_null()) && !value.is_empty() {
            if !legacy::is_numeric(&value) {
                errors.push("Memory usage percentage is not a number.".into());
            } else if value.trim().parse::<f64>().is_ok_and(|percent| !(0.0..=100.0).contains(&percent)) {
                errors.push("Memory usage percentage out of bounds.".into());
            }
        }
    }
    let thermal = text(body, "thermal_hardware");
    if !php_empty(body.get("thermal_hardware")) && !available(&THERMAL, exists).iter().any(|(name, _)| *name == thermal) {
        errors.push("Please select a valid Thermal Hardware Sensor.".into());
    }
    errors
}

fn write(document: &mut Document, body: &Value) {
    let set = |name: &str| !php_empty(body.get(name));
    let sys = document.root.child_mut("system");
    flag(sys, "powerd_enable", set("powerd_enable"));
    for mode in ["powerd_ac_mode", "powerd_battery_mode", "powerd_normal_mode"] {
        put(sys, mode, &text(body, mode));
    }
    let crypto = list(body, "crypto_hardware");
    put_or_remove(sys, "crypto_hardware", &crypto.join(","), !crypto.is_empty());
    put_or_remove(sys, "thermal_hardware", &text(body, "thermal_hardware"), set("thermal_hardware"));
    flag(sys, "use_mfs_var", set("use_mfs_var"));
    let posted = |name: &str| body.get(name).is_some_and(|value| !value.is_null()) && !text(body, name).is_empty();
    put_or_remove(sys, "max_mfs_var", text(body, "max_mfs_var").trim(), posted("max_mfs_var"));
    flag(sys, "use_mfs_tmp", set("use_mfs_tmp"));
    put_or_remove(sys, "max_mfs_tmp", text(body, "max_mfs_tmp").trim(), posted("max_mfs_tmp"));
    // set explicit value here in case we want to make it flexible
    put_or_remove(sys, "use_swap_file", "2048", set("use_swap_file"));
    flag(sys, "disablebeep", set("disablebeep"));
}

async fn set(app: &App, body: &Value, exists: &(dyn Fn(&str) -> bool + Sync)) -> Value {
    let saved = {
        let _guard = app.inner.gate.lock().expect("lock");
        let Ok(mut document) = crate::load_config(app) else { return json!({"result": "failed"}) };
        let errors = validate(body, exists);
        if !errors.is_empty() {
            return json!({"result": "failed", "input_errors": errors});
        }
        write(&mut document, body);
        if let Err(message) = crate::store_config(app, &document) {
            return json!({"result": "failed", "input_errors": [message]});
        }
        document
    };
    let sys = system(&saved);
    configd_text(app, "dns reload").await;
    configd_text(app, "cron restart").await;
    // system_powerd_configure()
    legacy::exec("/bin/pkill", &["-x", "powerd"]);
    if isset(sys, "powerd_enable") {
        let mode = |name: &str| child_text(sys, name).filter(|text| !text.is_empty()).unwrap_or_else(|| "hadp".into());
        legacy::exec("/usr/sbin/powerd", &["-b", &mode("powerd_battery_mode"), "-a", &mode("powerd_ac_mode"), "-n", &mode("powerd_normal_mode")]);
    }
    // system_kernel_configure()
    let mut modules: Vec<String> = BASE_MODULES.iter().map(|name| name.to_string()).collect();
    if let Some(crypto) = child_text(sys, "crypto_hardware").filter(|text| !text.is_empty()) {
        modules.extend(crypto.split(',').map(str::to_string));
    }
    if let Some(thermal) = child_text(sys, "thermal_hardware").filter(|text| !text.is_empty()) {
        modules.push(thermal);
    }
    for module in &modules {
        legacy::exec("/sbin/kldload", &[module]);
    }
    legacy::exec("/usr/bin/chgrp", &["proxy", "/dev/pf"]);
    legacy::exec("/bin/chmod", &["0660", "/dev/pf"]);
    json!({"result": "saved", "savemsg": SAVED})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{fake_configd, send};

    const CONFIG: &str = "<opnsense><system><hostname>labgate</hostname><powerd_ac_mode>hadp</powerd_ac_mode><powerd_battery_mode>hadp</powerd_battery_mode><powerd_normal_mode>hadp</powerd_normal_mode></system></opnsense>";

    fn present(name: &str) -> bool {
        matches!(name, "qat" | "coretemp")
    }

    #[tokio::test]
    async fn get_lists_present_modules_and_defaults() {
        let (app, dir) = super::super::testing::app_with(CONFIG, std::env::temp_dir().join("opn-no-configd.sock"));
        let page = get(&app, &present);
        assert_eq!(page["pconfig"]["powerd_enable"], false);
        assert_eq!(page["pconfig"]["crypto_hardware"], json!([]));
        assert_eq!(page["pconfig"]["thermal_hardware"], Value::Null);
        assert_eq!(page["pconfig"]["powerd_normal_mode"], "hadp");
        assert_eq!(page["options"]["crypto_hardware"], json!([["qat", "Intel QuickAssist Technology (qat)"]]));
        assert_eq!(page["options"]["thermal_hardware"], json!([["coretemp", "Intel Core* CPU on-die thermal sensor (coretemp)"]]));
        let routed = send(&app, "GET", "/api/core/system_advanced_misc/get", "").await;
        assert_eq!(routed["pconfig"]["powerd_ac_mode"], "hadp");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn validation_and_save_follow_php() {
        let (socket, seen, _server) = fake_configd(|_| "OK\n", 4);
        let (app, dir) = super::super::testing::app_with(CONFIG, socket);
        let bad = json!({"max_mfs_var": "x", "max_mfs_tmp": "101", "thermal_hardware": "amdtemp", "crypto_hardware": ["Intel QuickAssist Technology"]});
        let failed = set(&app, &bad, &present).await;
        assert_eq!(failed["input_errors"], json!([
            "Please select a valid Cryptographic Accelerator.",
            "Memory usage percentage is not a number.",
            "Memory usage percentage out of bounds.",
            "Please select a valid Thermal Hardware Sensor.",
        ]));
        assert_eq!(std::fs::read_to_string(dir.join("config.xml")).unwrap(), CONFIG);

        legacy::take_executed();
        let good = json!({"powerd_enable": "yes", "powerd_ac_mode": "max", "powerd_battery_mode": "min", "powerd_normal_mode": "adp", "crypto_hardware": ["qat"],
            "thermal_hardware": "coretemp", "use_mfs_var": "yes", "max_mfs_var": " 40 ", "max_mfs_tmp": "", "use_swap_file": "yes", "disablebeep": "yes"});
        assert_eq!(set(&app, &good, &present).await, json!({"result": "saved", "savemsg": SAVED}));
        let xml = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        for part in ["<powerd_enable>1</powerd_enable>", "<powerd_ac_mode>max</powerd_ac_mode>", "<crypto_hardware>qat</crypto_hardware>", "<thermal_hardware>coretemp</thermal_hardware>",
            "<use_mfs_var>1</use_mfs_var>", "<max_mfs_var>40</max_mfs_var>", "<use_swap_file>2048</use_swap_file>", "<disablebeep>1</disablebeep>"] {
            assert!(xml.contains(part), "{part} in {xml}");
        }
        assert!(!xml.contains("max_mfs_tmp") && !xml.contains("use_mfs_tmp"), "{xml}");
        assert_eq!(seen.lock().unwrap().clone(), ["dns reload", "cron restart"]);
        let run = legacy::take_executed();
        assert_eq!(run[..2], ["/bin/pkill -x powerd".to_string(), "/usr/sbin/powerd -b min -a max -n adp".to_string()]);
        assert!(run.contains(&"/sbin/kldload qat".to_string()) && run.contains(&"/sbin/kldload coretemp".to_string()) && run.contains(&"/sbin/kldload pfsync".to_string()));
        assert_eq!(run.last().map(String::as_str), Some("/bin/chmod 0660 /dev/pf"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
