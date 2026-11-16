//! `OPNsense\Interfaces\Api\AssignmentController` with the `NetworkInterface`
//! model (26.7): a `:memory:` model filled from `config.xml` interfaces.
//! Description and lock are written at once; a device change or a removal is
//! queued in `/tmp/.interfaces.todo` until `reconfigure` runs `interface apply`.

use axum::response::Response;
use opn_model::{ArrayItem, Bound, Document, Element};
use serde_json::{json, Map, Value};

use super::super::Request;
use super::devices::stash_path;
use super::mvc::{self, Grid, Mvc};
use super::options;
use super::php::{self, J};
use crate::App;

const MODEL: &str = "OPNsense/Interfaces/NetworkInterface.xml";

fn todo_path() -> std::path::PathBuf {
    stash_path("/tmp/.interfaces.todo")
}

fn read_todo() -> Map<String, Value> {
    std::fs::read_to_string(todo_path()).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok()).and_then(|value| value.as_object().cloned()).unwrap_or_default()
}

fn store_todo(id: &str, payload: Value) {
    let mut data = read_todo();
    let entry = data.entry(id.to_string()).or_insert_with(|| json!({}));
    if let (Some(target), Some(source)) = (entry.as_object_mut(), payload.as_object()) {
        for (key, value) in source {
            target.insert(key.clone(), value.clone());
        }
    }
    let _ = std::fs::write(todo_path(), Value::Object(data).to_string());
}

/// Assigned, non-virtual interfaces in config order.
fn assignments(document: &Document) -> Vec<(String, Element)> {
    php::interfaces(document).into_iter().filter(|(_, element)| php::php_empty(Some(&Value::String(php::text(element, "virtual"))))).collect()
}

/// `IfDescField::getDescription` when it differs from the stored value.
fn if_desc(descr: &str, uuid: &str) -> Option<String> {
    if !descr.is_empty() || uuid.len() > 30 {
        return None;
    }
    let upper = uuid.to_uppercase();
    (upper != descr).then_some(upper)
}

/// The model as `NetworkInterface::__construct` fills it.
fn build(mvc: &Mvc, document: &Document, opts: &[(String, J)]) -> Bound {
    let mut bound = mvc.model.bind(&Document::parse("<opnsense/>").expect("empty"));
    let todo = read_todo();
    let mut items = Vec::new();
    for (key, element) in assignments(document) {
        let pending = todo.get(&key);
        if pending.and_then(|entry| entry.get("pending_action")).and_then(Value::as_str) == Some("delete") {
            continue;
        }
        let Ok((_, mut children)) = mvc.model.new_item("interface") else {
            continue;
        };
        let device = pending.and_then(|entry| entry.get("pending_if")).map(php::scalar).unwrap_or_else(|| php::text(&element, "if"));
        mvc::set_leaf(&mut children, "descr", &php::text(&element, "descr"));
        mvc::set_leaf(&mut children, "identifier", &key);
        mvc::set_leaf(&mut children, "lock", if php::php_empty(Some(&Value::String(php::text(&element, "lock")))) { "0" } else { "1" });
        set_device(&mut children, &device, opts);
        items.push(ArrayItem { uuid: key, children });
    }
    let _ = mvc.model.replace_items(&mut bound, "interface", items);
    bound
}

