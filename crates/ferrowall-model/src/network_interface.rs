//! `models/OPNsense/Interfaces/NetworkInterface.php`: the interface assignments, a model
//! over the legacy `<interfaces>` section.
//!
//! Its items are built from `<interfaces>` when it loads (the virtual ones left out), keyed
//! by the interface's own key. Saving writes descriptions and locks straight back, and adds
//! new items as the next free `optN`; a removed item or a changed device is only recorded in
//! `/tmp/.interfaces.todo`, for `interface apply` and the Assignments controller's
//! reconfigure to carry out.

use std::io::{Read, Seek, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::fields::interfaces::text;
use crate::fields::Context;
use crate::validation::Message;
use crate::{php, Document, Element, Error, Field};

pub const CLASS: &str = r"OPNsense\Interfaces\NetworkInterface";

/// `$todo_file`.
pub fn todo_file(tmp: &Path) -> PathBuf {
    tmp.join(".interfaces.todo")
}

/// `get_if_todo()`: each interface's pending action, nothing when there is no file.
pub fn pending(tmp: &Path) -> Map<String, Value> {
    std::fs::read_to_string(todo_file(tmp))
        .ok()
        .and_then(|text| match serde_json::from_str(&text) {
            Ok(Value::Object(todos)) => Some(todos),
            _ => None,
        })
        .unwrap_or_default()
}

/// `flush_todo()`.
pub fn flush(tmp: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(todo_file(tmp)) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// `store_if_todo($id, $payload)`: merged into the interface's entry, under an exclusive
/// lock, the file 0600.
fn store(tmp: &Path, id: &str, payload: &Value) -> Result<(), Error> {
    let path = todo_file(tmp);
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    file.lock()?;
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    let mut todos = match serde_json::from_str(&text) {
        Ok(Value::Object(todos)) => todos,
        _ => Map::new(),
    };
    let entry = todos
        .entry(id.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    if let (Some(entry), Some(payload)) = (entry.as_object_mut(), payload.as_object()) {
        for (key, value) in payload {
            entry.insert(key.clone(), value.clone());
        }
    }
    file.set_len(0)?;
    file.rewind()?;
    let encoded = serde_json::to_string(&todos).map_err(|err| Error::Model(err.to_string()))?;
    file.write_all(encoded.as_bytes())?;
    Ok(())
}

/// `iterate_assignments()`: every interface that isn't virtual.
fn assignments(document: &Document) -> Vec<(String, &Element)> {
    document
        .root
        .child("interfaces")
        .into_iter()
        .flat_map(Element::elements)
        .filter(|node| php::empty(&text(node, "virtual")))
        .map(|node| (node.name.clone(), node))
        .collect()
}

/// `__construct()`: an item per assignment (none for one pending delete), its device the
/// pending one when relinked.
pub(crate) fn init(root: &mut Field, ctx: &Context) -> Result<(), Error> {
    let todos = pending(ctx.system.tmp_dir());
    let Some(array) = root.child_mut("interface") else {
        return Ok(());
    };
    for (key, node) in assignments(ctx.document) {
        let todo = todos.get(&key);
        let field = |name: &str| {
            todo.and_then(|todo| todo.get(name))
                .map(php_string)
                .unwrap_or_default()
        };
        if field("pending_action") == "delete" {
            continue;
        }
        let device = todo
            .and_then(|todo| todo.get("pending_if"))
            .map_or_else(|| text(node, "if"), php_string);
        let lock = if php::empty(&text(node, "lock")) {
            "0"
        } else {
            "1"
        };
        array.add(Some(&key))?.set_nodes(&json!({
            "descr": text(node, "descr"),
            "identifier": key,
            "lock": lock,
            "if": device,
        }))?;
    }
    Ok(())
}

fn php_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        Value::Bool(true) => "1".into(),
        Value::Bool(false) => String::new(),
        other => other.to_string(),
    }
}

/// `serializeToConfig()`: descriptions and locks written back, a removed or relinked
/// interface recorded for the apply, and each new item added as the next free `optN`.
pub(crate) fn serialize_to_config(
    root: &Field,
    document: &mut Document,
    ctx: &Context,
) -> Result<(), Error> {
    let items: Vec<(String, String, String, String)> = root
        .child("interface")
        .into_iter()
        .flat_map(Field::items)
        .map(|(key, item)| {
            let value = |tag: &str| item.child(tag).map(Field::display).unwrap_or_default();
            (key.to_string(), value("descr"), value("lock"), value("if"))
        })
        .collect();
    let tmp = ctx.system.tmp_dir();
    let mut existing = Vec::new();
    let keys: Vec<String> = assignments(document)
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    let interfaces = document.find_or_create("interfaces");
    for key in keys {
        match items.iter().find(|(found, ..)| *found == key) {
            None => store(tmp, &key, &json!({ "pending_action": "delete" }))?,
            Some((_, descr, lock, device)) => {
                let node = interfaces
                    .child_mut(&key)
                    .expect("an assignment is an interface");
                set_child(node, "descr", descr);
                set_child(node, "lock", lock);
                // "flush actions that need to be applied, for which we need history"
                if text(node, "if") != *device {
                    store(
                        tmp,
                        &key,
                        &json!({ "pending_action": "relink", "pending_if": device }),
                    )?;
                }
            }
        }
        existing.push(key);
    }
    let mut next = 1;
    while existing.contains(&format!("opt{next}")) {
        next += 1;
    }
    for (key, descr, lock, device) in &items {
        if interfaces.child(key).is_some() {
            continue;
        }
        let node = interfaces.append_element(&format!("opt{next}"));
        node.append_element("if").set_text(device);
        node.append_element("descr").set_text(descr);
        node.append_element("lock").set_text(lock);
        next += 1;
    }
    Ok(())
}

/// `$node->$name = $value`: the first such child set, or one added.
fn set_child(node: &mut Element, name: &str, value: &str) {
    match node.child_mut(name) {
        Some(child) => child.set_text(value),
        None => node.append_element(name).set_text(value),
    }
}

/// `performValidation()`: a bridge device can't be assigned to an interface that is one of
/// that bridge's members.
pub(crate) fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let bridges: Vec<Vec<String>> = ctx
        .document
        .root
        .child("bridges")
        .into_iter()
        .flat_map(|bridges| bridges.children_named("bridged"))
        .map(|bridge| {
            text(bridge, "members")
                .split(',')
                .map(str::to_string)
                .collect()
        })
        .collect();
    let mut messages = Vec::new();
    for (key, item) in root.child("interface").into_iter().flat_map(Field::items) {
        if !full && !item.is_changed() {
            continue;
        }
        let device = item.child("if").map(Field::display).unwrap_or_default();
        let bytes = device.as_bytes();
        let is_bridge =
            device.starts_with("bridge") && bytes.get(6).is_some_and(u8::is_ascii_digit);
        if !is_bridge {
            continue;
        }
        for members in &bridges {
            if members.iter().any(|member| member == key) {
                messages.push(Message {
                    field: format!("{}.if", item.state.reference),
                    message: php::sprintf(
                        ctx.catalog.gettext(
                            "You cannot set device %s to interface %s because it cannot be a \
                             member of itself.",
                        ),
                        &[&device, key],
                    ),
                });
            }
        }
    }
    messages
}
