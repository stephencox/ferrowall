//! Model XML → schema, then schema ↔ the mounted section of config.xml.
//!
//! Array items are keyed by the `uuid` attribute, matching `ArrayField`.
//! A missing section is created on write. Virtual empty rows are not written.

use std::collections::BTreeMap;
use std::path::Path;

use regex::Regex;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::xml::{self, Document, Element, Node};
use crate::Error;

#[derive(Debug, Clone)]
pub struct Model {
    pub mount: String,
    pub version: String,
    pub description: String,
    pub items: Vec<NodeSchema>,
}

#[derive(Debug, Clone)]
pub struct NodeSchema {
    pub name: String,
    pub volatile: bool,
    pub kind: NodeKind,
}

#[derive(Debug, Clone)]
pub enum NodeKind {
    Container {
        children: Vec<NodeSchema>,
    },
    /// `type_name` is `ArrayField` or a custom class that embeds an item template.
    Array {
        type_name: String,
        children: Vec<NodeSchema>,
    },
    Leaf(Box<FieldSpec>),
}

#[derive(Debug, Clone)]
pub struct FieldSpec {
    pub type_name: String,
    pub kind: FieldKind,
    pub required: bool,
    pub default_value: String,
    pub message: Option<String>,
    pub mask: Option<Regex>,
    /// Set when the model asked for a mask the regex engine could not compile.
    pub mask_unsupported: Option<String>,
    pub allow_spaces: bool,
    pub allow_newlines: bool,
    pub allow_special: bool,
    pub change_case: Option<Case>,
    pub minimum: Option<i64>,
    pub maximum: Option<i64>,
    pub options: Vec<(String, String)>,
    pub multiple: bool,
    pub rules: FieldRules,
    pub constraints: Vec<crate::constraints::Constraint>,
}

/// Flags from the model setters that the pure field types read.
#[derive(Debug, Clone)]
pub struct FieldRules {
    pub as_list: bool,
    pub separator: String,
    pub ip_allowed: bool,
    pub host_wildcard: bool,
    pub fqdn_wildcard: bool,
    pub zone_root: bool,
    pub is_dns_name: bool,
    pub enable_well_known: bool,
    pub enable_ranges: bool,
    /// Parsed so the model is not dropped. Port alias names are not loaded.
    pub enable_alias: bool,
    pub netmask_required: bool,
    pub netmask_allowed: bool,
    pub wildcard_enabled: bool,
    pub address_family: String,
    pub strict: bool,
    pub mask_per_item: bool,
    pub numeric_min: Option<f64>,
    pub numeric_max: Option<f64>,
    pub port_optional: bool,
    pub hostname_allowed: bool,
    pub add_inverse: bool,
    pub legacy_source: String,
    pub filters: Vec<(String, String)>,
    /// 0 skips dynamic interfaces, 1 keeps them, 2 keeps them when an address is set.
    pub allow_dynamic: u8,
    pub add_parent_devices: bool,
    pub cert_kind: String,
    pub vip_type: String,
    pub vip_legacy_key: bool,
    pub relations: Vec<crate::catalog::RelationSource>,
    pub json_source_file: String,
    pub json_source_field: String,
    /// `ConfigdPopulateAct`. A known action reads a fixture. An unknown action skips membership.
    pub populate_act: String,
    pub auth_service: String,
    /// Every setter of the field as written (`IsDomain` → `Y`), for ported classes
    /// whose own setters the engine does not model.
    pub params: Vec<(String, String)>,
}