/// `DeviceField::setValue`: icon and optgroup follow the device.
fn set_device(children: &mut [(String, opn_model::NodeValue)], device: &str, opts: &[(String, J)]) {
    let mut icon = "fa fa-plug text-muted".to_string();
    let mut optgroup = String::new();
    if let Some((_, option)) = opts.iter().find(|(key, _)| key == device) {
        optgroup = option.get("optgroup").map(J::text).unwrap_or_default();
        if let Some(found) = option.get("data").and_then(|data| data.get("icon")).map(J::text).filter(|icon| !icon.is_empty()) {
            icon = found;
        }
    }
    mvc::set_leaf(children, "icon", &icon);
    mvc::set_leaf(children, "optgroup", &optgroup);
    mvc::set_leaf(children, "if", device);
}

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "interfaces" || request.controller != "assignment" {
        return None;
    }
    if request.action == "reconfigure" {
        return Some(reconfigure(app, request).await);
    }
    if !matches!(request.action, "search_item" | "get_item" | "add_item" | "set_item" | "del_item" | "get" | "set") {
        return None;
    }
    let mvc = match mvc::load(MODEL) {
        Ok(mvc) => mvc,
        Err(message) => return Some(php::ok(json!({"result": "failed", "errorMessage": message}))),
    };
    let document = crate::load_config(app).ok()?;
    let options = options::for_model(app, &mvc, &document).await;
    let opts = options.get("if").cloned().unwrap_or_default();
    let grid = Grid { mvc: &mvc, path: "interface", key: "interface" };
    let response = match request.action {
        "search_item" => {
            let bound = build(&mvc, &document, &opts);
            let mut rows = grid.rows(&bound, &options);
            for row in rows.iter_mut() {
                let uuid = row.get("uuid").map(php::scalar).unwrap_or_default();
                if let Some(descr) = if_desc(&row.get("descr").map(php::scalar).unwrap_or_default(), &uuid) {
                    // Right after `descr`, where PHP's row has it.
                    let at = row.keys().position(|key| key == "descr").map_or(row.len(), |index| index + 1);
                    row.shift_insert(at, "%descr".into(), Value::String(descr));
                }
            }
            php::ok(mvc.search(rows, request, None, None))
        }
        "get_item" => {
            let bound = build(&mvc, &document, &opts);
            let uuid = request.arg(0).filter(|arg| !arg.is_empty());
            match grid.get(&bound, uuid, &options) {
                Some(mut nodes) => {
                    let descr = nodes.get("descr").map(J::text).unwrap_or_default();
                    if let Some(shown) = uuid.and_then(|uuid| if_desc(&descr, uuid)) {
                        if let J::Obj(pairs) = &mut nodes {
                            let index = pairs.iter().position(|(name, _)| name == "descr").map(|index| index + 1).unwrap_or(0);
                            pairs.insert(index, ("%descr".into(), J::Str(shown)));
                        }
                    }
                    php::ok_j(J::Obj(vec![("interface".into(), nodes)]))
                }
                None => php::ok(json!([])),
            }
        }
        "get" if request.args.is_empty() => {
            // getAction: every assignment as get_item builds it, keyed by interface.
            let bound = build(&mvc, &document, &opts);
            let rows = grid.rows(&bound, &options);
            let mut entries = Vec::new();
            for row in rows {
                let uuid = row.get("uuid").map(php::scalar).unwrap_or_default();
                if let Some(mut nodes) = grid.get(&bound, Some(&uuid), &options) {
                    let descr = nodes.get("descr").map(J::text).unwrap_or_default();
                    if let Some(shown) = if_desc(&descr, &uuid) {
                        if let J::Obj(pairs) = &mut nodes {
                            let index = pairs.iter().position(|(name, _)| name == "descr").map(|index| index + 1).unwrap_or(0);
                            pairs.insert(index, ("%descr".into(), J::Str(shown)));
                        }
                    }
                    entries.push((uuid, nodes));
                }
            }
            php::ok_j(J::Obj(vec![("interface".into(), J::Obj(vec![("interface".into(), J::Obj(entries))]))]))
        }
        "add_item" | "set_item" => write(app, request, &mvc, &options, &opts).await,
        "set" => whole_set(app, request, &mvc, &options, &opts),
        "del_item" => del(app, request, &mvc, &opts).await,
        _ => return None,
    };
    Some(response)
}

