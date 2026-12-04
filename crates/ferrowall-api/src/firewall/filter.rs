//! `controllers/OPNsense/Firewall/Api/FilterController.php`: Firewall: Rules. The MVC rules
//! and the automatic and legacy ones configd lists, by interface tab (an interface brings the
//! groups it is a member of) and category, the legacy ones' fields translated, Inspect's
//! statistics merged, and an address searched for also through the alias tables it is in.
//! Moves stay within a rule's priority group (floating, group, interface).

use ferrowall_model::{Backend, Config, Element};
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::filter_base::{self, Networks, RuleSet, FILTER};
use super::param;
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{
    parameter, with_context, Failure, ModelController,
};
use crate::base::search_recordset_base::search_recordset_clauses;
use crate::mvc::router::{Call, Endpoints, Reply};

const PATH: &str = "rules.rule";

const RULES: RuleSet = RuleSet {
    controller: FILTER,
    path: PATH,
    categories: Some(PATH),
};

/// `downloadRulesBase()` and `uploadRulesBase()` name `overload` by the alias's name.
const ALIAS_FIELDS: &[&str] = &["overload"];

const META: &[&str] = &[
    "source_net",
    "source_port",
    "destination_net",
    "destination_port",
];

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("firewall", "filter", "get", |call| {
        Box::pin(RULES.controller.get(call))
    });
    api.route("firewall", "filter", "set", |call| {
        Box::pin(RULES.controller.set(call))
    });
    api.route("firewall", "filter", "search_rule", |call| {
        Box::pin(search(call))
    });
    api.route("firewall", "filter", "get_rule", |call| {
        let uuid = param(&call, 0);
        Box::pin(RULES.get(call, uuid))
    });
    api.route("firewall", "filter", "set_rule", |call| {
        let uuid = param(&call, 0);
        Box::pin(FILTER.set_base(call, "rule", PATH, uuid))
    });
    api.route("firewall", "filter", "add_rule", |call| {
        Box::pin(FILTER.add_base(call, "rule", PATH))
    });
    api.route("firewall", "filter", "del_rule", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(FILTER.del_base(call, PATH, uuid))
    });
    api.route("firewall", "filter", "toggle_rule", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        let enabled = param(&call, 1);
        Box::pin(FILTER.toggle_base(call, PATH, uuid, enabled))
    });
    api.route("firewall", "filter", "toggle_rule_log", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        let log = param(&call, 1).unwrap_or_default();
        Box::pin(RULES.toggle_log(call, uuid, log))
    });
    api.route("firewall", "filter", "move_rule_before", |call| {
        let selected = param(&call, 0).unwrap_or_default();
        let target = param(&call, 1).unwrap_or_default();
        Box::pin(RULES.move_before(call, selected, target, Some("prio_group")))
    });
    api.route("firewall", "filter", "get_interface_list", |call| {
        Box::pin(interface_list(call))
    });
    api.route("firewall", "filter", "download_rules", |call| {
        Box::pin(RULES.download(call, &[], ALIAS_FIELDS))
    });
    api.route("firewall", "filter", "upload_rules", |call| {
        Box::pin(RULES.upload(call, &[], ALIAS_FIELDS))
    });
    api.route("firewall", "filter", "flush_inspect_cache", |call| {
        Box::pin(flush_inspect_cache(call))
    });
    api.route("firewall", "filter", "list_categories", |call| {
        Box::pin(RULES.list_categories(call))
    });
    api.route(
        "firewall",
        "filter",
        "list_network_select_options",
        |call| Box::pin(filter_base::network_options(call)),
    );
    api.route("firewall", "filter", "list_port_select_options", |call| {
        Box::pin(filter_base::port_options(call))
    });
    api.route("firewall", "filter", "apply", |call| {
        Box::pin(filter_base::apply(call))
    });
}

fn text(record: &Map<String, Value>, key: &str) -> String {
    record.get(key).map(crate::php::string).unwrap_or_default()
}

