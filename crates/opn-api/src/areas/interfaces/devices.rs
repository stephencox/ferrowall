//! `OPNsense\Interfaces\Api\*SettingsController` (26.7): VLAN, LAGG, bridge,
//! GIF, GRE, loopback, VXLAN, neighbors and virtual IPs, plus the global
//! interface settings and Hostdiscovery (`Hostwatch`) settings/service.

use axum::response::Response;
use opn_model::{ArrayItem, Bound, Document, NodeKind, NodeSchema, NodeValue};
use serde_json::{json, Map, Value};

use super::super::Request;
use super::mvc::{self, Grid, Mvc, Options};
use super::options;
use super::php::{self, J};
use crate::App;

/// How `reconfigureAction` answers.
#[derive(Clone, Copy)]
enum Reconf {
    /// `strtolower(trim(configdRun(event)))`.
    Lower(&'static str),
    /// `configdRun(event)` is ignored, `{"status": "ok"}`.
    Ok(&'static str),
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Vlan,
    Lagg,
    Bridge,
    Gif,
    Gre,
    Loopback,
    Vxlan,
    Neighbor,
    Vip,
}

struct Spec {
    kind: Kind,
    model: &'static str,
    path: &'static str,
    key: &'static str,
    default_sort: &'static str,
    reconf: Reconf,
}

fn spec(controller: &str) -> Option<Spec> {
    let (kind, model, path, key, default_sort, reconf) = match controller {
        "vlan_settings" => (Kind::Vlan, "Vlan", "vlan", "vlan", "vlanif", Reconf::Lower("interface vlan configure")),
        "lagg_settings" => (Kind::Lagg, "Lagg", "lagg", "lagg", "descr", Reconf::Ok("interface lagg configure")),
        "bridge_settings" => (Kind::Bridge, "Bridge", "bridged", "bridge", "descr", Reconf::Ok("interface bridge configure")),
        "gif_settings" => (Kind::Gif, "Gif", "gif", "gif", "descr", Reconf::Ok("interface gif configure")),
        "gre_settings" => (Kind::Gre, "Gre", "gre", "gre", "descr", Reconf::Ok("interface gre configure")),
        "loopback_settings" => (Kind::Loopback, "Loopback", "loopback", "loopback", "description", Reconf::Lower("interface loopback configure")),
        "vxlan_settings" => (Kind::Vxlan, "VxLan", "vxlan", "vxlan", "vxlanid", Reconf::Lower("interface vxlan configure")),
        "neighbor_settings" => (Kind::Neighbor, "Neighbor", "neighbor", "neighbor", "vxlanid", Reconf::Lower("interface neighbor configure")),
        "vip_settings" => (Kind::Vip, "Vip", "vip", "vip", "descr", Reconf::Lower("interface vip configure")),
        _ => return None,
    };
    Some(Spec { kind, model: Box::leak(format!("OPNsense/Interfaces/{model}.xml").into_boxed_str()), path, key, default_sort, reconf })
}

/// Files the PHP controllers append to for the configure scripts.
pub fn stash_path(name: &str) -> std::path::PathBuf {
    if cfg!(test) {
        let dir = std::env::temp_dir().join("opn-interfaces-stash");
        let _ = std::fs::create_dir_all(&dir);
        return dir.join(name.trim_start_matches('/').replace('/', "_"));
    }
    std::path::PathBuf::from(name)
}

fn stash(name: &str, line: &str) {
    use std::io::Write;
    let path = stash_path(name);
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "{line}");
    }
}

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    match (request.module, request.controller) {
        ("interfaces", "settings") => return settings(app, request).await,
        ("hostdiscovery", "settings") => return hostwatch_settings(app, request).await,
        ("hostdiscovery", "service") => return hostwatch_service(app, request).await,
        ("interfaces", _) => {}
        _ => return None,
    }
    let spec = spec(request.controller)?;
    let response = match request.action {
        "search_item" => search(app, request, &spec).await,
        "get_item" => get(app, request, &spec).await,
        "add_item" => write(app, request, &spec, None).await,
        "set_item" => write(app, request, &spec, Some(request.arg(0).unwrap_or(""))).await,
        "del_item" => del(app, request, &spec).await,
        "reconfigure" => reconfigure(app, request, spec.reconf).await,
        "set" => whole_set(app, request, &spec).await,
        "get_if_options" if matches!(spec.kind, Kind::Gif | Kind::Gre) => if_options(app, request),
        "get_unused_vhid" if spec.kind == Kind::Vip => unused_vhid(app),
        _ => return None,
    };
    Some(response)
}

fn failed(message: String) -> Response {
    php::ok(json!({"result": "failed", "errorMessage": message}))
}

async fn reconfigure(app: &App, request: &Request<'_>, reconf: Reconf) -> Response {
    if request.is_get {
        return php::ok(json!({"status": "failed"}));
    }
    match reconf {
        Reconf::Lower(event) => {
            let reply = php::configd_run(app, event).await;
            php::ok(json!({"status": reply.trim().to_lowercase()}))
        }
        Reconf::Ok(event) => {
            let _ = php::configd_run(app, event).await;
            php::ok(json!({"status": "ok"}))
        }
    }
}

struct Loaded {
    mvc: Mvc,
    options: Options,
}

async fn prepare(app: &App, spec: &Spec) -> Result<Loaded, String> {
    let mvc = mvc::load(spec.model)?;
    let document = crate::load_config(app)?;
    let options = options::for_model(app, &mvc, &document).await;
    Ok(Loaded { mvc, options })
}

// ---------------------------------------------------------------- search/get

async fn search(app: &App, request: &Request<'_>, spec: &Spec) -> Response {
    let loaded = match prepare(app, spec).await {
        Ok(loaded) => loaded,
        Err(message) => return failed(message),
    };
    let document = match crate::load_config(app) {
        Ok(document) => document,
        Err(message) => return failed(message),
    };
    let bound = loaded.mvc.model.bind(&document);
    let grid = Grid { mvc: &loaded.mvc, path: spec.path, key: spec.key };
    let mut rows = grid.rows(&bound, &loaded.options);
    for row in rows.iter_mut() {
        decorate_row(spec.kind, &document, row);
    }
    if spec.kind == Kind::Vip {
        let modes: Vec<String> = match php::param(request, "mode") {
            Some(Value::Array(items)) => items.iter().map(php::scalar).collect(),
            Some(Value::String(text)) if !text.is_empty() => vec![text],
            _ => Vec::new(),
        };
        if !modes.is_empty() {
            rows.retain(|row| modes.contains(&row.get("mode").map(php::scalar).unwrap_or_default()));
        }
    }
    let mut result = loaded.mvc.search(rows, request, None, Some(spec.default_sort));
    if spec.kind == Kind::Vlan {
        let names = php::device_names(&document);
        if let Some(rows) = result.get_mut("rows").and_then(Value::as_array_mut) {
            for row in rows {
                let vlanif = row.get("vlanif").map(php::scalar).unwrap_or_default();
                if let Some(name) = php::lookup(&names, &vlanif) {
                    row["vlanif"] = Value::String(format!("{vlanif} [{name}]"));
                }
            }
        }
    }
    php::ok(result)
}

