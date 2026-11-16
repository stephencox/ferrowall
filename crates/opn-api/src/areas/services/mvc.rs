//! `ApiMutableModelControllerBase` as the PHP controllers use it: `getNodes()`
//! output (list fields as `{key: {value, selected}}`), `setNodes()` input,
//! `searchBase` (raw values plus `%field` descriptions, sort, paging and
//! search phrase), and the item `get/add/set/del/toggle` bases.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;

use opn_model::{ArrayItem, Bound, Catalog, Document, Element, FieldKind, FieldSpec, Model, NodeKind, NodeSchema, NodeValue};
use serde_json::{json, Map, Value};

use super::pcre::preg_match;
use crate::App;

/// One model file plus its raw `<items>` tree (for the field settings the
/// schema does not keep: `BlankDesc`, relation `display`, filters, ...).
pub struct Mvc {
    pub model: Model,
    items: Element,
    pub class: String,
}

impl Mvc {
    /// `rel` is the model path under the models root, e.g. `OPNsense/Unbound/Unbound.xml`.
    pub fn load(rel: &str) -> Result<Mvc, String> {
        let path = crate::models_root().join(rel);
        let text = std::fs::read_to_string(&path).map_err(|err| format!("{}: {err}", path.display()))?;
        let model = Model::parse(&text).map_err(|err| err.to_string())?;
        let raw = Document::parse(&text).map_err(|err| err.to_string())?;
        let items = raw.root.child("items").cloned().unwrap_or_else(|| Element::new("items"));
        let class = rel.trim_end_matches(".xml").replace('/', ".");
        Ok(Mvc { model, items, class })
    }

    /// Model class name (`OPNsense.monit.monit`) to a model file, case-insensitively.
    pub fn load_class(class: &str) -> Result<Mvc, String> {
        let mut dir = crate::models_root();
        let parts: Vec<&str> = class.split(['.', '\\']).filter(|part| !part.is_empty()).collect();
        let mut rel = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let last = index + 1 == parts.len();
            let wanted = if last { format!("{part}.xml") } else { part.to_string() };
            let found = std::fs::read_dir(&dir)
                .map_err(|err| err.to_string())?
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .find(|name| name.eq_ignore_ascii_case(&wanted))
                .ok_or_else(|| format!("model {class} not found"))?;
            dir = dir.join(&found);
            rel.push(found);
        }
        Mvc::load(&rel.join("/"))
    }

    fn raw_at(&self, path: &str) -> Option<&Element> {
        let mut element = &self.items;
        for step in path.split('.').filter(|step| !step.is_empty()) {
            element = element.child(step)?;
        }
        Some(element)
    }
}

/// What option lists are built from: the config document, configd payloads
/// fetched up front, and the models relation fields point to.
pub struct Ctx<'a> {
    pub doc: &'a Document,
    pub populated: HashMap<String, Value>,
    relations: RefCell<HashMap<String, Vec<(String, String)>>>,
}

impl<'a> Ctx<'a> {
    pub fn new(doc: &'a Document) -> Self {
        Ctx { doc, populated: HashMap::new(), relations: RefCell::new(HashMap::new()) }
    }

    /// Run the `ConfigdPopulateAct` actions the model's list fields name.
    pub async fn prefetch(&mut self, app: &App, mvc: &Mvc) {
        let mut acts = Vec::new();
        collect_populate(&mvc.items, &mut acts);
        for act in acts {
            if self.populated.contains_key(&act) {
                continue;
            }
            let reply = crate::configd::run(&app.inner.configd_socket, &act).await.unwrap_or_default();
            let value = serde_json::from_str(reply.trim()).unwrap_or(Value::Null);
            self.populated.insert(act, value);
        }
    }
}

fn collect_populate(element: &Element, out: &mut Vec<String>) {
    for child in element.element_children() {
        if child.name == "ConfigdPopulateAct" {
            let act = child.text();
            if !act.is_empty() && !out.contains(&act) {
                out.push(act);
            }
        } else {
            collect_populate(child, out);
        }
    }
}

fn raw_text(raw: Option<&Element>, name: &str) -> String {
    raw.and_then(|raw| raw.child(name)).map(Element::text).unwrap_or_default()
}

fn short_type(spec: &FieldSpec) -> &str {
    spec.type_name.rsplit(['\\', '.']).next().unwrap_or(&spec.type_name)
}

/// The option list of a `BaseListField`, or `None` for any other field.
pub fn list_options(ctx: &Ctx, mvc: &Mvc, spec: &FieldSpec, raw: Option<&Element>) -> Option<Vec<(String, String)>> {
    let short = short_type(spec);
    let options = match short {
        "InterfaceField" if !spec.type_name.starts_with('.') || spec.kind == FieldKind::Interface => {
            interface_options(ctx.doc, spec, raw)
        }
        "UnboundInterfaceField" => unbound_interfaces(ctx.doc),
        "ModelRelationField" => relation_options(ctx, mvc, raw),
        "CertificateField" => certificate_options(ctx.doc, raw),
        "JsonKeyValueStoreField" => json_store_options(ctx, raw),
        "AuthGroupField" => group_options(ctx.doc),
        "AuthenticationServerField" => auth_server_options(ctx.doc),
        "PolicyContentField" => policy_content_options(ctx),
        "VirtualIPField" => vip_options(ctx.doc, raw),
        _ => match spec.kind {
            FieldKind::Option | FieldKind::Protocol | FieldKind::Country | FieldKind::ConfigdAction => spec.options.clone(),
            _ => return None,
        },
    };
    Some(options)
}

