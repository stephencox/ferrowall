//! `controllers/OPNsense/Diagnostics/Api/SystemController.php`: memory, system information,
//! time, resources, disks, mbufs, swap and temperatures, each from configd as PHP reads it.

use std::future::Future;
use std::pin::Pin;

use ferrowall_model::gettext::Catalog;
use ferrowall_model::sprintf;
use serde_json::{json, Map, Value};

use crate::backend::configdp;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::php;
use crate::AppState;

type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

pub fn routes(api: &mut Endpoints) {
    api.route("diagnostics", "system", "memory", |call| {
        Box::pin(memory(call))
    });
    api.route("diagnostics", "system", "system_information", |call| {
        Box::pin(system_information(call))
    });
    api.route("diagnostics", "system", "system_time", |call| {
        Box::pin(system_time(call))
    });
    api.route("diagnostics", "system", "system_resources", |call| {
        Box::pin(system_resources(call))
    });
    api.route("diagnostics", "system", "system_disk", |call| {
        Box::pin(system_disk(call))
    });
    api.route("diagnostics", "system", "system_mbuf", |call| {
        passthrough(call, "system show mbuf")
    });
    api.route("diagnostics", "system", "system_swap", |call| {
        passthrough(call, "system show swapinfo")
    });
    api.route("diagnostics", "system", "system_temperature", |call| {
        Box::pin(system_temperature(call))
    });
}

async fn configd(state: &AppState, event: &str) -> String {
    state.configd.run_async(event).await.unwrap_or_default()
}

async fn decoded(state: &AppState, event: &str) -> Option<Value> {
    serde_json::from_str(&configd(state, event).await).ok()
}

fn passthrough(call: Call, event: &'static str) -> Action {
    Box::pin(async move { Reply::from_php(decoded(&call.state, event).await) })
}

/// `formatUptime()`.
pub fn format_uptime(uptime: i64, catalog: &Catalog) -> String {
    let days = uptime.div_euclid(3600 * 24);
    let hours = uptime.rem_euclid(3600 * 24) / 3600;
    let minutes = uptime.rem_euclid(3600) / 60;
    let seconds = uptime.rem_euclid(60);
    if days > 0 {
        let plural = if days > 1 {
            catalog.gettext("days")
        } else {
            catalog.gettext("day")
        };
        format!("{days} {plural}, {hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    }
}

/// The sum of `field` over `list`'s items, and that sum as "1,234 k".
fn totals(list: &[Value], field: &str) -> Value {
    let used: f64 = list.iter().map(|item| php::number(item.get(field))).sum();
    json!({"used": php::float(used), "used_fmt": format!("{} k", php::number_format(used))})
}

/// `memoryAction()`. The totals are looked for at the top of the answer, where configd's
/// current answer (under `vmstat`) doesn't put them.
async fn memory(call: Call) -> Reply {
    let Some(Value::Object(mut data)) = decoded(&call.state, "system show vmstat_mem").await else {
        return Reply::from_php(Some(json!([])));
    };
    if data.is_empty() {
        return Reply::from_php(Some(json!([])));
    }
    if let Some(Value::Object(malloc)) = data.get_mut("malloc-statistics") {
        if let Some(Value::Array(memory)) =
            malloc.get_mut("memory").filter(|m| !php::empty(Some(m)))
        {
            for item in memory.iter_mut() {
                if let Value::Object(item) = item {
                    let name = item.shift_remove("type").unwrap_or(Value::Null);
                    item.insert("name".into(), name);
                }
            }
            let total = totals(memory, "memory-use");
            malloc.insert("totals".into(), total);
        }
    }
    if let Some(Value::Object(zones)) = data.get_mut("memory-zone-statistics") {
        if let Some(Value::Array(zone)) = zones.get("zone").filter(|z| !php::empty(Some(z))) {
            let total = totals(zone, "used");
            zones.insert("totals".into(), total);
        }
    }
    Reply::from_php(Some(Value::Object(data)))
}

/// PHP's `!=` between two strings: numerically when both are numeric.
fn loosely_differ(a: &str, b: &str) -> bool {
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(a), Ok(b)) => (a - b).abs() > f64::EPSILON,
        _ => a != b,
    }
}

