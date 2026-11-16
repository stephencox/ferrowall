//! `Core\Api\MenuController` (26.7): `tree` and `search` over
//! `OPNsense\Base\Menu\MenuSystem`: every module's `Menu/Menu.xml` (models
//! dir, vendor/module glob order) merged into `MenuItem`s, then the runtime
//! collectors (`OPNsense\Firewall\Menu\Menu`, `OPNsense\Interfaces\Menu\Menu`),
//! the selection for `?uri=`, and the user's ACL (`isPageAccessible` on
//! every leaf).

use axum::response::{IntoResponse, Response};
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use super::super::Request;
use crate::areas::firewall::MenuAppended as Appended;
use crate::App;

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "core" || request.controller != "menu" {
        return None;
    }
    let value = match request.action {
        "tree" => tree(app, param(request, "uri").as_deref()),
        "search" => search(app, param(request, "q").as_deref()),
        _ => return None,
    };
    Some(axum::Json(value).into_response())
}

/// `$this->request->get($name, null, null)`: POST body, else the query string.
fn param(request: &Request<'_>, name: &str) -> Option<String> {
    if let Some(value) = request.body.and_then(|body| body.get(name)) {
        return match value {
            Value::String(text) => Some(text.clone()),
            Value::Null => None,
            other => Some(other.to_string()),
        };
    }
    let query = request.uri.query()?;
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (crate::areas::url_decode(key) == name).then(|| crate::areas::url_decode(value))
    })
}

// ------------------------------------------------------------------ MenuItem

/// `MenuItem::$sortOrder`: an int until `setOrder()` stores the (string) attribute.
#[derive(Debug, Clone, PartialEq)]
enum Order {
    Int(i64),
    Text(String),
}

impl Order {
    /// `sprintf("%05d", $order)`.
    fn key(&self) -> String {
        let number = match self {
            Order::Int(value) => *value,
            Order::Text(text) => php_intval(text),
        };
        if number < 0 { format!("-{:04}", -number) } else { format!("{number:05}") }
    }

    fn json(&self) -> Value {
        match self {
            Order::Int(value) => json!(value),
            Order::Text(text) => json!(text),
        }
    }
}

/// `(int)$string`: the leading integer, 0 when there is none.
fn php_intval(text: &str) -> i64 {
    let trimmed = text.trim_start();
    let mut end = 0;
    for (index, ch) in trimmed.char_indices() {
        if ch.is_ascii_digit() || (index == 0 && (ch == '-' || ch == '+')) {
            end = index + ch.len_utf8();
        } else {
            break;
        }
    }
    trimmed[..end].parse().unwrap_or(0)
}

#[derive(Debug, Clone)]
pub struct MenuItem {
    id: String,
    visible_name: String,
    order: Order,
    css_class: String,
    link_class: String,
    url: String,
    is_external: String,
    visibility: String,
    selected: bool,
    depth: i64,
    /// `$children`: keyed `%05d_<id>`, in insertion order.
    children: Vec<(String, MenuItem)>,
}

impl MenuItem {
    fn new(id: &str, depth: i64) -> Self {
        MenuItem {
            id: id.to_string(),
            visible_name: id.to_string(),
            order: Order::Int(0),
            css_class: String::new(),
            link_class: String::new(),
            url: String::new(),
            is_external: "N".into(),
            visibility: "all".into(),
            selected: false,
            depth,
            children: Vec::new(),
        }
    }

    /// `isVisible()`: not deleted.
    fn shown(&self) -> bool {
        self.visibility != "delete"
    }

    /// The setter `getXmlPropertySetterName()` picks (case-insensitive).
    fn set(&mut self, name: &str, value: &str) {
        match name.to_lowercase().as_str() {
            "order" => self.order = Order::Text(value.to_string()),
            "visibility" => self.visibility = value.to_string(),
            "visiblename" | "fixedname" => self.visible_name = value.to_string(),
            "cssclass" => self.css_class = value.to_string(),
            "linkclass" => self.link_class = value.to_string(),
            "url" => self.url = value.to_string(),
            "isexternal" => self.is_external = value.to_string(),
            _ => {}
        }
    }

