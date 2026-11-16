//! Live option lists that PHP loads from `config.xml` or another model.
//!
//! `Catalog::default` leaves every section unloaded. Validation then skips
//! membership so a config still round-trips. `Catalog::from_document` loads
//! the sections it can see, and an empty section fails closed.
//! Port alias names stay rejected until the alias table is loaded.
//! Json key stores are read from a file when that file exists. configd is not called.

use std::collections::BTreeMap;
use std::path::Path;

use crate::model::{Model, NodeKind, NodeValue};
use crate::xml::{Document, Element};

#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub interfaces: Option<Vec<InterfaceRow>>,
    /// Parent device name to the member devices that use it (lagg, then vlan overwrites).
    pub parents: Vec<(String, Vec<String>)>,
    pub certificates: Option<Vec<CertRow>>,
    pub groups: Option<Vec<(String, String)>>,
    /// `(uid, name)` from `system/user`. `None` means the user table was not loaded.
    pub users: Option<Vec<(String, String)>>,
    pub vips: Option<Vec<VipRow>>,
    pub aliases: Option<Vec<(String, String)>>,
    pub auth_servers: Option<Vec<AuthServerRow>>,
    pub relations_loaded: bool,
    /// Keyed by `Class.Name|items.path`.
    pub relation_rows: BTreeMap<String, Vec<RelationRow>>,
    pub configd_actions: Option<Vec<String>>,
    /// Keys from `ids list rulemetadata`, loaded from the fixture file when it exists.
    pub policy_rules: Option<Vec<String>>,
    /// Names of `gateway_item` rows. `None` when that section was not in the document.
    pub gateway_names: Option<Vec<String>>,
    /// Names of `schedules/schedule` rows. `None` when that section was not in the document.
    pub schedule_names: Option<Vec<String>>,
    /// Privilege ids from `fixtures/privileges.json`. `None` skips membership.
    pub privilege_names: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct InterfaceRow {
    pub key: String,
    pub dynamic: bool,
    pub virtual_tag: bool,
    pub tags: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct CertRow {
    pub kind: String,
    pub refid: String,
    pub descr: String,
    pub extensions: String,
}

#[derive(Debug, Clone)]
pub struct VipRow {
    pub mode: String,
    pub subnet: String,
    pub uuid: String,
    pub descr: String,
    pub interface: String,
    pub vhid: String,
}

#[derive(Debug, Clone)]
pub struct AuthServerRow {
    pub name: String,
    pub tags: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct RelationRow {
    pub uuid: String,
    pub fields: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationSource {
    pub source: String,
    pub items: String,
    pub filters: Vec<(String, String)>,
}

impl Catalog {
    pub fn from_document(document: &Document) -> Self {
        let root = &document.root;
        Catalog {
            interfaces: Some(interface_rows(root)),
            parents: parent_devices(root),
            certificates: Some(cert_rows(root)),
            groups: Some(group_rows(root)),
            users: Some(user_rows(root)),
            vips: Some(vip_rows(root)),
            aliases: Some(alias_rows(root)),
            auth_servers: Some(auth_rows(root)),
            policy_rules: policy_rules(),
            gateway_names: gateway_names(root),
            schedule_names: schedule_names(root),
            privilege_names: privilege_names(),
            ..Catalog::default()
        }
    }

    /// Index array items from every model under `dir` so relation fields can check uuids.
    pub fn load_relations(&mut self, dir: &Path, document: &Document) {
        self.relations_loaded = true;
        let mut files = Vec::new();
        collect_xml(dir, &mut files);
        for path in files {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if !text.contains("<model>") && !text.contains("<model ") {
                continue;
            }
            let Ok(model) = Model::parse(&text) else {
                continue;
            };
            let Ok(relative) = path.strip_prefix(dir) else {
                continue;
            };
            let class_name = relative
                .with_extension("")
                .components()
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(".");
            let bound = model.bind(document);
            index_relations(
                &class_name,
                &model.items,
                &bound.nodes,
                "",
                &mut self.relation_rows,
            );
        }
    }

    pub fn port_alias_names(&self) -> Option<Vec<String>> {
        self.aliases.as_ref().map(|aliases| {
            aliases
                .iter()
                .filter(|(_, kind)| kind == "port")
                .map(|(name, _)| name.clone())
                .collect()
        })
    }
}

fn interface_rows(root: &Element) -> Vec<InterfaceRow> {
    let Some(interfaces) = root.child("interfaces") else {
        return Vec::new();
    };
    interfaces
        .element_children()
        .map(|element| InterfaceRow {
            key: element.name.clone(),
            dynamic: !php_empty(&child_text(element, "internal_dynamic")),
            virtual_tag: element.child("virtual").is_some(),
            tags: child_tags(element),
        })
        .collect()
}

fn parent_devices(root: &Element) -> Vec<(String, Vec<String>)> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Some(laggs) = root.child("laggs") {
        for lagg in laggs.element_children() {
            let name = child_text(lagg, "laggif");
            if name.is_empty() {
                continue;
            }
            for member in child_text(lagg, "members").split(',') {
                let member = member.trim();
                if member.is_empty() {
                    continue;
                }
                map.entry(member.to_string())
                    .or_default()
                    .push(name.clone());
            }
        }
    }
    if let Some(vlans) = root.child("vlans") {
        for vlan in vlans.element_children() {
            let parent = child_text(vlan, "if");
            let name = child_text(vlan, "vlanif");
            if parent.is_empty() || name.is_empty() {
                continue;
            }
            // PHP array_merge replaces the lagg list for the same parent.
            map.insert(parent, vec![name]);
        }
    }
    map.into_iter().collect()
}

fn cert_rows(root: &Element) -> Vec<CertRow> {
    let mut rows = Vec::new();
    for kind in ["cert", "ca", "crl"] {
        for element in root.children_named(kind) {
            rows.push(CertRow {
                kind: kind.to_string(),
                refid: child_text(element, "refid"),
                descr: child_text(element, "descr"),
                extensions: child_text(element, "x509_extensions"),
            });
        }
    }
    rows
}

fn privilege_names() -> Option<Vec<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/privileges.json");
    let text = std::fs::read_to_string(path).ok()?;
    let parsed: Vec<String> = serde_json::from_str(&text).ok()?;
    Some(parsed)
}

fn policy_rules() -> Option<Vec<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/ids-rulemetadata.json");
    let text = std::fs::read_to_string(path).ok()?;
    let parsed: Vec<String> = serde_json::from_str(&text).ok()?;
    Some(parsed)
}

