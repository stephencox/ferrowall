//! Factory defaults, the setup wizard, ZFS snapshot records, and trust
//! material. Factory reset and snapshot commands are sent to configd only.
//! This host's ZFS pool and trust store are not changed.

use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::{
    configd, drop_system_child, json_text, load_config, load_feature, put_system_text, store_config,
    write_render, App, Json,
};
use opn_model::{Document, Model};

pub fn defaults_get() -> Json<Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/config-default.xml");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let ip = Document::parse(&text)
        .ok()
        .and_then(|document| {
            document
                .root
                .child("interfaces")
                .and_then(|interfaces| interfaces.child("lan"))
                .and_then(|lan| lan.child("ipaddr"))
                .map(|node| node.text())
        })
        .filter(|ip| !ip.is_empty())
        .unwrap_or_else(|| "192.168.1.1".into());
    Json(json!({"default_ip": ip}))
}

pub fn installed_sections(app: &App) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"status": "failed", "errorMessage": message})),
    };
    let mut items: Vec<Value> = document
        .root
        .element_children()
        .map(|element| json!({"id": element.name, "description": element.name}))
        .collect();
    items.sort_by_key(|left| json_text(left.get("id")));
    Json(json!({"items": items}))
}

pub async fn factory_defaults(app: &App) -> Json<Value> {
    let event = "system reset_factory_defaults";
    match configd::run(&app.inner.configd_socket, event).await {
        Ok(_) => Json(json!({"status": "ok", "event": event})),
        Err(message) => Json(json!({"status": "failed", "status_msg": message, "event": event})),
    }
}

pub fn reset_sections(app: &App, body: Option<&Value>) -> Json<Value> {
    let Some(items) = body.and_then(|value| value.get("items")).and_then(Value::as_array) else {
        return Json(json!({"status": "failed"}));
    };
    if items.is_empty() {
        return Json(json!({"status": "failed"}));
    }
    let names: Vec<String> = items.iter().map(|item| json_text(Some(item))).collect();
    if names.iter().any(|name| !section_name_ok(name)) {
        return Json(json!({"status": "failed", "validations": {"items": "Unknown configuration section."}}));
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"status": "failed", "errorMessage": message})),
    };
    for name in &names {
        document.root.retain_elements(|element| element.name != *name);
    }
    if let Err(message) = store_config(app, &document) {
        return Json(json!({"status": "failed", "errorMessage": message}));
    }
    Json(json!({"status": "ok"}))
}