    /// `append($id, $properties)`: an existing child (same id) is updated and
    /// re-keyed when its order changed; otherwise a new child is added.
    fn append(&mut self, id: &str, properties: &[(String, String)]) -> &mut MenuItem {
        let existing = self.children.iter().rposition(|(_, node)| node.id == id);
        let index = match existing {
            Some(index) => {
                for (name, value) in properties {
                    self.children[index].1.set(name, value);
                }
                let key = format!("{}_{}", self.children[index].1.order.key(), id);
                if self.children[index].0 != key {
                    let (_, node) = self.children.remove(index);
                    self.children.retain(|(other, _)| *other != key);
                    self.children.push((key, node));
                    self.children.len() - 1
                } else {
                    index
                }
            }
            None => {
                let mut node = MenuItem::new(id, self.depth + 1);
                for (name, value) in properties {
                    node.set(name, value);
                }
                let key = format!("{}_{}", node.order.key(), id);
                match self.children.iter().position(|(other, _)| *other == key) {
                    Some(slot) => {
                        self.children[slot].1 = node;
                        slot
                    }
                    None => {
                        self.children.push((key, node));
                        self.children.len() - 1
                    }
                }
            }
        };
        &mut self.children[index].1
    }

    /// `addXmlNode()`: attributes become properties, child elements children.
    /// Values are the parsed attributes (`Dnsmasq DNS & DHCP`, as PHP's
    /// `MenuSystem` holds them; a browser session sees them escaped by
    /// `Response::send()`, see `form::escape_for_sessions`).
    fn add_xml(&mut self, element: &Element) {
        let properties: Vec<(String, String)> = element.attrs.clone();
        let node = self.append(&element.name, &properties);
        for child in element.element_children() {
            node.add_xml(child);
        }
    }

    /// `findNodeByPath()`: case-insensitive ids, deleted nodes skipped.
    fn find_mut(&mut self, path: &str) -> Option<&mut MenuItem> {
        let mut node = self;
        for id in path.split('.') {
            let index = node.children.iter().position(|(_, child)| child.shown() && child.id.eq_ignore_ascii_case(id))?;
            node = &mut node.children[index].1;
        }
        Some(node)
    }

    /// `toggleSelected($url)`; returns whether this subtree selected something
    /// (`select()` marks every parent).
    fn toggle_selected(&mut self, url: &str) -> bool {
        self.selected = false;
        let mut any = false;
        for (_, node) in self.children.iter_mut() {
            if !node.shown() {
                continue;
            }
            let mut hit = node.toggle_selected(url);
            if !node.url.is_empty() && url_selects(&node.url, url) {
                node.selected = true;
                hit = true;
            }
            any |= hit;
        }
        if any {
            self.selected = true;
        }
        any
    }

    /// `getLinkClass()`.
    fn link_class(&self) -> String {
        let mut css = vec!["list-group-item".to_string()];
        if !self.children.is_empty() && self.depth < 3 {
            if self.selected {
                let container = self.children.iter().any(|(_, child)| child.visibility == "all");
                css.push(if container { "active-menu-title" } else { "active" }.into());
            }
        } else {
            if self.depth == 3 {
                css.push("menu-level-3-item".into());
            }
            if self.selected {
                css.push("active".into());
            }
        }
        if !self.url.is_empty() {
            css.push(format!("menu_ref_{}", crate::areas::md5_hex(self.url.as_bytes())));
        }
        format!("{} {}", css.join(" "), self.link_class)
    }

    /// `getChildren()`: the shown children as stdClass objects, `ksort`ed.
    fn view_children(&self) -> Vec<View> {
        let mut list: Vec<(&String, &MenuItem)> = self.children.iter().filter(|(_, node)| node.shown()).map(|(key, node)| (key, node)).collect();
        list.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
        list.into_iter().map(|(_, node)| node.view()).collect()
    }