/// Fields the PHP models fill in after loading (`VipField`, `NeighborField`, `LinkAddressField`).
fn decorate_row(kind: Kind, document: &Document, row: &mut Map<String, Value>) {
    let get = |row: &Map<String, Value>, key: &str| row.get(key).map(php::scalar).unwrap_or_default();
    match kind {
        Kind::Vip => {
            let address = format!("{}/{}", get(row, "subnet"), get(row, "subnet_bits"));
            let vhid_txt = vhid_text(&get(row, "mode"), &get(row, "vhid"), &get(row, "advbase"), &get(row, "advskew"));
            row.insert("address".into(), Value::String(address));
            row.insert("vhid_txt".into(), Value::String(vhid_txt));
        }
        Kind::Neighbor => {
            row.insert("origin".into(), Value::String("manual".into()));
        }
        Kind::Gif | Kind::Gre => {
            let value = link_value(&get(row, "ipaddr"), &get(row, "if"));
            let descr = link_known(document).into_iter().find(|(key, _)| key == &value).map(|(_, label)| label).unwrap_or_else(|| value.clone());
            row.insert("local-addr".into(), Value::String(value.clone()));
            if descr != value {
                row.insert("%local-addr".into(), Value::String(descr));
            } else {
                row.shift_remove("%local-addr");
            }
        }
        _ => {}
    }
}

fn vhid_text(mode: &str, vhid: &str, advbase: &str, advskew: &str) -> String {
    if mode == "carp" {
        format!("{vhid} (freq. {advbase}/{advskew})")
    } else {
        vhid.to_string()
    }
}

fn link_value(ipaddr: &str, interface: &str) -> String {
    if !ipaddr.is_empty() {
        ipaddr.to_string()
    } else {
        interface.to_string()
    }
}

/// `LinkAddressField` known addresses: (key, label) and the option groups.
fn link_known(document: &Document) -> Vec<(String, String)> {
    link_groups(document).into_iter().flat_map(|(_, _, items)| items).collect()
}

/// (key, title, items) of one `LinkAddressField` option group.
type LinkGroup = (&'static str, &'static str, Vec<(String, String)>);

fn link_groups(document: &Document) -> Vec<LinkGroup> {
    let mut interfaces = Vec::new();
    for (key, element) in php::interfaces(document) {
        if !php::text(&element, "virtual").is_empty() && php::text(&element, "virtual") != "0" {
            continue;
        }
        interfaces.push((key.clone(), php::describe(&key, &element)));
    }
    let mut carp = Vec::new();
    let mut ipalias = Vec::new();
    for vip in options::section(document, "virtualip", "vip") {
        let label = format!("{} ({})", php::text(&vip, "subnet"), php::text(&vip, "descr"));
        match php::text(&vip, "mode").as_str() {
            "carp" => carp.push((format!("{}_vip{}", php::text(&vip, "interface"), php::text(&vip, "vhid")), label)),
            "ipalias" => ipalias.push((php::text(&vip, "subnet"), label)),
            _ => {}
        }
    }
    for list in [&mut interfaces, &mut carp, &mut ipalias] {
        php::natcasesort(list);
    }
    vec![("interfaces", "Interfaces", interfaces), ("carp", "CARP", carp), ("ipalias", "IP Alias", ipalias)]
}

/// `GifSettingsController::getIfOptionsAction` (GRE is the same).
fn if_options(app: &App, request: &Request<'_>) -> Response {
    if !request.is_get {
        return php::ok(json!({"status": "failed"}));
    }
    let document = match crate::load_config(app) {
        Ok(document) => document,
        Err(message) => return failed(message),
    };
    let mut out = vec![("single".to_string(), J::obj(vec![("label", J::str("Manual address"))]))];
    for (key, title, items) in link_groups(&document) {
        let mut group = Vec::new();
        if !items.is_empty() {
            group.push(("items".to_string(), J::Obj(items.into_iter().map(|(k, v)| (k, J::Str(v))).collect())));
        }
        group.push(("title".to_string(), J::str(title)));
        out.push((key.to_string(), J::Obj(group)));
    }
    php::ok_j(J::Obj(out))
}

async fn get(app: &App, request: &Request<'_>, spec: &Spec) -> Response {
    let loaded = match prepare(app, spec).await {
        Ok(loaded) => loaded,
        Err(message) => return failed(message),
    };
    let document = match crate::load_config(app) {
        Ok(document) => document,
        Err(message) => return failed(message),
    };
    let bound = loaded.mvc.model.bind(&document);
    let grid = Grid { mvc: &loaded.mvc, path: spec.path, key: spec.key };
    let uuid = request.arg(0).filter(|uuid| !uuid.is_empty());
    let Some(mut nodes) = grid.get(&bound, uuid, &loaded.options) else {
        return php::ok(json!([]));
    };
    let item = match uuid {
        Some(uuid) => grid.items(&bound).into_iter().find(|item| item.uuid == uuid),
        None => None,
    };
    let leaf = |name: &str| item.as_ref().map(|item| mvc::leaf(&item.children, name).to_string()).unwrap_or_default();
    match spec.kind {
        Kind::Vip => {
            if item.is_some() {
                nodes.set("address", J::Str(format!("{}/{}", leaf("subnet"), leaf("subnet_bits"))));
                nodes.set("vhid_txt", J::Str(vhid_text(&leaf("mode"), &leaf("vhid"), &leaf("advbase"), &leaf("advskew"))));
            }
            let subnet = leaf("subnet");
            let network = if subnet.is_empty() { String::new() } else { format!("{subnet}/{}", leaf("subnet_bits")) };
            nodes.set("network", J::Str(network));
            nodes.remove("subnet");
            nodes.remove("subnet_bits");
        }
        Kind::Neighbor if item.is_some() => nodes.set("origin", J::str("manual")),
        Kind::Gif | Kind::Gre => {
            let value = link_value(&leaf("ipaddr"), &leaf("if"));
            nodes.set("local-addr", J::Str(value.clone()));
            if let Some((_, label)) = link_known(&document).into_iter().find(|(key, _)| key == &value) {
                if label != value {
                    insert_after(&mut nodes, "local-addr", "%local-addr", J::Str(label));
                }
            }
        }
        _ => {}
    }
    php::ok_j(J::Obj(vec![(spec.key.to_string(), nodes)]))
}

