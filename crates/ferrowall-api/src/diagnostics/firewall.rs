//! `controllers/OPNsense/Diagnostics/Api/FirewallController.php`: the state table (States),
//! pftop (Sessions), a state's or matching states' kill, the flushes and the rule ids; pf's
//! statistics by section; the log (`filter read log`, as read and as streamed), the Live
//! View's filter choices and the Overview's counts of it.
//!
//! What the request says reaches configd only through PHP's sanitizers (`SanitizeFilter`:
//! `query`, `string`, `hexval`) and as parameters of their own. A configd call that fails
//! answers as an empty one does, as PHP's `json_decode()` of its error text leaves null.

use std::sync::LazyLock;

use ferrowall_model::firewall::util::{is_ip_address, is_ip_in_cidr, is_subnet};
use ferrowall_model::{Backend, Config};
use hyper::Method;
use regex::Regex;
use serde_json::{json, Map, Value};

use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::base::search_recordset_base::{posted_int, search_recordset_clauses};
use crate::mvc::router::{Call, Endpoints, Reply};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("diagnostics", "firewall", "query_states", |call| {
        Box::pin(query_states(call))
    });
    api.route("diagnostics", "firewall", "query_pf_top", |call| {
        Box::pin(async move { or_nothing(query_pf_top(call).await) })
    });
    api.route("diagnostics", "firewall", "del_state", |call| {
        Box::pin(del_state(call))
    });
    api.route("diagnostics", "firewall", "kill_states", |call| {
        Box::pin(kill_states(call))
    });
    api.route("diagnostics", "firewall", "list_rule_ids", |call| {
        Box::pin(list_rule_ids(call))
    });
    api.route("diagnostics", "firewall", "flush_states", |call| {
        Box::pin(flush(call, "filter flush states"))
    });
    api.route("diagnostics", "firewall", "flush_sources", |call| {
        Box::pin(flush(call, "filter flush sources"))
    });
    api.route("diagnostics", "firewall", "pf_states", |call| {
        Box::pin(pf_states(call))
    });
    api.route("diagnostics", "firewall", "pf_statistics", |call| {
        Box::pin(async move { or_nothing(ModelController::run(call, pf_statistics).await) })
    });
    api.route("diagnostics", "firewall", "log", |call| {
        Box::pin(async move { or_nothing(ModelController::run(call, log).await) })
    });
    api.route("diagnostics", "firewall", "stream_log", |call| {
        Box::pin(stream_log(call))
    });
    api.route("diagnostics", "firewall", "log_filters", |call| {
        Box::pin(ModelController::run(call, log_filters))
    });
    api.route("diagnostics", "firewall", "stats", |call| {
        Box::pin(async move { or_nothing(ModelController::run(call, stats).await) })
    });
}

/// PHP's null, which `afterExecuteRoute()` sends as an empty body.
pub(crate) fn or_nothing(reply: Reply) -> Reply {
    match reply {
        Reply::Json(hyper::StatusCode::OK, Value::Null) => Reply::from_php(None),
        other => other,
    }
}

/// What `json_encode(json_decode($text, true))` writes: an object without keys, or with the
/// keys 0, 1, ... in order, is a PHP list and comes back as one.
pub(super) fn assoc(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let listed = map
                .keys()
                .enumerate()
                .all(|(at, key)| *key == at.to_string());
            if listed {
                Value::Array(map.into_iter().map(|(_, item)| assoc(item)).collect())
            } else {
                Value::Object(
                    map.into_iter()
                        .map(|(key, item)| (key, assoc(item)))
                        .collect(),
                )
            }
        }
        Value::Array(list) => Value::Array(list.into_iter().map(assoc).collect()),
        other => other,
    }
}

/// `$this->request->get($name)`: the query's value, else the body's.
fn requested(call: &Call, name: &str) -> Option<Value> {
    crate::mvc::request::parse_str(&call.query)
        .get(name)
        .cloned()
        .or_else(|| call.post.get(name).cloned())
}

/// A requested value as text, `default` when it is `empty()`.
fn requested_or(call: &Call, name: &str, default: &str) -> String {
    match requested(call, name) {
        Some(value) if !crate::php::empty(Some(&value)) => crate::php::string(&value),
        _ => default.to_string(),
    }
}

/// configd's JSON answer as `json_decode($answer, true)` leaves it, null when it isn't JSON.
fn decoded(answer: &str) -> Value {
    serde_json::from_str(answer)
        .map(assoc)
        .unwrap_or(Value::Null)
}