impl Default for FieldRules {
    fn default() -> Self {
        Self {
            as_list: false,
            separator: ",".into(),
            ip_allowed: true,
            host_wildcard: false,
            fqdn_wildcard: false,
            zone_root: false,
            is_dns_name: false,
            enable_well_known: false,
            enable_ranges: false,
            enable_alias: false,
            netmask_required: false,
            netmask_allowed: true,
            wildcard_enabled: true,
            address_family: String::new(),
            strict: false,
            mask_per_item: false,
            numeric_min: None,
            numeric_max: None,
            port_optional: false,
            hostname_allowed: false,
            add_inverse: false,
            legacy_source: String::new(),
            filters: Vec::new(),
            allow_dynamic: 0,
            add_parent_devices: false,
            cert_kind: "cert".into(),
            vip_type: "*".into(),
            vip_legacy_key: true,
            relations: Vec::new(),
            json_source_file: String::new(),
            json_source_field: String::new(),
            populate_act: String::new(),
            auth_service: String::new(),
            params: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    Upper,
    Lower,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Boolean,
    Description,
    Integer,
    Option,
    /// Membership is checked when `Catalog::configd_actions` is set.
    ConfigdAction,
    Email,
    Hostname,
    Port,
    Network,
    Url,
    MacAddress,
    Numeric,
    Base64,
    CsvList,
    Protocol,
    Country,
    IpPort,
    Json,
    /// Stored for a round trip. API output is blank, and an empty write does not replace it.
    UpdateOnly,
    /// Generated for a new item. A stored id is left unchanged.
    UniqueId,
    /// Integer whose empty values are filled from sibling array items before save.
    AutoNumber,
    /// Display comes from another config path. The mounted copy is always written empty.
    LegacyLink,
    Interface,
    Certificate,
    NetworkAlias,
    ModelRelation,
    JsonStore,
    AuthenticationServer,
    AuthGroup,
    VirtualIp,
    /// A module field implemented in `port`. Checked with sibling and catalog context.
    Ported,
    /// Stored and written back. Type-specific validation is not implemented.
    Opaque,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeValue {
    Container(Vec<(String, NodeValue)>),
    Array(Vec<ArrayItem>),
    Leaf(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrayItem {
    pub uuid: String,
    pub children: Vec<(String, NodeValue)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bound {
    pub nodes: Vec<(String, NodeValue)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub reference: String,
    pub message: String,
}

#[derive(Debug, Default)]
pub struct Coverage {
    pub parsed: usize,
    pub failed: Vec<(String, String)>,
    pub known: BTreeMap<String, usize>,
    pub opaque: BTreeMap<String, usize>,
    pub masks_unsupported: usize,
}

impl Model {
    pub fn parse(xml: &str) -> Result<Self, Error> {
        let document = Document::parse(xml)?;
        if document.root.name != "model" {
            return Err(Error::Model(format!(
                "expected <model>, found <{}>",
                document.root.name
            )));
        }
        let items = document
            .root
            .child("items")
            .map(|items| {
                items
                    .element_children()
                    .map(parse_schema_node)
                    .collect::<Result<Vec<_>, _>>()
                    .map(dedupe_nodes)
            })
            .transpose()?
            .unwrap_or_default();
        Ok(Model {
            mount: document
                .root
                .child("mount")
                .map(|node| node.text())
                .unwrap_or_default(),
            version: document
                .root
                .child("version")
                .map(|node| node.text())
                .unwrap_or_else(|| "0.0.0".into()),
            description: document
                .root
                .child("description")
                .map(|node| node.text())
                .unwrap_or_default(),
            items,
        })
    }

    /// `BaseModel::isLegacyMapper`: a mount such as `/system/user+` (no leading `//`)
    /// binds every `<user>` directly under `/system`; there is no container element.
    pub fn is_legacy_mapper(&self) -> bool {
        let mount = self.mount.trim();
        mount.ends_with('+') && !mount.starts_with("//")
    }

    /// Parent path and repeated tag of a legacy mapper mount (`/system/user+` → `[system]`, `user`).
    fn legacy_parts(&self) -> (Vec<String>, String) {
        let mut parent = xml::mount_segments(&self.mount);
        let tag = parent.pop().unwrap_or_default();
        (parent, tag)
    }

    pub fn bind(&self, document: &Document) -> Bound {
        if self.is_legacy_mapper() {
            // The xpath `/opnsense/<parent>/<tag>` nodes, gathered under one virtual root.
            let (parent, tag) = self.legacy_parts();
            let mut holder = Element::new("opnsense");
            if let Some(source) = descend(&document.root, &parent) {
                for item in source.children_named(&tag) {
                    holder.children.push(Node::Element(item.clone()));
                }
            }
            let mut nodes = if holder.has_element_child() { read_nodes(&holder, &self.items) } else { defaults(&self.items) };
            resolve_legacy(&document.root, &self.items, &mut nodes);
            return Bound { nodes };
        }
        let Some(mounted) = find_mount(&document.root, &self.mount) else {
            let mut nodes = defaults(&self.items);
            resolve_legacy(&document.root, &self.items, &mut nodes);
            return Bound { nodes };
        };
        let mut nodes = read_nodes(mounted, &self.items);
        resolve_legacy(&document.root, &self.items, &mut nodes);
        Bound { nodes }
    }

    /// Assign the next free integer to empty `AutoNumberField` leaves on array items.
    pub fn fill_auto_numbers(&self, bound: &mut Bound) {
        fill_auto(&self.items, &mut bound.nodes);
    }

    /// JSON for an API response. `UpdateOnlyTextField` is returned blank.
    pub fn present_item(schema: &[NodeSchema], nodes: &[(String, NodeValue)]) -> Value {
        nodes_to_json(Some(schema), nodes)
    }

    pub fn write(&self, document: &mut Document, bound: &Bound) {
        if self.is_legacy_mapper() {
            self.write_legacy_mapper(document, bound);
            return;
        }
        // BaseModel::serializeToConfig() puts a fresh root in place (toXML()): it carries the
        // version stored before (internal_current_model_version, "0.0.0" for a new section),
        // never the model's own; only run_migrations.php raises it.
        let version = php_version(find_mount(&document.root, &self.mount));
        let mounted = xml::ensure_mount(&mut document.root, &self.mount);
        root_attributes(mounted, version.as_deref(), &self.description);
        mounted
            .children
            .retain(|node| !matches!(node, Node::Element(_)));
        write_nodes(mounted, &self.items, &bound.nodes);
    }

    /// `internalSerializeToConfig` for a legacy mapper: existing `<tag>` nodes are
    /// replaced in place by the new ones in order, surplus ones removed, and the
    /// rest appended to the parent (created when missing). No version attribute.
    fn write_legacy_mapper(&self, document: &mut Document, bound: &Bound) {
        let (parent, tag) = self.legacy_parts();
        let mut rendered = Element::new("root");
        write_nodes(&mut rendered, &self.items, &bound.nodes);
        let mut fresh: Vec<Option<Element>> = rendered
            .children
            .into_iter()
            .filter_map(|node| match node {
                Node::Element(element) => Some(Some(element)),
                _ => None,
            })
            .collect();
        let mut cursor = &mut document.root;
        for segment in &parent {
            cursor = cursor.child_mut(segment);
        }
        let mut seen = 0;
        let mut kept = Vec::with_capacity(cursor.children.len());
        for node in std::mem::take(&mut cursor.children) {
            match node {
                Node::Element(element) if element.name == tag => {
                    if let Some(replacement) = fresh.get_mut(seen).and_then(Option::take) {
                        kept.push(Node::Element(replacement));
                    }
                    seen += 1;
                }
                other => kept.push(other),
            }
        }
        kept.extend(fresh.into_iter().flatten().map(Node::Element));
        cursor.children = kept;
    }

    pub fn validate(&self, bound: &Bound) -> Vec<Issue> {
        self.validate_with(bound, &crate::catalog::Catalog::default())
    }

    /// Validate with live option lists. Unloaded catalog sections skip membership.
    pub fn validate_with(&self, bound: &Bound, catalog: &crate::catalog::Catalog) -> Vec<Issue> {
        let mut issues = Vec::new();
        validate_nodes(&self.items, &bound.nodes, "", None, catalog, &mut issues);
        issues
    }

    pub fn replace_items(
        &self,
        bound: &mut Bound,
        path: &str,
        items: Vec<ArrayItem>,
    ) -> Result<(), Error> {
        let steps: Vec<&str> = path.split('.').filter(|step| !step.is_empty()).collect();
        if replace_items_at(&mut bound.nodes, &steps, items) {
            Ok(())
        } else {
            Err(Error::Model(format!("array path `{path}` not found")))
        }
    }

    pub fn array<'a>(&'a self, bound: &'a Bound, path: &str) -> Result<&'a Vec<ArrayItem>, Error> {
        let steps: Vec<&str> = path.split('.').filter(|step| !step.is_empty()).collect();
        walk_array_ref(&self.items, &bound.nodes, &steps)
            .ok_or_else(|| Error::Model(format!("array path `{path}` not found")))
    }

    pub fn item_schema(&self, path: &str) -> Result<&[NodeSchema], Error> {
        let steps: Vec<&str> = path.split('.').filter(|step| !step.is_empty()).collect();
        find_array_schema(&self.items, &steps)
            .ok_or_else(|| Error::Model(format!("array path `{path}` not found")))
    }

    pub fn new_item(&self, path: &str) -> Result<(String, Vec<(String, NodeValue)>), Error> {
        let schema = self.item_schema(path)?;
        Ok((Uuid::new_v4().to_string(), defaults(schema)))
    }

    pub fn apply_map(
        schema: &[NodeSchema],
        nodes: &mut [(String, NodeValue)],
        map: &Map<String, Value>,
    ) -> Result<(), String> {
        for (key, value) in map {
            let Some(schema_node) = schema.iter().find(|node| &node.name == key) else {
                continue;
            };
            let Some(slot) = nodes.iter_mut().find(|(name, _)| name == key) else {
                continue;
            };
            apply_value(schema_node, &mut slot.1, value)?;
        }
        Ok(())
    }

    pub fn item_to_json(nodes: &[(String, NodeValue)]) -> Value {
        nodes_to_json(None, nodes)
    }

    pub fn count_types(
        &self,
        known: &mut BTreeMap<String, usize>,
        opaque: &mut BTreeMap<String, usize>,
        masks: &mut usize,
    ) {
        count_types(&self.items, known, opaque, masks);
    }
}

/// Where a field is validated: its sibling schema and values, and the array it sits in.
#[derive(Clone, Copy)]
struct Scope<'a> {
    schema: &'a [NodeSchema],
    siblings: &'a [(String, NodeValue)],
    array_items: Option<&'a [ArrayItem]>,
}

impl FieldSpec {
    #[cfg(test)]
    fn validate(&self, reference: &str, raw: &str) -> Vec<Issue> {
        self.validate_in(reference, "", raw, Scope { schema: &[], siblings: &[], array_items: None }, &crate::catalog::Catalog::default())
    }

    fn validate_in(
        &self,
        reference: &str,
        field_name: &str,
        raw: &str,
        scope: Scope<'_>,
        catalog: &crate::catalog::Catalog,
    ) -> Vec<Issue> {
        let Scope { schema, siblings, array_items } = scope;
        let value = self.normalize(raw);
        let mut issues = Vec::new();
        let subject = crate::constraints::Subject { field_name, value: &value, required: self.required, reference };
        crate::constraints::apply(&self.constraints, &subject, schema, siblings, array_items, &mut issues);
        if self.required && value.is_empty() {
            issues.push(Issue {
                reference: reference.to_string(),
                message: "A value is required.".into(),
            });
            return issues;
        }
        if value.is_empty() {
            return issues;
        }
        match self.kind {
            FieldKind::Boolean => {
                if value != "0" && value != "1" {
                    issues.push(self.issue(reference, "Value should be a boolean (0,1)."));
                }
            }
            FieldKind::Integer | FieldKind::AutoNumber => match value.parse::<i64>() {
                Ok(number) => {
                    if self.minimum.is_some_and(|min| number < min)
                        || self.maximum.is_some_and(|max| number > max)
                    {
                        issues.push(self.issue(reference, "Invalid integer value."));
                    }
                }
                Err(_) => issues.push(self.issue(reference, "Invalid integer value.")),
            },
            FieldKind::Option => {
                if !self.options.is_empty() {
                    self.push_option_misses(reference, &value, &mut issues);
                }
            }
            FieldKind::Protocol => self.push_option_misses(reference, &value, &mut issues),
            FieldKind::Country => self.push_country_misses(reference, &value, &mut issues),
            FieldKind::IpPort => {
                if let Some(item) = crate::fields::bad_ip_port(
                    &value,
                    self.rules.as_list,
                    &self.rules.separator,
                    &self.rules.address_family,
                    self.rules.port_optional,
                    self.rules.hostname_allowed,
                ) {
                    let base = self
                        .message
                        .clone()
                        .unwrap_or_else(|| "Invalid IP-port combination.".into());
                    issues.push(Issue {
                        reference: reference.to_string(),
                        message: format!("\"{item}\" is invalid. {base}"),
                    });
                }
            }
            FieldKind::Json => {
                if !crate::fields::json_ok(&value) {
                    issues.push(self.issue(reference, "Invalid JSON type."));
                }
            }
            FieldKind::UniqueId | FieldKind::LegacyLink => {}
            FieldKind::Interface
            | FieldKind::Certificate
            | FieldKind::NetworkAlias
            | FieldKind::ModelRelation
            | FieldKind::JsonStore
            | FieldKind::AuthenticationServer
            | FieldKind::AuthGroup
            | FieldKind::VirtualIp => {
                self.push_catalog_misses(reference, &value, siblings, catalog, &mut issues);
            }
            FieldKind::Description => {
                if value.contains(['\n', '\r']) {
                    issues.push(Issue {
                        reference: reference.to_string(),
                        message: "Text may not contain newlines.".into(),
                    });
                }
                if value.chars().count() > 255 {
                    issues.push(self.issue(
                        reference,
                        "Description should be a string between 1 and 255 characters.",
                    ));
                }
            }
            FieldKind::Ported => {
                self.push_ported(reference, &value, siblings, catalog, &mut issues);
            }
            FieldKind::Text
            | FieldKind::ConfigdAction
            | FieldKind::Opaque
            | FieldKind::Base64
            | FieldKind::UpdateOnly => {
                self.push_text_issues(reference, &value, &mut issues);
                if self.kind == FieldKind::Base64 && !crate::fields::base64_ok(&value) {
                    issues.push(self.issue(reference, "Invalid Base64-encoded string."));
                }
                if self.kind == FieldKind::ConfigdAction {
                    if let Some(actions) = &catalog.configd_actions {
                        self.push_membership(reference, &value, actions, &mut issues);
                    }
                }
            }
            FieldKind::Email => {
                if !crate::fields::email_ok(&value) {
                    issues.push(self.issue(reference, "Email address is invalid."));
                }
            }
            FieldKind::Hostname => {
                let hostname = crate::fields::HostnameRules {
                    ip_allowed: self.rules.ip_allowed,
                    host_wildcard: self.rules.host_wildcard,
                    fqdn_wildcard: self.rules.fqdn_wildcard,
                    zone_root: self.rules.zone_root,
                    is_dns_name: self.rules.is_dns_name,
                };
                if let Some(item) =
                    crate::fields::bad_hostname(&value, self.rules.as_list, &self.rules.separator, &hostname)
                {
                    issues.push(self.rendered(
                        reference,
                        "[%s] is not a valid IP address or hostname.",
                        item,
                    ));
                }
            }
            FieldKind::Port => {
                if !port_with_aliases(self, &value, catalog) {
                    let fallback = crate::fields::port_message(self.rules.enable_well_known);
                    issues.push(self.issue(reference, &fallback));
                }
            }
            FieldKind::Network => {
                let wildcard = self.rules.wildcard_enabled && value == "any";
                if !wildcard
                    && !crate::fields::network_ok(
                        &value,
                        self.rules.as_list,
                        &self.rules.separator,
                        self.rules.netmask_required,
                        self.rules.netmask_allowed,
                        self.rules.strict,
                        &self.rules.address_family,
                    )
                {
                    issues.push(self.issue(
                        reference,
                        "Please specify a valid network segment or IP address.",
                    ));
                }
            }
            FieldKind::Url => {
                if !crate::fields::url_ok(&value) {
                    issues.push(self.issue(reference, "Invalid URL."));
                }
            }
            FieldKind::MacAddress => {
                for item in crate::fields::items(&value, self.rules.as_list, &self.rules.separator)
                {
                    if !crate::fields::mac_ok(item) {
                        issues.push(self.issue(reference, "Invalid MAC address."));
                        break;
                    }
                }
            }
            FieldKind::Numeric => {
                let minimum = self.rules.numeric_min.unwrap_or(-99_999_999_999_999.0);
                let maximum = self.rules.numeric_max.unwrap_or(99_999_999_999_999.0);
                if !crate::fields::numeric_ok(&value, minimum, maximum) {
                    issues.push(self.issue(reference, "Invalid numeric value."));
                }
            }
            FieldKind::CsvList => {
                if let Some(mask) = &self.mask {
                    if self.rules.mask_per_item {
                        for item in
                            crate::fields::items(&value, self.rules.as_list, &self.rules.separator)
                        {
                            if !crate::fields::full_match(mask, item) {
                                let base = self
                                    .message
                                    .clone()
                                    .unwrap_or_else(|| "List validation error.".into());
                                issues.push(Issue {
                                    reference: reference.to_string(),
                                    message: format!("\"{item}\" is invalid. {base}"),
                                });
                                break;
                            }
                        }
                    } else if !crate::fields::full_match(mask, &value) {
                        issues.push(self.issue(reference, "List validation error."));
                    }
                }
            }
        }
        if !matches!(self.kind, FieldKind::CsvList) {
            if let Some(mask) = &self.mask {
                if !mask.is_match(&value) {
                    issues.push(self.issue(reference, "Text does not validate."));
                }
            }
        }
        issues
    }

    fn push_catalog_misses(
        &self,
        reference: &str,
        value: &str,
        siblings: &[(String, NodeValue)],
        catalog: &crate::catalog::Catalog,
        issues: &mut Vec<Issue>,
    ) {
        let options = match self.kind {
            FieldKind::Interface => {
                let Some(rows) = &catalog.interfaces else {
                    return;
                };
                interface_options(self, rows, &catalog.parents)
            }
            FieldKind::Certificate => {
                let Some(rows) = &catalog.certificates else {
                    return;
                };
                rows.iter()
                    .filter(|row| row.kind == self.rules.cert_kind && !row.refid.is_empty())
                    .filter(|row| !(row.kind == "ca" && row.extensions == "ocsp"))
                    .map(|row| row.refid.clone())
                    .collect()
            }
            FieldKind::AuthGroup => {
                let Some(groups) = &catalog.groups else {
                    return;
                };
                groups.iter().map(|(gid, _)| gid.clone()).collect()
            }
            FieldKind::AuthenticationServer => {
                let Some(servers) = &catalog.auth_servers else {
                    return;
                };
                servers
                    .iter()
                    .filter(|server| filters_match(&self.rules.filters, &server.tags))
                    .map(|server| server.name.clone())
                    .collect()
            }
            FieldKind::VirtualIp => {
                let Some(vips) = &catalog.vips else {
                    return;
                };
                let kinds: Vec<&str> = self.rules.vip_type.split(',').map(str::trim).collect();
                let all = self.rules.vip_type == "*";
                vips.iter()
                    .filter(|vip| all || kinds.iter().any(|kind| *kind == vip.mode))
                    .map(|vip| {
                        if self.rules.vip_legacy_key {
                            vip.subnet.clone()
                        } else {
                            vip.uuid.clone()
                        }
                    })
                    .filter(|key| !key.is_empty())
                    .collect()
            }
            FieldKind::ModelRelation => {
                let Some(keys) = relation_keys(self, catalog) else {
                    return;
                };
                keys
            }
            FieldKind::JsonStore => {
                let Some(keys) = json_store_keys(self, siblings) else {
                    return;
                };
                keys
            }
            FieldKind::NetworkAlias => {
                if catalog.interfaces.is_none() && catalog.aliases.is_none() {
                    return;
                }
                if network_alias_ok(self, value, catalog) {
                    return;
                }
                let fallback = format!("{value} is not a valid source IP address or alias.");
                issues.push(self.issue(reference, &fallback));
                return;
            }
            _ => return,
        };
        self.push_membership(reference, value, &options, issues);
    }

    fn push_membership(
        &self,
        reference: &str,
        value: &str,
        options: &[String],
        issues: &mut Vec<Issue>,
    ) {
        let tokens: Vec<&str> = if self.multiple {
            value.split(',').collect()
        } else {
            vec![value]
        };
        for token in tokens {
            if options.iter().any(|key| key == token) {
                continue;
            }
            let shown = if self.multiple { token } else { "" };
            let template = if self.kind == FieldKind::Certificate {
                "Please select a valid certificate from the list."
            } else {
                "Option [%s] not in list."
            };
            issues.push(self.rendered(reference, template, shown));
        }
    }

    fn push_country_misses(&self, reference: &str, value: &str, issues: &mut Vec<Issue>) {
        let tokens: Vec<&str> = if self.multiple {
            value.split(',').collect()
        } else {
            vec![value]
        };
        for token in tokens {
            if self.options.iter().any(|(key, _)| key == token) {
                continue;
            }
            let shown = if self.multiple { token } else { "" };
            issues.push(self.rendered(reference, "Option [%s] not in list.", shown));
        }
    }

    fn push_option_misses(&self, reference: &str, value: &str, issues: &mut Vec<Issue>) {
        let tokens: Vec<&str> = if self.multiple {
            value.split(',').collect()
        } else {
            vec![value]
        };
        for token in tokens {
            if !self.options.iter().any(|(key, _)| key == token) {
                if self.kind == FieldKind::Protocol {
                    issues.push(self.rendered(reference, "Option [%s] not in list.", token));
                } else {
                    let fallback = format!("Option [{token}] not in list.");
                    issues.push(self.issue(reference, &fallback));
                }
            }
        }
    }

    fn push_ported(
        &self,
        reference: &str,
        value: &str,
        siblings: &[(String, NodeValue)],
        catalog: &crate::catalog::Catalog,
        issues: &mut Vec<Issue>,
    ) {
        let pairs: Vec<(&str, &str)> = siblings
            .iter()
            .filter_map(|(name, node)| match node {
                NodeValue::Leaf(text) => Some((name.as_str(), text.as_str())),
                _ => None,
            })
            .collect();
        let interface_keys: Vec<&str> = catalog
            .interfaces
            .as_ref()
            .map(|rows| rows.iter().map(|row| row.key.as_str()).collect())
            .unwrap_or_default();
        let group_ids: Vec<&str> = catalog
            .groups
            .as_ref()
            .map(|rows| rows.iter().map(|(gid, _)| gid.as_str()).collect())
            .unwrap_or_default();
        let user_rows = catalog.users.clone().unwrap_or_default();
        let user_ids: Vec<(&str, &str)> = user_rows
            .iter()
            .map(|(uid, name)| (uid.as_str(), name.as_str()))
            .collect();
        let policy_rules: Vec<&str> = catalog
            .policy_rules
            .as_ref()
            .map(|rules| rules.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let gateway_names: Vec<&str> = catalog
            .gateway_names
            .as_ref()
            .map(|names| names.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let schedule_names: Vec<&str> = catalog
            .schedule_names
            .as_ref()
            .map(|names| names.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let privilege_names: Vec<&str> = catalog
            .privilege_names
            .as_ref()
            .map(|names| names.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let alias_owned = catalog.aliases.clone().unwrap_or_default();
        let alias_names: Vec<&str> = alias_owned.iter().map(|(name, _)| name.as_str()).collect();
        let params: Vec<(&str, &str)> = self.rules.params.iter().map(|(key, value)| (key.as_str(), value.as_str())).collect();
        let ctx = crate::port::Context {
            params: &params,
            siblings: &pairs,
            multiple: self.multiple,
            interface_keys: &interface_keys,
            group_ids: &group_ids,
            user_ids: &user_ids,
            policy_rules: &policy_rules,
            gateway_names: &gateway_names,
            schedule_names: &schedule_names,
            privilege_names: &privilege_names,
            alias_names: &alias_names,
        };
        let Some(messages) = crate::port::validate(&self.type_name, value, &ctx) else {
            return;
        };
        for message in messages {
            issues.push(Issue {
                reference: reference.to_string(),
                message,
            });
        }
    }

    fn push_text_issues(&self, reference: &str, value: &str, issues: &mut Vec<Issue>) {
        if !self.allow_spaces && value.contains([' ', '\t']) {
            issues.push(Issue {
                reference: reference.to_string(),
                message: "Text may not contain spaces or tabs.".into(),
            });
        }
        if !self.allow_newlines && value.contains(['\n', '\r']) {
            issues.push(Issue {
                reference: reference.to_string(),
                message: "Text may not contain newlines.".into(),
            });
        }
        if !self.allow_special
            && value
                .chars()
                .any(|ch| matches!(ch, '\0' | '\u{000b}' | '\u{000c}'))
        {
            issues.push(Issue {
                reference: reference.to_string(),
                message: "Text may not contain special control characters.".into(),
            });
        }
    }

    fn normalize(&self, raw: &str) -> String {
        match self.kind {
            FieldKind::Hostname | FieldKind::MacAddress => apply_case(self.change_case, raw.trim()),
            FieldKind::IpPort => apply_case(self.change_case, raw.trim()),
            FieldKind::Network => apply_case(self.change_case, &raw.trim().to_ascii_lowercase()),
            FieldKind::Port => crate::fields::normalize_port(raw, self.rules.enable_well_known),
            FieldKind::Ported => {
                let params: Vec<(&str, &str)> = self.rules.params.iter().map(|(key, value)| (key.as_str(), value.as_str())).collect();
                let ctx = crate::port::Context { params: &params, ..crate::port::Context::default() };
                crate::port::normalize(&self.type_name, raw, &ctx)
                    .unwrap_or_else(|| apply_case(self.change_case, raw))
            }
            FieldKind::Protocol if raw.eq_ignore_ascii_case("any") => "any".into(),
            _ => apply_case(self.change_case, raw),
        }
    }

    fn issue(&self, reference: &str, fallback: &str) -> Issue {
        Issue {
            reference: reference.to_string(),
            message: self.message.clone().unwrap_or_else(|| fallback.to_string()),
        }
    }

    /// Use a model message as-is, unless it has one `%s` placeholder.
    fn rendered(&self, reference: &str, default_template: &str, content: &str) -> Issue {
        let template = self.message.as_deref().unwrap_or(default_template);
        let message = if template.matches("%s").count() == 1 {
            template.replacen("%s", content, 1)
        } else {
            template.to_string()
        };
        Issue {
            reference: reference.to_string(),
            message,
        }
    }
}

pub fn coverage_dir(dir: &Path) -> Coverage {
    let mut coverage = Coverage::default();
    let mut files = Vec::new();
    collect_models(dir, &mut files);
    for path in files {
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) => {
                coverage
                    .failed
                    .push((path.display().to_string(), err.to_string()));
                continue;
            }
        };
        if !text.contains("<model>") && !text.contains("<model ") {
            continue;
        }
        match Model::parse(&text) {
            Ok(model) => {
                coverage.parsed += 1;
                model.count_types(
                    &mut coverage.known,
                    &mut coverage.opaque,
                    &mut coverage.masks_unsupported,
                );
            }
            Err(err) => coverage
                .failed
                .push((path.display().to_string(), err.to_string())),
        }
    }
    coverage
}

fn collect_models(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_models(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "xml") {
            out.push(path);
        }
    }
}

fn parse_schema_node(element: &Element) -> Result<NodeSchema, Error> {
    let type_name = element.attr("type").unwrap_or("").to_string();
    let volatile = element
        .attr("volatile")
        .is_some_and(|value| value == "true");
    let kind = if type_name.is_empty() {
        NodeKind::Container {
            children: schema_children(element)?,
        }
    } else if type_name == "ArrayField" || has_item_template(element) {
        // Custom types such as .\ServerField extend ArrayField. Their item
        // fields are child elements. Setter tags (Constraints, Default, …) are not fields.
        NodeKind::Array {
            type_name: type_name.clone(),
            children: schema_children(element)?,
        }
    } else {
        NodeKind::Leaf(Box::new(parse_field(element, &type_name)?))
    };
    Ok(NodeSchema {
        name: element.name.clone(),
        volatile,
        kind,
    })
}

const SETTER_TAGS: &[&str] = &[
    "Required",
    "Default",
    "Mask",
    "ValidationMessage",
    "MinimumValue",
    "MaximumValue",
    "OptionValues",
    "Multiple",
    "BlankDesc",
    "AllowSpaces",
    "AllowNewlines",
    "AllowSpecial",
    "ChangeCase",
    "Constraints",
    "filters",
    "Hint",
    "AsList",
    "FieldSeparator",
    "IpAllowed",
    "HostWildcardAllowed",
    "FqdnWildcardAllowed",
    "ZoneRootAllowed",
    "IsDNSName",
    "IsDomain",
    "IsWildcardAllowed",
    "LegacyXML",
    "IsLegacyXML",
    "EnableWellKnown",
    "EnableRanges",
    "EnableAlias",
    "NetMaskRequired",
    "NetMaskAllowed",
    "AddressFamily",
    "WildcardEnabled",
    "Strict",
    "MaskPerItem",
    "AddOptions",
    "AddInverted",
    "PortOptional",
    "HostnameAllowed",
    "Source",
    "AddParentDevices",
    "AllowDynamic",
    "SourceFile",
    "SourceField",
    "SelectAll",
    "ConfigdPopulateAct",
    "ConfigdPopulateTTL",
    "SortByValue",
    "Service",
    "Model",
    "Sorted",
    "DisableCache",
    "key",
    "type",
];

fn is_setter(element: &Element) -> bool {
    // A field can be named like a setter. `filters` is both an InterfaceField
    // option and a CSV column on the live-view template.
    SETTER_TAGS.contains(&element.name.as_str()) && element.attr("type").is_none()
}

fn schema_children(element: &Element) -> Result<Vec<NodeSchema>, Error> {
    element
        .element_children()
        .filter(|child| !is_setter(child))
        .map(parse_schema_node)
        .collect::<Result<Vec<_>, _>>()
        .map(dedupe_nodes)
}

/// PHP keys a level's nodes by tag name: a repeated tag (IPsec.xml declares
/// `<imv>` twice) is one node, defined by the last copy, at the first's place.
fn dedupe_nodes(nodes: Vec<NodeSchema>) -> Vec<NodeSchema> {
    let mut out: Vec<NodeSchema> = Vec::with_capacity(nodes.len());
    for node in nodes {
        match out.iter_mut().find(|existing| existing.name == node.name) {
            Some(existing) => *existing = node,
            None => out.push(node),
        }
    }
    out
}

/// True when this typed node carries nested fields, which is how ArrayField subclasses are written.
fn has_item_template(element: &Element) -> bool {
    element.element_children().any(|child| {
        if is_setter(child) {
            return false;
        }
        child.attr("type").is_some() || has_item_template(child)
    })
}

fn parse_field(element: &Element, type_name: &str) -> Result<FieldSpec, Error> {
    let kind = match type_name {
        "TextField" | "StrictTextField" => FieldKind::Text,
        "BooleanField" => FieldKind::Boolean,
        "DescriptionField" => FieldKind::Description,
        "IntegerField" => FieldKind::Integer,
        "OptionField" => FieldKind::Option,
        "ConfigdActionsField" => FieldKind::ConfigdAction,
        "EmailField" => FieldKind::Email,
        "HostnameField" => FieldKind::Hostname,
        "PortField" => FieldKind::Port,
        "NetworkField" => FieldKind::Network,
        "UrlField" => FieldKind::Url,
        "MacAddressField" => FieldKind::MacAddress,
        "NumericField" => FieldKind::Numeric,
        "Base64Field" => FieldKind::Base64,
        "CSVListField" => FieldKind::CsvList,
        "ProtocolField" => FieldKind::Protocol,
        "CountryField" => FieldKind::Country,
        "IPPortField" => FieldKind::IpPort,
        "JsonField" | "JsonAuditField" => FieldKind::Json,
        "UpdateOnlyTextField" => FieldKind::UpdateOnly,
        "UniqueIdField" => FieldKind::UniqueId,
        "AutoNumberField" => FieldKind::AutoNumber,
        "LegacyLinkField" => FieldKind::LegacyLink,
        "InterfaceField" => FieldKind::Interface,
        "CertificateField" => FieldKind::Certificate,
        "NetworkAliasField" => FieldKind::NetworkAlias,
        "ModelRelationField" => FieldKind::ModelRelation,
        "JsonKeyValueStoreField" => FieldKind::JsonStore,
        "AuthenticationServerField" => FieldKind::AuthenticationServer,
        "AuthGroupField" => FieldKind::AuthGroup,
        "VirtualIPField" => FieldKind::VirtualIp,
        _ if crate::port::validate(type_name, "", &crate::port::Context::default()).is_some() => {
            FieldKind::Ported
        }
        _ => FieldKind::Opaque,
    };
    let mut rules = FieldRules::default();
    if kind == FieldKind::CsvList {
        rules.as_list = true;
    }
    let mut spec = FieldSpec {
        type_name: type_name.to_string(),
        kind,
        required: false,
        default_value: if kind == FieldKind::Boolean {
            "0".into()
        } else {
            String::new()
        },
        message: None,
        mask: None,
        mask_unsupported: None,
        allow_spaces: type_name != "StrictTextField",
        allow_newlines: !matches!(type_name, "StrictTextField" | "DescriptionField"),
        allow_special: !matches!(type_name, "StrictTextField" | "DescriptionField"),
        change_case: if kind == FieldKind::Protocol {
            Some(Case::Upper)
        } else {
            None
        },
        minimum: None,
        maximum: None,
        options: Vec::new(),
        multiple: false,
        rules,
        constraints: Vec::new(),
    };
    // DescriptionField's own length check supplies the message when the model omits one.
    if type_name == "DescriptionField" {
        spec.message = Some("Description should be a string between 1 and 255 characters.".into());
    }
    let mut added_options: Vec<(String, String)> = Vec::new();
    let mut any_label = None;
    spec.rules.params = element
        .element_children()
        .filter(|child| !child.has_element_child())
        .map(|child| (child.name.clone(), child.text()))
        .collect();
    for child in element.element_children() {
        match child.name.as_str() {
            "Required" => spec.required = truthy(&child.text()),
            "Default" => spec.default_value = child.text(),
            "ValidationMessage" => spec.message = Some(child.text()),
            "Mask" => match compile_php_regex(&child.text()) {
                Ok(regex) => spec.mask = Some(regex),
                Err(err) => spec.mask_unsupported = Some(err),
            },
            "MinimumValue" => {
                spec.minimum = child.text().parse().ok();
                spec.rules.numeric_min = child.text().parse().ok();
            }
            "MaximumValue" => {
                spec.maximum = child.text().parse().ok();
                spec.rules.numeric_max = child.text().parse().ok();
            }
            "Multiple" => spec.multiple = truthy(&child.text()),
            "AllowSpaces" => spec.allow_spaces = truthy(&child.text()),
            "AllowNewlines" => spec.allow_newlines = truthy(&child.text()),
            "AllowSpecial" => spec.allow_special = truthy(&child.text()),
            "ChangeCase" => {
                spec.change_case = match child.text().to_ascii_lowercase().as_str() {
                    "upper" => Some(Case::Upper),
                    "lower" => Some(Case::Lower),
                    _ => None,
                }
            }
            "OptionValues" => spec.options = parse_options(child),
            "AsList" => spec.rules.as_list = truthy(&child.text()),
            "FieldSeparator" => spec.rules.separator = child.text(),
            "IpAllowed" => spec.rules.ip_allowed = truthy(&child.text()),
            "HostWildcardAllowed" => spec.rules.host_wildcard = truthy(&child.text()),
            "FqdnWildcardAllowed" => spec.rules.fqdn_wildcard = truthy(&child.text()),
            "ZoneRootAllowed" => spec.rules.zone_root = truthy(&child.text()),
            "IsDNSName" => spec.rules.is_dns_name = truthy(&child.text()),
            "EnableWellKnown" => spec.rules.enable_well_known = truthy(&child.text()),
            "EnableRanges" => spec.rules.enable_ranges = truthy(&child.text()),
            "EnableAlias" => spec.rules.enable_alias = truthy(&child.text()),
            "NetMaskRequired" => spec.rules.netmask_required = truthy(&child.text()),
            "NetMaskAllowed" => spec.rules.netmask_allowed = truthy(&child.text()),
            "AddressFamily" => spec.rules.address_family = child.text().trim().to_ascii_lowercase(),
            "WildcardEnabled" => spec.rules.wildcard_enabled = truthy(&child.text()),
            "Strict" => spec.rules.strict = truthy(&child.text()),
            "MaskPerItem" => spec.rules.mask_per_item = truthy(&child.text()),
            "PortOptional" => spec.rules.port_optional = truthy(&child.text()),
            "HostnameAllowed" => spec.rules.hostname_allowed = truthy(&child.text()),
            "AddInverted" => spec.rules.add_inverse = truthy(&child.text()),
            "Source" => spec.rules.legacy_source = child.text(),
            "AllowDynamic" => {
                spec.rules.allow_dynamic = match child.text().trim().to_ascii_uppercase().as_str() {
                    "Y" => 1,
                    "S" => 2,
                    _ => 0,
                }
            }
            "AddParentDevices" => spec.rules.add_parent_devices = truthy(&child.text()),
            "filters" => {
                spec.rules.filters = child
                    .element_children()
                    .map(|filter| (filter.name.clone(), filter.text()))
                    .collect();
            }
            "type" if spec.kind == FieldKind::Certificate => {
                spec.rules.cert_kind = match child.text().trim().to_ascii_lowercase().as_str() {
                    "ca" => "ca".into(),
                    "crl" => "crl".into(),
                    _ => "cert".into(),
                }
            }
            "type" if spec.kind == FieldKind::VirtualIp => spec.rules.vip_type = child.text(),
            "key" if spec.kind == FieldKind::VirtualIp => {
                spec.rules.vip_legacy_key = !child.text().trim().eq_ignore_ascii_case("mvc");
            }
            "Service" => spec.rules.auth_service = child.text(),
            "SourceFile" => spec.rules.json_source_file = child.text(),
            "SourceField" => spec.rules.json_source_field = child.text(),
            "ConfigdPopulateAct" => spec.rules.populate_act = child.text(),
            "Model" => spec.rules.relations = parse_relations(child),
            "Constraints" => spec.constraints = crate::constraints::parse(child),
            "AddOptions" => {
                for option in child.element_children() {
                    let key = option.attr("value").unwrap_or(&option.name).to_string();
                    let text = option.text();
                    let label = if text.is_empty() { key.clone() } else { text };
                    if key.eq_ignore_ascii_case("any") {
                        any_label = Some(label);
                    } else {
                        added_options.push((key, label));
                    }
                }
            }
            _ => {}
        }
    }
    if kind == FieldKind::Numeric {
        spec.rules.numeric_min.get_or_insert(-99_999_999_999_999.0);
        spec.rules.numeric_max.get_or_insert(99_999_999_999_999.0);
    }
    if kind == FieldKind::Protocol {
        spec.options = protocol_options(spec.change_case, spec.required, &added_options, any_label);
    }
    if kind == FieldKind::Country {
        spec.options = crate::fields::country_options(spec.rules.add_inverse);
    }
    if kind == FieldKind::AutoNumber {
        spec.minimum.get_or_insert(1);
        spec.maximum.get_or_insert(i64::MAX - 1);
    }
    Ok(spec)
}

fn parse_relations(element: &Element) -> Vec<crate::catalog::RelationSource> {
    element
        .element_children()
        .filter_map(|source| {
            let name = source.child("source")?.text();
            let items = source.child("items")?.text();
            if name.is_empty() || items.is_empty() {
                return None;
            }
            let filters = source
                .child("filters")
                .map(|filters| {
                    filters
                        .element_children()
                        .map(|filter| (filter.name.clone(), filter.text()))
                        .collect()
                })
                .unwrap_or_default();
            Some(crate::catalog::RelationSource {
                source: name,
                items,
                filters,
            })
        })
        .collect()
}

fn protocol_options(
    change_case: Option<Case>,
    required: bool,
    extra: &[(String, String)],
    any_label: Option<String>,
) -> Vec<(String, String)> {
    let mut options: Vec<(String, String)> = crate::fields::PROTOCOL_NAMES
        .iter()
        .map(|name| {
            let key = apply_case(change_case, name);
            (key.clone(), key)
        })
        .collect();
    for (key, label) in extra {
        let key = apply_case(change_case, key);
        if let Some(slot) = options.iter_mut().find(|(existing, _)| existing == &key) {
            slot.1 = label.clone();
        } else {
            options.push((key, label.clone()));
        }
    }
    if required {
        options.push(("any".into(), any_label.unwrap_or_else(|| "any".into())));
    }
    options
}

fn parse_options(element: &Element) -> Vec<(String, String)> {
    let mut options = Vec::new();
    for child in element.element_children() {
        if child.has_element_child() {
            for nested in child.element_children() {
                let key = nested.attr("value").unwrap_or(&nested.name).to_string();
                let label = {
                    let text = nested.raw_text();
                    if text.is_empty() {
                        key.clone()
                    } else {
                        text
                    }
                };
                options.push((key, label));
            }
        } else {
            let key = child.attr("value").unwrap_or(&child.name).to_string();
            let label = {
                let text = child.raw_text();
                if text.is_empty() {
                    key.clone()
                } else {
                    text
                }
            };
            options.push((key, label));
        }
    }
    options
}

pub(crate) fn truthy(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_uppercase().as_str(),
        "Y" | "YES" | "TRUE" | "1"
    )
}

fn compile_php_regex(mask: &str) -> Result<Regex, String> {
    php_regex_source(mask).and_then(|source| Regex::new(&source).map_err(|err| err.to_string()))
}

fn compile_filter(mask: &str) -> Result<fancy_regex::Regex, String> {
    php_regex_source(mask)
        .and_then(|source| fancy_regex::Regex::new(&source).map_err(|err| err.to_string()))
}

fn php_regex_source(mask: &str) -> Result<String, String> {
    let mask = mask.trim();
    if mask.len() < 2 || !mask.starts_with('/') {
        return Err(format!("not a PHP regex: {mask}"));
    }
    let bytes = mask.as_bytes();
    let mut index = 1;
    let mut end = None;
    while index < bytes.len() {
        if bytes[index] == b'\\' {
            index += 2;
            continue;
        }
        if bytes[index] == b'/' {
            end = Some(index);
            break;
        }
        index += 1;
    }
    let Some(end) = end else {
        return Err(format!("unclosed regex: {mask}"));
    };
    let pattern = &mask[1..end];
    let flags = &mask[end + 1..];
    let mut unescaped = String::new();
    let mut chars = pattern.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('/') => unescaped.push('/'),
                Some(next) => {
                    unescaped.push('\\');
                    unescaped.push(next);
                }
                None => unescaped.push('\\'),
            }
        } else {
            unescaped.push(ch);
        }
    }
    let mut prefix = String::new();
    if flags.contains('i') {
        prefix.push_str("(?i)");
    }
    if flags.contains('s') {
        prefix.push_str("(?s)");
    }
    if flags.contains('m') {
        prefix.push_str("(?m)");
    }
    Ok(format!("{prefix}{unescaped}"))
}

fn defaults(schema: &[NodeSchema]) -> Vec<(String, NodeValue)> {
    schema
        .iter()
        .map(|node| (node.name.clone(), default_value(node)))
        .collect()
}

fn default_value(node: &NodeSchema) -> NodeValue {
    match &node.kind {
        NodeKind::Container { children } => NodeValue::Container(defaults(children)),
        NodeKind::Array { .. } => NodeValue::Array(Vec::new()),
        NodeKind::Leaf(spec)
            if spec.kind == FieldKind::UniqueId && spec.default_value.is_empty() =>
        {
            NodeValue::Leaf(Uuid::new_v4().to_string())
        }
        NodeKind::Leaf(spec) => NodeValue::Leaf(spec.normalize(&spec.default_value)),
    }
}

fn read_nodes(parent: &Element, schema: &[NodeSchema]) -> Vec<(String, NodeValue)> {
    schema
        .iter()
        .map(|node| (node.name.clone(), read_value(parent, node)))
        .collect()
}

fn read_value(parent: &Element, node: &NodeSchema) -> NodeValue {
    match &node.kind {
        NodeKind::Leaf(spec) => {
            let value = match parent.child(&node.name) {
                Some(element) => spec.normalize(&element.text()),
                None => spec.normalize(&spec.default_value),
            };
            NodeValue::Leaf(value)
        }
        NodeKind::Container { children } => {
            let inner = parent
                .child(&node.name)
                .map(|element| read_nodes(element, children))
                .unwrap_or_else(|| defaults(children));
            NodeValue::Container(inner)
        }
        NodeKind::Array { children, .. } => {
            let items = parent
                .children_named(&node.name)
                .filter(|element| element.has_element_child())
                .map(|element| {
                    let mut nodes = read_nodes(element, children);
                    migrate_gateway_tiers(children, element, &mut nodes);
                    ArrayItem {
                        uuid: element
                            .attr("uuid")
                            .filter(|uuid| !uuid.is_empty())
                            .map(str::to_string)
                            .unwrap_or_else(|| Uuid::new_v4().to_string()),
                        children: nodes,
                    }
                })
                .collect();
            NodeValue::Array(items)
        }
    }
}

/// Legacy `name|tier` rows are split into `item`, `item2`, ... `item5`.
/// A tier above 5 stops the pass, matching `GatewayGroupItemField::setValue`.
fn migrate_gateway_tiers(schema: &[NodeSchema], parent: &Element, nodes: &mut [(String, NodeValue)]) {
    let Some(field) = schema.iter().find_map(|node| match &node.kind {
        NodeKind::Leaf(spec) if spec.type_name.contains("GatewayGroupItem") => Some(node.name.as_str()),
        _ => None,
    }) else {
        return;
    };
    let pieces: Vec<String> = parent
        .children_named(field)
        .flat_map(|element| {
            element
                .text()
                .split(',')
                .map(|part| part.trim().to_string())
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
        })
        .collect();
    if !pieces.iter().any(|part| part.contains('|')) {
        return;
    }
    let mut tiers: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    for piece in pieces {
        let (name, tier) = match piece.split_once('|') {
            Some((name, tier)) => (
                name.trim().to_string(),
                tier.trim().parse::<i64>().unwrap_or(1),
            ),
            None => (piece, 1),
        };
        if name.is_empty() {
            continue;
        }
        tiers.entry(tier).or_default().push(name);
    }
    for (tier, names) in tiers {
        if tier > 5 {
            break;
        }
        if tier < 1 {
            continue;
        }
        let key = if tier == 1 {
            field.to_string()
        } else {
            format!("{field}{tier}")
        };
        let Some(slot) = nodes.iter_mut().find(|(name, _)| name == &key) else {
            continue;
        };
        slot.1 = NodeValue::Leaf(names.join(","));
    }
}

fn write_nodes(parent: &mut Element, schema: &[NodeSchema], values: &[(String, NodeValue)]) {
    for node in schema {
        if node.volatile {
            continue;
        }
        let value = values.iter().find(|(name, _)| name == &node.name);
        match &node.kind {
            NodeKind::Array { children, .. } => {
                let empty = NodeValue::Array(Vec::new());
                let Some(NodeValue::Array(items)) = value.map(|(_, value)| value).or(Some(&empty))
                else {
                    continue;
                };
                for item in items {
                    let mut element = Element::new(&node.name);
                    element.set_attr("uuid", &item.uuid);
                    write_nodes(&mut element, children, &item.children);
                    parent.children.push(Node::Element(element));
                }
            }
            NodeKind::Container { children } => {
                let mut element = Element::new(&node.name);
                if let Some(NodeValue::Container(inner)) = value.map(|(_, value)| value) {
                    write_nodes(&mut element, children, inner);
                }
                parent.children.push(Node::Element(element));
            }
            NodeKind::Leaf(spec) => {
                let text = match value {
                    Some((_, NodeValue::Leaf(text))) if spec.kind != FieldKind::LegacyLink => {
                        text.clone()
                    }
                    _ => String::new(),
                };
                let mut element = Element::new(&node.name);
                if !text.is_empty() {
                    element.children.push(Node::Text(text));
                }
                parent.children.push(Node::Element(element));
            }
        }
    }
}

/// Direct children by name from the document root.
fn descend<'a>(root: &'a Element, path: &[String]) -> Option<&'a Element> {
    let mut cursor = root;
    for segment in path {
        cursor = cursor.child(segment)?;
    }
    Some(cursor)
}