fn insert_after(object: &mut J, after: &str, key: &str, value: J) {
    if let J::Obj(pairs) = object {
        let index = pairs.iter().position(|(name, _)| name == after).map(|index| index + 1).unwrap_or(pairs.len());
        pairs.insert(index, (key.to_string(), value));
    }
}

fn unused_vhid(app: &App) -> Response {
    let document = match crate::load_config(app) {
        Ok(document) => document,
        Err(message) => return failed(message),
    };
    let used: Vec<String> = options::section(&document, "virtualip", "vip").iter().map(|vip| php::text(vip, "vhid")).filter(|vhid| !vhid.is_empty()).collect();
    for candidate in 1..=255 {
        if !used.contains(&candidate.to_string()) {
            return php::ok(json!({"vhid": candidate, "status": "ok"}));
        }
    }
    php::ok(json!({"status": "not_found"}))
}

// ---------------------------------------------------------------- add/set

async fn write(app: &App, request: &Request<'_>, spec: &Spec, uuid: Option<&str>) -> Response {
    let posted = match (request.is_get, request.body.and_then(|body| body.get(spec.key))) {
        (false, Some(Value::Object(map))) => map.clone(),
        (false, Some(_)) if uuid.is_none() => Map::new(),
        _ => return php::ok(json!({"result": "failed"})),
    };
    if uuid == Some("") {
        return php::ok(json!({"result": "failed"}));
    }
    let loaded = match prepare(app, spec).await {
        Ok(loaded) => loaded,
        Err(message) => return failed(message),
    };
    let mut after: Vec<(String, String)> = Vec::new();
    let result = {
        let _guard = app.inner.gate.lock().expect("lock");
        let mut document = match crate::load_config(app) {
            Ok(document) => document,
            Err(message) => return failed(message),
        };
        let mut bound = loaded.mvc.model.bind(&document);
        let grid = Grid { mvc: &loaded.mvc, path: spec.path, key: spec.key };
        let existing = uuid.and_then(|uuid| grid.items(&bound).into_iter().find(|item| item.uuid == uuid));
        if let Some(uuid) = uuid {
            if existing.is_none() && !mvc::is_uuid(uuid) {
                return php::ok(json!({"result": "failed"}));
            }
            if spec.kind == Kind::Vip {
                if let Some(old) = &existing {
                    let old_subnet = mvc::leaf(&old.children, "subnet").to_string();
                    let old_if = mvc::leaf(&old.children, "interface").to_string();
                    let post_subnet = posted.get("network").map(php::scalar).unwrap_or_default().split('/').next().unwrap_or("").to_string();
                    let post_if = posted.get("interface").map(php::scalar).unwrap_or_default();
                    if post_subnet != old_subnet {
                        let used = where_used(&document, &old_subnet);
                        if !used.is_empty() {
                            let list: Vec<Value> = used.into_iter().take(2).map(Value::String).collect();
                            return php::ok(json!({"result": "failed", "validations": {"vip.network": list}}));
                        }
                    }
                    if post_subnet != old_subnet || post_if != old_if {
                        let mut addr = old_subnet.clone();
                        if php::is_link_local(&addr) {
                            addr = format!("{addr}@{old_if}");
                        }
                        after.push((format!("/tmp/delete_vip_{uuid}.todo"), addr));
                    }
                }
            }
        }
        let mut item = match existing.clone() {
            Some(item) => item,
            None => {
                let Some(mut fresh) = grid.new_item(&bound) else {
                    return php::ok(json!({"result": "failed"}));
                };
                if let Some(uuid) = uuid {
                    fresh.uuid = uuid.to_string();
                }
                fresh
            }
        };
        let new_uuid = item.uuid.clone();
        let schema = grid.schema().to_vec();
        if let Err(message) = mvc::set_nodes(&schema, &mut item.children, &posted) {
            return php::user_exception(&message, "");
        }
        // Controller overlays and field setters.
        let mut extra = Vec::new();
        match spec.kind {
            Kind::Vlan => {
                let old = existing.as_ref().map(|item| mvc::leaf(&item.children, "vlanif").to_string());
                let new_name = vlan_name(&grid, &bound, &posted, existing.as_ref());
                if let Some(old) = old.as_ref().filter(|old| !old.is_empty() && **old != new_name) {
                    let children = grid.items(&bound).iter().filter(|other| mvc::leaf(&other.children, "if") == old.as_str()).count();
                    if children > 0 {
                        return php::ok(json!({"result": "failed", "validations": {"vlan.vlanif": "This VLAN cannot be deleted because it is used in QinQ interfaces."}}));
                    }
                    if interface_assigned(&document, old) {
                        let tag_changed = posted.get("tag").map(php::scalar).unwrap_or_default() != mvc::leaf(&existing.as_ref().map(|item| item.children.clone()).unwrap_or_default(), "tag");
                        let message = if tag_changed {
                            json!({"vlan.tag": "Interface is assigned and you cannot change the VLAN tag while assigned."})
                        } else {
                            json!({"vlan.vlanif": "Interface is assigned and you cannot change the device name while assigned."})
                        };
                        return php::ok(json!({"result": "failed", "validations": message}));
                    }
                    after.push(("/tmp/.vlans.removed".into(), old.clone()));
                }
                mvc::set_leaf(&mut item.children, "vlanif", &new_name);
                extra.extend(vlan_checks(&document, &item, spec.key));
            }
            Kind::Lagg | Kind::Bridge | Kind::Gif | Kind::Gre => {
                let field = match spec.kind {
                    Kind::Lagg => "laggif",
                    Kind::Bridge => "bridgeif",
                    Kind::Gif => "gifif",
                    _ => "greif",
                };
                let device = match &existing {
                    Some(old) => mvc::leaf(&old.children, field).to_string(),
                    None if uuid.is_some() => posted.get(field).map(php::scalar).unwrap_or_default(),
                    None => {
                        let prefix = field.strip_suffix("if").unwrap_or(field);
                        let taken: Vec<String> = grid.items(&bound).iter().map(|other| mvc::leaf(&other.children, field).to_string()).collect();
                        (0..).map(|index| format!("{prefix}{index}")).find(|name| !taken.contains(name)).unwrap_or_default()
                    }
                };
                if existing.is_some() || uuid.is_none() {
                    mvc::set_leaf(&mut item.children, field, &device);
                }
                if matches!(spec.kind, Kind::Gif | Kind::Gre) {
                    if let Some(value) = posted.get("local-addr") {
                        let value = php::scalar(value);
                        if php::is_ip(&value) {
                            mvc::set_leaf(&mut item.children, "ipaddr", &value);
                            mvc::set_leaf(&mut item.children, "if", "");
                        } else {
                            mvc::set_leaf(&mut item.children, "if", &value);
                            mvc::set_leaf(&mut item.children, "ipaddr", "");
                        }
                    }
                    extra.extend(tunnel_checks(&document, &item, spec.key));
                }
                if spec.kind == Kind::Lagg {
                    extra.extend(lagg_checks(&grid, &bound, &item, spec.key));
                }
                if spec.kind == Kind::Bridge {
                    extra.extend(bridge_checks(&item, spec.key));
                }
                let todo = match spec.kind {
                    Kind::Lagg => Some("/tmp/.lagg.todo"),
                    Kind::Gif => Some("/tmp/.gif.todo"),
                    Kind::Gre => Some("/tmp/.gre.todo"),
                    _ => None,
                };
                if let Some(todo) = todo {
                    after.push((todo.to_string(), device));
                }
            }
            Kind::Vip => {
                if let Some(network) = posted.get("network").map(php::scalar).filter(|value| !value.is_empty()) {
                    let mut parts = network.splitn(2, '/');
                    let subnet = parts.next().unwrap_or("").to_string();
                    let bits = parts.next().unwrap_or("").to_string();
                    mvc::set_leaf(&mut item.children, "subnet", &subnet);
                    mvc::set_leaf(&mut item.children, "subnet_bits", &bits);
                }
            }
            Kind::Vxlan => extra.extend(vxlan_checks(&item, spec.key)),
            _ => {}
        }
        let mut messages = grid.put(&document, &mut bound, item.clone(), &loaded.options);
        if matches!(spec.kind, Kind::Gif | Kind::Gre) {
            messages.retain(|(field, _)| field != &format!("{}.local-addr", spec.key));
            messages.extend(link_checks(&document, &item, spec.key));
        }
        if spec.kind == Kind::Vip {
            messages.extend(vip_checks(&document, &grid, &bound, &item));
        }
        messages.extend(extra);
        let mut validations = mvc::group(messages);
        if spec.kind == Kind::Vip {
            merge_vip_network(&mut validations);
        }
        if !validations.is_empty() {
            json!({"result": "failed", "validations": validations})
        } else {
            loaded.mvc.model.write(&mut document, &bound);
            if let Err(message) = crate::store_config(app, &document) {
                return failed(message);
            }
            if uuid.is_some() {
                json!({"result": "saved"})
            } else {
                json!({"result": "saved", "uuid": new_uuid})
            }
        }
    };
    if result.get("result").and_then(Value::as_str) == Some("saved") {
        for (file, line) in after {
            stash(&file, &line);
        }
    }
    php::ok(result)
}