async fn write(app: &App, request: &Request<'_>, mvc: &Mvc, options: &mvc::Options, opts: &[(String, J)]) -> Response {
    let set = request.action == "set_item";
    let target = request.arg(0).unwrap_or("");
    let Some(Value::Object(posted)) = request.body.and_then(|body| body.get("interface")).filter(|_| !request.is_get) else {
        return php::ok(json!({"result": "failed"}));
    };
    if set && target.is_empty() {
        return php::ok(json!({"result": "failed"}));
    }
    let grid = Grid { mvc, path: "interface", key: "interface" };
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match crate::load_config(app) {
        Ok(document) => document,
        Err(message) => return php::ok(json!({"result": "failed", "errorMessage": message})),
    };
    let mut bound = build(mvc, &document, opts);
    let existing = grid.items(&bound).into_iter().find(|item| item.uuid == target);
    let mut item = match (set, existing) {
        (true, Some(item)) => item,
        (true, None) if !mvc::is_uuid(target) => return php::ok(json!({"result": "failed"})),
        _ => {
            let Some(mut fresh) = grid.new_item(&bound) else {
                return php::ok(json!({"result": "failed"}));
            };
            if set {
                fresh.uuid = target.to_string();
            }
            fresh
        }
    };
    let schema = grid.schema().to_vec();
    if let Err(message) = mvc::set_nodes(&schema, &mut item.children, posted) {
        return php::user_exception(&message, "");
    }
    let device = mvc::leaf(&item.children, "if").to_string();
    set_device(&mut item.children, &device, opts);
    let mut messages = grid.put(&document, &mut bound, item.clone(), options);
    messages.retain(|(field, message)| !(field == "interface.descr" && message.contains("between 1 and 255")));
    if device.starts_with("bridge") && device[6..].starts_with(|ch: char| ch.is_ascii_digit()) {
        for bridge in options::section(&document, "bridges", "bridged") {
            if php::text(&bridge, "members").split(',').any(|member| member == item.uuid) {
                messages.push((
                    "interface.if".into(),
                    format!("You cannot set device {device} to interface {} because it cannot be a member of itself.", item.uuid),
                ));
            }
        }
    }
    let validations = mvc::group(messages);
    if !validations.is_empty() {
        return php::ok(json!({"result": "failed", "validations": validations}));
    }
    serialize(&mut document, &grid, &bound);
    if let Err(message) = crate::store_config(app, &document) {
        return php::ok(json!({"result": "failed", "errorMessage": message}));
    }
    if set {
        php::ok(json!({"result": "saved"}))
    } else {
        php::ok(json!({"result": "saved", "uuid": item.uuid}))
    }
}

/// The inherited `setAction` on the in-memory assignments model: the
/// constructor `add()`s every assignment, so every field is validated;
/// `serializeToConfig()` writes descr/lock, queues relinks and deletions and
/// appends new `optN` interfaces.
fn whole_set(app: &App, request: &Request<'_>, mvc: &Mvc, options: &mvc::Options, opts: &[(String, J)]) -> Response {
    use crate::areas::whole;
    let grid = Grid { mvc, path: "interface", key: "interface" };
    let prepare = |_: &opn_model::Model, document: &Document| build(mvc, document, opts);
    let validate = |ctx: &whole::Ctx<'_>| -> Vec<whole::Issue> {
        let fields = mvc.model_validations(ctx.document, ctx.after, "", options);
        let mut issues: Vec<whole::Issue> = fields.into_iter().map(|(key, message)| (key.trim_start_matches('.').to_string(), message)).collect();
        issues.retain(|(field, message)| !(field.ends_with(".descr") && message.contains("between 1 and 255")));
        let mut issues = whole::php_field_order(MODEL, ctx.model, ctx.after, ctx.keep_changed(issues));
        for item in grid.items(ctx.after) {
            let device = mvc::leaf(&item.children, "if");
            if device.starts_with("bridge") && device[6..].starts_with(|ch: char| ch.is_ascii_digit()) {
                for bridge in options::section(ctx.document, "bridges", "bridged") {
                    if php::text(&bridge, "members").split(',').any(|member| member == item.uuid) {
                        issues.push((
                            format!("interface.{}.if", item.uuid),
                            format!("You cannot set device {device} to interface {} because it cannot be a member of itself.", item.uuid),
                        ));
                    }
                }
            }
        }
        issues
    };
    let store = |ctx: &whole::Ctx<'_>, document: &mut Document| {
        serialize(document, &grid, ctx.after);
        true
    };
    let set = whole::Set { model_rel: MODEL, name: "interface", statics: whole::Statics::new(), validate: &validate, serialize: Some(&store), prepare: Some(&prepare) };
    whole::run(app, request.is_get, request.body, &set).into_response()
}