fn interface_options(doc: &Document, spec: &FieldSpec, raw: Option<&Element>) -> Vec<(String, String)> {
    let Some(interfaces) = doc.root.child("interfaces") else {
        return Vec::new();
    };
    let allow_dynamic = match raw_text(raw, "AllowDynamic").to_uppercase().as_str() {
        "Y" => 1,
        "S" => 2,
        _ => spec.rules.allow_dynamic,
    };
    let filters: Vec<(String, String)> = raw
        .and_then(|raw| raw.child("Filters").or_else(|| raw.child("filters")))
        .map(|filters| filters.element_children().map(|item| (item.name.clone(), item.text())).collect())
        .unwrap_or_default();
    let mut rows: Vec<(String, Element)> = Vec::new();
    let mut devices: HashMap<String, String> = HashMap::new();
    for node in interfaces.element_children() {
        let dynamic = !php_empty(&raw_text(Some(node), "internal_dynamic"));
        if allow_dynamic == 0 && dynamic {
            continue;
        }
        if allow_dynamic == 2 && dynamic && php_empty(&raw_text(Some(node), "ipaddr")) && php_empty(&raw_text(Some(node), "ipaddrv6")) {
            continue;
        }
        let device = raw_text(Some(node), "if");
        if !device.is_empty() {
            devices.insert(device, node.name.clone());
        }
        rows.push((node.name.clone(), node.clone()));
    }
    if raw_text(raw, "AddParentDevices").eq_ignore_ascii_case("y") {
        let mut parents: Vec<(String, Vec<String>)> = Vec::new();
        let mut push = |parent: String, member: String| match parents.iter_mut().find(|(name, _)| *name == parent) {
            Some((_, list)) => list.push(member),
            None => parents.push((parent, vec![member])),
        };
        for lagg in doc.root.child("laggs").map(|node| node.element_children().collect::<Vec<_>>()).unwrap_or_default() {
            for member in raw_text(Some(lagg), "members").split(',').filter(|member| !member.is_empty()) {
                push(member.to_string(), raw_text(Some(lagg), "laggif"));
            }
        }
        for vlan in doc.root.child("vlans").map(|node| node.element_children().collect::<Vec<_>>()).unwrap_or_default() {
            push(raw_text(Some(vlan), "if"), raw_text(Some(vlan), "vlanif"));
        }
        for (parent, members) in parents {
            if devices.contains_key(&parent) {
                continue;
            }
            let mut node = Element::new(parent.clone());
            let mut enable = "0".to_string();
            for member in members {
                if let Some(key) = devices.get(&member) {
                    if let Some((_, configured)) = rows.iter().find(|(name, _)| name == key) {
                        let value = raw_text(Some(configured), "enable");
                        if !php_empty(&value) {
                            enable = value;
                        }
                    }
                }
            }
            node.append_element("enable").set_text(&enable);
            node.append_element("descr").set_text(&format!("[{parent}]"));
            node.append_element("if").set_text(&parent);
            rows.push((parent, node));
        }
    }
    let mut options = Vec::new();
    for (key, node) in rows {
        let matched = filters.iter().all(|(field, pattern)| {
            let data = node.child(field).map(Element::text).unwrap_or_else(|| "0".into());
            preg_match(pattern, &data)
        });
        if matched {
            let descr = raw_text(Some(&node), "descr");
            options.push((key.clone(), if descr.is_empty() { key.to_uppercase() } else { descr }));
        }
    }
    natcasesort(&mut options);
    options
}

fn unbound_interfaces(doc: &Document) -> Vec<(String, String)> {
    let mut options = Vec::new();
    for node in doc.root.child("interfaces").map(|node| node.element_children().collect::<Vec<_>>()).unwrap_or_default() {
        if php_empty(&raw_text(Some(node), "virtual")) && node.child("virtual").is_none_or(|virt| php_empty(&virt.text())) {
            let descr = raw_text(Some(node), "descr");
            options.push((node.name.clone(), if descr.is_empty() { node.name.to_uppercase() } else { descr }));
        }
    }
    if let Some(openvpn) = doc.root.child("openvpn") {
        for setting in openvpn.element_children() {
            if !setting.has_element_child() {
                continue;
            }
            let mode = &setting.name;
            let letter = mode.chars().nth(8).map(String::from).unwrap_or_default();
            let kind: String = mode.chars().skip(8).take(6).collect();
            let vpnid = raw_text(Some(setting), "vpnid");
            let descr = raw_text(Some(setting), "description");
            options.push((
                format!("ovpn{letter}{vpnid}"),
                format!("OpenVPN {kind} ({})", if descr.is_empty() { vpnid.clone() } else { descr }),
            ));
        }
    }
    natcasesort(&mut options);
    options
}

fn relation_options(ctx: &Ctx, mvc: &Mvc, raw: Option<&Element>) -> Vec<(String, String)> {
    let Some(models) = raw.and_then(|raw| raw.child("Model")) else {
        return Vec::new();
    };
    let sorted = raw_text(raw, "Sorted").eq_ignore_ascii_case("y");
    let mut options = Vec::new();
    for source in models.element_children() {
        let class = raw_text(Some(source), "source");
        let items = raw_text(Some(source), "items");
        let display = raw_text(Some(source), "display");
        if class.is_empty() || items.is_empty() || display.is_empty() {
            continue;
        }
        let format = raw_text(Some(source), "display_format");
        let format = if format.is_empty() { "%s".to_string() } else { format };
        let filters: Vec<(String, String)> = source
            .child("filters")
            .map(|filters| filters.element_children().map(|item| (item.name.clone(), item.text())).collect())
            .unwrap_or_default();
        let key = format!("{class}|{items}|{display}|{format}|{filters:?}");
        if let Some(cached) = ctx.relations.borrow().get(&key) {
            options.extend(cached.clone());
            continue;
        }
        let mut found = Vec::new();
        let loaded;
        let target = if class.eq_ignore_ascii_case(&mvc.class) {
            mvc
        } else {
            match Mvc::load_class(&class) {
                Ok(other) => {
                    loaded = other;
                    &loaded
                }
                Err(_) => continue,
            }
        };
        let bound = target.model.bind(ctx.doc);
        if let (Ok(rows), Ok(schema)) = (target.model.array(&bound, &items), target.model.item_schema(&items)) {
            for item in rows {
                let mut flat = Map::new();
                flatten_described(schema, &item.children, "", &mut flat);
                if filters.iter().any(|(field, pattern)| {
                    flat.get(field).and_then(Value::as_str).is_some_and(|data| !data.is_empty() && !preg_match(pattern, data))
                }) {
                    continue;
                }
                let parts: Vec<String> = display
                    .split(',')
                    .map(|name| {
                        flat.get(&format!("%{name}"))
                            .or_else(|| flat.get(name))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string()
                    })
                    .collect();
                found.push((item.uuid.clone(), vsprintf(&format, &parts)));
            }
        }
        if !sorted {
            natcasesort(&mut found);
        }
        ctx.relations.borrow_mut().insert(key, found.clone());
        options.extend(found);
    }
    options
}

/// Static descriptions only (no nested relations), as the relation display needs.
fn flatten_described(schema: &[NodeSchema], nodes: &[(String, NodeValue)], prefix: &str, out: &mut Map<String, Value>) {
    for (name, value) in nodes {
        let Some(node) = schema.iter().find(|node| &node.name == name) else { continue };
        let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}.{name}") };
        match (&node.kind, value) {
            (NodeKind::Container { children }, NodeValue::Container(inner)) => flatten_described(children, inner, &path, out),
            (NodeKind::Leaf(spec), NodeValue::Leaf(text)) => {
                // The value, then its description, as UIModelGrid builds a row.
                out.insert(path.clone(), Value::String(text.clone()));
                if !spec.options.is_empty() {
                    let descr = describe_values(&spec.options, text);
                    if &descr != text {
                        out.insert(format!("%{path}"), Value::String(descr));
                    }
                }
            }
            _ => {}
        }
    }
}