/// The inherited `setAction` on the whole device model (`areas::whole`):
/// the field messages of this engine for the changed fields, then the
/// model's `performValidation()` for every changed item.
async fn whole_set(app: &App, request: &Request<'_>, spec: &Spec) -> Response {
    use crate::areas::whole;
    let loaded = match prepare(app, spec).await {
        Ok(loaded) => loaded,
        Err(_) => return whole::Outcome::Error.into_response(),
    };
    let validate = |ctx: &whole::Ctx<'_>| -> Vec<whole::Issue> {
        let fields = loaded.mvc.model_validations(ctx.document, ctx.after, "", &loaded.options);
        let mut fields: Vec<whole::Issue> = ctx.keep_changed(fields.into_iter().map(|(key, message)| (key.trim_start_matches('.').to_string(), message)).collect());
        let grid = Grid { mvc: &loaded.mvc, path: spec.path, key: spec.key };
        // field validators the engine does not know: LinkAddressField, VipNetworkField
        for item in grid.items(ctx.after) {
            let key = format!("{}.{}", spec.path, item.uuid);
            if matches!(spec.kind, Kind::Gif | Kind::Gre) && ctx.changed.contains(&format!("{key}.local-addr")) {
                let field = format!("{key}.local-addr");
                fields.retain(|(reference, _)| *reference != field);
                if link_value(mvc::leaf(&item.children, "ipaddr"), mvc::leaf(&item.children, "if")).is_empty() {
                    fields.push((field.clone(), "A value is required.".into()));
                    fields.push((field, "A valid network address is required.".into()));
                } else {
                    fields.extend(link_checks(ctx.document, &item, &key));
                }
            }
            if spec.kind == Kind::Vip {
                let subnet_changed = ctx.changed.contains(&format!("{key}.subnet"));
                let targets = [("subnet", subnet_changed), ("subnet_bits", !subnet_changed && ctx.changed.contains(&format!("{key}.subnet_bits")))];
                for (field, due) in targets {
                    if !due {
                        continue;
                    }
                    let subnet = mvc::leaf(&item.children, "subnet");
                    let bits = mvc::leaf(&item.children, "subnet_bits");
                    if subnet.is_empty() || !php::is_ip(subnet) {
                        fields.push((format!("{key}.{field}"), "A valid network address is required.".into()));
                    } else if bits.is_empty() || !php::is_subnet(&format!("{subnet}/{bits}")) {
                        fields.push((format!("{key}.{field}"), "A valid network subnet is required.".into()));
                    }
                }
            }
        }
        let mut issues = whole::php_field_order(spec.model, ctx.model, ctx.after, fields);
        for item in grid.items(ctx.after) {
            let key = format!("{}.{}", spec.path, item.uuid);
            if !ctx.is_changed(&key) {
                continue;
            }
            let checks = match spec.kind {
                Kind::Vlan => vlan_checks(ctx.document, &item, &key),
                Kind::Gif | Kind::Gre => {
                    let mut out = tunnel_checks(ctx.document, &item, &key);
                    out.extend(link_checks(ctx.document, &item, &key));
                    out
                }
                Kind::Lagg => lagg_checks(&grid, ctx.after, &item, &key),
                Kind::Bridge => bridge_checks(&item, &key),
                Kind::Vxlan => vxlan_checks(&item, &key),
                Kind::Vip => vip_checks(ctx.document, &grid, ctx.after, &item).into_iter().map(|(field, message)| (field.replacen("vip.", &format!("{key}."), 1), message)).collect(),
                _ => Vec::new(),
            };
            issues.extend(checks);
        }
        issues
    };
    let set = whole::Set { model_rel: spec.model, name: spec.key, statics: whole::Statics::new(), validate: &validate, serialize: None, prepare: None };
    whole::run(app, request.is_get, request.body, &set).into_response()
}

// ---------------------------------------------------------------- model checks

