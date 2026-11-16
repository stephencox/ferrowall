//! System: Configuration: Wizard (`Core\Api\InitialSetupController` over the
//! `:memory:` model `Core\InitialSetup`): `get` reads the current settings
//! as `InitialSetup::init()` does, `set` validates one step without writing,
//! `configure` validates, applies `updateConfig()` (general, WAN, LAN, root
//! password, deployment type), drops `trigger_initial_wizard` and sends a
//! detached `service reload delay`; `abort` only drops the trigger.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use axum::response::Response;
use opn_model::{ArrayItem, Document, Element, FieldKind, Model, NodeKind, NodeSchema, NodeValue};
use serde_json::{json, Map, Value};

use super::{configd_json, configd_text, reply, value_text};
use crate::areas::Request;
use crate::App;

/// The 26.7 model, used in tests and when the models tree lacks it.
const BUNDLED: &str = include_str!("../../../testdata/system/wizard_InitialSetup.xml");

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "core" || request.controller != "initial_setup" {
        return None;
    }
    let post = !request.is_get;
    let value = match request.action {
        "get" => {
            let lists = Lists::fetch(app).await;
            match (wizard_model(), crate::load_config(app)) {
                (Ok(model), Ok(document)) => json!({"wizard": present(&model.items, &initial(&model, &document).nodes, &lists)}),
                (Err(message), _) | (_, Err(message)) => json!({"result": "failed", "errorMessage": message}),
            }
        }
        "set" => {
            if !post {
                return Some(reply(json!({"result": "failed"})));
            }
            let lists = Lists::fetch(app).await;
            match validated(app, request.body, &lists) {
                Ok(_) => json!({"result": "saved"}),
                Err(result) => result,
            }
        }
        "configure" => {
            if !post {
                return Some(reply(json!({"result": "failed"})));
            }
            let lists = Lists::fetch(app).await;
            let bound = match validated(app, request.body, &lists) {
                Ok(bound) => bound,
                Err(result) => return Some(reply(result)),
            };
            let outcome = {
                let _guard = app.inner.gate.lock().expect("lock");
                crate::load_config(app).and_then(|mut document| {
                    update_config(&mut document, &Values(&bound.nodes))?;
                    document.root.retain_elements(|element| element.name != "trigger_initial_wizard");
                    super::backup::write_config(app, &mut document, "/api/core/initial_setup/configure made changes")
                })
            };
            if let Err(message) = outcome {
                return Some(reply(json!({"result": "failed", "errorMessage": message})));
            }
            configd_text(app, "&service reload delay").await;
            json!({"status": "done"})
        }
        // index.php reads $config['trigger_initial_wizard'] server-side; the
        // React index page asks for it here.
        "status" => {
            let trigger = crate::load_config(app).is_ok_and(|document| document.root.child("trigger_initial_wizard").is_some());
            json!({"trigger_initial_wizard": trigger})
        }
        "abort" => {
            if post {
                let _guard = app.inner.gate.lock().expect("lock");
                if let Ok(mut document) = crate::load_config(app) {
                    if document.root.child("trigger_initial_wizard").is_some() {
                        document.root.retain_elements(|element| element.name != "trigger_initial_wizard");
                        let _ = super::backup::write_config(app, &mut document, "/api/core/initial_setup/abort made changes");
                    }
                }
            }
            json!({"result": "done"})
        }
        _ => return None,
    };
    Some(reply(value))
}

fn wizard_model() -> Result<Model, String> {
    if cfg!(test) {
        return Model::parse(BUNDLED).map_err(|err| err.to_string());
    }
    crate::load_feature("OPNsense/Core/InitialSetup.xml").or_else(|_| Model::parse(BUNDLED).map_err(|err| err.to_string()))
}

/// The `ConfigdPopulateAct` option lists (`system list locales` / `timezones`).
#[derive(Default)]
pub(super) struct Lists {
    pub language: Vec<(String, String)>,
    pub timezone: Vec<(String, String)>,
}

impl Lists {
    async fn fetch(app: &App) -> Self {
        let pairs = |value: Option<Value>| -> Vec<(String, String)> {
            let mut items: Vec<(String, String)> = match value {
                Some(Value::Object(map)) => map.into_iter().map(|(key, label)| (key, value_text(&label))).collect(),
                _ => Vec::new(),
            };
            items.sort_by(|left, right| left.0.cmp(&right.0));
            items
        };
        Lists { language: pairs(configd_json(app, "system list locales").await), timezone: pairs(configd_json(app, "system list timezones").await) }
    }

    fn for_field(&self, name: &str) -> Option<&[(String, String)]> {
        match name {
            "language" => Some(&self.language),
            "timezone" => Some(&self.timezone),
            _ => None,
        }
    }
}

/// `getConfigItem($path, $isBoolean)`.
fn config_item(document: &Document, path: &str, boolean: bool) -> String {
    let steps: Vec<&str> = path.split('.').collect();
    let mut cursor = &document.root;
    for step in &steps[..steps.len() - 1] {
        match cursor.child(step) {
            Some(next) => cursor = next,
            None => return if boolean { "0".into() } else { String::new() },
        }
    }
    let found: Vec<String> = cursor.children_named(steps[steps.len() - 1]).map(Element::text).collect();
    match found.len() {
        0 => if boolean { "0".into() } else { String::new() },
        1 if boolean && found[0].is_empty() => "0".into(),
        1 => found[0].clone(),
        _ => found.join(","),
    }
}