/// `NetworkInterface::serializeToConfig`.
fn serialize(document: &mut Document, grid: &Grid<'_>, bound: &Bound) {
    let items = grid.items(bound);
    let existing: Vec<(String, Element)> = assignments(document);
    let mut taken: Vec<String> = Vec::new();
    for (key, element) in &existing {
        taken.push(key.clone());
        match items.iter().find(|item| &item.uuid == key) {
            None => store_todo(key, json!({"pending_action": "delete"})),
            Some(item) => {
                let interfaces = document.root.child_mut("interfaces");
                let node = interfaces.child_mut(key);
                node.child_mut("descr").set_text(mvc::leaf(&item.children, "descr"));
                node.child_mut("lock").set_text(mvc::leaf(&item.children, "lock"));
                let device = mvc::leaf(&item.children, "if");
                if php::text(element, "if") != device {
                    store_todo(key, json!({"pending_action": "relink", "pending_if": device}));
                }
            }
        }
    }
    let mut next = 1;
    for item in &items {
        if existing.iter().any(|(key, _)| key == &item.uuid) {
            continue;
        }
        while taken.contains(&format!("opt{next}")) {
            next += 1;
        }
        let name = format!("opt{next}");
        let interfaces = document.root.child_mut("interfaces");
        let node = interfaces.append_element(&name);
        node.append_element("if").set_text(mvc::leaf(&item.children, "if"));
        node.append_element("descr").set_text(mvc::leaf(&item.children, "descr"));
        node.append_element("lock").set_text(mvc::leaf(&item.children, "lock"));
        taken.push(name);
        next += 1;
    }
}

async fn del(app: &App, request: &Request<'_>, mvc: &Mvc, opts: &[(String, J)]) -> Response {
    if request.is_get {
        return php::ok(json!({"status": "failed"}));
    }
    let names: Vec<String> = request.arg(0).unwrap_or("").split(',').map(str::to_string).collect();
    let grid = Grid { mvc, path: "interface", key: "interface" };
    let _guard = app.inner.gate.lock().expect("lock");
    let mut document = match crate::load_config(app) {
        Ok(document) => document,
        Err(message) => return php::ok(json!({"result": "failed", "errorMessage": message})),
    };
    let checks: [(&str, &str, &str); 4] = [
        ("ifgroups", "ifgroupentry", "The interface is part of a group. Please remove it from the group to continue"),
        ("bridges", "bridged", "The interface is part of a bridge. Please remove it from the bridge to continue"),
        ("gres", "gre", "The interface is part of a gre tunnel. Please delete the tunnel to continue"),
        ("gifs", "gif", "The interface is part of a gif tunnel. Please delete the tunnel to continue"),
    ];
    for (outer, inner, message) in checks {
        for name in &names {
            for node in options::section(&document, outer, inner) {
                let members: Vec<String> = ["members", "if"]
                    .iter()
                    .flat_map(|tag| php::text(&node, tag).split(',').filter(|m| !m.is_empty()).map(|m| m.split("_vip").next().unwrap_or("").to_string()).collect::<Vec<_>>())
                    .collect();
                if members.contains(name) {
                    return php::user_exception(message, &format!("[{name}] in use"));
                }
            }
            // `!empty($interfaces->$ifname->lock)`: SimpleXML counts `<lock>0</lock>` as empty.
            let locked = php::interfaces(&document).into_iter().any(|(key, element)| &key == name && !php::php_empty(Some(&Value::String(php::text(&element, "lock")))));
            if locked {
                return php::user_exception("Interface locked, unset lock first before removal", "locked");
            }
        }
    }
    let mut bound = build(mvc, &document, opts);
    let mut result = "failed";
    let mut changed = false;
    for name in names.iter().filter(|name| !name.is_empty()) {
        if grid.remove(&mut bound, name) {
            changed = true;
            result = "deleted";
        } else {
            result = "not found";
        }
    }
    if changed {
        serialize(&mut document, &grid, &bound);
        if let Err(message) = crate::store_config(app, &document) {
            return php::ok(json!({"result": "failed", "errorMessage": message}));
        }
    }
    php::ok(json!({"result": result}))
}