/// `VlanSettingsController::generateVlanIfName`.
fn vlan_name(grid: &Grid<'_>, bound: &Bound, posted: &Map<String, Value>, current: Option<&ArrayItem>) -> String {
    let get = |key: &str| posted.get(key).map(php::scalar).unwrap_or_default();
    let parent = get("if");
    let tag = get("tag");
    let prefix = if parent.contains("vlan") { "qinq" } else { "vlan" };
    if !get("vlanif").is_empty() {
        return get("vlanif");
    }
    if let Some(current) = current {
        let name = mvc::leaf(&current.children, "vlanif");
        if name == format!("{parent}_vlan{tag}") {
            return name.to_string();
        }
        if !name.contains("_vlan") && name.starts_with(prefix) {
            return name.to_string();
        }
    }
    let mut highest = 0i64;
    for item in grid.items(bound) {
        let name = mvc::leaf(&item.children, "vlanif");
        if let Some(digits) = name.strip_prefix(prefix) {
            if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) {
                highest = highest.max(digits.parse().unwrap_or(0));
            }
        }
    }
    format!("{prefix}0{}", highest + 1)
}

fn interface_assigned(document: &Document, device: &str) -> bool {
    php::interfaces(document).iter().any(|(_, element)| php::text(element, "if") == device)
}

/// `Vlan::performValidation`.
fn vlan_checks(document: &Document, item: &ArrayItem, key: &str) -> Vec<(String, String)> {
    let get = |name: &str| mvc::leaf(&item.children, name).to_string();
    let (vlanif, parent, tag) = (get("vlanif"), get("if"), get("tag"));
    let prev = options::section(document, "vlans", "vlan")
        .into_iter()
        .find(|vlan| vlan.attr("uuid") == Some(item.uuid.as_str()))
        .map(|vlan| php::text(&vlan, "vlanif"))
        .unwrap_or_default();
    let itself = parent == vlanif || prev == parent;
    let mut out = Vec::new();
    let prefix = if parent.contains("vlan") { "qinq" } else { "vlan" };
    if vlanif != format!("{parent}_vlan{tag}") {
        if !vlanif.starts_with(prefix) {
            out.push((format!("{key}.vlanif"), format!("The device name prefix \"{prefix}\" is required.")));
        } else if !vlan_name_ok(&vlanif, prefix) {
            out.push((
                format!("{key}.vlanif"),
                format!("Only a maximum of 15 characters is allowed starting with \"{prefix}0\" combined with numeric characters and dots, e.g. \"{prefix}0.1.104\"."),
            ));
        }
        if itself {
            out.push((format!("{key}.vlanif"), "VLAN can not be assigned to itself.".into()));
        }
    }
    if itself {
        out.push((format!("{key}.if"), "VLAN can not be assigned to itself.".into()));
    }
    out
}

/// `/^{prefix}0([0-9\.]){1,10}$/`.
fn vlan_name_ok(name: &str, prefix: &str) -> bool {
    let Some(rest) = name.strip_prefix(prefix).and_then(|rest| rest.strip_prefix('0')) else {
        return false;
    };
    (1..=10).contains(&rest.len()) && rest.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.')
}

fn family(address: &str) -> &'static str {
    if address.contains(':') {
        "inet6"
    } else {
        "inet"
    }
}

/// `Gif::performValidation` / `Gre::performValidation`.
fn tunnel_checks(_document: &Document, item: &ArrayItem, key: &str) -> Vec<(String, String)> {
    let get = |name: &str| mvc::leaf(&item.children, name).to_string();
    let local = link_value(&get("ipaddr"), &get("if"));
    let mut out = Vec::new();
    const MESSAGE: &str = "The remote address family has to match the one used in local.";
    if php::is_ip(&local) && family(&local) != family(&get("remote-addr")) {
        out.push((format!("{key}.remote-addr"), MESSAGE.into()));
    }
    if family(&get("tunnel-local-addr")) != family(&get("tunnel-remote-addr")) {
        out.push((format!("{key}.tunnel-remote-addr"), MESSAGE.into()));
    }
    out
}

/// `LinkAddressField` (required, known address or an IP).
fn link_checks(document: &Document, item: &ArrayItem, key: &str) -> Vec<(String, String)> {
    let value = link_value(mvc::leaf(&item.children, "ipaddr"), mvc::leaf(&item.children, "if"));
    let field = format!("{key}.local-addr");
    if value.is_empty() {
        return vec![(field, "A value is required.".into())];
    }
    if link_known(document).iter().any(|(known, _)| known == &value) || php::is_ip(&value) {
        return Vec::new();
    }
    vec![(field, "A valid network address is required.".into())]
}

/// `Lagg::performValidation`. The member-reuse test reads a list that PHP has
/// just overwritten, so it never reports; only the primary member is checked.
fn lagg_checks(_grid: &Grid<'_>, _bound: &Bound, item: &ArrayItem, key: &str) -> Vec<(String, String)> {
    let members: Vec<&str> = mvc::leaf(&item.children, "members").split(',').collect();
    let primary = mvc::leaf(&item.children, "primary_member");
    if !primary.is_empty() && !members.contains(&primary) {
        return vec![(format!("{key}.primary_member"), format!("Primary member {primary} not in member list."))];
    }
    Vec::new()
}

/// `Bridge::performValidation`.
fn bridge_checks(item: &ArrayItem, key: &str) -> Vec<(String, String)> {
    let values = |name: &str| -> Vec<String> { mvc::leaf(&item.children, name).split(',').filter(|v| !v.is_empty()).map(str::to_string).collect() };
    let members = values("members");
    let mut out = Vec::new();
    let span = mvc::leaf(&item.children, "span");
    if !span.is_empty() && span != "0" && members.iter().any(|member| member == span) {
        out.push((format!("{key}.span"), "Span interface cannot be part of the bridge.".into()));
    }
    for section in ["stp", "edge", "autoedge", "ptp", "autoptp", "static", "private"] {
        if values(section).iter().any(|value| !members.contains(value)) {
            out.push((format!("{key}.{section}"), "Contains non bridge members.".into()));
        }
    }
    out
}

/// `VxLan::performValidation`.
fn vxlan_checks(item: &ArrayItem, key: &str) -> Vec<(String, String)> {
    let get = |name: &str| mvc::leaf(&item.children, name).to_string();
    let (group, remote, device) = (get("vxlangroup"), get("vxlanremote"), get("vxlandev"));
    let mut out = Vec::new();
    if group.is_empty() == remote.is_empty() {
        out.push((format!("{key}.vxlanremote"), "Remote address -or- Multicast group has to be specified".into()));
        out.push((format!("{key}.vxlangroup"), "Multicast group -or- Remote address has to be specified".into()));
    }
    if !remote.is_empty() && !device.is_empty() {
        out.push((format!("{key}.vxlandev"), "Remote address is specified, Device must be None".into()));
    }
    if !group.is_empty() && device.is_empty() {
        out.push((format!("{key}.vxlandev"), "Multicast group is specified, a Device must also be specified".into()));
    }
    out
}