/// `InitialSetup::init()`: the model's defaults overlaid with config.xml.
fn initial(model: &Model, document: &Document) -> opn_model::Bound {
    let empty = Document::parse("<opnsense/>").expect("static xml");
    let mut bound = model.bind(&empty);
    let item = |path: &str| config_item(document, path, false);
    let flag = |path: &str| config_item(document, path, true);
    let mut wan = Map::new();
    let wan_if = item("interfaces.wan.if");
    let ipv4_type = if wan_if.starts_with("pppoe") {
        "pppoe"
    } else if item("interfaces.wan.ipaddr") == "dhcp" {
        "dhcp"
    } else {
        "static"
    };
    wan.insert("ipv4_type".into(), json!(ipv4_type));
    for key in ["spoofmac", "mtu", "mss", "dhcphostname"] {
        wan.insert(key.into(), json!(item(&format!("interfaces.wan.{key}"))));
    }
    for key in ["blockpriv", "blockbogons"] {
        wan.insert(key.into(), json!(flag(&format!("interfaces.wan.{key}"))));
    }
    if ipv4_type == "static" {
        wan.insert("ipaddr".into(), json!(format!("{}/{}", item("interfaces.wan.ipaddr"), item("interfaces.wan.subnet"))));
    } else if ipv4_type == "pppoe" {
        if let Some(ppps) = document.root.child("ppps") {
            for ppp in ppps.element_children().filter(|ppp| text(ppp, "if") == wan_if) {
                wan.insert("pppoe_username".into(), json!(text(ppp, "username")));
                let password = text(ppp, "password");
                if !password.is_empty() {
                    wan.insert("pppoe_password".into(), json!(String::from_utf8_lossy(&super::backup::base64_decode(&password))));
                }
                wan.insert("pppoe_provider".into(), json!(text(ppp, "provider")));
            }
        }
    }
    let mut lan = Map::new();
    if !item("interfaces.lan.ipaddr").is_empty() {
        lan.insert("ipaddr".into(), json!(format!("{}/{}", item("interfaces.lan.ipaddr"), item("interfaces.lan.subnet"))));
    }
    if item("interfaces.lan.ipaddr").is_empty() || item("interfaces.lan.if").is_empty() {
        lan.insert("configure_dhcp".into(), json!("0"));
        lan.insert("disable".into(), json!("1"));
    }
    let multiwan = if php_true(&flag("system.pf_disable_force_gw")) || php_true(&flag("system.disablereplyto")) { "0" } else { "1" };
    let maxthreads = document
        .root
        .child("sysctl")
        .is_some_and(|sysctl| sysctl.children_named("item").any(|node| text(node, "tunable") == "net.isr.maxthreads" && text(node, "value") == "-1"));
    let language = item("system.language");
    let timezone = item("system.timezone");
    let values = json!({
        "hostname": item("system.hostname"),
        "domain": item("system.domain"),
        "language": if language.is_empty() { "en_US".to_string() } else { language },
        "dns_servers": item("system.dnsserver"),
        "timezone": if timezone.is_empty() { "Etc/UTC".to_string() } else { timezone },
        "unbound": {
            "enabled": flag("OPNsense.unboundplus.general.enabled"),
            "dnssec": flag("OPNsense.unboundplus.general.dnssec"),
            "dnssecstripped": item("OPNsense.unboundplus.advanced.dnssecstripped"),
        },
        "interfaces": {"wan": Value::Object(wan), "lan": Value::Object(lan)},
        "deployment_type": {
            "multiwan": multiwan,
            "dhcp_dns_registration": if item("dnsmasq.port") == "53053" { "1" } else { "0" },
            "maxthreads": if maxthreads { "1" } else { "0" },
        },
    });
    if let Value::Object(map) = values {
        let _ = Model::apply_map(&model.items, &mut bound.nodes, &map);
    }
    bound
}

fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// PHP truthiness of a string (`""` and `"0"` are false).
fn php_true(value: &str) -> bool {
    !value.is_empty() && value != "0"
}

/// `getNodes()`: option fields as `{key: {value, selected}}`, list fields
/// (`AsList`) as one entry per item.
fn present(schema: &[NodeSchema], nodes: &[(String, NodeValue)], lists: &Lists) -> Value {
    let mut map = Map::new();
    for (name, value) in nodes {
        let node = schema.iter().find(|node| &node.name == name);
        let shown = match (value, node.map(|node| &node.kind)) {
            (NodeValue::Leaf(text), Some(NodeKind::Leaf(spec))) => {
                let options: Option<Vec<(String, String)>> = match spec.kind {
                    FieldKind::JsonStore => Some(lists.for_field(name).map(<[_]>::to_vec).unwrap_or_default()),
                    FieldKind::Option => Some(spec.options.clone()),
                    _ => None,
                };
                match options {
                    Some(options) => {
                        let picked: Vec<&str> = text.split(',').collect();
                        let mut out = Map::new();
                        if !spec.required && !spec.multiple {
                            out.insert(String::new(), json!({"value": "None", "selected": if text.is_empty() { 1 } else { 0 }}));
                        }
                        for (key, label) in options {
                            out.insert(key.clone(), json!({"value": label, "selected": if picked.contains(&key.as_str()) { 1 } else { 0 }}));
                        }
                        Value::Object(out)
                    }
                    None if spec.rules.as_list => {
                        let mut out = Map::new();
                        for item in text.split(spec.rules.separator.as_str()) {
                            out.insert(item.to_string(), json!({"value": item, "selected": 1}));
                        }
                        Value::Object(out)
                    }
                    None => json!(text),
                }
            }
            (NodeValue::Container(children), Some(NodeKind::Container { children: inner })) => present(inner, children, lists),
            (NodeValue::Leaf(text), _) => json!(text),
            (NodeValue::Container(children), _) => present(&[], children, lists),
            (NodeValue::Array(_), _) => json!([]),
        };
        map.insert(name.clone(), shown);
    }
    Value::Object(map)
}

