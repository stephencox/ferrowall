//! `controllers/OPNsense/Firewall/Api/FilterBaseController.php`: what the rule controllers
//! (Rules, Source NAT, Destination NAT, One-to-One, NPTv6) share: the categories they use,
//! the network and port pickers' options, Apply, moving a rule before another, the log
//! flag, a copy's sequence, the CSV export and import, and the colours and alias details
//! their searches add to each row.

use ferrowall_model::{Backend, Config, Document, Element, Model};
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use crate::base::api_mutable_model_controller_base::{
    parameter, with_context, Failure, ModelController,
};
use crate::base::csv;
use crate::mvc::router::{Call, Reply};

pub const FILTER: ModelController = ModelController {
    class: r"OPNsense\Firewall\Filter",
    name: "filter",
    save_requires_admin: false,
};

/// One controller's rules: its model, the rules' path in it (`$node_reference`), and
/// `$categorysource`.
#[derive(Debug, Clone, Copy)]
pub struct RuleSet {
    pub controller: ModelController,
    pub path: &'static str,
    pub categories: Option<&'static str>,
}

/// `$this->request->get('category')` cast with `(array)`: nothing, one value, or a list.
pub fn requested_categories(call: &Call) -> Vec<String> {
    match parameter(call, "category") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items.iter().map(crate::php::string).collect(),
        Some(Value::Object(items)) => items.values().map(crate::php::string).collect(),
        Some(other) => vec![crate::php::string(&other)],
    }
}

/// `$this->request->isPost()`'s refusal of the rule actions.
fn invalid_method(call: &Call) -> Value {
    json!({
        "status": "error",
        "message": call.catalog.gettext("Invalid request method"),
    })
}

/// A PHP list (`[]` when empty) or object of `entries`, as `json_encode()` writes an array.
fn php_map(entries: Vec<(String, Value)>) -> Value {
    if entries.is_empty() {
        return json!([]);
    }
    Value::Object(entries.into_iter().collect())
}

fn interfaces(doc: &Document) -> Vec<&Element> {
    doc.root
        .child("interfaces")
        .into_iter()
        .flat_map(Element::elements)
        .collect()
}

/// `htmlspecialchars()` of an interface's description, or its key in capitals.
fn interface_label(interface: &Element) -> String {
    let descr = interface
        .child("descr")
        .map(Element::text)
        .filter(|descr| !crate::php::empty_text(descr))
        .unwrap_or_else(|| interface.name.to_uppercase());
    crate::php::htmlspecialchars(&descr)
}

/// `Alias::getCachedData()`: the Alias model's content, its dynamic aliases included.
fn alias_content(ctx: &ferrowall_model::Context) -> Value {
    ctx.models
        .node_content(r"OPNsense\Firewall\Alias", ctx)
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn alias_items(content: &Value) -> Vec<&Map<String, Value>> {
    alias_entries(content)
        .into_iter()
        .map(|(_, alias)| alias)
        .collect()
}

/// The aliases with their keys: a configured alias' uuid, a dynamic one's own name.
fn alias_entries(content: &Value) -> Vec<(&str, &Map<String, Value>)> {
    content
        .pointer("/aliases/alias")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|aliases| aliases.iter())
        .filter_map(|(key, alias)| alias.as_object().map(|alias| (key.as_str(), alias)))
        .collect()
}

/// `Type::isUUID()`: a version 4 uuid in lower case.
fn is_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    let hex = |at: usize| {
        bytes
            .get(at)
            .is_some_and(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
    };
    bytes.len() == 36
        && (0..36).all(|at| match at {
            8 | 13 | 18 | 23 => bytes[at] == b'-',
            14 => bytes[at] == b'4',
            19 => matches!(bytes[at], b'8' | b'9' | b'a' | b'b'),
            _ => hex(at),
        })
}

fn text(item: &Map<String, Value>, key: &str) -> String {
    item.get(key).map(crate::php::string).unwrap_or_default()
}

/// `getNetworks()`'s lookup: every name a rule's network or port may hold that has a
/// description of its own, each with its details.
pub struct Networks {
    known: Vec<(String, Value)>,
}