fn device_type(document: &Document, interface: &str) -> String {
    for (key, element) in php::interfaces(document) {
        if key == interface {
            // preg_replace('/(?<=..)[0-9].*$/', '', $if): cut at the first digit after two characters.
            let device = php::text(&element, "if");
            let cut = device.char_indices().skip(2).find(|(_, ch)| ch.is_ascii_digit()).map(|(index, _)| index).unwrap_or(device.len());
            return device[..cut].to_string();
        }
    }
    "mismatch".into()
}

fn ipv4_u32(address: &str) -> Option<u32> {
    address.parse::<std::net::Ipv4Addr>().ok().map(u32::from)
}

/// `Vip::performValidation` for the item being saved.
fn vip_checks(document: &Document, grid: &Grid<'_>, bound: &Bound, item: &ArrayItem) -> Vec<(String, String)> {
    let get = |name: &str| mvc::leaf(&item.children, name).to_string();
    let (mode, subnet, bits, interface, vhid) = (get("mode"), get("subnet"), get("subnet_bits"), get("interface"), get("vhid"));
    let virtual_types = ["lo", "ipsec", "l2tp", "ppp", "pppoe", "pptp"];
    let all = grid.items(bound);
    let mut out = Vec::new();
    if mode == "carp" || mode == "ipalias" {
        let bits_n: u32 = bits.parse().unwrap_or(99);
        if php::is_subnet(&format!("{subnet}/{bits}")) && !subnet.contains(':') && bits_n <= 30 {
            if let Some(addr) = ipv4_u32(&subnet) {
                let mask = if bits_n == 0 { 0 } else { u32::MAX << (32 - bits_n) };
                if addr == addr & mask {
                    out.push(("vip.subnet".into(), "You cannot use the network address.".into()));
                } else if addr == (addr & mask) | !mask {
                    out.push(("vip.subnet".into(), "You cannot use the broadcast address.".into()));
                }
            }
        }
    } else if mode == "proxyarp" {
        let net = format!("{subnet}/{bits}");
        if php::is_subnet(&net) && !strict_subnet(&subnet, &bits) {
            out.push(("vip.subnet".into(), "Only strict subnets are allowed for Proxy ARP types (e.g. 192.168.0.0/24, 192.168.1.1/32).".into()));
        }
        if virtual_types.contains(&device_type(document, &interface).as_str()) {
            out.push(("vip.mode".into(), "The current interface type does not support this mode.".into()));
        }
    }
    let first_carp = |iface: &str, vhid: &str| {
        all.iter().find(|other| mvc::leaf(&other.children, "mode") == "carp" && mvc::leaf(&other.children, "interface") == iface && mvc::leaf(&other.children, "vhid") == vhid).cloned()
    };
    if mode == "carp" {
        if virtual_types.contains(&device_type(document, &interface).as_str()) {
            out.push(("vip.mode".into(), "The current interface type does not support this mode.".into()));
        }
        if php::php_empty(Some(&Value::String(get("password")))) {
            out.push(("vip.password".into(), "You must specify a CARP password that is shared between the two VHID members.".into()));
        }
        if php::php_empty(Some(&Value::String(vhid.clone()))) {
            out.push(("vip.vhid".into(), "A VHID must be selected for this CARP VIP.".into()));
        } else if let Some(first) = first_carp(&interface, &vhid).filter(|first| first.uuid != item.uuid) {
            out.push((
                "vip.vhid".into(),
                format!("VHID {vhid} is already in use on interface {}. Pick a unique number on this interface.", mvc::leaf(&first.children, "interface")),
            ));
        }
        if !subnet.contains(':') && !get("peer6").is_empty() {
            out.push(("vip.peer6".into(), "An (unicast) address can only be configured for the same protocol family.".into()));
        } else if subnet.contains(':') && !get("peer").is_empty() {
            out.push(("vip.peer".into(), "An (unicast) address can only be configured for the same protocol family.".into()));
        }
    } else if mode == "ipalias" {
        if virtual_types.contains(&device_type(document, &interface).as_str()) && !php::php_empty(Some(&Value::String(vhid.clone()))) {
            out.push(("vip.vhid".into(), "The current interface type does not support this mode.".into()));
        } else if !php::php_empty(Some(&Value::String(vhid.clone()))) && first_carp(&interface, &vhid).is_none() {
            out.push(("vip.vhid".into(), format!("VHID {vhid} must be defined on interface {interface} as a CARP VIP first.")));
        }
    }
    let scoped = |subnet: &str, interface: &str| if php::is_link_local(subnet) { format!("{subnet}@{interface}") } else { subnet.to_string() };
    let mine = scoped(&subnet, &interface);
    for other in &all {
        if other.uuid != item.uuid && scoped(mvc::leaf(&other.children, "subnet"), mvc::leaf(&other.children, "interface")) == mine {
            out.push(("vip.subnet".into(), "Address already assigned.".into()));
        }
    }
    out
}

/// `Util::isSubnetStrict`: the address is the network address of its prefix.
fn strict_subnet(subnet: &str, bits: &str) -> bool {
    let Ok(bits) = bits.parse::<u32>() else {
        return false;
    };
    match subnet.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(addr)) => {
            let value = u32::from(addr);
            let mask = if bits == 0 { 0 } else { u32::MAX.checked_shl(32 - bits.min(32)).unwrap_or(0) };
            value & mask == value
        }
        Ok(std::net::IpAddr::V6(addr)) => {
            let value = u128::from(addr);
            let mask = if bits == 0 { 0 } else { u128::MAX.checked_shl(128 - bits.min(128)).unwrap_or(0) };
            value & mask == value
        }
        Err(_) => false,
    }
}

/// `handleFormValidations`: subnet / subnet_bits messages move to `vip.network` (a list).
fn merge_vip_network(validations: &mut Map<String, Value>) {
    let mut moved: Vec<Value> = Vec::new();
    for field in ["vip.subnet", "vip.subnet_bits"] {
        if let Some(value) = validations.shift_remove(field) {
            match value {
                Value::Array(items) => moved.extend(items),
                other => moved.push(other),
            }
        }
    }
    if !moved.is_empty() {
        let entry = validations.entry("vip.network").or_insert_with(|| Value::Array(Vec::new()));
        if let Value::String(text) = entry.clone() {
            *entry = Value::Array(vec![Value::String(text)]);
        }
        if let Value::Array(items) = entry {
            items.extend(moved);
        }
    }
}