/// Dotted-path access to bound leaves.
struct Values<'a>(&'a [(String, NodeValue)]);

impl Values<'_> {
    fn get(&self, path: &str) -> String {
        let mut nodes = self.0;
        let steps: Vec<&str> = path.split('.').collect();
        for (index, step) in steps.iter().enumerate() {
            match nodes.iter().find(|(name, _)| name == step).map(|(_, value)| value) {
                Some(NodeValue::Leaf(text)) if index + 1 == steps.len() => return text.clone(),
                Some(NodeValue::Container(children)) => nodes = children,
                _ => return String::new(),
            }
        }
        String::new()
    }

    /// `BaseField::isEmpty()`: PHP `empty()` on the value.
    fn empty(&self, path: &str) -> bool {
        !php_true(&self.get(path))
    }
}

/// Every leaf (dotted). A `:memory:` model loads no field from config, so
/// `isFieldChanged()` is true for all of them and `performValidation()`
/// checks the whole model.
fn changed(schema: &[NodeSchema], nodes: &[(String, NodeValue)], prefix: &str, out: &mut Vec<String>) {
    for (name, value) in nodes {
        let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}.{name}") };
        match (value, schema.iter().find(|node| &node.name == name).map(|node| &node.kind)) {
            (NodeValue::Leaf(_), Some(NodeKind::Leaf(_))) => out.push(path),
            (NodeValue::Container(children), Some(NodeKind::Container { children: inner })) => changed(inner, children, &path, out),
            _ => {}
        }
    }
}

/// `setNodes()` on the initial model + `validate()`: the bound values, or
/// PHP's `{result: failed, validations}`.
fn validated(app: &App, body: Option<&Value>, lists: &Lists) -> Result<opn_model::Bound, Value> {
    let model = wizard_model().map_err(|message| json!({"result": "failed", "errorMessage": message}))?;
    let document = crate::load_config(app).map_err(|message| json!({"result": "failed", "errorMessage": message}))?;
    let mut bound = initial(&model, &document);
    if let Some(Value::Object(posted)) = body.and_then(|body| body.get("wizard")) {
        Model::apply_map(&model.items, &mut bound.nodes, posted).map_err(|message| json!({"result": "failed", "errorMessage": message}))?;
    }
    let messages = validation(&model, &bound, &document, lists);
    if messages.is_empty() {
        return Ok(bound);
    }
    let mut validations = Map::new();
    for (field, message) in messages {
        let key = format!("wizard.{field}");
        match validations.get_mut(&key) {
            None => {
                validations.insert(key, json!(message));
            }
            Some(Value::Array(list)) => {
                if !list.contains(&json!(message)) {
                    list.push(json!(message));
                }
            }
            Some(existing) => {
                if *existing != json!(message) {
                    *existing = json!([existing.clone(), message]);
                }
            }
        }
    }
    Err(json!({"result": "failed", "validations": validations}))
}

/// Field validation of the changed leaves, then `InitialSetup::performValidation()`.
fn validation(model: &Model, bound: &opn_model::Bound, document: &Document, lists: &Lists) -> Vec<(String, String)> {
    let mut touched = Vec::new();
    changed(&model.items, &bound.nodes, "", &mut touched);
    let values = Values(&bound.nodes);
    let mut messages: Vec<(String, String)> = Vec::new();
    for issue in model.validate(bound) {
        if touched.contains(&issue.reference) && !matches!(issue.reference.as_str(), "language" | "timezone") {
            messages.push((issue.reference, issue.message));
        }
    }
    for field in ["language", "timezone"] {
        if !touched.iter().any(|path| path == field) {
            continue;
        }
        let value = values.get(field);
        let known = lists.for_field(field).unwrap_or(&[]);
        if value.is_empty() {
            messages.push((field.into(), "A value is required.".into()));
        } else if !known.iter().any(|(key, _)| *key == value) {
            messages.push((field.into(), "Option [] not in list.".into()));
        }
    }
    // Keep PHP's field order: model order first, then the model's own checks.
    let order: Vec<String> = touched.clone();
    messages.sort_by_key(|(field, _)| order.iter().position(|path| path == field).unwrap_or(usize::MAX));
    if values.get("password") != values.get("password_confirm") {
        messages.push(("password".into(), "The passwords do not match.".into()));
    }
    match values.get("interfaces.wan.ipv4_type").as_str() {
        "pppoe" => {
            if values.empty("interfaces.wan.pppoe_username") {
                messages.push(("interfaces.wan.pppoe_username".into(), "A username is required.".into()));
            }
            if values.empty("interfaces.wan.pppoe_password") {
                messages.push(("interfaces.wan.pppoe_password".into(), "A password is required.".into()));
            }
        }
        "static" => {
            // PHP tests `!empty($field)` on the field object, which is always true.
            if !ip_in_cidr(&values.get("interfaces.wan.gateway"), &values.get("interfaces.wan.ipaddr")) {
                messages.push(("interfaces.wan.gateway".into(), "Please make sure the gateway address is reachable from the choosen subnet.".into()));
            }
        }
        _ => {}
    }
    if values.empty("interfaces.lan.disable") {
        let count = cidr_hosts(&values.get("interfaces.lan.ipaddr")).map(|(_, count)| count).unwrap_or(0);
        if !values.empty("interfaces.lan.configure_dhcp") && count < 50 {
            messages.push(("interfaces.lan.configure_dhcp".into(), "Automatic DHCP server configuration is only supported for networks larger than /27.".into()));
        }
        if values.empty("interfaces.lan.ipaddr") {
            messages.push(("interfaces.lan.ipaddr".into(), "When LAN is enabled, an address needs to be provided.".into()));
        }
    }
    if !values.empty("interfaces.lan.disable") && !values.empty("interfaces.lan.configure_dhcp") {
        messages.push(("interfaces.lan.configure_dhcp".into(), "To configure a DHCP server, the network interface needs to be configured.".into()));
    }
    if !values.empty("deployment_type.dhcp_dns_registration") && (values.empty("interfaces.lan.configure_dhcp") || values.empty("unbound.enabled")) {
        messages.push(("deployment_type.dhcp_dns_registration".into(), "This feature requires a configured dhcp server and dns resolver configured.".into()));
    }
    for name in ["wan", "lan"] {
        if config_item(document, &format!("interfaces.{name}.if"), false).is_empty() && values.empty(&format!("interfaces.{name}.disable")) {
            messages.push((format!("interfaces.{name}.disable"), "Unable to enable this interface as it is not attached to a device, please assign first and run the wizard again.".into()));
        }
    }
    messages
}