    fn view(&self) -> View {
        View {
            id: self.id.clone(),
            depth: self.depth,
            order: self.order.clone(),
            visible_name: self.visible_name.clone(),
            css_class: self.css_class.clone(),
            link_class: self.link_class(),
            url: self.url.clone(),
            is_external: self.is_external.clone(),
            visibility: self.visibility.clone(),
            selected: self.selected,
            children: self.view_children(),
            visible: false,
            crumb: None,
        }
    }
}

/// `preg_match("@^{$match}$@", $url)` with `.`, `*`, `?`, `@` translated as
/// `toggleSelected()` does; the `#` part of a menu url is dropped.
fn url_selects(menu_url: &str, url: &str) -> bool {
    let base = menu_url.split('#').next().unwrap_or("");
    let pattern = base.replace('.', "\\.").replace('*', ".*").replace('?', "\\?");
    regex::Regex::new(&format!("^{pattern}$")).is_ok_and(|regex| regex.is_match(url))
}

/// One node as `getChildren()` + the controller see it (getter order).
#[derive(Debug, Clone)]
struct View {
    id: String,
    depth: i64,
    order: Order,
    visible_name: String,
    css_class: String,
    link_class: String,
    url: String,
    is_external: String,
    visibility: String,
    selected: bool,
    children: Vec<View>,
    visible: bool,
    /// `breadcrumb`, `depth` (search only).
    crumb: Option<(String, i64)>,
}

impl View {
    fn base(&self) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert("Id".into(), json!(self.id));
        map.insert("Depth".into(), json!(self.depth));
        map.insert("Order".into(), self.order.json());
        map.insert("VisibleName".into(), json!(self.visible_name));
        map.insert("CssClass".into(), json!(self.css_class));
        map.insert("LinkClass".into(), json!(self.link_class));
        map.insert("Url".into(), json!(self.url));
        map.insert("IsExternal".into(), json!(self.is_external));
        map.insert("Visibility".into(), json!(self.visibility));
        map.insert("Selected".into(), json!(self.selected));
        map
    }
}

// ---------------------------------------------------------------- MenuSystem

/// The modules with a `Menu/` dir, as `iterateMenuPaths()` globs them.
fn menu_dirs(models: &std::path::Path) -> Vec<std::path::PathBuf> {
    let sorted = |dir: &std::path::Path| -> Vec<std::path::PathBuf> {
        let mut list: Vec<std::path::PathBuf> = std::fs::read_dir(dir).map(|entries| entries.flatten().map(|entry| entry.path()).collect()).unwrap_or_default();
        list.sort();
        list
    };
    let mut out = Vec::new();
    for vendor in sorted(models) {
        for module in sorted(&vendor) {
            let menu = module.join("Menu");
            if menu.is_dir() {
                out.push(menu);
            }
        }
    }
    out
}

/// `new MenuSystem()`: the XML menus, then the runtime collectors.
pub fn build(document: &Document) -> MenuItem {
    let mut root = MenuItem::new("root", 0);
    let dirs = menu_dirs(&crate::models_root());
    for dir in &dirs {
        if let Ok(menu) = Document::load_file(dir.join("Menu.xml")) {
            if menu.root.name == "menu" {
                for node in menu.root.element_children() {
                    root.add_xml(node);
                }
            }
        }
    }
    for dir in &dirs {
        if !dir.join("Menu.php").exists() {
            continue;
        }
        let module = dir.parent().and_then(|module| module.file_name()).and_then(|name| name.to_str()).unwrap_or("");
        let appended = match module {
            "Firewall" => crate::areas::firewall::menu_collect(document),
            "Interfaces" => interfaces_collect(document),
            _ => Vec::new(),
        };
        for item in appended {
            let properties: Vec<(String, String)> = item.props.iter().map(|(name, value)| (name.to_string(), value.clone())).collect();
            if let Some(node) = root.find_mut(&item.root) {
                node.append(&item.id, &properties);
            }
        }
    }
    root
}

