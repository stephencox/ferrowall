//! What `BaseField::getNodes()` and `UIModelGrid` print for a model item.
//!
//! The model engine keeps every leaf as text. PHP prints list fields
//! (`BaseListField`, `AsList` set fields) as `{key: {value, selected}}` maps
//! and grid rows carry `%field` descriptions. Both need the field options,
//! which this module reads from the model XML itself: `OptionValues`,
//! `BlankDesc`, `Multiple`, certificate/group/relation sources, and the VPN
//! field classes (`CharonLogLevelField`, `IPsecProposalField`, ...).

use std::cell::RefCell;
use std::collections::HashMap;

use opn_model::{ArrayItem, Bound, Document, Element, Model, NodeValue};

use super::php::{natcasesort, J};

#[derive(Debug, Clone)]
pub struct MNode {
    pub name: String,
    pub kind: MKind,
}

#[derive(Debug, Clone)]
pub enum MKind {
    Container(Vec<MNode>),
    Array(Vec<MNode>),
    Leaf(Leaf),
}

#[derive(Debug, Clone, Default)]
pub struct Leaf {
    /// Class name without the `.\` prefix.
    pub type_name: String,
    pub required: bool,
    pub multiple: bool,
    pub blank: Option<String>,
    pub options: Vec<Opt>,
    pub as_list: bool,
    pub separator: String,
    pub cert_type: String,
    pub relations: Vec<Rel>,
    pub sorted: bool,
    pub vip_type: String,
    pub vip_mvc: bool,
    pub filters: Vec<(String, String)>,
    pub phase: String,
}

