//! `FieldTypes/BaseField.php`: the state every field holds, and the tree operations every
//! field shares (`getNodes()`, `setNodes()`, `getFlatNodes()`, `addToXMLNode()`).

use serde_json::{Map, Value};

use super::{field_type, setter_text, Context, FieldType, Scope};
use crate::constraints::Constraint;
use crate::gettext::Catalog;
use crate::validation::{self, Check, Message, Validator};
use crate::{php, Element, Error, OptionData};

/// A field's own state, the part its class's overrides read and change.
#[derive(Debug, Clone)]
pub struct FieldState {
    /// The model reference, `rules.rule.<uuid>.name`.
    pub reference: String,
    /// The XML tag name.
    pub tag: String,
    pub value: String,
    pub(crate) initial: Initial,
    pub default: String,
    pub required: bool,
    pub(crate) change_case: Option<Case>,
    pub(crate) message: Option<String>,
    pub(crate) constraints: Option<OptionData>,
    pub attributes: Vec<(String, String)>,
    pub is_virtual: bool,
    /// One of an array's static items (`getStaticChildren()`): virtual, so never stored,
    /// yet listed with the stored ones.
    pub is_static: bool,
    pub is_volatile: bool,
    /// Set by `eventPostLoading()`, once the stored values are in.
    pub loaded: bool,
    /// Values this field's load or set gives its siblings, by tag (GatewayGroupItemField's
    /// tiers, LinkAddressField's `if` and `ipaddr`), set on its parent's other fields as
    /// PHP's `setValue()` does.
    pub(crate) assigns: Vec<(String, String)>,
    /// Values this field's load gives every field of its own class in its container,
    /// itself included (JsonAuditField's legacy audit data).
    pub(crate) class_assigns: Vec<String>,
}

/// `$internalInitialValue`: `false` until the first value arrives, then that value, or
/// `true` after `setChanged()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Initial {
    Unset,
    Value(String),
    Changed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    Upper,
    Lower,
}

#[derive(Debug)]
pub struct Field {
    pub state: FieldState,
    pub(crate) kind: Box<dyn FieldType>,
    /// Child fields by key: the tag name, or the uuid of an array item.
    pub(crate) children: Vec<(String, Field)>,
    /// An array's template item, taken from its first item when loading ends.
    pub(crate) template: Option<Box<Field>>,
}

impl Clone for Field {
    fn clone(&self) -> Field {
        Field {
            state: self.state.clone(),
            kind: self.kind.clone_box(),
            children: self.children.clone(),
            template: self.template.clone(),
        }
    }
}

impl FieldState {
    /// `BaseField::setValue()`: the case is changed if asked, and the first value set while
    /// loading becomes the initial value that changes are measured against.
    pub fn store(&mut self, value: &str) {
        let value = self.apply_change_case(value);
        self.store_as_is(&value);
    }

    /// `applyChangeCase()`.
    pub fn apply_change_case(&self, value: &str) -> String {
        match (self.change_case, value.is_empty()) {
            (Some(Case::Upper), false) => value.to_ascii_uppercase(),
            (Some(Case::Lower), false) => value.to_ascii_lowercase(),
            _ => value.to_string(),
        }
    }

    fn store_as_is(&mut self, value: &str) {
        let value = value.to_string();
        if !self.loaded && self.initial == Initial::Unset {
            self.initial = Initial::Value(value.clone());
        }
        self.value = value;
    }

    /// `getValidationMessage()`: the model's message or the class's `default`, both already
    /// translated (the model's when its setter ran), with a single `%s` filled by
    /// `sprintf($msg, null)`, which is an empty string.
    pub fn validation_message(&self, default: &str) -> String {
        let message = self.message.as_deref().unwrap_or(default);
        if !message.is_empty() && message.matches("%s").count() == 1 {
            message.replacen("%s", "", 1)
        } else {
            message.to_string()
        }
    }
}

