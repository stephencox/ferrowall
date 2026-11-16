//! System: Configuration: Backups, the legacy `diag_backup.php` page: the
//! local backup count, download (optionally with RRD data and encrypted like
//! `OPNsense\Backup\Base::encrypt`), restore of the whole file or of areas
//! (`restore_config_section`), and the backup provider sections.
//!
//! The page is a form post in PHP, so the API is this port's own:
//! `GET legacy_get`, `POST legacy_save`, `POST legacy_download`,
//! `POST legacy_restore` and `POST legacy_setup/{provider}` under
//! `/api/core/backup/`. The effects on config.xml and the events sent are
//! PHP's. Core 26.7 ships no `IBackupProvider` (only `Local`, which is not
//! one), so the provider list is empty unless a plugin adds one.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use axum::response::Response;
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::{attachment, configd_text, reply, value_text};
use crate::areas::Request;
use crate::App;

/// `plugins_xmlrpc_sync()` as `pluginctl -X` printed it on the 26.7 guest,
/// used off an OPNsense userland only.
const XMLRPC_SYNC: &str = include_str!("../../../testdata/system/backup_pluginctl_X.json");
const PLUGINCTL: &str = "/usr/local/sbin/pluginctl";
const RRD_DIR: &str = "/var/db/rrd";
const RRDTOOL: &str = "/usr/local/bin/rrdtool";

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "core" || request.controller != "backup" {
        return None;
    }
    let empty = json!({});
    let body = request.body.unwrap_or(&empty);
    let value = match request.action {
        "legacy_get" => page_state(app),
        "legacy_save" if !request.is_get => save_count(app, body),
        "legacy_download" if !request.is_get => return Some(download(app, body)),
        "legacy_restore" if !request.is_get => restore(app, body).await,
        "legacy_setup" if !request.is_get => {
            // `setup_<provider>` only exists for a listed provider; none is installed.
            let provider = request.arg(0).unwrap_or("");
            json!({"status": "failed", "input_errors": [format!("Unknown backup provider {provider}.")]})
        }
        "legacy_save" | "legacy_download" | "legacy_restore" | "legacy_setup" => json!({"status": "failed"}),
        _ => return None,
    };
    Some(reply(value))
}

/// The GET branch of the page: `$pconfig` defaults, the restore areas and
/// the "Current space used" line.
fn page_state(app: &App) -> Value {
    let document = crate::load_config(app).ok();
    let backupcount = document
        .as_ref()
        .and_then(|document| document.root.child("system"))
        .and_then(|system| system.child("backupcount"))
        .map(Element::text);
    let dir = backup_dir(app);
    let space = if list_backups(&dir).is_empty() { String::new() } else { du(&dir) };
    let areas: Vec<Value> = areas().into_iter().map(|(id, description)| json!({"id": id, "description": description})).collect();
    json!({
        "backupcount": backupcount,
        "space_used": space,
        "areas": areas,
        "providers": [],
        "rebootafterrestore": true,
        "keepconsole": true,
        "flush_history": true,
        "decrypt": false,
        "donotbackuprrd": true,
    })
}

/// `$areas`: the fixed device sections plus every `plugins_xmlrpc_sync()`
/// section, `natcasesort`ed by description.
pub(super) fn areas() -> Vec<(String, String)> {
    let mut areas: Vec<(String, String)> = [
        ("bridges", "Bridge Devices"),
        ("gifs", "GIF Devices"),
        ("interfaces", "Interfaces"),
        ("laggs", "LAGG Devices"),
        ("ppps", "Point-to-Point Devices"),
        ("rrddata", "RRD Data"),
        ("vlans", "VLAN Devices"),
        ("wireless", "Wireless Devices"),
    ]
    .iter()
    .map(|(id, text)| (id.to_string(), text.to_string()))
    .collect();
    let live = Path::new(PLUGINCTL).exists().then(|| run_output(PLUGINCTL, &["-X"], None)).flatten();
    let sync: Value = serde_json::from_str(live.as_deref().unwrap_or(XMLRPC_SYNC)).unwrap_or(Value::Null);
    if let Value::Object(map) = sync {
        for item in map.values() {
            let section = item.get("section").map(value_text).unwrap_or_default();
            if section.is_empty() {
                continue;
            }
            let description = item.get("description").map(value_text).unwrap_or_default();
            match areas.iter_mut().find(|(id, _)| *id == section) {
                Some(slot) => slot.1 = description,
                None => areas.push((section, description)),
            }
        }
    }
    areas.sort_by(|left, right| crate::natural_cmp(&left.1.to_lowercase(), &right.1.to_lowercase()));
    areas
}

