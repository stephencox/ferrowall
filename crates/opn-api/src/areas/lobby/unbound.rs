//! Reporting: Unbound DNS (`/ui/unbound/overview`), ported from the 26.7
//! controllers:
//!
//! - `Unbound/Api/OverviewController`: `is_enabled`, `is_block_list_enabled`,
//!   `rolling/{timeperiod}[/{clients}]`, `totals/{maximum}`, `search_queries`,
//!   `get_policies`, and `reset`.
//! - `Unbound/Api/ServiceController` as `ApiMutableServiceControllerBase`
//!   defines it: `status`, `start`, `stop`, `restart` (the page's service
//!   control buttons). `reconfigure_general` stays in `lib.rs`.
//! - `Unbound/Api/SettingsController::updateBlocklistAction`, the quick action
//!   in the page's policy dialog.
//!
//! configd replies (`unbound qstats ...`, from `scripts/unbound/stats.py`) are
//! decoded into an order-keeping JSON tree, so the top-domain lists keep the
//! order the script ranked them in, as PHP's `json_decode`/`json_encode` does.

use std::cmp::Ordering;
use std::net::IpAddr;

use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use opn_model::{ArrayItem, Document, Model, NodeKind, NodeSchema, NodeValue};
use serde_json::{json, Value};

use super::super::Request;
use crate::{configd, load_config, load_feature, models_root, store_config, App};

const MODEL: &str = "OPNsense/Unbound/Unbound.xml";
const BLOCKLIST: &str = "dnsbl.blocklist";

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "unbound" {
        return None;
    }
    let response = match (request.controller, request.action) {
        ("overview", "is_enabled") => Json(json!({"enabled": general_leaf(app, "stats")})).into_response(),
        ("overview", "is_block_list_enabled") => {
            let enabled = blocklist_items(app).iter().any(|item| leaf(&item.children, "enabled") == "1");
            Json(json!({"enabled": enabled})).into_response()
        }
        ("overview", "rolling") => rolling(app, request.arg(0)?, request.arg(1).unwrap_or("0")).await,
        ("overview", "totals") => totals(app, request.arg(0)?).await,
        ("overview", "search_queries") => search_queries(app, request).await,
        ("overview", "get_policies") => json_body(&policies(app)),
        ("overview", "reset") => {
            if request.is_get {
                Json(json!({"status": "failed"})).into_response()
            } else {
                Json(json!({"status": configd_run(app, "unbound qstats reset").await})).into_response()
            }
        }
        ("service", "status") => Json(service_status(app).await).into_response(),
        ("service", action @ ("start" | "stop" | "restart")) => {
            if request.is_get {
                Json(json!({"response": []})).into_response()
            } else {
                let reply = configd_run(app, &format!("'unbound' {action}")).await;
                let text = reply.as_str().unwrap_or("").trim().to_string();
                Json(json!({"response": text})).into_response()
            }
        }
        ("settings", "update_blocklist") => Json(update_blocklist(app, request).await).into_response(),
        _ => return None,
    };
    Some(response)
}

// ---------------------------------------------------------------------------
// configd

/// `Backend::configdRun`: the reply text, `Execute error ...` included. A
/// socket that cannot be reached is PHP's `null`.
async fn configd_run(app: &App, event: &str) -> Value {
    match configd::run(&app.inner.configd_socket, event).await {
        Ok(text) => Value::String(text),
        Err(text) if text.starts_with("Execute error") || text.trim_start().starts_with("Action not allowed") => {
            Value::String(text)
        }
        Err(_) => Value::Null,
    }
}

/// `Backend::configdpRun`: each parameter appended as `escapeshellarg`.
fn configdp(event: &str, params: &[&str]) -> String {
    let mut out = event.to_string();
    for param in params {
        out.push(' ');
        out.push('\'');
        out.push_str(&param.replace('\'', "'\\''"));
        out.push('\'');
    }
    out
}

/// `json_decode(configdpRun(...), true)` as an ordered tree; `None` is PHP's `null`.
async fn configd_tree(app: &App, event: &str) -> Option<J> {
    let text = configd::run(&app.inner.configd_socket, event).await.ok()?;
    J::parse(text.trim())
}

fn json_body(tree: &J) -> Response {
    let mut out = String::new();
    tree.write(&mut out);
    ([(header::CONTENT_TYPE, "application/json; charset=UTF-8")], out).into_response()
}

// ---------------------------------------------------------------------------
// OverviewController

/// `RollingAction($timeperiod, $clients = '0')`.
async fn rolling(app: &App, timeperiod: &str, clients: &str) -> Response {
    let interval = if sanitize_number_int(timeperiod) == 1.0 { "60" } else { "600" };
    let kind = if php_empty_str(clients) { "rolling" } else { "clients" };
    let event = configdp(&format!("unbound qstats {kind}"), &[interval, timeperiod]);
    let tree = configd_tree(app, &event).await.unwrap_or(J::Arr(Vec::new()));
    json_body(&tree)
}