/// `pfStatisticsAction($section)`: `filter diag info` of the section (none: empty).
fn pf_statistics(
    state: &crate::AppState,
    call: &Call,
) -> crate::base::api_mutable_model_controller_base::Outcome {
    let section = call.route.params.first().cloned().unwrap_or_default();
    let answer = state
        .configd
        .configd_run(&configdp("filter diag info", &[&section]))
        .unwrap_or_default();
    Ok(decoded(&answer))
}

/// `logAction()`: the log's newest `limit` entries (1000) after `digest`, for a GET.
fn log(
    state: &crate::AppState,
    call: &Call,
) -> crate::base::api_mutable_model_controller_base::Outcome {
    if call.method != Method::GET {
        return Ok(Value::Null);
    }
    let digest = requested_or(call, "digest", "");
    let limit = requested_or(call, "limit", "1000");
    let answer = state
        .configd
        .configd_run(&configdp("filter read log", &[&limit, &digest]))
        .unwrap_or_default();
    Ok(decoded(&answer))
}

/// `streamLogAction()`: `filter stream log` as server-sent events, waiting up to 60 seconds
/// for each line; a browser gets each line escaped, an API key client the stream as it is.
async fn stream_log(call: Call) -> Reply {
    let escape = call.api_key.is_none();
    let headers = vec![
        ("content-type", "text/event-stream;charset=UTF-8".into()),
        ("cache-control", "no-cache".into()),
    ];
    crate::mvc::stream::configd_stream(
        &call,
        "filter stream log",
        std::time::Duration::from_secs(60),
        escape,
        headers,
    )
}

/// `logFiltersAction()`: the actions, the interfaces' names (not groups, not `openvpn`) in
/// natural order ignoring case, and the directions.
fn log_filters(
    state: &crate::AppState,
    _: &Call,
) -> crate::base::api_mutable_model_controller_base::Outcome {
    let mut interfaces = Vec::new();
    if let Ok(config) = Config::open(&state.config_path) {
        let configured = config.document.root.child("interfaces");
        for node in configured
            .into_iter()
            .flat_map(ferrowall_model::Element::elements)
        {
            let text = |name: &str| {
                node.child(name)
                    .map(ferrowall_model::Element::text)
                    .unwrap_or_default()
            };
            if (node.child("type").is_some() && text("type") == "group") || text("if") == "openvpn"
            {
                continue;
            }
            let descr = text("descr");
            interfaces.push(if crate::php::empty_text(&descr) {
                node.name.clone()
            } else {
                descr
            });
        }
    }
    interfaces.sort_by(|a, b| ferrowall_model::strnatcasecmp(a, b));
    Ok(json!({
        "action": ["pass", "block", "rdr", "nat", "binat"],
        "interface_name": interfaces,
        "dir": ["in", "out"],
    }))
}

/// A PHP array key as `json_encode()` writes it again: a decimal integer's text is the
/// integer.
fn array_key(text: &str) -> Value {
    static INTEGER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(0|-?[1-9][0-9]*)$").expect("the pattern is valid"));
    match text.parse::<i64>() {
        Ok(number) if INTEGER.is_match(text) => json!(number),
        _ => json!(text),
    }
}

/// `statsAction()`: the newest `limit` entries (5000) counted by `group_by` (`interface`),
/// the ten most and the rest as "other"; an interface by its name.
fn stats(
    state: &crate::AppState,
    call: &Call,
) -> crate::base::api_mutable_model_controller_base::Outcome {
    if call.method != Method::GET {
        return Ok(Value::Null);
    }
    let limit = requested_or(call, "limit", "5000");
    let group_by = requested_or(call, "group_by", "interface");
    let answer = state
        .configd
        .configd_run(&configdp("filter read log", &[&limit]))
        .unwrap_or_default();
    let records = decoded(&answer);
    let records: Vec<Value> = match records {
        Value::Array(list) => list,
        Value::Object(map) => map.into_iter().map(|(_, record)| record).collect(),
        _ => Vec::new(),
    };
    let mut counted: Vec<(String, u64)> = Vec::new();
    for record in &records {
        // `isset($record[$group_by])`: there and not null.
        let Some(value) = record.get(&group_by).filter(|value| !value.is_null()) else {
            continue;
        };
        let key = crate::php::string(value);
        match counted.iter_mut().find(|(found, _)| *found == key) {
            Some(entry) => entry.1 += 1,
            None => counted.push((key, 1)),
        }
    }
    // arsort(): by count, the most first, equal counts as they came.
    counted.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    let names = if group_by == "interface" {
        interface_names(state, call.catalog.gettext("loopback"))
    } else {
        Vec::new()
    };
    let mut response = Vec::new();
    let mut top = 0;
    for (at, (key, value)) in counted.iter().enumerate() {
        if at < 10 {
            let label = names
                .iter()
                .find(|(device, name)| device == key && !crate::php::empty_text(name))
                .map_or_else(|| array_key(key), |(_, name)| json!(name));
            response.push(json!({ "label": label, "value": value }));
            top += value;
        } else {
            response.push(json!({
                "label": call.catalog.gettext("other"),
                "value": records.len() as u64 - top,
            }));
            break;
        }
    }
    Ok(Value::Array(response))
}