pub fn wizard_get(_app: &App) -> Json<Value> {
    let model = match load_feature("OPNsense/Core/InitialSetup.xml") {
        Ok(model) => model,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let document = Document::parse("<opnsense/>").unwrap_or_else(|_| Document::parse("<opnsense/>").expect("empty"));
    let bound = model.bind(&document);
    Json(json!({"wizard": Model::present_item(&model.items, &bound.nodes)}))
}

pub async fn wizard_configure(app: &App, body: Option<&Value>) -> Json<Value> {
    let Some(map) = body.and_then(|value| value.get("wizard")).and_then(Value::as_object) else {
        return Json(json!({"result": "failed"}));
    };
    let rendered = {
        let _guard = app.inner.gate.lock().expect("lock");
        let model = match load_feature("OPNsense/Core/InitialSetup.xml") {
            Ok(model) => model,
            Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
        };
        let empty = match Document::parse("<opnsense/>") {
            Ok(document) => document,
            Err(err) => return Json(json!({"result": "failed", "errorMessage": err.to_string()})),
        };
        let mut bound = model.bind(&empty);
        if let Err(message) = Model::apply_map(&model.items, &mut bound.nodes, map) {
            return Json(json!({"result": "failed", "errorMessage": message}));
        }
        let issues = model.validate(&bound);
        if !issues.is_empty() {
            let mut validations = Map::new();
            for issue in issues {
                validations.insert(format!("wizard.{}", issue.reference), Value::String(issue.message));
            }
            return Json(json!({"result": "failed", "validations": validations}));
        }
        let mut document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
        };
        put_system_text(&mut document, "hostname", &json_text(map.get("hostname")));
        put_system_text(&mut document, "domain", &json_text(map.get("domain")));
        put_system_text(&mut document, "timezone", &json_text(map.get("timezone")));
        put_system_text(&mut document, "language", &json_text(map.get("language")));
        put_system_text(&mut document, "dnsallowoverride", &json_text(map.get("dnsallowoverride")));
        let servers = json_text(map.get("dns_servers"));
        if !servers.is_empty() {
            drop_system_child(&mut document, "dnsserver");
            for server in servers.split(',').map(str::trim).filter(|part| !part.is_empty()) {
                document.root.child_mut("system").append_element("dnsserver").set_text(server);
            }
        }
        document.root.retain_elements(|element| element.name != "trigger_initial_wizard");
        if let Err(message) = store_config(app, &document) {
            return Json(json!({"result": "failed", "errorMessage": message}));
        }
        format!(
            "# wizard\nhostname {}\ndomain {}\n",
            json_text(map.get("hostname")),
            json_text(map.get("domain"))
        )
    };
    if let Err(message) = write_render(app, "wizard.txt", &rendered) {
        return Json(json!({"result": "saved", "status": "failed", "status_msg": message}));
    }
    let event = "service reload delay";
    match configd::run(&app.inner.configd_socket, event).await {
        Ok(body) => Json(json!({"result": "saved", "status": "ok", "event": event, "replies": [{"event": event, "reply": body}]})),
        Err(message) => Json(json!({"result": "saved", "status": "failed", "status_msg": message, "event": event})),
    }
}

pub fn snapshots_supported() -> Json<Value> {
    Json(json!({"supported": false}))
}

pub fn snapshots_search(app: &App) -> Json<Value> {
    let mut rows: Vec<Value> = snapshot_rows(app)
        .into_iter()
        .map(|row| json!({"uuid": row.uuid, "name": row.name, "note": row.note, "active": row.active}))
        .collect();
    rows.sort_by_key(|left| json_text(left.get("name")));
    let count = rows.len();
    Json(json!({"rows": rows, "rowCount": count, "total": count, "current": 1}))
}

pub async fn snapshots_add(app: &App, body: Option<&Value>) -> Json<Value> {
    let map = body.and_then(|value| value.get("snapshot")).or(body);
    let name = json_text(map.and_then(|item| item.get("name")));
    let note = json_text(map.and_then(|item| item.get("note")));
    if !snapshot_name_ok(&name) {
        return Json(json!({"status": "failed", "result": "failed", "validations": {"name": "Invalid name specified"}}));
    }
    let mut rows = snapshot_rows(app);
    if rows.iter().any(|row| row.name == name) {
        return Json(json!({"status": "failed", "result": "failed", "validations": {"name": "A snapshot already exists by this name"}}));
    }
    let uuid = format!("{:032x}", now_nanos());
    let active = if rows.is_empty() { "N" } else { "-" };
    rows.push(Snapshot { uuid: uuid.clone(), name: name.clone(), note, active: active.into() });
    if let Err(message) = save_snapshots(app, &rows) {
        return Json(json!({"result": "failed", "errorMessage": message}));
    }
    let event = format!("zfs snapshot create {name}");
    match configd::run(&app.inner.configd_socket, &event).await {
        Ok(_) => Json(json!({"result": "saved", "status": "ok", "uuid": uuid, "event": event})),
        Err(message) => Json(json!({"result": "saved", "status": "failed", "status_msg": message, "event": event})),
    }
}