/// `Vip::whereUsed`: NAT rules that name this address.
fn where_used(document: &Document, address: &str) -> Vec<String> {
    let mut out = Vec::new();
    if address.is_empty() {
        return out;
    }
    fn walk(element: &opn_model::Element, path: &mut Vec<String>, describe: &mut Vec<String>, address: &str, out: &mut Vec<String>) {
        for child in element.element_children() {
            path.push(child.name.clone());
            let descr = ["description", "descr", "name"].iter().map(|key| php::text(child, key)).find(|text| !text.is_empty()).unwrap_or_default();
            describe.push(descr);
            if !child.has_element_child() && child.text() == address {
                let joined = path.join(".");
                let label = describe.iter().rev().skip(1).find(|text| !text.is_empty()).cloned().unwrap_or_default();
                if joined.starts_with("nat.outbound.rule.") {
                    out.push(format!("Address {address} referenced by outbound nat rule \"{label}\""));
                } else if joined.starts_with("nat.rule.") {
                    out.push(format!("Address {address} referenced by port forward \"{label}\""));
                }
            }
            walk(child, path, describe, address, out);
            path.pop();
            describe.pop();
        }
    }
    walk(&document.root, &mut Vec::new(), &mut Vec::new(), address, &mut out);
    out
}

// ---------------------------------------------------------------- delete