fn find_mount<'a>(root: &'a Element, mount: &str) -> Option<&'a Element> {
    let segments = xml::mount_segments(mount);
    if segments.is_empty() {
        return None;
    }
    let mut cursor = find_deep(root, &segments[0])?;
    for segment in segments.iter().skip(1) {
        cursor = cursor.child(segment)?;
    }
    Some(cursor)
}

fn find_deep<'a>(element: &'a Element, name: &str) -> Option<&'a Element> {
    if let Some(child) = element.child(name) {
        return Some(child);
    }
    for child in element.element_children() {
        if let Some(found) = find_deep(child, name) {
            return Some(found);
        }
    }
    None
}

fn port_with_aliases(spec: &FieldSpec, value: &str, catalog: &crate::catalog::Catalog) -> bool {
    if crate::fields::port_ok(
        value,
        spec.multiple,
        spec.rules.enable_well_known,
        spec.rules.enable_ranges,
    ) {
        return true;
    }
    let Some(names) = catalog.port_alias_names() else {
        return false;
    };
    if !spec.rules.enable_alias {
        return false;
    }
    let tokens: Vec<&str> = if spec.multiple {
        value.split(',').collect()
    } else {
        vec![value]
    };
    tokens.iter().all(|token| {
        crate::fields::port_ok(
            token,
            false,
            spec.rules.enable_well_known,
            spec.rules.enable_ranges,
        ) || names.iter().any(|name| name == token)
    })
}

