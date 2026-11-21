//! `www/interfaces_wireless.php`: Interfaces: Wireless: Devices. The GET is the clone list
//! (`$config['wireless']['clone']`), each with its mode's label; the POST is the delete,
//! refused while an interface is assigned to the clone, and otherwise the device destroyed
//! (through the interfaces helper, before the save, as the page orders it) and the clone
//! removed.

use ferrowall_model::interfaces_inc::{
    config_section, legacy_config_get_interfaces, set_config_section,
};
use ferrowall_model::{sprintf, Document, Error};
use serde_json::{json, Map, Value};

use super::legacy::{Page, Saved, Visit, Write};
use super::legacy_util::{text, wlan_mode};
use crate::backend::configdp;

pub const PAGE: Page = Page {
    name: "interfaces_wireless.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// `config_read_array('wireless', 'clone')`: the clones, in their order.
pub(super) fn clones(doc: &Document) -> Vec<Value> {
    match config_section(doc, "wireless").get("clone") {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::Object(entries)) => entries.values().cloned().collect(),
        _ => Vec::new(),
    }
}

/// `$config['wireless']['clone'] = $a_clones`, as `write_config()` writes it back (an empty
/// list as one empty `<clone/>`).
pub(super) fn put_clones(doc: &mut Document, list: Vec<Value>) {
    let mut wireless = match config_section(doc, "wireless") {
        Value::Object(entries) => entries,
        _ => Map::new(),
    };
    wireless.insert("clone".into(), Value::Array(list));
    set_config_section(doc, "wireless", &Value::Object(wireless));
}

pub(super) fn field(clone: &Value, key: &str) -> String {
    clone.get(key).map(crate::php::string).unwrap_or_default()
}

/// `isset($a_clones[$id])` for a posted id: the position, as PHP's integer key.
pub(super) fn posted_id(post: &Value, count: usize) -> Option<usize> {
    let id = text(post, "id");
    id.parse::<usize>()
        .ok()
        .filter(|index| index.to_string() == id && *index < count)
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let rows: Vec<Value> = clones(visit.doc)
        .iter()
        .enumerate()
        .map(|(id, clone)| {
            json!({
                "id": id,
                "cloneif": field(clone, "cloneif"),
                "mode": wlan_mode(&field(clone, "mode")),
                "descr": field(clone, "descr"),
            })
        })
        .collect();
    Ok(json!({ "clones": rows }))
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let mut list = clones(visit.doc);
    let Some(id) = posted_id(post, list.len()).filter(|_| text(post, "action") == "del") else {
        return Saved::Page {
            answer: json!({"result": "unchanged"}),
            write: None,
            steps: Vec::new(),
        };
    };
    let cloneif = field(&list[id], "cloneif");
    // "check if still in use"
    for (ifid, ifcfg) in legacy_config_get_interfaces(visit.doc, None) {
        if field(&ifcfg, "if") == cloneif {
            return Saved::Invalid(vec![sprintf(
                visit.catalog.gettext(
                    "This wireless clone cannot be deleted because it is assigned to interface '%s'.",
                ),
                &[&ifid],
            )]);
        }
    }
    visit.configd(&configdp("ferrowall interfaces destroy", &[&cloneif]));
    list.remove(id);
    put_clones(visit.doc, list);
    Saved::Page {
        answer: json!({"result": "saved", "savemsg": null}),
        write: Some(Write::Default),
        steps: Vec::new(),
    }
}
