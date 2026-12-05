//! `models/OPNsense/CaptivePortal/CaptivePortal.php`'s own methods: a template by its name
//! (added with a `uniqid()` file id when there is none), whether any zone is enabled, and a
//! zone by its zone id. The model has no `performValidation()` of its own.

use crate::{Error, Field, Model};

pub const CLASS: &str = r"OPNsense\CaptivePortal\CaptivePortal";

/// PHP's `uniqid()`: the seconds and microseconds of now, as 8 and 5 hex digits.
pub fn uniqid() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format!("{:08x}{:05x}", now.as_secs(), now.subsec_micros())
}

fn text(item: &Field, tag: &str) -> String {
    item.child(tag)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

/// `getTemplateByName($name)`: the reference of the template named so (`===`), or of a new
/// one with that name and a `uniqid()` file id.
pub fn template_by_name(model: &mut Model, name: &str) -> Result<String, Error> {
    let templates = model
        .get_node_by_reference_mut("templates.template")
        .ok_or_else(|| Error::Model("no templates.template".into()))?;
    if let Some((uuid, _)) = templates
        .items()
        .find(|(_, template)| text(template, "name") == name)
    {
        return Ok(format!("templates.template.{uuid}"));
    }
    let item = templates.add(None)?;
    for (tag, value) in [("name", name.to_string()), ("fileid", uniqid())] {
        if let Some(field) = item.child_mut(tag) {
            field.set_value(&value);
        }
    }
    let uuid = item.attribute("uuid").unwrap_or_default().to_string();
    Ok(format!("templates.template.{uuid}"))
}

/// `isEnabled()`: any zone's `enabled` is "1".
pub fn is_enabled(model: &Model) -> bool {
    model
        .get_node_by_reference("zones.zone")
        .is_some_and(|zones| zones.items().any(|(_, zone)| text(zone, "enabled") == "1"))
}
