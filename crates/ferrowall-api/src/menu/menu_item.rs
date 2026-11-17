//! `Base/Menu/MenuItem.php`: one menu entry and its children.

use ferrowall_model::gettext::Catalog;
use md5::Digest;
use regex::Regex;
use serde_json::{json, Map, Value};

/// An item's `order`: `0` until one is set, then the text it was set to, as PHP keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Order {
    Unset,
    Text(String),
}

#[derive(Debug, Clone)]
pub struct MenuItem {
    id: String,
    visible_name: Name,
    order: Order,
    css_class: String,
    link_class: String,
    url: String,
    is_external: String,
    visibility: String,
    selected: bool,
    depth: u32,
    /// Children by their sort key (`%05d_<id>` of the order and id), in the order added.
    children: Vec<(String, MenuItem)>,
}

/// The name an item shows: `__construct()` and `setVisibleName()` pass theirs to
/// `gettext()`, `setFixedName()` keeps its own.
#[derive(Debug, Clone)]
enum Name {
    Msgid(String),
    Fixed(String),
}

impl Name {
    fn text<'a>(&'a self, catalog: &'a Catalog) -> &'a str {
        match self {
            Name::Msgid(msgid) => catalog.gettext(msgid),
            Name::Fixed(name) => name,
        }
    }
}

impl MenuItem {
    pub(crate) fn new(id: &str, depth: u32) -> MenuItem {
        MenuItem {
            id: id.to_string(),
            visible_name: Name::Msgid(id.to_string()),
            order: Order::Unset,
            css_class: String::new(),
            link_class: String::new(),
            url: String::new(),
            is_external: "N".to_string(),
            visibility: "all".to_string(),
            selected: false,
            depth,
            children: Vec::new(),
        }
    }

    /// `isVisible()`: anything but `delete`.
    fn is_visible(&self) -> bool {
        self.visibility != "delete"
    }

    /// The setters an XML attribute or a collector's property may name, in any case.
    fn set(&mut self, name: &str, value: &str) {
        match name.to_ascii_lowercase().as_str() {
            "order" => self.order = Order::Text(value.to_string()),
            "visibility" => self.visibility = value.to_string(),
            "visiblename" => self.visible_name = Name::Msgid(value.to_string()),
            "fixedname" => self.visible_name = Name::Fixed(value.to_string()),
            "cssclass" => self.css_class = value.to_string(),
            "linkclass" => self.link_class = value.to_string(),
            "url" => self.url = value.to_string(),
            "isexternal" => self.is_external = value.to_string(),
            _ => {}
        }
    }

    /// `sprintf("%05d", $order) . "_" . $id`.
    fn sort_key(&self) -> String {
        let order = match &self.order {
            Order::Unset => 0,
            Order::Text(text) => intval(text),
        };
        format!("{order:05}_{}", self.id)
    }

    /// `append()`: the child with this id (made when missing), given the properties, and
    /// moved to the end under its new sort key when that changed.
    pub(crate) fn append(&mut self, id: &str, properties: &[(String, String)]) -> &mut MenuItem {
        let at = match self.children.iter().position(|(_, child)| child.id == id) {
            Some(at) => at,
            None => {
                let child = MenuItem::new(id, self.depth + 1);
                self.children.push((String::new(), child));
                self.children.len() - 1
            }
        };
        for (name, value) in properties {
            self.children[at].1.set(name, value);
        }
        let key = self.children[at].1.sort_key();
        let at = if self.children[at].0.is_empty() {
            self.children[at].0 = key;
            at
        } else if self.children[at].0 != key {
            let (_, child) = self.children.remove(at);
            self.children.push((key, child));
            self.children.len() - 1
        } else {
            at
        };
        &mut self.children[at].1
    }

    /// `addXmlNode()`: the element's attributes as properties, then its children.
    pub(crate) fn add_xml_node(&mut self, node: &ferrowall_model::Element) {
        let properties: Vec<(String, String)> = node.attributes.clone();
        let item = self.append(&node.name, &properties);
        for child in node.elements() {
            item.add_xml_node(child);
        }
    }

