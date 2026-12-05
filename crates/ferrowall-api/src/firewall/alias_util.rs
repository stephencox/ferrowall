//! `controllers/OPNsense/Firewall/Api/AliasUtilController.php`: pf's alias tables as
//! loaded, for Firewall: Diagnostics: Aliases.
//!
//! Every table name and address reaches configd as a parameter of its own. Adding to or
//! deleting from a host or network alias changes its stored content too, as PHP does;
//! 26.7.10 fixed our #30 and #31 (an address already listed isn't added again, an IPv6
//! address starting with `:` gets `/128`) and refuses a read-only user the flush, add and
//! delete.

use std::sync::LazyLock;

use ferrowall_model::fields::Field;
use ferrowall_model::Backend;
use hyper::Method;
use regex::Regex;
use serde_json::{json, Value};

use super::param;
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::{Edit, ModelController, Outcome};
use crate::base::search_recordset_base::search_recordset_base;
use crate::diagnostics::firewall::or_nothing;
use crate::mvc::router::{Call, Endpoints, Reply};

const ALIAS: ModelController = ModelController {
    class: r"OPNsense\Firewall\Alias",
    name: "alias",
    save_requires_admin: false,
};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("firewall", "alias_util", "aliases", |call| {
        Box::pin(async move { or_nothing(aliases(call).await) })
    });
    api.route("firewall", "alias_util", "list", |call| {
        Box::pin(list(call))
    });
    api.route("firewall", "alias_util", "flush", |call| {
        Box::pin(flush(call))
    });
    api.route("firewall", "alias_util", "delete", |call| {
        Box::pin(delete(call))
    });
    api.route("firewall", "alias_util", "add", |call| Box::pin(add(call)));
    api.route("firewall", "alias_util", "find_references", |call| {
        Box::pin(async move { or_nothing(find_references(call).await) })
    });
}

/// Characters an address or IP may have: `preg_match("/[^0-9a-f\:\.\/_]/", ...)` refuses
/// anything else.
fn not_an_address(text: &str) -> bool {
    static OTHER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[^0-9a-f:./_]").expect("the pattern is valid"));
    OTHER.is_match(text)
}

/// The route's alias name.
fn alias_name(call: &Call) -> String {
    param(call, 0).unwrap_or_default()
}

/// A posted value as text, when it was posted at all (`hasPost()`).
fn posted(call: &Call, name: &str) -> Option<String> {
    (call.method == Method::POST)
        .then(|| call.post.get(name).map(crate::php::string))
        .flatten()
}

/// `aliasesAction()`: the loaded tables, in natural order ignoring case.
async fn aliases(call: Call) -> Reply {
    ModelController::run(call, |state, _| {
        let answer = state
            .configd
            .configd_run("filter list tables")
            .unwrap_or_default();
        Ok(match serde_json::from_str::<Value>(&answer) {
            Ok(Value::Array(mut tables)) => {
                tables.sort_by(|a, b| {
                    ferrowall_model::strnatcasecmp(&crate::php::string(a), &crate::php::string(b))
                });
                Value::Array(tables)
            }
            Ok(other) => other,
            Err(_) => Value::Null,
        })
    })
    .await
}

/// `listAction($alias)`: the table's entries, searched and paged as `searchRecordsetBase()`.
async fn list(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let answer = state
            .configd
            .configd_run(&configdp("filter list table", &[&alias_name(call)]))
            .unwrap_or_default();
        let items = serde_json::from_str::<Value>(&answer)
            .ok()
            .and_then(|found| found.get("items").cloned())
            .unwrap_or(json!([]));
        Ok(search_recordset_base(&call.post, &items, None, None, None))
    })
    .await
}

/// `flushAction($alias)`: every entry deleted.
async fn flush(call: Call) -> Reply {
    if call.method == Method::POST {
        if let Some(refused) =
            crate::base::api_mutable_model_controller_base::read_only_refusal(&call)
        {
            return refused;
        }
    }
    ModelController::run(call, |state, call| {
        if call.method != Method::POST {
            return Ok(json!({ "status": "failed" }));
        }
        state
            .configd
            .configd_run(&configdp(
                "filter delete table",
                &[&alias_name(call), "ALL"],
            ))
            .unwrap_or_default();
        Ok(json!({ "status": "done" }))
    })
    .await
}

/// `getAlias($name)`: the stored or dynamic alias of that name, by its key.
fn find_alias(edit: &Edit, name: &str) -> Option<String> {
    edit.model
        .get_node_by_reference("aliases.alias")?
        .items()
        .find(|(_, alias)| value(alias, "name") == name)
        .map(|(key, _)| key.to_string())
}

