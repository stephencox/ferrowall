//! `BaseModel.php`: a model's fields built from its definition, loaded from its section of
//! `config.xml`, shown, changed, validated and written back.

use std::fmt::Debug;
use std::path::PathBuf;

use serde_json::Value;

use crate::fields::{Context, Field};
use crate::syslog::{self, Facility, Severity};
use crate::validation::Message;
use crate::{php, Document, Element, Error, ModelDefinition, Mount, Node, NodeDefinition};

const CONTAINER: &str = r"OPNsense\Base\FieldTypes\ContainerField";

/// The root of a model's fields (`$internalData`), built and loaded as
/// `BaseModel::parseXml()` does, then `eventPostLoading()`; `model` is the model's class.
/// Returns the root and whether any stored array item had no uuid.
fn load_fields(
    model: &str,
    items: &[NodeDefinition],
    section: Option<&Element>,
    ctx: &Context,
) -> Result<(Field, bool), Error> {
    let mut root = Field::new(CONTAINER, "", "")?;
    let mut missing_uuids = false;
    parse_xml(items, section, &mut root, &mut missing_uuids, ctx)?;
    let mut actions = root.populate_actions();
    // InitialSetup's init() loads Tunables once its own fields have loaded.
    if model == r"OPNsense\Core\InitialSetup" {
        actions.extend(crate::fields::TUNABLE_ACTIONS);
    }
    ctx.backend.prefetch(&actions);
    root.post_load(ctx, model)?;
    Ok((root, missing_uuids))
}

/// Other models, as `ModelRelationField` reads them through `BaseModel::getCachedData()`.
pub trait ModelSource: Debug + Send + Sync {
    /// The stored model's `getNodeContent()`, or `None` when there is no such model.
    fn node_content(&self, class: &str, ctx: &Context) -> Result<Option<Value>, Error>;

    /// The privileges `ACL::getPrivList()` lists, each id with its untranslated name.
    fn privileges(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    /// Firewall's `static_aliases/*.json`, merged in the files' order as `array_merge()`
    /// merges them: each alias by name.
    fn static_aliases(&self) -> Vec<(String, Value)> {
        Vec::new()
    }
}

/// The models installed under a models directory, normally
/// `/usr/local/opnsense/mvc/app/models`.
#[derive(Debug)]
pub struct InstalledModels {
    dir: PathBuf,
    /// Field classes not ported get stand-ins (`ModelDefinition::with_stand_ins()`), for
    /// writing defaults.
    stand_ins: bool,
    /// Each model's content once loaded, by what it was loaded over: PHP works a relation's
    /// options out once per request, so a model holding many relation fields (a rule each)
    /// loads each related model once. A source lives for one request.
    loaded: std::sync::Mutex<Vec<(LoadKey, Option<Value>)>>,
    loads: std::sync::atomic::AtomicUsize,
}

/// What a model's content depends on besides itself: the chain of models loading it, and
/// the document, language and configd it was loaded over.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LoadKey {
    class: String,
    chain: Vec<String>,
    document: usize,
    catalog: usize,
    backend: usize,
}