impl Networks {
    /// The interfaces (their networks, devices and addresses), `any`, the firewall, and
    /// every alias with its summary.
    pub fn new(
        ctx: &ferrowall_model::Context,
        catalog: &ferrowall_model::gettext::Catalog,
    ) -> Networks {
        let mut names: Vec<(String, String)> = vec![
            ("any".into(), catalog.gettext("any").into()),
            ("(self)".into(), catalog.gettext("This Firewall").into()),
        ];
        let mut put =
            |key: String, label: String| match names.iter_mut().find(|(found, _)| *found == key) {
                Some(entry) => entry.1 = label,
                None => names.push((key, label)),
            };
        for interface in interfaces(ctx.document) {
            let descr = interface_label(interface);
            let network = ferrowall_model::sprintf(catalog.gettext("%s network"), &[&descr]);
            put(interface.name.clone(), network.clone());
            let device = interface.child("if").map(Element::text).unwrap_or_default();
            if !crate::php::empty_text(&device) {
                // some automatic rules use device names
                put(device, network);
            }
            put(
                format!("{}ip", interface.name),
                ferrowall_model::sprintf(catalog.gettext("%s address"), &[&descr]),
            );
        }
        let mut known: Vec<(String, Value)> = names
            .into_iter()
            .map(|(key, label)| {
                let entry = json!({
                    "value": key,
                    "%value": label,
                    "isAlias": false,
                    "description": "",
                });
                (key, entry)
            })
            .collect();
        let content = alias_content(ctx);
        let summaries = ferrowall_model::firewall::util::alias_summaries(&content);
        for (key, alias) in alias_entries(&content) {
            let name = text(alias, "name");
            let summary = summaries
                .iter()
                .find(|(found, _)| *found == name)
                .map_or(Value::Null, |(_, summary)| json!(summary));
            // 26.7.10: "'uuid' is included for ui edit actions, uuid=null therefore means
            // not editable".
            let entry = json!({
                "uuid": if is_uuid(key) { json!(key) } else { Value::Null },
                "summary": summary,
                "description": text(alias, "description"),
                "value": name,
                "%value": name,
                "isAlias": true,
            });
            match known.iter_mut().find(|(found, _)| *found == name) {
                Some(found) => found.1 = entry,
                None => known.push((name, entry)),
            }
        }
        Networks { known }
    }

    /// `getNetworks($names)`: each of the comma-separated names, trimmed, with its details,
    /// or as itself (an address or a port).
    pub fn meta(&self, names: &str) -> Value {
        names
            .split(',')
            .map(crate::php::trim)
            .map(|name| {
                self.known
                    .iter()
                    .find(|(found, _)| found == name)
                    .map_or_else(
                        || {
                            json!({
                                "value": name,
                                "%value": name,
                                "isAlias": false,
                                "description": "",
                            })
                        },
                        |(_, entry)| entry.clone(),
                    )
            })
            .collect()
    }
}

/// `getCategoryColors($uuids)`: each known category's colour (`#` and its hex, or empty),
/// name and uuid.
pub fn category_colors(ctx: &ferrowall_model::Context, uuids: &[&str]) -> Value {
    let content = ctx
        .models
        .node_content(r"OPNsense\Firewall\Category", ctx)
        .ok()
        .flatten()
        .unwrap_or_default();
    uuids
        .iter()
        .filter_map(|uuid| {
            let category = content.pointer(&format!("/categories/category/{uuid}"))?;
            let color = category.get("color").map(crate::php::string).unwrap_or_default();
            Some(json!({
                "color": if crate::php::empty_text(&color) { String::new() } else { format!("#{color}") },
                "name": category.get("name").map(crate::php::string).unwrap_or_default(),
                "uuid": uuid,
            }))
        })
        .collect()
}

/// The comma-separated values of a row's field, none for an empty one.
pub fn split(row: &Value, key: &str) -> Vec<String> {
    let value = row.get(key).map(crate::php::string).unwrap_or_default();
    if value.is_empty() {
        Vec::new()
    } else {
        value.split(',').map(str::to_string).collect()
    }
}