/// `totalsAction($maximum)`: `top_blocked` rows get the blocklist's display
/// name and, for grouped lists, its `category`.
async fn totals(app: &App, maximum: &str) -> Response {
    let event = configdp("unbound qstats totals", &[maximum]);
    let Some(mut tree) = configd_tree(app, &event).await.filter(J::is_array) else {
        return json_body(&J::Arr(Vec::new()));
    };
    let types = blocklist_types();
    if let Some(J::Obj(rows)) = tree.get_mut("top_blocked") {
        for (_, props) in rows.iter_mut() {
            let list = props.get("blocklist").map(J::php_string).unwrap_or_default();
            let known = types.iter().find(|(key, _, _)| *key == list);
            if let Some((_, _, Some(group))) = known {
                props.set("category", J::Str(group.clone()));
            }
            let shown = match known {
                Some((_, label, _)) => J::Str(label.clone()),
                None => props.get("blocklist").cloned().unwrap_or(J::Null),
            };
            props.set("blocklist", shown);
        }
    }
    json_body(&tree)
}

/// `searchQueriesAction`: a client drill-down when `client`, `timeStart` and
/// `timeEnd` are given (the times as JSON integers, as PHP's `is_int` needs),
/// otherwise the last 1000 queries. Rows are decorated and paged like
/// `searchRecordsetBase`.
async fn search_queries(app: &App, request: &Request<'_>) -> Response {
    let posted = |name: &str| request.body.and_then(|body| body.get(name)).cloned();
    let client = posted("client")
        .and_then(|value| value.as_str().map(str::to_string))
        .or_else(|| request.query("client"))
        .filter(|client| client.parse::<IpAddr>().is_ok());
    let start = posted("timeStart").and_then(|value| value.as_i64());
    let end = posted("timeEnd").and_then(|value| value.as_i64());
    let event = match (client, start, end) {
        (Some(client), Some(start), Some(end)) => {
            configdp("unbound qstats query", &[&client, &start.to_string(), &end.to_string()])
        }
        _ => configdp("unbound qstats details", &["1000"]),
    };
    let parsed = configd_tree(app, &event).await.unwrap_or(J::Arr(Vec::new()));
    let policies = policies(app);
    let types = blocklist_types();
    let mut rows: Vec<J> = match parsed {
        J::Arr(rows) => rows,
        J::Obj(rows) => rows.into_iter().map(|(_, row)| row).collect(),
        _ => Vec::new(),
    };
    for row in rows.iter_mut() {
        let list = row.get("blocklist").map(J::php_string).unwrap_or_default();
        let known = types.iter().find(|(key, _, _)| *key == list);
        if let Some((_, _, Some(group))) = known {
            row.set("category", J::Str(group.clone()));
        }
        let shown = match known {
            Some((_, label, _)) => J::Str(label.clone()),
            None => row.get("blocklist").cloned().unwrap_or(J::Null),
        };
        row.set("blocklist", shown);
        let uuid = row.get("uuid").map(J::php_string).unwrap_or_default();
        let policy = policies
            .get(&uuid)
            .and_then(|policy| policy.get("description"))
            .map(J::php_string)
            .unwrap_or_default();
        row.set("policy", J::Str(policy));
        let action = row.get("action").map(J::php_string).unwrap_or_default();
        let source = row.get("source").map(J::php_string).unwrap_or_default();
        let rcode = row.get("rcode").map(J::php_string).unwrap_or_default();
        let status = match action.as_str() {
            "Block" => 3,
            "Drop" => 4,
            _ if ["Local", "Local-data", "Cache"].contains(&source.as_str()) => 1,
            _ if rcode != "NOERROR" => 2,
            _ => 0,
        };
        row.set("status", J::Num(status.to_string()));
    }
    json_body(&recordset(rows, if request.is_get { None } else { request.body }))
}

/// `getPoliciesAction`: `dnsbl.blocklist` as `getNodeContent` presents it,
/// the stored value plus `%field` where the display text differs, in model
/// order.
fn policies(app: &App) -> J {
    let empty = J::Arr(Vec::new());
    let Ok(model) = load_feature(MODEL) else {
        return empty;
    };
    let document = {
        let _guard = app.inner.gate.lock().expect("lock");
        match load_config(app) {
            Ok(document) => document,
            Err(_) => return empty,
        }
    };
    let bound = model.bind(&document);
    let (Ok(items), Ok(schema)) = (model.array(&bound, BLOCKLIST), model.item_schema(BLOCKLIST)) else {
        return empty;
    };
    J::Obj(items.iter().map(|item| (item.uuid.clone(), node_content(schema, &item.children))).collect())
}