/// `$pconfig['save']`: store or drop `system.backupcount`.
fn save_count(app: &App, body: &Value) -> Value {
    let count = body.get("backupcount").map(value_text).unwrap_or_default();
    if !count.is_empty() && !count.trim().parse::<f64>().is_ok_and(|number| number > 0.0) {
        return json!({"status": "failed", "input_errors": ["Backup count must be greater than zero."]});
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match crate::load_config(app) {
        Ok(document) => document,
        Err(message) => return json!({"status": "failed", "input_errors": [message]}),
    };
    let system = document.root.child_mut("system");
    if count.is_empty() {
        system.retain_elements(|element| element.name != "backupcount");
    } else {
        system.child_mut("backupcount").set_text(&count);
    }
    if let Err(message) = write_config(app, &mut document, "Changed backup revision count") {
        return json!({"status": "failed", "input_errors": [message]});
    }
    json!({"status": "ok", "savemsg": std_save_message(&document)})
}

/// `get_std_save_message()`.
fn std_save_message(document: &Document) -> String {
    let peer = document.root.child("hasync").and_then(|hasync| hasync.child("synchronizetoip")).map(Element::text).unwrap_or_default();
    if peer.is_empty() {
        "The changes have been applied successfully.".into()
    } else {
        "The changes have been applied successfully, remember to update your backup server in System: High availability: status".into()
    }
}

/// `$mode == "download"`: the config file, RRD data unless excluded,
/// encrypted on request, as `config-<host>-<YmdHis>.xml`.
fn download(app: &App, body: &Value) -> Response {
    let encrypt = truthy(body.get("encrypt"));
    let password = body.get("encrypt_password").map(value_text).unwrap_or_default();
    let confirm = body.get("encrypt_passconf").map(value_text).unwrap_or_default();
    if encrypt && (password.is_empty() || confirm.is_empty()) {
        return reply(json!({"status": "failed", "input_errors": ["You must supply and confirm the password for encryption."]}));
    }
    if encrypt && password != confirm {
        return reply(json!({"status": "failed", "input_errors": ["The passwords do not match."]}));
    }
    let mut data = std::fs::read_to_string(&app.inner.config_path).unwrap_or_default();
    let host = crate::load_config(app)
        .ok()
        .and_then(|document| document.root.child("system").map(|system| (child_text(system, "hostname"), child_text(system, "domain"))))
        .map(|(host, domain)| format!("{host}.{domain}"))
        .unwrap_or_else(|| ".".into());
    if !truthy(body.get("donotbackuprrd")) {
        data = data.replace("</opnsense>", &format!("{}</opnsense>", rrd_export(Path::new(RRD_DIR))));
    }
    if encrypt {
        data = encrypt_data(&data, &password, "config.xml").unwrap_or_default();
    }
    let name = format!("config-{host}-{}.xml", local_stamp());
    attachment("application/octet-stream", Some(&name), data)
}

/// The restore branch of `diag_backup.php`.
async fn restore(app: &App, body: &Value) -> Value {
    let mut errors: Vec<String> = Vec::new();
    let decrypt = truthy(body.get("decrypt"));
    let password = body.get("decrypt_password").map(value_text).unwrap_or_default();
    if decrypt && password.is_empty() {
        errors.push("You must supply the password for decryption.".into());
    }
    let user = crate::session_user().unwrap_or_else(|| "root".into());
    if crate::load_config(app).is_ok_and(|document| has_privilege(&document, &user, "user-config-readonly")) {
        errors.push("You do not have the permission to perform this action.".into());
    }
    let mut data = match body.get("conffile") {
        Some(Value::String(text)) => {
            if text.is_empty() {
                let name = body.get("conffile_name").map(value_text).unwrap_or_default();
                errors.push(format!("Warning, could not read file {name}"));
            }
            text.clone()
        }
        _ => {
            errors.push("The configuration could not be restored (file upload error).".into());
            String::new()
        }
    };
    if decrypt {
        data = decrypt_data(&data, &password, "config.xml").unwrap_or_default();
        if data.is_empty() {
            errors.push("The uploaded file could not be decrypted.".into());
        }
    }
    if !errors.is_empty() {
        return json!({"status": "failed", "input_errors": errors});
    }
    let reboot_wanted = truthy(body.get("rebootafterrestore"));
    let areas_wanted: Vec<String> = match body.get("restorearea") {
        Some(Value::Array(items)) => items.iter().map(value_text).filter(|item| !item.is_empty()).collect(),
        Some(Value::String(text)) if !text.is_empty() => vec![text.clone()],
        _ => Vec::new(),
    };
    let mut do_reboot = false;
    let mut savemsg = String::new();
    {
        let _guard = app.inner.gate.lock().expect("lock");
        if !areas_wanted.is_empty() {
            match restore_sections(app, &areas_wanted, &data) {
                None => errors.push("The selected config file could not be parsed.".into()),
                Some(failed) if !failed.is_empty() => {
                    let known = areas();
                    let names: Vec<String> = failed
                        .iter()
                        .map(|area| known.iter().find(|(id, _)| id == area).map(|(_, text)| text.clone()).unwrap_or_default())
                        .collect();
                    errors.push(format!("At least one requested restore area could not be found: {}.", names.join(", ")));
                }
                Some(_) => {
                    if let Ok(mut document) = crate::load_config(app) {
                        if import_rrd_data(&mut document, Path::new(RRD_DIR)) {
                            let _ = write_config(app, &mut document, "");
                            convert_config(app);
                        }
                    }
                    do_reboot = reboot_wanted;
                    savemsg = "The configuration area has been restored.".into();
                }
            }
        } else {
            match restore_full(app, &data, truthy(body.get("keepconsole"))) {
                Ok(()) => {
                    do_reboot = reboot_wanted;
                    savemsg = "The configuration has been restored.".into();
                }
                Err(()) => errors.push("The configuration could not be restored.".into()),
            }
        }
    }
    if crate::load_config(app).is_ok_and(|document| interface_mismatch(app, &document)) {
        savemsg.push_str(" Interfaces do not seem to match, please check the assignments now for missing devices.");
        if do_reboot {
            savemsg.push_str(" Postponing reboot.");
            do_reboot = false;
        }
    }
    if do_reboot {
        savemsg.push_str(" The system is rebooting now. This may take one minute.");
    }
    if errors.is_empty() && truthy(body.get("flush_history")) {
        configd_text(app, "system flush config_history").await;
        let _guard = app.inner.gate.lock().expect("lock");
        if let Ok(mut document) = crate::load_config(app) {
            let _ = write_config(app, &mut document, "System restore flushed local history");
        }
    }
    if do_reboot {
        configd_text(app, "&system reboot").await;
    }
    let mut result = Map::new();
    result.insert("status".into(), json!(if errors.is_empty() { "ok" } else { "failed" }));
    result.insert("savemsg".into(), json!(savemsg.trim()));
    result.insert("input_errors".into(), json!(errors));
    result.insert("reboot".into(), json!(do_reboot));
    Value::Object(result)
}

/// `Config::restoreBackup` and the console/RRD fix-ups that follow it.
fn restore_full(app: &App, data: &str, keep_console: bool) -> Result<(), ()> {
    const CONSOLE: [&str; 6] = ["usevirtualterminal", "primaryconsole", "secondaryconsole", "serialspeed", "serialusb", "disableconsolemenu"];
    let old = crate::load_config(app).ok();
    let saved: Vec<(&str, Option<String>)> = CONSOLE
        .iter()
        .map(|name| (*name, old.as_ref().and_then(|document| document.root.child("system")).and_then(|system| system.child(name)).map(Element::text)))
        .collect();
    // `overwrite()` copies the file as is; `load()` refuses an empty or unparsable one.
    let parsed = if data.trim().is_empty() { None } else { Document::parse(data.trim()).ok() };
    let Some(mut document) = parsed else {
        if let Some(mut previous) = old {
            let _ = write_config(app, &mut previous, "/diag_backup.php made changes");
        }
        return Err(());
    };
    std::fs::write(&app.inner.config_path, data).map_err(|_| ())?;
    let mut flush = false;
    if keep_console {
        let system = document.root.child_mut("system");
        for (name, value) in &saved {
            // PHP sets `$config['system'][$field]` to the old value; a null or an
            // empty value is written back as an empty tag (`<field/>`).
            let node = system.child_mut(name);
            match value.as_deref() {
                Some(text) if !text.is_empty() => node.set_text(text),
                _ => node.children.clear(),
            }
        }
        flush = true;
    }
    if import_rrd_data(&mut document, Path::new(RRD_DIR)) {
        flush = true;
    }
    if flush {
        write_config(app, &mut document, "").map_err(|_| ())?;
        convert_config(app);
    }
    Ok(())
}

/// `restore_config_section($section_sets, $new_contents)`: `None` when the
/// file does not parse, else the sets that were not found (and so not restored).
fn restore_sections(app: &App, sets: &[String], data: &str) -> Option<Vec<String>> {
    let new = Document::parse(data.trim()).ok()?;
    let mut config = crate::load_config(app).ok()?;
    let mut restored: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for set in sets {
        let sections: Vec<&str> = set.split(',').collect();
        let found: Vec<&str> = sections.iter().copied().filter(|section| !section_nodes(&new.root, section).is_empty()).collect();
        if found.is_empty() {
            failed.push(set.clone());
            continue;
        }
        for section in sections.iter().filter(|section| !found.contains(section)) {
            let (path, target) = split_section(section);
            if let Some(parent) = descend_mut(&mut config.root, &path, false) {
                if parent.children_named(target).next().is_some() {
                    parent.retain_elements(|element| element.name != target);
                    restored.push(section.to_string());
                }
            }
        }
        for section in &found {
            let (path, target) = split_section(section);
            let items: Vec<Element> = section_nodes(&new.root, section).into_iter().cloned().collect();
            let Some(parent) = descend_mut(&mut config.root, &path, true) else { continue };
            replace_children(parent, target, items);
            restored.push(section.to_string());
        }
    }
    if !restored.is_empty() && failed.is_empty() {
        let _ = write_config(app, &mut config, &format!("Restored sections ({}) of config file", restored.join(",")));
        convert_config(app);
    }
    Some(failed)
}

fn split_section(section: &str) -> (Vec<&str>, &str) {
    let mut path: Vec<&str> = section.split('.').collect();
    let target = path.pop().unwrap_or("");
    (path, target)
}

/// `$new[$a][$b]...[$target]`: the elements a section path names.
fn section_nodes<'a>(root: &'a Element, section: &'a str) -> Vec<&'a Element> {
    let (path, target) = split_section(section);
    let mut cursor = root;
    for step in path {
        match cursor.child(step) {
            Some(next) => cursor = next,
            None => return Vec::new(),
        }
    }
    cursor.children_named(target).collect()
}

fn descend_mut<'a>(root: &'a mut Element, path: &[&str], create: bool) -> Option<&'a mut Element> {
    let mut cursor = root;
    for step in path {
        if !create && cursor.child(step).is_none() {
            return None;
        }
        cursor = cursor.child_mut(step);
    }
    Some(cursor)
}