#[derive(Debug, Clone)]
pub struct Opt {
    pub key: String,
    pub label: Option<String>,
    pub group: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Rel {
    pub source: String,
    pub items: String,
    pub display: Vec<String>,
    pub format: String,
    pub filters: Vec<(String, String)>,
}

/// Where model XML is read from. Tests use the guest's 26.7 VPN models kept
/// in `testdata/vpn/models`, so golden PHP replies stay comparable.
pub fn models_dir() -> std::path::PathBuf {
    if cfg!(test) {
        return std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/vpn/models");
    }
    crate::models_root()
}

pub fn load_model(relative: &str) -> Result<Model, String> {
    Model::load_file(models_dir().join(relative)).map_err(|err| err.to_string())
}

/// Model XML read as field metadata, parallel to `Model::items`.
pub struct Meta {
    pub nodes: Vec<MNode>,
}

impl Meta {
    pub fn load(relative: &str) -> Result<Meta, String> {
        let path = models_dir().join(relative);
        let text = std::fs::read_to_string(&path).map_err(|err| format!("{}: {err}", path.display()))?;
        Meta::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Meta, String> {
        let document = Document::parse(text).map_err(|err| err.to_string())?;
        let items = document.root.child("items").ok_or("model has no items")?;
        let mut nodes: Vec<MNode> = items.element_children().map(parse_node).collect();
        // The XML reader trims text; PHP keeps `BlankDesc` verbatim (" - Use from certificate").
        let raw: Vec<String> = text
            .split("<BlankDesc>")
            .skip(1)
            .filter_map(|rest| rest.split("</BlankDesc>").next())
            .map(str::to_string)
            .collect();
        restore_blanks(&mut nodes, &raw);
        Ok(Meta { nodes })
    }

    /// Children of an array path such as `Instances.Instance`.
    pub fn item(&self, path: &str) -> Option<&[MNode]> {
        let mut nodes: &[MNode] = &self.nodes;
        for step in path.split('.') {
            let node = nodes.iter().find(|node| node.name == step)?;
            nodes = match &node.kind {
                MKind::Container(children) | MKind::Array(children) => children,
                MKind::Leaf(_) => return None,
            };
        }
        Some(nodes)
    }
}

fn restore_blanks(nodes: &mut [MNode], raw: &[String]) {
    for node in nodes {
        match &mut node.kind {
            MKind::Leaf(leaf) => {
                if let Some(blank) = &leaf.blank {
                    if let Some(original) = raw.iter().find(|original| original.trim() == blank) {
                        leaf.blank = Some(original.clone());
                    }
                }
            }
            MKind::Container(children) | MKind::Array(children) => restore_blanks(children, raw),
        }
    }
}

fn is_field(element: &Element) -> bool {
    element.attr("type").is_some()
}

fn parse_node(element: &Element) -> MNode {
    let name = element.name.clone();
    let children: Vec<&Element> = element.element_children().collect();
    let has_fields = children.iter().any(|child| is_field(child));
    if !is_field(element) {
        return MNode { name, kind: MKind::Container(children.into_iter().map(parse_node).collect()) };
    }
    if has_fields {
        return MNode {
            name,
            kind: MKind::Array(children.into_iter().filter(|child| is_field(child) || child.has_element_child()).map(parse_node).collect()),
        };
    }
    MNode { name, kind: MKind::Leaf(parse_leaf(element)) }
}

fn flag(element: &Element, name: &str) -> bool {
    element.child(name).map(|node| node.text().trim().eq_ignore_ascii_case("y")).unwrap_or(false)
}

fn parse_leaf(element: &Element) -> Leaf {
    let type_name = element.attr("type").unwrap_or("").trim_start_matches(".\\").to_string();
    let mut leaf = Leaf {
        type_name,
        required: flag(element, "Required"),
        multiple: flag(element, "Multiple"),
        blank: element.child("BlankDesc").map(|node| node.text()),
        as_list: flag(element, "AsList"),
        separator: element.child("FieldSeparator").map(|node| node.text()).filter(|text| !text.is_empty()).unwrap_or_else(|| ",".into()),
        cert_type: element.child("type").map(|node| node.text().to_lowercase()).unwrap_or_else(|| "cert".into()),
        sorted: flag(element, "Sorted"),
        vip_type: element.child("type").map(|node| node.text()).unwrap_or_else(|| "*".into()),
        vip_mvc: element.child("key").map(|node| node.text().eq_ignore_ascii_case("mvc")).unwrap_or(false),
        phase: element.child("Phase").map(|node| node.text()).unwrap_or_default(),
        ..Leaf::default()
    };
    if let Some(values) = element.child("OptionValues") {
        for option in values.element_children() {
            if option.has_element_child() {
                for sub in option.element_children() {
                    leaf.options.push(Opt {
                        key: sub.attr("value").map(str::to_string).unwrap_or_else(|| sub.name.clone()),
                        label: Some(nonempty(sub.text()).unwrap_or_else(|| option.name.clone())),
                        group: Some(option.name.clone()),
                    });
                }
            } else {
                let key = option.attr("value").map(str::to_string).unwrap_or_else(|| option.name.clone());
                leaf.options.push(Opt { label: Some(nonempty(option.text()).unwrap_or_else(|| key.clone())), key, group: None });
            }
        }
    }
    if let Some(filters) = element.child("filters") {
        leaf.filters = filters.element_children().map(|filter| (filter.name.clone(), filter.text())).collect();
    }
    if let Some(model) = element.child("Model") {
        for source in model.element_children() {
            let text = |name: &str| source.child(name).map(|node| node.text()).unwrap_or_default();
            leaf.relations.push(Rel {
                source: text("source"),
                items: text("items"),
                display: text("display").split(',').map(str::to_string).collect(),
                format: nonempty(text("display_format")).unwrap_or_else(|| "%s".into()),
                filters: source
                    .child("filters")
                    .map(|filters| filters.element_children().map(|filter| (filter.name.clone(), filter.text())).collect())
                    .unwrap_or_default(),
            });
        }
    }
    leaf
}

fn nonempty(text: String) -> Option<String> {
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// One option: key, label (`None` is PHP's `null`), optgroup.
#[derive(Debug, Clone)]
pub struct Choice {
    pub key: String,
    pub label: Option<String>,
    pub group: Option<String>,
}

fn choice(key: impl Into<String>, label: impl Into<String>) -> Choice {
    Choice { key: key.into(), label: Some(label.into()), group: None }
}

fn sorted(mut pairs: Vec<(String, String)>) -> Vec<Choice> {
    natcasesort(&mut pairs);
    pairs.into_iter().map(|(key, label)| choice(key, label)).collect()
}

/// Everything option lists may read: the config, and this model's bound data.
pub struct Ctx<'a> {
    pub document: &'a Document,
    pub model: &'a Model,
    pub meta: &'a Meta,
    pub bound: &'a Bound,
    /// `OPNsense.OpenVPN.OpenVPN`: relation sources naming this class use `bound`.
    pub class_name: &'a str,
    /// Relation depth: labels of relation fields inside relation sources are
    /// resolved two levels deep, which breaks Server <-> Client style cycles.
    depth: u8,
    cache: RefCell<HashMap<String, Vec<Choice>>>,
}

impl<'a> Ctx<'a> {
    pub fn new(document: &'a Document, model: &'a Model, meta: &'a Meta, bound: &'a Bound, class_name: &'a str) -> Self {
        Ctx { document, model, meta, bound, class_name, depth: 0, cache: RefCell::new(HashMap::new()) }
    }