fn certificate_options(doc: &Document, raw: Option<&Element>) -> Vec<(String, String)> {
    let kind = raw_text(raw, "Type");
    let tag = if kind.is_empty() { "cert".to_string() } else { kind };
    let mut options: Vec<(String, String)> = doc
        .root
        .children_named(&tag)
        .map(|node| (raw_text(Some(node), "refid"), raw_text(Some(node), "descr")))
        .filter(|(refid, _)| !refid.is_empty())
        .collect();
    natcasesort(&mut options);
    options
}

fn json_store_options(ctx: &Ctx, raw: Option<&Element>) -> Vec<(String, String)> {
    let act = raw_text(raw, "ConfigdPopulateAct");
    let mut data = ctx.populated.get(&act).cloned().unwrap_or(Value::Null);
    if data.is_null() {
        let file = raw_text(raw, "SourceFile");
        if !file.is_empty() {
            data = std::fs::read_to_string(&file).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null);
        }
    }
    let mut options = Vec::new();
    if let Some(map) = data.as_object() {
        for (key, value) in map {
            let label = match value {
                Value::String(text) => text.clone(),
                // grouped form `{"Group": {"id": "Label", ...}}`: the group's entries are the options.
                Value::Object(inner) if !inner.contains_key("value") => {
                    for (subkey, subval) in inner {
                        options.push((subkey.clone(), subval.as_str().map(str::to_string).unwrap_or_else(|| subval.to_string())));
                    }
                    continue;
                }
                Value::Object(inner) => inner.get("value").and_then(Value::as_str).unwrap_or(key).to_string(),
                other => other.to_string(),
            };
            options.push((key.clone(), label));
        }
    }
    if !raw_text(raw, "SortByValue").eq_ignore_ascii_case("y") {
        options.sort_by(|left, right| natcmp(&left.0, &right.0));
    } else {
        natcasesort(&mut options);
    }
    options
}

/// JSON store entries `{key: {value, optgroup: "optgroup1"}}`, the group label from the mock `OptionValues`.
fn json_store_groups(ctx: &Ctx, raw: Option<&Element>) -> Vec<(String, String)> {
    let act = raw_text(raw, "ConfigdPopulateAct");
    let labels = raw.and_then(|raw| raw.child("OptionValues"));
    let mut out = Vec::new();
    if let Some(map) = ctx.populated.get(&act).and_then(Value::as_object) {
        for (key, value) in map {
            if let Some(inner) = value.as_object().filter(|inner| !inner.contains_key("value")) {
                // grouped form: `gettext($key)` is the optgroup of every entry in the group.
                out.extend(inner.keys().map(|subkey| (subkey.clone(), key.clone())));
                continue;
            }
            if let Some(group) = value.get("optgroup").and_then(Value::as_str) {
                let label = labels.and_then(|labels| labels.child(group)).map(Element::text).unwrap_or_else(|| group.to_string());
                out.push((key.clone(), label));
            }
        }
    }
    out
}

fn vip_options(doc: &Document, raw: Option<&Element>) -> Vec<(String, String)> {
    let kind = raw_text(raw, "type");
    let kind = if kind.is_empty() { "*".to_string() } else { kind };
    let legacy = raw_text(raw, "key") != "mvc";
    let mut options = Vec::new();
    for vip in doc.root.child("virtualip").map(|node| node.children_named("vip").collect::<Vec<_>>()).unwrap_or_default() {
        let mode = raw_text(Some(vip), "mode");
        if kind != "*" && !kind.split(',').any(|item| item == mode) {
            continue;
        }
        let interface = raw_text(Some(vip), "interface");
        let name = doc.root.child(&interface).and_then(|node| node.child("descr")).map(Element::text).unwrap_or(interface);
        let (subnet, descr, vhid) = (raw_text(Some(vip), "subnet"), raw_text(Some(vip), "descr"), raw_text(Some(vip), "vhid"));
        let caption = if vhid.is_empty() { format!("[{subnet}] {descr} on {name}") } else { format!("[{subnet}] {descr} on {name} (vhid {vhid})") };
        let key = if legacy { subnet } else { vip.attr("uuid").unwrap_or("").to_string() };
        options.push((key, caption));
    }
    natcasesort(&mut options);
    options
}

fn group_options(doc: &Document) -> Vec<(String, String)> {
    let mut options: Vec<(String, String)> = doc
        .root
        .child("system")
        .map(|system| {
            system
                .children_named("group")
                .map(|group| (raw_text(Some(group), "gid"), raw_text(Some(group), "name")))
                .collect()
        })
        .unwrap_or_default();
    natcasesort(&mut options);
    options
}

fn auth_server_options(doc: &Document) -> Vec<(String, String)> {
    let mut options = vec![("Local Database".to_string(), "Local Database".to_string())];
    if let Some(system) = doc.root.child("system") {
        for server in system.children_named("authserver") {
            let name = raw_text(Some(server), "name");
            if !name.is_empty() {
                options.push((name.clone(), name));
            }
        }
    }
    options
}

fn policy_content_options(ctx: &Ctx) -> Vec<(String, String)> {
    let mut options = Vec::new();
    if let Some(map) = ctx.populated.get("ids list rulemetadata").and_then(Value::as_object) {
        for (property, values) in map {
            for value in values.as_array().cloned().unwrap_or_default() {
                let value = value.as_str().map(String::from).unwrap_or_else(|| value.to_string());
                options.push((format!("{property}.{value}"), value));
            }
        }
    }
    options
}

pub fn php_empty(value: &str) -> bool {
    value.is_empty() || value == "0"
}

fn vsprintf(format: &str, parts: &[String]) -> String {
    let mut out = String::new();
    let mut index = 0;
    let mut rest = format;
    while let Some(at) = rest.find("%s") {
        out.push_str(&rest[..at]);
        out.push_str(parts.get(index).map(String::as_str).unwrap_or(""));
        index += 1;
        rest = &rest[at + 2..];
    }
    out.push_str(rest);
    out
}

/// PHP `natcasesort` on the labels (stable on ties).
pub fn natcasesort(options: &mut [(String, String)]) {
    options.sort_by(|left, right| natcmp(&left.1.to_lowercase(), &right.1.to_lowercase()));
}

/// `strnatcmp`: digit runs compare by value.
pub fn natcmp(left: &str, right: &str) -> Ordering {
    let (mut a, mut b) = (left.chars().peekable(), right.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut left_num = String::new();
                while let Some(ch) = a.peek().copied().filter(char::is_ascii_digit) {
                    left_num.push(ch);
                    a.next();
                }
                let mut right_num = String::new();
                while let Some(ch) = b.peek().copied().filter(char::is_ascii_digit) {
                    right_num.push(ch);
                    b.next();
                }
                let left_trim = left_num.trim_start_matches('0');
                let right_trim = right_num.trim_start_matches('0');
                let order = left_trim.len().cmp(&right_trim.len()).then_with(|| left_trim.cmp(right_trim));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                a.next();
                b.next();
            }
        }
    }
}