fn node_content(schema: &[NodeSchema], nodes: &[(String, NodeValue)]) -> J {
    let mut out = Vec::new();
    for node in schema {
        let NodeKind::Leaf(spec) = &node.kind else {
            continue;
        };
        let value = leaf(nodes, &node.name);
        out.push((node.name.clone(), J::Str(value.clone())));
        if !spec.options.is_empty() {
            // BaseListField::getDescription: display names joined by ", ".
            let shown: Vec<String> = value
                .split(',')
                .filter(|item| !item.is_empty())
                .map(|item| {
                    spec.options
                        .iter()
                        .find(|(key, _)| key == item)
                        .map(|(_, label)| label.clone())
                        .unwrap_or_else(|| item.to_string())
                })
                .collect();
            let shown = shown.join(", ");
            if shown != value {
                out.push((format!("%{}", node.name), J::Str(shown)));
            }
        }
    }
    J::Obj(out)
}

// ---------------------------------------------------------------------------
// ServiceController

/// `ApiMutableServiceControllerBase::statusAction` for `unbound`.
async fn service_status(app: &App) -> Value {
    let reply = configd_run(app, "'unbound' status").await;
    let reply = reply.as_str().unwrap_or("");
    let enabled = general_leaf(app, "enabled") == "1";
    let status = if reply.find("not running").is_some_and(|at| at > 0) {
        if enabled {
            "stopped"
        } else {
            "disabled"
        }
    } else if reply.find("is running").is_some_and(|at| at > 0) {
        "running"
    } else if !enabled {
        "disabled"
    } else {
        "unknown"
    };
    json!({
        "status": status,
        "widget": {"caption_restart": "Restart", "caption_start": "Start", "caption_stop": "Stop"},
    })
}

// ---------------------------------------------------------------------------
// SettingsController::updateBlocklistAction

async fn update_blocklist(app: &App, request: &Request<'_>) -> Value {
    let failed = json!({"status": "failed"});
    if request.is_get {
        return failed;
    }
    let field = |name: &str| request.body.and_then(|body| body.get(name)).map(php_scalar);
    let (Some(domain), Some(kind), Some(uuid)) = (field("domain"), field("type"), field("uuid")) else {
        return failed;
    };
    let value = domain.trim_end_matches('.').to_string();
    {
        let _guard = app.inner.gate.lock().expect("lock");
        let Ok(model) = load_feature(MODEL) else {
            return failed;
        };
        let Ok(mut document) = load_config(app) else {
            return failed;
        };
        if !blocklist_edit(&model, &mut document, &uuid, &kind, &value) {
            return failed;
        }
        if store_config(app, &document).is_err() {
            return failed;
        }
    }
    let action = if kind == "allowlists" { "allow" } else { "block" };
    let event = configdp("unbound dnsblquick", &[&uuid, &domain, action]);
    let status = configd_run(app, &event).await;
    let status = status.as_str().unwrap_or("").trim().to_string();
    if status != "OK" && status.contains("99") {
        return json!({
            "errorMessage": "The action was successfully applied, but could not be loaded into Unbound because another update process is already active. Please re-apply the Unbound blocklists settings manually.",
            "errorTitle": "Blocklist error",
        });
    }
    json!({"status": status})
}

/// Adds `value` to the policy's `kind` list (moving it out of the opposite
/// list), validates the model and writes it. `false` when PHP returns
/// `failed` without saving: unknown policy, unknown list, or already listed.
fn blocklist_edit(model: &Model, document: &mut Document, uuid: &str, kind: &str, value: &str) -> bool {
    if kind != "allowlists" && kind != "blocklists" {
        return false;
    }
    let mut bound = model.bind(document);
    let Ok(items) = model.array(&bound, BLOCKLIST) else {
        return false;
    };
    let mut items: Vec<ArrayItem> = items.clone();
    let Some(item) = items.iter_mut().find(|item| item.uuid == uuid) else {
        return false;
    };
    let existing: Vec<String> = leaf(&item.children, kind).split(',').map(str::to_string).collect();
    if existing.iter().any(|entry| entry == value) {
        return false;
    }
    let other = if kind == "allowlists" { "blocklists" } else { "allowlists" };
    let other_list: Vec<String> = leaf(&item.children, other).split(',').map(str::to_string).collect();
    if other_list.iter().any(|entry| entry == value) {
        let kept: Vec<String> = other_list.into_iter().filter(|entry| entry != value).collect();
        set_leaf(&mut item.children, other, kept.join(","));
    }
    let mut list: Vec<String> = existing.into_iter().filter(|entry| !entry.is_empty()).collect();
    list.push(value.to_string());
    set_leaf(&mut item.children, kind, list.join(","));
    if model.replace_items(&mut bound, BLOCKLIST, items).is_err() {
        return false;
    }
    if !model.validate(&bound).is_empty() {
        return false;
    }
    model.write(document, &bound);
    true
}

// ---------------------------------------------------------------------------
// model helpers

fn general_leaf(app: &App, name: &str) -> String {
    let Ok(model) = load_feature(MODEL) else {
        return String::new();
    };
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(document) = load_config(app) else {
        return String::new();
    };
    let bound = model.bind(&document);
    bound
        .nodes
        .iter()
        .find(|(key, _)| key == "general")
        .and_then(|(_, node)| match node {
            NodeValue::Container(children) => Some(leaf(children, name)),
            _ => None,
        })
        .unwrap_or_default()
}