fn interface_options(
    spec: &FieldSpec,
    rows: &[crate::catalog::InterfaceRow],
    parents: &[(String, Vec<String>)],
) -> Vec<String> {
    let mut kept: Vec<crate::catalog::InterfaceRow> = rows
        .iter()
        .filter(|row| interface_kept(spec, row))
        .cloned()
        .collect();
    if spec.rules.add_parent_devices {
        let devices: Vec<String> = rows
            .iter()
            .filter_map(|row| row.tags.get("if").cloned())
            .filter(|name| !name.is_empty())
            .collect();
        for (parent, members) in parents {
            if devices.iter().any(|device| device == parent) {
                continue;
            }
            let mut enable = "0".to_string();
            for member in members {
                if let Some(row) = rows
                    .iter()
                    .find(|row| row.tags.get("if").is_some_and(|name| name == member))
                {
                    let member_enable = row.tags.get("enable").map(String::as_str).unwrap_or("");
                    if !member_enable.is_empty() && member_enable != "0" {
                        enable = member_enable.to_string();
                    }
                }
            }
            let mut tags = BTreeMap::new();
            tags.insert("enable".into(), enable);
            tags.insert("descr".into(), format!("[{parent}]"));
            tags.insert("if".into(), parent.clone());
            kept.push(crate::catalog::InterfaceRow {
                key: parent.clone(),
                dynamic: false,
                virtual_tag: false,
                tags,
            });
        }
    }
    kept.into_iter()
        .filter(|row| filters_match(&spec.rules.filters, &row.tags))
        .map(|row| row.key)
        .collect()
}

fn interface_kept(spec: &FieldSpec, row: &crate::catalog::InterfaceRow) -> bool {
    if !row.dynamic {
        return true;
    }
    match spec.rules.allow_dynamic {
        0 => false,
        2 => {
            let v4 = row.tags.get("ipaddr").map(String::as_str).unwrap_or("");
            let v6 = row.tags.get("ipaddrv6").map(String::as_str).unwrap_or("");
            !((v4.is_empty() || v4 == "0") && (v6.is_empty() || v6 == "0"))
        }
        _ => true,
    }
}

fn filters_match(filters: &[(String, String)], tags: &BTreeMap<String, String>) -> bool {
    filters.iter().all(|(key, pattern)| {
        let field = tags.get(key).map(String::as_str).unwrap_or("0");
        compile_filter(pattern).is_ok_and(|regex| regex.is_match(field).unwrap_or(false))
    })
}

fn relation_keys(spec: &FieldSpec, catalog: &crate::catalog::Catalog) -> Option<Vec<String>> {
    if !catalog.relations_loaded {
        return None;
    }
    let mut keys = Vec::new();
    for source in &spec.rules.relations {
        let map_key = format!("{}|{}", source.source, source.items);
        let rows = catalog
            .relation_rows
            .get(&map_key)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        for row in rows {
            let passes = source
                .filters
                .iter()
                .all(|(key, pattern)| match row.fields.get(key) {
                    None => true,
                    Some(field) => compile_filter(pattern)
                        .is_ok_and(|regex| regex.is_match(field).unwrap_or(false)),
                });
            if passes {
                keys.push(row.uuid.clone());
            }
        }
    }
    Some(keys)
}