impl Field {
    /// A field of PHP class `class`, as `getFieldObject()` creates it, before setters.
    pub fn new(class: &str, reference: &str, tag: &str) -> Result<Field, Error> {
        let kind =
            field_type(class).ok_or_else(|| Error::Model(format!("class {class} missing")))?;
        let initial = kind.initial_value().to_string();
        Ok(Field {
            state: FieldState {
                reference: reference.to_string(),
                tag: tag.to_string(),
                value: initial.clone(),
                initial: Initial::Unset,
                default: initial,
                required: kind.initial_required(),
                change_case: kind.initial_change_case(),
                message: None,
                constraints: None,
                attributes: Vec::new(),
                is_virtual: false,
                is_static: false,
                is_volatile: false,
                loaded: false,
                assigns: Vec::new(),
                class_assigns: Vec::new(),
            },
            kind,
            children: Vec::new(),
            template: None,
        })
    }

    /// Applies the model's setters in order. Containers take none. The texts the setters
    /// pass to `gettext()` are translated first.
    pub fn configure(
        &mut self,
        setters: &[(String, OptionData)],
        catalog: &Catalog,
    ) -> Result<(), Error> {
        if self.is_container() {
            return Ok(());
        }
        for (setter, data) in setters {
            // PHP method names ignore case, so <required> calls setRequired() too.
            let setter = setter.to_ascii_lowercase();
            let data = &translated(&setter, data, catalog);
            if self.kind.configure(&setter, data)? {
                continue;
            }
            let state = &mut self.state;
            match setter.as_str() {
                "default" => {
                    state.value = setter_text(data).to_string();
                    state.default = state.value.clone();
                }
                "required" => state.required = super::setter_flag(data),
                "validationmessage" => state.message = Some(setter_text(data).to_string()),
                "changecase" => match setter_text(data).trim().to_ascii_uppercase().as_str() {
                    "UPPER" => state.change_case = Some(Case::Upper),
                    "LOWER" => state.change_case = Some(Case::Lower),
                    _ => {}
                },
                "constraints" => state.constraints = Some(data.clone()),
                _ => {}
            }
        }
        Ok(())
    }