impl RuleSet {
    /// `searchBase($path, null, "sequence", ...)` of the rules in a requested category (any
    /// without one asked for), each row given its categories' colours and, for each of
    /// `meta` that isn't empty, its `alias_meta_` details.
    pub async fn search(self, call: Call, meta: &'static [&'static str]) -> Reply {
        ModelController::run(call, move |state, call| {
            let wanted = requested_categories(call);
            let filter = move |item: &ferrowall_model::fields::Field| {
                let ids: Vec<String> = item
                    .child("categories")
                    .map(|field| field.value().to_string())
                    .filter(|value| !crate::php::empty_text(value))
                    .map(|value| value.split(',').map(str::to_string).collect())
                    .unwrap_or_default();
                wanted.is_empty() || ids.iter().any(|id| wanted.contains(id))
            };
            let mut result = self.controller.search_filtered(
                state,
                call,
                self.path,
                None,
                Some("sequence"),
                Some(&filter),
            )?;
            let doc = Config::open(&state.config_path)?.document;
            with_context(state, &doc, &call.catalog, |ctx| {
                let networks = (!meta.is_empty()).then(|| Networks::new(ctx, &call.catalog));
                if let Some(Value::Array(rows)) = result.get_mut("rows") {
                    for row in rows.iter_mut() {
                        let ids = split(row, "categories");
                        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
                        let colors = category_colors(ctx, &ids);
                        let Value::Object(row) = row else { continue };
                        row.insert("category_colors".into(), colors);
                        for field in meta {
                            let value = row.get(*field).map(crate::php::string).unwrap_or_default();
                            if let Some(networks) = &networks {
                                if !crate::php::empty_text(&value) {
                                    row.insert(
                                        format!("alias_meta_{field}"),
                                        networks.meta(&value),
                                    );
                                }
                            }
                        }
                    }
                }
            });
            Ok(result)
        })
        .await
    }

    /// `getBase('rule', $path, $uuid)` through `setCopySequence()`: with `fetchmode=copy`,
    /// the copy's sequence is the rule's own plus 1 (26.7.10; it was the highest plus 100),
    /// as a number.
    pub async fn get(self, call: Call, uuid: Option<String>) -> Reply {
        ModelController::run(call, move |state, call| {
            let mut result =
                self.controller
                    .get_value(state, call, "rule", self.path, uuid.as_deref())?;
            let copy = parameter(call, "fetchmode").map(|mode| crate::php::string(&mode));
            if copy.as_deref() != Some("copy") || crate::php::empty(result.get("rule")) {
                return Ok(result);
            }
            let sequence = crate::php::string(&result["rule"]["sequence"]);
            result["rule"]["sequence"] = json!(as_int(&sequence) + 1);
            Ok(result)
        })
        .await
    }

    /// `listCategoriesAction()`: every category, sorted by name, with how many of these
    /// rules name it.
    pub async fn list_categories(self, call: Call) -> Reply {
        ModelController::run(call, move |state, call| {
            let doc = Config::open(&state.config_path)?.document;
            with_context(state, &doc, &call.catalog, |ctx| {
                let mut counts: Vec<(String, i64)> = Vec::new();
                if let Some(source) = self.categories {
                    let model = self.controller.load(state, ctx)?;
                    if let Some(array) = model.get_node_by_reference(source) {
                        for (_, item) in array.items() {
                            let value = item
                                .child("categories")
                                .map(|field| field.value().to_string())
                                .unwrap_or_default();
                            if crate::php::empty_text(&value) {
                                continue;
                            }
                            for id in value.split(',') {
                                match counts.iter_mut().find(|(found, _)| found == id) {
                                    Some(entry) => entry.1 += 1,
                                    None => counts.push((id.to_string(), 1)),
                                }
                            }
                        }
                    }
                }
                let content = ctx
                    .models
                    .node_content(r"OPNsense\Firewall\Category", ctx)?
                    .unwrap_or_default();
                let mut rows: Vec<Value> = content
                    .pointer("/categories/category")
                    .and_then(Value::as_object)
                    .into_iter()
                    .flatten()
                    .map(|(uuid, category)| {
                        let used = counts
                            .iter()
                            .find(|(found, _)| found == uuid)
                            .map_or(0, |(_, count)| *count);
                        json!({
                            "uuid": uuid,
                            "name": category.get("name").map(crate::php::string).unwrap_or_default(),
                            "color": category.get("color").map(crate::php::string).unwrap_or_default(),
                            "used": used,
                        })
                    })
                    .collect();
                // array_multisort(names, SORT_ASC, SORT_NATURAL, rows)
                rows.sort_by(|a, b| {
                    ferrowall_model::strnatcmp(
                        &crate::php::string(&a["name"]),
                        &crate::php::string(&b["name"]),
                    )
                });
                Ok(json!({ "rows": rows }))
            })
        })
        .await
    }

    /// `moveRuleBeforeBase($selected, $target, $path, 'sequence', $group_key)` (26.7.10):
    /// the comma-separated selection (at most 50, each once, the target not among them,
    /// all in the target's group) moved before the target in the order given. The rules
    /// are walked by group and sequence without the selected ones: a gap before the target
    /// that fits them all is used; otherwise the selection starts 50 past the rule before
    /// (or at 1) and the rules from the target on move up by 50 while they collide. Saved
    /// even when nothing moved.
    pub async fn move_before(
        self,
        call: Call,
        selected: String,
        target: String,
        group_key: Option<&'static str>,
    ) -> Reply {
        if call.method != Method::POST {
            let answer = invalid_method(&call);
            return Reply::Json(StatusCode::OK, answer);
        }
        self.controller
            .edit(call, move |edit| {
                let refuse = |message: &str| Failure::user(edit.ctx.catalog.gettext(message));
                let uuids: Vec<String> = selected
                    .split(',')
                    .filter(|uuid| !uuid.is_empty())
                    .map(str::to_string)
                    .collect();
                let mut unique = uuids.clone();
                unique.sort();
                unique.dedup();
                if uuids.is_empty() || unique.len() != uuids.len() {
                    return Err(refuse("Invalid rule selection."));
                }
                if uuids.len() > MOVE_STEP as usize {
                    return Err(Failure::user(ferrowall_model::sprintf(
                        edit.ctx
                            .catalog
                            .gettext("A maximum of %d rules can be moved at once."),
                        &[&MOVE_STEP.to_string()],
                    )));
                }
                if uuids.contains(&target) {
                    return Err(refuse(
                        "Cannot move rule to the same spot as a currently selected rule.",
                    ));
                }
                let field = |uuid: &str, key: &str| {
                    edit.model
                        .get_node_by_reference(&format!("{}.{uuid}.{key}", self.path))
                        .map(|field| field.value().to_string())
                };
                if edit
                    .model
                    .get_node_by_reference(&format!("{}.{target}", self.path))
                    .is_none()
                {
                    return Err(refuse("Target rule not found."));
                }
                let target_group = group_key.and_then(|key| field(&target, key));
                for uuid in &uuids {
                    if edit
                        .model
                        .get_node_by_reference(&format!("{}.{uuid}", self.path))
                        .is_none()
                    {
                        return Err(refuse("Selected rule not found."));
                    }
                    if let Some(key) = group_key {
                        if field(uuid, key) != target_group {
                            return Err(refuse("Cannot move rules between priority groups."));
                        }
                    }
                }
                let changes = move_sequences(
                    &edit.model,
                    edit.ctx,
                    self.path,
                    &uuids,
                    &target,
                    group_key,
                    target_group.as_deref(),
                );
                apply_sequences(&mut edit.model, self.path, &changes);
                edit.save()?;
                Ok(json!({ "status": "ok" }))
            })
            .await
    }

    /// `toggleRuleLogBase($uuids, $log, $path)` (26.7.10): the log flag of each of the
    /// comma-separated rules set to the value given ("Rule not found", nothing saved, for
    /// one that isn't there), then saved (validated, so a value the field refuses fails).
    pub async fn toggle_log(self, call: Call, uuids: String, log: String) -> Reply {
        if call.method != Method::POST {
            let answer = invalid_method(&call);
            return Reply::Json(StatusCode::OK, answer);
        }
        self.controller
            .edit(call, move |edit| {
                for uuid in uuids.split(',') {
                    let reference = format!("{}.{uuid}.log", self.path);
                    let Some(field) = edit.model.get_node_by_reference_mut(&reference) else {
                        return Err(Failure::user(edit.ctx.catalog.gettext("Rule not found")));
                    };
                    field.set_value(&log);
                }
                edit.save()?;
                Ok(json!({ "status": "ok" }))
            })
            .await
    }

    /// `downloadRulesBase($path, $ignore, $alias_fields)`: the stored rules as CSV, each led
    /// by its `@uuid`, categories (and each of `alias_fields`) by name.
    pub async fn download(
        self,
        call: Call,
        extra: &'static [&'static str],
        alias_fields: &'static [&'static str],
    ) -> Reply {
        if call.method != Method::GET {
            return Reply::Text(StatusCode::OK, String::new());
        }
        let text = ModelController::run(call, move |state, call| {
            let doc = Config::open(&state.config_path)?.document;
            with_context(state, &doc, &call.catalog, |ctx| {
                let model = self.controller.load(state, ctx)?;
                let categories =
                    names_by_uuid(ctx, r"OPNsense\Firewall\Category", "/categories/category");
                let aliases = if alias_fields.is_empty() {
                    Vec::new()
                } else {
                    names_by_uuid(ctx, r"OPNsense\Firewall\Alias", "/aliases/alias")
                };
                let name_of = |list: &[(String, String)], uuid: &str| {
                    list.iter()
                        .find(|(found, _)| found == uuid)
                        .map(|(_, name)| name.clone())
                };
                let records: Vec<Vec<(String, String)>> = model
                    .get_node_by_reference(self.path)
                    .into_iter()
                    .flat_map(|array| array.items())
                    .filter(|(_, item)| !item.state.is_static)
                    .map(|(uuid, item)| {
                        let mut record = vec![("@uuid".to_string(), uuid.to_string())];
                        for (tag, field) in item
                            .recursive_leaves()
                            .into_iter()
                            .filter(|(tag, _)| !ignored(extra, tag))
                        {
                            let tag = tag.as_str();
                            let mut value = field.value().to_string();
                            if tag == "categories" && !value.is_empty() {
                                value = value
                                    .split(',')
                                    .filter_map(|id| name_of(&categories, id))
                                    .collect::<Vec<_>>()
                                    .join(",");
                            }
                            if alias_fields.contains(&tag) && !crate::php::empty_text(&value) {
                                if let Some(name) = name_of(&aliases, &value) {
                                    value = name;
                                }
                            }
                            record.push((tag.to_string(), value));
                        }
                        record
                    })
                    .collect();
                Ok(json!(csv::export(&records)))
            })
        })
        .await;
        match text {
            Reply::Json(_, Value::String(text)) => csv::reply(text).await,
            other => other,
        }
    }

    /// `uploadRulesBase($path, $ignore, $alias_fields)`: the posted CSV imported by `@uuid`,
    /// categories (and each of `alias_fields`) mapped from names, what isn't known dropped
    /// (an unknown alias kept as it is), and the ignored fields left out.
    pub async fn upload(
        self,
        call: Call,
        extra: &'static [&'static str],
        alias_fields: &'static [&'static str],
    ) -> Reply {
        let payload = call
            .post
            .get("payload")
            .filter(|_| call.method == Method::POST)
            .map(crate::php::string);
        let Some(payload) = payload else {
            return Reply::Json(StatusCode::OK, json!({ "status": "failed" }));
        };
        self.controller
            .edit(call, move |edit| {
                let categories = names_by_uuid(
                    edit.ctx,
                    r"OPNsense\Firewall\Category",
                    "/categories/category",
                );
                let aliases = if alias_fields.is_empty() {
                    Vec::new()
                } else {
                    names_by_uuid(edit.ctx, r"OPNsense\Firewall\Alias", "/aliases/alias")
                };
                let uuid_of = |list: &[(String, String)], name: &str| {
                    // {name: uuid}: the last of a repeated name wins
                    list.iter()
                        .rev()
                        .find(|(_, found)| found == name)
                        .map(|(uuid, _)| uuid.clone())
                };
                let mapping = move |record: &mut Vec<(String, String)>| {
                    for (field, value) in record.iter_mut() {
                        if field == "categories" && !crate::php::empty_text(value) {
                            *value = value
                                .split(',')
                                .filter_map(|name| uuid_of(&categories, name))
                                .collect::<Vec<_>>()
                                .join(",");
                        }
                        if alias_fields.contains(&field.as_str()) && !crate::php::empty_text(value)
                        {
                            if let Some(uuid) = uuid_of(&aliases, value) {
                                *value = uuid;
                            }
                        }
                    }
                    record.retain(|(field, _)| !ignored(extra, field));
                };
                edit.import_csv_with(self.path, &payload, &["@uuid"], &mapping)
            })
            .await
    }
}