fn json_store_keys(spec: &FieldSpec, siblings: &[(String, NodeValue)]) -> Option<Vec<String>> {
    let pattern = spec.rules.json_source_file.trim();
    if pattern.is_empty() {
        return populate_keys(spec.rules.populate_act.trim());
    }
    let path = if spec.rules.json_source_field.is_empty() {
        pattern.to_string()
    } else {
        let raw = sibling_leaf(siblings, &spec.rules.json_source_field).unwrap_or("");
        let base = std::path::Path::new(raw)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(raw);
        if base.is_empty() {
            return None;
        }
        match pattern.split_once("%s") {
            Some((head, tail)) => format!("{head}{base}{tail}"),
            None => pattern.to_string(),
        }
    };
    let text = std::fs::read_to_string(path).ok()?;
    let parsed: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(_) => return Some(Vec::new()),
    };
    let Some(object) = parsed.as_object() else {
        return Some(Vec::new());
    };
    let mut keys = Vec::new();
    for (key, value) in object {
        if let Some(group) = value.as_object() {
            keys.extend(group.keys().cloned());
        } else {
            keys.push(key.clone());
        }
    }
    Some(keys)
}

fn network_alias_ok(spec: &FieldSpec, value: &str, catalog: &crate::catalog::Catalog) -> bool {
    let tokens: Vec<&str> = if spec.multiple {
        value.split(',').collect()
    } else {
        vec![value]
    };
    tokens.iter().all(|token| {
        if *token == "any" || *token == "(self)" {
            return true;
        }
        if token.parse::<std::net::IpAddr>().is_ok()
            || crate::fields::network_ok(token, false, ",", false, true, false, "")
        {
            return true;
        }
        if let Some(rows) = &catalog.interfaces {
            if rows.iter().any(|row| row.key == *token) {
                return true;
            }
            if let Some(key) = token.strip_suffix("ip") {
                if rows.iter().any(|row| row.key == key && !row.virtual_tag) {
                    return true;
                }
            }
        }
        if let Some(aliases) = &catalog.aliases {
            if aliases
                .iter()
                .any(|(name, kind)| name == token && kind != "port")
            {
                return true;
            }
        }
        false
    })
}

/// Known `ConfigdPopulateAct` values load a fixture. Empty or missing fixtures skip membership.
fn populate_keys(act: &str) -> Option<Vec<String>> {
    let file = match act {
        "interface list wlan-adapters" => "wlan-adapters.json",
        "system ha options" => "ha-options.json",
        _ => return None,
    };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../fixtures/{file}"));
    let text = std::fs::read_to_string(path).ok()?;
    let parsed: Value = serde_json::from_str(&text).ok()?;
    let keys = match parsed {
        Value::Object(map) if !map.is_empty() => map.keys().cloned().collect(),
        Value::Array(items) if !items.is_empty() => items
            .into_iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect(),
        _ => return None,
    };
    Some(keys)
}

fn sibling_leaf<'a>(siblings: &'a [(String, NodeValue)], name: &str) -> Option<&'a str> {
    siblings.iter().find_map(|(field, value)| match value {
        NodeValue::Leaf(text) if field == name => Some(text.as_str()),
        _ => None,
    })
}

fn validate_nodes(
    schema: &[NodeSchema],
    values: &[(String, NodeValue)],
    prefix: &str,
    array_items: Option<&[ArrayItem]>,
    catalog: &crate::catalog::Catalog,
    out: &mut Vec<Issue>,
) {
    for node in schema {
        let path = join_ref(prefix, &node.name);
        let value = values.iter().find(|(name, _)| name == &node.name);
        match &node.kind {
            NodeKind::Leaf(spec) => {
                let raw = match value {
                    Some((_, NodeValue::Leaf(text))) => text.as_str(),
                    _ => spec.default_value.as_str(),
                };
                out.extend(spec.validate_in(&path, &node.name, raw, Scope { schema, siblings: values, array_items }, catalog));
            }
            NodeKind::Container { children } => {
                let inner = match value {
                    Some((_, NodeValue::Container(inner))) => inner.as_slice(),
                    _ => &[],
                };
                // A container between this leaf and the ArrayField makes Unique's level > 2.
                validate_nodes(children, inner, &path, None, catalog, out);
            }
            NodeKind::Array { children, .. } => {
                let Some((_, NodeValue::Array(items))) = value else {
                    continue;
                };
                for item in items {
                    let item_path = format!("{path}.{}", item.uuid);
                    validate_nodes(
                        children,
                        &item.children,
                        &item_path,
                        Some(items),
                        catalog,
                        out,
                    );
                }
            }
        }
    }
}

fn join_ref(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}.{name}")
    }
}

fn replace_items_at(
    nodes: &mut [(String, NodeValue)],
    steps: &[&str],
    items: Vec<ArrayItem>,
) -> bool {
    let Some((first, rest)) = steps.split_first() else {
        return false;
    };
    let Some(slot) = nodes.iter_mut().find(|(name, _)| name == first) else {
        return false;
    };
    if rest.is_empty() {
        return match &mut slot.1 {
            NodeValue::Array(existing) => {
                *existing = items;
                true
            }
            _ => false,
        };
    }
    match &mut slot.1 {
        NodeValue::Container(children) => replace_items_at(children, rest, items),
        _ => false,
    }
}

fn walk_array_ref<'a>(
    schema: &'a [NodeSchema],
    values: &'a [(String, NodeValue)],
    steps: &[&str],
) -> Option<&'a Vec<ArrayItem>> {
    let (first, rest) = steps.split_first()?;
    let value = values.iter().find(|(name, _)| name == first)?;
    if rest.is_empty() {
        return match &value.1 {
            NodeValue::Array(items) => Some(items),
            _ => None,
        };
    }
    match &value.1 {
        NodeValue::Container(children) => {
            let child_schema = match schema.iter().find(|node| &node.name == first)?.kind {
                NodeKind::Container { ref children } => children.as_slice(),
                _ => return None,
            };
            walk_array_ref(child_schema, children, rest)
        }
        _ => None,
    }
}

fn find_array_schema<'a>(schema: &'a [NodeSchema], steps: &[&str]) -> Option<&'a [NodeSchema]> {
    let (first, rest) = steps.split_first()?;
    let node = schema.iter().find(|node| node.name == *first)?;
    if rest.is_empty() {
        return match &node.kind {
            NodeKind::Array { children, .. } => Some(children.as_slice()),
            _ => None,
        };
    }
    match &node.kind {
        NodeKind::Container { children } => find_array_schema(children, rest),
        _ => None,
    }
}

fn apply_value(schema: &NodeSchema, slot: &mut NodeValue, value: &Value) -> Result<(), String> {
    match (&schema.kind, value) {
        (NodeKind::Leaf(spec), _) if spec.kind == FieldKind::LegacyLink => Ok(()),
        (NodeKind::Leaf(spec), _) if spec.kind == FieldKind::UniqueId => {
            let current = match slot {
                NodeValue::Leaf(text) => text.clone(),
                _ => String::new(),
            };
            if current.is_empty() {
                *slot = NodeValue::Leaf(Uuid::new_v4().to_string());
            }
            Ok(())
        }
        (NodeKind::Leaf(spec), value)
            if spec.kind == FieldKind::UpdateOnly && json_text_empty(value) =>
        {
            Ok(())
        }
        (NodeKind::Leaf(spec), Value::String(text)) => {
            *slot = NodeValue::Leaf(spec.normalize(text));
            Ok(())
        }
        (NodeKind::Leaf(spec), Value::Number(number)) => {
            *slot = NodeValue::Leaf(spec.normalize(&number.to_string()));
            Ok(())
        }
        (NodeKind::Leaf(_), Value::Bool(flag)) => {
            *slot = NodeValue::Leaf(if *flag { "1" } else { "0" }.into());
            Ok(())
        }
        (NodeKind::Leaf(_), Value::Null) => {
            *slot = NodeValue::Leaf(String::new());
            Ok(())
        }
        (NodeKind::Container { children }, Value::Object(map)) => {
            let NodeValue::Container(inner) = slot else {
                return Err(format!("{} should be an object", schema.name));
            };
            Model::apply_map(children, inner, map)
        }
        (NodeKind::Leaf(_), _) => Err(format!("invalid input type for {}", schema.name)),
        _ => Err(format!("invalid input type for {}", schema.name)),
    }
}

fn nodes_to_json(schema: Option<&[NodeSchema]>, nodes: &[(String, NodeValue)]) -> Value {
    let mut map = Map::new();
    for (name, value) in nodes {
        let node = schema.and_then(|schema| schema.iter().find(|node| &node.name == name));
        map.insert(name.clone(), value_to_json(node, value));
    }
    Value::Object(map)
}

fn value_to_json(schema: Option<&NodeSchema>, value: &NodeValue) -> Value {
    match value {
        NodeValue::Leaf(text) => {
            let blank = schema.is_some_and(|node| {
                matches!(&node.kind, NodeKind::Leaf(spec) if spec.kind == FieldKind::UpdateOnly)
            });
            Value::String(if blank { String::new() } else { text.clone() })
        }
        NodeValue::Container(children) => {
            let inner = match schema.map(|node| &node.kind) {
                Some(NodeKind::Container { children }) => Some(children.as_slice()),
                _ => None,
            };
            nodes_to_json(inner, children)
        }
        NodeValue::Array(items) => {
            let inner = match schema.map(|node| &node.kind) {
                Some(NodeKind::Array { children, .. }) => Some(children.as_slice()),
                _ => None,
            };
            let mut map = Map::new();
            for item in items {
                map.insert(item.uuid.clone(), nodes_to_json(inner, &item.children));
            }
            Value::Object(map)
        }
    }
}

fn json_text_empty(value: &Value) -> bool {
    match value {
        Value::String(text) => text.is_empty(),
        Value::Null => true,
        _ => false,
    }
}

fn resolve_legacy(root: &Element, schema: &[NodeSchema], nodes: &mut [(String, NodeValue)]) {
    for node in schema {
        let Some(slot) = nodes.iter_mut().find(|(name, _)| name == &node.name) else {
            continue;
        };
        match &node.kind {
            NodeKind::Leaf(spec) if spec.kind == FieldKind::LegacyLink => {
                slot.1 = NodeValue::Leaf(legacy_text(root, &spec.rules.legacy_source));
            }
            NodeKind::Container { children } => {
                if let NodeValue::Container(inner) = &mut slot.1 {
                    resolve_legacy(root, children, inner);
                }
            }
            NodeKind::Array { children, .. } => {
                if let NodeValue::Array(items) = &mut slot.1 {
                    for item in items {
                        resolve_legacy(root, children, &mut item.children);
                    }
                }
            }
            NodeKind::Leaf(_) => {}
        }
    }
}

fn legacy_text(root: &Element, source: &str) -> String {
    if source.is_empty() {
        return String::new();
    }
    let mut cursor = root;
    for part in source.split('.') {
        match cursor.child(part) {
            Some(next) => cursor = next,
            None => return String::new(),
        }
    }
    cursor.text()
}

fn fill_auto(schema: &[NodeSchema], nodes: &mut [(String, NodeValue)]) {
    for node in schema {
        let Some(slot) = nodes.iter_mut().find(|(name, _)| name == &node.name) else {
            continue;
        };
        match &node.kind {
            NodeKind::Container { children } => {
                if let NodeValue::Container(inner) = &mut slot.1 {
                    fill_auto(children, inner);
                }
            }
            NodeKind::Array { children, .. } => {
                if let NodeValue::Array(items) = &mut slot.1 {
                    assign_auto_numbers(children, items);
                    for item in items.iter_mut() {
                        fill_auto(children, &mut item.children);
                    }
                }
            }
            NodeKind::Leaf(_) => {}
        }
    }
}

fn assign_auto_numbers(schema: &[NodeSchema], items: &mut [ArrayItem]) {
    let fields: Vec<(String, i64, i64)> = schema
        .iter()
        .filter_map(|node| {
            let NodeKind::Leaf(spec) = &node.kind else {
                return None;
            };
            if spec.kind != FieldKind::AutoNumber {
                return None;
            }
            Some((
                node.name.clone(),
                spec.minimum.unwrap_or(1),
                spec.maximum.unwrap_or(i64::MAX - 1),
            ))
        })
        .collect();
    for (name, min, max) in fields {
        let mut used = Vec::new();
        for item in items.iter() {
            if let Some(NodeValue::Leaf(text)) = item
                .children
                .iter()
                .find_map(|(field, value)| (field == &name).then_some(value))
            {
                if let Ok(number) = text.parse::<i64>() {
                    used.push(number);
                }
            }
        }
        for item in items.iter_mut() {
            let Some(slot) = item.children.iter_mut().find(|(field, _)| field == &name) else {
                continue;
            };
            let NodeValue::Leaf(text) = &slot.1 else {
                continue;
            };
            if !text.is_empty() {
                continue;
            }
            let mut candidate = min;
            let limit = max.saturating_add(1);
            while candidate <= limit && used.contains(&candidate) {
                candidate = candidate.saturating_add(1);
            }
            used.push(candidate);
            slot.1 = NodeValue::Leaf(candidate.to_string());
        }
    }
}

fn apply_case(case: Option<Case>, value: &str) -> String {
    match case {
        Some(Case::Upper) => value.to_uppercase(),
        Some(Case::Lower) => value.to_lowercase(),
        None => value.to_string(),
    }
}

fn count_types(
    schema: &[NodeSchema],
    known: &mut BTreeMap<String, usize>,
    opaque: &mut BTreeMap<String, usize>,
    masks: &mut usize,
) {
    for node in schema {
        match &node.kind {
            NodeKind::Container { children } => count_types(children, known, opaque, masks),
            NodeKind::Array {
                type_name,
                children,
            } => {
                *known.entry(type_name.clone()).or_default() += 1;
                count_types(children, known, opaque, masks);
            }
            NodeKind::Leaf(spec) => {
                if spec.mask_unsupported.is_some() {
                    *masks += 1;
                }
                if spec.kind == FieldKind::Opaque {
                    *opaque.entry(spec.type_name.clone()).or_default() += 1;
                } else {
                    *known.entry(spec.type_name.clone()).or_default() += 1;
                }
            }
        }
    }
}

impl Element {
    pub fn element_children(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            _ => None,
        })
    }
}

/// `internal_current_model_version`: the stored `version` attribute, "0.0.0"
/// for a model not in config.xml, nothing for a stored root without one.
pub fn php_version(mounted: Option<&Element>) -> Option<String> {
    match mounted {
        None => Some("0.0.0".into()),
        Some(root) if root.children.is_empty() && root.attrs.is_empty() => Some("0.0.0".into()),
        Some(root) => root.attr("version").filter(|version| !version.is_empty()).map(str::to_string),
    }
}