/// `preg_split('/\s+/', ...)`.
static WHITESPACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+").expect("the pattern is valid"));

/// `SanitizeFilter::filter_query()`: digits, letters, spaces, `,*-_.#` and nothing else.
fn query(text: &str) -> String {
    static OTHER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[^0-9,a-zA-Z *\-_.#]").expect("the pattern is valid"));
    OTHER.replace_all(text, "").into_owned()
}

/// `SanitizeFilter::filter_hexval()`: letters and digits only.
fn hexval(text: &str) -> String {
    text.chars().filter(char::is_ascii_alphanumeric).collect()
}

/// `SanitizeFilter::filter_string()`: `htmlspecialchars($input, ENT_QUOTES | ENT_HTML401)`.
fn string(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#039;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
    out
}

/// A posted value as text, empty when it isn't there.
fn posted(call: &Call, name: &str) -> String {
    call.post
        .get(name)
        .map(crate::php::string)
        .unwrap_or_default()
}

/// The configured interfaces' devices with their descriptions, and `lo0`, as the states
/// name each state's interface.
fn interface_names(state: &crate::AppState, loopback: &str) -> Vec<(String, String)> {
    let mut names = vec![("lo0".to_string(), loopback.to_string())];
    if let Ok(config) = Config::open(&state.config_path) {
        let interfaces = config.document.root.child("interfaces");
        for interface in interfaces
            .into_iter()
            .flat_map(ferrowall_model::Element::elements)
        {
            let key = interface.name.as_str();
            let text = |name: &str| {
                interface
                    .child(name)
                    .map(ferrowall_model::Element::text)
                    .unwrap_or_default()
            };
            let descr = text("descr");
            let device = text("if");
            let shown = if crate::php::empty_text(&descr) {
                key.to_string()
            } else {
                descr
            };
            match names.iter_mut().find(|(found, _)| *found == device) {
                Some(entry) => entry.1 = shown,
                None => names.push((device, shown)),
            }
        }
    }
    names
}

/// `queryStatesAction()`: the states configd finds for the phrase and rule, a page of them,
/// each with its interface's name.
async fn query_states(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let empty = json!({ "rows": [], "rowCount": 0, "total": 0, "current": 0 });
        if call.method != Method::POST {
            return Ok(empty);
        }
        let names = interface_names(state, call.catalog.gettext("loopback"));
        let per_page = posted_int(&call.post, "rowCount", 9999);
        let current = posted_int(&call.post, "current", 1);
        let rule = posted(call, "ruleid");
        let rule = if rule.is_empty() {
            String::new()
        } else {
            query(&rule)
        };
        let phrase = posted(call, "searchPhrase");
        let phrase = if phrase.is_empty() {
            String::new()
        } else {
            string(&phrase)
        };
        let sort = match call.post.get("sort") {
            Some(Value::Object(sort)) if !sort.is_empty() => sort
                .iter()
                .next()
                .map(|(key, order)| format!("{key} {}", crate::php::string(order)))
                .unwrap_or_default(),
            _ => String::new(),
        };
        let offset = (current - 1) * per_page;
        let answer = state
            .configd
            .configd_run(&configdp(
                "filter list states",
                &[
                    &phrase,
                    &per_page.to_string(),
                    &offset.to_string(),
                    &rule,
                    &sort,
                ],
            ))
            .unwrap_or_default();
        let Ok(Value::Object(mut found)) = serde_json::from_str::<Value>(&answer) else {
            return Ok(empty);
        };
        let mut rows = match found.shift_remove("details") {
            Some(Value::Array(rows)) => rows,
            _ => Vec::new(),
        };
        for row in &mut rows {
            let device = crate::php::string(&row["iface"]);
            let named = names
                .iter()
                .find(|(key, name)| *key == device && !crate::php::empty_text(name))
                .map_or(device.clone(), |(_, name)| name.clone());
            row["interface"] = json!(named);
        }
        Ok(json!({
            "rows": rows,
            "rowCount": rows.len(),
            "total": found.get("total_entries").cloned().unwrap_or(Value::Null),
            "current": current,
        }))
    })
    .await
}