/// `Util::cidrToRange()` + `cidrRangeIterator()`: the first host address and
/// how many the iterator yields (IPv4 skips network and broadcast below /31,
/// IPv6 is capped at 2^32).
fn cidr_hosts(cidr: &str) -> Option<(IpAddr, u64)> {
    let (address, bits) = cidr.split_once('/')?;
    let bits: u32 = bits.parse().ok()?;
    match address.parse::<IpAddr>().ok()? {
        IpAddr::V4(ip) if bits <= 32 => {
            let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
            let network = u32::from(ip) & mask;
            let size = 1u64 << (32 - bits);
            let (start, stop) = if bits >= 31 { (0, size) } else { (1, size - 1) };
            Some((IpAddr::V4(Ipv4Addr::from(network + start as u32)), stop - start))
        }
        IpAddr::V6(ip) if bits <= 128 => {
            let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
            let network = u128::from(ip) & mask;
            Some((IpAddr::V6(Ipv6Addr::from(network)), 1u64 << (128 - bits).min(32)))
        }
        _ => None,
    }
}

/// The `index`-th address `cidrRangeIterator()` yields.
fn cidr_nth(cidr: &str, index: u64) -> Option<String> {
    let (first, count) = cidr_hosts(cidr)?;
    if index >= count {
        return None;
    }
    Some(match first {
        IpAddr::V4(ip) => Ipv4Addr::from(u32::from(ip) + index as u32).to_string(),
        IpAddr::V6(ip) => Ipv6Addr::from(u128::from(ip) | u128::from(index)).to_string(),
    })
}

/// `Util::isIPInCIDR()`.
fn ip_in_cidr(ip: &str, cidr: &str) -> bool {
    let Ok(address) = ip.parse::<IpAddr>() else { return false };
    let Some((network, bits)) = cidr.split_once('/') else { return false };
    let (Ok(network), Ok(bits)) = (network.parse::<IpAddr>(), bits.parse::<u32>()) else { return false };
    match (address, network) {
        (IpAddr::V4(a), IpAddr::V4(n)) if bits <= 32 => {
            let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
            u32::from(a) & mask == u32::from(n) & mask
        }
        (IpAddr::V6(a), IpAddr::V6(n)) if bits <= 128 => {
            let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
            u128::from(a) & mask == u128::from(n) & mask
        }
        _ => false,
    }
}

/// `InitialSetup::updateConfig()` without the final save.
fn update_config(document: &mut Document, values: &Values<'_>) -> Result<(), String> {
    flush_general(document, values);
    flush_network_wan(document, values)?;
    flush_network_lan(document, values)?;
    flush_initial_pass(document, values)?;
    flush_deployment_type(document, values)?;
    document.root.retain_elements(|element| element.name != "trigger_initial_wizard");
    Ok(())
}

fn set_path(document: &mut Document, path: &str, value: &str) {
    let mut cursor = &mut document.root;
    for step in path.split('.') {
        cursor = cursor.child_mut(step);
    }
    cursor.set_text(value);
}

fn remove_path(document: &mut Document, path: &str) {
    let steps: Vec<&str> = path.split('.').collect();
    let mut cursor = &mut document.root;
    for step in &steps[..steps.len() - 1] {
        if cursor.child(step).is_none() {
            return;
        }
        cursor = cursor.child_mut(step);
    }
    let last = steps[steps.len() - 1];
    cursor.retain_elements(|element| element.name != last);
}

fn flush_general(document: &mut Document, values: &Values<'_>) {
    set_path(document, "system.timezone", &values.get("timezone"));
    remove_path(document, "system.dnsserver");
    let servers = values.get("dns_servers");
    let system = document.root.child_mut("system");
    for server in servers.split(',') {
        system.append_element("dnsserver").set_text(server);
    }
    for (path, key) in [("system.dnsallowoverride", "dnsallowoverride"), ("system.language", "language"), ("system.hostname", "hostname"), ("system.domain", "domain")] {
        set_path(document, path, &values.get(key));
    }
    set_path(document, "OPNsense.unboundplus.general.enabled", &values.get("unbound.enabled"));
    set_path(document, "OPNsense.unboundplus.general.dnssec", &values.get("unbound.dnssec"));
    set_path(document, "OPNsense.unboundplus.advanced.dnssecstripped", &values.get("unbound.dnssecstripped"));
}