/// `$old[$target] = $new[$target]`: an existing key keeps its place, a new one is appended.
fn replace_children(parent: &mut Element, name: &str, items: Vec<Element>) {
    let position = parent.children.iter().position(|node| {
        let mut probe = Element::new("probe");
        probe.children.push(node.clone());
        probe.child(name).is_some()
    });
    parent.retain_elements(|element| element.name != name);
    let mut holder = Element::new("holder");
    for item in items {
        *holder.append_element(name) = item;
    }
    let at = position.map(|index| index.min(parent.children.len())).unwrap_or(parent.children.len());
    for (offset, node) in holder.children.into_iter().enumerate() {
        parent.children.insert(at + offset, node);
    }
}

/// `rrd_import()` + `unset($config['rrddata'])`; true when there was data.
fn import_rrd_data(document: &mut Document, dir: &Path) -> bool {
    let Some(rrddata) = document.root.child("rrddata") else { return false };
    if !rrddata.has_element_child() && rrddata.text().trim().is_empty() {
        return false;
    }
    for item in rrddata.children_named("rrddatafile") {
        let filename = child_text(item, "filename");
        let base = Path::new(&filename).file_name().and_then(|name| name.to_str()).unwrap_or("").to_string();
        let rrd_file = dir.join(&base);
        let xmldata = child_text(item, "xmldata");
        if !xmldata.is_empty() {
            let xml_file = dir.join(match base.strip_suffix(".rrd") {
                Some(stem) => format!("{stem}.xml"),
                None => base.clone(),
            });
            let content = inflate(&base64_decode(&xmldata)).unwrap_or_default();
            if std::fs::write(&xml_file, content).is_err() {
                continue;
            }
            let restored = Path::new(RRDTOOL).exists()
                && run_output(RRDTOOL, &["restore", "-f", &xml_file.to_string_lossy(), &rrd_file.to_string_lossy()], None).is_none_or(|out| out.trim().is_empty());
            if restored {
                let _ = std::fs::remove_file(&xml_file);
            }
        } else {
            let data = child_text(item, "data");
            if data.is_empty() {
                continue;
            }
            let raw = base64_decode(&data);
            let _ = std::fs::write(&rrd_file, inflate(&raw).unwrap_or(raw));
        }
    }
    document.root.retain_elements(|element| element.name != "rrddata");
    true
}

/// `rrd_export()`: every `/var/db/rrd/*.rrd` as `rrdtool dump`, deflated and base64.
fn rrd_export(dir: &Path) -> String {
    let mut result = String::from("\t<rrddata>\n");
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|ext| ext == "rrd")).collect())
        .unwrap_or_default();
    files.sort();
    for file in files {
        let Some(xml) = run_output(RRDTOOL, &["dump", &file.to_string_lossy()], None).filter(|xml| !xml.trim().is_empty()) else { continue };
        let name = file.file_name().and_then(|name| name.to_str()).unwrap_or("");
        result.push_str("\t\t<rrddatafile>\n");
        result.push_str(&format!("\t\t\t<filename>{name}</filename>\n"));
        result.push_str(&format!("\t\t\t<xmldata>{}</xmldata>\n", base64_encode(&deflate_stored(xml.trim().as_bytes()))));
        result.push_str("\t\t</rrddatafile>\n");
    }
    result.push_str("\t</rrddata>\n");
    result
}