/// Each stored item's uuid and name in a model's content at `pointer`.
fn names_by_uuid(
    ctx: &ferrowall_model::Context,
    class: &str,
    pointer: &str,
) -> Vec<(String, String)> {
    let content = ctx
        .models
        .node_content(class, ctx)
        .ok()
        .flatten()
        .unwrap_or_default();
    content
        .pointer(pointer)
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(uuid, item)| {
            (
                uuid.clone(),
                item.get("name").map(crate::php::string).unwrap_or_default(),
            )
        })
        .collect()
}

/// `asFloat()` of a sequence.
fn as_float(text: &str) -> f64 {
    crate::php::number(Some(&Value::String(text.to_string())))
}

/// `asInt()` of a sequence.
fn as_int(text: &str) -> i64 {
    crate::php::whole(as_float(text)).parse().unwrap_or(0)
}

/// The move's new sequences, by uuid (`moveRuleBeforeBase()`'s walk): the rules by group
/// and sequence, the selected ones left out; a gap before the target that fits the whole
/// selection is used, otherwise the selection starts 50 past the rule before (or at 1) and
/// the rules from the target on move up by 50 while they collide; the selection then gets
/// consecutive sequences in the order given.
fn move_sequences(
    model: &Model,
    ctx: &ferrowall_model::Context,
    path: &str,
    uuids: &[String],
    target: &str,
    group_key: Option<&str>,
    target_group: Option<&str>,
) -> Vec<(String, String)> {
    let keys: Vec<&str> = group_key.into_iter().chain(["sequence"]).collect();
    let order: Vec<(String, Option<String>, i64)> = model
        .get_node_by_reference(path)
        .map(|array| {
            array
                .sorted_by(&keys, false, ctx)
                .into_iter()
                .filter_map(|rule| {
                    let uuid = rule.attribute("uuid")?.to_string();
                    let group = group_key
                        .and_then(|key| rule.child(key))
                        .map(|field| field.value().to_string());
                    let sequence = rule
                        .child("sequence")
                        .map_or(0, |field| as_int(field.value()));
                    Some((uuid, group, sequence))
                })
                .collect()
        })
        .unwrap_or_default();
    let count = i64::try_from(uuids.len()).unwrap_or(i64::MAX);
    let mut changes = Vec::new();
    let (mut previous, mut start, mut next) = (None::<i64>, None::<i64>, 0_i64);
    for (uuid, group, sequence) in order {
        if group_key.is_some() && group.as_deref() != target_group {
            continue;
        }
        if uuids.contains(&uuid) {
            continue;
        }
        if start.is_none() {
            if uuid != target {
                previous = Some(sequence);
                continue;
            }
            // "Use the existing gap if it fits the entire selection."
            let first = previous.unwrap_or(0) + 1;
            start = Some(first);
            if sequence >= first + count {
                break;
            }
            // "Otherwise reserve space and shift collisions forward."
            let first = previous.map_or(1, |previous| previous + MOVE_STEP);
            start = Some(first);
            next = first + MOVE_STEP;
        }
        if sequence >= next {
            break;
        }
        changes.push((uuid, next.to_string()));
        next += MOVE_STEP;
    }
    for (sequence, uuid) in (start.unwrap_or(1)..).zip(uuids) {
        changes.push((uuid.clone(), sequence.to_string()));
    }
    changes
}