/// Bind a model, let `edit` change the array at `path`, write it back
/// (`serializeToConfig(false, true)`).
fn edit_array(document: &mut Document, model_rel: &str, path: &str, edit: impl FnOnce(&Model, &mut Vec<ArrayItem>) -> Result<(), String>) -> Result<(), String> {
    let model = crate::load_feature(model_rel)?;
    let mut bound = model.bind(document);
    let mut list = model.array(&bound, path).map_err(|err| err.to_string())?.clone();
    edit(&model, &mut list)?;
    model.replace_items(&mut bound, path, list).map_err(|err| err.to_string())?;
    model.write(document, &bound);
    Ok(())
}

/// A new array item with `fields` applied over the item defaults.
fn new_item(model: &Model, path: &str, fields: Value) -> Result<ArrayItem, String> {
    let (uuid, mut children) = model.new_item(path).map_err(|err| err.to_string())?;
    let schema = model.item_schema(path).map_err(|err| err.to_string())?;
    if let Value::Object(map) = fields {
        Model::apply_map(schema, &mut children, &map)?;
    }
    Ok(ArrayItem { uuid, children })
}

fn leaf(item: &ArrayItem, name: &str) -> String {
    match item.children.iter().find(|(key, _)| key == name) {
        Some((_, NodeValue::Leaf(text))) => text.clone(),
        _ => String::new(),
    }
}

fn set_leaf(item: &mut ArrayItem, name: &str, value: &str) {
    if let Some((_, NodeValue::Leaf(text))) = item.children.iter_mut().find(|(key, _)| key == name) {
        *text = value.to_string();
    }
}

fn flush_network_wan(document: &mut Document, values: &Values<'_>) -> Result<(), String> {
    document.root.child_mut("interfaces").child_mut("wan");
    let enable = if values.empty("interfaces.wan.disable") { "1" } else { "0" };
    set_path(document, "interfaces.wan.enable", enable);
    if enable == "0" {
        remove_path(document, "interfaces.wan.enable");
        return Ok(());
    }
    let mut gateway_items: Vec<ArrayItem> = Vec::new();
    edit_array(document, "OPNsense/Routing/Gateways.xml", "gateway_item", |_, list| {
        list.retain(|item| !(leaf(item, "interface") == "wan" && leaf(item, "ipprotocol") == "inet"));
        gateway_items = list.clone();
        Ok(())
    })?;
    let wan_if = config_item(document, "interfaces.wan.if", false);
    let ipv4_type = values.get("interfaces.wan.ipv4_type");
    if ipv4_type == "pppoe" {
        let ppps = document.root.child_mut("ppps");
        // automatically remove any empty <ppp/> tags (legacy thing)
        ppps.retain_elements(|ppp| ppp.name != "ppp" || ppp.has_element_child() || !ppp.text().trim().is_empty());
        let max_ptpid = ppps.children_named("ppp").filter_map(|ppp| text(ppp, "ptpid").trim().parse::<i64>().ok()).max().unwrap_or(0);
        let existing = ppps.children_named("ppp").position(|ppp| text(ppp, "if") == wan_if);
        let index = match existing {
            Some(index) => index,
            None => {
                let node = ppps.append_element("ppp");
                node.append_element("ports").set_text(&wan_if);
                node.append_element("ptpid").set_text(&(max_ptpid + 1).to_string());
                node.append_element("if").set_text(&format!("pppoe{}", max_ptpid + 1));
                ppps.children_named("ppp").count() - 1
            }
        };
        let mut new_if = None;
        if let Some(node) = nth_named_mut(ppps, "ppp", index) {
            node.child_mut("type").set_text("pppoe");
            node.child_mut("username").set_text(&values.get("interfaces.wan.pppoe_username"));
            node.child_mut("password").set_text(&super::backup::base64_encode(values.get("interfaces.wan.pppoe_password").as_bytes()));
            if existing.is_none() {
                new_if = Some(text(node, "if"));
            }
        }
        if let Some(name) = new_if {
            set_path(document, "interfaces.wan.if", &name);
        }
    }
    remove_path(document, "interfaces.wan.dhcphostname");
    if ipv4_type == "pppoe" || ipv4_type == "dhcp" {
        set_path(document, "interfaces.wan.ipaddr", &ipv4_type);
        set_path(document, "interfaces.wan.subnet", "");
        if ipv4_type == "dhcp" {
            set_path(document, "interfaces.wan.dhcphostname", &values.get("interfaces.wan.dhcphostname"));
        }
    } else {
        let ipaddr = values.get("interfaces.wan.ipaddr");
        let (address, subnet) = ipaddr.split_once('/').unwrap_or((ipaddr.as_str(), ""));
        set_path(document, "interfaces.wan.ipaddr", address);
        set_path(document, "interfaces.wan.subnet", subnet);
        let gateway = values.get("interfaces.wan.gateway");
        if !gateway.is_empty() {
            edit_array(document, "OPNsense/Routing/Gateways.xml", "gateway_item", |model, list| {
                list.push(new_item(
                    model,
                    "gateway_item",
                    json!({"interface": "wan", "gateway": gateway, "name": "WAN_GW", "weight": "1", "monitor_disable": "1", "descr": "WAN Gateway", "defaultgw": "1"}),
                )?);
                Ok(())
            })?;
        }
    }
    for key in ["spoofmac", "mtu", "mss", "blockpriv", "blockbogons"] {
        set_path(document, &format!("interfaces.wan.{key}"), &values.get(&format!("interfaces.wan.{key}")));
    }
    Ok(())
}