pub async fn snapshots_del(app: &App, uuid: &str) -> Json<Value> {
    let mut rows = snapshot_rows(app);
    let Some(index) = rows.iter().position(|row| row.uuid == uuid) else {
        return Json(json!({"result": "failed", "errorMessage": "Snapshot not found"}));
    };
    if rows[index].active != "-" {
        return Json(json!({"result": "failed", "errorMessage": "Cannot delete active snapshot"}));
    }
    let name = rows[index].name.clone();
    rows.remove(index);
    if let Err(message) = save_snapshots(app, &rows) {
        return Json(json!({"result": "failed", "errorMessage": message}));
    }
    let event = format!("zfs snapshot destroy {name}");
    match configd::run(&app.inner.configd_socket, &event).await {
        Ok(_) => Json(json!({"result": "deleted", "status": "ok", "event": event})),
        Err(message) => Json(json!({"result": "deleted", "status": "failed", "status_msg": message, "event": event})),
    }
}

pub async fn trust_reconfigure(app: &App) -> Json<Value> {
    let text = {
        let _guard = app.inner.gate.lock().expect("lock");
        let document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
        };
        format!("# system trust configure\n{}", document.to_xml().unwrap_or_default())
    };
    if let Err(message) = write_render(app, "trust-configure.txt", &text) {
        return Json(json!({"status": "failed", "status_msg": message}));
    }
    for event in ["system trust configure", "cron restart"] {
        if let Err(message) = configd::run(&app.inner.configd_socket, event).await {
            return Json(json!({"status": "failed", "status_msg": message, "event": event}));
        }
    }
    Json(json!({"status": "ok", "event": "system trust configure"}))
}

pub async fn trust_cert_add(app: &App, body: Option<&Value>) -> Json<Value> {
    trust_material_add(app, body, "cert").await
}

pub async fn trust_ca_add(app: &App, body: Option<&Value>) -> Json<Value> {
    trust_material_add(app, body, "ca").await
}

async fn trust_material_add(app: &App, body: Option<&Value>, kind: &str) -> Json<Value> {
    let mut owned = body.cloned().unwrap_or_else(|| json!({}));
    let descr = json_text(owned.get(kind).and_then(|item| item.get("descr")));
    let posted_crt = json_text(owned.get(kind).and_then(|item| item.get("crt")));
    if !posted_crt.is_empty() && !posted_crt.contains("BEGIN CERTIFICATE") {
        return Json(json!({
            "result": "failed",
            "validations": { format!("{kind}.crt"): "Invalid certificate." }
        }));
    }
    if posted_crt.is_empty() && !descr.is_empty() {
        let common = json_text(owned.get(kind).and_then(|item| item.get("commonname")));
        let cn = if common.is_empty() { descr.clone() } else { common };
        if cn.contains(['/', '\n', '\r']) {
            return Json(json!({
                "result": "failed",
                "validations": { format!("{kind}.commonname"): "Invalid common name." }
            }));
        }
        let Some((crt, prv)) = openssl_cert(&cn, kind == "ca") else {
            return Json(json!({"result": "failed", "errorMessage": "openssl did not create a certificate"}));
        };
        if let Some(item) = owned.as_object_mut().and_then(|root| root.get_mut(kind)).and_then(Value::as_object_mut) {
            item.insert("crt".into(), Value::String(crt));
            item.insert("prv".into(), Value::String(prv));
            if json_text(item.get("refid")).is_empty() {
                item.insert("refid".into(), Value::String(refid()));
            }
        }
    }
    super::api_call(app, "trust", kind, "add", None, Some(owned)).await
}

fn section_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name != "system"
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn snapshot_name_ok(name: &str) -> bool {
    name != "."
        && name != ".."
        && !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn now_nanos() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|duration| duration.as_nanos()).unwrap_or(0)
}