/// The new sequences, by uuid, set.
fn apply_sequences(model: &mut Model, path: &str, changes: &[(String, String)]) {
    for (uuid, sequence) in changes {
        if let Some(field) = model.get_node_by_reference_mut(&format!("{path}.{uuid}.sequence")) {
            field.set_value(sequence);
        }
    }
}

/// `listNetworkSelectOptionsAction()`: the single host or network entry, the aliases (but
/// internal and port ones) and the networks: `any`, the firewall, then each interface's
/// network and (when not virtual) address, each list sorted as `natcasesort()` sorts.
pub async fn network_options(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        with_context(state, &doc, &call.catalog, |ctx| {
            let gettext = |msgid| call.catalog.gettext(msgid).to_string();
            let mut networks: Vec<(String, String)> = Vec::new();
            for interface in interfaces(&doc) {
                let descr = interface_label(interface);
                put(
                    &mut networks,
                    interface.name.clone(),
                    ferrowall_model::sprintf(&gettext("%s network"), &[&descr]),
                );
                if interface.child("virtual").is_none() {
                    put(
                        &mut networks,
                        format!("{}ip", interface.name),
                        ferrowall_model::sprintf(&gettext("%s address"), &[&descr]),
                    );
                }
            }
            let mut aliases: Vec<(String, String)> = Vec::new();
            for alias in alias_items(&alias_content(ctx)) {
                if !matches!(text(alias, "type").as_str(), "internal" | "port") {
                    let name = text(alias, "name");
                    put(&mut aliases, name.clone(), name);
                }
            }
            natcasesort(&mut networks);
            natcasesort(&mut aliases);
            let mut items = vec![
                ("any".to_string(), json!(gettext("any"))),
                ("(self)".to_string(), json!(gettext("This Firewall"))),
            ];
            union(&mut items, networks);
            Ok(json!({
                "single": { "label": gettext("Single host or Network") },
                "aliases": { "label": gettext("Aliases"), "items": php_map(as_values(aliases)) },
                "networks": { "label": gettext("Networks"), "items": php_map(items) },
            }))
        })
    })
    .await
}