fn describe_values(options: &[(String, String)], value: &str) -> String {
    value
        .split(',')
        .filter(|item| !item.is_empty())
        .map(|item| options.iter().find(|(key, _)| key == item).map(|(_, label)| label.clone()).unwrap_or_else(|| item.to_string()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn as_list(spec: &FieldSpec, raw: Option<&Element>) -> bool {
    let tag = raw_text(raw, "AsList");
    if !tag.is_empty() {
        return tag.eq_ignore_ascii_case("y");
    }
    spec.rules.as_list || short_type(spec) == "CSVListField"
}

fn separator(spec: &FieldSpec, raw: Option<&Element>) -> String {
    let tag = raw_text(raw, "FieldSeparator");
    if !tag.is_empty() {
        return tag;
    }
    if spec.rules.separator.is_empty() { ",".into() } else { spec.rules.separator.clone() }
}

/// `OptionValues` groups (`<opt1 value="General Blocklists"><atf>..</atf></opt1>`): option key -> group label.
fn option_groups(raw: Option<&Element>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(values) = raw.and_then(|raw| raw.child("OptionValues")) {
        for group in values.element_children().filter(|child| child.has_element_child()) {
            let label = group.attr("value").map(String::from).unwrap_or_else(|| group.name.clone());
            for option in group.element_children() {
                out.push((option.attr("value").map(String::from).unwrap_or_else(|| option.name.clone()), label.clone()));
            }
        }
    }
    out
}

/// `BaseField::getNodeData()` for one leaf.
fn leaf_data(ctx: &Ctx, mvc: &Mvc, spec: &FieldSpec, raw: Option<&Element>, text: &str) -> Value {
    if spec.kind == FieldKind::UpdateOnly {
        return Value::String(String::new());
    }
    if let Some(options) = list_options(ctx, mvc, spec, raw) {
        let mut out = Map::new();
        let multiple = spec.multiple || raw_text(raw, "Multiple").eq_ignore_ascii_case("y");
        let selected: Vec<&str> = text.split(',').collect();
        if !spec.required && !multiple {
            let blank = raw_text(raw, "BlankDesc");
            out.insert(
                String::new(),
                json!({"value": if blank.is_empty() { "None".to_string() } else { blank }, "selected": i32::from(text.is_empty())}),
            );
        }
        let mut groups = option_groups(raw);
        if short_type(spec) == "JsonKeyValueStoreField" {
            groups.extend(json_store_groups(ctx, raw));
        }
        for (key, label) in options {
            let hit = i32::from(selected.contains(&key.as_str()));
            let mut entry = json!({"value": label, "selected": hit});
            if let Some(group) = groups.iter().find(|(member, _)| *member == key).map(|(_, group)| group.clone()) {
                entry["optgroup"] = json!(group);
            }
            out.insert(key, entry);
        }
        return Value::Object(out);
    }
    if as_list(spec, raw) {
        let mut out = Map::new();
        for entry in text.split(separator(spec, raw).as_str()) {
            out.insert(entry.to_string(), json!({"value": entry, "selected": 1}));
        }
        return Value::Object(out);
    }
    Value::String(text.to_string())
}

/// `getNodes()` for a list of nodes under `raw`.
pub fn nodes_json(ctx: &Ctx, mvc: &Mvc, schema: &[NodeSchema], raw: Option<&Element>, nodes: &[(String, NodeValue)]) -> Value {
    let mut out = Map::new();
    for (name, value) in nodes {
        let Some(node) = schema.iter().find(|node| &node.name == name) else { continue };
        let raw_child = raw.and_then(|raw| raw.child(name));
        let data = match (&node.kind, value) {
            (NodeKind::Container { children }, NodeValue::Container(inner)) => nodes_json(ctx, mvc, children, raw_child, inner),
            (NodeKind::Array { children, .. }, NodeValue::Array(items)) => {
                let mut map = Map::new();
                for item in items {
                    map.insert(item.uuid.clone(), nodes_json(ctx, mvc, children, raw_child, &item.children));
                }
                Value::Object(map)
            }
            (NodeKind::Leaf(spec), NodeValue::Leaf(text)) => leaf_data(ctx, mvc, spec, raw_child, text),
            _ => continue,
        };
        out.insert(name.clone(), data);
    }
    Value::Object(out)
}

/// `getFlatNodes()` + `getDescription()`: raw values and `%field` labels.
fn flat_row(ctx: &Ctx, mvc: &Mvc, schema: &[NodeSchema], raw: Option<&Element>, nodes: &[(String, NodeValue)], prefix: &str, row: &mut Map<String, Value>) {
    for (name, value) in nodes {
        let Some(node) = schema.iter().find(|node| &node.name == name) else { continue };
        let raw_child = raw.and_then(|raw| raw.child(name));
        let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}.{name}") };
        match (&node.kind, value) {
            (NodeKind::Container { children }, NodeValue::Container(inner)) => {
                flat_row(ctx, mvc, children, raw_child, inner, &path, row)
            }
            (NodeKind::Leaf(spec), NodeValue::Leaf(text)) => {
                let shown = if spec.kind == FieldKind::UpdateOnly { String::new() } else { text.clone() };
                // The value, then its description, as UIModelGrid builds a row.
                row.insert(path.clone(), Value::String(shown.clone()));
                if let Some(options) = list_options(ctx, mvc, spec, raw_child) {
                    let descr = describe_values(&options, text);
                    if descr != shown {
                        row.insert(format!("%{path}"), Value::String(descr));
                    }
                }
            }
            _ => {}
        }
    }
}

fn int_param(body: &Value, name: &str, default: i64) -> i64 {
    match body.get(name) {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(default),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(default),
        _ => default,
    }
}

pub fn search_phrase(body: &Value) -> String {
    match body.get("searchPhrase") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

/// `(field, descending)` from bootgrid's `sort: {field: "asc"|"desc"}`.
pub fn sort_param(body: &Value) -> Option<(String, bool)> {
    let map = body.get("sort")?.as_object()?;
    let (key, dir) = map.iter().next()?;
    Some((key.clone(), dir.as_str() == Some("desc")))
}

fn is_uuid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5
        && [8, 4, 4, 4, 12].iter().zip(&parts).all(|(len, part)| part.len() == *len)
        && value.chars().all(|ch| ch == '-' || ch.is_ascii_hexdigit())
}

pub type Filter<'f> = &'f (dyn Fn(&Map<String, Value>) -> bool + Sync);

/// `searchBase($path, $fields, $defaultSort, $filter_funct)`.
/// `searchBase` arguments: model path, field list, default sort field.
pub struct SearchSpec<'s> {
    pub path: &'s str,
    pub fields: Option<&'s [&'s str]>,
    pub default_sort: Option<&'s str>,
}

