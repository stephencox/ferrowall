//! `models/OPNsense/Auth/ApiKey.php`: every user's API keys as one in-memory model, for the
//! API key grid. Each item is a key, its id the key in base64, with its user, its creation
//! time and its description; only the description is edited. Saving writes the changed
//! descriptions back into the users' keys and drops the keys whose items are gone.

use serde_json::json;

use crate::fields::auth::{api_keys, stored_api_keys};
use crate::fields::Context;
use crate::{php, Document, Element, Error, Field};

pub const CLASS: &str = r"OPNsense\Auth\ApiKey";

fn users(document: &Document) -> impl Iterator<Item = &Element> {
    document
        .root
        .child("system")
        .into_iter()
        .flat_map(Element::elements)
        .filter(|node| node.name == "user")
}

fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// `__construct()`: an item for each key of each user, in the users' order.
pub(crate) fn init(root: &mut Field, ctx: &Context) -> Result<(), Error> {
    let Some(array) = root.child_mut("apikey") else {
        return Ok(());
    };
    for user in users(ctx.document) {
        let stored = user
            .child("apikeys")
            .map(stored_api_keys)
            .unwrap_or_default();
        for (key, id) in api_keys::all(&stored) {
            let item = array.add(Some(&id))?;
            item.set_nodes(&json!({
                "username": text(user, "name"),
                "key": key.key,
                "created": key.created,
                "descr": key.descr,
            }))?;
            if let Some(descr) = item.child_mut("descr") {
                descr.mark_unchanged();
            }
        }
    }
    Ok(())
}

/// `serializeToConfig()`: each changed description set on its key (found by the item's id,
/// the key in base64), and every key without an item deleted, in the users' `<apikeys>`.
pub(crate) fn serialize_to_config(root: &Field, document: &mut Document) -> Result<(), Error> {
    let mut ids = Vec::new();
    let mut described = Vec::new();
    for (id, item) in root.child("apikey").into_iter().flat_map(Field::items) {
        ids.push(id.to_string());
        if let Some(descr) = item.child("descr").filter(|descr| descr.is_changed()) {
            let key = String::from_utf8_lossy(&php::base64_decode(id)).into_owned();
            described.push((key, descr.value().to_string()));
        }
    }
    let Some(system) = document.root.child_mut("system") else {
        return Ok(());
    };
    for user in system.elements_mut().filter(|node| node.name == "user") {
        let Some(apikeys) = user.child_mut("apikeys") else {
            continue;
        };
        let mut value = stored_api_keys(apikeys);
        let before = value.clone();
        for (key, descr) in &described {
            value = api_keys::set_description(&value, key, descr).0;
        }
        for (key, id) in api_keys::all(&value) {
            if !ids.contains(&id) {
                value = api_keys::del(&value, &key.key).0;
            }
        }
        if value != before {
            apikeys.children.clear();
            apikeys.set_text(&value);
        }
    }
    Ok(())
}