    fn nested(&self) -> Ctx<'a> {
        Ctx { depth: self.depth + 1, cache: RefCell::new(HashMap::new()), ..*self }
    }

    /// Option list of a list field, cached per field path for the request.
    pub fn choices(&self, path: &str, leaf: &Leaf) -> Option<Vec<Choice>> {
        if !is_list_type(&leaf.type_name) {
            return None;
        }
        if let Some(hit) = self.cache.borrow().get(path) {
            return Some(hit.clone());
        }
        let list = self.build(leaf);
        self.cache.borrow_mut().insert(path.to_string(), list.clone());
        Some(list)
    }

    fn build(&self, leaf: &Leaf) -> Vec<Choice> {
        let root = &self.document.root;
        match leaf.type_name.as_str() {
            "OptionField" => leaf.options.iter().map(|opt| Choice { key: opt.key.clone(), label: opt.label.clone(), group: opt.group.clone() }).collect(),
            "CertificateField" => {
                let kind = match leaf.cert_type.as_str() {
                    "ca" => "ca",
                    "crl" => "crl",
                    _ => "cert",
                };
                sorted(
                    root.children_named(kind)
                        .filter(|cert| !(kind == "ca" && text_of(cert, "x509_extensions") == "ocsp"))
                        .map(|cert| (text_of(cert, "refid"), text_of(cert, "descr")))
                        .collect(),
                )
            }
            "AuthGroupField" => sorted(
                root.child("system")
                    .map(|system| system.children_named("group").map(|group| (text_of(group, "gid"), text_of(group, "name"))).collect())
                    .unwrap_or_default(),
            ),
            "AuthenticationServerField" => {
                let mut servers = vec![("Local Database".to_string(), "Local Database".to_string(), "local".to_string())];
                if let Some(system) = root.child("system") {
                    for server in system.children_named("authserver") {
                        let name = text_of(server, "name");
                        servers.push((name.clone(), name, text_of(server, "type")));
                    }
                }
                let kept = servers
                    .into_iter()
                    .filter(|(_, _, kind)| leaf.filters.iter().all(|(key, pattern)| key != "type" || php_regex_match(pattern, kind)))
                    .map(|(key, label, _)| (key, label))
                    .collect();
                sorted(kept)
            }
            "VirtualIPField" => sorted(self.vips(leaf)),
            "ModelRelationField" if self.depth >= 2 => Vec::new(),
            "ModelRelationField" => {
                let mut pairs = Vec::new();
                for relation in &leaf.relations {
                    pairs.extend(self.relation_rows(relation));
                }
                if leaf.sorted {
                    pairs.into_iter().map(|(key, label)| choice(key, label)).collect()
                } else {
                    sorted(pairs)
                }
            }
            "CharonLogLevelField" => [
                ("-1", "Absolutely silent"),
                ("0", "Very basic auditing logs, (e.g. SA up/SA down)"),
                ("1", "Generic control flow with errors (default)"),
                ("2", "More detailed debugging control flow"),
                ("3", "Including RAW data dumps in hex"),
                ("4", "Also include sensitive material in dumps, e.g. keys"),
            ]
            .iter()
            .map(|(key, label)| choice(*key, *label))
            .collect(),
            "IPsecProposalField" => proposals(&leaf.phase),
            "PoolsField" => {
                let mut pairs: Vec<(String, String)> = self.own_items("Pools.Pool").iter().map(|item| (item.uuid.clone(), leaf_text(&item.children, "name"))).collect();
                pairs.push(("radius".into(), "radius".into()));
                sorted(pairs)
            }
            "OpenVPNServerField" => {
                let mut pairs = Vec::new();
                if let Some(openvpn) = root.child("openvpn") {
                    for server in openvpn.children_named("openvpn-server") {
                        let label = format!("{} ({} / {})", text_of(server, "description"), text_of(server, "local_port"), text_of(server, "protocol"));
                        pairs.push((text_of(server, "vpnid"), label));
                    }
                }
                for item in self.own_items("Instances.Instance") {
                    if leaf_text(&item.children, "role") == "server" {
                        let port = leaf_text(&item.children, "port");
                        let port = if port.is_empty() { "1194".to_string() } else { port };
                        let label = format!("{} ({} / {})", leaf_text(&item.children, "description"), port, leaf_text(&item.children, "proto").to_uppercase());
                        pairs.push((item.uuid.clone(), label));
                    }
                }
                sorted(pairs)
            }
            "InterfaceField" => sorted(
                root.child("interfaces")
                    .map(|interfaces| {
                        interfaces
                            .element_children()
                            .map(|node| {
                                let descr = text_of(node, "descr");
                                (node.name.clone(), if descr.is_empty() { node.name.to_uppercase() } else { descr })
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            ),
            _ => Vec::new(),
        }
    }

    fn own_items(&self, path: &str) -> Vec<ArrayItem> {
        self.model.array(self.bound, path).cloned().unwrap_or_default()
    }

    fn vips(&self, leaf: &Leaf) -> Vec<(String, String)> {
        let root = &self.document.root;
        let Some(vips) = root.child("virtualip") else {
            return Vec::new();
        };
        let types: Vec<&str> = leaf.vip_type.split(',').collect();
        let mut pairs = Vec::new();
        for vip in vips.children_named("vip") {
            let mode = text_of(vip, "mode");
            if leaf.vip_type != "*" && !types.contains(&mode.as_str()) {
                continue;
            }
            let interface = text_of(vip, "interface");
            let name = root
                .child("interfaces")
                .and_then(|interfaces| interfaces.child(&interface))
                .and_then(|node| node.child("descr"))
                .map(|node| node.text())
                .unwrap_or(interface);
            let vhid = text_of(vip, "vhid");
            let caption = if vhid.is_empty() {
                format!("[{}] {} on {}", text_of(vip, "subnet"), text_of(vip, "descr"), name)
            } else {
                format!("[{}] {} on {} (vhid {})", text_of(vip, "subnet"), text_of(vip, "descr"), name, vhid)
            };
            let key = if leaf.vip_mvc { vip.attr("uuid").unwrap_or("").to_string() } else { text_of(vip, "subnet") };
            pairs.push((key, caption));
        }
        pairs
    }

    fn relation_rows(&self, relation: &Rel) -> Vec<(String, String)> {
        let rows = if relation.source == self.class_name {
            present_rows(&self.nested(), &relation.items)
        } else {
            let relative = format!("{}.xml", relation.source.replace('.', "/"));
            let (Ok(model), Ok(meta)) = (super::meta::load_model(&relative), Meta::load(&relative)) else {
                return Vec::new();
            };
            let bound = model.bind(self.document);
            let ctx = Ctx { depth: self.depth + 1, ..Ctx::new(self.document, &model, &meta, &bound, &relation.source) };
            present_rows(&ctx, &relation.items)
        };
        let mut pairs = Vec::new();
        'rows: for (uuid, row) in rows {
            for (key, pattern) in &relation.filters {
                let value = row.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone());
                if let Some(value) = value {
                    if !value.is_empty() && !php_regex_match(pattern, &value) {
                        continue 'rows;
                    }
                }
            }
            let parts: Vec<String> = relation
                .display
                .iter()
                .map(|key| {
                    row.iter()
                        .find(|(name, _)| name == &format!("%{key}"))
                        .or_else(|| row.iter().find(|(name, _)| name == key))
                        .map(|(_, value)| value.clone())
                        .unwrap_or_default()
                })
                .collect();
            pairs.push((uuid, vsprintf(&relation.format, &parts)));
        }
        pairs
    }
}

/// Rows of `(uuid, [(field or %field, text)])` for an array path, as `getCachedData` / grids see them.
fn present_rows(ctx: &Ctx, path: &str) -> Vec<(String, Vec<(String, String)>)> {
    let Some(meta) = ctx.meta.item(path) else {
        return Vec::new();
    };
    let Ok(items) = ctx.model.array(ctx.bound, path) else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| {
            let mut out = Vec::new();
            flat_row(ctx, path, meta, &item.children, "", &mut out);
            (item.uuid.clone(), out)
        })
        .collect()
}

fn vsprintf(format: &str, parts: &[String]) -> String {
    let mut out = String::new();
    let mut index = 0;
    let mut chars = format.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '%' {
            match chars.peek() {
                Some('s') => {
                    chars.next();
                    out.push_str(parts.get(index).map(String::as_str).unwrap_or(""));
                    index += 1;
                }
                Some('%') => {
                    chars.next();
                    out.push('%');
                }
                _ => out.push('%'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// `preg_match` for the simple filters VPN models use (`/^(radius)$/`):
/// anchored alternatives match exactly, anything else as a substring.
fn php_regex_match(pattern: &str, value: &str) -> bool {
    let trimmed = pattern.trim();
    let body = match (trimmed.starts_with('/'), trimmed.rfind('/')) {
        (true, Some(end)) if end > 0 => &trimmed[1..end],
        _ => trimmed,
    };
    let anchored = body.starts_with('^') && body.ends_with('$');
    let inner = body.trim_start_matches('^').trim_end_matches('$').trim_start_matches('(').trim_end_matches(')');
    inner.split('|').any(|alternative| if anchored { alternative == value } else { value.contains(alternative) })
}

pub fn text_of(element: &Element, name: &str) -> String {
    element.child(name).map(|node| node.text()).unwrap_or_default()
}

pub fn leaf_text(nodes: &[(String, NodeValue)], name: &str) -> String {
    nodes
        .iter()
        .find(|(key, _)| key == name)
        .and_then(|(_, value)| match value {
            NodeValue::Leaf(text) => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

pub fn set_leaf(nodes: &mut [(String, NodeValue)], name: &str, value: &str) {
    if let Some((_, NodeValue::Leaf(text))) = nodes.iter_mut().find(|(key, _)| key == name) {
        *text = value.to_string();
    }
}

fn is_list_type(type_name: &str) -> bool {
    matches!(
        type_name,
        "OptionField"
            | "CertificateField"
            | "AuthGroupField"
            | "AuthenticationServerField"
            | "VirtualIPField"
            | "ModelRelationField"
            | "CharonLogLevelField"
            | "IPsecProposalField"
            | "PoolsField"
            | "OpenVPNServerField"
            | "InterfaceField"
            | "PortField"
    )
}

fn is_set_type(type_name: &str) -> bool {
    matches!(type_name, "NetworkField" | "HostnameField" | "IPPortField" | "CSVListField" | "MacAddressField")
}

/// `getDescription()`: list labels joined with `, `, else the value itself.
pub fn description(ctx: &Ctx, path: &str, leaf: &Leaf, value: &str) -> String {
    let Some(choices) = ctx.choices(path, leaf) else {
        return value.to_string();
    };
    value
        .split(',')
        .filter(|item| !item.is_empty())
        .map(|item| choices.iter().find(|choice| choice.key == item).and_then(|choice| choice.label.clone()).unwrap_or_else(|| item.to_string()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `getNodeData()` for one leaf.
pub fn node_data(ctx: &Ctx, path: &str, leaf: &Leaf, value: &str) -> J {
    if matches!(leaf.type_name.as_str(), "RemoteHostField" | "IKEAddressField") || (is_set_type(&leaf.type_name) && leaf.as_list) {
        let separator = if is_set_type(&leaf.type_name) { leaf.separator.as_str() } else { "," };
        let pairs = value
            .split(separator)
            .map(|entry| (entry.to_string(), J::Obj(vec![("value".into(), J::str(entry)), ("selected".into(), J::Int(1))])))
            .collect();
        return J::php_array(pairs);
    }
    if leaf.type_name == "PortField" && !leaf.multiple {
        return J::str(value);
    }
    let Some(choices) = ctx.choices(path, leaf) else {
        return J::str(value);
    };
    let mut pairs = Vec::new();
    let required = leaf.required || leaf.type_name == "CharonLogLevelField";
    if !required && !leaf.multiple {
        let blank = leaf.blank.clone().unwrap_or_else(|| "None".into());
        pairs.push(("".to_string(), J::Obj(vec![("value".into(), J::str(blank)), ("selected".into(), J::Int(i64::from(value.is_empty())))])));
    }
    let selected: Vec<&str> = value.split(',').collect();
    for choice in choices {
        let mut entry = vec![("value".to_string(), choice.label.clone().map(J::Str).unwrap_or(J::Null))];
        if let Some(group) = &choice.group {
            entry.push(("optgroup".into(), J::str(group.clone())));
        }
        entry.push(("selected".into(), J::Int(i64::from(selected.contains(&choice.key.as_str())))));
        if let Some(slot) = pairs.iter_mut().find(|(key, _)| key == &choice.key) {
            slot.1 = J::Obj(entry);
        } else {
            pairs.push((choice.key.clone(), J::Obj(entry)));
        }
    }
    J::php_array(pairs)
}

/// `getNodes()` of an item or container.
pub fn get_nodes(ctx: &Ctx, path: &str, meta: &[MNode], nodes: &[(String, NodeValue)]) -> J {
    let mut pairs = Vec::new();
    for (name, value) in nodes {
        let Some(node) = meta.iter().find(|node| &node.name == name) else {
            if let NodeValue::Leaf(text) = value {
                pairs.push((name.clone(), J::str(text.clone())));
            }
            continue;
        };
        let child_path = format!("{path}.{name}");
        match (&node.kind, value) {
            (MKind::Leaf(leaf), NodeValue::Leaf(text)) => {
                let shown = if leaf.type_name == "UpdateOnlyTextField" { String::new() } else { text.clone() };
                let data = node_data(ctx, &child_path, leaf, &shown);
                let plain = matches!(data, J::Str(_));
                pairs.push((name.clone(), data));
                if plain {
                    let descr = description(ctx, &child_path, leaf, &shown);
                    if descr != shown {
                        pairs.push((format!("%{name}"), J::Str(descr)));
                    }
                }
            }
            (MKind::Container(children), NodeValue::Container(inner)) => {
                pairs.push((name.clone(), get_nodes(ctx, &child_path, children, inner)));
            }
            (MKind::Array(children), NodeValue::Array(items)) => {
                let inner = items.iter().map(|item| (item.uuid.clone(), get_nodes(ctx, &child_path, children, &item.children))).collect();
                pairs.push((name.clone(), J::Obj(inner)));
            }
            _ => {}
        }
    }
    J::php_array(pairs)
}

/// `UIModelGrid` row content: raw values plus `%field` descriptions, nested containers dotted.
pub fn flat_row(ctx: &Ctx, path: &str, meta: &[MNode], nodes: &[(String, NodeValue)], prefix: &str, out: &mut Vec<(String, String)>) {
    for (name, value) in nodes {
        let key = if prefix.is_empty() { name.clone() } else { format!("{prefix}.{name}") };
        let node = meta.iter().find(|node| &node.name == name);
        match (node.map(|node| &node.kind), value) {
            (Some(MKind::Leaf(leaf)), NodeValue::Leaf(text)) => {
                let field_path = format!("{path}.{key}");
                let text = if leaf.type_name == "UpdateOnlyTextField" { String::new() } else { text.clone() };
                let descr = description(ctx, &field_path, leaf, &text);
                out.push((key.clone(), text.clone()));
                if descr != text {
                    out.push((format!("%{key}"), descr));
                }
            }
            (None, NodeValue::Leaf(text)) => out.push((key, text.clone())),
            (Some(MKind::Container(children)), NodeValue::Container(inner)) => flat_row(ctx, path, children, inner, &key, out),
            _ => {}
        }
    }
}

/// A cipher key and its fixed label (`None`: generated later, as PHP's `null`).
type Cipher<'a> = (&'a str, Option<&'a str>);

/// `IPsecProposalField` options for phase 1 or 2.
fn proposals(phase: &str) -> Vec<Choice> {
    let aead: Vec<Cipher> = if phase == "1" {
        vec![
            ("aes256gcm16-sha256-modp2048", None),
            ("aes256gcm16-sha512-modp2048", None),
            ("aes256gcm16-sha256-ecp521", None),
            ("aes256gcm16-sha512-ecp521", None),
            ("aes256gcm16-sha256-x25519", Some("aes256gcm16-sha256-curve25519 [DH31, Modern EC]")),
            ("aes256gcm16-sha512-x25519", Some("aes256gcm16-sha512-curve25519 [DH31, Modern EC]")),
            ("aes256gcm16-sha256-x448", Some("aes256gcm16-sha256-curve448 [DH32, Modern EC]")),
            ("aes256gcm16-sha512-x448", Some("aes256gcm16-sha512-curve448 [DH32, Modern EC]")),
            ("aes128gcm16-sha256-modp2048", None),
            ("aes128gcm16-sha512-modp2048", None),
            ("aes128gcm16-sha256-ecp521", None),
            ("aes128gcm16-sha512-ecp521", None),
            ("aes128gcm16-sha256-x25519", Some("aes128gcm16-sha256-curve25519 [DH31, Modern EC]")),
            ("aes128gcm16-sha512-x25519", Some("aes128gcm16-sha512curve25519 [DH31, Modern EC]")),
            ("aes128gcm16-sha256-x448", Some("aes128gcm16-sha256-curve448 [DH32, Modern EC]")),
            ("aes128gcm16-sha512-x448", Some("aes128gcm16-sha512-curve448 [DH32, Modern EC]")),
            ("chacha20poly1305-sha256-x25519", Some("chacha20poly1305-sha256-curve25519 [DH31, Modern EC]")),
            ("chacha20poly1305-sha384-x25519", Some("chacha20poly1305-sha384-curve25519 [DH31, Modern EC]")),
            ("chacha20poly1305-sha512-x25519", Some("chacha20poly1305-sha512-curve25519 [DH31, Modern EC]")),
            ("chacha20poly1305-sha256-x448", Some("chacha20poly1305-sha256-curve448 [DH32, Modern EC]")),
            ("chacha20poly1305-sha384-x448", Some("chacha20poly1305-sha384-curve448 [DH32, Modern EC]")),
            ("chacha20poly1305-sha512-x448", Some("chacha20poly1305-sha512-curve448 [DH32, Modern EC]")),
        ]
    } else {
        vec![
            ("aes256gcm16-modp2048", None),
            ("aes256gcm16-ecp521", None),
            ("aes256gcm16-x25519", Some("aes256gcm16-curve25519 [DH31, Modern EC]")),
            ("aes256gcm16-x448", Some("aes256gcm16-curve448 [DH32, Modern EC]")),
            ("aes128gcm16-modp2048", None),
            ("aes128gcm16-ecp521", None),
            ("aes128gcm16-x25519", Some("aes128gcm16-curve25519 [DH31, Modern EC]")),
            ("aes128gcm16-x448", Some("aes128gcm16-curve448 [DH32, Modern EC]")),
            ("aes256gcm16", Some("aes256gcm16 [no PFS]")),
            ("chacha20poly1305-x25519", Some("chacha20poly1305-curve25519 [DH31, Modern EC]")),
            ("chacha20poly1305-x448", Some("chacha20poly1305-curve448 [DH32, Modern EC]")),
            ("chacha20poly1305", Some("chacha20poly1305 [no PFS]")),
        ]
    };
    let common: Vec<(&str, Vec<Cipher>)> = vec![
        ("Internal", vec![("default", Some("default"))]),
        (
            "Commonly used AES",
            ["aes256-sha256-modp2048", "aes256-sha512-modp2048", "aes128-sha256-modp2048", "aes128-sha512-modp2048", "aes256-sha256-modp4096", "aes256-sha512-modp4096", "aes256-sha256-ecp521", "aes256-sha512-ecp521"]
                .iter()
                .map(|key| (*key, None))
                .collect(),
        ),
        ("Commonly used combined-mode (AEAD) ciphers", aead),
        (
            "Commonly used, but insecure cipher suites",
            vec![
                ("aes256-sha1-modp2048", Some("aes256-sha1-modp2048 [DH14]")),
                ("aes192-sha1-modp2048", Some("aes192-sha1-modp2048 [DH14]")),
                ("aes128-sha1-modp2048", Some("aes128-sha1-modp2048 [DH14]")),
                ("aes256-sha1-modp4096", Some("aes256-sha1-modp4096 [DH16]")),
                ("aes256-sha1-ecp521", Some("aes256-sha1-ecp521 [DH21, NIST EC]")),
                ("aes256-sha256-modp1024", Some("aes256-sha256-modp1024 [DH2]")),
                ("aes256-sha512-modp1024", Some("aes256-sha512-modp1024 [DH2]")),
                ("aes256-sha256-modp1536", Some("aes256-sha256-modp1536 [DH5]")),
                ("aes128-sha256-modp1536", Some("aes128-sha256-modp1536 [DH5]")),
                ("aes256gcm16-sha256-modp1536", Some("aes256gcm16-sha256-modp1536 [DH5]")),
                ("aes256-sha1", Some("aes256-sha1")),
                ("aes256-sha256", Some("aes256-sha256")),
                ("null", Some("null (testing only, no encryption and no integrity checking!)")),
            ],
        ),
    ];
    let mut list: Vec<Choice> = Vec::new();
    for (group, ciphers) in common {
        for (cipher, label) in ciphers {
            let entry = Choice { key: cipher.to_string(), label: label.map(str::to_string), group: Some(group.to_string()) };
            if let Some(slot) = list.iter_mut().find(|item| item.key == cipher) {
                *slot = entry;
            } else {
                list.push(entry);
            }
        }
    }
    let dhgroups = [
        ("modp2048", "DH14"),
        ("modp3072", "DH15"),
        ("modp4096", "DH16"),
        ("modp6144", "DH17"),
        ("modp8192", "DH18"),
        ("ecp224", "DH26, NIST EC"),
        ("ecp256", "DH19, NIST EC"),
        ("ecp384", "DH20, NIST EC"),
        ("ecp521", "DH21, NIST EC"),
        ("ecp224bp", "DH27, Brainpool EC"),
        ("ecp256bp", "DH28, Brainpool EC"),
        ("ecp384bp", "DH29, Brainpool EC"),
        ("ecp512bp", "DH30, Brainpool EC"),
        ("x25519", "DH31, Modern EC"),
        ("x448", "DH32, Modern EC"),
    ];
    let mut gcm_prf: Vec<Choice> = Vec::new();
    for encalg in ["aes128", "aes192", "aes256", "aes128gcm16", "aes192gcm16", "aes256gcm16"] {
        for intalg in ["sha256", "sha384", "sha512", "aesxcbc"] {
            for (dhgroup, descr) in dhgroups {
                let mut cipher = format!("{encalg}-{intalg}-{dhgroup}");
                if encalg.contains("gcm") && phase != "1" {
                    if !gcm_prf.iter().any(|item| item.key == cipher) {
                        gcm_prf.push(Choice { key: cipher.clone(), label: Some(format!("{cipher} [{descr}]")), group: Some("Miscellaneous".into()) });
                    }
                    cipher = format!("{encalg}-{dhgroup}");
                }
                match list.iter_mut().find(|item| item.key == cipher) {
                    None => list.push(Choice { key: cipher.clone(), label: Some(format!("{cipher} [{descr}]")), group: Some("Miscellaneous".into()) }),
                    Some(slot) if slot.label.as_deref().unwrap_or("").is_empty() => slot.label = Some(format!("{cipher} [{descr}]")),
                    Some(_) => {}
                }
            }
        }
    }
    for item in gcm_prf {
        if !list.iter().any(|existing| existing.key == item.key) {
            list.push(item);
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_values_keep_order_groups_and_value_attributes() {
        let meta = Meta::parse(
            r#"<model><mount>//x</mount><items><a type="OptionField"><Required>Y</Required><OptionValues><o0 value="0">No</o0><o1 value="1">Yes</o1></OptionValues></a>
            <b type="OptionField"><Multiple>Y</Multiple><OptionValues><Recommended><AES>AES</AES></Recommended><flag/></OptionValues></b></items></model>"#,
        )
        .unwrap();
        let MKind::Leaf(a) = &meta.nodes[0].kind else { panic!() };
        assert_eq!(a.options.iter().map(|o| o.key.as_str()).collect::<Vec<_>>(), ["0", "1"]);
        let MKind::Leaf(b) = &meta.nodes[1].kind else { panic!() };
        assert_eq!(b.options[0].group.as_deref(), Some("Recommended"));
        assert_eq!(b.options[1].label.as_deref(), Some("flag"));
    }

    #[test]
    fn regex_filters_and_format() {
        assert!(php_regex_match("/^(radius)$/", "radius"));
        assert!(!php_regex_match("/^(radius)$/", "ldap"));
        assert_eq!(vsprintf("%s [%s]", &["key".into(), "crypt".into()]), "key [crypt]");
    }

    #[test]
    fn phase_one_proposals_fill_null_labels() {
        let list = proposals("1");
        assert_eq!(list[0].key, "default");
        let gcm = list.iter().find(|item| item.key == "aes256gcm16-sha256-modp2048").unwrap();
        assert_eq!(gcm.label.as_deref(), Some("aes256gcm16-sha256-modp2048 [DH14]"));
        assert_eq!(gcm.group.as_deref(), Some("Commonly used combined-mode (AEAD) ciphers"));
    }
}