pub fn search_rows(ctx: &Ctx, mvc: &Mvc, bound: &Bound, spec: SearchSpec, filter: Option<Filter>, body: &Value) -> Value {
    let SearchSpec { path, fields, default_sort } = spec;
    let (Ok(items), Ok(schema)) = (mvc.model.array(bound, path), mvc.model.item_schema(path)) else {
        return json!({"rows": [], "rowCount": 0, "total": 0, "current": 1});
    };
    let raw = mvc.raw_at(path);
    let mut fields: Vec<String> = match fields {
        Some(list) => list.iter().map(|field| field.to_string()).collect(),
        None => items.first().map(|item| item.children.iter().map(|(name, _)| name.clone()).collect()).unwrap_or_default(),
    };
    let tokens: Vec<String> = search_phrase(body).split(' ').filter(|token| !token.is_empty()).map(String::from).collect();
    if tokens.iter().any(|token| is_uuid(token)) && !fields.iter().any(|field| field == "uuid") {
        fields.push("uuid".into());
    }
    let mut rows: Vec<Map<String, Value>> = Vec::new();
    for item in items {
        let mut row = Map::new();
        row.insert("uuid".into(), Value::String(item.uuid.clone()));
        flat_row(ctx, mvc, schema, raw, &item.children, "", &mut row);
        if filter.is_some_and(|keep| !keep(&row)) {
            continue;
        }
        rows.push(row);
    }
    let sort = sort_param(body).or_else(|| default_sort.map(|field| (field.to_string(), false)));
    if let Some((key, descending)) = sort {
        let value = |row: &Map<String, Value>| {
            row.get(&format!("%{key}")).or_else(|| row.get(&key)).and_then(Value::as_str).unwrap_or("").to_lowercase()
        };
        rows.sort_by(|left, right| {
            let order = natcmp(&value(left), &value(right));
            if descending { order.reverse() } else { order }
        });
    }
    let matched: Vec<Map<String, Value>> = rows
        .into_iter()
        .filter(|row| {
            tokens.iter().all(|token| {
                let needle = token.to_lowercase();
                fields.iter().any(|field| {
                    let item = row.get(&format!("%{field}")).or_else(|| row.get(field)).and_then(Value::as_str).unwrap_or("");
                    !item.is_empty() && item.to_lowercase().contains(&needle)
                })
            })
        })
        .collect();
    let per_page = int_param(body, "rowCount", -1);
    let current = int_param(body, "current", 1);
    let total = matched.len();
    let shown: Vec<Value> = if per_page < 0 {
        matched.into_iter().map(Value::Object).collect()
    } else {
        let skip = (per_page * (current - 1)).max(0) as usize;
        matched.into_iter().skip(skip).take(per_page as usize).map(Value::Object).collect()
    };
    json!({"rows": shown, "rowCount": shown.len(), "total": total, "current": current})
}

/// `searchRecordsetBase` over plain records (leases, sessions, status rows).
pub fn search_recordset(records: Vec<Value>, body: &Value, default_sort: Option<&str>) -> Value {
    let per_page = int_param(body, "rowCount", 9999);
    let mut records = records;
    let per_page = if per_page == -1 { records.len() as i64 } else { per_page };
    let current = int_param(body, "current", 1);
    let clauses: Vec<String> = search_phrase(body).split_whitespace().map(|clause| clause.to_lowercase()).collect();
    if let Some((key, descending)) = sort_param(body).or_else(|| default_sort.map(|key| (key.to_string(), false))) {
        let text = |record: &Value| match record.get(&key) {
            Some(Value::String(text)) => text.to_lowercase(),
            Some(Value::Null) | None => String::new(),
            Some(other) => other.to_string(),
        };
        records.sort_by(|left, right| {
            let order = natcmp(&text(left), &text(right));
            if descending { order.reverse() } else { order }
        });
    }
    let matched: Vec<Value> = records
        .into_iter()
        .filter(|record| {
            clauses.iter().all(|clause| {
                record.as_object().is_some_and(|map| {
                    map.values().any(|value| {
                        let text = match value {
                            Value::String(text) => text.clone(),
                            Value::Null => String::new(),
                            other => flatten_text(other),
                        };
                        text.to_lowercase().contains(clause)
                    })
                })
            })
        })
        .collect();
    let total = matched.len();
    let skip = (per_page * (current - 1)).max(0) as usize;
    let rows: Vec<Value> = matched.into_iter().skip(skip).take(per_page.max(0) as usize).collect();
    json!({"total": total, "rowCount": rows.len(), "current": current, "rows": rows})
}