fn blocklist_items(app: &App) -> Vec<ArrayItem> {
    let Ok(model) = load_feature(MODEL) else {
        return Vec::new();
    };
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(document) = load_config(app) else {
        return Vec::new();
    };
    let bound = model.bind(&document);
    model.array(&bound, BLOCKLIST).cloned().unwrap_or_default()
}

fn leaf(nodes: &[(String, NodeValue)], name: &str) -> String {
    nodes
        .iter()
        .find_map(|(key, node)| match node {
            NodeValue::Leaf(text) if key == name => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

fn set_leaf(nodes: &mut [(String, NodeValue)], name: &str, value: String) {
    if let Some((_, node)) = nodes.iter_mut().find(|(key, _)| key == name) {
        *node = NodeValue::Leaf(value);
    }
}

/// `blocklist.type` options as `getNodeData` gives them: key, display value,
/// and the `optgroup` for grouped options. Read from the model XML, because
/// the model engine flattens the groups.
fn blocklist_types() -> Vec<(String, String, Option<String>)> {
    let Ok(document) = Document::load_file(models_root().join(MODEL)) else {
        return Vec::new();
    };
    let options = ["items", "dnsbl", "blocklist", "type", "OptionValues"]
        .iter()
        .try_fold(&document.root, |element, name| element.child(name));
    let Some(options) = options else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for child in options.element_children() {
        if child.has_element_child() {
            let group = child.attr("value").unwrap_or(&child.name).to_string();
            for nested in child.element_children() {
                let label = nested.text();
                let label = if label.is_empty() { group.clone() } else { label };
                out.push((nested.name.clone(), label, Some(group.clone())));
            }
        } else {
            let key = child.attr("value").unwrap_or(&child.name).to_string();
            let label = child.text();
            out.push((key.clone(), if label.is_empty() { key } else { label }, None));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// PHP conversions

/// `filter_var($v, FILTER_SANITIZE_NUMBER_INT)` compared loosely with an int.
fn sanitize_number_int(value: &str) -> f64 {
    let kept: String = value.chars().filter(|c| c.is_ascii_digit() || *c == '+' || *c == '-').collect();
    kept.parse::<f64>().unwrap_or(f64::NAN)
}

fn php_empty_str(value: &str) -> bool {
    value.is_empty() || value == "0"
}

fn php_scalar(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(true) => "1".into(),
        _ => String::new(),
    }
}

/// `intval()` of a posted value.
fn php_intval(value: &Value) -> i64 {
    match value {
        Value::Number(number) => number.as_i64().unwrap_or_else(|| number.as_f64().unwrap_or(0.0) as i64),
        Value::String(text) => {
            let text = text.trim_start();
            let (sign, digits) = match text.strip_prefix('-') {
                Some(rest) => (-1, rest),
                None => (1, text.strip_prefix('+').unwrap_or(text)),
            };
            let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<i64>().map(|number| sign * number).unwrap_or(0)
        }
        Value::Bool(true) => 1,
        _ => 0,
    }
}

/// `ApiControllerBase::searchRecordsetBase($records)` with no field list,
/// default sort, or filter: `rowCount`, `current`, `searchPhrase` and `sort`
/// from the POST body.
fn recordset(mut records: Vec<J>, body: Option<&Value>) -> J {
    let posted = |name: &str| body.and_then(|body| body.get(name));
    let mut per_page = posted("rowCount").map(php_intval).unwrap_or(9999);
    if per_page == -1 {
        per_page = records.len() as i64;
    }
    let current = posted("current").map(php_intval).unwrap_or(1);
    let phrase = posted("searchPhrase").map(php_scalar).unwrap_or_default();
    let clauses: Vec<String> = phrase.split_whitespace().map(str::to_lowercase).collect();
    if let Some(Value::Object(sort)) = posted("sort") {
        if let Some((key, order)) = sort.iter().next() {
            let descending = order.as_str() != Some("asc");
            records.sort_by(|left, right| {
                let a = left.get(key).map(J::php_string).unwrap_or_default();
                let b = right.get(key).map(J::php_string).unwrap_or_default();
                let order = natcasecmp(&a, &b);
                if descending {
                    order.reverse()
                } else {
                    order
                }
            });
        }
    }
    let matched: Vec<J> = records
        .into_iter()
        .filter(|record| {
            clauses.iter().all(|clause| match record {
                J::Obj(fields) => fields.iter().any(|(_, value)| value.flat_text().to_lowercase().contains(clause)),
                _ => false,
            })
        })
        .collect();
    let total = matched.len();
    let offset = ((current - 1) * per_page).max(0) as usize;
    let rows: Vec<J> = matched.into_iter().skip(offset).take(per_page.max(0) as usize).collect();
    J::Obj(vec![
        ("total".into(), J::Num(total.to_string())),
        ("rowCount".into(), J::Num(rows.len().to_string())),
        ("current".into(), J::Num(current.to_string())),
        ("rows".into(), J::Arr(rows)),
    ])
}

/// `strnatcasecmp`: digit runs compare by value, the rest case-insensitively.
fn natcasecmp(left: &str, right: &str) -> Ordering {
    let a: Vec<char> = left.to_lowercase().chars().collect();
    let b: Vec<char> = right.to_lowercase().chars().collect();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let si = i;
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let x: String = a[si..i].iter().collect::<String>().trim_start_matches('0').to_string();
            let y: String = b[sj..j].iter().collect::<String>().trim_start_matches('0').to_string();
            let order = x.len().cmp(&y.len()).then_with(|| x.cmp(&y));
            if order != Ordering::Equal {
                return order;
            }
        } else {
            let order = a[i].cmp(&b[j]);
            if order != Ordering::Equal {
                return order;
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

// ---------------------------------------------------------------------------
// Order-keeping JSON, as PHP arrays keep insertion order.

#[derive(Clone, Debug, PartialEq)]
enum J {
    Null,
    Bool(bool),
    /// The number as written, after PHP's float re-encoding.
    Num(String),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    fn parse(text: &str) -> Option<J> {
        let mut parser = Parser { chars: text.chars().collect(), at: 0 };
        let value = parser.value()?;
        parser.space();
        (parser.at == parser.chars.len()).then_some(value)
    }

    fn is_array(&self) -> bool {
        matches!(self, J::Arr(_) | J::Obj(_))
    }

    fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(fields) => fields.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    fn get_mut(&mut self, key: &str) -> Option<&mut J> {
        match self {
            J::Obj(fields) => fields.iter_mut().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    /// `$array[$key] = $value`: replaces in place, or appends.
    fn set(&mut self, key: &str, value: J) {
        if let J::Obj(fields) = self {
            match fields.iter_mut().find(|(name, _)| name == key) {
                Some((_, slot)) => *slot = value,
                None => fields.push((key.to_string(), value)),
            }
        }
    }

    /// `(string)$value` for a scalar.
    fn php_string(&self) -> String {
        match self {
            J::Str(text) => text.clone(),
            J::Num(text) => text.clone(),
            J::Bool(true) => "1".into(),
            _ => String::new(),
        }
    }

    /// A field as `searchRecordsetBase` searches it: arrays flattened with spaces.
    fn flat_text(&self) -> String {
        match self {
            J::Arr(items) => items.iter().map(J::flat_text).collect::<Vec<_>>().join(" "),
            J::Obj(fields) => fields.iter().map(|(_, value)| value.flat_text()).collect::<Vec<_>>().join(" "),
            other => other.php_string(),
        }
    }

    fn write(&self, out: &mut String) {
        match self {
            J::Null => out.push_str("null"),
            J::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
            J::Num(text) => out.push_str(text),
            J::Str(text) => out.push_str(&serde_json::to_string(text).unwrap_or_default()),
            J::Arr(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            J::Obj(fields) if fields.is_empty() => out.push_str("[]"),
            J::Obj(fields) => {
                // PHP writes an array with keys 0..n-1 in order as a list.
                let sequential = fields.iter().enumerate().all(|(index, (key, _))| *key == index.to_string());
                if sequential {
                    J::Arr(fields.iter().map(|(_, value)| value.clone()).collect()).write(out);
                    return;
                }
                out.push('{');
                for (index, (key, value)) in fields.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::to_string(key).unwrap_or_default());
                    out.push(':');
                    value.write(out);
                }
                out.push('}');
            }
        }
    }
}

struct Parser {
    chars: Vec<char>,
    at: usize,
}

impl Parser {
    fn space(&mut self) {
        while self.chars.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }

    fn eat(&mut self, word: &str) -> bool {
        let end = self.at + word.chars().count();
        if end <= self.chars.len() && self.chars[self.at..end].iter().copied().eq(word.chars()) {
            self.at = end;
            true
        } else {
            false
        }
    }

    fn value(&mut self) -> Option<J> {
        self.space();
        match self.chars.get(self.at)? {
            '{' => {
                self.at += 1;
                let mut fields: Vec<(String, J)> = Vec::new();
                self.space();
                if self.eat("}") {
                    return Some(J::Obj(fields));
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    self.space();
                    if !self.eat(":") {
                        return None;
                    }
                    let value = self.value()?;
                    // A repeated key keeps its first position, as in PHP.
                    match fields.iter_mut().find(|(name, _)| *name == key) {
                        Some((_, slot)) => *slot = value,
                        None => fields.push((key, value)),
                    }
                    self.space();
                    if self.eat(",") {
                        continue;
                    }
                    return self.eat("}").then_some(J::Obj(fields));
                }
            }
            '[' => {
                self.at += 1;
                let mut items = Vec::new();
                self.space();
                if self.eat("]") {
                    return Some(J::Arr(items));
                }
                loop {
                    items.push(self.value()?);
                    self.space();
                    if self.eat(",") {
                        continue;
                    }
                    return self.eat("]").then_some(J::Arr(items));
                }
            }
            '"' => self.string().map(J::Str),
            't' => self.eat("true").then_some(J::Bool(true)),
            'f' => self.eat("false").then_some(J::Bool(false)),
            'n' => self.eat("null").then_some(J::Null),
            _ => self.number(),
        }
    }

    fn number(&mut self) -> Option<J> {
        let start = self.at;
        while self
            .chars
            .get(self.at)
            .is_some_and(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'))
        {
            self.at += 1;
        }
        let raw: String = self.chars[start..self.at].iter().collect();
        if raw.is_empty() {
            return None;
        }
        let float = raw.parse::<f64>().ok()?;
        let integral = !raw.contains(['.', 'e', 'E']);
        if integral && raw.parse::<i64>().is_ok() {
            return Some(J::Num(raw));
        }
        // json_decode makes a float; json_encode (serialize_precision -1)
        // writes the shortest form, an integral value without a fraction.
        if float.fract() == 0.0 && float.abs() < 1e15 {
            return Some(J::Num(format!("{}", float as i64)));
        }
        Some(J::Num(serde_json::Number::from_f64(float).map(|n| n.to_string()).unwrap_or(raw)))
    }

    fn string(&mut self) -> Option<String> {
        if !self.eat("\"") {
            return None;
        }
        let mut out = String::new();
        loop {
            let c = *self.chars.get(self.at)?;
            self.at += 1;
            match c {
                '"' => return Some(out),
                '\\' => {
                    let escaped = *self.chars.get(self.at)?;
                    self.at += 1;
                    match escaped {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let high = self.hex4()?;
                            if (0xD800..0xDC00).contains(&high) && self.eat("\\u") {
                                let low = self.hex4()?;
                                let code = 0x10000 + ((high - 0xD800) << 10) + (low.wrapping_sub(0xDC00) & 0x3FF);
                                out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                            } else {
                                out.push(char::from_u32(high).unwrap_or('\u{FFFD}'));
                            }
                        }
                        _ => return None,
                    }
                }
                other => out.push(other),
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let end = self.at + 4;
        if end > self.chars.len() {
            return None;
        }
        let text: String = self.chars[self.at..end].iter().collect();
        self.at = end;
        u32::from_str_radix(&text, 16).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{app_on, fake_configd, send, uuid_nonce};

    const TOTALS: &str = include_str!("../../../testdata/lobby/unbound/totals.json");
    const DETAILS: &str = include_str!("../../../testdata/lobby/unbound/details.json");
    const ROLLING: &str = include_str!("../../../testdata/lobby/unbound/rolling.json");
    const CLIENTS: &str = include_str!("../../../testdata/lobby/unbound/clients.json");

    const POLICY: &str = "5d7c5c2e-6f86-4c1e-9d1a-0b9a3c2a1f10";

    fn config(stats: &str, enabled: &str, dnsbl: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("opn-lobby-unbound-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.xml");
        std::fs::write(
            &path,
            format!(
                "<opnsense><system><hostname>fw</hostname></system><OPNsense><unboundplus version=\"1.0.15\"><general><enabled>{enabled}</enabled><stats>{stats}</stats></general><dnsbl>{dnsbl}</dnsbl></unboundplus></OPNsense></opnsense>"
            ),
        )
        .unwrap();
        (dir, path)
    }

    fn policy_xml(enabled: &str, allow: &str, block: &str) -> String {
        format!(
            "<blocklist uuid=\"{POLICY}\"><enabled>{enabled}</enabled><type>ag,hgz002</type><lists/><allowlists>{allow}</allowlists><blocklists>{block}</blocklists><wildcards/><source_nets/><address/><nxdomain>0</nxdomain><cache_ttl>72000</cache_ttl><description>kids</description></blocklist>"
        )
    }

    fn with_socket(path: &std::path::Path, socket: std::path::PathBuf) -> App {
        App::with_socket(path.to_path_buf(), Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(), socket)
    }

    #[tokio::test]
    async fn is_enabled_reads_general_stats_and_blocklists() {
        let (dir, path) = config("1", "1", &policy_xml("1", "", ""));
        let app = app_on(&path);
        assert_eq!(send(&app, "GET", "/api/unbound/overview/is_enabled", "").await, json!({"enabled": "1"}));
        assert_eq!(send(&app, "GET", "/api/unbound/overview/is_block_list_enabled", "").await, json!({"enabled": true}));
        let (dir2, path2) = config("0", "1", &policy_xml("0", "", ""));
        let app = app_on(&path2);
        assert_eq!(send(&app, "GET", "/api/unbound/overview/is_enabled", "").await, json!({"enabled": "0"}));
        assert_eq!(send(&app, "GET", "/api/unbound/overview/is_block_list_enabled", "").await, json!({"enabled": false}));
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(dir2);
    }

    #[tokio::test]
    async fn policies_are_node_content_with_display_values() {
        let (dir, path) = config("1", "1", &policy_xml("1", "good.example", ""));
        let app = app_on(&path);
        let body = send(&app, "GET", "/api/unbound/overview/get_policies", "").await;
        let policy = &body[POLICY];
        assert_eq!(policy["enabled"], "1");
        assert_eq!(policy["type"], "ag,hgz002");
        assert_eq!(policy["%type"], "AdGuard List, NORMAL - Relaxed/Balanced Blocking");
        assert_eq!(policy["allowlists"], "good.example");
        assert_eq!(policy["description"], "kids");
        assert!(policy.get("%enabled").is_none());
        let (dir2, path2) = config("1", "1", "");
        assert_eq!(send(&app_on(&path2), "GET", "/api/unbound/overview/get_policies", "").await, json!([]));
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(dir2);
    }

    #[tokio::test]
    async fn rolling_picks_interval_and_kind() {
        let (socket, seen, thread) = fake_configd(
            |event| if event.contains("clients") { CLIENTS } else { ROLLING },
            3,
        );
        let (dir, path) = config("1", "1", "");
        let app = with_socket(&path, socket);
        let body = send(&app, "GET", "/api/unbound/overview/rolling/24", "").await;
        assert_eq!(body, serde_json::from_str::<Value>(ROLLING).unwrap());
        let clients = send(&app, "GET", "/api/unbound/overview/rolling/1/1", "").await;
        // An empty interval is an empty PHP array, written as `[]`.
        let mut expected = serde_json::from_str::<Value>(CLIENTS).unwrap();
        for (_, interval) in expected.as_object_mut().unwrap().iter_mut() {
            if interval.as_object().is_some_and(|map| map.is_empty()) {
                *interval = json!([]);
            }
        }
        assert_eq!(clients, expected);
        send(&app, "GET", "/api/unbound/overview/rolling/12/0", "").await;
        thread.join().unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            vec![
                "unbound qstats rolling '600' '24'".to_string(),
                "unbound qstats clients '60' '1'".to_string(),
                "unbound qstats rolling '600' '12'".to_string(),
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn totals_keep_rank_order_and_name_blocklists() {
        let (socket, seen, thread) = fake_configd(|_| TOTALS, 1);
        let (dir, path) = config("1", "1", "");
        let app = with_socket(&path, socket);
        let uri: axum::http::Uri = "/api/unbound/overview/totals/10".parse().unwrap();
        let request = Request { is_get: true, module: "unbound", controller: "overview", action: "totals", args: &["10"], uri: &uri, body: None };
        let response = answer(&app, &request).await.unwrap();
        let bytes = http_body_util::BodyExt::collect(response.into_body()).await.unwrap().to_bytes();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        thread.join().unwrap();
        assert_eq!(*seen.lock().unwrap(), vec!["unbound qstats totals '10'".to_string()]);
        let parsed: Value = serde_json::from_str(&text).unwrap();
        let source: Value = serde_json::from_str(TOTALS).unwrap();
        // Ranked order survives: the first `top` key is the script's first.
        let first_source = TOTALS.split("\"top\"").nth(1).unwrap().split('"').nth(1).unwrap();
        let first_out = text.split("\"top\"").nth(1).unwrap().split('"').nth(1).unwrap();
        assert_eq!(first_source, first_out);
        assert_eq!(parsed["total"], source["total"]);
        assert_eq!(parsed["top"], source["top"]);
        for (domain, row) in parsed["top_blocked"].as_object().unwrap() {
            let raw = source["top_blocked"][domain]["blocklist"].as_str().unwrap_or("");
            if raw == "ag" {
                assert_eq!(row["blocklist"], "AdGuard List");
                assert_eq!(row["category"], "General Blocklists");
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn totals_without_json_is_an_empty_list() {
        let (socket, _seen, thread) = fake_configd(|_| "", 1);
        let (dir, path) = config("0", "1", "");
        let app = with_socket(&path, socket);
        assert_eq!(send(&app, "GET", "/api/unbound/overview/totals/10", "").await, json!([]));
        thread.join().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn search_queries_decorates_pages_and_drills_down() {
        let (socket, seen, thread) = fake_configd(|_| DETAILS, 3);
        let (dir, path) = config("1", "1", &policy_xml("1", "", ""));
        let app = with_socket(&path, socket);
        let all = send(&app, "POST", "/api/unbound/overview/search_queries", r#"{"current":1,"rowCount":2,"searchPhrase":""}"#).await;
        let source: Vec<Value> = serde_json::from_str(DETAILS).unwrap();
        assert_eq!(all["total"], source.len());
        assert_eq!(all["rowCount"], 2);
        assert_eq!(all["current"], 1);
        let row = &all["rows"][0];
        assert!(row.get("policy").is_some() && row.get("status").is_some());
        for row in all["rows"].as_array().unwrap() {
            let expected = match (row["action"].as_str(), row["source"].as_str(), row["rcode"].as_str()) {
                (Some("Block"), _, _) => 3,
                (Some("Drop"), _, _) => 4,
                (_, Some("Local" | "Local-data" | "Cache"), _) => 1,
                (_, _, Some("NOERROR")) => 0,
                _ => 2,
            };
            assert_eq!(row["status"], expected, "{row}");
        }
        let sorted = send(&app, "POST", "/api/unbound/overview/search_queries", r#"{"current":1,"rowCount":-1,"sort":{"domain":"asc"}}"#).await;
        let domains: Vec<String> = sorted["rows"].as_array().unwrap().iter().map(|row| row["domain"].as_str().unwrap_or("").to_lowercase()).collect();
        let mut expected = domains.clone();
        expected.sort();
        assert_eq!(domains, expected);
        send(&app, "POST", "/api/unbound/overview/search_queries", r#"{"client":"10.0.2.2","timeStart":1763200000,"timeEnd":1763200600}"#).await;
        thread.join().unwrap();
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0], "unbound qstats details '1000'");
        assert_eq!(seen[2], "unbound qstats query '10.0.2.2' '1763200000' '1763200600'");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn search_queries_rejects_a_bad_client_and_string_times() {
        let (socket, seen, thread) = fake_configd(|_| "[]", 2);
        let (dir, path) = config("1", "1", "");
        let app = with_socket(&path, socket);
        let body = send(&app, "POST", "/api/unbound/overview/search_queries", r#"{"client":"nope","timeStart":1,"timeEnd":2}"#).await;
        assert_eq!(body, json!({"total": 0, "rowCount": 0, "current": 1, "rows": []}));
        send(&app, "POST", "/api/unbound/overview/search_queries", r#"{"client":"10.0.2.2","timeStart":"1","timeEnd":"2"}"#).await;
        thread.join().unwrap();
        assert!(seen.lock().unwrap().iter().all(|event| event == "unbound qstats details '1000'"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn reset_and_service_controls_send_the_php_events() {
        let (socket, seen, thread) = fake_configd(
            |event| if event.ends_with("status") { "unbound is running as pid 87367.\n" } else { "OK\n" },
            4,
        );
        let (dir, path) = config("1", "1", "");
        let app = with_socket(&path, socket);
        assert_eq!(send(&app, "GET", "/api/unbound/overview/reset", "").await, json!({"status": "failed"}));
        assert_eq!(send(&app, "POST", "/api/unbound/overview/reset", "{}").await, json!({"status": "OK\n"}));
        let status = send(&app, "POST", "/api/unbound/service/status", "{}").await;
        assert_eq!(status["status"], "running");
        assert_eq!(status["widget"]["caption_restart"], "Restart");
        assert_eq!(send(&app, "POST", "/api/unbound/service/restart", "{}").await, json!({"response": "OK"}));
        assert_eq!(send(&app, "GET", "/api/unbound/service/stop", "").await, json!({"response": []}));
        send(&app, "POST", "/api/unbound/service/stop", "{}").await;
        thread.join().unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            vec!["unbound qstats reset".to_string(), "'unbound' status".into(), "'unbound' restart".into(), "'unbound' stop".into()]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn status_without_a_running_daemon_follows_enabled() {
        let (socket, _seen, thread) = fake_configd(|_| "unbound is not running.\n", 1);
        let (dir, path) = config("1", "0", "");
        let app = with_socket(&path, socket);
        assert_eq!(send(&app, "GET", "/api/unbound/service/status", "").await["status"], "disabled");
        thread.join().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn update_blocklist_moves_the_domain_and_reloads() {
        let (socket, seen, thread) = fake_configd(|_| "OK\n", 1);
        let (dir, path) = config("1", "1", &policy_xml("1", "", "ads.example"));
        let app = with_socket(&path, socket);
        let body = send(
            &app,
            "POST",
            "/api/unbound/settings/update_blocklist",
            &format!(r#"{{"domain":"ads.example.","type":"allowlists","uuid":"{POLICY}"}}"#),
        )
        .await;
        assert_eq!(body, json!({"status": "OK"}));
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("<allowlists>ads.example</allowlists>"), "{written}");
        assert!(written.contains("<blocklists/>") || written.contains("<blocklists></blocklists>"), "{written}");
        // Already listed: refused, nothing sent.
        let again = send(
            &app,
            "POST",
            "/api/unbound/settings/update_blocklist",
            &format!(r#"{{"domain":"ads.example","type":"allowlists","uuid":"{POLICY}"}}"#),
        )
        .await;
        assert_eq!(again, json!({"status": "failed"}));
        thread.join().unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            vec![format!("unbound dnsblquick '{POLICY}' 'ads.example.' 'allow'")]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ordered_json_round_trips_like_php() {
        let tree = J::parse(r#"{"b":1,"a":{"z":0.0,"y":12.5},"l":[1,"xé"],"e":{}}"#).unwrap();
        let mut out = String::new();
        tree.write(&mut out);
        assert_eq!(out, r#"{"b":1,"a":{"z":0,"y":12.5},"l":[1,"xé"],"e":[]}"#);
        assert_eq!(natcasecmp("a10", "A9"), Ordering::Greater);
        assert_eq!(sanitize_number_int("1"), 1.0);
        assert_ne!(sanitize_number_int("24"), 1.0);
    }
}
