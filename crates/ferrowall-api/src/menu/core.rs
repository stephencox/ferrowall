//! `models/OPNsense/Core/Menu/Menu.php` (26.7.10): the signed-in user's favourite pages as
//! items of the Favorites section, `fav_<index>`, each carrying the `menu_ref_` class of the
//! page it stands for (the layout's script pairs them up). Nothing without a session user.

use ferrowall_model::{Document, Element};
use md5::Digest;
use serde_json::Value;

use crate::php;

use super::menu_item::MenuItem;

/// The user's `menu_favorites` as `JsonField::deserialize()` reads them: base64 JSON, each
/// entry with its key; nothing when empty or not JSON.
pub(crate) fn favorites(doc: &Document, user: &str) -> Vec<(String, Value)> {
    let Some(node) = users(doc).find(|node| text(node, "name") == user) else {
        return Vec::new();
    };
    let stored = text(node, "menu_favorites");
    if php::empty_text(&stored) {
        return Vec::new();
    }
    match serde_json::from_slice::<Value>(&php::base64_decode(&stored).unwrap_or_default()) {
        Ok(Value::Array(items)) => items
            .into_iter()
            .enumerate()
            .map(|(index, item)| (index.to_string(), item))
            .collect(),
        Ok(Value::Object(items)) => items.into_iter().collect(),
        _ => Vec::new(),
    }
}

fn users(doc: &Document) -> impl Iterator<Item = &Element> {
    doc.root
        .child("system")
        .into_iter()
        .flat_map(Element::elements)
        .filter(|node| node.name == "user")
}

fn text(node: &Element, name: &str) -> String {
    node.child(name).map(Element::text).unwrap_or_default()
}

/// `collect()`.
pub(super) fn collect(root: &mut MenuItem, doc: &Document, user: &str) {
    if php::empty_text(user) {
        return;
    }
    let Some(section) = root.find_mut("Favorites") else {
        return;
    };
    for (index, url) in favorites(doc, user) {
        let url = match url {
            Value::String(url) => url,
            other => php::string(&other),
        };
        let digest = md5::Md5::digest(url.as_bytes());
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        section.append(
            &format!("fav_{index}"),
            &[("linkclass".to_string(), format!("menu_ref_{hex}"))],
        );
    }
}