fn schedule_names(root: &Element) -> Option<Vec<String>> {
    let schedules = root.child("schedules")?;
    let mut names = Vec::new();
    let mut found = false;
    for schedule in schedules.children_named("schedule") {
        found = true;
        let name = child_text(schedule, "name");
        if !name.is_empty() {
            names.push(name);
        }
    }
    found.then_some(names)
}

fn gateway_names(root: &Element) -> Option<Vec<String>> {
    let mut names = Vec::new();
    let mut found = false;
    fn walk(element: &Element, names: &mut Vec<String>, found: &mut bool) {
        if element.name == "gateway_item" {
            *found = true;
            if let Some(name) = element.child("name") {
                let text = name.text();
                if !text.is_empty() {
                    names.push(text);
                }
            }
        }
        for child in element.element_children() {
            walk(child, names, found);
        }
    }
    walk(root, &mut names, &mut found);
    found.then_some(names)
}

fn user_rows(root: &Element) -> Vec<(String, String)> {
    let Some(system) = root.child("system") else {
        return Vec::new();
    };
    system
        .children_named("user")
        .map(|user| (child_text(user, "uid"), child_text(user, "name")))
        .filter(|(uid, _)| !uid.is_empty())
        .collect()
}

fn group_rows(root: &Element) -> Vec<(String, String)> {
    let Some(system) = root.child("system") else {
        return Vec::new();
    };
    system
        .children_named("group")
        .map(|group| (child_text(group, "gid"), child_text(group, "name")))
        .filter(|(gid, _)| !gid.is_empty())
        .collect()
}

