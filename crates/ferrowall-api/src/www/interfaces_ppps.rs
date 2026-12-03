//! `www/interfaces_ppps.php`: Interfaces: Point-to-Point: Devices. The GET is the link list
//! (`$config['ppps']['ppp']`), each link's ports with an interface's description in place of
//! its name (not for a modem link); the POST is the delete, refused while an interface uses
//! the link (`ppp_inuse()`, which 26.7.0 never found true: upstream-php-bugs.md #9, fixed in
//! 26.7.10).

use ferrowall_model::interfaces_inc::{
    config_section, convert_friendly_interface_to_friendly_descr, get_real_interface,
    legacy_config_get_interfaces, set_config_section,
};
use ferrowall_model::{Document, Error};
use serde_json::{json, Map, Value};

use super::interfaces_common::{field, posted_id};
use super::legacy::{Page, Saved, Visit, Write};
use super::legacy_util::text;

pub const PAGE: Page = Page {
    name: "interfaces_ppps.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// `config_read_array('ppps', 'ppp')`: the links, in their order.
pub(super) fn ppps(doc: &Document) -> Vec<Value> {
    match config_section(doc, "ppps").get("ppp") {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::Object(entries)) => entries.values().cloned().collect(),
        _ => Vec::new(),
    }
}

/// `$config['ppps']['ppp'] = $a_ppps`, as `write_config()` writes it back.
pub(super) fn put_ppps(doc: &mut Document, list: Vec<Value>) {
    let mut section = match config_section(doc, "ppps") {
        Value::Object(entries) => entries,
        _ => Map::new(),
    };
    section.insert("ppp".into(), Value::Array(list));
    set_config_section(doc, "ppps", &Value::Object(section));
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let doc = &*visit.doc;
    let rows: Vec<Value> = ppps(doc)
        .iter()
        .enumerate()
        .map(|(id, ppp)| {
            let modem = field(ppp, "type") == "ppp";
            let ports: Vec<String> = field(ppp, "ports")
                .split(',')
                .map(|port| {
                    if port != get_real_interface(doc, port, "all") && !modem {
                        convert_friendly_interface_to_friendly_descr(doc, port).unwrap_or_default()
                    } else {
                        port.to_string()
                    }
                })
                .collect();
            json!({
                "id": id,
                "if": field(ppp, "if"),
                "ports": ports.join(","),
                "descr": field(ppp, "descr"),
            })
        })
        .collect();
    Ok(json!({ "ppps": rows }))
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let mut list = ppps(visit.doc);
    match posted_id(post, list.len()).filter(|_| text(post, "action") == "del") {
        Some(id) => {
            let device = field(&list[id], "if");
            let used = legacy_config_get_interfaces(visit.doc, Some(false))
                .values()
                .any(|intf| field(intf, "if") == device);
            if used {
                return Saved::Invalid(vec![visit
                    .catalog
                    .gettext("This point-to-point link cannot be deleted because it is still being used as an interface.")
                    .to_string()]);
            }
            list.remove(id);
            put_ppps(visit.doc, list);
            Saved::Page {
                answer: json!({"result": "saved", "savemsg": null}),
                write: Some(Write::Default),
                steps: Vec::new(),
            }
        }
        None => Saved::Page {
            answer: json!({"result": "unchanged"}),
            write: None,
            steps: Vec::new(),
        },
    }
}