/// `OPNsense\Interfaces\Menu\Menu::collect()` (26.7).
pub fn interfaces_collect(document: &Document) -> Vec<Appended> {
    let entry = |root: String, id: &str, props: Vec<(&'static str, String)>| Appended { root, id: id.into(), props };
    let text = |element: &Element, name: &str| element.child(name).map(Element::text).unwrap_or_default();
    let empty = |value: &str| value.is_empty() || value == "0";
    let mut targets_if: Vec<(String, String)> = Vec::new();
    let mut targets_gr: Vec<(String, String)> = Vec::new();
    let mut targets_wl: Vec<(String, String)> = Vec::new();
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    let mut sequence: Vec<(String, i64)> = Vec::new();
    let put = |list: &mut Vec<(String, String)>, key: &str, value: String| match list.iter_mut().find(|(name, _)| name == key) {
        Some(slot) => slot.1 = value,
        None => list.push((key.to_string(), value)),
    };
    let interfaces: Vec<&Element> = document.root.child("interfaces").map(|node| node.element_children().collect()).unwrap_or_default();
    if !interfaces.is_empty() {
        if let Some(ifgroups) = document.root.child("ifgroups") {
            for node in ifgroups.element_children() {
                if empty(&text(node, "members")) || !empty(&text(node, "nogroup")) {
                    continue;
                }
                let ifname = text(node, "ifname");
                if !empty(&text(node, "sequence")) {
                    let value = php_intval(&text(node, "sequence"));
                    match sequence.iter_mut().find(|(name, _)| *name == ifname) {
                        Some(slot) => slot.1 = value,
                        None => sequence.push((ifname.clone(), value)),
                    }
                }
                put(&mut targets_if, &ifname, ifname.clone());
                put(&mut targets_gr, &ifname, ifname.clone());
                for member in text(node, "members").split([' ', '|', ',']).filter(|member| !member.is_empty()) {
                    match groups.iter_mut().find(|(name, _)| name == member) {
                        Some(slot) => slot.1.push(ifname.clone()),
                        None => groups.push((member.to_string(), vec![ifname.clone()])),
                    }
                }
            }
        }
        for node in &interfaces {
            let descr = text(node, "descr");
            let shown = if empty(&descr) { node.name.to_uppercase() } else { descr };
            if empty(&text(node, "virtual")) {
                put(&mut targets_if, &node.name, shown.clone());
            }
            if node.child("wireless").is_some() {
                put(&mut targets_wl, &node.name, shown);
            }
        }
    }
    for list in [&mut targets_if, &mut targets_gr, &mut targets_wl] {
        list.sort_by(|a, b| crate::natural_cmp(&a.1, &b.1));
    }
    let mut items = Vec::new();
    let mut order = sequence.iter().map(|(_, value)| *value).max().unwrap_or(0);
    for (key, descr) in &targets_if {
        if targets_gr.iter().any(|(group, _)| group == key) {
            let seq = sequence.iter().find(|(name, _)| name == key).map(|(_, value)| *value);
            let value = seq.unwrap_or_else(|| {
                order += 1;
                order - 1
            });
            items.push(entry("Interfaces".into(), key, vec![("fixedname", format!("[{descr}]")), ("cssclass", "fa fa-sitemap".into()), ("order", value.to_string())]));
        } else if !groups.iter().any(|(member, _)| member == key) {
            items.push(entry("Interfaces".into(), key, vec![("url", format!("/interfaces.php?if={key}")), ("fixedname", format!("[{descr}]")), ("cssclass", "fa fa-sitemap".into()), ("order", order.to_string())]));
            order += 1;
        }
    }
    for (key, groupings) in &groups {
        let mut first = true;
        for grouping in groupings {
            let Some(position) = targets_if.iter().position(|(name, descr)| name == key && !empty(descr)) else { continue };
            items.push(entry(
                format!("Interfaces.{grouping}"),
                key,
                vec![("url", format!("/interfaces.php?if={key}&group={grouping}")), ("fixedname", format!("[{}]", targets_if[position].1)), ("order", position.to_string())],
            ));
            if first {
                items.push(entry(format!("Interfaces.{grouping}.{key}"), "Origin", vec![("url", format!("/interfaces.php?if={key}")), ("visibility", "hidden".into())]));
                first = false;
            }
        }
    }
    for (index, (key, descr)) in targets_wl.iter().enumerate() {
        items.push(entry("Interfaces.Wireless".into(), key, vec![("fixedname", format!("{descr} Status")), ("url", format!("/status_wireless.php?if={key}")), ("order", (100 + index).to_string())]));
    }
    items
}

// ---------------------------------------------------------------- controller

/// `getMenu($selected_uri)`: items with `isVisible` from the ACL.
fn menu(app: &App, selected: Option<&str>) -> Vec<View> {
    let Ok(document) = crate::load_config(app) else { return Vec::new() };
    let user = crate::session_user().unwrap_or_else(|| "root".into());
    menu_for(&document, &user, crate::client_addr(), selected)
}

fn menu_for(document: &Document, user: &str, remote: Option<std::net::IpAddr>, selected: Option<&str>) -> Vec<View> {
    let mut root = build(document);
    root.toggle_selected(selected.unwrap_or(""));
    let mut items = root.view_children();
    let map = crate::acl::page_map(&crate::models_root());
    let masks = crate::acl::url_masks(document, &map, user, remote);
    let allowed = |url: &str| masks.iter().any(|mask| crate::acl::url_match(url, mask));
    apply_acl(&mut items, &allowed);
    items
}

/// `applyACL()`: a leaf is visible when its url is accessible, a node when
/// one of its children is.
fn apply_acl(items: &mut [View], allowed: &dyn Fn(&str) -> bool) {
    for item in items.iter_mut() {
        if item.children.is_empty() {
            item.visible = allowed(&item.url);
        } else {
            apply_acl(&mut item.children, allowed);
            item.visible = item.children.iter().any(|child| child.visible);
        }
    }
}

/// `treeAction()`: the visible items (`menuToArray()`).
fn tree(app: &App, selected: Option<&str>) -> Value {
    to_array(&menu(app, selected))
}

fn to_array(items: &[View]) -> Value {
    Value::Array(
        items
            .iter()
            .filter(|item| item.visible)
            .map(|item| {
                let mut map = item.base();
                map.insert("Children".into(), to_array(&item.children));
                map.insert("isVisible".into(), json!(true));
                Value::Object(map)
            })
            .collect(),
    )
}

/// `searchAction()`: `search()` on `q` (when not null/""), then the visible
/// non-hidden nodes, children before their parent, with breadcrumbs.
fn search(app: &App, query: Option<&str>) -> Value {
    search_items(menu(app, None), query)
}

fn search_items(mut items: Vec<View>, query: Option<&str>) -> Value {
    if let Some(query) = query.filter(|query| !query.is_empty()) {
        search_names(&mut items, &query.to_lowercase());
    }
    let mut out = Vec::new();
    extract_leaves(&mut items, &mut out);
    Value::Array(out)
}

/// `search()`: `stripos($VisibleName, $query)`.
fn search_names(items: &mut [View], query: &str) {
    for item in items.iter_mut() {
        if item.visible_name.to_lowercase().contains(query) {
            continue;
        }
        if !item.children.is_empty() {
            search_names(&mut item.children, query);
            item.visible = item.children.iter().any(|child| child.visible);
        } else if item.visible {
            item.visible = false;
        }
    }
}

fn extract_leaves(items: &mut [View], out: &mut Vec<Value>) {
    for item in items.iter_mut() {
        if item.crumb.is_none() {
            item.crumb = Some((strip_tags(&item.visible_name), 1));
        }
        if !item.visible {
            continue;
        }
        let (crumb, depth) = item.crumb.clone().unwrap_or_default();
        if !item.children.is_empty() {
            for child in item.children.iter_mut() {
                child.crumb = Some((format!("{crumb}: {}", strip_tags(&child.visible_name)), depth + 1));
            }
            extract_leaves(&mut item.children, out);
        }
        if item.visibility != "hidden" {
            let mut map = item.base();
            map.insert("isVisible".into(), json!(true));
            map.insert("breadcrumb".into(), json!(crumb));
            map.insert("depth".into(), json!(depth));
            out.push(Value::Object(map));
        }
    }
}

/// `strip_tags()` for menu names.
fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for ch in text.chars() {
        match ch {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(ch),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The guest's menu inputs: 26.7 Menu.xml/ACL.xml (`core-26.7`), the two
    /// runtime collectors (`Menu.php`), and its interfaces/rules/users.
    fn models() -> std::path::PathBuf {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core-26.7/src/opnsense/mvc/app/models/OPNsense");
        let root = std::env::temp_dir().join(format!("opn-menu-models-{}", crate::tests::uuid_nonce()));
        for module in std::fs::read_dir(&source).unwrap().flatten() {
            for sub in ["Menu", "ACL"] {
                let from = module.path().join(sub);
                if !from.is_dir() {
                    continue;
                }
                let to = root.join("OPNsense").join(module.file_name()).join(sub);
                std::fs::create_dir_all(&to).unwrap();
                for file in std::fs::read_dir(&from).unwrap().flatten() {
                    std::fs::copy(file.path(), to.join(file.file_name())).unwrap();
                }
            }
        }
        for module in ["Firewall", "Interfaces"] {
            std::fs::write(root.join("OPNsense").join(module).join("Menu/Menu.php"), "<?php").unwrap();
        }
        crate::MODELS_OVERRIDE.with(|cell| *cell.borrow_mut() = Some(root.clone()));
        root
    }

    const CONFIG: &str = "<opnsense><system>\
        <group><name>admins</name><gid>1999</gid><member>0</member><priv>page-all</priv></group>\
        <user><name>root</name><uid>0</uid></user>\
        <user><name>agent-w2-test</name><uid>2000</uid><priv>page-firewall-aliases,page-diagnostics-arptable,page-firewall-rules</priv></user></system>\
        <interfaces><lan><enable>1</enable><if>vtnet0</if><ipaddr>10.0.2.15</ipaddr><subnet>24</subnet></lan>\
        <lo0><internal_dynamic>1</internal_dynamic><descr>Loopback</descr><enable>1</enable><if>lo0</if><virtual>1</virtual></lo0></interfaces>\
        <filter><scrub/></filter><nat><outbound><mode>automatic</mode></outbound></nat></opnsense>";

    fn fixture(name: &str) -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/lobby/menu").join(name);
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// Byte-equal JSON (key order included) or a short pointer to the first difference.
    fn same(left: &Value, right: &Value) -> bool {
        serde_json::to_string(left).unwrap() == serde_json::to_string(right).unwrap()
    }

    #[test]
    fn tree_and_search_match_php_for_root_and_a_restricted_user() {
        let models = models();
        let document = Document::parse(CONFIG).unwrap();
        let tree = to_array(&menu_for(&document, "root", None, None));
        assert!(same(&tree, &fixture("tree-root.json")), "root tree differs");
        let selected = to_array(&menu_for(&document, "root", None, Some("/ui/firewall/alias")));
        assert!(same(&selected, &fixture("tree-root-uri-alias.json")), "selected tree differs");
        assert!(same(&search_items(menu_for(&document, "root", None, None), None), &fixture("search-root.json")), "search differs");
        assert!(same(&search_items(menu_for(&document, "root", None, None), Some("rule")), &fixture("search-root-q-rule.json")), "search q=rule differs");
        let user = to_array(&menu_for(&document, "agent-w2-test", None, None));
        assert!(same(&user, &fixture("tree-agent-w2-test.json")), "restricted tree differs: {user}");
        assert!(same(&search_items(menu_for(&document, "agent-w2-test", None, None), Some("a")), &fixture("search-agent-w2-test-q-a.json")), "restricted search differs");
        // "0" is a query (`$query != null`), "" is not
        assert_eq!(search_items(menu_for(&document, "root", None, None), Some("0")), json!([]));
        assert!(same(&search_items(menu_for(&document, "root", None, None), Some("")), &fixture("search-root.json")));
        crate::MODELS_OVERRIDE.with(|cell| *cell.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(models);
    }

    #[test]
    fn append_merges_by_id_and_rekeys_on_order() {
        let mut root = MenuItem::new("root", 0);
        root.append("B", &[("order".into(), "20".into())]);
        root.append("A", &[]);
        root.append("B", &[("ORDER".into(), "5".into()), ("FixedName".into(), "Bee".into())]);
        let keys: Vec<&str> = root.children.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["00000_A", "00005_B"]);
        let view = root.view_children();
        assert_eq!((view[0].id.as_str(), view[1].visible_name.as_str()), ("A", "Bee"));
        assert_eq!(view[0].order, Order::Int(0), "an unset order stays the int 0");
        assert_eq!(view[1].order.json(), json!("5"));
        assert!(root.find_mut("b").is_some(), "findNodeByPath is case-insensitive");
    }

    #[test]
    fn selection_and_link_classes_follow_menu_item() {
        let mut root = MenuItem::new("root", 0);
        let top = root.append("Firewall", &[]);
        let rules = top.append("Rules", &[]);
        rules.append("lan", &[("url".into(), "/firewall_rules.php?if=lan".into())]);
        rules.append("Edit", &[("url".into(), "/firewall_rules_edit.php?if=lan&*".into()), ("visibility".into(), "hidden".into())]);
        root.toggle_selected("/firewall_rules_edit.php?if=lan&id=3");
        let view = root.view_children();
        assert!(view[0].selected && view[0].children[0].selected);
        assert_eq!(view[0].link_class, "list-group-item active-menu-title ");
        let edit = &view[0].children[0].children[0];
        assert!(edit.selected);
        assert_eq!(edit.link_class, format!("list-group-item menu-level-3-item active menu_ref_{} ", crate::areas::md5_hex(b"/firewall_rules_edit.php?if=lan&*")));
        // a dot is literal, `#` is not part of the match
        assert!(url_selects("/ui/core/firmware#status", "/ui/core/firmware"));
        assert!(!url_selects("/index.php", "/indexXphp"));
        assert!(url_selects("/?*", "/?x=1"));
    }

    #[test]
    fn interfaces_collector_adds_groups_members_and_origins() {
        let document = Document::parse("<o><interfaces><lan><if>a</if><descr>LAN</descr></lan><wan><if>b</if></wan><opt2><if>c</if><descr>Wifi</descr><wireless/></opt2></interfaces><ifgroups><ifgroupentry><ifname>edge</ifname><members>wan opt2</members><sequence>5</sequence></ifgroupentry></ifgroups></o>").unwrap();
        let items = interfaces_collect(&document);
        let short: Vec<(String, String)> = items.iter().map(|item| (item.root.clone(), item.id.clone())).collect();
        assert_eq!(
            short,
            [
                ("Interfaces".to_string(), "edge".to_string()),
                ("Interfaces".into(), "lan".into()),
                ("Interfaces.edge".into(), "wan".into()),
                ("Interfaces.edge.wan".into(), "Origin".into()),
                ("Interfaces.edge".into(), "opt2".into()),
                ("Interfaces.edge.opt2".into(), "Origin".into()),
                ("Interfaces.Wireless".into(), "opt2".into()),
            ]
        );
        assert_eq!(items[0].prop("order"), Some("5"));
        assert_eq!(items[1].prop("order"), Some("5"));
        assert_eq!(items[3].prop("visibility"), Some("hidden"));
        assert_eq!(items[6].prop("fixedname"), Some("Wifi Status"));
    }
}
