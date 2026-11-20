//! Model definitions: the `<model>` XML next to each model class
//! (`models/OPNsense/Cron/Cron.xml` for `OPNsense\Cron\Cron`), read as
//! `BaseModel::getModelXML()` and `parseXml()` read it. These are read from the installed
//! OPNsense at runtime, so a core update reaches ferrowall without a rebuild.

use std::fs;
use std::path::{Path, PathBuf};

use crate::{Document, Element, Error};

#[derive(Debug, Clone)]
pub struct ModelDefinition {
    /// The PHP class, for example `OPNsense\Cron\Cron`.
    pub class: String,
    pub mount: Mount,
    pub version: Option<String>,
    pub description: Option<String>,
    pub migration_prefix: Option<String>,
    pub items: Vec<NodeDefinition>,
}

/// Where a model lives in `config.xml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mount {
    /// `/a/b`, under the root.
    Rooted(String),
    /// `//a/b`, found anywhere in the document.
    Descendant(String),
    /// `/a/b+`: the model maps a repeated legacy element (`isLegacyMapper()`).
    LegacyMapper(String),
    /// `:memory:`: the model is never stored (`isVolatile()`).
    Volatile,
}

/// One node of a model's `<items>`. Whether its child elements are setters or child nodes
/// depends on the field class (`BaseField::isContainer()`), so both readings are offered
/// and the model picks one when it builds the field.
#[derive(Debug, Clone)]
pub struct NodeDefinition {
    pub name: String,
    /// The fully qualified field class.
    pub class: String,
    pub volatile: bool,
    model_class: String,
    element: Element,
}

/// A setter's argument, as `BaseModel::parseOptionData()` builds it: the text of an element
/// without children, or its children by name (or by `value` attribute), in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OptionData {
    Text(String),
    Map(Vec<(String, OptionData)>),
}

impl ModelDefinition {
    /// Reads the definition of `class` (`OPNsense\Cron\Cron`) from `models_dir`, normally
    /// `/usr/local/opnsense/mvc/app/models`.
    pub fn load(models_dir: &Path, class: &str) -> Result<ModelDefinition, Error> {
        let path = class_path(models_dir, class);
        let text = fs::read_to_string(&path)
            .map_err(|_| Error::Model(format!("model xml {} missing", path.display())))?;
        ModelDefinition::parse(class, &text, &path.display().to_string())
    }

    /// A definition from its XML text; `file` names it in errors.
    pub fn parse(class: &str, text: &str, file: &str) -> Result<ModelDefinition, Error> {
        let fail = |problem: &str| Error::Model(format!("model xml {file} {problem}"));
        let document = Document::parse(text).map_err(|_| fail("not valid"))?;
        let model = document.root;
        if model.name != "model" {
            return Err(fail("seems to be of wrong type"));
        }
        let mount = model
            .child("mount")
            .map(Element::text)
            .filter(|mount| !mount.is_empty())
            .ok_or_else(|| fail("missing mount definition"))?;
        let text_of = |name: &str| {
            model
                .child(name)
                .map(Element::text)
                .filter(|text| !text.is_empty())
        };
        let items = model
            .child("items")
            .map(|items| node_definitions(items, class))
            .unwrap_or_default();
        Ok(ModelDefinition {
            class: class.to_string(),
            mount: Mount::parse(&mount),
            version: text_of("version"),
            description: text_of("description")
                .map(|text| text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")),
            migration_prefix: text_of("migration_prefix"),
            items,
        })
    }

    /// The same definition with a stand-in for each field class `known` doesn't know: an
    /// `ArrayField` where its children are fields (they have a `type`), a `TextField`
    /// otherwise. For writing a model's defaults, which need only each field's default and
    /// whether it holds items.
    pub(crate) fn with_stand_ins(&self, known: &dyn Fn(&str) -> bool) -> ModelDefinition {
        let items = self
            .items
            .iter()
            .map(|item| {
                let mut element = item.element.clone();
                stand_in(&mut element, &self.class, known);
                NodeDefinition {
                    class: field_class(element.attr("type").unwrap_or_default(), &self.class),
                    element,
                    ..item.clone()
                }
            })
            .collect();
        ModelDefinition {
            items,
            ..self.clone()
        }
    }

    /// The class of every model with a mount under `models_dir`, sorted.
    pub fn all(models_dir: &Path) -> Vec<String> {
        let mut files = Vec::new();
        collect_xml(models_dir, &mut files);
        let mut classes: Vec<String> = files
            .into_iter()
            .filter(|path| has_mount(path))
            .filter_map(|path| {
                let relative = path.strip_prefix(models_dir).ok()?.with_extension("");
                let parts: Vec<&str> = relative.iter().filter_map(|part| part.to_str()).collect();
                Some(parts.join("\\"))
            })
            .collect();
        classes.sort();
        classes
    }
}

impl Mount {
    fn parse(mount: &str) -> Mount {
        if mount == ":memory:" {
            Mount::Volatile
        } else if mount.starts_with("//") {
            Mount::Descendant(mount.to_string())
        } else if mount.ends_with('+') {
            Mount::LegacyMapper(mount.to_string())
        } else {
            Mount::Rooted(mount.to_string())
        }
    }
}

impl NodeDefinition {
    /// The child elements as setters (`<Required>Y</Required>` calls `setRequired('Y')`).
    pub fn setters(&self) -> Vec<(String, OptionData)> {
        self.element
            .elements()
            .map(|setter| (setter.name.clone(), option_data(setter)))
            .collect()
    }