/// `queryPfTopAction()`: pftop's sessions with each rule's label and description, those
/// of the rule asked for and in the networks the phrase names, searched by its other words.
async fn query_pf_top(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(Value::Null);
        }
        let answer = state
            .configd
            .configd_run("filter diag top")
            .unwrap_or_default();
        let pftop: Value = serde_json::from_str(&answer).unwrap_or(json!([]));
        let (mut clauses, mut networks) = (Vec::new(), Vec::new());
        let phrase = posted(call, "searchPhrase");
        for item in WHITESPACE.split(&phrase) {
            if crate::php::empty_text(item) {
                continue;
            } else if is_subnet(item) {
                networks.push(item.to_string());
            } else if is_ip_address(item) {
                let v6 = item.contains(':');
                networks.push(format!("{item}/{}", if v6 { "128" } else { "32" }));
            } else {
                clauses.push(item.to_string());
            }
        }
        let rule = posted(call, "ruleid");
        let labels = pftop
            .pointer("/metadata/labels")
            .cloned()
            .unwrap_or(Value::Null);
        let mut filter = move |row: &mut Map<String, Value>| {
            let key = crate::php::string(row.get("rule").unwrap_or(&Value::Null));
            if let Some(label) = labels.get(&key) {
                row.insert(
                    "label".into(),
                    label.get("rid").cloned().unwrap_or(Value::Null),
                );
                row.insert(
                    "descr".into(),
                    label.get("descr").cloned().unwrap_or(Value::Null),
                );
            }
            let own = crate::php::string(row.get("label").unwrap_or(&Value::Null));
            if !crate::php::empty_text(&rule) && crate::php::trim(&own) != rule {
                return false;
            }
            if networks.is_empty() {
                return true;
            }
            ["dst_addr", "src_addr", "gw_addr"].iter().any(|field| {
                let address = crate::php::string(row.get(*field).unwrap_or(&Value::Null));
                networks
                    .iter()
                    .any(|network| is_ip_in_cidr(&address, network))
            })
        };
        let details = pftop.get("details").cloned().unwrap_or(json!([]));
        Ok(search_recordset_clauses(
            &call.post,
            &details,
            None,
            None,
            Some(&mut filter),
            Some(clauses.into_iter().map(|clause| vec![clause]).collect()),
        ))
    })
    .await
}

/// `delStateAction($stateid, $creatorid)`: `filter kill state`, its answer as it is.
async fn del_state(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({ "result": "" }));
        }
        let at = |index: usize| hexval(&call.route.params.get(index).cloned().unwrap_or_default());
        let answer = state
            .configd
            .configd_run(&configdp("filter kill state", &[&at(0), &at(1)]))
            .unwrap_or_default();
        Ok(json!({ "result": answer }))
    })
    .await
}

/// `killStatesAction()`: the states matching a filter or a rule killed, and how many.
async fn kill_states(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let failed = json!({ "result": "failed" });
        if call.method != Method::POST {
            return Ok(failed);
        }
        let given =
            |name: &str| (!crate::php::empty(call.post.get(name))).then(|| posted(call, name));
        let filter = given("filter").map(|text| query(&text));
        let rule = given("ruleid").map(|text| hexval(&text));
        // `$filterString != null || $ruleid != null`: an empty sanitized text is null too.
        if filter.as_deref().is_none_or(str::is_empty) && rule.as_deref().is_none_or(str::is_empty)
        {
            return Ok(failed);
        }
        let answer = state
            .configd
            .configd_run(&configdp(
                "filter kill states",
                &[
                    filter.as_deref().unwrap_or(""),
                    rule.as_deref().unwrap_or(""),
                ],
            ))
            .unwrap_or_default();
        Ok(match serde_json::from_str::<Value>(&answer) {
            Ok(found) if !found.is_null() => json!({
                "result": "ok",
                "dropped_states": found.get("dropped_states").cloned().unwrap_or(Value::Null),
            }),
            _ => failed,
        })
    })
    .await
}