fn value(item: &Field, name: &str) -> String {
    item.child(name)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

/// The alias's type and stored content (one item per line), by its key.
fn stored(edit: &Edit, key: &str) -> (String, Vec<String>) {
    let item = edit
        .model
        .get_node_by_reference(&format!("aliases.alias.{key}"));
    let kind = item.map(|item| value(item, "type")).unwrap_or_default();
    let content = item.map(|item| value(item, "content")).unwrap_or_default();
    let items = if crate::php::empty_text(&content) {
        Vec::new()
    } else {
        content.split('\n').map(String::from).collect()
    };
    (kind, items)
}

/// The address with the mask PHP adds: `/128` when it holds a `:` (26.7.10, our #31), else
/// `/32`.
fn with_mask(address: &str) -> String {
    let v6 = address.contains(':');
    format!("{address}/{}", if v6 { "128" } else { "32" })
}

/// The alias's content set to `items` and saved, then the filter's templates written.
fn store(edit: &mut Edit, key: &str, items: &[String]) -> Outcome {
    if let Some(content) = edit
        .model
        .get_node_by_reference_mut(&format!("aliases.alias.{key}.content"))
    {
        content.set_value(&items.join("\n"));
    }
    edit.save()?;
    let (_, _, state, _, _) = edit.parts();
    state
        .configd
        .configd_run("template reload OPNsense/Filter")
        .unwrap_or_default();
    Ok(Value::Null)
}

/// `deleteAction($alias)`: the address taken out of a host or network alias's content (as
/// given, or with the mask PHP adds), then out of the table.
async fn delete(call: Call) -> Reply {
    let Some(address) = posted(&call, "address") else {
        return Reply::Json(hyper::StatusCode::OK, json!({ "status": "failed" }));
    };
    if let Some(refused) = crate::base::api_mutable_model_controller_base::read_only_refusal(&call)
    {
        return refused;
    }
    let name = alias_name(&call);
    ALIAS
        .edit(call, move |edit| {
            if let Some(key) = find_alias(edit, &name) {
                let (kind, mut items) = stored(edit, &key);
                if matches!(kind.as_str(), "host" | "network") {
                    let masked = if address.contains('/') {
                        address.clone()
                    } else {
                        with_mask(&address)
                    };
                    let mut found = false;
                    for wanted in [&masked, &address] {
                        if let Some(at) = items.iter().position(|item| item == wanted) {
                            items.remove(at);
                            found = true;
                        }
                    }
                    if found {
                        store(edit, &key, &items)?;
                    }
                }
            }
            let (_, _, state, _, _) = edit.parts();
            state
                .configd
                .configd_run(&configdp("filter delete table", &[&name, &address]))
                .unwrap_or_default();
            Ok(json!({ "status": "done" }))
        })
        .await
}

/// `addAction($alias)`: an address added to a host or network alias's content (a network's
/// given its mask), then to the table; only an alias that exists.
async fn add(call: Call) -> Reply {
    let Some(mut address) = posted(&call, "address") else {
        return Reply::Json(hyper::StatusCode::OK, json!({ "status": "failed" }));
    };
    if let Some(refused) = crate::base::api_mutable_model_controller_base::read_only_refusal(&call)
    {
        return refused;
    }
    if not_an_address(&address) {
        return Reply::Json(hyper::StatusCode::OK, json!({ "status": "not_an_address" }));
    }
    let name = alias_name(&call);
    ALIAS
        .edit(call, move |edit| {
            let Some(key) = find_alias(edit, &name) else {
                return Ok(json!({
                    "status": "failed",
                    "status_msg": format!("nonexistent alias {name}"),
                }));
            };
            let (kind, mut items) = stored(edit, &key);
            if matches!(kind.as_str(), "host" | "network") {
                if !address.contains('/') && kind == "network" {
                    address = with_mask(&address);
                }
                // `array_search(...) === false` (26.7.10, our #30): only when not there.
                if !items.contains(&address) {
                    items.push(address.clone());
                    store(edit, &key, &items)?;
                }
            }
            let (_, _, state, _, _) = edit.parts();
            state
                .configd
                .configd_run(&configdp("filter add table", &[&name, &address]))
                .unwrap_or_default();
            Ok(json!({ "status": "done" }))
        })
        .await
}

/// `findReferencesAction()`: the aliases an address is in, `filter find_table_references`.
async fn find_references(call: Call) -> Reply {
    let Some(ip) = posted(&call, "ip") else {
        return Reply::Json(
            hyper::StatusCode::OK,
            json!({ "status": "IP parameter not specified!" }),
        );
    };
    if not_an_address(&ip) {
        return Reply::Json(
            hyper::StatusCode::OK,
            json!({ "status": "Not an IP address!" }),
        );
    }
    ModelController::run(call, move |state, _| {
        let answer = state
            .configd
            .configd_run(&configdp("filter find_table_references", &[&ip]))
            .unwrap_or_default();
        Ok(serde_json::from_str(&answer).unwrap_or(Value::Null))
    })
    .await
}