/// `systemInformationAction()`: the host's name, the product, system and OpenSSL versions,
/// and whether updates are known to be pending.
async fn system_information(call: Call) -> Reply {
    let state = &call.state;
    let product = decoded(state, "firmware product")
        .await
        .unwrap_or(Value::Null);
    let field = |name: &str| php::string(product.get(name).unwrap_or(&Value::Null));
    let version = field("product_version");
    let current = version
        .split(['p', '_', '-'])
        .next()
        .unwrap_or("")
        .to_string();
    let latest = product.get("product_latest");
    let from_changelog = !field("product_id").contains("-devel")
        && !php::empty(latest)
        && loosely_differ(&php::string(latest.unwrap_or(&Value::Null)), &current);
    let check = product.get("product_check");
    let from_check = [
        "upgrade_sets",
        "downgrade_packages",
        "new_packages",
        "reinstall_packages",
        "remove_packages",
        "upgrade_packages",
    ]
    .iter()
    .any(|name| !php::empty(check.and_then(|check| check.get(name))));
    let openssl = configd(state, "system openssl version").await;
    let mut versions = vec![
        format!(
            "{} {}-{}",
            field("product_name"),
            version,
            field("product_arch")
        ),
        format!("{} {}", state.uname.0, state.uname.1),
        openssl.trim().to_string(),
    ];
    let valid_to = product
        .get("product_license")
        .and_then(|license| license.get("valid_to"));
    if !php::empty(valid_to) {
        versions.push(sprintf(
            call.catalog.gettext("Licensed until %s"),
            &[&php::string(valid_to.unwrap_or(&Value::Null))],
        ));
    }
    let (hostname, domain) = match state.document().await {
        Ok(doc) => {
            let system = doc.root.child("system");
            let text = |name: &str| {
                system
                    .and_then(|system| system.child(name))
                    .map(ferrowall_model::Element::text)
                    .unwrap_or_default()
            };
            (text("hostname"), text("domain"))
        }
        Err(_) => (String::new(), String::new()),
    };
    let updates = if from_changelog || from_check {
        "Click to view pending updates."
    } else {
        "Click to check for updates."
    };
    Reply::from_php(Some(json!({
        "name": format!("{hostname}.{domain}"),
        "versions": versions,
        "updates": call.catalog.gettext(updates),
    })))
}

/// `systemTimeAction()`: uptime, now, boot time, the last config change and the load.
async fn system_time(call: Call) -> Reply {
    let state = &call.state;
    let values = decoded(state, "system sysctl values kern.boottime,vm.loadavg")
        .await
        .unwrap_or(Value::Null);
    let boottime = php::string(values.get("kern.boottime").unwrap_or(&Value::Null));
    let booted: i64 = boottime
        .split("sec = ")
        .nth(1)
        .map(|rest| {
            rest.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
        })
        .and_then(|digits| digits.parse().ok())
        .unwrap_or(0);
    let changed = match state.document().await {
        Ok(doc) => doc
            .root
            .child("revision")
            .and_then(|revision| revision.child("time"))
            .map(|time| php::sanitized_int(time.text().split('.').next().unwrap_or("")))
            .unwrap_or(0),
        Err(_) => 0,
    };
    let loadavg: Vec<String> = php::string(values.get("vm.loadavg").unwrap_or(&Value::Null))
        .split(' ')
        .map(String::from)
        .collect();
    let loadavg = if loadavg.len() == 5 && loadavg[0] == "{" && loadavg[4] == "}" {
        loadavg[1..4].join(", ")
    } else {
        call.catalog.gettext("N/A").to_string()
    };
    let zone = jiff::tz::TimeZone::system();
    let now = jiff::Timestamp::now().as_second();
    Reply::from_php(Some(json!({
        "uptime": format_uptime(now - booted, &call.catalog),
        "datetime": php::date(now, &zone),
        "boottime": php::date(booted, &zone),
        "config": php::date(changed, &zone),
        "loadavg": loadavg,
    })))
}

const RESOURCES: &str = "hw.physmem,vm.stats.vm.v_page_count,vm.stats.vm.v_inactive_count,\
vm.stats.vm.v_cache_count,vm.stats.vm.v_free_count,kstat.zfs.misc.arcstats.size";