async fn del(app: &App, request: &Request<'_>, spec: &Spec) -> Response {
    if request.is_get {
        return php::ok(json!({"result": "failed"}));
    }
    let uuids: Vec<String> = request.arg(0).unwrap_or("").split(',').filter(|id| !id.is_empty()).map(str::to_string).collect();
    let mvc = match mvc::load(spec.model) {
        Ok(mvc) => mvc,
        Err(message) => return failed(message),
    };
    let mut after: Vec<(String, String)> = Vec::new();
    let result = {
        let _guard = app.inner.gate.lock().expect("lock");
        let mut document = match crate::load_config(app) {
            Ok(document) => document,
            Err(message) => return failed(message),
        };
        let mut bound = mvc.model.bind(&document);
        let grid = Grid { mvc: &mvc, path: spec.path, key: spec.key };
        let items = grid.items(&bound);
        for uuid in &uuids {
            let Some(item) = items.iter().find(|item| &item.uuid == uuid) else {
                continue;
            };
            let get = |name: &str| mvc::leaf(&item.children, name).to_string();
            let users = |device: &str| -> Vec<(String, opn_model::Element)> {
                php::interfaces(&document).into_iter().filter(|(_, element)| php::text(element, "if") == device).collect()
            };
            match spec.kind {
                Kind::Vlan => {
                    let vlanif = get("vlanif");
                    if items.iter().any(|other| mvc::leaf(&other.children, "if") == vlanif) {
                        return php::user_exception("This VLAN cannot be deleted because it is used in QinQ interfaces.", "");
                    }
                    if !vlanif.is_empty() && interface_assigned(&document, &vlanif) {
                        return php::user_exception("This VLAN cannot be deleted because it is assigned as an interface.", "");
                    }
                    after.push(("/tmp/.vlans.removed".into(), vlanif));
                }
                Kind::Lagg => {
                    let laggif = get("laggif");
                    let mut uses: Vec<(String, String)> = Vec::new();
                    let mut last_key = String::new();
                    for (key, element) in php::interfaces(&document) {
                        if php::text(&element, "if") == laggif {
                            let descr = php::text(&element, "descr");
                            uses.push((format!("interfaces.{key}"), if descr.is_empty() { key.clone() } else { descr }));
                        }
                        last_key = key;
                    }
                    for vlan in options::section(&document, "vlans", "vlan") {
                        if php::text(&vlan, "if") == laggif {
                            let descr = php::text(&vlan, "descr");
                            uses.push((php::text(&vlan, "vlanif"), if descr.is_empty() { last_key.clone() } else { descr }));
                        }
                    }
                    if !uses.is_empty() {
                        let list: String = uses.iter().map(|(key, value)| html_escape(&format!("\n[{key}] {value}"))).collect();
                        return php::user_exception(&format!("Cannot delete LAGG. Currently in use by {list}"), "LAGG in use");
                    }
                    after.push(("/tmp/.lagg.todo".into(), laggif));
                }
                Kind::Bridge | Kind::Gif | Kind::Gre => {
                    let (field, noun, title) = match spec.kind {
                        Kind::Bridge => ("bridgeif", "bridge", "Bridge in use"),
                        Kind::Gif => ("gifif", "GIF", "GIF in use"),
                        _ => ("greif", "GRE", "GRE in use"),
                    };
                    if let Some((key, _)) = users(&get(field)).first() {
                        return php::user_exception(&format!("Cannot delete {noun}. Currently in use by [{key}] "), title);
                    }
                    if spec.kind != Kind::Bridge {
                        after.push((format!("/tmp/.{}.todo", field.strip_suffix("if").unwrap_or(field)), get(field)));
                    }
                }
                Kind::Vip => {
                    let used = where_used(&document, &get("subnet"));
                    if !used.is_empty() {
                        return php::user_exception(&used.into_iter().take(5).collect::<Vec<_>>().join("<br/>"), "Item in use by");
                    }
                    if get("mode") == "carp" {
                        let vhid = get("vhid");
                        if items.iter().any(|other| mvc::leaf(&other.children, "mode") == "ipalias" && mvc::leaf(&other.children, "vhid") == vhid) {
                            return php::user_exception(&format!("Cannot delete CARP Virtual IP, IP Alias with VHID Group {vhid} still exists."), "Error");
                        }
                    }
                    let mut addr = get("subnet");
                    if php::is_link_local(&addr) {
                        addr = format!("{addr}@{}", get("interface"));
                    }
                    after.push((format!("/tmp/delete_vip_{uuid}.todo"), addr));
                }
                _ => {}
            }
        }
        let mut result = "failed";
        let mut changed = false;
        for uuid in &uuids {
            if grid.remove(&mut bound, uuid) {
                changed = true;
                result = "deleted";
            } else {
                result = "not found";
            }
        }
        if changed {
            mvc.model.write(&mut document, &bound);
            if let Err(message) = crate::store_config(app, &document) {
                return failed(message);
            }
        }
        result
    };
    if result == "deleted" || (result != "failed" && spec.kind == Kind::Lagg) {
        for (file, line) in after {
            stash(&file, &line);
        }
    }
    php::ok(json!({"result": result}))
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

// ---------------------------------------------------------------- container models

/// `getAction` / `setAction` of an `ApiMutableModelControllerBase` on a container model.
async fn container(app: &App, request: &Request<'_>, model: &str, name: &str) -> Response {
    let mvc = match mvc::load(model) {
        Ok(mvc) => mvc,
        Err(message) => return failed(message),
    };
    let document = match crate::load_config(app) {
        Ok(document) => document,
        Err(message) => return failed(message),
    };
    let options = options::for_model(app, &mvc, &document).await;
    match request.action {
        "get" => {
            if !request.is_get {
                return php::ok(json!([]));
            }
            let bound = mvc.model.bind(&document);
            php::ok_j(J::Obj(vec![(name.to_string(), mvc.nodes(&mvc.model.items, &bound.nodes, &options))]))
        }
        "set" => {
            if request.is_get {
                return php::ok(json!({"result": "failed"}));
            }
            let _guard = app.inner.gate.lock().expect("lock");
            let mut document = match crate::load_config(app) {
                Ok(document) => document,
                Err(message) => return failed(message),
            };
            let mut bound = mvc.model.bind(&document);
            if let Some(Value::Object(posted)) = request.body.and_then(|body| body.get(name)) {
                if let Err(message) = set_tree(&mvc.model.items, &mut bound.nodes, posted) {
                    return php::user_exception(&message, "");
                }
            }
            let validations = mvc::group(mvc.model_validations(&document, &bound, name, &options));
            if !validations.is_empty() {
                return php::ok(json!({"result": "failed", "validations": validations}));
            }
            mvc.model.write(&mut document, &bound);
            match crate::store_config(app, &document) {
                Ok(()) => php::ok(json!({"result": "saved"})),
                Err(message) => failed(message),
            }
        }
        _ => php::ok(json!({"errorMessage": "Endpoint not found"})),
    }
}

/// `setNodes` over containers.
fn set_tree(schema: &[NodeSchema], nodes: &mut [(String, NodeValue)], posted: &Map<String, Value>) -> Result<(), String> {
    let mut leaves = Map::new();
    for (key, value) in posted {
        let Some(node) = schema.iter().find(|node| &node.name == key) else {
            continue;
        };
        match (&node.kind, value) {
            (NodeKind::Container { children }, Value::Object(inner)) => {
                if let Some((_, NodeValue::Container(slot))) = nodes.iter_mut().find(|(name, _)| name == key) {
                    set_tree(children, slot, inner)?;
                }
            }
            (NodeKind::Container { .. }, _) => return Err(format!("Invalid input type for {key}: expected a list")),
            (NodeKind::Leaf(_), _) => {
                leaves.insert(key.clone(), value.clone());
            }
            _ => {}
        }
    }
    mvc::set_nodes(schema, nodes, &leaves)
}

async fn settings(app: &App, request: &Request<'_>) -> Option<Response> {
    let response = match request.action {
        "get" => {
            let response = container(app, request, "OPNsense/Interfaces/Settings.xml", "settings").await;
            if !request.is_get {
                return Some(response);
            }
            let duids = php::configd_ordered(app, &php::configdp("interface settings gen_duid", &[""])).await.unwrap_or(J::Null);
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.ok()?;
            let mut body = php::decode_ordered(std::str::from_utf8(&bytes).ok()?).unwrap_or(J::Obj(Vec::new()));
            body.set("duids", duids);
            php::ok_j(body)
        }
        "set" => container(app, request, "OPNsense/Interfaces/Settings.xml", "settings").await,
        "reconfigure" => reconfigure(app, request, Reconf::Lower("interface settings configure")).await,
        _ => return None,
    };
    Some(response)
}

async fn hostwatch_settings(app: &App, request: &Request<'_>) -> Option<Response> {
    if !matches!(request.action, "get" | "set") {
        return None;
    }
    Some(container(app, request, "OPNsense/Hostdiscovery/Hostwatch.xml", "hostdiscovery").await)
}

fn hostwatch_enabled(app: &App) -> bool {
    let Ok(document) = crate::load_config(app) else {
        return false;
    };
    let Ok(mvc) = mvc::load("OPNsense/Hostdiscovery/Hostwatch.xml") else {
        return false;
    };
    let bound = mvc.model.bind(&document);
    let general = bound.nodes.iter().find(|(name, _)| name == "general").map(|(_, value)| value);
    match general {
        Some(NodeValue::Container(children)) => mvc::leaf(children, "enabled") == "1",
        _ => false,
    }
}

async fn hostwatch_status(app: &App) -> Value {
    let response = php::configd_run(app, "'hostwatch' status").await;
    let status = if response.find("not running").is_some_and(|index| index > 0) {
        if hostwatch_enabled(app) {
            "stopped"
        } else {
            "disabled"
        }
    } else if response.find("is running").is_some_and(|index| index > 0) {
        "running"
    } else if !hostwatch_enabled(app) {
        "disabled"
    } else {
        "unknown"
    };
    json!({"status": status, "widget": {"caption_restart": "Restart", "caption_start": "Start", "caption_stop": "Stop"}})
}

/// `Hostdiscovery\Api\ServiceController` (an `ApiMutableServiceControllerBase`).
async fn hostwatch_service(app: &App, request: &Request<'_>) -> Option<Response> {
    let response = match request.action {
        "status" => php::ok(hostwatch_status(app).await),
        "start" | "stop" | "restart" => {
            if request.is_get {
                php::ok(json!({"response": []}))
            } else {
                let reply = php::configd_run(app, &format!("'hostwatch' {}", request.action)).await;
                php::ok(json!({"response": reply.trim()}))
            }
        }
        "reconfigure" => {
            if request.is_get {
                return Some(php::ok(json!({"status": "failed"})));
            }
            let enabled = hostwatch_enabled(app);
            let _ = php::configd_run(app, "'hostwatch' stop").await;
            let result = php::configd_run(app, &php::configdp("template reload", &["OPNsense/Hostdiscovery"])).await;
            if result.trim() != "OK" {
                return Some(php::user_exception(
                    "Template generation failed for internal service \"hostwatch\". See backend log for details.",
                    "Configuration exception",
                ));
            }
            if enabled {
                let _ = php::configd_run(app, "'hostwatch' start").await;
            }
            php::ok(json!({"status": "ok"}))
        }
        "search" => {
            let document = crate::load_config(app).ok()?;
            let mut names: Vec<(String, String)> = Vec::new();
            for (key, element) in php::interfaces(&document) {
                let device = php::text(&element, "if");
                if !device.is_empty() {
                    names.push((device, php::describe(&key, &element)));
                }
            }
            let data = php::configd_json(app, "hostwatch dump_full").await.unwrap_or(Value::Null);
            let source = data.get("source").cloned().unwrap_or(Value::Null);
            let mut records = Vec::new();
            for row in data.get("rows").and_then(Value::as_array).cloned().unwrap_or_default() {
                let cell = |index: usize| row.get(index).cloned().unwrap_or(Value::Null);
                let device = php::scalar(&cell(0));
                let mut record = Map::new();
                record.insert("source".into(), source.clone());
                record.insert("interface_name".into(), php::lookup(&names, &device).map(|name| Value::String(name.to_string())).unwrap_or(cell(0)));
                record.insert("ether_address".into(), cell(1));
                record.insert("ip_address".into(), cell(2));
                record.insert("organization_name".into(), cell(3));
                record.insert("first_seen".into(), cell(4));
                record.insert("last_seen".into(), cell(5));
                records.push(record);
            }
            php::ok(php::search_recordset(records, request, None, &|_| true))
        }
        _ => return None,
    };
    Some(response)
}