/// `is_interface_mismatch(false)`: a configured, non-virtual interface
/// whose device does not exist (volatile devices are skipped). Only
/// checked on the live config of an OPNsense userland.
fn interface_mismatch(app: &App, document: &Document) -> bool {
    if app.inner.config_path != Path::new("/conf/config.xml") {
        return false;
    }
    let Some(list) = run_output("/sbin/ifconfig", &["-l"], None) else { return false };
    let devices: Vec<&str> = list.split_whitespace().collect();
    mismatch_in(document, &devices)
}

fn mismatch_in(document: &Document, devices: &[&str]) -> bool {
    const VOLATILE_PREFIX: [&str; 18] = ["bridge", "gif", "gre", "lagg", "cua", "l2tp", "ppp", "pptp", "vlan", "qinq", "tap", "tun", "ue", "ovpn", "vxlan", "lo", "wg", "ipsec"];
    const VOLATILE_INNER: [&str; 3] = ["_vlan", "_wlan", "_stf"];
    let Some(interfaces) = document.root.child("interfaces") else { return false };
    interfaces.element_children().any(|interface| {
        let device = child_text(interface, "if");
        let is_virtual = !child_text(interface, "virtual").is_empty();
        if is_virtual || device.is_empty() {
            return false;
        }
        let volatile = VOLATILE_PREFIX.iter().any(|prefix| device.starts_with(prefix)) || device.starts_with("enc") || VOLATILE_INNER.iter().any(|inner| device.contains(inner));
        !volatile && !devices.contains(&device.as_str())
    })
}

/// `convert_config()`: model migrations, interface registration and the
/// firmware register sync, run on the live config of an OPNsense userland.
fn convert_config(app: &App) {
    if app.inner.config_path != Path::new("/conf/config.xml") || !Path::new(PLUGINCTL).exists() {
        return;
    }
    let _ = run_output(PLUGINCTL, &["-M"], None);
    let _ = run_output(PLUGINCTL, &["-i"], None);
    let _ = run_output("/usr/local/opnsense/scripts/firmware/register.php", &["sync"], None);
}

/// `write_config($desc)`: a user with `user-config-readonly` (other than
/// root) does not write; otherwise `Config::save()` with that description.
pub(super) fn write_config(app: &App, document: &mut Document, desc: &str) -> Result<(), String> {
    if let Some(name) = crate::session_user().filter(|name| name != "root") {
        if has_privilege(document, &name, "user-config-readonly") {
            return Err(format!("User {name} may not write config (user-config-readonly set)"));
        }
    }
    let description = if desc.is_empty() { "/diag_backup.php made changes" } else { desc };
    let revision = save_config(app, document, description)?;
    if document.root.child("revision").is_some() {
        *document.root.child_mut("revision") = revision;
    } else {
        *document.root.append_element("revision") = revision;
    }
    Ok(())
}

/// `Config::save()`: the `<revision>` tag (user, description, time), the file,
/// a `backup/config-<time>.xml` copy with the same time, the `config-event:
/// new_config` syslog line (syslog-ng turns it into `system event
/// config_changed`), and the `backupcount` clean-up. Returns the revision.
pub(crate) fn save_config(app: &App, document: &Document, description: &str) -> Result<Element, String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let mut revision = Element::new("revision");
    revision.append_element("username").set_text(&crate::revision_username());
    revision.append_element("description").set_text(description);
    revision.append_element("time").set_text(&format!("{now:.2}"));
    let mut document = document.clone();
    if document.root.child("revision").is_some() {
        *document.root.child_mut("revision") = revision.clone();
    } else {
        *document.root.append_element("revision") = revision.clone();
    }
    document.save_file(&app.inner.config_path).map_err(|err| err.to_string())?;
    let dir = backup_dir(app);
    let _ = std::fs::create_dir_all(&dir);
    let stamp = php_float(now);
    let target = dir.join(format!("config-{stamp}.xml"));
    let target = if target.exists() { dir.join(format!("config-{stamp}_{}.xml", std::process::id())) } else { target };
    if let Ok(text) = std::fs::read(&app.inner.config_path) {
        if std::fs::write(&target, text).is_ok() && !cfg!(test) {
            let _ = std::process::Command::new("/usr/bin/logger")
                .args(["-t", "config", "-p", "local5.info", &format!("config-event: new_config {}", target.display())])
                .status();
        }
    }
    let keep = document
        .root
        .child("system")
        .and_then(|system| system.child("backupcount"))
        .and_then(|node| node.text().trim().parse::<i64>().ok())
        .filter(|count| *count >= 0)
        .unwrap_or(100) as usize;
    for old in list_backups(&dir).into_iter().skip(keep) {
        let _ = std::fs::remove_file(old);
    }
    Ok(revision)
}

/// A float as PHP prints it (14 significant digits, no trailing zeros).
fn php_float(value: f64) -> String {
    let whole = format!("{}", value.trunc() as i64).len();
    let decimals = 14usize.saturating_sub(whole);
    let text = format!("{value:.decimals$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}

/// `Config::getBackups()`: `config-*.xml`, newest first.
fn list_backups(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with("config-") && name.ends_with(".xml")))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files.reverse();
    files
}

fn backup_dir(app: &App) -> PathBuf {
    app.inner.config_path.parent().map(|dir| dir.join("backup")).unwrap_or_default()
}

/// `du -hs /conf/backup`, first column.
fn du(dir: &Path) -> String {
    run_output("/usr/bin/du", &["-hs", &dir.to_string_lossy()], None)
        .and_then(|out| out.split_whitespace().next().map(str::to_string))
        .unwrap_or_default()
}

/// `userHasPrivilege(getUserEntry($name), $priv)`: user and group privileges.
pub(super) fn has_privilege(document: &Document, name: &str, privilege: &str) -> bool {
    let Some(system) = document.root.child("system") else { return false };
    let Some(user) = system.children_named("user").find(|user| child_text(user, "name") == name) else { return false };
    let listed = |element: &Element| element.children_named("priv").any(|node| node.text().split(',').any(|item| item == privilege));
    if listed(user) {
        return true;
    }
    let uid = child_text(user, "uid");
    system.children_named("group").any(|group| group.children_named("member").any(|member| member.text().split(',').any(|item| item == uid)) && listed(group))
}