impl InstalledModels {
    pub fn new(dir: impl Into<PathBuf>) -> InstalledModels {
        InstalledModels {
            dir: dir.into(),
            stand_ins: false,
            loaded: std::sync::Mutex::default(),
            loads: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    /// The models as defaults are written from them: a stand-in for each field class not
    /// ported.
    pub fn with_stand_ins(dir: impl Into<PathBuf>) -> InstalledModels {
        InstalledModels {
            dir: dir.into(),
            stand_ins: true,
            loaded: std::sync::Mutex::default(),
            loads: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    pub fn definition(&self, class: &str) -> Result<ModelDefinition, Error> {
        let definition = ModelDefinition::load(&self.dir, class)?;
        Ok(if self.stand_ins {
            definition.with_stand_ins(&|class| crate::fields::field_type(class).is_some())
        } else {
            definition
        })
    }

    /// How many models this source has loaded (a model asked for again comes from what it
    /// loaded then).
    pub fn load_count(&self) -> usize {
        self.loads.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// `class`'s content, loaded once for each chain, document, language and configd.
    fn load_content(
        &self,
        class: &str,
        chain: &[String],
        ctx: &Context,
    ) -> Result<Option<Value>, Error> {
        let key = LoadKey {
            class: class.to_ascii_lowercase(),
            chain: chain.iter().map(|name| name.to_ascii_lowercase()).collect(),
            document: std::ptr::from_ref(ctx.document) as usize,
            catalog: std::ptr::from_ref(ctx.catalog) as usize,
            backend: std::ptr::from_ref(ctx.backend).cast::<()>() as usize,
        };
        let cached = |loaded: &[(LoadKey, Option<Value>)]| {
            loaded
                .iter()
                .find(|(found, _)| *found == key)
                .map(|(_, content)| content.clone())
        };
        if let Some(content) = cached(
            &self
                .loaded
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        ) {
            return Ok(content);
        }
        let content = self.load_uncached(class, chain, ctx)?;
        self.loaded
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((key, content.clone()));
        Ok(content)
    }

    /// Loads `class` for its content, its own relations resolved through a source that
    /// knows `chain`, the models already being loaded above it.
    fn load_uncached(
        &self,
        class: &str,
        chain: &[String],
        ctx: &Context,
    ) -> Result<Option<Value>, Error> {
        let mut path = self.dir.clone();
        path.extend(class.split('\\'));
        if !path.with_extension("xml").is_file() {
            return Ok(None);
        }
        // A relation back into the chain gets no options, as PHP's
        // `ModelRelationField::loadModelOptions()` finds its own list already started.
        if chain
            .iter()
            .any(|loading| loading.eq_ignore_ascii_case(class))
        {
            return Ok(None);
        }
        let nested = Chain {
            models: self,
            chain: chain.iter().cloned().chain([class.to_string()]).collect(),
        };
        let ctx = Context {
            models: &nested,
            ..*ctx
        };
        let definition = self.definition(class)?;
        self.loads
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let model = Model::load(&definition, &ctx)?;
        Ok(Some(model.get_node_content(&ctx)))
    }
}

impl ModelSource for InstalledModels {
    fn node_content(&self, class: &str, ctx: &Context) -> Result<Option<Value>, Error> {
        self.load_content(class, &[], ctx)
    }

    fn privileges(&self) -> Vec<(String, String)> {
        crate::acl::entries(&self.dir)
            .into_iter()
            .map(|entry| (entry.id, entry.name))
            .collect()
    }

    fn static_aliases(&self) -> Vec<(String, Value)> {
        let dir = self.dir.join("OPNsense/Firewall/static_aliases");
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                    .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        let mut merged: Vec<(String, Value)> = Vec::new();
        for file in files {
            let content = std::fs::read_to_string(&file).unwrap_or_default();
            let Ok(Value::Object(payload)) = serde_json::from_str::<Value>(&content) else {
                continue;
            };
            for (name, alias) in payload {
                match merged.iter_mut().find(|(found, _)| *found == name) {
                    Some((_, old)) => *old = alias,
                    None => merged.push((name, alias)),
                }
            }
        }
        merged
    }
}

/// The installed models as a model being loaded for its content sees them: with the chain
/// of models loading it, so two models that list each other stop where PHP stops.
#[derive(Debug)]
struct Chain<'a> {
    models: &'a InstalledModels,
    chain: Vec<String>,
}

impl ModelSource for Chain<'_> {
    fn node_content(&self, class: &str, ctx: &Context) -> Result<Option<Value>, Error> {
        self.models.load_content(class, &self.chain, ctx)
    }

    fn privileges(&self) -> Vec<(String, String)> {
        self.models.privileges()
    }

    fn static_aliases(&self) -> Vec<(String, Value)> {
        self.models.static_aliases()
    }
}

/// A loaded model.
#[derive(Debug, Clone)]
pub struct Model {
    class: String,
    mount: Mount,
    description: Option<String>,
    /// The `version` attribute of the stored section, written back on save; `0.0.0` when
    /// there was no section.
    stored_version: Option<String>,
    root: Field,
    missing_uuids: bool,
    own_relations: bool,
}

impl Model {
    /// `BaseModel::__construct()`: the definition's fields, loaded from `ctx.document`.
    pub fn load(definition: &ModelDefinition, ctx: &Context) -> Result<Model, Error> {
        let mapped;
        let section = match &definition.mount {
            Mount::Volatile => None,
            // A legacy mapper reads every matching element, as children of an `<opnsense>`.
            Mount::LegacyMapper(mount) => {
                let mut root = Element::new("opnsense");
                let matches = ctx.document.find(mount.trim_end_matches('+'));
                root.children = matches.into_iter().cloned().map(Node::Element).collect();
                mapped = root;
                Some(&mapped)
            }
            Mount::Rooted(mount) | Mount::Descendant(mount) => {
                ctx.document.find(mount).into_iter().next()
            }
        };
        let (mut root, missing_uuids) =
            load_fields(&definition.class, &definition.items, section, ctx)?;
        // `BaseModel::init()`, which a model class may override.
        if definition.class == r"OPNsense\Core\InitialSetup" {
            crate::initial_setup::init(&mut root, ctx)?;
        }
        // ApiKey's own `__construct()`, filled from the users' keys.
        if definition.class == crate::api_key::CLASS {
            crate::api_key::init(&mut root, ctx)?;
        }
        // Dnsmasq's own `init()`: the volatile `dns_port`.
        if definition.class == crate::dnsmasq::CLASS {
            crate::dnsmasq::init(&mut root);
        }
        // NetworkInterface's own `__construct()`.
        if definition.class == crate::network_interface::CLASS {
            crate::network_interface::init(&mut root, ctx)?;
        }
        // Tap's own `__construct()`: each device named `tap0<deviceId>`.
        if definition.class == r"OPNsense\Interfaces\Tap" {
            if let Some(array) = root.child_mut("tap") {
                for (_, tap) in &mut array.children {
                    let id = tap
                        .child("deviceId")
                        .map(|id| id.value().to_string())
                        .unwrap_or_default();
                    if let Some(name) = tap.child_mut("deviceName") {
                        name.set_value(&format!("tap0{id}"));
                    }
                }
            }
        }
        // ModelRelationField lists its own model from that model's content.
        let content = root.get_node_content(ctx);
        let own_relations = root.relate_to_own_model(&content);
        // A relation may label its items by another of the model's own relations (an SPD's
        // child by `%connection`), which PHP has resolved by then: one more pass over the
        // content the first one labelled.
        if own_relations {
            let content = root.get_node_content(ctx);
            root.relate_to_own_model(&content);
        }
        let stored_version = match section {
            Some(section) if !is_empty_element(section) => section
                .attr("version")
                .filter(|v| !v.is_empty())
                .map(String::from),
            _ => Some("0.0.0".to_string()),
        };
        Ok(Model {
            class: definition.class.clone(),
            mount: definition.mount.clone(),
            description: definition.description.clone(),
            stored_version,
            root,
            missing_uuids,
            own_relations,
        })
    }

    pub fn class(&self) -> &str {
        &self.class
    }

    /// The `version` the stored section had (`0.0.0` without one), written back on save.
    pub(crate) fn stored_version(&self) -> Option<&str> {
        self.stored_version.as_deref()
    }

    pub(crate) fn set_stored_version(&mut self, version: Option<String>) {
        self.stored_version = version;
    }

    /// `isVolatile()`.
    pub fn is_volatile(&self) -> bool {
        self.mount == Mount::Volatile
    }

    /// `isLegacyMapper()`.
    pub fn is_legacy_mapper(&self) -> bool {
        matches!(self.mount, Mount::LegacyMapper(_))
    }

    /// Whether a stored array item had no uuid and was given one.
    pub fn missing_uuids(&self) -> bool {
        self.missing_uuids
    }

    pub fn fields(&self) -> &Field {
        &self.root
    }

    pub fn get_nodes(&self, ctx: &Context) -> Value {
        self.root.get_nodes(ctx)
    }

    pub fn get_node_content(&self, ctx: &Context) -> Value {
        self.root.get_node_content(ctx)
    }

    pub fn flat_nodes(&self) -> Vec<&Field> {
        self.root.flat_nodes()
    }

    /// The model's own node, its fields below it.
    pub fn root(&self) -> &Field {
        &self.root
    }

    /// `getNodeByReference()`.
    pub fn get_node_by_reference(&self, reference: &str) -> Option<&Field> {
        self.root.find(reference)
    }

    pub fn get_node_by_reference_mut(&mut self, reference: &str) -> Option<&mut Field> {
        self.root.find_mut(reference)
    }

    /// `setNodes()`, then what the fields' own `setValue()` does to the rest of the model.
    pub fn set_nodes(&mut self, data: &Value) -> Result<(), Error> {
        let result = self.root.set_nodes(data);
        crate::model_rules::reflect(&self.class, &mut self.root, None);
        result
    }

    /// What the fields' own `setValue()` does to the rest of the model (an Unbound host
    /// override's aliases, which live in the model's own list), for values just set on the
    /// item at `reference` (`get_node_by_reference_mut()`). Call it once per set, as PHP's
    /// `setValue()` runs once: each call adds the aliases the host newly names.
    pub fn reflect(&mut self, reference: &str) {
        crate::model_rules::reflect(&self.class, &mut self.root, Some(reference));
    }

    /// `performValidation()`: the changed fields, or every field with `full`. Options that
    /// list this model's own items are taken from its current content first, as
    /// `ModelRelationField::getValidators()` reloads them.
    pub fn perform_validation(&self, ctx: &Context, full: bool) -> Vec<Message> {
        let mut messages = if self.own_relations {
            let mut current = self.root.clone();
            current.relate_to_own_model(&self.root.get_node_content(ctx));
            current.perform_validation(ctx, full)
        } else {
            self.root.perform_validation(ctx, full)
        };
        messages.extend(crate::model_rules::validation(
            &self.class,
            &self.root,
            ctx,
            full,
        ));
        messages
    }

    /// What the model's own `performValidation()` stores as it validates (IPsec's key pairs'
    /// `keySize` and `keyFingerprint`), which `perform_validation()` leaves out: it can't
    /// change the model. Changed items only, or every item with `full`.
    pub fn derive(&mut self, ctx: &Context, full: bool) {
        crate::model_rules::derive(&self.class, &mut self.root, ctx, full);
    }

    /// `validate()`: the messages by field, `source` in each reference replaced by `target`,
    /// or `target` put in front without a source. A later message for a field replaces an
    /// earlier one where it stood.
    pub fn validate(
        &self,
        ctx: &Context,
        source: Option<&str>,
        target: &str,
        full: bool,
    ) -> Vec<(String, String)> {
        let mut result: Vec<(String, String)> = Vec::new();
        for message in self.perform_validation(ctx, full) {
            let field = match source {
                Some(source) => message.field.replace(source, target),
                None => format!("{target}{}", message.field),
            };
            match result.iter_mut().find(|(existing, _)| *existing == field) {
                Some(entry) => entry.1 = message.message,
                None => result.push((field, message.message)),
            }
        }
        result
    }

    /// `toXML()`: the model under its mount path. A versioned model's section carries the
    /// stored version (never the definition's), `persisted_at` and the description.
    pub fn to_xml(&self, now: f64) -> Element {
        let path = match &self.mount {
            Mount::Rooted(mount) | Mount::Descendant(mount) => mount.trim_start_matches('/'),
            Mount::Volatile | Mount::LegacyMapper(_) => {
                let mut root = Element::new("root");
                self.root.add_to_xml(&mut root);
                return root;
            }
        };
        let parts: Vec<&str> = path.split('/').collect();
        let mut section = Element::new(parts[parts.len() - 1]);
        self.root.add_to_xml(&mut section);
        if let Some(version) = self
            .stored_version
            .as_deref()
            .filter(|version| !version.is_empty())
        {
            section.set_attr("version", version);
            section.set_attr("persisted_at", format!("{now:.2}"));
            if let Some(description) = self.description.as_deref().filter(|d| !d.is_empty()) {
                section.set_attr("description", description);
            }
        }
        parts[..parts.len() - 1]
            .iter()
            .rev()
            .fold(section, |inner, name| {
                let mut outer = Element::new(*name);
                outer.children.push(Node::Element(inner));
                outer
            })
    }

    /// `serializeToConfig()`: validates, then writes the model into `document`. Returns
    /// `false` for a volatile model, which is never written.
    pub fn serialize_to_config(
        &self,
        document: &mut Document,
        ctx: &Context,
        full: bool,
        disable_validation: bool,
    ) -> Result<bool, Error> {
        let messages = self.perform_validation(ctx, full);
        if !messages.is_empty() && !disable_validation {
            let text = self.exception_message(&messages);
            // Syslog('config', null, LOG_LOCAL2): each failure is logged before the throw.
            for line in text.lines() {
                syslog::log(Facility::Local2, Severity::Error, "config", line);
            }
            return Err(Error::Validation(text));
        }
        // ApiKey writes into the users' keys.
        if self.class == crate::api_key::CLASS {
            crate::api_key::serialize_to_config(&self.root, document)?;
            return Ok(true);
        }
        // NetworkInterface writes the legacy section itself.
        if self.class == crate::network_interface::CLASS {
            crate::network_interface::serialize_to_config(&self.root, document, ctx)?;
            return Ok(true);
        }
        if self.is_volatile() {
            return Ok(false);
        }
        // The validation above stores what it found (derive()), as PHP's does.
        let derived;
        let model = if crate::model_rules::derives(&self.class) {
            let mut copy = self.clone();
            copy.derive(ctx, full);
            derived = copy;
            &derived
        } else {
            self
        };
        let mut xml = model.to_xml(php::microtime());
        match &self.mount {
            Mount::LegacyMapper(mount) => merge_legacy(document, mount.trim_end_matches('+'), xml),
            Mount::Rooted(mount) | Mount::Descendant(mount) => {
                let path = mount.trim_start_matches('/');
                let mut section = &mut xml;
                for _ in 1..path.split('/').count() {
                    section = section
                        .elements_mut()
                        .next()
                        .expect("to_xml() nests one element per level");
                }
                let section = std::mem::replace(section, Element::new(""));
                *document.find_or_create(path) = section;
            }
            Mount::Volatile => {}
        }
        if self.class == crate::firewall::filter::CLASS {
            crate::firewall::filter::save_mode(&self.root, document);
        }
        Ok(true)
    }

    /// The `ValidationException` text: `[class:field] message{value}` per line.
    fn exception_message(&self, messages: &[Message]) -> String {
        messages
            .iter()
            .map(|message| {
                let value = self
                    .root
                    .find(&message.field)
                    .map(|field| format!("{{{}}}", field.display()))
                    .unwrap_or_default();
                format!(
                    "[{}:{}] {}{value}\n",
                    self.class, message.field, message.message
                )
            })
            .collect()
    }
}

/// `internalSerializeToConfig()` for a legacy mapper: the stored elements are replaced in
/// place one by one, extra stored ones are removed, and extra new ones go at the end of the
/// parent, so the diff stays small.
fn merge_legacy(document: &mut Document, path: &str, data: Element) {
    let path = path.trim_start_matches('/');
    let (parent_path, name) = path.rsplit_once('/').unwrap_or(("", path));
    let parent = if parent_path.is_empty() {
        &mut document.root
    } else {
        document.find_or_create(parent_path)
    };
    let mut new_nodes = data.elements().cloned().collect::<Vec<_>>().into_iter();
    let mut kept = Vec::with_capacity(parent.children.len());
    for node in std::mem::take(&mut parent.children) {
        match node {
            Node::Element(element) if element.name == name => {
                if let Some(replacement) = new_nodes.next() {
                    kept.push(Node::Element(replacement));
                }
            }
            other => kept.push(other),
        }
    }
    kept.extend(new_nodes.map(Node::Element));
    parent.children = kept;
}

/// SimpleXML's `empty()` of an element: no attributes and no content.
fn is_empty_element(element: &Element) -> bool {
    element.attributes.is_empty() && element.children.is_empty()
}

/// `BaseModel::getFieldObject()`: the field for one node of the definition.
fn field_object(
    definition: &NodeDefinition,
    reference: &str,
    ctx: &Context,
) -> Result<Field, Error> {
    let mut field = Field::new(&definition.class, reference, &definition.name)?;
    field.state.is_volatile = definition.volatile;
    field.configure(&definition.setters(), ctx.catalog)?;
    field.kind.bind(ctx);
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
        let mut field = field_object(definition, &reference, ctx)?;
        let stored = section.and_then(|section| section.child(tag));
        if !field.is_container() {
            if let (Some(section), Some(_)) = (section, stored) {
                let all: Vec<&Element> = section.children_named(tag).collect();
                field.load_xml(&all, section);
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
        let assigns = std::mem::take(&mut field.state.assigns);
        let class_assigns = std::mem::take(&mut field.state.class_assigns);
        let class = field.class();
        parent.add_child(tag, field);
        // A field's load may set its siblings (`$this->getParentNode()->$property`).
        for (sibling, value) in assigns {
            if let Some(found) = parent.child_mut(&sibling) {
                found.assign(&value);
            }
        }
        for value in class_assigns {
            for (_, sibling) in &mut parent.children {
                if sibling.class() == class {
                    sibling.assign(&value);
                }
            }
        }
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