    /// `findNodeByPath()`: dotted ids, each matched in any case among the visible children.
    pub(crate) fn find_mut(&mut self, path: &str) -> Option<&mut MenuItem> {
        let mut node = self;
        for id in path.split('.') {
            node = node
                .children
                .iter_mut()
                .map(|(_, child)| child)
                .find(|child| child.is_visible() && child.id.eq_ignore_ascii_case(id))?;
        }
        Some(node)
    }

    /// `toggleSelected()`: an item is selected when its URL (before any `#`, with `*` a
    /// wildcard) matches the whole of `url`, and so is every item above it. Returns whether
    /// anything below was selected.
    pub(crate) fn toggle_selected(&mut self, url: &str) -> bool {
        self.selected = false;
        let mut any = false;
        for (_, child) in &mut self.children {
            if !child.is_visible() {
                continue;
            }
            let below = child.toggle_selected(url);
            let own = !child.url.is_empty() && url_matches(&child.url, url);
            if below || own {
                child.selected = true;
                any = true;
            }
        }
        self.selected = any;
        any
    }

    /// `getLinkClass()`.
    fn css(&self) -> String {
        let mut css = vec!["list-group-item".to_string()];
        if !self.children.is_empty() && self.depth < 3 {
            if self.selected {
                let container = self
                    .children
                    .iter()
                    .any(|(_, child)| child.visibility == "all");
                css.push(
                    if container {
                        "active-menu-title"
                    } else {
                        "active"
                    }
                    .to_string(),
                );
            }
        } else {
            if self.depth == 3 {
                css.push("menu-level-3-item".to_string());
            }
            if self.selected {
                css.push("active".to_string());
            }
        }
        if !self.url.is_empty() {
            let digest = md5::Md5::digest(self.url.as_bytes());
            let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
            css.push(format!("menu_ref_{hex}"));
        }
        format!("{} {}", css.join(" "), self.link_class)
    }

    /// `getChildren()`: the visible children in sort-key order, each with its getters'
    /// values, as `MenuController` receives them.
    pub(crate) fn entries(&self, catalog: &Catalog) -> Vec<Entry> {
        let mut children: Vec<&(String, MenuItem)> = self
            .children
            .iter()
            .filter(|(_, child)| child.is_visible())
            .collect();
        children.sort_by(|(a, _), (b, _)| a.cmp(b));
        children
            .into_iter()
            .map(|(_, child)| {
                let order = match &child.order {
                    Order::Unset => json!(0),
                    Order::Text(text) => json!(text),
                };
                let mut fields = Map::new();
                fields.insert("Id".into(), json!(child.id));
                fields.insert("Depth".into(), json!(child.depth));
                fields.insert("Order".into(), order);
                fields.insert(
                    "VisibleName".into(),
                    json!(child.visible_name.text(catalog)),
                );
                fields.insert("CssClass".into(), json!(child.css_class));
                fields.insert("LinkClass".into(), json!(child.css()));
                fields.insert("Url".into(), json!(child.url));
                fields.insert("IsExternal".into(), json!(child.is_external));
                fields.insert("Visibility".into(), json!(child.visibility));
                fields.insert("Selected".into(), json!(child.selected));
                Entry {
                    fields,
                    children: child.entries(catalog),
                    is_visible: false,
                }
            })
            .collect()
    }
}

/// One item as `MenuController` works on it: the getters' values, the children, and the
/// `isVisible` it adds.
#[derive(Debug, Clone)]
pub struct Entry {
    pub fields: Map<String, Value>,
    pub children: Vec<Entry>,
    pub is_visible: bool,
}

impl Entry {
    pub fn text(&self, name: &str) -> &str {
        self.fields.get(name).and_then(Value::as_str).unwrap_or("")
    }
}

/// `str_replace(['.', '*', '?', '@'], ['\.', '.*', '\?', '\@'], $url)` as a whole-string
/// pattern; one that doesn't compile matches nothing.
fn url_matches(item_url: &str, url: &str) -> bool {
    let item_url = item_url.split('#').next().unwrap_or("");
    let pattern = item_url
        .replace('.', "\\.")
        .replace('*', ".*")
        .replace('?', "\\?");
    Regex::new(&format!("^{pattern}$")).is_ok_and(|regex| regex.is_match(url))
}

/// PHP's `(int)` of a string: leading whitespace, a sign and digits; 0 otherwise.
fn intval(text: &str) -> i64 {
    let text = text.trim_start();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    digits.parse::<i64>().map_or(0, |value| sign * value)
}