/// `listPortSelectOptionsAction()`: the single port or range entry, the port aliases, and
/// `any` and each well-known service with its port.
pub async fn port_options(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        with_context(state, &doc, &call.catalog, |ctx| {
            let gettext = |msgid| call.catalog.gettext(msgid).to_string();
            let mut aliases: Vec<(String, String)> = Vec::new();
            for alias in alias_items(&alias_content(ctx)) {
                if text(alias, "type") == "port" {
                    let name = text(alias, "name");
                    put(&mut aliases, name.clone(), name);
                }
            }
            natcasesort(&mut aliases);
            // 26.7.10: a well-known service a port alias is named after (in any case) is
            // left out.
            let skip: Vec<String> = aliases
                .iter()
                .map(|(_, name)| name.to_lowercase())
                .collect();
            let mut ports = vec![(String::new(), json!(gettext("any")))];
            for (service, port) in ferrowall_model::fields::well_known_services() {
                if skip.iter().any(|name| name == service) {
                    continue;
                }
                ports.push((
                    (*service).to_string(),
                    json!(format!("{} ({port})", service.to_uppercase())),
                ));
            }
            Ok(json!({
                "single": { "label": gettext("Single port or range") },
                "aliases": { "label": gettext("Aliases"), "items": php_map(as_values(aliases)) },
                "ports": { "label": gettext("Ports"), "items": php_map(ports) },
            }))
        })
    })
    .await
}