fn flatten_text(value: &Value) -> String {
    match value {
        Value::Array(items) => items.iter().map(flatten_text).collect::<Vec<_>>().join(" "),
        Value::Object(map) => map.values().map(flatten_text).collect::<Vec<_>>().join(" "),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Everything one PHP request against one model needs.
pub struct Session {
    pub mvc: Mvc,
    pub doc: Document,
    pub bound: Bound,
    /// `service list` from configd, for the models whose validation checks DNS ports.
    pub services: Option<Value>,
}

impl Session {
    pub fn open(app: &App, rel: &str) -> Result<Session, String> {
        let mvc = Mvc::load(rel)?;
        let doc = crate::load_config(app)?;
        let bound = mvc.model.bind(&doc);
        let mut session = Session { mvc, doc, bound, services: None };
        if rel == super::unbound::MODEL {
            super::unbound::reflect_aliases(&mut session);
        }
        Ok(session)
    }

    /// The model as `getNodes()` returns it.
    pub fn nodes(&self, ctx: &Ctx) -> Value {
        phpify(nodes_json(ctx, &self.mvc, &self.mvc.model.items, Some(&self.mvc.items), &self.bound.nodes))
    }

    /// `getNodeByReference($path)->getNodes()`.
    pub fn nodes_at(&self, ctx: &Ctx, path: &str) -> Value {
        phpify(self.nodes_at_raw(ctx, path))
    }

    fn nodes_at_raw(&self, ctx: &Ctx, path: &str) -> Value {
        let mut schema: &[NodeSchema] = &self.mvc.model.items;
        let mut nodes: &[(String, NodeValue)] = &self.bound.nodes;
        let mut raw: Option<&Element> = Some(&self.mvc.items);
        let steps: Vec<&str> = path.split('.').filter(|step| !step.is_empty()).collect();
        let mut index = 0;
        while index < steps.len() {
            let step = steps[index];
            let Some(node) = schema.iter().find(|node| node.name == step) else { return Value::Null };
            let Some((_, value)) = nodes.iter().find(|(name, _)| name == step) else { return Value::Null };
            raw = raw.and_then(|raw| raw.child(step));
            match (&node.kind, value) {
                (NodeKind::Container { children }, NodeValue::Container(inner)) => {
                    schema = children;
                    nodes = inner;
                }
                (NodeKind::Array { children, .. }, NodeValue::Array(items)) => {
                    let Some(uuid) = steps.get(index + 1) else {
                        return nodes_json(ctx, &self.mvc, std::slice::from_ref(node), raw, &[(step.to_string(), value.clone())])
                            .get(step)
                            .cloned()
                            .unwrap_or(Value::Null);
                    };
                    let Some(item) = items.iter().find(|item| item.uuid == *uuid) else { return Value::Null };
                    schema = children;
                    nodes = &item.children;
                    index += 1;
                }
                (NodeKind::Leaf(spec), NodeValue::Leaf(text)) => return leaf_data(ctx, &self.mvc, spec, raw, text),
                _ => return Value::Null,
            }
            index += 1;
        }
        nodes_json(ctx, &self.mvc, schema, raw, nodes)
    }

    /// A leaf value by dotted path (`general.enabled`), `""` when absent.
    pub fn value(&self, path: &str) -> String {
        let mut nodes: &[(String, NodeValue)] = &self.bound.nodes;
        let steps: Vec<&str> = path.split('.').collect();
        for (index, step) in steps.iter().enumerate() {
            let Some((_, value)) = nodes.iter().find(|(name, _)| name == step) else { return String::new() };
            match value {
                NodeValue::Leaf(text) if index + 1 == steps.len() => return text.clone(),
                NodeValue::Container(inner) => nodes = inner,
                _ => return String::new(),
            }
        }
        String::new()
    }

    pub fn items(&self, path: &str) -> Vec<ArrayItem> {
        self.mvc.model.array(&self.bound, path).cloned().unwrap_or_default()
    }

    /// Validation messages, PHP style: `prefix + path-relative-to-node`.
    fn validations(&self, keep: &dyn Fn(&str) -> Option<String>) -> Map<String, Value> {
        self.validations_with(keep, Vec::new())
    }

    /// Field validations plus the model's own `performValidation()` rules (which may adjust the model, as Monit's do).
    fn checked_validations(&mut self, keep: &dyn Fn(&str) -> Option<String>) -> Map<String, Value> {
        let extra = super::checks::run(self, &|reference| keep(reference).is_some());
        self.validations_with(keep, extra)
    }

    fn validations_with(&self, keep: &dyn Fn(&str) -> Option<String>, extra: super::checks::Issues) -> Map<String, Value> {
        let mut catalog = Catalog::from_document(&self.doc);
        catalog.load_relations(&crate::models_root(), &self.doc);
        let mut grouped: indexmap::IndexMap<String, Vec<String>> = indexmap::IndexMap::new();
        let issues = self.mvc.model.validate_with(&self.bound, &catalog).into_iter().map(|issue| (issue.reference, issue.message));
        for (reference, message) in issues.chain(extra) {
            if let Some(name) = keep(&reference) {
                let list = grouped.entry(name).or_default();
                if !list.contains(&message) {
                    list.push(message);
                }
            }
        }
        grouped
            .into_iter()
            .map(|(name, mut list)| {
                let value = if list.len() == 1 { Value::String(list.remove(0)) } else { json!(list) };
                (name, value)
            })
            .collect()
    }

    /// Replace an array's items in memory (save with `store`).
    pub fn replace(&mut self, path: &str, items: Vec<ArrayItem>) -> Result<(), String> {
        self.mvc.model.replace_items(&mut self.bound, path, items).map_err(|err| err.to_string())
    }

    /// A new item with the model defaults.
    pub fn new_item(&self, path: &str) -> Option<ArrayItem> {
        self.mvc.model.new_item(path).ok().map(|(uuid, children)| ArrayItem { uuid, children })
    }

    /// Validation of the whole model as `performValidation()` reports it (`path: message`).
    pub fn all_validations(&self) -> Map<String, Value> {
        self.validations(&|reference| Some(reference.to_string()))
    }

    /// Validation messages under one node, keyed relative to it.
    pub fn validations_under(&self, prefix: &str) -> Map<String, Value> {
        self.validations(&|reference| reference.strip_prefix(prefix).map(|rest| rest.trim_start_matches('.').to_string()))
    }

    pub fn save(&mut self, app: &App) -> Result<(), String> {
        self.store(app)
    }

    fn store(&mut self, app: &App) -> Result<(), String> {
        self.mvc.model.fill_auto_numbers(&mut self.bound);
        self.mvc.model.write(&mut self.doc, &self.bound);
        crate::store_config(app, &self.doc)
    }

    /// `setAction()`: `setNodes($post[$name])`, validate what was posted, save.
    pub fn set_action(&mut self, app: &App, name: &str, body: Option<&Value>) -> Value {
        let Some(posted) = body.and_then(|body| body.get(name)).and_then(Value::as_object) else {
            return json!({"result": "failed"});
        };
        let posted = normalize_post(posted);
        if let Err(message) = Model::apply_map(&self.mvc.model.items, &mut self.bound.nodes, &posted) {
            return json!({"result": "failed", "validations": {name: message}});
        }
        let mut paths = Vec::new();
        posted_paths(&Value::Object(posted.clone()), "", &mut paths);
        let validations = self.checked_validations(&|reference| {
            paths.iter().any(|path| reference == path || reference.starts_with(&format!("{path}."))).then(|| format!("{name}.{reference}"))
        });
        if !validations.is_empty() {
            return json!({"result": "failed", "validations": validations});
        }
        match self.store(app) {
            Ok(()) => json!({"result": "saved"}),
            Err(message) => json!({"result": "failed", "errorMessage": message}),
        }
    }

    /// `getBase($key, $path, $uuid)`.
    pub fn get_base(&self, ctx: &Ctx, key: &str, path: &str, uuid: Option<&str>) -> Value {
        match uuid {
            Some(uuid) if !uuid.is_empty() => {
                let found = self.items(path).into_iter().any(|item| item.uuid == uuid);
                if !found {
                    return json!([]);
                }
                json!({key: self.nodes_at(ctx, &format!("{path}.{uuid}"))})
            }
            _ => {
                let Ok((_, mut children)) = self.mvc.model.new_item(path) else { return json!([]) };
                let Ok(schema) = self.mvc.model.item_schema(path) else { return json!([]) };
                next_auto_numbers(schema, &mut children, &self.items(path));
                json!({key: phpify(nodes_json(ctx, &self.mvc, schema, self.mvc.raw_at(path), &children))})
            }
        }
    }

    fn upsert(&mut self, app: &App, key: &str, path: &str, uuid: Option<&str>, body: Option<&Value>, overlay: Option<&Value>) -> Value {
        let Some(posted) = body.and_then(|body| body.get(key)).and_then(Value::as_object) else {
            return json!({"result": "failed"});
        };
        let posted = normalize_post(posted);
        let Ok(schema) = self.mvc.model.item_schema(path).map(<[NodeSchema]>::to_vec) else {
            return json!({"result": "failed"});
        };
        let mut items = self.items(path);
        let index = match uuid {
            Some(uuid) => match items.iter().position(|item| item.uuid == uuid) {
                Some(index) => index,
                None => {
                    if !is_uuid(uuid) {
                        return json!({"result": "failed"});
                    }
                    let Ok((_, children)) = self.mvc.model.new_item(path) else { return json!({"result": "failed"}) };
                    items.push(ArrayItem { uuid: uuid.to_string(), children });
                    items.len() - 1
                }
            },
            None => {
                let Ok((new_uuid, children)) = self.mvc.model.new_item(path) else { return json!({"result": "failed"}) };
                items.push(ArrayItem { uuid: new_uuid, children });
                items.len() - 1
            }
        };
        let item_uuid = items[index].uuid.clone();
        if let Err(message) = Model::apply_map(&schema, &mut items[index].children, &posted) {
            return json!({"result": "failed", "validations": {key: message}});
        }
        if let Some(overlay) = overlay.and_then(Value::as_object) {
            if let Err(message) = Model::apply_map(&schema, &mut items[index].children, overlay) {
                return json!({"result": "failed", "validations": {key: message}});
            }
        }
        let reflected = (self.mvc.class.ends_with("Unbound.Unbound") && path == "hosts.host").then(|| items[index].clone());
        if self.mvc.model.replace_items(&mut self.bound, path, items).is_err() {
            return json!({"result": "failed"});
        }
        if let Some(host) = reflected {
            super::unbound::apply_alias_reflector(self, &host, posted.get("aliases").and_then(Value::as_str));
        }
        self.mvc.model.fill_auto_numbers(&mut self.bound);
        let prefix = format!("{path}.{item_uuid}");
        let validations = self.checked_validations(&|reference| {
            reference.strip_prefix(&prefix).map(|rest| format!("{key}{rest}"))
        });
        if !validations.is_empty() {
            return json!({"result": "failed", "validations": validations});
        }
        if let Err(message) = self.store(app) {
            return json!({"result": "failed", "errorMessage": message});
        }
        if uuid.is_some() {
            json!({"result": "saved"})
        } else {
            json!({"result": "saved", "uuid": item_uuid})
        }
    }

    /// `addBase($key, $path, $overlay)`.
    pub fn add_base(&mut self, app: &App, key: &str, path: &str, body: Option<&Value>, overlay: Option<&Value>) -> Value {
        self.upsert(app, key, path, None, body, overlay)
    }

    /// `setBase($key, $path, $uuid, $overlay)`.
    pub fn set_base(&mut self, app: &App, key: &str, path: &str, uuid: &str, body: Option<&Value>, overlay: Option<&Value>) -> Value {
        if uuid.is_empty() {
            return json!({"result": "failed"});
        }
        self.upsert(app, key, path, Some(uuid), body, overlay)
    }

    /// `delBase($path, $uuids)`.
    pub fn del_base(&mut self, app: &App, path: &str, uuids: &str) -> Value {
        let mut items = self.items(path);
        if self.mvc.model.item_schema(path).is_err() {
            return json!({"result": "failed"});
        }
        let mut result = "failed";
        let mut changed = false;
        for uuid in uuids.split(',').filter(|uuid| !uuid.is_empty()) {
            let before = items.len();
            items.retain(|item| item.uuid != uuid);
            if items.len() < before {
                changed = true;
                result = "deleted";
            } else {
                result = "not found";
            }
        }
        if changed {
            if self.mvc.model.replace_items(&mut self.bound, path, items).is_err() {
                return json!({"result": "failed"});
            }
            if let Err(message) = self.store(app) {
                return json!({"result": "failed", "errorMessage": message});
            }
        }
        json!({"result": result})
    }

    /// `toggleBase($path, $uuids, $enabled)`.
    pub fn toggle_base(&mut self, app: &App, path: &str, uuids: &str, enabled: Option<&str>) -> Value {
        let list: Vec<&str> = uuids.split(',').filter(|uuid| !uuid.is_empty()).collect();
        if list.len() > 1 && enabled.is_none() {
            return json!({"errorMessage": "Toggle with a list of items in only supported for explicit actions [0,1]", "errorTitle": "Toggle"});
        }
        let mut items = self.items(path);
        let mut result = Map::new();
        result.insert("result".into(), json!("failed"));
        let mut changed = false;
        for uuid in list {
            let Some(item) = items.iter_mut().find(|item| item.uuid == uuid) else { continue };
            let Some((_, NodeValue::Leaf(current))) = item.children.iter_mut().find(|(name, _)| name == "enabled") else {
                continue;
            };
            changed = true;
            match enabled {
                Some(flag @ ("0" | "1")) => {
                    result.insert("result".into(), json!(if flag == "1" { "Enabled" } else { "Disabled" }));
                    changed = current != flag;
                    *current = flag.to_string();
                }
                Some(_) => {
                    changed = false;
                    break;
                }
                None if current == "1" => {
                    result.insert("result".into(), json!("Disabled"));
                    *current = "0".into();
                }
                None => {
                    result.insert("result".into(), json!("Enabled"));
                    *current = "1".into();
                }
            }
            result.insert("changed".into(), json!(changed));
        }
        if changed {
            if self.mvc.model.replace_items(&mut self.bound, path, items).is_err() {
                return json!({"result": "failed"});
            }
            if let Err(message) = self.store(app) {
                return json!({"result": "failed", "errorMessage": message});
            }
        }
        Value::Object(result)
    }
}

/// A direct leaf of an array item, `""` when absent.
pub fn item_leaf(item: &ArrayItem, name: &str) -> String {
    item.children
        .iter()
        .find_map(|(key, value)| match value {
            NodeValue::Leaf(text) if key == name => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

pub fn set_item_leaf(item: &mut ArrayItem, name: &str, value: &str) {
    if let Some((_, NodeValue::Leaf(text))) = item.children.iter_mut().find(|(key, _)| key == name) {
        *text = value.to_string();
    }
}

/// `checkAndThrowValueInUse($token)`: config text nodes that contain the token,
/// reported as `module - description {reference}` lines.
pub fn value_in_use(doc: &Document, token: &str) -> Vec<String> {
    fn walk(element: &Element, path: &mut Vec<String>, versioned: &mut Vec<bool>, token: &str, out: &mut Vec<String>) {
        for child in element.element_children() {
            path.push(child.name.clone());
            versioned.push(child.attr("version").is_some());
            if child.has_element_child() {
                walk(child, path, versioned, token, out);
            } else if child.text().contains(token) {
                // the referring node is the parent of this text leaf
                let depth = path.len() - 1;
                let model_root = versioned[..depth.saturating_sub(1)].iter().rposition(|flag| *flag);
                if let Some(root) = model_root {
                    let referring = element;
                    if let Some(uuid) = referring.attr("uuid") {
                        let description = ["description", "descr", "name"]
                            .iter()
                            .map(|key| referring.child(key).map(Element::text).unwrap_or_default())
                            .find(|text| !text.is_empty())
                            .unwrap_or_default();
                        let reference = format!("{}.{uuid}", path[root..depth].join("."));
                        out.push(format!("{} - {description} {{{reference}}}", path[root]));
                    }
                }
            }
            path.pop();
            versioned.pop();
        }
    }
    let mut out = Vec::new();
    walk(&doc.root, &mut Vec::new(), &mut Vec::new(), token, &mut out);
    out
}

/// `json_encode()` of a PHP array: empty or 0..n-1 keyed arrays are JSON lists.
pub fn phpify(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            if map.is_empty() {
                return Value::Array(Vec::new());
            }
            let sequential = (0..map.len()).all(|index| map.contains_key(&index.to_string()));
            if sequential {
                let mut map = map;
                return Value::Array((0..map.len()).map(|index| phpify(map.shift_remove(&index.to_string()).unwrap_or(Value::Null))).collect());
            }
            Value::Object(map.into_iter().map(|(key, child)| (key, phpify(child))).collect())
        }
        Value::Array(list) => Value::Array(list.into_iter().map(phpify).collect()),
        other => other,
    }
}

/// `AutoNumberField` on a new item: the lowest free number from the minimum.
fn next_auto_numbers(schema: &[NodeSchema], children: &mut [(String, NodeValue)], items: &[ArrayItem]) {
    for (name, value) in children.iter_mut() {
        let Some(NodeKind::Leaf(spec)) = schema.iter().find(|node| &node.name == name).map(|node| &node.kind) else { continue };
        let NodeValue::Leaf(text) = value else { continue };
        if spec.kind != FieldKind::AutoNumber || !text.is_empty() {
            continue;
        }
        let used: Vec<i64> = items.iter().filter_map(|item| item_leaf(item, name).parse().ok()).collect();
        let mut next = spec.minimum.unwrap_or(0);
        while used.contains(&next) {
            next += 1;
        }
        *text = next.to_string();
    }
}

/// PHP posts arrays as lists; the model stores them comma separated.
fn normalize_post(map: &Map<String, Value>) -> Map<String, Value> {
    map.iter()
        .map(|(key, value)| {
            let value = match value {
                Value::Object(inner) => Value::Object(normalize_post(inner)),
                Value::Array(list) => Value::String(
                    list.iter().map(|item| item.as_str().map(String::from).unwrap_or_else(|| item.to_string())).collect::<Vec<_>>().join(","),
                ),
                other => other.clone(),
            };
            (key.clone(), value)
        })
        .collect()
}

fn posted_paths(value: &Value, prefix: &str, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let path = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
                posted_paths(child, &path, out);
            }
        }
        _ => out.push(prefix.to_string()),
    }
}