fn refid() -> String {
    format!("{:013x}", now_nanos() & 0x000f_ffff_ffff_ffff)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Snapshot {
    uuid: String,
    name: String,
    note: String,
    active: String,
}

fn snapshot_dir(app: &App) -> PathBuf {
    app.inner.config_path.parent().unwrap_or_else(|| std::path::Path::new(".")).join("snapshots")
}

fn snapshot_rows(app: &App) -> Vec<Snapshot> {
    let path = snapshot_dir(app).join("snapshots.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

fn save_snapshots(app: &App, rows: &[Snapshot]) -> Result<(), String> {
    let dir = snapshot_dir(app);
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let text = serde_json::to_string_pretty(rows).map_err(|err| err.to_string())?;
    std::fs::write(dir.join("snapshots.json"), text).map_err(|err| err.to_string())
}

fn openssl_cert(common_name: &str, ca: bool) -> Option<(String, String)> {
    let dir = std::env::temp_dir().join(format!("opn-cert-{}", now_nanos()));
    std::fs::create_dir_all(&dir).ok()?;
    let key = dir.join("key.pem");
    let cert = dir.join("cert.pem");
    let mut args = vec![
        "req".to_string(),
        "-x509".into(),
        "-newkey".into(),
        "rsa:2048".into(),
        "-keyout".into(),
        key.to_string_lossy().into(),
        "-out".into(),
        cert.to_string_lossy().into(),
        "-days".into(),
        "30".into(),
        "-nodes".into(),
        "-subj".into(),
        format!("/CN={common_name}"),
    ];
    if ca {
        args.push("-addext".into());
        args.push("basicConstraints=critical,CA:TRUE".into());
    }
    let status = Command::new("openssl")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .args(args)
        .status()
        .ok()?;
    let crt = std::fs::read_to_string(&cert).ok();
    let prv = std::fs::read_to_string(&key).ok();
    let _ = std::fs::remove_dir_all(&dir);
    if !status.success() {
        return None;
    }
    let crt = crt?;
    let prv = prv?;
    if !crt.contains("BEGIN CERTIFICATE") || !prv.contains("PRIVATE KEY") {
        return None;
    }
    Some((crt, prv))
}

pub fn crl_search(app: &App) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"errorMessage": message})),
    };
    let mut rows = Vec::new();
    for crl in document.root.children_named("crl") {
        rows.push(json!({
            "uuid": text_child(crl, "refid"),
            "caref": text_child(crl, "caref"),
            "descr": text_child(crl, "descr"),
            "crlmethod": text_child(crl, "crlmethod"),
        }));
    }
    let count = rows.len();
    Json(json!({"rows": rows, "rowCount": count, "total": count, "current": 1}))
}

pub fn crl_set(app: &App, caref: &str, body: Option<&Value>) -> Json<Value> {
    let map = body.and_then(|value| value.get("crl")).and_then(Value::as_object);
    let method = json_text(map.and_then(|item| item.get("crlmethod")));
    let descr = json_text(map.and_then(|item| item.get("descr")));
    let text = json_text(map.and_then(|item| item.get("text")));
    let mut validations = Map::new();
    if method != "internal" && method != "existing" {
        validations.insert("crl.crlmethod".into(), json!(format!("Invalid method {method}")));
    }
    if descr.is_empty() || descr.chars().count() > 255 {
        validations.insert(
            "crl.descr".into(),
            json!("Description should be a string between 1 and 255 characters."),
        );
    }
    if !validations.is_empty() {
        return Json(json!({"result": "failed", "validations": validations}));
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let signed = if method == "internal" {
        let Some((crt, prv)) = authority_pem(&document, caref) else {
            return Json(json!({"result": "failed", "validations": {"crl.caref": "Certificate does not seem to exist"}}));
        };
        match openssl_crl(&crt, &prv) {
            Ok(pem) => pem,
            Err(message) => {
                return Json(json!({"result": "failed", "validations": {"crl.caref": message}}));
            }
        }
    } else if crl_pem_ok(&text) {
        text
    } else {
        return Json(json!({"result": "failed", "validations": {"crl.text": "Invalid CRL provided."}}));
    };
    document.root.retain_elements(|element| {
        !(element.name == "crl" && text_child(element, "caref") == caref)
    });
    let crl = document.root.append_element("crl");
    crl.append_element("refid").set_text(&refid());
    crl.append_element("caref").set_text(caref);
    crl.append_element("descr").set_text(&descr);
    crl.append_element("crlmethod").set_text(&method);
    crl.append_element("lifetime").set_text("9999");
    crl.append_element("serial").set_text("1");
    crl.append_element("text").set_text(&signed);
    super::finish_write(app, &document, json!({"result": "saved"}))
}

pub fn assignment_search(app: &App) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"errorMessage": message})),
    };
    let mut rows = Vec::new();
    if let Some(interfaces) = document.root.child("interfaces") {
        for element in interfaces.element_children() {
            rows.push(json!({
                "uuid": element.name,
                "identifier": element.name,
                "descr": text_child(element, "descr"),
                "if": text_child(element, "if"),
                "enable": text_child(element, "enable"),
                "mtu": text_child(element, "mtu"),
                "type4": text_child(element, "type4"),
                "dhcphostname": text_child(element, "dhcphostname"),
                "dhcp_request_options": text_child(element, "dhcp_request_options"),
            }));
        }
    }
    let count = rows.len();
    Json(json!({"rows": rows, "rowCount": count, "total": count, "current": 1}))
}