fn vip_rows(root: &Element) -> Vec<VipRow> {
    let Some(virtualip) = root.child("virtualip") else {
        return Vec::new();
    };
    virtualip
        .children_named("vip")
        .map(|vip| VipRow {
            mode: child_text(vip, "mode"),
            subnet: child_text(vip, "subnet"),
            uuid: vip.attr("uuid").unwrap_or("").to_string(),
            descr: child_text(vip, "descr"),
            interface: child_text(vip, "interface"),
            vhid: child_text(vip, "vhid"),
        })
        .collect()
}

fn alias_rows(root: &Element) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if let Some(aliases) = root.child("aliases") {
        push_alias_elements(&mut rows, aliases);
    }
    if let Some(container) = root
        .child("OPNsense")
        .and_then(|node| node.child("Firewall"))
        .and_then(|node| node.child("Alias"))
        .and_then(|node| node.child("aliases"))
    {
        push_alias_elements(&mut rows, container);
    }
    rows
}

fn push_alias_elements(rows: &mut Vec<(String, String)>, parent: &Element) {
    for alias in parent.children_named("alias") {
        let name = child_text(alias, "name");
        if name.is_empty() {
            continue;
        }
        rows.push((name, child_text(alias, "type")));
    }
}

/// `AuthenticationFactory::listServers()`: the built-in "Local Database" first, then `system/authserver`.
fn auth_rows(root: &Element) -> Vec<AuthServerRow> {
    let local = AuthServerRow {
        name: "Local Database".into(),
        tags: BTreeMap::from([("name".to_string(), "Local Database".to_string()), ("type".to_string(), "local".to_string())]),
    };
    let Some(system) = root.child("system") else {
        return vec![local];
    };
    std::iter::once(local)
        .chain(system.children_named("authserver").filter_map(|server| {
            let name = child_text(server, "name");
            if name.is_empty() {
                None
            } else {
                Some(AuthServerRow { name, tags: child_tags(server) })
            }
        }))
        .collect()
}

fn child_tags(element: &Element) -> BTreeMap<String, String> {
    element
        .element_children()
        .map(|child| (child.name.clone(), child.text()))
        .collect()
}

fn child_text(element: &Element, name: &str) -> String {
    element
        .child(name)
        .map(|child| child.text())
        .unwrap_or_default()
}

fn php_empty(value: &str) -> bool {
    value.is_empty() || value == "0"
}

fn index_relations(
    class_name: &str,
    schema: &[crate::model::NodeSchema],
    nodes: &[(String, NodeValue)],
    prefix: &str,
    out: &mut BTreeMap<String, Vec<RelationRow>>,
) {
    for node in schema {
        let path = if prefix.is_empty() {
            node.name.clone()
        } else {
            format!("{prefix}.{}", node.name)
        };
        let value = nodes.iter().find(|(name, _)| name == &node.name);
        match &node.kind {
            NodeKind::Array { children, .. } => {
                let Some((_, NodeValue::Array(items))) = value else {
                    continue;
                };
                let rows = items
                    .iter()
                    .map(|item| RelationRow {
                        uuid: item.uuid.clone(),
                        fields: item
                            .children
                            .iter()
                            .filter_map(|(name, value)| match value {
                                NodeValue::Leaf(text) => Some((name.clone(), text.clone())),
                                _ => None,
                            })
                            .collect(),
                    })
                    .collect();
                out.insert(format!("{class_name}|{path}"), rows);
                for item in items {
                    index_relations(class_name, children, &item.children, &path, out);
                }
            }
            NodeKind::Container { children } => {
                let inner = match value {
                    Some((_, NodeValue::Container(inner))) => inner.as_slice(),
                    _ => &[],
                };
                index_relations(class_name, children, inner, &path, out);
            }
            NodeKind::Leaf(_) => {}
        }
    }
}

fn collect_xml(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_xml(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "xml") {
            out.push(path);
        }
    }
}