/// `cleanRules`: drop the interface from filter/NAT rules (rules left without an interface are removed).
fn clean_rules(document: &mut Document, ifname: &str) {
    let paths: [&[&str]; 7] = [
        &["filter"],
        &["nat"],
        &["nat", "outbound"],
        &["OPNsense", "Firewall", "Filter", "rules"],
        &["OPNsense", "Firewall", "Filter", "snatrules"],
        &["OPNsense", "Firewall", "Filter", "npt"],
        &["OPNsense", "Firewall", "Filter", "onetoone"],
    ];
    for path in paths {
        let mut cursor = &mut document.root;
        let mut found = true;
        for step in path {
            if cursor.child(step).is_none() {
                found = false;
                break;
            }
            cursor = cursor.child_mut(step);
        }
        if !found {
            continue;
        }
        let count = cursor.children_named("rule").count();
        for wanted in 0..count {
            let mut seen = 0;
            let Some(rule) = cursor.child_where_mut("rule", |_| {
                let hit = seen == wanted;
                seen += 1;
                hit
            }) else {
                continue;
            };
            let list: Vec<String> = php::text(rule, "interface").split(',').map(str::to_string).collect();
            if !list.iter().any(|item| item == ifname) {
                continue;
            }
            let rest: Vec<String> = list.into_iter().filter(|item| item != ifname).collect();
            if !rest.is_empty() {
                rule.child_mut("interface").set_text(&rest.join(","));
            }
        }
        cursor.retain_elements(|rule| rule.name != "rule" || php::text(rule, "interface") != ifname);
    }
}

async fn reconfigure(app: &App, request: &Request<'_>) -> Response {
    if request.is_get {
        return php::ok(json!({"status": "failed"}));
    }
    if php::configd_run(app, "interface apply").await.trim() != "OK" {
        return php::ok(json!({"status": "failed"}));
    }
    {
        let _guard = app.inner.gate.lock().expect("lock");
        if let Ok(mut document) = crate::load_config(app) {
            for (key, props) in read_todo() {
                if !php::interfaces(&document).iter().any(|(name, _)| name == &key) {
                    continue;
                }
                match props.get("pending_action").and_then(Value::as_str) {
                    Some("delete") => {
                        clean_rules(&mut document, &key);
                        document.root.child_mut("interfaces").retain_elements(|element| element.name != key);
                    }
                    Some("relink") => {
                        let device = props.get("pending_if").map(php::scalar).unwrap_or_default();
                        document.root.child_mut("interfaces").child_mut(&key).child_mut("if").set_text(&device);
                    }
                    _ => {}
                }
            }
            let _ = crate::store_config(app, &document);
        }
        let _ = std::fs::remove_file(todo_path());
    }
    let _ = php::configd_run(app, "filter reload skip_alias").await;
    php::ok(json!({"status": "ok"}))
}