pub fn assignment_add(app: &App, body: Option<&Value>) -> Json<Value> {
    let map = body.and_then(|value| value.get("interface")).and_then(Value::as_object);
    let identifier = json_text(map.and_then(|item| item.get("identifier")));
    let descr = json_text(map.and_then(|item| item.get("descr")));
    let device = json_text(map.and_then(|item| item.get("if")));
    let mtu = json_text(map.and_then(|item| item.get("mtu")));
    let kind = json_text(map.and_then(|item| item.get("type4")));
    let address = json_text(map.and_then(|item| item.get("ipaddr")));
    let mut validations = Map::new();
    if !identifier_ok(&identifier) {
        validations.insert("interface.identifier".into(), json!("Invalid interface name."));
    }
    if !descr.is_empty() && !descr.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        validations.insert("interface.descr".into(), json!("Device descriptions may only contain letters, digits, and _."));
    }
    if !device_ok(&device) {
        validations.insert("interface.if".into(), json!("Specify a valid device."));
    }
    if !mtu.is_empty() && !mtu_ok(&mtu) {
        validations.insert("interface.mtu".into(), json!("The MTU must be greater than 576 bytes and less than 65535."));
    }
    if !kind.is_empty() && !matches!(kind.as_str(), "static" | "dhcp" | "pppoe" | "ppp") {
        validations.insert("interface.type4".into(), json!("Choose a valid IPv4 configuration type."));
    }
    if !address.is_empty() && !cidr4_ok(&address) {
        validations.insert("interface.ipaddr".into(), json!("Please specify a valid address and cidr mask to use."));
    }
    if !validations.is_empty() {
        return Json(json!({"result": "failed", "validations": validations}));
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    if interface_names(&document).iter().any(|name| name == &identifier) {
        return Json(json!({"result": "failed", "validations": {"interface.identifier": "Device descriptions must be unique."}}));
    }
    if device_names(&document).iter().any(|name| name == &device) {
        return Json(json!({"result": "failed", "validations": {"interface.if": "Can not assign a device to more interfaces."}}));
    }
    let element = document.root.child_mut("interfaces").append_element(&identifier);
    element.append_element("descr").set_text(&descr);
    element.append_element("if").set_text(&device);
    element.append_element("enable").set_text(if json_text(map.and_then(|item| item.get("enable"))) == "0" { "0" } else { "1" });
    element.append_element("lock").set_text(if json_text(map.and_then(|item| item.get("lock"))) == "1" { "1" } else { "0" });
    if !kind.is_empty() {
        element.append_element("type4").set_text(&kind);
    }
    if !mtu.is_empty() {
        element.append_element("mtu").set_text(&mtu);
    }
    if !address.is_empty() {
        element.append_element("ipaddr").set_text(&address);
    }
    super::finish_write(app, &document, json!({"result": "saved", "uuid": identifier}))
}