    pub fn class(&self) -> &'static str {
        self.kind.class()
    }

    pub fn is_container(&self) -> bool {
        self.kind.is_container()
    }

    pub fn is_array(&self) -> bool {
        self.kind.is_array()
    }

    pub fn value(&self) -> &str {
        &self.state.value
    }

    pub fn set_value(&mut self, value: &str) {
        self.kind.set_value(&mut self.state, value);
    }

    /// `setValue()` from the stored XML: every element of this field's tag in `container`,
    /// the stored element of the item or section it belongs to.
    pub fn load_xml(&mut self, stored: &[&crate::Element], container: &crate::Element) {
        self.kind.load_in(&mut self.state, stored, container);
    }

    /// A value a sibling's load or set gives this field.
    pub fn assign(&mut self, value: &str) {
        self.kind.assign(&mut self.state, value);
    }

    /// `__toString()`.
    pub fn display(&self) -> String {
        self.kind.display(&self.state)
    }

    pub fn description(&self, ctx: &Context) -> String {
        self.kind.description(&self.state, ctx)
    }

    pub fn attribute(&self, key: &str) -> Option<&str> {
        self.state
            .attributes
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    pub fn set_attribute(&mut self, key: &str, value: &str) {
        match self
            .state
            .attributes
            .iter_mut()
            .find(|(name, _)| name == key)
        {
            Some(entry) => entry.1 = value.to_string(),
            None => self
                .state
                .attributes
                .push((key.to_string(), value.to_string())),
        }
    }

    /// `isFieldChanged()`. An array has changed when an item has; any other container when
    /// a child that isn't volatile has (`ArrayField` and `ContainerField` override it so).
    pub fn is_changed(&self) -> bool {
        if self.is_array() {
            return self.items().any(|(_, child)| child.is_changed());
        }
        if self.is_container() {
            return self
                .items()
                .any(|(_, child)| child.is_changed() && !child.state.is_volatile);
        }
        self.state.initial != Initial::Value(self.state.value.clone())
    }

    /// `getInitialValue()`: the value loaded (or first set), the current one for a field
    /// just added, empty when none was set.
    pub fn initial_value(&self) -> String {
        match &self.state.initial {
            Initial::Value(value) => value.clone(),
            Initial::Changed => self.state.value.clone(),
            Initial::Unset => String::new(),
        }
    }

    /// `setAuditMetadata($node)` for this item: each direct child that is a JsonAuditField
    /// and not volatile records the change (`update()`).
    pub fn set_audit_metadata(&mut self, username: &str, description: &str, time: f64) {
        for (_, child) in &mut self.children {
            if child.class() == r"OPNsense\Base\FieldTypes\JsonAuditField"
                && !child.state.is_volatile
            {
                super::json_audit_field::update(&mut child.state, username, description, time);
            }
        }
    }

    /// What the field's class remembered when loading ended (AliasReflector's
    /// `$postLoadValue`).
    pub fn post_load_value(&self) -> Option<&[String]> {
        self.kind.post_load_value()
    }

    /// `getMinimumvalue()` and `getMaximumvalue()` of a numeric field.
    pub fn bounds(&self) -> Option<(String, String)> {
        self.kind.bounds()
    }

    /// `getNodeData()` of a leaf field: its options with their selection, or its value.
    pub fn node_data(&self, ctx: &Context) -> Value {
        self.kind.node_data(&self.state, ctx)
    }

    /// `getTemplateNode()`: the array's template item, the one a new item copies.
    pub fn template_item(&self) -> Option<&Field> {
        self.template.as_deref()
    }

    /// `setChanged()`.
    pub fn set_changed(&mut self) {
        self.state.initial = Initial::Changed;
    }

    /// `markUnchanged()`.
    pub fn mark_unchanged(&mut self) {
        self.state.initial = Initial::Value(self.state.value.clone());
    }

    /// `applyDefault()`.
    pub fn apply_default(&mut self, siblings: &[String]) {
        self.kind.apply_default(&mut self.state, siblings);
    }

    /// The configd actions this field and every field below it ask while loading, each once,
    /// in the order loading asks them.
    pub(crate) fn populate_actions(&self) -> Vec<&str> {
        fn walk<'a>(field: &'a Field, out: &mut Vec<&'a str>) {
            for (_, child) in &field.children {
                walk(child, out);
            }
            for action in field.kind.populate_actions() {
                if !out.contains(&action) {
                    out.push(action);
                }
            }
        }
        let mut actions = Vec::new();
        walk(self, &mut actions);
        actions
    }

    /// `eventPostLoading()`: children first, then this field, then loading is over.
    /// `model` is the class of the model being loaded.
    pub fn post_load(&mut self, ctx: &Context, model: &str) -> Result<(), Error> {
        self.post_load_in(
            ctx,
            Scope {
                model,
                siblings: &[],
            },
        )
    }

    fn post_load_in(&mut self, ctx: &Context, scope: Scope) -> Result<(), Error> {
        let values: Vec<(String, String)> = self
            .children
            .iter()
            .map(|(key, child)| (key.clone(), child.display()))
            .collect();
        let children_scope = Scope {
            model: scope.model,
            siblings: &values,
        };
        for (_, child) in &mut self.children {
            child.post_load_in(ctx, children_scope)?;
        }
        if self.is_array() {
            super::array_field::post_load_columns(self);
        }
        self.kind.post_load(&mut self.state, ctx, scope)?;
        if self.is_array() {
            self.kind.post_load_items(&mut self.children, ctx)?;
            super::array_field::take_template(self);
            super::array_field::add_static_children(self)?;
            self.kind.after_static_children(&mut self.children);
        }
        self.state.loaded = true;
        Ok(())
    }

    /// Gives every field that lists its own model's items that model's content; `true` when
    /// any field took it.
    pub fn relate_to_own_model(&mut self, content: &Value) -> bool {
        let mut related = self.kind.relate_to_own_model(content);
        if self.is_array() {
            related |= self
                .kind
                .relate_items_to_own_model(&mut self.children, content);
        }
        for (_, child) in &mut self.children {
            related |= child.relate_to_own_model(content);
        }
        if let Some(template) = &mut self.template {
            related |= template.relate_to_own_model(content);
        }
        related
    }

    /// `getValidators()`: `A value is required.` for an empty required field, then the
    /// class's own validators.
    pub fn validators(&self, ctx: &Context) -> Vec<Validator> {
        let mut validators = Vec::new();
        if self.state.required && self.state.value.is_empty() {
            validators.push(Validator::PresenceOf {
                message: ctx.catalog.gettext("A value is required.").into(),
            });
        }
        validators.extend(self.kind.validators(&self.state, ctx));
        validators
    }

    /// `iterateItems()`: the children, without the virtual ones; an array's static items
    /// come last, as `ArrayField::iterateItems()` adds them.
    pub fn items(&self) -> impl Iterator<Item = (&str, &Field)> {
        self.children
            .iter()
            .filter(|(_, child)| !child.state.is_virtual || child.state.is_static)
            .map(|(key, child)| (key.as_str(), child))
    }

    /// `iterateItems()` for changing them: the same children as `items()`, in its order.
    pub fn items_mut(&mut self) -> impl Iterator<Item = &mut Field> {
        self.children
            .iter_mut()
            .filter(|(_, child)| !child.state.is_virtual || child.state.is_static)
            .map(|(_, child)| child)
    }

    /// `iterateRecursiveItems()` below this node: each leaf (a field without children) with
    /// its dotted name relative to here (`source.network`), every child walked.
    pub fn recursive_leaves(&self) -> Vec<(String, &Field)> {
        fn walk<'a>(node: &'a Field, prefix: &str, out: &mut Vec<(String, &'a Field)>) {
            for (tag, child) in &node.children {
                let name = if prefix.is_empty() {
                    tag.clone()
                } else {
                    format!("{prefix}.{tag}")
                };
                if child.children.is_empty() {
                    out.push((name, child));
                } else {
                    walk(child, &name, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(self, "", &mut out);
        out
    }

    pub fn child(&self, key: &str) -> Option<&Field> {
        self.children
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, child)| child)
    }

    pub fn child_mut(&mut self, key: &str) -> Option<&mut Field> {
        self.children
            .iter_mut()
            .find(|(name, _)| name == key)
            .map(|(_, child)| child)
    }

    /// `addChildNode()`: a child with the same key is replaced where it is.
    pub fn add_child(&mut self, key: &str, child: Field) {
        match self.children.iter_mut().find(|(name, _)| name == key) {
            Some(entry) => entry.1 = child,
            None => self.children.push((key.to_string(), child)),
        }
    }

    /// The field at a dotted path below this one (`getNodeByReference()`).
    pub fn find(&self, path: &str) -> Option<&Field> {
        path.split('.')
            .try_fold(self, |field, key| field.child(key))
    }

    pub fn find_mut(&mut self, path: &str) -> Option<&mut Field> {
        path.split('.')
            .try_fold(self, |field, key| field.child_mut(key))
    }

    /// No children, or only an array's static items: PHP keeps those apart from
    /// `internalChildnodes`.
    fn has_only_static_children(&self) -> bool {
        self.children.iter().all(|(_, child)| child.state.is_static)
    }

    /// `getFlatNodes()`: the leaves, and containers without any children, in order. An
    /// array with only static items is a leaf itself; they are flat nodes only beside a
    /// stored item.
    pub fn flat_nodes(&self) -> Vec<&Field> {
        if self.has_only_static_children() {
            return vec![self];
        }
        self.items()
            .flat_map(|(_, child)| child.flat_nodes())
            .collect()
    }

    /// `getNodes()`: every value as the API shows it, with a `%<key>` entry holding the
    /// description where it differs from a plain value.
    pub fn get_nodes(&self, ctx: &Context) -> Value {
        let mut entries = Vec::new();
        for (key, child) in self.items() {
            if child.is_container() {
                entries.push((key.to_string(), child.get_nodes(ctx)));
                continue;
            }
            let data = child.kind.node_data(&child.state, ctx);
            let description = child.description(ctx);
            let differs = matches!(&data, Value::String(text) if *text != description);
            entries.push((key.to_string(), data));
            if differs {
                entries.push((format!("%{key}"), Value::String(description)));
            }
        }
        php_array(entries)
    }

    /// `getNodeContent()`: the stored values, with `%<key>` where the description differs
    /// under PHP's `!=`.
    pub fn get_node_content(&self, ctx: &Context) -> Value {
        let mut entries = Vec::new();
        for (key, child) in self.items() {
            if child.is_container() {
                entries.push((key.to_string(), child.get_node_content(ctx)));
                continue;
            }
            let value = child.value().to_string();
            let description = child.description(ctx);
            let differs = !php::loose_eq(description.as_bytes(), value.as_bytes());
            entries.push((key.to_string(), Value::String(value)));
            if differs {
                entries.push((format!("%{key}"), Value::String(description)));
            }
        }
        php_array(entries)
    }

    /// `setNodes()`: values for known keys, and for an array a new item for each unknown
    /// key.
    pub fn set_nodes(&mut self, data: &Value) -> Result<(), Error> {
        let Value::Object(data) = data else {
            return Ok(());
        };
        let keys: Vec<String> = self.items().map(|(key, _)| key.to_string()).collect();
        for key in &keys {
            let Some(input) = data.get(key).filter(|input| !input.is_null()) else {
                continue;
            };
            let child = self.child_mut(key).expect("the key was just listed");
            let is_list = matches!(input, Value::Array(_) | Value::Object(_));
            if child.is_container() {
                if !is_list {
                    return Err(Error::Model(format!(
                        "Invalid input type for {key}: expected a list"
                    )));
                }
                child.set_nodes(&list_as_object(input))?;
            } else if child.kind.is_structured() {
                if !is_list {
                    return Err(Error::Model(format!(
                        "Invalid input type for {key}: expected structured input"
                    )));
                }
                child.kind.set_structured(&mut child.state, input);
            } else {
                if is_list {
                    return Err(Error::Model(format!(
                        "Invalid input type for {key}: expected a single value"
                    )));
                }
                child.set_value(&php_string(input));
                // `setValue()` may set siblings (`$this->getParentNode()->$property`).
                let assigns = std::mem::take(&mut child.state.assigns);
                for (sibling, value) in assigns {
                    if let Some(found) = self.child_mut(&sibling) {
                        found.assign(&value);
                    }
                }
            }
        }
        if self.is_array() {
            for (key, input) in data {
                if self.child(key).is_none() {
                    self.add(None)?.set_nodes(&list_as_object(input))?;
                }
            }
        }
        Ok(())
    }

    /// `addToXMLNode()`: an array's items go straight into the parent element, and virtual
    /// and volatile fields are never written.
    pub fn add_to_xml(&self, node: &mut Element) {
        let node = if self.state.reference.is_empty() || self.is_array() {
            node
        } else {
            let element = node.append_element(&self.state.tag);
            if !self.state.value.is_empty() {
                element.set_text(&self.state.value);
            }
            for (key, value) in &self.state.attributes {
                element.set_attr(key, value.clone());
            }
            element
        };
        for (_, child) in &self.children {
            if !child.state.is_virtual && !child.state.is_volatile {
                child.add_to_xml(node);
            }
        }
    }

    /// `BaseModel::performValidation()` over this field's flat nodes: changed ones only,
    /// unless `full`. A constraint reports on the field it is bound to, which a reference
    /// makes a sibling.
    pub fn perform_validation(&self, ctx: &Context, full: bool) -> Vec<Message> {
        let mut checks = Vec::new();
        self.collect_checks(None, None, ctx, full, &mut checks);
        validation::run(checks)
    }

    /// The checks of every flat node under this field, which sits in `parent`, itself in
    /// `grandparent`.
    fn collect_checks<'a>(
        &'a self,
        parent: Option<&'a Field>,
        grandparent: Option<&'a Field>,
        ctx: &Context,
        full: bool,
        checks: &mut Vec<(&'a str, Check<'a>)>,
    ) {
        // As `flat_nodes()`: static items alone don't make this a container to descend.
        if !self.has_only_static_children() {
            for (_, child) in self.items() {
                child.collect_checks(Some(self), parent, ctx, full, checks);
            }
            return;
        }
        if !full && !self.is_changed() {
            return;
        }
        if let Some(parent) = parent {
            for constraint in Constraint::of(self, parent, grandparent) {
                checks.push((
                    &constraint.node.state.reference,
                    Check::Constraint(constraint),
                ));
            }
        }
        let mut validators = self.validators(ctx);
        if let Some(parent) = parent {
            validators.extend(self.kind.parent_validators(&self.state, ctx, parent));
        }
        for validator in validators {
            checks.push((&self.state.reference, Check::Value(validator, self.value())));
        }
    }
}