fn child_text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// PHP's `!empty($_POST[$name])` on a JSON value.
pub(super) fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64().is_some_and(|n| n != 0.0),
        Some(Value::String(text)) => !text.is_empty() && text != "0",
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
    }
}

/// `date("YmdHis")` in the firewall's time zone.
fn local_stamp() -> String {
    run_output("date", &["+%Y%m%d%H%M%S"], None).map(|out| out.trim().to_string()).filter(|out| out.len() == 14).unwrap_or_else(|| {
        let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let (days, rest) = (seconds.div_euclid(86400), seconds.rem_euclid(86400));
        let (year, month, day) = civil(days);
        format!("{year:04}{month:02}{day:02}{:02}{:02}{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
    })
}

fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// The OpenSSL binary PHP calls (`/usr/local/bin/openssl`), else the base one.
fn openssl_binary() -> &'static str {
    if Path::new("/usr/local/bin/openssl").exists() {
        "/usr/local/bin/openssl"
    } else if Path::new("/usr/bin/openssl").exists() {
        "/usr/bin/openssl"
    } else {
        "openssl"
    }
}

/// `OPNsense\Backup\Base::encrypt()`: AES-256-CBC, SHA512, PBKDF2 100000,
/// wrapped in the `---- BEGIN config.xml ----` block with its headers.
pub(super) fn encrypt_data(data: &str, pass: &str, tag: &str) -> Option<String> {
    let encrypted = openssl_enc(&["enc", "-e", "-aes-256-cbc", "-md", "sha512", "-pbkdf2", "-iter", "100000", "-pass", "env:OPN_BACKUP_PASS"], pass, data.as_bytes())?;
    let version = run_output("opnsense-version", &["-Nv"], None).map(|out| out.trim().to_string()).unwrap_or_default();
    let mut result = format!("---- BEGIN {tag} ----\nVersion: {version}\nCipher: AES-256-CBC\nPBKDF2: 100000\nHash: SHA512\n\n");
    let encoded = base64_encode(&encrypted);
    for chunk in encoded.as_bytes().chunks(76) {
        result.push_str(&String::from_utf8_lossy(chunk));
        result.push('\n');
    }
    if encoded.is_empty() {
        result.push('\n');
    }
    result.push_str(&format!("---- END {tag} ----\n"));
    Some(result)
}

/// `OPNsense\Backup\Base::decrypt()`: header lines pick the cipher, hash and
/// PBKDF2 iterations (pre-21.7 files default to MD5 without PBKDF2).
pub(super) fn decrypt_data(data: &str, pass: &str, tag: &str) -> Option<String> {
    let mut cipher = "aes-256-cbc".to_string();
    let mut hash = "md5".to_string();
    let mut pbkdf2: Option<String> = None;
    let mut body: Vec<&str> = Vec::new();
    for line in data.split('\n') {
        if line.contains(':') {
            let mut parts = line.split(':');
            let header = parts.next().unwrap_or("").trim().to_lowercase();
            let value = parts.next().unwrap_or("").trim().to_string();
            match header.as_str() {
                "cipher" => cipher = value.to_lowercase(),
                "hash" => hash = value.to_lowercase(),
                "pbkdf2" => pbkdf2 = Some(value),
                _ => {}
            }
        } else if line.contains(&format!("---- BEGIN {tag} ----")) || line.contains(&format!("---- END {tag} ----")) {
            continue;
        } else {
            body.push(line);
        }
    }
    let raw = base64_decode(&body.join("\n"));
    let cipher_arg = format!("-{cipher}");
    let mut args: Vec<String> = vec!["enc".into(), "-d".into(), cipher_arg, "-md".into(), hash];
    if let Some(iter) = pbkdf2 {
        args.push("-pbkdf2".into());
        args.push(format!("-iter={iter}"));
    }
    args.extend(["-pass".to_string(), "env:OPN_BACKUP_PASS".to_string()]);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let plain = openssl_enc(&refs, pass, &raw)?;
    Some(String::from_utf8_lossy(&plain).into_owned())
}

/// Run `openssl` with the password in the child's environment and `input`
/// on stdin; `None` on a non-zero exit (PHP's `$retval`).
fn openssl_enc(args: &[&str], pass: &str, input: &[u8]) -> Option<Vec<u8>> {
    let mut child = Command::new(openssl_binary())
        .args(args)
        .env("OPN_BACKUP_PASS", pass)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    let payload = input.to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&payload);
    });
    let output = child.wait_with_output().ok()?;
    let _ = writer.join();
    output.status.success().then_some(output.stdout)
}

