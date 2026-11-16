//! Per-interface DHCP fields, global interface settings apply, and legacy PPP
//! devices. Host interfaces are not created. PPP configure is a configd event.

use opn_model::{ArrayItem, Catalog, Model};
use serde_json::{json, Map, Value};

use super::{configd, finish_write, json_text, load_config, load_feature, write_render, App, Json};

pub fn assignment_set(app: &App, identifier: &str, body: Option<&Value>) -> Json<Value> {
    let Some(posted) = body.and_then(|value| value.get("interface")).and_then(Value::as_object) else {
        return Json(json!({"result": "failed"}));
    };
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let exists = document
        .root
        .child("interfaces")
        .and_then(|interfaces| interfaces.child(identifier))
        .is_some();
    if !exists {
        return Json(json!({"result": "failed", "errorMessage": "not found"}));
    }
    let current_if = document
        .root
        .child("interfaces")
        .and_then(|interfaces| interfaces.child(identifier))
        .map(|element| text_of(element, "if"))
        .unwrap_or_default();
    let posted_if = json_text(posted.get("if"));
    if !posted_if.is_empty() && posted_if != current_if && device_taken(&document, &posted_if) {
        return Json(json!({"result": "failed", "validations": {"interface.if": "Can not assign a device to more interfaces."}}));
    }
    let model = match load_feature("OPNsense/Interfaces/NetworkInterface.xml") {
        Ok(model) => model,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let mut bound = model.bind(&document);
    let Ok((uuid, mut children)) = model.new_item("interface") else {
        return Json(json!({"result": "failed", "errorMessage": "interface model has no row"}));
    };
    let Ok(schema) = model.item_schema("interface") else {
        return Json(json!({"result": "failed", "errorMessage": "interface model has no row"}));
    };
    let mut seed = Map::new();
    seed.insert("identifier".into(), json!(identifier));
    seed.insert("if".into(), json!(current_if));
    if let Err(message) = Model::apply_map(schema, &mut children, &seed) {
        return Json(json!({"result": "failed", "errorMessage": message}));
    }
    if let Err(message) = Model::apply_map(schema, &mut children, posted) {
        return Json(json!({"result": "failed", "errorMessage": message}));
    }
    if model
        .replace_items(
            &mut bound,
            "interface",
            vec![ArrayItem { uuid, children }],
        )
        .is_err()
    {
        return Json(json!({"result": "failed"}));
    }
    let catalog = Catalog::from_document(&document);
    let issues = model.validate_with(&bound, &catalog);
    if !issues.is_empty() {
        let mut validations = Map::new();
        for issue in issues {
            let key = issue
                .reference
                .split('.')
                .next_back()
                .map(|field| format!("interface.{field}"))
                .unwrap_or_else(|| "interface".into());
            validations.insert(key, json!(issue.message));
        }
        return Json(json!({"result": "failed", "validations": validations}));
    }
    {
        let element = document.root.child_mut("interfaces").child_mut(identifier);
        for (key, value) in posted {
            if key == "identifier" || !field_name_ok(key) {
                continue;
            }
            let text = json_text(Some(value));
            element.child_mut(key).set_text(&text);
        }
    }
    finish_write(app, &document, json!({"result": "saved", "uuid": identifier}))
}

pub async fn settings_reconfigure(app: &App) -> Json<Value> {
    let text = {
        let _guard = app.inner.gate.lock().expect("lock");
        let document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
        };
        let duid = document
            .root
            .child("OPNsense")
            .and_then(|node| node.child("Interfaces"))
            .and_then(|node| node.child("settings"))
            .and_then(|node| node.child("dhcp6_duid"))
            .map(|node| node.text())
            .unwrap_or_default();
        format!("# interface settings configure\ndhcp6_duid {duid}\n")
    };
    if let Err(message) = write_render(app, "interface-settings.txt", &text) {
        return Json(json!({"status": "failed", "status_msg": message}));
    }
    let event = "interface settings configure";
    match configd::run(&app.inner.configd_socket, event).await {
        Ok(_) => Json(json!({"status": "ok", "event": event})),
        Err(message) => Json(json!({"status": "failed", "status_msg": message, "event": event})),
    }
}