/// `systemResourcesAction()`: memory in use, as pages not inactive, cached or free.
async fn system_resources(call: Call) -> Reply {
    let mem = decoded(&call.state, &configdp("system sysctl values", &[RESOURCES]))
        .await
        .unwrap_or(Value::Null);
    let mut memory = Map::new();
    if php::empty(mem.get("vm.stats.vm.v_page_count")) {
        memory.insert("used".into(), json!(call.catalog.gettext("N/A")));
    } else {
        let count = |name: &str| php::number(mem.get(name));
        let physmem = count("hw.physmem");
        let pages = count("vm.stats.vm.v_page_count");
        let idle = count("vm.stats.vm.v_inactive_count")
            + count("vm.stats.vm.v_cache_count")
            + count("vm.stats.vm.v_free_count");
        let used = ((pages - idle) / pages * physmem).round();
        memory.insert(
            "total".into(),
            mem.get("hw.physmem").cloned().unwrap_or(Value::Null),
        );
        memory.insert(
            "total_frmt".into(),
            json!(php::whole(physmem / 1024.0 / 1024.0)),
        );
        memory.insert("used".into(), php::float(used));
        memory.insert(
            "used_frmt".into(),
            json!(php::whole(used / 1024.0 / 1024.0)),
        );
        let arc = mem.get("kstat.zfs.misc.arcstats.size");
        if !php::empty(arc) {
            let size = php::number(arc) / 1024.0 / 1024.0;
            memory.insert("arc".into(), arc.cloned().unwrap_or(Value::Null));
            memory.insert("arc_frmt".into(), json!(php::whole(size)));
            memory.insert(
                "arc_txt".into(),
                json!(sprintf(
                    call.catalog.gettext("ARC size %d MB"),
                    &[&php::whole(size)]
                )),
            );
        }
    }
    Reply::from_php(Some(json!({ "memory": memory })))
}

/// `systemDiskAction()`: the mounted file systems of the types worth showing.
async fn system_disk(call: Call) -> Reply {
    let info = decoded(&call.state, "system diag disk")
        .await
        .unwrap_or(Value::Null);
    let mut result = Map::new();
    let filesystems = info
        .get("storage-system-information")
        .filter(|found| !php::empty(Some(found)))
        .and_then(|found| found.get("filesystem"));
    if let Some(Value::Array(filesystems)) = filesystems {
        let mut devices = Vec::new();
        for fs in filesystems {
            let kind = php::string(fs.get("type").unwrap_or(&Value::Null))
                .trim()
                .to_string();
            if !["cd9660", "msdosfs", "tmpfs", "ufs", "zfs"].contains(&kind.as_str()) {
                continue;
            }
            let field = |name: &str| fs.get(name).cloned().unwrap_or(Value::Null);
            devices.push(json!({
                "device": field("name"),
                "type": kind,
                "blocks": field("blocks"),
                "used": field("used"),
                "available": field("available"),
                "used_pct": field("used-percent"),
                "mountpoint": field("mounted-on"),
            }));
        }
        if !devices.is_empty() {
            result.insert("devices".into(), Value::Array(devices));
        }
    }
    // An empty PHP array is a JSON list.
    Reply::from_php(Some(if result.is_empty() {
        json!([])
    } else {
        Value::Object(result)
    }))
}

/// `systemTemperatureAction()`: each sensor `system sensors` names, read and labelled.
async fn system_temperature(call: Call) -> Reply {
    let state = &call.state;
    let sensors = configd(state, "system sensors").await;
    let names = sensors.split('\n').collect::<Vec<_>>().join(",");
    let temps = decoded(state, &configdp("system sysctl values", &[&names]))
        .await
        .unwrap_or(Value::Null);
    let mut result = Vec::new();
    if let Value::Object(temps) = temps {
        for (device, value) in temps {
            let (kind, label) = [
                ("hw.acpi.", "zone", "Zone"),
                ("dev.amdtemp.", "amd", "AMD"),
                ("dev.pchtherm.", "platform", "Platform"),
                ("dev.cpu.", "cpu", "CPU"),
            ]
            .iter()
            .find(|(prefix, _, _)| device.starts_with(prefix))
            .map_or(("other", "Other"), |(_, kind, label)| (*kind, *label));
            result.push(json!({
                "device": device,
                "device_seq": php::sanitized_int(&device),
                "temperature": php::string(&value).replace('C', "").trim(),
                "type_translated": call.catalog.gettext(label),
                "type": kind,
            }));
        }
    }
    Reply::from_php(Some(Value::Array(result)))
}
