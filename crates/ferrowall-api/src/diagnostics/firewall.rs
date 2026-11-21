//! `controllers/OPNsense/Diagnostics/Api/FirewallController.php`: the state table (States),
//! pftop (Sessions), a state's or matching states' kill, the flushes and the rule ids.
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
        Box::pin(query_pf_top(call))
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
                let v6 = item.find(':').is_some_and(|at| at > 0);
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
            Some(clauses),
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