/// `ApiMutableModelControllerBase::setAction` on a whole model (see
/// `areas::whole`): field messages for the changed fields, then the model's
/// own `performValidation()` rules for the changed items, then save.
pub fn whole_set(app: &App, rel: &str, name: &str, request: &crate::areas::Request<'_>) -> crate::areas::whole::Outcome {
    use crate::areas::whole::{self, Outcome};
    if request.is_get {
        return Outcome::Reply(json!({"result": "failed"}));
    }
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut session) = Session::open(app, rel) else { return Outcome::Error };
    let before = session.bound.clone();
    if let Some(posted) = request.body.and_then(|body| body.get(name)) {
        if whole::set_nodes(&session.mvc.model, &session.mvc.model.items, &mut session.bound.nodes, posted, "", &whole::Statics::new()).is_err() {
            return Outcome::Error;
        }
    }
    let mounted = whole::find_mount(&session.doc.root, &session.mvc.model.mount);
    let changed = whole::changed_leaves(&session.mvc.model.items, mounted, &before.nodes, &session.bound.nodes);
    let scope = |reference: &str| {
        let below = format!("{reference}.");
        changed.contains(reference) || changed.iter().any(|leaf| leaf.starts_with(&below))
    };
    let extra = super::checks::run(&mut session, &scope);
    let mut catalog = Catalog::from_document(&session.doc);
    catalog.load_relations(&crate::models_root(), &session.doc);
    let issues: Vec<(String, String)> =
        session.mvc.model.validate_with(&session.bound, &catalog).into_iter().map(|issue| (issue.reference, issue.message)).filter(|(reference, _)| changed.contains(reference)).collect();
    let mut issues = whole::php_field_order(rel, &session.mvc.model, &session.bound, issues);
    issues.extend(extra);
    if !issues.is_empty() {
        return Outcome::Reply(json!({"result": "failed", "validations": whole::group(name, issues)}));
    }
    session.mvc.model.fill_auto_numbers(&mut session.bound);
    let mut doc = session.doc.clone();
    whole::serialize(&session.mvc.model, &mut doc, &session.bound);
    if crate::store_config(app, &doc).is_err() {
        return Outcome::Error;
    }
    Outcome::Reply(json!({"result": "saved"}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order_and_format() {
        let mut options = vec![("b".into(), "opt10".into()), ("a".into(), "Opt2".into()), ("c".into(), "LAN".into())];
        natcasesort(&mut options);
        assert_eq!(options.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(), ["c", "a", "b"]);
        assert_eq!(vsprintf("%s (%s)", &["a".into(), "b".into()]), "a (b)");
        assert_eq!(describe_values(&[("x".into(), "Ex".into())], "x,y"), "Ex, y");
    }

    #[test]
    fn recordset_search_sorts_filters_and_pages() {
        let records = vec![json!({"a": "10", "b": "x"}), json!({"a": "9", "b": "y"}), json!({"a": "11", "b": "xy"})];
        let out = search_recordset(records.clone(), &json!({"sort": {"a": "asc"}, "rowCount": 2, "current": 1}), None);
        assert_eq!(out["rows"][0]["a"], "9");
        assert_eq!(out["total"], 3);
        assert_eq!(out["rowCount"], 2);
        let out = search_recordset(records, &json!({"searchPhrase": "x"}), None);
        assert_eq!(out["total"], 2);
    }
}