pub fn assignment_del(app: &App, identifier: &str) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let locked = {
        let Some(interfaces) = document.root.child("interfaces") else {
            return Json(json!({"result": "failed", "errorMessage": "not found"}));
        };
        let Some(element) = interfaces.child(identifier) else {
            return Json(json!({"result": "failed", "errorMessage": "not found"}));
        };
        text_child(element, "lock") == "1"
    };
    if locked {
        return Json(json!({"result": "failed", "errorMessage": "Interface locked, unset lock first before removal"}));
    }
    document
        .root
        .child_mut("interfaces")
        .retain_elements(|element| element.name != identifier);
    super::finish_write(app, &document, json!({"result": "deleted"}))
}

pub async fn assignment_reconfigure(app: &App) -> Json<Value> {
    let text = {
        let _guard = app.inner.gate.lock().expect("lock");
        let document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
        };
        let mut out = String::from("# interface apply\n");
        if let Some(interfaces) = document.root.child("interfaces") {
            for element in interfaces.element_children() {
                out.push_str(&format!("{} {}\n", element.name, text_child(element, "if")));
            }
        }
        out
    };
    if let Err(message) = write_render(app, "interface-apply.txt", &text) {
        return Json(json!({"status": "failed", "status_msg": message}));
    }
    for event in ["interface apply", "filter reload skip_alias"] {
        if let Err(message) = configd::run(&app.inner.configd_socket, event).await {
            return Json(json!({"status": "failed", "status_msg": message, "event": event}));
        }
    }
    Json(json!({"status": "ok", "event": "interface apply"}))
}

pub async fn firewall_settings_reconfigure(app: &App) -> Json<Value> {
    let text = {
        let _guard = app.inner.gate.lock().expect("lock");
        let document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
        };
        let optimization = document
            .root
            .child("OPNsense")
            .and_then(|node| node.child("Firewall"))
            .and_then(|node| node.child("Filter"))
            .and_then(|node| node.child("settings"))
            .and_then(|node| node.child("filter"))
            .and_then(|node| node.child("optimization"))
            .map(|node| node.text())
            .unwrap_or_default();
        format!("# filter reload skip_alias\noptimization {optimization}\n")
    };
    if let Err(message) = write_render(app, "firewall-settings.txt", &text) {
        return Json(json!({"status": "failed", "status_msg": message}));
    }
    let events = [
        "cron restart",
        "service restart sysctl",
        "template reload OPNsense/Filter",
        "filter reload skip_alias",
    ];
    for event in events {
        if let Err(message) = configd::run(&app.inner.configd_socket, event).await {
            return Json(json!({"status": "failed", "status_msg": message, "event": event}));
        }
    }
    Json(json!({"status": "ok", "event": "filter reload skip_alias"}))
}

fn text_child(element: &opn_model::Element, name: &str) -> String {
    element.child(name).map(|node| node.text()).unwrap_or_default()
}

fn authority_pem(document: &Document, caref: &str) -> Option<(String, String)> {
    let mut found = None;
    let mut stack = vec![&document.root];
    while let Some(element) = stack.pop() {
        if element.name == "ca" && text_child(element, "refid") == caref {
            // config.xml stores certificate material base64-encoded (PHP `base64_encode`).
            let crt = pem_text(&text_child(element, "crt"));
            let prv = pem_text(&text_child(element, "prv"));
            if !crt.is_empty() && !prv.is_empty() {
                found = Some((crt, prv));
            }
        }
        for child in element.element_children() {
            stack.push(child);
        }
    }
    found
}