/// `getLegacyFieldMap()`: what a legacy rule's fields are shown as: the categories by name,
/// the interfaces by description, and the action, direction and IP version translated.
fn legacy_field_map(
    ctx: &ferrowall_model::Context,
    catalog: &ferrowall_model::gettext::Catalog,
) -> Vec<(&'static str, Vec<(String, String)>)> {
    let content = ctx
        .models
        .node_content(r"OPNsense\Firewall\Category", ctx)
        .ok()
        .flatten()
        .unwrap_or_default();
    let categories = content
        .pointer("/categories/category")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(uuid, category)| {
            (
                uuid.clone(),
                category
                    .get("name")
                    .map(crate::php::string)
                    .unwrap_or_default(),
            )
        })
        .collect();
    let interfaces = ctx
        .document
        .root
        .child("interfaces")
        .into_iter()
        .flat_map(Element::elements)
        .map(|interface| {
            let descr = interface
                .child("descr")
                .map(Element::text)
                .filter(|descr| !crate::php::empty_text(descr))
                .unwrap_or_else(|| interface.name.to_uppercase());
            (interface.name.clone(), descr)
        })
        .collect();
    let pairs = |list: &[(&str, &str)]| {
        list.iter()
            .map(|(key, label)| ((*key).to_string(), (*label).to_string()))
            .collect::<Vec<_>>()
    };
    vec![
        ("category", categories),
        ("interface", interfaces),
        (
            "%action",
            pairs(&[
                ("block", catalog.gettext("Block")),
                ("pass", catalog.gettext("Pass")),
                ("reject", catalog.gettext("Reject")),
            ]),
        ),
        (
            "%direction",
            pairs(&[
                ("in", catalog.gettext("In")),
                ("out", catalog.gettext("Out")),
                ("any", catalog.gettext("Any")),
            ]),
        ),
        (
            "%ipprotocol",
            pairs(&[
                ("inet", catalog.gettext("IPv4")),
                ("inet6", catalog.gettext("IPv6")),
                ("inet46", ""),
            ]),
        ),
    ]
}

/// `array_filter(explode(',', $list))`: the non-empty items (`"0"` is empty to PHP).
fn items(list: &str) -> Vec<String> {
    list.split(',')
        .filter(|item| !crate::php::empty_text(item))
        .map(str::to_string)
        .collect()
}

/// The interfaces a search asks for, with each group one of them is a member of; `None`
/// without the parameter (every rule).
fn wanted_interfaces(call: &Call, ctx: &ferrowall_model::Context) -> Option<Vec<String>> {
    let asked = parameter(call, "interface").filter(|value| !value.is_null())?;
    // array_filter(..., 'strlen'): only empty items go
    let mut interfaces: Vec<String> = crate::php::string(&asked)
        .split(',')
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect();
    if interfaces.is_empty() {
        return Some(interfaces);
    }
    let groups = ctx
        .models
        .node_content(r"OPNsense\Firewall\Group", ctx)
        .ok()
        .flatten()
        .unwrap_or_default();
    let entries = groups
        .get("ifgroupentry")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for entry in entries.values() {
        let members = items(
            &entry
                .get("members")
                .map(crate::php::string)
                .unwrap_or_default(),
        );
        if members.iter().any(|member| interfaces.contains(member)) {
            interfaces.push(
                entry
                    .get("ifname")
                    .map(crate::php::string)
                    .unwrap_or_default(),
            );
        }
    }
    Some(interfaces)
}

/// The MVC rules, each its uuid then its `getNodeContent()`.
fn mvc_records(model: &ferrowall_model::Model, ctx: &ferrowall_model::Context) -> Vec<Value> {
    let mut records = Vec::new();
    if let Some(rules) = model.get_node_by_reference(PATH) {
        for (uuid, rule) in rules.items() {
            let mut record = Map::new();
            record.insert("uuid".into(), json!(uuid));
            if let Value::Object(content) = rule.get_node_content(ctx) {
                record.extend(content);
            }
            records.push(Value::Object(record));
        }
    }
    records
}

/// configd's answer as JSON, or `null` (configdRun() answers '' when it fails).
fn configd_json(state: &crate::AppState, event: &str) -> Value {
    let answer = state.configd.configd_run(event).unwrap_or_default();
    serde_json::from_str(&answer).unwrap_or(Value::Null)
}

/// The search's clauses: each word of the phrase; with Inspect, an address also as each
/// alias whose table holds it (`filter find_table_references`).
fn clauses(state: &crate::AppState, call: &Call, show_all: bool) -> Vec<Vec<String>> {
    let phrase = call
        .post
        .get("searchPhrase")
        .map(crate::php::string)
        .unwrap_or_default();
    split_whitespace(&phrase)
        .into_iter()
        .map(|token| {
            if !(show_all && ferrowall_model::firewall::util::is_ip_address(&token)) {
                return vec![token];
            }
            let found = configd_json(state, &configdp("filter find_table_references", &[&token]));
            let mut aliases = vec![token];
            if let Some(Value::Array(matches)) = found.get("matches") {
                aliases.extend(matches.iter().map(crate::php::string));
            }
            aliases
        })
        .collect()
}

