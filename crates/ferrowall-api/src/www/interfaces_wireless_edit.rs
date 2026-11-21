//! `www/interfaces_wireless_edit.php`: a wireless clone's edit page. The GET is each clone's
//! values, a new clone's (`bss`, which the page keeps in a hidden field), and the radios
//! (`legacy_interface_listget('wlan')`, configd's `net.wlan.devices`). The POST validates as
//! the page does, then makes the clone as part of the validation, under the lock, as the
//! page does: the interfaces helper answers the device, or nothing when ifconfig couldn't
//! make it, which is the page's message. A clone moved to another radio has its old device
//! destroyed after the new one is made.

use ferrowall_model::interfaces_inc::legacy_config_get_interfaces;
use ferrowall_model::{sprintf, strnatcmp, Error};
use serde_json::{json, Value};

use super::interfaces_wireless::{clones, field, posted_id, put_clones};
use super::legacy::{Page, Saved, Visit, Write};
use super::legacy_util::{do_input_validation, text, wlan_mode, WLAN_MODES};
use crate::backend::configdp;

const RADIOS: &str = "system sysctl values net.wlan.devices";

pub const PAGE: Page = Page {
    name: "interfaces_wireless_edit.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// `legacy_interface_listget('wlan')`: `sysctl -n net.wlan.devices`, split on spaces.
pub(super) fn radios(visit: &Visit) -> Vec<String> {
    let answer: Value = serde_json::from_str(&visit.configd(RADIOS)).unwrap_or(Value::Null);
    let devices = answer
        .get("net.wlan.devices")
        .map(crate::php::string)
        .unwrap_or_default();
    if devices.is_empty() {
        return Vec::new();
    }
    devices.split(' ').map(str::to_string).collect()
}

fn get(visit: &Visit) -> Result<Value, Error> {
    let rows: Vec<Value> = clones(visit.doc)
        .iter()
        .map(|clone| {
            json!({
                "if": field(clone, "if"),
                "cloneif": field(clone, "cloneif"),
                "mode": field(clone, "mode"),
                "descr": field(clone, "descr"),
            })
        })
        .collect();
    Ok(json!({
        "clones": rows,
        "new": {"if": "", "cloneif": "", "mode": "bss", "descr": ""},
        "radios": radios(visit),
        "modes": WLAN_MODES.iter().map(|(mode, label)| json!([mode, label])).collect::<Vec<_>>(),
    }))
}

/// `clone_inuse($cloneif)`: whether an interface is assigned to the clone.
fn clone_inuse(visit: &Visit, cloneif: &str) -> bool {
    legacy_config_get_interfaces(visit.doc, Some(false))
        .values()
        .any(|ifcfg| field(ifcfg, "if") == cloneif)
}

/// `{$parent}_wlan{$n}`, the first `n` from 1 no clone has.
fn next_cloneif(list: &[Value], parent: &str) -> String {
    (1..)
        .map(|n| format!("{parent}_wlan{n}"))
        .find(|name| !list.iter().any(|clone| field(clone, "cloneif") == *name))
        .unwrap_or_default()
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let catalog = visit.catalog;
    let mut list = clones(visit.doc);
    let id = posted_id(post, list.len());
    let mut errors = Vec::new();
    do_input_validation(
        post,
        &[("if", "Parent interface"), ("mode", "Mode")],
        catalog,
        &mut errors,
    );
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    let parent = text(post, "if");
    let mode = text(post, "mode");
    let old = id.map(|id| list[id].clone());
    let kept = old
        .as_ref()
        .filter(|old| field(old, "if") == parent)
        .map(|old| field(old, "cloneif"))
        .filter(|cloneif| !crate::php::empty_text(cloneif));
    let cloneif = kept.unwrap_or_else(|| next_cloneif(&list, &parent));
    if let Some(old) = old
        .as_ref()
        .filter(|old| clone_inuse(visit, &field(old, "cloneif")))
    {
        if parent != field(old, "if") {
            errors.push(
                catalog
                    .gettext("This wireless clone cannot be modified because it is still assigned as an interface.")
                    .to_string(),
            );
        } else if mode != field(old, "mode") {
            errors.push(
                catalog
                    .gettext(
                        "Use the configuration page for the assigned interface to change the mode.",
                    )
                    .to_string(),
            );
        }
    }
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    let made = visit.configd(&configdp(
        "ferrowall interfaces clone",
        &[&cloneif, &parent, &mode],
    ));
    if made.trim().is_empty() {
        return Saved::Invalid(vec![sprintf(
            catalog.gettext(
                "Error creating interface with mode %s. The %s interface may not support creating more clones with the selected mode.",
            ),
            &[wlan_mode(&mode), &parent],
        )]);
    }
    let clone = json!({
        "if": parent,
        "mode": mode,
        "descr": post.get("descr").cloned().unwrap_or(Value::Null),
        "cloneif": cloneif,
    });
    match (id, old) {
        (Some(id), Some(old)) => {
            if parent != field(&old, "if") {
                visit.configd(&configdp(
                    "ferrowall interfaces destroy",
                    &[&field(&old, "cloneif")],
                ));
            }
            list[id] = clone;
        }
        _ => list.push(clone),
    }
    list.sort_by(|a, b| strnatcmp(&field(a, "cloneif"), &field(b, "cloneif")));
    put_clones(visit.doc, list);
    Saved::Page {
        answer: json!({"result": "saved", "savemsg": null}),
        write: Some(Write::Default),
        steps: Vec::new(),
    }
}