/// `listRuleIdsAction()`: the running rules' ids and descriptions.
async fn list_rule_ids(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        if call.method != Method::GET {
            return Ok(json!({ "items": [] }));
        }
        let answer = state
            .configd
            .configd_run("filter list rule_ids")
            .unwrap_or_default();
        Ok(match serde_json::from_str::<Value>(&answer) {
            Ok(found) if !found.is_null() => json!({ "items": found }),
            _ => json!({ "items": [] }),
        })
    })
    .await
}

/// `flushStatesAction()` and `flushSourcesAction()`.
async fn flush(call: Call, action: &'static str) -> Reply {
    ModelController::run(call, move |state, call| {
        if call.method != Method::POST {
            return Ok(json!({ "result": "failed" }));
        }
        state.configd.configd_run(action).unwrap_or_default();
        Ok(json!({ "result": "ok" }))
    })
    .await
}

/// `pfStatesAction()`: the state table's size and limit, from `filter diag state_size`.
async fn pf_states(call: Call) -> Reply {
    ModelController::run(call, |state, _| {
        let answer = state
            .configd
            .configd_run("filter diag state_size")
            .unwrap_or_default();
        let answer = crate::php::trim(&answer);
        if crate::php::empty_text(answer) {
            return Ok(json!({ "result": "failed" }));
        }
        let lines: Vec<&str> = answer.split('\n').collect();
        let second = |line: Option<&&str>| {
            line.and_then(|line| line.split(' ').nth(1))
                .unwrap_or_default()
                .to_string()
        };
        Ok(json!({ "current": second(lines.first()), "limit": second(lines.get(1)) }))
    })
    .await
}

/// `/ui/diagnostics/firewall/rule_lookup` (26.7.10's `ruleLookupAction()`, which replaces
/// `firewall_rule_lookup.php`): to a GET with a non-empty `rid`, a redirect to the rule it
/// names: an MVC rule's uuid to the rules page searching for it; else the first rule of
/// `filter list non_mvc_rules` with that uuid and a `ref`, to that page (when the ref is a
/// local path). Anything else is a 404 without a body.
pub(crate) fn rule_lookup(
    state: &crate::AppState,
    doc: &ferrowall_model::Document,
    method: &hyper::Method,
    query: &str,
) -> hyper::Response<http_body_util::Full<hyper::body::Bytes>> {
    use crate::mvc::response::{response, HTML};
    let not_found = || response(hyper::StatusCode::NOT_FOUND, HTML, "");
    let found = |location: &str| {
        let mut answer = response(hyper::StatusCode::FOUND, HTML, "");
        if let Ok(value) = hyper::header::HeaderValue::from_str(location) {
            answer.headers_mut().insert(hyper::header::LOCATION, value);
        }
        answer
    };
    let rid = match crate::mvc::request::parse_input(query).get("rid") {
        Some(Value::String(rid)) if !rid.is_empty() => rid.clone(),
        _ => return not_found(),
    };
    if *method != Method::GET {
        return not_found();
    }
    let is_rule = |uuid: &str| {
        doc.find("OPNsense/Firewall/Filter/rules/rule")
            .iter()
            .any(|rule| rule.attr("uuid") == Some(uuid))
    };
    if is_uuid(&rid) && is_rule(&rid) {
        return found(&format!(
            "/ui/firewall/filter#search={}",
            rawurlencode(&rid)
        ));
    }
    let answer = state
        .configd
        .configd_run("filter list non_mvc_rules")
        .unwrap_or_default();
    let rules = match serde_json::from_str::<Value>(&answer) {
        Ok(Value::Array(rules)) => rules,
        Ok(Value::Object(rules)) => rules.into_iter().map(|(_, rule)| rule).collect(),
        _ => Vec::new(),
    };
    for rule in rules {
        let Some(Value::String(reference)) = rule.get("ref") else {
            continue;
        };
        if rule.get("uuid") == Some(&Value::String(rid.clone())) && !reference.is_empty() {
            let target = format!("/{}", reference.trim_start_matches('/'));
            return match crate::www::authgui::local_uri(&target) {
                Some(location) => found(&location),
                None => not_found(),
            };
        }
    }
    not_found()
}

/// `Type::isUUID()`: a version 4 uuid in lower case.
fn is_uuid(text: &str) -> bool {
    static UUID: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new("^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$")
            .expect("a valid pattern")
    });
    UUID.is_match(text)
}

/// `rawurlencode()`: letters, digits and `-_.~` as they are, every other byte as `%XX`.
fn rawurlencode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}
