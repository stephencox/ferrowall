//! `FieldTypes/ArrayField.php`: repeated items keyed by uuid, built from a template item.

use super::{Context, Field, FieldType};
use crate::{php, Error};

#[derive(Debug, Clone, Copy)]
pub(super) struct ArrayField;

impl FieldType for ArrayField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\ArrayField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    fn is_container(&self) -> bool {
        true
    }

    fn is_array(&self) -> bool {
        true
    }
}

/// Each field's `post_load_column()` over its state in every item, by the first item's
/// fields.
pub(super) fn post_load_columns(array: &mut Field) {
    let Some((_, first)) = array.children.first() else {
        return;
    };
    let kinds: Vec<(String, Box<dyn FieldType>)> = first
        .children
        .iter()
        .map(|(tag, field)| (tag.clone(), field.kind.clone_box()))
        .collect();
    for (tag, kind) in kinds {
        let mut column: Vec<(&mut super::FieldState, bool)> = array
            .children
            .iter_mut()
            .filter_map(|(_, item)| {
                let in_virtual = item.state.is_virtual;
                item.child_mut(&tag)
                    .map(|field| (&mut field.state, in_virtual))
            })
            .collect();
        kind.post_load_column(&mut column);
    }
}

/// `actionPostLoadingEvent()`: the first item becomes the template, and is dropped when it
/// was only there to be one (a virtual item, for an array with nothing stored).
pub(super) fn take_template(array: &mut Field) {
    if array.template.is_some() {
        return;
    }
    let Some((_, first)) = array.children.first() else {
        return;
    };
    array.template = Some(Box::new(first.clone()));
    if first.state.is_virtual {
        array.children.remove(0);
    }
}

/// The rest of `actionPostLoadingEvent()`: each of `getStaticChildren()` an item from the
/// template, virtual and unchanged, with the values given.
pub(super) fn add_static_children(array: &mut Field) -> Result<(), Error> {
    let statics = array.kind.static_children();
    if statics.is_empty() {
        return Ok(());
    }
    let template = array
        .template
        .as_deref()
        .ok_or_else(|| Error::Model(format!("{} has no template item", array.state.reference)))?;
    let mut items = Vec::with_capacity(statics.len());
    for (key, payload) in statics {
        let reference = format!("{}.{key}", array.state.reference);
        let mut item = Field::new(
            r"OPNsense\Base\FieldTypes\ContainerField",
            &reference,
            &array.state.tag,
        )?;
        item.set_attribute("uuid", &key);
        item.state.is_virtual = true;
        item.state.is_static = true;
        for (name, node) in template.items() {
            let mut field = fresh_copy(node);
            field.state.reference = format!("{reference}.{name}");
            if let Some((_, value)) = payload.iter().find(|(field, _)| *field == name) {
                field.set_value(value);
            }
            field.mark_unchanged();
            item.add_child(name, field);
        }
        items.push((key, item));
    }
    for (key, item) in items {
        array.add_child(&key, item);
    }
    Ok(())
}

/// `__clone()`: a copy that is no longer virtual, has no value and no reference yet.
fn fresh_copy(template: &Field) -> Field {
    let mut copy = template.clone();
    reset(&mut copy);
    copy
}

fn reset(field: &mut Field) {
    field.state.is_virtual = false;
    field.state.value.clear();
    field.state.reference.clear();
    for (_, child) in &mut field.children {
        reset(child);
    }
}

impl Field {
    /// `getTemplateNode()`: a clone of the template item, which (as every clone) has no
    /// values.
    pub fn template_copy(&self) -> Option<Field> {
        self.template.as_deref().map(fresh_copy)
    }

    /// `ArrayField::add()`: a new item from the template, each field at its default and
    /// marked changed.
    pub fn add(&mut self, uuid: Option<&str>) -> Result<&mut Field, Error> {
        let template = self.template.as_deref().ok_or_else(|| {
            Error::Model(format!("{} has no template item", self.state.reference))
        })?;
        let uuid = uuid
            .filter(|uuid| !uuid.is_empty())
            .map_or_else(php::generate_uuid, String::from);
        let reference = format!("{}.{uuid}", self.state.reference);
        let mut item = Field::new(
            r"OPNsense\Base\FieldTypes\ContainerField",
            &reference,
            &self.state.tag,
        )?;
        for (key, node) in template.items() {
            let siblings: Vec<String> = self
                .items()
                .map(|(_, other)| other.child(key).map(Field::display).unwrap_or_default())
                .collect();
            let mut field = fresh_copy(node);
            field.state.reference = format!("{reference}.{key}");
            field.apply_default(&siblings);
            field.set_changed();
            if node.is_container() {
                if node.flat_nodes().iter().any(|leaf| leaf.is_array()) {
                    return Err(Error::Model(
                        "Unsupported copy, Array doesn't support nesting.".into(),
                    ));
                }
                for (subkey, subnode) in node.items() {
                    let mut subfield = fresh_copy(subnode);
                    subfield.state.reference = format!("{}.{subkey}", field.state.reference);
                    subfield.apply_default(&[]);
                    subfield.set_changed();
                    field.add_child(subkey, subfield);
                }
            }
            item.add_child(key, field);
        }
        item.set_attribute("uuid", &uuid);
        self.add_child(&uuid, item);
        Ok(self.child_mut(&uuid).expect("the item was just added"))
    }

    /// `ArrayField::del()`.
    pub fn del(&mut self, uuid: &str) -> bool {
        let before = self.children.len();
        // A static item is not one of the stored ones `del()` looks in.
        self.children
            .retain(|(key, item)| key != uuid || item.state.is_static);
        self.children.len() != before
    }

    /// `ArrayField::sortedBy()`: the items ordered by the descriptions of `fields`, numbers
    /// right-aligned and text left-aligned in 30 columns, compared with `strnatcasecmp()`.
    /// PHP's sort is stable, so items that compare equal keep their order.
    pub fn sorted_by(&self, fields: &[&str], descending: bool, ctx: &Context) -> Vec<&Field> {
        // Without fields PHP returns the items as they are, unsorted.
        if fields.is_empty() {
            return self.items().map(|(_, item)| item).collect();
        }
        let mut keyed: Vec<(String, &Field)> = self
            .items()
            .map(|(uuid, item)| {
                let mut sort_key = String::new();
                for name in fields {
                    if let Some(field) = item.child(name) {
                        let payload = field.description(ctx);
                        // sprintf("%30s") pads to 30 bytes, not characters.
                        let padding = " ".repeat(30usize.saturating_sub(payload.len()));
                        if php::is_numeric(&payload) {
                            sort_key.push_str(&padding);
                            sort_key.push_str(&payload);
                        } else {
                            sort_key.push_str(&payload);
                            sort_key.push_str(&padding);
                        }
                        sort_key.push(',');
                    }
                }
                sort_key.push_str(uuid);
                (sort_key, item)
            })
            .collect();
        keyed.sort_by(|(a, _), (b, _)| {
            let order = php::strnatcasecmp(a, b);
            if descending {
                order.reverse()
            } else {
                order
            }
        });
        keyed.into_iter().map(|(_, item)| item).collect()
    }
}