    /// The child elements as the nodes of a container.
    pub fn children(&self) -> Vec<NodeDefinition> {
        node_definitions(&self.element, &self.model_class)
    }
}

fn node_definitions(parent: &Element, model_class: &str) -> Vec<NodeDefinition> {
    parent
        .elements()
        .map(|element| NodeDefinition {
            name: element.name.clone(),
            class: field_class(element.attr("type").unwrap_or_default(), model_class),
            volatile: element.attr("volatile") == Some("true"),
            model_class: model_class.to_string(),
            element: element.clone(),
        })
        .collect()
}

/// `BaseModel::getFieldObject()`: no type is a plain container, a bare name is a base
/// field type, `.\Name` is a field type of the model's own module, and anything else with
/// a backslash is already a class name.
fn stand_in(element: &mut Element, model_class: &str, known: &dyn Fn(&str) -> bool) {
    let class = field_class(element.attr("type").unwrap_or_default(), model_class);
    let holds_fields = element.elements().any(|child| child.attr("type").is_some());
    if !known(&class) {
        element.set_attr(
            "type",
            if holds_fields {
                "ArrayField"
            } else {
                "TextField"
            },
        );
    }
    if holds_fields || class.ends_with(r"\ContainerField") || class.ends_with(r"\ArrayField") {
        for child in element.elements_mut() {
            stand_in(child, model_class, known);
        }
    }
}

fn field_class(type_name: &str, model_class: &str) -> String {
    if type_name.is_empty() {
        return r"OPNsense\Base\FieldTypes\ContainerField".to_string();
    }
    if let Some(own) = type_name.strip_prefix(".\\") {
        let namespace = model_class
            .rsplit_once('\\')
            .map_or("", |(namespace, _)| namespace);
        return format!(r"{namespace}\FieldTypes\{own}");
    }
    if type_name.contains('\\') {
        return type_name.trim_start_matches('\\').to_string();
    }
    format!(r"OPNsense\Base\FieldTypes\{type_name}")
}

fn option_data(element: &Element) -> OptionData {
    if element.elements().next().is_none() {
        return OptionData::Text(element.text());
    }
    OptionData::Map(
        element
            .elements()
            .map(|child| {
                let key = child.attr("value").unwrap_or(&child.name).to_string();
                (key, option_data(child))
            })
            .collect(),
    )
}

fn class_path(models_dir: &Path, class: &str) -> PathBuf {
    let mut path = models_dir.to_path_buf();
    path.extend(class.split('\\'));
    path.set_extension("xml");
    path
}

fn collect_xml(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for path in entries.filter_map(|entry| entry.ok().map(|entry| entry.path())) {
        if path.is_dir() {
            collect_xml(&path, out);
        } else if path.extension().is_some_and(|extension| extension == "xml") {
            out.push(path);
        }
    }
}

fn has_mount(path: &Path) -> bool {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| Document::parse(&text).ok())
        .is_some_and(|document| {
            document.root.name == "model" && document.root.child("mount").is_some()
        })
}