fn nth_named_mut<'a>(parent: &'a mut Element, name: &str, index: usize) -> Option<&'a mut Element> {
    let mut seen = 0;
    parent.child_where_mut(name, |_| {
        seen += 1;
        seen == index + 1
    })
}

fn flush_network_lan(document: &mut Document, values: &Values<'_>) -> Result<(), String> {
    document.root.child_mut("interfaces").child_mut("lan");
    let enable = if values.empty("interfaces.lan.disable") { "1" } else { "0" };
    set_path(document, "interfaces.lan.enable", enable);
    set_path(document, "interfaces.lan.blockpriv", "0");
    set_path(document, "interfaces.lan.blockbogons", "0");
    let ipaddr = values.get("interfaces.lan.ipaddr");
    let configure = enable == "1" && !values.empty("interfaces.lan.configure_dhcp");
    if enable == "1" {
        let (address, subnet) = ipaddr.split_once('/').unwrap_or((ipaddr.as_str(), ""));
        set_path(document, "interfaces.lan.ipaddr", address);
        set_path(document, "interfaces.lan.subnet", subnet);
        if configure {
            let current = config_item(document, "dnsmasq.interface", false);
            if !current.is_empty() && !current.split(',').any(|name| name == "lan") {
                set_path(document, "dnsmasq.interface", &format!("{current},lan"));
            }
            set_path(document, "dnsmasq.port", "0");
            set_path(document, "dnsmasq.enable", "1");
        }
    } else {
        remove_path(document, "interfaces.lan.enable");
    }
    let range = if configure {
        let count = cidr_hosts(&ipaddr).map(|(_, count)| count).unwrap_or(0);
        Some((cidr_nth(&ipaddr, 40).unwrap_or_default(), count.checked_sub(10).and_then(|last| cidr_nth(&ipaddr, last)).unwrap_or_default()))
    } else {
        None
    };
    edit_array(document, "OPNsense/Dnsmasq/Dnsmasq.xml", "dhcp_ranges", |model, list| {
        list.retain(|item| !(leaf(item, "interface") == "lan" && leaf(item, "start_addr").parse::<Ipv4Addr>().is_ok()));
        if let Some((start, end)) = range {
            list.push(new_item(model, "dhcp_ranges", json!({"interface": "lan", "start_addr": start, "end_addr": end}))?);
        }
        Ok(())
    })?;
    if document.root.child("dhcpd").is_some() {
        let dhcpd = document.root.child_mut("dhcpd");
        let names: Vec<String> = dhcpd.element_children().map(|child| child.name.clone()).collect();
        let mut seen: Vec<String> = Vec::new();
        for name in names {
            let occurrence = seen.iter().filter(|done| **done == name).count();
            seen.push(name.clone());
            if let Some(element) = nth_named_mut(dhcpd, &name, occurrence) {
                element.retain_elements(|child| child.name != "enable");
            }
        }
    }
    Ok(())
}

fn flush_initial_pass(document: &mut Document, values: &Values<'_>) -> Result<(), String> {
    let password = values.get("password");
    if password.is_empty() {
        return Ok(());
    }
    let compliance = document
        .root
        .child("system")
        .and_then(|system| system.child("webgui"))
        .is_some_and(|webgui| php_true(&text(webgui, "enable_password_policy_constraints")) && php_true(&text(webgui, "password_policy_compliance")));
    if document.root.child("system").is_none() {
        return Ok(());
    }
    let Some(root) = document.root.child_mut("system").child_where_mut("user", |user| text(user, "name") == "root") else {
        return Ok(());
    };
    if let Some(hash) = password_hash(&password, compliance).filter(|hash| hash.starts_with('$')) {
        root.child_mut("password").set_text(&hash);
    }
    Ok(())
}

/// `User::generatePasswordHash()`: bcrypt cost 11, SHA-512 crypt under the
/// password policy compliance setting.
fn password_hash(password: &str, compliance: bool) -> Option<String> {
    use std::io::Write;
    let (program, args): (&str, Vec<&str>) = if compliance {
        ("/usr/local/bin/openssl", vec!["passwd", "-6", "-stdin"])
    } else {
        ("php", vec!["-r", "echo password_hash(stream_get_contents(STDIN), PASSWORD_BCRYPT, ['cost' => 11]);"])
    };
    let mut child = std::process::Command::new(program)
        .args(&args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(password.as_bytes()).ok()?;
    let output = child.wait_with_output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string()).filter(|hash| !hash.is_empty())
}