/// A command's stdout, `None` when it cannot run.
fn run_output(program: &str, args: &[&str], input: Option<&str>) -> Option<String> {
    let mut command = Command::new(program);
    command.args(args).stdout(Stdio::piped()).stderr(Stdio::null());
    command.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    let mut child = command.spawn().ok()?;
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        let _ = stdin.write_all(text.as_bytes());
    }
    let output = child.wait_with_output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(super) fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(B64[(triple >> 18) as usize & 63] as char);
        out.push(B64[(triple >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { B64[(triple >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[triple as usize & 63] as char } else { '=' });
    }
    out
}

/// PHP's non-strict `base64_decode`: characters outside the alphabet are skipped.
pub(super) fn base64_decode(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0;
    for byte in text.bytes() {
        if byte == b'=' {
            break;
        }
        let Some(index) = B64.iter().position(|item| *item == byte) else { continue };
        buffer = (buffer << 6) | index as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    out
}

/// A raw DEFLATE stream of stored blocks, which `gzinflate` reads.
fn deflate_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 65535 * 5 + 5);
    let mut chunks = data.chunks(65535).peekable();
    if chunks.peek().is_none() {
        out.extend_from_slice(&[1, 0, 0, 0xff, 0xff]);
        return out;
    }
    while let Some(chunk) = chunks.next() {
        out.push(u8::from(chunks.peek().is_none()));
        let len = chunk.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    out
}

/// `gzinflate`: a raw DEFLATE decoder (stored, fixed and dynamic blocks).
pub(super) fn inflate(data: &[u8]) -> Option<Vec<u8>> {
    let mut input = BitReader { data, position: 0, buffer: 0, count: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = input.bits(1)?;
        match input.bits(2)? {
            0 => {
                input.buffer = 0;
                input.count = 0;
                let at = input.position;
                let header = data.get(at..at + 4)?;
                let len = u16::from_le_bytes([header[0], header[1]]);
                let nlen = u16::from_le_bytes([header[2], header[3]]);
                if len != !nlen {
                    return None;
                }
                out.extend_from_slice(data.get(at + 4..at + 4 + len as usize)?);
                input.position = at + 4 + len as usize;
            }
            1 => {
                let mut lengths = [0u8; 288];
                for (index, slot) in lengths.iter_mut().enumerate() {
                    *slot = match index {
                        0..=143 => 8,
                        144..=255 => 9,
                        256..=279 => 7,
                        _ => 8,
                    };
                }
                let literal = Huffman::new(&lengths)?;
                let distance = Huffman::new(&[5u8; 30])?;
                codes(&mut input, &mut out, &literal, &distance)?;
            }
            2 => {
                let nlen = input.bits(5)? as usize + 257;
                let ndist = input.bits(5)? as usize + 1;
                let ncode = input.bits(4)? as usize + 4;
                const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                let mut code_lengths = [0u8; 19];
                for index in ORDER.iter().take(ncode) {
                    code_lengths[*index] = input.bits(3)? as u8;
                }
                let lencode = Huffman::new(&code_lengths)?;
                let mut lengths = vec![0u8; nlen + ndist];
                let mut index = 0;
                while index < nlen + ndist {
                    let symbol = lencode.decode(&mut input)?;
                    if symbol < 16 {
                        lengths[index] = symbol as u8;
                        index += 1;
                    } else {
                        let (value, repeat) = match symbol {
                            16 => (*lengths.get(index.checked_sub(1)?)?, 3 + input.bits(2)? as usize),
                            17 => (0, 3 + input.bits(3)? as usize),
                            _ => (0, 11 + input.bits(7)? as usize),
                        };
                        if index + repeat > nlen + ndist {
                            return None;
                        }
                        for slot in &mut lengths[index..index + repeat] {
                            *slot = value;
                        }
                        index += repeat;
                    }
                }
                let literal = Huffman::new(&lengths[..nlen])?;
                let distance = Huffman::new(&lengths[nlen..])?;
                codes(&mut input, &mut out, &literal, &distance)?;
            }
            _ => return None,
        }
        if last == 1 {
            return Some(out);
        }
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    position: usize,
    buffer: u32,
    count: u32,
}

impl BitReader<'_> {
    fn bits(&mut self, need: u32) -> Option<u32> {
        while self.count < need {
            let byte = *self.data.get(self.position)?;
            self.position += 1;
            self.buffer |= u32::from(byte) << self.count;
            self.count += 8;
        }
        let value = self.buffer & ((1u32 << need) - 1);
        self.buffer >>= need;
        self.count -= need;
        Some(value)
    }
}

struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Option<Self> {
        let mut counts = [0u16; 16];
        for length in lengths {
            counts[*length as usize] += 1;
        }
        let mut offsets = [0u16; 16];
        for bits in 1..15 {
            offsets[bits + 1] = offsets[bits] + counts[bits];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (symbol, length) in lengths.iter().enumerate() {
            if *length != 0 {
                let slot = &mut offsets[*length as usize];
                *symbols.get_mut(*slot as usize)? = symbol as u16;
                *slot += 1;
            }
        }
        Some(Huffman { counts, symbols })
    }

    fn decode(&self, input: &mut BitReader<'_>) -> Option<u16> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for bits in 1..16 {
            code |= input.bits(1)? as i32;
            let count = i32::from(self.counts[bits]);
            if code - count < first {
                return self.symbols.get((index + (code - first)) as usize).copied();
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        None
    }
}

fn codes(input: &mut BitReader<'_>, out: &mut Vec<u8>, literal: &Huffman, distance: &Huffman) -> Option<()> {
    const LBASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
    const LEXT: [u32; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
    const DBASE: [u32; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
    const DEXT: [u32; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
    loop {
        let symbol = literal.decode(input)? as usize;
        if symbol < 256 {
            out.push(symbol as u8);
        } else if symbol == 256 {
            return Some(());
        } else {
            let index = symbol - 257;
            let length = *LBASE.get(index)? as usize + input.bits(*LEXT.get(index)?)? as usize;
            let dsym = distance.decode(input)? as usize;
            let dist = (*DBASE.get(dsym)? + input.bits(*DEXT.get(dsym)?)?) as usize;
            if dist > out.len() {
                return None;
            }
            let start = out.len() - dist;
            for offset in 0..length {
                let byte = out[start + offset];
                out.push(byte);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::system::testing::app_with;
    use crate::tests::{fake_configd, send};

    const CONFIG: &str = "<opnsense><system><hostname>fw</hostname><domain>lab</domain><serialspeed>115200</serialspeed><user><name>root</name><uid>0</uid></user><user><name>viewer</name><uid>2000</uid><priv>user-config-readonly</priv></user></system><interfaces><lan><if>vtnet0</if></lan></interfaces><aliases><alias><name>old</name></alias></aliases><OPNsense><Firewall><Alias version=\"1.0.0\"><aliases><alias><name>oldmvc</name></alias></aliases></Alias></Firewall></OPNsense></opnsense>";

    /// `gzdeflate()` of 600 random characters (`mt_srand(1)`), a dynamic-Huffman block.
    const DYNAMIC: &str = "FdCJjYQgAADAVuiAR2UlMfaiIson8iPVX25KGJFO2QZTGJGKtifX/aDoASeno4Uu0ruFoV0ECdVbE7Pav7PLrXA8BnmxND/DvlipeD6sFElpTGx/NcNAbXNYWr1/dnkGfnmv9f22t7NkNZo3gllQkH+kwGuFc6QLTPhHppxWR98X2p1k4J/jzQqrb8z0o73aICPv43qyMSKpAEKR4c1hOADr5CVEAEHQSLAgQ8EymH2vMOcFFTI1z3fA4M8+UpCH7+ou3sHb0/hLNrpLlncxAu7HaryTv5XFN7txE9P3rY9m+2Y56YddcV3QZBLgqJkfu/Kk87rxRJJwtd0/du+MjDH6OA95Oy0KLAVbawfQ9f8FlxXaHJM8SGoY4GtzTaAzeU/q1TC9BBsKVWMZEbRlTihnaQ76NlYmelwLeYoeltE/Pe8L77EhAqhrftancSt25iXCldzm8aBds0d1JYUTdgWHUfSTboo0pNA1LFRcxMhVmzIMK/3iXt/kfMcbEyDSK2mtPQSNWKgeH01FG6JtSreRdQpo9FVVOi4UWndcClzt8U0kkbSTM/kD";

    async fn body_text(response: Response) -> String {
        use http_body_util::BodyExt;
        String::from_utf8(response.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
    }

    #[test]
    fn base64_and_inflate_round_trip_like_php() {
        assert_eq!(base64_encode(b"opnsense"), "b3Buc2Vuc2U=");
        assert_eq!(base64_decode("b3Bu\nc2Vu c2U="), b"opnsense");
        let text = "rrd ".repeat(40000);
        assert_eq!(inflate(&deflate_stored(text.as_bytes())).unwrap(), text.as_bytes());
        // PHP gzdeflate() output: fixed Huffman with back references, then a dynamic block.
        assert_eq!(inflate(&base64_decode("y0jNyclXyEAnAQ==")).unwrap(), b"hello hello hello hello");
        assert_eq!(inflate(&base64_decode("S0xKTklNS8/IzEocZRFgVVRWAQA=")).unwrap(), format!("{}xyz", "abcdefghij".repeat(30)).as_bytes());
        let dynamic = inflate(&base64_decode(DYNAMIC)).unwrap();
        let dynamic = String::from_utf8(dynamic).unwrap();
        assert_eq!(dynamic.len(), 600);
        assert!(dynamic.starts_with("fteix3lv92ij6xnuwbc60n ed64m/o") && dynamic.ends_with("4qwjw64<6/mocgj gxnqxftftkoi82"));
    }

    #[test]
    fn inflates_rrd_data_from_a_php_backup() {
        // The `xmldata` of ipsec-packets.rrd from a 26.7 download (`gzdeflate(rrdtool dump)`).
        let xml = inflate(&base64_decode(include_str!("../../../testdata/system/backup_rrd_xmldata.txt"))).unwrap();
        assert_eq!(xml.len(), 869604);
        let text = String::from_utf8(xml).unwrap();
        assert!(text.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE rrd SYSTEM "));
        assert!(text.ends_with("</database>\n\t</rra>\n</rrd>"));
        assert_eq!(text.matches("<row>").count(), 6064);
    }

    #[test]
    fn php_floats_and_areas() {
        assert_eq!(php_float(1794723944.0949), "1794723944.0949");
        assert_eq!(php_float(1794723944.5), "1794723944.5");
        let areas = areas();
        assert_eq!(areas.first().map(|(id, _)| id.as_str()), Some("aliases,OPNsense.Firewall.Alias"));
        assert!(areas.iter().any(|(id, text)| id == "rrddata" && text == "RRD Data"));
        assert!(areas.iter().any(|(id, text)| id == "system.user,system.group" && text == "Users and Groups"));
        assert_eq!(areas.last().map(|(_, text)| text.as_str()), Some("Wireless Devices"));
        assert_eq!(areas.len(), 41, "the 26.7 page lists 41 restore areas");
    }

    #[test]
    fn encrypted_backups_decrypt_with_the_right_password_only() {
        let Some(sealed) = encrypt_data("<opnsense/>\n", "secret", "config.xml") else { return };
        assert!(sealed.starts_with("---- BEGIN config.xml ----\nVersion: "));
        assert!(sealed.contains("\nCipher: AES-256-CBC\nPBKDF2: 100000\nHash: SHA512\n\n"));
        assert!(sealed.ends_with("---- END config.xml ----\n"));
        assert_eq!(decrypt_data(&sealed, "secret", "config.xml").as_deref(), Some("<opnsense/>\n"));
        assert!(decrypt_data(&sealed, "wrong", "config.xml").is_none_or(|plain| plain != "<opnsense/>\n"));
        // A pre-21.7 file has no headers: AES-256-CBC with an MD5 key digest and no PBKDF2.
        let legacy = openssl_enc(&["enc", "-e", "-aes-256-cbc", "-md", "md5", "-pass", "env:OPN_BACKUP_PASS"], "old", b"<opnsense><old/></opnsense>").unwrap();
        let file = format!("---- BEGIN config.xml ----\n{}\n---- END config.xml ----\n", base64_encode(&legacy));
        assert_eq!(decrypt_data(&file, "old", "config.xml").as_deref(), Some("<opnsense><old/></opnsense>"));
    }

    #[test]
    fn mismatch_skips_volatile_and_virtual_devices() {
        let document = Document::parse("<opnsense><interfaces><lan><if>vtnet0</if></lan><opt1><if>vlan01</if></opt1><lo0><if>lo0</if><virtual>1</virtual></lo0></interfaces></opnsense>").unwrap();
        assert!(!mismatch_in(&document, &["vtnet0", "lo0"]));
        let document = Document::parse("<opnsense><interfaces><wan><if>em0</if></wan></interfaces></opnsense>").unwrap();
        assert!(mismatch_in(&document, &["vtnet0"]));
    }

    #[tokio::test]
    async fn page_state_and_backup_count() {
        let (app, dir) = app_with(CONFIG, PathBuf::from("/nonexistent"));
        let state = send(&app, "GET", "/api/core/backup/legacy_get", "").await;
        assert_eq!(state["backupcount"], Value::Null);
        assert_eq!(state["providers"], json!([]));
        assert_eq!(state["rebootafterrestore"], true);
        assert_eq!(state["areas"][0]["description"], "Aliases");
        let bad = send(&app, "POST", "/api/core/backup/legacy_save", r#"{"backupcount":"0"}"#).await;
        assert_eq!(bad["input_errors"][0], "Backup count must be greater than zero.");
        let ok = send(&app, "POST", "/api/core/backup/legacy_save", r#"{"backupcount":"5"}"#).await;
        assert_eq!(ok["savemsg"], "The changes have been applied successfully.");
        let text = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(text.contains("<backupcount>5</backupcount>"));
        assert!(text.contains("<description>Changed backup revision count</description>"));
        assert_eq!(list_backups(&dir.join("backup")).len(), 1);
        send(&app, "POST", "/api/core/backup/legacy_save", r#"{"backupcount":""}"#).await;
        assert!(!std::fs::read_to_string(dir.join("config.xml")).unwrap().contains("backupcount"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn download_checks_passwords_and_adds_rrd_data() {
        let (app, dir) = app_with(CONFIG, PathBuf::from("/nonexistent"));
        let mismatch = send(&app, "POST", "/api/core/backup/legacy_download", r#"{"encrypt":true,"encrypt_password":"a","encrypt_passconf":"b"}"#).await;
        assert_eq!(mismatch["input_errors"][0], "The passwords do not match.");
        let missing = send(&app, "POST", "/api/core/backup/legacy_download", r#"{"encrypt":"on","encrypt_password":"a"}"#).await;
        assert_eq!(missing["input_errors"][0], "You must supply and confirm the password for encryption.");
        let response = download(&app, &json!({"donotbackuprrd": false}));
        let disposition = response.headers().get("content-disposition").unwrap().to_str().unwrap().to_string();
        assert!(disposition.starts_with("attachment; filename=config-fw.lab-") && disposition.ends_with(".xml"), "{disposition}");
        let body = body_text(response).await;
        assert!(body.ends_with("\t<rrddata>\n\t</rrddata>\n</opnsense>"), "{body}");
        let plain = body_text(download(&app, &json!({"donotbackuprrd": "on"}))).await;
        assert_eq!(plain, CONFIG);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn restore_areas_replace_sections_like_restore_config_section() {
        let (app, dir) = app_with(CONFIG, PathBuf::from("/nonexistent"));
        let file = "<opnsense><aliases><alias><name>new1</name></alias><alias><name>new2</name></alias></aliases><system><hostname>other</hostname></system></opnsense>";
        let body = json!({"restorearea": ["aliases,OPNsense.Firewall.Alias"], "conffile": file, "rebootafterrestore": false, "flush_history": false}).to_string();
        let result = send(&app, "POST", "/api/core/backup/legacy_restore", &body).await;
        assert_eq!(result["status"], "ok", "{result}");
        assert_eq!(result["savemsg"], "The configuration area has been restored.");
        let text = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(text.contains("<name>new1</name>") && text.contains("<name>new2</name>") && !text.contains("<name>old</name>"));
        assert!(!text.contains("oldmvc"), "a set member missing from the file is removed");
        assert!(text.contains("<hostname>fw</hostname>"), "other sections stay");
        assert!(text.contains("Restored sections (OPNsense.Firewall.Alias,aliases) of config file"), "{text}");
        let missing = json!({"restorearea": ["vlans"], "conffile": file}).to_string();
        let failed = send(&app, "POST", "/api/core/backup/legacy_restore", &missing).await;
        assert_eq!(failed["input_errors"][0], "At least one requested restore area could not be found: VLAN Devices.");
        let broken = json!({"restorearea": ["vlans"], "conffile": "<opnsense"}).to_string();
        assert_eq!(send(&app, "POST", "/api/core/backup/legacy_restore", &broken).await["input_errors"][0], "The selected config file could not be parsed.");
        let none = send(&app, "POST", "/api/core/backup/legacy_restore", "{}").await;
        assert_eq!(none["input_errors"][0], "The configuration could not be restored (file upload error).");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn full_restore_keeps_console_flushes_history_and_reboots() {
        fn ok(_: &str) -> &'static str {
            "OK"
        }
        let (socket, seen, handle) = fake_configd(ok, 2);
        let (app, dir) = app_with(CONFIG, socket);
        let file = "<opnsense><system><hostname>restored</hostname><domain>lab</domain><serialspeed>9600</serialspeed><user><name>root</name></user></system><rrddata><rrddatafile><filename>x.rrd</filename><data>cmF3</data></rrddatafile></rrddata></opnsense>";
        let body = json!({"conffile": file, "rebootafterrestore": "on", "keepconsole": "on", "flush_history": "on"}).to_string();
        let result = send(&app, "POST", "/api/core/backup/legacy_restore", &body).await;
        handle.join().unwrap();
        assert_eq!(result["status"], "ok", "{result}");
        assert_eq!(result["savemsg"], "The configuration has been restored. The system is rebooting now. This may take one minute.");
        assert_eq!(*seen.lock().unwrap(), vec!["system flush config_history".to_string(), "&system reboot".to_string()]);
        let text = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(text.contains("<hostname>restored</hostname>"));
        assert!(text.contains("<serialspeed>115200</serialspeed>"), "console settings are kept");
        // Console fields that were absent come back as empty tags, written `<field/>` as PHP does.
        assert!(text.contains("<usevirtualterminal/>") && !text.contains("<usevirtualterminal></usevirtualterminal>"), "{text}");
        assert!(!text.contains("rrddata"));
        assert!(text.contains("System restore flushed local history"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn restore_refuses_readonly_users_bad_files_and_missing_passwords() {
        let (app, dir) = app_with(CONFIG, PathBuf::from("/nonexistent"));
        let bad = send(&app, "POST", "/api/core/backup/legacy_restore", r#"{"conffile":"not xml","flush_history":"on"}"#).await;
        assert_eq!(bad["input_errors"][0], "The configuration could not be restored.");
        assert!(std::fs::read_to_string(dir.join("config.xml")).unwrap().contains("<hostname>fw</hostname>"));
        let nopass = send(&app, "POST", "/api/core/backup/legacy_restore", r#"{"conffile":"x","decrypt":"on"}"#).await;
        assert_eq!(nopass["input_errors"][0], "You must supply the password for decryption.");
        let document = Document::parse(CONFIG).unwrap();
        assert!(has_privilege(&document, "viewer", "user-config-readonly"));
        assert!(!has_privilege(&document, "root", "user-config-readonly"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rrd_import_writes_legacy_data_files() {
        let dir = std::env::temp_dir().join(format!("opn-rrd-{}", crate::tests::uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut document = Document::parse(&format!("<opnsense><rrddata><rrddatafile><filename>../a.rrd</filename><data>{}</data></rrddatafile></rrddata></opnsense>", base64_encode(&deflate_stored(b"RRD")))).unwrap();
        assert!(import_rrd_data(&mut document, &dir));
        assert_eq!(std::fs::read(dir.join("a.rrd")).unwrap(), b"RRD");
        assert!(document.root.child("rrddata").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