/// `$filter_funct_rs`'s inputs: the categories and interfaces asked for, and what a kept
/// record is given.
struct RuleFilter {
    categories: Option<Vec<String>>,
    interfaces: Option<Vec<String>>,
    stats: Map<String, Value>,
    fieldmap: Vec<(&'static str, Vec<(String, String)>)>,
    networks: Networks,
}

impl RuleFilter {
    fn in_interface(&self, record: &Map<String, Value>) -> bool {
        let rule_interfaces = items(&text(record, "interface"));
        match &self.interfaces {
            None => true,
            Some(_) if crate::php::empty(record.get("interface")) => true,
            Some(asked) if !crate::php::empty(record.get("interfacenot")) => {
                !rule_interfaces.iter().any(|name| asked.contains(name))
            }
            Some(asked) if asked.is_empty() && rule_interfaces.len() != 1 => true,
            Some(asked) => rule_interfaces.iter().any(|name| asked.contains(name)),
        }
    }

    /// Whether the record is kept, and when it is, the legacy fields translated and the
    /// statistics merged.
    fn keep(&self, record: &mut Map<String, Value>) -> bool {
        let mine: Vec<String> = if crate::php::empty(record.get("categories")) {
            Vec::new()
        } else {
            text(record, "categories")
                .split(',')
                .map(|id| crate::php::trim(id).to_string())
                .collect()
        };
        let in_category = self
            .categories
            .as_ref()
            .is_none_or(|wanted| mine.iter().any(|id| wanted.contains(id)));
        if !in_category || !self.in_interface(record) {
            return false;
        }
        if !crate::php::empty(record.get("legacy")) {
            for (topic, data) in &self.fieldmap {
                if crate::php::empty(record.get(*topic)) {
                    continue;
                }
                let shown: Vec<String> = text(record, topic)
                    .split(',')
                    .map(|item| {
                        data.iter()
                            .find(|(key, _)| key == item)
                            .map_or_else(|| item.to_string(), |(_, label)| label.clone())
                    })
                    .collect();
                record.insert((*topic).to_string(), json!(shown.join(",")));
            }
        }
        let uuid = text(record, "uuid");
        if let Some(Value::Object(found)) = self.stats.get(&uuid) {
            if !crate::php::empty_text(&uuid) && !found.is_empty() {
                for (key, value) in found {
                    record.insert(key.clone(), value.clone());
                }
            }
        }
        true
    }

    /// `$decorate_funct_rs` (26.7.10, over the rows returned only): the colours of the
    /// record's categories and its networks' and ports' alias details.
    fn decorate(&self, record: &mut Map<String, Value>, ctx: &ferrowall_model::Context) {
        let mine: Vec<String> = if crate::php::empty(record.get("categories")) {
            Vec::new()
        } else {
            text(record, "categories")
                .split(',')
                .map(|id| crate::php::trim(id).to_string())
                .collect()
        };
        let ids: Vec<&str> = mine.iter().map(String::as_str).collect();
        record.insert(
            "category_colors".into(),
            filter_base::category_colors(ctx, &ids),
        );
        for field in META {
            if !crate::php::empty(record.get(*field)) {
                let value = text(record, field);
                record.insert(format!("alias_meta_{field}"), self.networks.meta(&value));
            }
        }
    }
}

/// `empty($categories) || array_intersect($r_categories, $categories)`: only a list may be
/// intersected; anything else that isn't empty throws, once there is a record to check.
fn requested(categories: Option<Value>, records: &[Value]) -> Result<Option<Vec<String>>, Failure> {
    match categories {
        None => Ok(None),
        Some(value) if crate::php::empty(Some(&value)) => Ok(None),
        Some(Value::Array(list)) => Ok(Some(list.iter().map(crate::php::string).collect())),
        Some(Value::Object(map)) => Ok(Some(map.values().map(crate::php::string).collect())),
        Some(_) if !records.is_empty() => Err(Failure::Other(ferrowall_model::Error::Model(
            "array_intersect(): Argument #2 must be of type array".into(),
        ))),
        Some(_) => Ok(None),
    }
}

/// `searchRuleAction()`.
async fn search(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        with_context(state, &doc, &call.catalog, |ctx| {
            let show_all = !crate::php::empty(parameter(call, "show_all").as_ref());
            let model = FILTER.load(state, ctx)?;
            let mut records = mvc_records(&model, ctx);
            let stats = if show_all {
                match configd_json(state, "filter rule stats") {
                    Value::Object(stats) => stats,
                    _ => Map::new(),
                }
            } else {
                Map::new()
            };
            if let Value::Array(more) = configd_json(state, "filter list non_mvc_rules") {
                records.extend(more);
            }
            let rules = RuleFilter {
                categories: requested(parameter(call, "category"), &records)?,
                interfaces: wanted_interfaces(call, ctx),
                stats,
                fieldmap: legacy_field_map(ctx, &call.catalog),
                networks: Networks::new(ctx, &call.catalog),
            };
            let mut filter = |record: &mut Map<String, Value>| rules.keep(record);
            let clauses = clauses(state, call, show_all);
            let mut result = search_recordset_clauses(
                &call.post,
                &Value::Array(records),
                None,
                Some("sort_order"),
                Some(&mut filter),
                Some(clauses),
            );
            if let Some(Value::Array(rows)) = result.get_mut("rows") {
                for row in rows.iter_mut() {
                    if let Value::Object(record) = row {
                        rules.decorate(record, ctx);
                    }
                }
            }
            Ok(result)
        })
    })
    .await
}