/// `toXML()` builds a fresh root: `version`, `persisted_at` (`%0.2f` of
/// `microtime(true)`) and `description` when versioned, nothing otherwise.
pub fn root_attributes(root: &mut Element, version: Option<&str>, description: &str) {
    root.attrs.clear();
    let Some(version) = version else { return };
    root.attrs.push(("version".into(), version.to_string()));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    root.attrs.push(("persisted_at".into(), format!("{now:.2}")));
    let description = description.split_whitespace().collect::<Vec<_>>().join(" ");
    if !description.is_empty() {
        root.attrs.push(("description".into(), description));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeated_tag_is_one_node_like_php() {
        let model = Model::parse(
            r#"<model><mount>//x</mount><items><a type="TextField"/><imv type="TextField"/><b type="TextField"/><imv type="IntegerField"/></items></model>"#,
        )
        .unwrap();
        let names: Vec<&str> = model.items.iter().map(|node| node.name.as_str()).collect();
        assert_eq!(names, ["a", "imv", "b"]);
        let NodeKind::Leaf(spec) = &model.items[1].kind else { panic!("leaf") };
        assert_eq!(spec.type_name, "IntegerField");
    }

    #[test]
    fn option_labels_keep_their_spaces_like_php() {
        // Unbound.xml's dnsbl list has "Multi PRO - Mini " with a trailing space.
        let document = Document::parse(
            "<OptionValues><hgz004>Multi PRO - Mini </hgz004><x value=\"y\"/><g><a>  A</a></g></OptionValues>",
        )
        .unwrap();
        assert_eq!(
            parse_options(&document.root),
            [
                ("hgz004".to_string(), "Multi PRO - Mini ".to_string()),
                ("y".to_string(), "y".to_string()),
                ("a".to_string(), "  A".to_string()),
            ]
        );
    }

    fn plus_model() -> Model {
        Model::parse(
            r#"<model><mount>/system/user+</mount><version>1.0.0</version><items>
            <user type="ArrayField">
                <name type="TextField"><Required>Y</Required></name>
                <descr type="TextField"/>
            </user>
            </items></model>"#,
        )
        .unwrap()
    }

    fn user_names(element: &Element) -> Vec<String> {
        element.children_named("user").map(|user| user.child("name").map(Element::text).unwrap_or_default()).collect()
    }

    #[test]
    fn legacy_mapper_binds_every_repeated_node_under_the_parent() {
        let model = plus_model();
        assert!(model.is_legacy_mapper());
        let document = Document::parse(
            r#"<opnsense><system><hostname>fw</hostname><user uuid="11111111-1111-4111-8111-111111111111"><name>root</name><descr>System Administrator</descr></user><group><name>admins</name></group><user uuid="22222222-2222-4222-8222-222222222222"><name>ada</name></user></system></opnsense>"#,
        )
        .unwrap();
        let bound = model.bind(&document);
        let items = model.array(&bound, "user").unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].uuid, "11111111-1111-4111-8111-111111111111");
        assert_eq!(items[1].uuid, "22222222-2222-4222-8222-222222222222");
        assert!(model.validate(&bound).is_empty(), "{:?}", model.validate(&bound));
    }

    #[test]
    fn legacy_mapper_writes_in_place_appends_and_removes_without_nesting() {
        let model = plus_model();
        let mut document = Document::parse(
            r#"<opnsense><system><hostname>fw</hostname><user uuid="11111111-1111-4111-8111-111111111111"><name>root</name></user><group><name>admins</name></group><user uuid="22222222-2222-4222-8222-222222222222"><name>ada</name></user><user uuid="33333333-3333-4333-8333-333333333333"><name>bob</name></user></system></opnsense>"#,
        )
        .unwrap();
        let mut bound = model.bind(&document);
        // Drop ada, rename root, add carol.
        let mut items = model.array(&bound, "user").unwrap().clone();
        items.remove(1);
        for (name, value) in items[0].children.iter_mut() {
            if name == "name" {
                *value = NodeValue::Leaf("admin".into());
            }
        }
        let (uuid, mut children) = model.new_item("user").unwrap();
        for (name, value) in children.iter_mut() {
            if name == "name" {
                *value = NodeValue::Leaf("carol".into());
            }
        }
        items.push(ArrayItem { uuid: uuid.clone(), children });
        model.replace_items(&mut bound, "user", items).unwrap();
        model.write(&mut document, &bound);
        let system = document.root.child("system").unwrap();
        assert_eq!(user_names(system), ["admin", "bob", "carol"]);
        // Users stay where they were (root before the group), no wrapper, no nesting, no version.
        let order: Vec<&str> = system.element_children().map(|element| element.name.as_str()).collect();
        assert_eq!(order, ["hostname", "user", "group", "user", "user"]);
        assert!(system.children_named("user").all(|user| user.child("user").is_none()));
        assert!(system.attr("version").is_none());
        let last = system.children_named("user").last().unwrap();
        assert_eq!(last.attr("uuid"), Some(uuid.as_str()));
        // A second bind reads back exactly what was written.
        let again = model.bind(&document);
        assert_eq!(model.array(&again, "user").unwrap().len(), 3);
    }

    #[test]
    fn legacy_mapper_at_the_root_creates_its_nodes_when_missing() {
        let model = Model::parse(
            r#"<model><mount>/ca+</mount><items><ca type="ArrayField"><descr type="TextField"/><refid type="TextField"/></ca></items></model>"#,
        )
        .unwrap();
        let mut document = Document::parse("<opnsense><system/><cert><refid>c1</refid></cert></opnsense>").unwrap();
        let mut bound = model.bind(&document);
        assert!(model.array(&bound, "ca").unwrap().is_empty());
        let (uuid, children) = model.new_item("ca").unwrap();
        model.replace_items(&mut bound, "ca", vec![ArrayItem { uuid, children }]).unwrap();
        model.write(&mut document, &bound);
        let order: Vec<&str> = document.root.element_children().map(|element| element.name.as_str()).collect();
        assert_eq!(order, ["system", "cert", "ca"]);

        let nested = Model::parse(
            r#"<model><mount>/gateways/gateway_group+</mount><items><gateway_group type="ArrayField"><name type="TextField"/></gateway_group></items></model>"#,
        )
        .unwrap();
        let mut document = Document::parse("<opnsense><system/></opnsense>").unwrap();
        let mut bound = nested.bind(&document);
        let (uuid, children) = nested.new_item("gateway_group").unwrap();
        nested.replace_items(&mut bound, "gateway_group", vec![ArrayItem { uuid, children }]).unwrap();
        nested.write(&mut document, &bound);
        let gateways = document.root.child("gateways").unwrap();
        assert_eq!(gateways.children_named("gateway_group").count(), 1);
        assert!(gateways.child("gateway_group").unwrap().child("gateway_group").is_none());
    }

    #[test]
    fn gateway_group_tiers_move_into_item_fields() {
        let model = Model::parse(
            r#"<model><mount>//gateways</mount><items>
            <gateway_group type="ArrayField">
                <name type="TextField"/>
                <item2 type="TextField"/>
                <item3 type="TextField"/>
                <item type=".\GatewayGroupItemField"/>
                <trigger type="TextField"/>
            </gateway_group>
            </items></model>"#,
        )
        .unwrap();
        let document = Document::parse(
            r#"<opnsense><gateways>
            <gateway_group uuid="11111111-1111-4111-8111-111111111111">
                <name>LAB</name>
                <item>WAN_GW|1</item>
                <item>WAN_GW2|2,WAN_GW3|2</item>
                <item>LATE|6</item>
                <trigger>down</trigger>
            </gateway_group>
            </gateways></opnsense>"#,
        )
        .unwrap();
        let bound = model.bind(&document);
        let items = model.array(&bound, "gateway_group").unwrap();
        let row = &items[0].children;
        let leaf = |name: &str| {
            row.iter().find_map(|(key, value)| match value {
                NodeValue::Leaf(text) if key == name => Some(text.as_str()),
                _ => None,
            })
        };
        assert_eq!(leaf("item"), Some("WAN_GW"));
        assert_eq!(leaf("item2"), Some("WAN_GW2,WAN_GW3"));
        assert_eq!(leaf("name"), Some("LAB"));
        assert_eq!(leaf("trigger"), Some("down"));
    }

    #[test]
    fn schedule_names_refuse_an_unknown_schedule() {
        let model = Model::parse(
            r#"<model><mount>/rule</mount><items>
            <sched type=".\ScheduleField"/>
            </items></model>"#,
        )
        .unwrap();
        let missing = Document::parse(
            r#"<opnsense><schedules><schedule><name>Office</name></schedule></schedules><rule><sched>missing</sched></rule></opnsense>"#,
        )
        .unwrap();
        let bound = model.bind(&missing);
        let issues = model.validate_with(&bound, &crate::catalog::Catalog::from_document(&missing));
        assert!(
            issues.iter().any(|issue| issue.message.contains("missing")),
            "{issues:?}"
        );
        let listed = Document::parse(
            r#"<opnsense><schedules><schedule><name>Office</name></schedule></schedules><rule><sched>Office</sched></rule></opnsense>"#,
        )
        .unwrap();
        let bound = model.bind(&listed);
        assert!(
            model
                .validate_with(&bound, &crate::catalog::Catalog::from_document(&listed))
                .is_empty()
        );
        assert!(model.validate(&bound).is_empty());
    }

    #[test]
    fn wlan_adapter_names_come_from_the_fixture() {
        let model = Model::parse(
            r#"<model><mount>//sample</mount><items>
            <if type="JsonKeyValueStoreField">
                <Required>Y</Required>
                <ConfigdPopulateAct>interface list wlan-adapters</ConfigdPopulateAct>
            </if>
            <other type="JsonKeyValueStoreField">
                <ConfigdPopulateAct>not a known action</ConfigdPopulateAct>
            </other>
            </items></model>"#,
        )
        .unwrap();
        let document = Document::parse("<opnsense/>").unwrap();
        let mut bound = model.bind(&document);
        let nodes = &mut bound.nodes;
        // Apply through validate_with so membership uses the fixture.
        let catalog = crate::catalog::Catalog::default();
        let _ = catalog;
        let known = model.items.iter().find(|node| node.name == "if").unwrap();
        let NodeKind::Leaf(spec) = &known.kind else { panic!("leaf") };
        let accepted = spec.validate_in("if", "if", "iwm0", Scope { schema: &model.items, siblings: nodes, array_items: None }, &crate::catalog::Catalog::default());
        assert!(accepted.is_empty(), "act={} {accepted:?}", spec.rules.populate_act);
        let refused = spec.validate_in("if", "if", "nope", Scope { schema: &model.items, siblings: nodes, array_items: None }, &crate::catalog::Catalog::default());
        assert!(refused.iter().any(|issue| issue.message.contains("not in list")), "{refused:?}");
        let other = model.items.iter().find(|node| node.name == "other").unwrap();
        let NodeKind::Leaf(other) = &other.kind else { panic!("leaf") };
        assert!(other.validate_in("other", "other", "nope", Scope { schema: &model.items, siblings: nodes, array_items: None }, &crate::catalog::Catalog::default()).is_empty());
    }

    fn cron() -> Model {
        Model::parse(include_str!("../../../fixtures/Cron.xml")).expect("cron model")
    }

    fn sample() -> Document {
        Document::parse(include_str!("../../../fixtures/config.xml")).expect("config")
    }

    #[test]
    fn cron_masks_compile_and_jobs_round_trip() {
        let model = cron();
        assert_eq!(model.mount, "//OPNsense/cron");
        let mut unsupported = 0;
        let mut known = BTreeMap::new();
        let mut opaque = BTreeMap::new();
        model.count_types(&mut known, &mut opaque, &mut unsupported);
        assert_eq!(unsupported, 0, "cron masks should compile");
        assert!(!opaque.contains_key("ConfigdActionsField"));
        assert_eq!(known.get("ConfigdActionsField"), Some(&1));

        let document = sample();
        let bound = model.bind(&document);
        let jobs = model.array(&bound, "jobs.job").unwrap();
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].uuid, "11111111-1111-4111-8111-111111111111");
        let mut rewritten = document.clone();
        model.write(&mut rewritten, &bound);
        let text = rewritten.to_xml().unwrap();
        assert!(text.contains("<hostname>OPNsense</hostname>"));
        assert!(text.contains("Remote backup"));
        assert!(text.contains("version=\"1.0.4\""));
        let again = model.bind(&Document::parse(&text).unwrap());
        assert_eq!(model.array(&again, "jobs.job").unwrap().len(), 2);
    }

    #[test]
    fn minutes_mask_rejects_99_and_accepts_lists() {
        let model = cron();
        let schema = model.item_schema("jobs.job").unwrap();
        let minutes = match &schema
            .iter()
            .find(|node| node.name == "minutes")
            .unwrap()
            .kind
        {
            NodeKind::Leaf(spec) => spec,
            _ => panic!("minutes"),
        };
        assert!(minutes
            .validate("minutes", "99")
            .iter()
            .any(|issue| issue.message.contains("0 and 59")));
        assert!(minutes.validate("minutes", "1,10,20,30").is_empty());
        assert!(minutes.validate("minutes", "*/15").is_empty());
        assert!(minutes.validate("minutes", "*").is_empty());
    }

    #[test]
    fn invalid_job_does_not_persist_and_hostname_survives() {
        let model = cron();
        let mut document = sample();
        let mut bound = model.bind(&document);
        let (uuid, mut children) = model.new_item("jobs.job").unwrap();
        let mut map = Map::new();
        map.insert("minutes".into(), Value::String("99".into()));
        map.insert("description".into(), Value::String("nope".into()));
        map.insert(
            "command".into(),
            Value::String("system remote backup".into()),
        );
        Model::apply_map(model.item_schema("jobs.job").unwrap(), &mut children, &map).unwrap();
        let mut items = model.array(&bound, "jobs.job").unwrap().clone();
        items.push(ArrayItem { uuid, children });
        model.replace_items(&mut bound, "jobs.job", items).unwrap();
        let issues = model.validate(&bound);
        assert!(issues
            .iter()
            .any(|issue| issue.reference.ends_with(".minutes")));
        let original = model.bind(&document);
        model.write(&mut document, &original);
        let text = document.to_xml().unwrap();
        assert!(!text.contains("nope"));
        assert!(text.contains("<hostname>OPNsense</hostname>"));
    }

    #[test]
    fn core_models_keep_nested_integer_fields() {
        let dir = std::path::Path::new("/tmp/opnsense-core/src/opnsense/mvc/app/models");
        if !dir.exists() {
            return;
        }
        let coverage = coverage_dir(dir);
        assert!(coverage.failed.is_empty(), "{:?}", coverage.failed);
        assert_eq!(coverage.parsed, 61);
        assert_eq!(coverage.known.get("IntegerField").copied(), Some(218));
        assert_eq!(coverage.known.get(".\\ServerField").copied(), Some(1));
        assert!(!coverage.opaque.contains_key(".\\ServerField"));
        assert!(!coverage.opaque.contains_key("HostnameField"));
        assert!(!coverage.opaque.contains_key("NetworkField"));
        assert!(!coverage.opaque.contains_key("ProtocolField"));
        assert!(coverage.known.contains_key("HostnameField"));
        assert_eq!(coverage.known.get("CSVListField").copied(), Some(8));
        assert_eq!(coverage.known.get("CountryField").copied(), Some(2));
        assert_eq!(coverage.known.get("IPPortField").copied(), Some(4));
        assert_eq!(coverage.known.get("JsonField").copied(), Some(2));
        assert_eq!(coverage.known.get("JsonAuditField").copied(), Some(6));
        assert_eq!(coverage.known.get("UpdateOnlyTextField").copied(), Some(1));
        assert_eq!(coverage.known.get("AutoNumberField").copied(), Some(8));
        assert_eq!(coverage.known.get("LegacyLinkField").copied(), Some(1));
        assert_eq!(coverage.known.get("InterfaceField").copied(), Some(33));
        assert_eq!(coverage.known.get("ModelRelationField").copied(), Some(41));
        assert_eq!(coverage.known.get("CertificateField").copied(), Some(12));
        assert_eq!(
            coverage.known.get("JsonKeyValueStoreField").copied(),
            Some(27)
        );
        assert_eq!(coverage.known.get("NetworkAliasField").copied(), Some(8));
        assert_eq!(
            coverage.known.get("AuthenticationServerField").copied(),
            Some(4)
        );
        assert_eq!(coverage.known.get("AuthGroupField").copied(), Some(4));
        assert_eq!(coverage.known.get("VirtualIPField").copied(), Some(3));
        assert!(!coverage.opaque.contains_key("CountryField"));
        assert!(!coverage.opaque.contains_key("InterfaceField"));
        assert!(!coverage.opaque.contains_key("ModelRelationField"));
    }

    #[test]
    fn empty_mount_binds_defaults() {
        let model = cron();
        let document =
            Document::parse("<opnsense><system><hostname>box</hostname></system></opnsense>")
                .unwrap();
        let bound = model.bind(&document);
        assert!(model.array(&bound, "jobs.job").unwrap().is_empty());
        let mut document = document;
        model.write(&mut document, &bound);
        let text = document.to_xml().unwrap();
        assert!(text.contains("<hostname>box</hostname>"));
        assert!(text.contains("<cron"));
    }

    fn leaf_named<'a>(model: &'a Model, name: &str) -> &'a FieldSpec {
        match &model
            .items
            .iter()
            .find(|node| node.name == name)
            .unwrap()
            .kind
        {
            NodeKind::Leaf(spec) => spec,
            other => panic!("{name} is {other:?}"),
        }
    }

    #[test]
    fn pure_field_types_accept_the_php_examples() {
        let model = Model::parse(
            r#"<model>
            <mount>//OPNsense/sample</mount>
            <items>
                <email type="EmailField"/>
                <host type="HostnameField">
                    <IpAllowed>N</IpAllowed>
                    <FqdnWildcardAllowed>Y</FqdnWildcardAllowed>
                </host>
                <port type="PortField">
                    <EnableWellKnown>Y</EnableWellKnown>
                    <EnableRanges>Y</EnableRanges>
                    <EnableAlias>Y</EnableAlias>
                </port>
                <net type="NetworkField"><Strict>Y</Strict></net>
                <url type="UrlField"/>
                <mac type="MacAddressField"><AsList>Y</AsList></mac>
                <num type="NumericField">
                    <MinimumValue>0</MinimumValue>
                    <MaximumValue>1.5</MaximumValue>
                </num>
                <b64 type="Base64Field"/>
                <csv type="CSVListField">
                    <Mask>/^[a-z]+$/</Mask>
                    <MaskPerItem>Y</MaskPerItem>
                </csv>
                <proto type="ProtocolField">
                    <Required>Y</Required>
                    <Default>any</Default>
                    <AddOptions><opt1 value="TCP/UDP">TCP/UDP</opt1></AddOptions>
                </proto>
            </items>
        </model>"#,
        )
        .unwrap();

        let email = leaf_named(&model, "email");
        assert!(email.validate("email", "A@B.CO").is_empty());
        assert!(email
            .validate("email", "a@b")
            .iter()
            .any(|issue| issue.message.contains("Email")));

        let host = leaf_named(&model, "host");
        assert!(host.validate("host", " *.Example.COM ").is_empty());
        assert_eq!(host.normalize(" *.Example.COM "), "*.Example.COM");
        assert!(host
            .validate("host", "1.2.3.4")
            .iter()
            .any(|issue| issue.message.contains("1.2.3.4")));

        let port = leaf_named(&model, "port");
        assert!(port.rules.enable_alias);
        assert!(port.validate("port", " HTTP ").is_empty());
        assert_eq!(port.normalize(" HTTP "), "http");
        assert!(port.validate("port", "80-90").is_empty());
        assert!(!port.validate("port", "0").is_empty());
        assert!(!port.validate("port", "80-80").is_empty());
        assert!(!port.validate("port", "web").is_empty());

        let net = leaf_named(&model, "net");
        assert!(net.validate("net", " ANY ").is_empty());
        assert_eq!(net.normalize(" ANY "), "any");
        assert!(net.validate("net", "192.168.1.0/24").is_empty());
        assert!(!net.validate("net", "192.168.1.1/24").is_empty());
        assert!(net.validate("net", "2001:DB8::/32").is_empty());

        assert!(leaf_named(&model, "url")
            .validate("url", "https://example.com/a")
            .is_empty());
        assert!(!leaf_named(&model, "url")
            .validate("url", "example.com")
            .is_empty());

        let mac = leaf_named(&model, "mac");
        assert!(mac
            .validate("mac", "aa:bb:cc:dd:ee:ff,aabb.ccdd.eeff")
            .is_empty());
        assert!(!mac.validate("mac", "aa:bb:cc:dd:ee").is_empty());

        let num = leaf_named(&model, "num");
        assert!(num.validate("num", "1.5").is_empty());
        assert!(num.validate("num", ".5").is_empty());
        assert!(!num.validate("num", "1.6").is_empty());

        assert!(leaf_named(&model, "b64")
            .validate("b64", "YQ==\n")
            .is_empty());
        assert!(!leaf_named(&model, "b64").validate("b64", "!!!!").is_empty());

        let csv = leaf_named(&model, "csv");
        assert!(csv.validate("csv", "ab,cd").is_empty());
        assert!(csv
            .validate("csv", "ab,c d")
            .iter()
            .any(|issue| issue.message.contains("\"c d\" is invalid")));

        let proto = leaf_named(&model, "proto");
        assert_eq!(proto.normalize("tcp"), "TCP");
        assert_eq!(proto.normalize("ANY"), "any");
        assert!(proto.validate("proto", "tcp").is_empty());
        assert!(proto.validate("proto", "TCP/UDP").is_empty());
        assert!(proto.validate("proto", "any").is_empty());
        assert!(proto
            .validate("proto", "")
            .iter()
            .any(|issue| { issue.message.contains("required") }));
        assert!(!proto.validate("proto", "not-a-protocol").is_empty());
    }

    fn messages(model: &Model, config: &str) -> Vec<Issue> {
        let document = Document::parse(config).unwrap();
        model.validate(&model.bind(&document))
    }

    fn has(issues: &[Issue], reference_suffix: &str, message_part: &str) -> bool {
        issues.iter().any(|issue| {
            issue.reference.ends_with(reference_suffix) && issue.message.contains(message_part)
        })
    }

    #[test]
    fn constraints_follow_the_php_empty_and_sibling_rules() {
        let model = Model::parse(
            r#"<model>
            <mount>//OPNsense/sample</mount>
            <items>
                <left type="TextField">
                    <Constraints>
                        <check001>
                            <type>DependConstraint</type>
                            <addFields><field1>right</field1></addFields>
                        </check001>
                    </Constraints>
                </left>
                <right type="TextField"/>
                <flag type="TextField">
                    <Constraints>
                        <check001>
                            <ValidationMessage>flag unset</ValidationMessage>
                            <type>SetConstraint</type>
                            <addFields><field1>right</field1></addFields>
                        </check001>
                    </Constraints>
                </flag>
                <one type="TextField">
                    <Constraints>
                        <check001>
                            <ValidationMessage>all or none</ValidationMessage>
                            <type>AllOrNoneConstraint</type>
                            <addFields><field1>two</field1></addFields>
                        </check001>
                    </Constraints>
                </one>
                <two type="TextField"/>
                <sel type="TextField">
                    <Constraints>
                        <check001>
                            <ValidationMessage>pick one</ValidationMessage>
                            <type>SingleSelectConstraint</type>
                            <isRequired>Y</isRequired>
                            <addFields><field1>other</field1></addFields>
                        </check001>
                    </Constraints>
                </sel>
                <other type="TextField"/>
                <track type="TextField">
                    <Constraints>
                        <check001>
                            <ValidationMessage>need iface</ValidationMessage>
                            <type>SetIfConstraint</type>
                            <field>kind</field>
                            <check>dynipv6host</check>
                        </check001>
                    </Constraints>
                </track>
                <kind type="TextField">
                    <Constraints>
                        <check001><reference>track.check001</reference></check001>
                        <check002><reference>missing.check001</reference></check002>
                    </Constraints>
                </kind>
                <hop type="TextField">
                    <Constraints>
                        <check001><reference>kind.check001</reference></check001>
                    </Constraints>
                </hop>
                <low type="TextField">
                    <Constraints>
                        <ValidationMessage>too high</ValidationMessage>
                        <type>ComparedToFieldConstraint</type>
                        <field>high</field>
                        <operator>lt</operator>
                    </Constraints>
                </low>
                <high type="TextField"/>
                <weird type="TextField">
                    <Constraints>
                        <ValidationMessage>bad op</ValidationMessage>
                        <type>ComparedToFieldConstraint</type>
                        <field>high</field>
                        <operator>nope</operator>
                    </Constraints>
                </weird>
                <rows>
                    <row type="ArrayField">
                        <name type="TextField">
                            <Constraints>
                                <check001>
                                    <ValidationMessage>dup name</ValidationMessage>
                                    <type>UniqueConstraint</type>
                                </check001>
                            </Constraints>
                        </name>
                        <code type="TextField">
                            <Constraints>
                                <check001>
                                    <type>UniqueConstraint</type>
                                    <caseInsensitive>Y</caseInsensitive>
                                    <addFields><field1>name</field1></addFields>
                                </check001>
                            </Constraints>
                        </code>
                        <nested>
                            <inner type="TextField">
                                <Constraints>
                                    <check001>
                                        <ValidationMessage>nested dup</ValidationMessage>
                                        <type>UniqueConstraint</type>
                                    </check001>
                                </Constraints>
                            </inner>
                        </nested>
                    </row>
                </rows>
                <mystery type="TextField">
                    <Constraints>
                        <check001><type>NotARealConstraint</type></check001>
                    </Constraints>
                </mystery>
            </items>
        </model>"#,
        )
        .unwrap();

        let base = r#"<opnsense><OPNsense><sample>
            <left>0</left><right>set</right><flag>0</flag>
            <one>1</one><two></two>
            <sel></sel><other></other>
            <track>0</track><kind>dynipv6host</kind><hop>x</hop>
            <low>10</low><high>5</high><weird>10</weird>
            <rows>
                <row uuid="11111111-1111-4111-8111-111111111111">
                    <name>Same</name><code>A</code><nested><inner>x</inner></nested>
                </row>
                <row uuid="22222222-2222-4222-8222-222222222222">
                    <name>same</name><code>a</code><nested><inner>x</inner></nested>
                </row>
            </rows>
            <mystery>ok</mystery>
        </sample></OPNsense></opnsense>"#;
        let issues = messages(&model, base);
        assert!(has(&issues, "left", "DependConstraint"), "{issues:?}");
        assert!(!has(&issues, "flag", "flag unset"), "{issues:?}");
        assert!(has(&issues, "one", "all or none"), "{issues:?}");
        assert!(has(&issues, "sel", "pick one"), "{issues:?}");
        assert!(has(&issues, "track", "need iface"), "{issues:?}");
        assert!(has(&issues, "kind", "need iface"), "{issues:?}");
        assert!(
            !issues.iter().any(|issue| issue.reference.ends_with("hop")),
            "{issues:?}"
        );
        assert!(has(&issues, "low", "too high"), "{issues:?}");
        assert!(has(&issues, "weird", "bad op"), "{issues:?}");
        assert!(
            !issues
                .iter()
                .any(|issue| issue.reference.ends_with(".name")),
            "{issues:?}"
        );
        assert!(has(&issues, "code", "UniqueConstraint"), "{issues:?}");
        assert!(!has(&issues, "inner", "nested dup"), "{issues:?}");
        assert!(
            !issues
                .iter()
                .any(|issue| issue.reference.ends_with("mystery")),
            "{issues:?}"
        );

        let clear = messages(
            &model,
            r#"<opnsense><OPNsense><sample>
                <left></left><right></right><flag></flag>
                <one></one><two></two>
                <sel>1</sel><other></other>
                <track>lan</track><kind>dynipv6host</kind>
                <low>1</low><high>5</high><weird></weird>
                <rows>
                    <row uuid="11111111-1111-4111-8111-111111111111">
                        <name>a</name><code></code><nested><inner>x</inner></nested>
                    </row>
                    <row uuid="22222222-2222-4222-8222-222222222222">
                        <name>b</name><code></code><nested><inner>x</inner></nested>
                    </row>
                </rows>
            </sample></OPNsense></opnsense>"#,
        );
        assert!(clear.is_empty(), "{clear:?}");

        let unset = messages(
            &model,
            r#"<opnsense><OPNsense><sample>
                <left>1</left><right>set</right>
                <flag></flag><right>set</right>
                <one>1</one><two>1</two>
                <sel>1</sel><other>1</other>
                <low></low><high>5</high>
                <rows>
                    <row uuid="11111111-1111-4111-8111-111111111111"><name>a</name><code>A</code></row>
                    <row uuid="22222222-2222-4222-8222-222222222222"><name>a</name><code>B</code></row>
                </rows>
            </sample></OPNsense></opnsense>"#,
        );
        assert!(!has(&unset, "left", "DependConstraint"), "{unset:?}");
        assert!(has(&unset, "flag", "flag unset"), "{unset:?}");
        assert!(has(&unset, "sel", "pick one"), "{unset:?}");
        assert!(has(&unset, ".name", "dup name"), "{unset:?}");
        assert!(
            !unset.iter().any(|issue| issue.reference.ends_with("low")),
            "{unset:?}"
        );
    }

    #[test]
    fn standard_leaves_cover_country_json_secrets_and_ids() {
        let model = Model::parse(
            r#"<model>
            <mount>//OPNsense/sample</mount>
            <items>
                <country type="CountryField"/>
                <inverse type="CountryField"><AddInverted>Y</AddInverted></inverse>
                <target type="IPPortField"><AsList>Y</AsList></target>
                <share type="IPPortField"><PortOptional>Y</PortOptional></share>
                <proxy type="IPPortField"><HostnameAllowed>Y</HostnameAllowed></proxy>
                <v4 type="IPPortField"><AddressFamily>ipv4</AddressFamily></v4>
                <blob type="JsonField"/>
                <password type="UpdateOnlyTextField"/>
                <id type="UniqueIdField"/>
                <enabled type="LegacyLinkField"><Source>ipsec.enable</Source></enabled>
                <rows>
                    <row type="ArrayField">
                        <n type="AutoNumberField">
                            <MinimumValue>1</MinimumValue>
                            <MaximumValue>3</MaximumValue>
                        </n>
                        <token type="UniqueIdField"/>
                    </row>
                </rows>
            </items>
        </model>"#,
        )
        .unwrap();

        let country = leaf_named(&model, "country");
        assert!(country.validate("country", "NL").is_empty());
        assert_eq!(
            country.validate("country", "ZZ")[0].message,
            "Option [] not in list."
        );
        assert!(!country.validate("country", "NL,DE").is_empty());
        assert!(leaf_named(&model, "inverse")
            .validate("inverse", "!NL")
            .is_empty());

        let target = leaf_named(&model, "target");
        assert!(target.validate("target", " 1.2.3.4:80 ").is_empty());
        assert_eq!(target.normalize(" 1.2.3.4:80 "), "1.2.3.4:80");
        assert!(target.validate("target", "1.2.3.4:80,[::1]:443").is_empty());
        assert!(target
            .validate("target", "::1")
            .iter()
            .any(|issue| issue.message.contains("::1")));
        assert!(leaf_named(&model, "share")
            .validate("share", "::1")
            .is_empty());
        assert!(leaf_named(&model, "proxy")
            .validate("proxy", "example.com:80")
            .is_empty());
        assert!(!leaf_named(&model, "v4")
            .validate("v4", "[::1]:80")
            .is_empty());
        assert!(leaf_named(&model, "blob")
            .validate("blob", "e30=")
            .is_empty());
        assert!(leaf_named(&model, "blob")
            .validate("blob", "YQ==")
            .iter()
            .any(|issue| issue.message.contains("JSON")));

        let document = Document::parse(
            r#"<opnsense>
                <ipsec><enable>on</enable></ipsec>
                <OPNsense><sample>
                    <password>secret</password>
                    <id>kept</id>
                    <enabled>nope</enabled>
                    <rows>
                        <row uuid="11111111-1111-4111-8111-111111111111"><n>1</n></row>
                        <row uuid="22222222-2222-4222-8222-222222222222"><n></n></row>
                        <row uuid="33333333-3333-4333-8333-333333333333"><n>4</n></row>
                    </rows>
                </sample></OPNsense>
            </opnsense>"#,
        )
        .unwrap();
        let mut bound = model.bind(&document);
        assert_eq!(
            Model::present_item(&model.items, &bound.nodes)["password"],
            Value::String(String::new())
        );
        assert_eq!(
            Model::item_to_json(&bound.nodes)["password"],
            Value::String("secret".into())
        );
        assert_eq!(
            Model::item_to_json(&bound.nodes)["enabled"],
            Value::String("on".into())
        );
        let id = match &bound.nodes.iter().find(|(name, _)| name == "id").unwrap().1 {
            NodeValue::Leaf(text) => text.clone(),
            _ => panic!("id"),
        };
        assert_eq!(id, "kept");
        let mut map = Map::new();
        map.insert("password".into(), Value::String(String::new()));
        map.insert("id".into(), Value::String("other".into()));
        map.insert("enabled".into(), Value::String("off".into()));
        Model::apply_map(&model.items, &mut bound.nodes, &map).unwrap();
        assert_eq!(
            Model::item_to_json(&bound.nodes)["password"],
            Value::String("secret".into())
        );
        assert_eq!(
            Model::item_to_json(&bound.nodes)["id"],
            Value::String("kept".into())
        );
        assert_eq!(
            Model::item_to_json(&bound.nodes)["enabled"],
            Value::String("on".into())
        );
        model.fill_auto_numbers(&mut bound);
        let rows = model.array(&bound, "rows.row").unwrap();
        let numbers: Vec<&str> = rows
            .iter()
            .map(|item| match &item.children[0].1 {
                NodeValue::Leaf(text) => text.as_str(),
                _ => "",
            })
            .collect();
        assert_eq!(numbers, ["1", "2", "4"]);
        let mut written = document.clone();
        model.write(&mut written, &bound);
        let text = written.to_xml().unwrap();
        assert!(text.contains("<enable>on</enable>"), "{text}");
        assert!(text.contains("<password>secret</password>"), "{text}");
        assert!(!text.contains("<enabled>on</enabled>"), "{text}");
        assert!(!text.contains("<enabled>nope</enabled>"), "{text}");

        let (_, first) = model.new_item("rows.row").unwrap();
        let (_, second) = model.new_item("rows.row").unwrap();
        let token = |nodes: &[(String, NodeValue)]| match &nodes
            .iter()
            .find(|(name, _)| name == "token")
            .unwrap()
            .1
        {
            NodeValue::Leaf(text) => text.clone(),
            _ => panic!("token"),
        };
        let first_token = token(&first);
        let second_token = token(&second);
        assert!(!first_token.is_empty());
        assert_ne!(first_token, second_token);
    }

    #[test]
    fn catalog_fields_use_config_and_skip_when_unloaded() {
        let model = Model::parse(
            r#"<model>
            <mount>//OPNsense/sample</mount>
            <items>
                <iface type="InterfaceField">
                    <filters><enable>/^(?!0).*$/</enable></filters>
                </iface>
                <dyn type="InterfaceField"><AllowDynamic>Y</AllowDynamic></dyn>
                <parent type="InterfaceField"><AddParentDevices>Y</AddParentDevices></parent>
                <cert type="CertificateField"/>
                <ca type="CertificateField"><type>ca</type></ca>
                <group type="AuthGroupField"/>
                <vip type="VirtualIPField"><type>carp</type></vip>
                <vipid type="VirtualIPField"><type>carp</type><key>mvc</key></vipid>
                <net type="NetworkAliasField"/>
                <port type="PortField"><EnableAlias>Y</EnableAlias></port>
                <auth type="AuthenticationServerField">
                    <filters><type>/^local$/</type></filters>
                </auth>
                <link type="ModelRelationField">
                    <Model>
                        <categories>
                            <source>Sample.Category</source>
                            <items>categories.category</items>
                            <display>name</display>
                        </categories>
                    </Model>
                </link>
                <store type="JsonKeyValueStoreField">
                    <SourceFile>/tmp/opn-json-store.json</SourceFile>
                </store>
            </items>
        </model>"#,
        )
        .unwrap();
        let document = Document::parse(
            r#"<opnsense>
                <interfaces>
                    <lan><if>em0</if><enable>1</enable><descr>LAN</descr></lan>
                    <opt1><if>em1</if><enable>1</enable><internal_dynamic>1</internal_dynamic></opt1>
                    <wan><if>em2</if><enable>0</enable></wan>
                </interfaces>
                <laggs><lagg><laggif>lagg0</laggif><members>em3</members></lagg></laggs>
                <cert><refid>cert1</refid><descr>Server</descr></cert>
                <ca><refid>ca1</refid><descr>Root</descr></ca>
                <ca><refid>ocsp1</refid><descr>OCSP</descr><x509_extensions>ocsp</x509_extensions></ca>
                <system>
                    <group><gid>1999</gid><name>admins</name></group>
                    <authserver><name>Local</name><type>local</type></authserver>
                    <authserver><name>LDAP</name><type>ldap</type></authserver>
                </system>
                <virtualip>
                    <vip uuid="vip-1"><mode>carp</mode><subnet>10.0.0.1/24</subnet><interface>lan</interface><vhid>1</vhid></vip>
                    <vip uuid="vip-2"><mode>ipalias</mode><subnet>10.0.0.2/32</subnet></vip>
                </virtualip>
                <aliases>
                    <alias><name>webports</name><type>port</type></alias>
                    <alias><name>servers</name><type>host</type></alias>
                </aliases>
                <OPNsense><sample>
                    <iface>lan</iface>
                </sample></OPNsense>
            </opnsense>"#,
        )
        .unwrap();
        let bound = model.bind(&document);
        assert!(model
            .validate(&bound)
            .iter()
            .all(|issue| issue.reference != "iface"));
        let catalog = crate::catalog::Catalog::from_document(&document);
        let issues = model.validate_with(&bound, &catalog);
        assert!(
            !issues.iter().any(|issue| issue.reference == "iface"),
            "{issues:?}"
        );

        let iface = leaf_named(&model, "iface");
        let dyn_field = leaf_named(&model, "dyn");
        let parent = leaf_named(&model, "parent");
        let mut nodes = bound.nodes.clone();
        let check =
            |spec: &FieldSpec, name: &str, value: &str, nodes: &mut Vec<(String, NodeValue)>| {
                if let Some(slot) = nodes.iter_mut().find(|(field, _)| field == name) {
                    slot.1 = NodeValue::Leaf(value.into());
                }
                spec.validate_in(name, name, value, Scope { schema: &model.items, siblings: nodes, array_items: None }, &catalog)
            };
        assert!(check(iface, "iface", "lan", &mut nodes).is_empty());
        assert!(!check(iface, "iface", "opt1", &mut nodes).is_empty());
        assert!(!check(iface, "iface", "wan", &mut nodes).is_empty());
        assert!(check(dyn_field, "dyn", "opt1", &mut nodes).is_empty());
        assert!(check(parent, "parent", "em3", &mut nodes).is_empty());
        assert!(check(leaf_named(&model, "cert"), "cert", "cert1", &mut nodes).is_empty());
        assert!(!check(leaf_named(&model, "cert"), "cert", "ca1", &mut nodes).is_empty());
        assert!(check(leaf_named(&model, "ca"), "ca", "ca1", &mut nodes).is_empty());
        assert!(!check(leaf_named(&model, "ca"), "ca", "ocsp1", &mut nodes).is_empty());
        assert!(check(leaf_named(&model, "group"), "group", "1999", &mut nodes).is_empty());
        assert!(check(leaf_named(&model, "vip"), "vip", "10.0.0.1/24", &mut nodes).is_empty());
        assert!(!check(leaf_named(&model, "vip"), "vip", "10.0.0.2/32", &mut nodes).is_empty());
        assert!(check(leaf_named(&model, "vipid"), "vipid", "vip-1", &mut nodes).is_empty());
        assert!(check(leaf_named(&model, "net"), "net", "any", &mut nodes).is_empty());
        assert!(check(leaf_named(&model, "net"), "net", "(self)", &mut nodes).is_empty());
        assert!(check(leaf_named(&model, "net"), "net", "10.1.1.1", &mut nodes).is_empty());
        assert!(check(leaf_named(&model, "net"), "net", "10.1.1.0/24", &mut nodes).is_empty());
        assert!(check(leaf_named(&model, "net"), "net", "lan", &mut nodes).is_empty());
        assert!(check(leaf_named(&model, "net"), "net", "lanip", &mut nodes).is_empty());
        assert!(check(leaf_named(&model, "net"), "net", "servers", &mut nodes).is_empty());
        assert!(!check(leaf_named(&model, "net"), "net", "webports", &mut nodes).is_empty());
        assert!(check(leaf_named(&model, "port"), "port", "webports", &mut nodes).is_empty());
        assert!(!check(leaf_named(&model, "port"), "port", "servers", &mut nodes).is_empty());
        assert!(check(leaf_named(&model, "auth"), "auth", "Local", &mut nodes).is_empty());
        assert!(!check(leaf_named(&model, "auth"), "auth", "LDAP", &mut nodes).is_empty());

        let unloaded = crate::catalog::Catalog::default();
        assert!(iface
            .validate_in("iface", "iface", "not-an-iface", Scope { schema: &model.items, siblings: &nodes, array_items: None }, &unloaded)
            .is_empty());

        let dir = std::env::temp_dir().join(format!("opn-rel-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Sample")).unwrap();
        std::fs::write(
            dir.join("Sample/Category.xml"),
            r#"<model><mount>//OPNsense/samplecat</mount><items>
                <categories><category type="ArrayField"><name type="TextField"/></category></categories>
            </items></model>"#,
        )
        .unwrap();
        let mut with_relations = catalog.clone();
        let relation_doc = Document::parse(
            r#"<opnsense><OPNsense><samplecat>
                <categories>
                    <category uuid="cat-1"><name>Web</name></category>
                </categories>
            </samplecat></OPNsense></opnsense>"#,
        )
        .unwrap();
        with_relations.load_relations(&dir, &relation_doc);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(leaf_named(&model, "link")
            .validate_in("link", "link", "cat-1", Scope { schema: &model.items, siblings: &nodes, array_items: None }, &with_relations)
            .is_empty());
        assert!(!leaf_named(&model, "link")
            .validate_in("link", "link", "missing", Scope { schema: &model.items, siblings: &nodes, array_items: None }, &with_relations)
            .is_empty());

        let store_path = std::path::Path::new("/tmp/opn-json-store.json");
        std::fs::write(store_path, r#"{"Group":{"alpha":"Alpha","beta":"Beta"}}"#).unwrap();
        assert!(leaf_named(&model, "store")
            .validate_in("store", "store", "alpha", Scope { schema: &model.items, siblings: &nodes, array_items: None }, &catalog)
            .is_empty());
        assert!(!leaf_named(&model, "store")
            .validate_in("store", "store", "nope", Scope { schema: &model.items, siblings: &nodes, array_items: None }, &catalog)
            .is_empty());
        let _ = std::fs::remove_file(store_path);
    }
}