/// PEM as stored: either the PEM itself or its base64 encoding.
fn pem_text(stored: &str) -> String {
    if stored.contains("-----BEGIN") {
        return stored.to_string();
    }
    let mut out = Vec::new();
    let (mut buffer, mut bits) = (0u32, 0);
    for ch in stored.bytes() {
        let value = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn openssl_crl(cert_pem: &str, key_pem: &str) -> Result<String, String> {
    let dir = std::env::temp_dir().join(format!("opn-crl-{}", now_nanos()));
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let cert = dir.join("ca.crt");
    let key = dir.join("ca.key");
    let out = dir.join("crl.pem");
    let cnf = dir.join("openssl.cnf");
    std::fs::write(&cert, cert_pem).map_err(|err| err.to_string())?;
    std::fs::write(&key, key_pem).map_err(|err| err.to_string())?;
    std::fs::write(dir.join("index.txt"), "").map_err(|err| err.to_string())?;
    std::fs::write(dir.join("crlnumber"), "01\n").map_err(|err| err.to_string())?;
    let dir_s = dir.to_string_lossy();
    std::fs::write(
        &cnf,
        format!(
            "[ ca ]\ndefault_ca = CA_default\n[ CA_default ]\ndatabase = {dir_s}/index.txt\ncrlnumber = {dir_s}/crlnumber\ncertificate = {dir_s}/ca.crt\nprivate_key = {dir_s}/ca.key\ndefault_md = sha256\ndefault_days = 30\ndefault_crl_days = 30\nunique_subject = no\n"
        ),
    )
    .map_err(|err| err.to_string())?;
    let output = Command::new("openssl")
        .args([
            "ca",
            "-batch",
            "-config",
            &cnf.to_string_lossy(),
            "-gencrl",
            "-out",
            &out.to_string_lossy(),
        ])
        .output()
        .map_err(|err| err.to_string())?;
    let text = std::fs::read_to_string(&out).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    if output.status.success() && text.contains("BEGIN X509 CRL") {
        return Ok(text);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(if stderr.trim().is_empty() {
        "CRL was not signed".into()
    } else {
        stderr.lines().last().unwrap_or("CRL was not signed").to_string()
    })
}

fn crl_pem_ok(pem: &str) -> bool {
    if !pem.contains("BEGIN X509 CRL") {
        return false;
    }
    let dir = std::env::temp_dir().join(format!("opn-crl-check-{}", now_nanos()));
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let path = dir.join("crl.pem");
    if std::fs::write(&path, pem).is_err() {
        return false;
    }
    let ok = Command::new("openssl")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .args(["crl", "-in", &path.to_string_lossy(), "-noout"])
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    let _ = std::fs::remove_dir_all(&dir);
    ok
}

fn identifier_ok(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 16
        && bytes[0].is_ascii_lowercase()
        && bytes.iter().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
}

fn device_ok(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= 2
        && bytes[0].is_ascii_lowercase()
        && bytes.iter().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        && bytes.last().is_some_and(|byte| byte.is_ascii_digit())
}

fn mtu_ok(value: &str) -> bool {
    value.parse::<u32>().ok().is_some_and(|number| (576..=65535).contains(&number))
        && !(value.len() > 1 && value.starts_with('0'))
}

fn cidr4_ok(value: &str) -> bool {
    let Some((address, bits)) = value.split_once('/') else {
        return false;
    };
    super::ip_ok(address)
        && !address.contains(':')
        && bits.parse::<u8>().ok().is_some_and(|number| number <= 32)
}

fn interface_names(document: &Document) -> Vec<String> {
    document
        .root
        .child("interfaces")
        .map(|interfaces| interfaces.element_children().map(|element| element.name.clone()).collect())
        .unwrap_or_default()
}

fn device_names(document: &Document) -> Vec<String> {
    document
        .root
        .child("interfaces")
        .map(|interfaces| {
            interfaces
                .element_children()
                .map(|element| text_child(element, "if"))
                .filter(|name| !name.is_empty())
                .collect()
        })
        .unwrap_or_default()
}