fn flush_deployment_type(document: &mut Document, values: &Values<'_>) -> Result<(), String> {
    if values.empty("deployment_type.multiwan") {
        set_path(document, "system.pf_disable_force_gw", "1");
        set_path(document, "system.disablereplyto", "1");
    } else {
        remove_path(document, "system.pf_disable_force_gw");
        remove_path(document, "system.disablereplyto");
    }
    if !values.empty("deployment_type.dhcp_dns_registration") {
        set_path(document, "dnsmasq.port", "53053");
        let domain = values.get("domain");
        edit_array(document, "OPNsense/Unbound/Unbound.xml", "dots.dot", |model, list| {
            list.retain(|item| leaf(item, "server") != "127.0.0.1");
            list.push(new_item(
                model,
                "dots.dot",
                json!({"enabled": "1", "type": "forward", "domain": domain, "server": "127.0.0.1", "port": "53053", "description": "Forward default domain to Dnsmasq DHCP"}),
            )?);
            Ok(())
        })?;
    }
    let wants_threads = !values.empty("deployment_type.maxthreads");
    let has_isr = document
        .root
        .child("sysctl")
        .is_some_and(|sysctl| sysctl.children_named("item").any(|node| text(node, "tunable") == "net.isr.maxthreads" && (wants_threads || text(node, "value") == "-1")));
    if wants_threads || has_isr {
        edit_array(document, "OPNsense/Core/Tunables.xml", "item", |model, list| {
            if wants_threads {
                match list.iter_mut().find(|item| leaf(item, "tunable") == "net.isr.maxthreads") {
                    Some(item) => set_leaf(item, "value", "-1"),
                    None => list.push(new_item(model, "item", json!({"tunable": "net.isr.maxthreads", "value": "-1"}))?),
                }
            } else if let Some(index) = list.iter().position(|item| leaf(item, "tunable") == "net.isr.maxthreads" && leaf(item, "value") == "-1") {
                list.remove(index);
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::system::testing::app_with;
    use crate::tests::{fake_configd, send};

    fn lists() -> Lists {
        let read = |text: &str| -> Vec<(String, String)> {
            let mut items: Vec<(String, String)> = serde_json::from_str::<Map<String, Value>>(text).unwrap().into_iter().map(|(key, value)| (key, value_text(&value))).collect();
            items.sort();
            items
        };
        Lists {
            language: read(include_str!("../../../testdata/system/wizard_system_list_locales.json")),
            timezone: read(include_str!("../../../testdata/system/wizard_system_list_timezones.json")),
        }
    }

    /// The guest's config after the VM rebuild, as far as the wizard reads it.
    const GUEST: &str = "<opnsense><system><hostname>labgate</hostname><domain>internal</domain><timezone>Etc/UTC</timezone><language>en_US</language><dnsallowoverride>1</dnsallowoverride><user><name>root</name><password>old</password></user></system><interfaces><lan><enable>1</enable><if>vtnet0</if><ipaddr>10.0.2.15</ipaddr><subnet>24</subnet></lan></interfaces><dnsmasq version=\"1.0.8\"><enable>1</enable><port>53053</port><interface>lan</interface></dnsmasq><OPNsense><unboundplus version=\"1.0.15\"><general><enabled>1</enabled><dnssec/></general><advanced><dnssecstripped>0</dnssecstripped></advanced></unboundplus></OPNsense><trigger_initial_wizard/></opnsense>";

    #[test]
    fn get_matches_the_php_nodes_of_the_guest() {
        let model = Model::parse(BUNDLED).unwrap();
        let document = Document::parse(GUEST).unwrap();
        let shown = present(&model.items, &initial(&model, &document).nodes, &lists());
        assert_eq!(shown["hostname"], "labgate");
        assert_eq!(shown["language"]["en_US"], json!({"value": "English", "selected": 1}));
        assert_eq!(shown["language"].as_object().unwrap().len(), 19);
        assert!(shown["language"].get("").is_none());
        assert_eq!(shown["timezone"].as_object().unwrap().len(), 453);
        assert_eq!(shown["timezone"]["Etc/UTC"]["selected"], 1);
        assert_eq!(shown["dns_servers"], json!({"": {"value": "", "selected": 1}}));
        assert_eq!(shown["unbound"], json!({"enabled": "1", "dnssec": "0", "dnssecstripped": "0"}));
        assert_eq!(shown["interfaces"]["wan"]["ipv4_type"]["static"]["selected"], 1);
        assert_eq!(shown["interfaces"]["wan"]["ipaddr"], "/");
        assert_eq!(shown["interfaces"]["wan"]["blockpriv"], "0");
        assert_eq!(shown["interfaces"]["lan"], json!({"ipaddr": "10.0.2.15/24", "disable": "0", "configure_dhcp": "1"}));
        assert_eq!(shown["deployment_type"], json!({"multiwan": "1", "dhcp_dns_registration": "1", "maxthreads": "0"}));
        assert_eq!(shown["password"], "");
    }

    #[test]
    fn set_validation_matches_php() {
        let model = Model::parse(BUNDLED).unwrap();
        let document = Document::parse(GUEST).unwrap();
        let mut bound = initial(&model, &document);
        // The PHP answer to this post on the 26.7 guest is the expected map below.
        let posted = json!({"hostname":"bad host!","domain":"","language":"xx","timezone":"Mars/Base","dns_servers":"1.1.1.1,notip","interfaces":{"wan":{"ipv4_type":"pppoe","mtu":"100","spoofmac":"zz"},"lan":{"ipaddr":"10.0.0.1/29","configure_dhcp":"1","disable":"0"}},"deployment_type":{"dhcp_dns_registration":"1"},"unbound":{"enabled":"0"},"password":"a","password_confirm":"b"});
        Model::apply_map(&model.items, &mut bound.nodes, posted.as_object().unwrap()).unwrap();
        let messages: Map<String, Value> = validation(&model, &bound, &document, &lists()).into_iter().map(|(field, message)| (format!("wizard.{field}"), json!(message))).collect();
        let php: Map<String, Value> = serde_json::from_str(r#"{"wizard.hostname":"[bad host!] is not a valid IP address or hostname.","wizard.domain":"A value is required.","wizard.language":"Option [] not in list.","wizard.dns_servers":"Please specify a valid network segment or IP address.","wizard.timezone":"Option [] not in list.","wizard.interfaces.wan.spoofmac":"Invalid MAC address.","wizard.interfaces.wan.mtu":"Invalid integer value.","wizard.interfaces.wan.ipaddr":"Please specify a valid address and cidr mask to use.","wizard.password":"The passwords do not match.","wizard.interfaces.wan.pppoe_username":"A username is required.","wizard.interfaces.wan.pppoe_password":"A password is required.","wizard.interfaces.lan.configure_dhcp":"Automatic DHCP server configuration is only supported for networks larger than /27.","wizard.deployment_type.dhcp_dns_registration":"This feature requires a configured dhcp server and dns resolver configured.","wizard.interfaces.wan.disable":"Unable to enable this interface as it is not attached to a device, please assign first and run the wizard again."}"#).unwrap();
        assert_eq!(messages, php);
    }

    #[test]
    fn cidr_helpers_follow_util() {
        assert_eq!(cidr_hosts("10.0.0.1/24").map(|(_, count)| count), Some(254));
        assert_eq!(cidr_hosts("10.0.0.1/27").map(|(_, count)| count), Some(30));
        assert_eq!(cidr_nth("192.168.1.1/24", 40).as_deref(), Some("192.168.1.41"));
        assert_eq!(cidr_nth("192.168.1.1/24", 244).as_deref(), Some("192.168.1.245"));
        assert!(ip_in_cidr("192.0.2.1", "192.0.2.10/24"));
        assert!(!ip_in_cidr("198.51.100.1", "192.0.2.10/24"));
    }

    #[tokio::test]
    async fn configure_writes_every_step_and_reloads_detached() {
        fn ok(_: &str) -> &'static str {
            "OK"
        }
        if crate::load_feature("OPNsense/Routing/Gateways.xml").is_err() {
            return;
        }
        let (socket, seen, handle) = fake_configd(|event| if event.contains("locales") { r#"{"en_US":"English","de_DE":"German"}"# } else if event.contains("timezones") { r#"{"Etc/UTC":"Etc/UTC","Europe/Amsterdam":"Europe/Amsterdam"}"# } else { ok(event) }, 3);
        let config = GUEST.replace("<lan>", "<wan><if>vtnet1</if><ipaddr>dhcp</ipaddr></wan><lan>");
        let (app, dir) = app_with(&config, socket);
        let body = json!({"wizard": {"hostname": "fw2", "domain": "home.arpa", "language": "de_DE", "timezone": "Europe/Amsterdam", "dns_servers": "9.9.9.9,1.1.1.1", "unbound": {"enabled": "1"},
            "interfaces": {"wan": {"ipv4_type": "static", "ipaddr": "192.0.2.10/24", "gateway": "192.0.2.1", "blockpriv": "1"}, "lan": {"ipaddr": "192.168.7.1/24", "configure_dhcp": "1"}},
            "deployment_type": {"multiwan": "0", "dhcp_dns_registration": "1", "maxthreads": "1"}}});
        let result = send(&app, "POST", "/api/core/initial_setup/configure", &body.to_string()).await;
        handle.join().unwrap();
        assert_eq!(result, json!({"status": "done"}));
        let events = seen.lock().unwrap().clone();
        assert_eq!(events.last().map(String::as_str), Some("&service reload delay"));
        let text = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        for part in [
            "<hostname>fw2</hostname>", "<domain>home.arpa</domain>", "<timezone>Europe/Amsterdam</timezone>", "<language>de_DE</language>",
            "<dnsserver>9.9.9.9</dnsserver>", "<dnsserver>1.1.1.1</dnsserver>", "<ipaddr>192.0.2.10</ipaddr>", "<subnet>24</subnet>",
            "<name>WAN_GW</name>", "<gateway>192.0.2.1</gateway>", "<ipaddr>192.168.7.1</ipaddr>", "<start_addr>192.168.7.41</start_addr>",
            "<end_addr>192.168.7.245</end_addr>", "<pf_disable_force_gw>1</pf_disable_force_gw>", "<disablereplyto>1</disablereplyto>",
            "<port>53053</port>", "<server>127.0.0.1</server>", "<tunable>net.isr.maxthreads</tunable>", "<blockpriv>1</blockpriv>",
        ] {
            assert!(text.contains(part), "{part} missing from {text}");
        }
        assert!(!text.contains("trigger_initial_wizard"));
        assert!(!text.contains("<dhcphostname>"), "a static WAN drops dhcphostname");
        let rejected = send(&app, "POST", "/api/core/initial_setup/set", r#"{"wizard":{"password":"a","password_confirm":"b"}}"#).await;
        assert_eq!(rejected["validations"]["wizard.password"], "The passwords do not match.");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn abort_only_drops_the_trigger_on_post() {
        let (app, dir) = app_with(GUEST, std::path::PathBuf::from("/nonexistent"));
        assert_eq!(send(&app, "GET", "/api/core/initial_setup/abort", "").await, json!({"result": "done"}));
        assert!(std::fs::read_to_string(dir.join("config.xml")).unwrap().contains("trigger_initial_wizard"));
        assert_eq!(send(&app, "POST", "/api/core/initial_setup/abort", "{}").await, json!({"result": "done"}));
        assert!(!std::fs::read_to_string(dir.join("config.xml")).unwrap().contains("trigger_initial_wizard"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