/// `preg_split('/\s+/', trim($phrase), -1, PREG_SPLIT_NO_EMPTY)` (26.7.10): the words.
fn split_whitespace(phrase: &str) -> Vec<String> {
    // trim()'s set holds NUL (and not form feed), unlike `\s`.
    phrase
        .trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\0' | '\x0b'))
        .split([' ', '\t', '\n', '\x0b', '\x0c', '\r'])
        .filter(|piece| !piece.is_empty())
        .map(str::to_string)
        .collect()
}

/// `getInterfaceListAction()`: the pickers' sections (Floating, Groups, Interfaces and All
/// rules), each sorted by label as `strnatcasecmp()` sorts.
async fn interface_list(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        let gettext = |msgid| call.catalog.gettext(msgid).to_string();
        let item = |value: &str, label: &str, kind: &str| {
            json!({ "value": value, "label": label, "type": kind })
        };
        let mut groups = Vec::new();
        let mut interfaces = Vec::new();
        for interface in doc.root.child("interfaces").into_iter().flat_map(Element::elements) {
            // Loopback is left out: no rules should be on it
            if interface.name == "lo0" {
                continue;
            }
            let descr = interface
                .child("descr")
                .map(Element::text)
                .filter(|descr| !crate::php::empty_text(descr))
                .unwrap_or_else(|| interface.name.to_uppercase());
            let group = interface.child("type").map(Element::text).as_deref() == Some("group");
            if group {
                groups.push(item(&interface.name, &descr, "group"));
            } else {
                interfaces.push(item(&interface.name, &descr, "interface"));
            }
        }
        let sorted = |mut list: Vec<Value>| {
            list.sort_by(|a, b| {
                ferrowall_model::strnatcasecmp(
                    a["label"].as_str().unwrap_or_default(),
                    b["label"].as_str().unwrap_or_default(),
                )
            });
            list
        };
        Ok(json!({
            "floating": {
                "label": gettext("Floating"),
                "icon": "fa fa-layer-group fa-fw text-primary",
                "items": [item("__floating", &gettext("Floating"), "floating")],
            },
            "groups": {
                "label": gettext("Groups"),
                "icon": "fa fa-sitemap fa-fw text-warning",
                "items": sorted(groups),
            },
            "interfaces": {
                "label": gettext("Interfaces"),
                "icon": "fa fa-ethernet fa-fw text-info",
                "items": sorted(interfaces),
            },
            "any": {
                "label": gettext("Any"),
                "icon": "fa fa-globe-europe fa-fw",
                "items": [item("__any", &gettext("All rules"), "any")],
            },
        }))
    })
    .await
}

/// `flushInspectCacheAction()`: the statistics asked for afresh (`!filter rule stats`).
async fn flush_inspect_cache(call: Call) -> Reply {
    if call.method != Method::POST {
        let answer = json!({
            "status": "error",
            "message": call.catalog.gettext("Invalid request method"),
        });
        return Reply::Json(StatusCode::OK, answer);
    }
    ModelController::run(call, |state, _| {
        // configdRun() answers '' for a step that fails, and PHP carries on.
        let _ = state.configd.configd_run("!filter rule stats");
        Ok(json!({ "status": "ok" }))
    })
    .await
}
