//! `BaseModel.php`: a model's fields built from its definition and loaded from its section
//! of `config.xml`.

use crate::fields::{Context, Field};
use crate::{php, Element, Error, NodeDefinition};

const CONTAINER: &str = r"OPNsense\Base\FieldTypes\ContainerField";

/// The root of a model's fields (`$internalData`), built and loaded as
/// `BaseModel::parseXml()` does, then `eventPostLoading()`. Returns the root and whether
/// any stored array item had no uuid.
pub fn load_fields(
    items: &[NodeDefinition],
    section: Option<&Element>,
    ctx: &Context,
) -> Result<(Field, bool), Error> {
    let mut root = Field::new(CONTAINER, "", "")?;
    let mut missing_uuids = false;
    parse_xml(items, section, &mut root, &mut missing_uuids, ctx)?;
    root.post_load(ctx)?;
    Ok((root, missing_uuids))
}

/// `BaseModel::getFieldObject()`: the field for one node of the definition.
fn field_object(definition: &NodeDefinition, reference: &str) -> Result<Field, Error> {
    let mut field = Field::new(&definition.class, reference, &definition.name)?;
    field.state.is_volatile = definition.volatile;
    field.configure(&definition.setters())?;
    Ok(field)
}

/// `BaseModel::parseXml()`.
fn parse_xml(
    items: &[NodeDefinition],
    section: Option<&Element>,
    parent: &mut Field,
    missing_uuids: &mut bool,
    ctx: &Context,
) -> Result<(), Error> {
    if let Some(section) = section {
        for (key, value) in &section.attributes {
            parent.set_attribute(key, value);
        }
    }
    for definition in items {
        let tag = definition.name.as_str();
        let reference = if parent.state.reference.is_empty() {
            tag.to_string()
        } else {
            format!("{}.{tag}", parent.state.reference)
        };
        let mut field = field_object(definition, &reference)?;
        let stored = section.and_then(|section| section.child(tag));
        if !field.is_container() {
            if let Some(stored) = stored {
                field.set_value(&stored.text());
            }
        } else if field.is_array() {
            load_array(definition, section, &mut field, missing_uuids, ctx)?;
        } else {
            parse_xml(
                &definition.children(),
                stored,
                &mut field,
                missing_uuids,
                ctx,
            )?;
        }
        parent.add_child(tag, field);
    }
    Ok(())
}

/// The array branch of `parseXml()`: one item per stored element that has children (empty
/// legacy tags are skipped), each keyed by its uuid or a new one; with none stored, one
/// virtual item so the array still has a template.
fn load_array(
    definition: &NodeDefinition,
    section: Option<&Element>,
    array: &mut Field,
    missing_uuids: &mut bool,
    ctx: &Context,
) -> Result<(), Error> {
    let tag = definition.name.as_str();
    let children = definition.children();
    let mut count = 0;
    let stored: Vec<&Element> = section
        .map(|section| section.children_named(tag).collect())
        .unwrap_or_default();
    for item in &stored {
        if item.elements().next().is_none() {
            continue;
        }
        count += 1;
        let stored_uuid = item.attr("uuid").filter(|uuid| !uuid.is_empty());
        let uuid = stored_uuid.map_or_else(php::generate_uuid, String::from);
        let mut container =
            Field::new(CONTAINER, &format!("{}.{uuid}", array.state.reference), tag)?;
        if stored_uuid.is_none() {
            *missing_uuids = true;
            container.set_attribute("uuid", &uuid);
        }
        parse_xml(&children, Some(item), &mut container, missing_uuids, ctx)?;
        array.add_child(&uuid, container);
    }
    if count == 0 {
        let uuid = php::generate_uuid();
        let mut container =
            Field::new(CONTAINER, &format!("{}.{uuid}", array.state.reference), tag)?;
        container.state.is_virtual = true;
        parse_xml(
            &children,
            stored.first().copied(),
            &mut container,
            missing_uuids,
            ctx,
        )?;
        array.add_child(&uuid, container);
    }
    Ok(())
}