pub fn ppp_search(app: &App) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"errorMessage": message})),
    };
    let mut rows = Vec::new();
    if let Some(ppps) = document.root.child("ppps") {
        for element in ppps.children_named("ppp") {
            rows.push(json!({
                "uuid": text_of(element, "if"),
                "if": text_of(element, "if"),
                "type": text_of(element, "type"),
                "ports": text_of(element, "ports"),
                "ptpid": text_of(element, "ptpid"),
                "username": text_of(element, "username"),
                "descr": text_of(element, "descr"),
                "mtu": text_of(element, "mtu"),
            }));
        }
    }
    let count = rows.len();
    Json(json!({"rows": rows, "rowCount": count, "total": count, "current": 1}))
}

pub fn ppp_add(app: &App, body: Option<&Value>) -> Json<Value> {
    let map = body.and_then(|value| value.get("ppp")).and_then(Value::as_object);
    let mut kind = json_text(map.and_then(|item| item.get("type")));
    let mut ptpid = json_text(map.and_then(|item| item.get("ptpid")));
    let mut iface = json_text(map.and_then(|item| item.get("if")));
    let ports = json_text(map.and_then(|item| item.get("ports")));
    let username = json_text(map.and_then(|item| item.get("username")));
    let password = json_text(map.and_then(|item| item.get("password")));
    let descr = json_text(map.and_then(|item| item.get("descr")));
    let mtu = json_text(map.and_then(|item| item.get("mtu")));
    if ptpid.is_empty() {
        ptpid = "0".into();
    }
    if kind.is_empty() {
        kind = "pppoe".into();
    }
    if iface.is_empty() {
        iface = format!("{kind}{ptpid}");
    }
    let mut validations = Map::new();
    if !matches!(kind.as_str(), "pppoe" | "pptp" | "l2tp" | "ppp") {
        validations.insert("ppp.type".into(), json!("Choose a valid point-to-point type."));
    }
    if !ptpid.chars().all(|ch| ch.is_ascii_digit()) || ptpid.len() > 4 {
        validations.insert("ppp.ptpid".into(), json!("The PPP id must be a number."));
    }
    if iface != format!("{kind}{ptpid}") {
        validations.insert("ppp.if".into(), json!("The interface name must be the type plus the PPP id."));
    }
    if !device_ok(&ports) {
        validations.insert("ppp.ports".into(), json!("Specify a valid port device."));
    }
    if username.is_empty() || username.chars().count() > 255 || username.contains(['\n', '\r']) {
        validations.insert("ppp.username".into(), json!("A username is required."));
    }
    if password.is_empty() || password.contains(['\n', '\r']) {
        validations.insert("ppp.password".into(), json!("A password is required."));
    }
    if !descr.is_empty() && (descr.contains(['\n', '<', '>']) || descr.chars().count() > 255) {
        validations.insert("ppp.descr".into(), json!("The description contains invalid characters."));
    }
    if !mtu.is_empty() && !mtu_ok(&mtu) {
        validations.insert("ppp.mtu".into(), json!("The MTU must be greater than 576 bytes and less than 65535."));
    }
    if !validations.is_empty() {
        return Json(json!({"result": "failed", "validations": validations}));
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    if ppp_names(&document).iter().any(|name| name == &iface) {
        return Json(json!({"result": "failed", "validations": {"ppp.if": "This PPP interface already exists."}}));
    }
    let element = document.root.child_mut("ppps").append_element("ppp");
    element.append_element("ptpid").set_text(&ptpid);
    element.append_element("if").set_text(&iface);
    element.append_element("type").set_text(&kind);
    element.append_element("ports").set_text(&ports);
    element.append_element("username").set_text(&username);
    element.append_element("password").set_text(&b64(&password));
    if !descr.is_empty() {
        element.append_element("descr").set_text(&descr);
    }
    if !mtu.is_empty() {
        element.append_element("mtu").set_text(&mtu);
    }
    finish_write(app, &document, json!({"result": "saved", "uuid": iface}))
}

pub fn ppp_del(app: &App, iface: &str) -> Json<Value> {
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match load_config(app) {
        Ok(document) => document,
        Err(message) => return Json(json!({"result": "failed", "errorMessage": message})),
    };
    let found = document
        .root
        .child("ppps")
        .is_some_and(|ppps| ppps.children_named("ppp").any(|element| text_of(element, "if") == iface));
    if !found {
        return Json(json!({"result": "failed", "errorMessage": "not found"}));
    }
    document
        .root
        .child_mut("ppps")
        .retain_elements(|element| !(element.name == "ppp" && text_of(element, "if") == iface));
    finish_write(app, &document, json!({"result": "deleted"}))
}

pub async fn ppp_reconfigure(app: &App, iface: &str) -> Json<Value> {
    let text = {
        let _guard = app.inner.gate.lock().expect("lock");
        let document = match load_config(app) {
            Ok(document) => document,
            Err(message) => return Json(json!({"status": "failed", "status_msg": message})),
        };
        let Some(element) = document
            .root
            .child("ppps")
            .and_then(|ppps| ppps.children_named("ppp").find(|element| text_of(element, "if") == iface))
        else {
            return Json(json!({"status": "failed", "status_msg": "not found"}));
        };
        format!(
            "# interface ppp configure {iface}\ntype {}\nports {}\n",
            text_of(element, "type"),
            text_of(element, "ports")
        )
    };
    if let Err(message) = write_render(app, "ppp-configure.txt", &text) {
        return Json(json!({"status": "failed", "status_msg": message}));
    }
    let event = format!("interface ppp configure {iface}");
    match configd::run(&app.inner.configd_socket, &event).await {
        Ok(_) => Json(json!({"status": "ok", "event": event})),
        Err(message) => Json(json!({"status": "failed", "status_msg": message, "event": event})),
    }
}

fn text_of(element: &opn_model::Element, name: &str) -> String {
    element.child(name).map(|node| node.text()).unwrap_or_default()
}

fn field_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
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

fn device_taken(document: &opn_model::Document, device: &str) -> bool {
    document
        .root
        .child("interfaces")
        .is_some_and(|interfaces| interfaces.element_children().any(|element| text_of(element, "if") == device))
}

fn ppp_names(document: &opn_model::Document) -> Vec<String> {
    document
        .root
        .child("ppps")
        .map(|ppps| {
            ppps.children_named("ppp")
                .map(|element| text_of(element, "if"))
                .filter(|name| !name.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn b64(input: &str) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = input.as_bytes();
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= bytes.len() {
        let value = ((bytes[index] as u32) << 16) | ((bytes[index + 1] as u32) << 8) | bytes[index + 2] as u32;
        out.push(TABLE[((value >> 18) & 63) as usize] as char);
        out.push(TABLE[((value >> 12) & 63) as usize] as char);
        out.push(TABLE[((value >> 6) & 63) as usize] as char);
        out.push(TABLE[(value & 63) as usize] as char);
        index += 3;
    }
    if index < bytes.len() {
        let remain = bytes.len() - index;
        let mut value = (bytes[index] as u32) << 16;
        if remain == 2 {
            value |= (bytes[index + 1] as u32) << 8;
        }
        out.push(TABLE[((value >> 18) & 63) as usize] as char);
        out.push(TABLE[((value >> 12) & 63) as usize] as char);
        if remain == 2 {
            out.push(TABLE[((value >> 6) & 63) as usize] as char);
            out.push('=');
        } else {
            out.push('=');
            out.push('=');
        }
    }
    out
}