/// `applyAction()`: `filter reload skip_alias`'s answer as the status.
pub async fn apply(call: Call) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({ "status": "error" }));
    }
    ModelController::run(call, |state, _call| {
        let status = state
            .configd
            .configd_run("filter reload skip_alias")
            .unwrap_or_default();
        Ok(json!({ "status": status }))
    })
    .await
}

fn put(list: &mut Vec<(String, String)>, key: String, label: String) {
    match list.iter_mut().find(|(found, _)| *found == key) {
        Some(entry) => entry.1 = label,
        None => list.push((key, label)),
    }
}

fn as_values(list: Vec<(String, String)>) -> Vec<(String, Value)> {
    list.into_iter()
        .map(|(key, label)| (key, json!(label)))
        .collect()
}

/// `$items += $more`: the keys not there yet, in their order.
fn union(items: &mut Vec<(String, Value)>, more: Vec<(String, String)>) {
    for (key, label) in more {
        if !items.iter().any(|(found, _)| *found == key) {
            items.push((key, json!(label)));
        }
    }
}

/// `natcasesort()`: by label, naturally and case-insensitively, ties kept in order.
fn natcasesort(list: &mut [(String, String)]) {
    list.sort_by(|(_, a), (_, b)| ferrowall_model::strnatcasecmp(a, b));
}

/// `$export_ignore`: what no rule export or import carries; each controller adds its own.
const EXPORT_IGNORE: [&str; 3] = ["sort_order", "prio_group", "audit"];

/// `array_merge($this->export_ignore, $ignored_fields)` holds `field`.
fn ignored(extra: &[&str], field: &str) -> bool {
    EXPORT_IGNORE.contains(&field) || extra.contains(&field)
}

/// The step between moved rules (`$step`, also the most moved at once).
const MOVE_STEP: i64 = 50;