/// A PHP array as `json_encode()` writes it: a list when the keys are 0, 1, 2… in order
/// (which includes the empty array), an object otherwise.
pub(crate) fn php_array(entries: Vec<(String, Value)>) -> Value {
    let is_list = entries
        .iter()
        .enumerate()
        .all(|(index, (key, _))| *key == index.to_string());
    if is_list {
        Value::Array(entries.into_iter().map(|(_, value)| value).collect())
    } else {
        Value::Object(entries.into_iter().collect::<Map<String, Value>>())
    }
}

/// A JSON list as the PHP array it decodes to, keyed 0, 1, 2…
fn list_as_object(input: &Value) -> Value {
    match input {
        Value::Array(items) => Value::Object(
            items
                .iter()
                .enumerate()
                .map(|(index, item)| (index.to_string(), item.clone()))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// `(string)$value` for a decoded JSON scalar.
pub(super) fn php_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(true) => "1".into(),
        Value::Bool(false) | Value::Null => String::new(),
        Value::Number(number) => number.to_string(),
        Value::Array(_) | Value::Object(_) => "Array".into(),
    }
}

/// A setter's data as PHP's setter sees it after its `gettext()` calls:
/// - `setBlankDesc()` translates its text;
/// - `getValidationMessage()` translates the model's message, which comes to the same;
/// - `OptionField::setOptionValues()` translates each label, an empty one becoming its key,
///   and gives a group's options its translated name as their `optgroup` and, when they
///   have no label, its untranslated name.
fn translated(setter: &str, data: &OptionData, catalog: &Catalog) -> OptionData {
    let text = |text: &str| OptionData::Text(catalog.gettext(text).to_string());
    match (setter, data) {
        ("blankdesc" | "validationmessage", OptionData::Text(message)) => text(message),
        ("optionvalues", OptionData::Map(options)) => OptionData::Map(
            options
                .iter()
                .map(|(key, option)| match option {
                    OptionData::Text(label) => (key.clone(), text(label)),
                    OptionData::Map(group) => (
                        catalog.gettext(key).to_string(),
                        OptionData::Map(
                            group
                                .iter()
                                .map(|(subkey, label)| {
                                    let label = match label {
                                        OptionData::Text(label) if label.is_empty() => {
                                            OptionData::Text(subkey.clone())
                                        }
                                        OptionData::Text(label) => text(label),
                                        nested @ OptionData::Map(_) => nested.clone(),
                                    };
                                    (subkey.clone(), label)
                                })
                                .collect(),
                        ),
                    ),
                })
                .collect(),
        ),
        _ => data.clone(),
    }
}
