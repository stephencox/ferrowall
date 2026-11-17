//! `controllers/OPNsense/Core/Api/MenuController.php`: the menu tree and the menu search,
//! limited to what the user may open.

use std::net::IpAddr;

use ferrowall_model::gettext::Catalog;
use ferrowall_model::Document;
use serde_json::{json, Value};

use crate::acl::Acl;
use crate::menu::{Entry, MenuSystem};
use crate::mvc::request::parse_str;

/// Who is asking: the signed-in user, from where, whether a password change is due, and
/// the language `setLang()` chose for them.
#[derive(Debug, Clone, Copy)]
pub struct Viewer<'a> {
    pub user: &'a str,
    pub remote: IpAddr,
    pub should_change_password: bool,
    pub catalog: &'a Catalog,
}

/// A query parameter as `$this->request->get()` gives it, or `None` when absent.
fn parameter(query: &str, name: &str) -> Option<String> {
    match parse_str(query).get(name) {
        Some(Value::String(text)) => Some(text.clone()),
        _ => None,
    }
}

/// `applyACL()`: a leaf is visible when its URL is accessible, a parent when any child is.
fn apply_acl(entries: &mut [Entry], acl: &Acl, doc: &Document, viewer: Viewer) {
    for entry in entries {
        if entry.children.is_empty() {
            entry.is_visible = acl.is_page_accessible(
                doc,
                viewer.user,
                viewer.remote,
                entry.text("Url"),
                viewer.should_change_password,
            );
        } else {
            apply_acl(&mut entry.children, acl, doc, viewer);
            entry.is_visible = entry.children.iter().any(|child| child.is_visible);
        }
    }
}

fn menu(
    menu: &MenuSystem,
    acl: &Acl,
    doc: &Document,
    viewer: Viewer,
    selected: &str,
) -> Vec<Entry> {
    let mut entries = menu.items(selected, viewer.catalog);
    apply_acl(&mut entries, acl, doc, viewer);
    entries
}

/// `menuToArray()`: the visible entries, each with its visible children and `isVisible`.
fn to_array(entries: &[Entry]) -> Value {
    Value::Array(
        entries
            .iter()
            .filter(|entry| entry.is_visible)
            .map(|entry| {
                let mut fields = entry.fields.clone();
                fields.insert("Children".into(), to_array(&entry.children));
                fields.insert("isVisible".into(), json!(true));
                Value::Object(fields)
            })
            .collect(),
    )
}

/// `treeAction()`: the menu with the item matching `?uri=` selected.
pub fn tree(system: &MenuSystem, acl: &Acl, doc: &Document, viewer: Viewer, query: &str) -> Value {
    let selected = parameter(query, "uri").unwrap_or_default();
    to_array(&menu(system, acl, doc, viewer, &selected))
}

fn contains_ignoring_case(text: &str, query: &str) -> bool {
    text.to_ascii_lowercase()
        .contains(&query.to_ascii_lowercase())
}

/// `search()`: an item whose name holds the query stays as it is; otherwise a parent shows
/// when a child does, and a leaf is hidden.
fn search(entries: &mut [Entry], query: &str) {
    for entry in entries {
        if contains_ignoring_case(entry.text("VisibleName"), query) {
            continue;
        }
        if entry.children.is_empty() {
            if entry.is_visible {
                entry.is_visible = false;
            }
        } else {
            search(&mut entry.children, query);
            entry.is_visible = entry.children.iter().any(|child| child.is_visible);
        }
    }
}

/// `strip_tags()` for the names in a breadcrumb.
fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// `extractMenuLeaves()`: the visible items below their parents, each with its breadcrumb
/// and depth, hidden-only items left out.
fn leaves(entries: &[Entry], parent: Option<(&str, i64)>, items: &mut Vec<Value>) {
    for entry in entries {
        let (breadcrumb, depth) = match parent {
            Some((above, depth)) => (
                format!("{above}: {}", strip_tags(entry.text("VisibleName"))),
                depth + 1,
            ),
            None => (strip_tags(entry.text("VisibleName")), 1),
        };
        if !entry.is_visible {
            continue;
        }
        if !entry.children.is_empty() {
            leaves(&entry.children, Some((&breadcrumb, depth)), items);
        }
        if entry.text("Visibility") != "hidden" {
            let mut fields = entry.fields.clone();
            fields.insert("isVisible".into(), json!(true));
            fields.insert("breadcrumb".into(), json!(breadcrumb));
            fields.insert("depth".into(), json!(depth));
            items.push(Value::Object(fields));
        }
    }
}

/// `searchAction()`: every visible item as a flat list, those not matching `?q=` hidden
/// (an empty `q` searches nothing, `0` does).
pub fn search_items(
    system: &MenuSystem,
    acl: &Acl,
    doc: &Document,
    viewer: Viewer,
    query: &str,
) -> Value {
    let mut entries = menu(system, acl, doc, viewer, "");
    if let Some(q) = parameter(query, "q").filter(|q| !q.is_empty()) {
        search(&mut entries, &q);
    }
    let mut items = Vec::new();
    leaves(&entries, None, &mut items);
    Value::Array(items)
}

/// `GET /api/core/menu/tree`.
pub fn tree_action(
    call: crate::mvc::router::Call,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = crate::mvc::router::Reply> + Send>> {
    Box::pin(answer(call, tree))
}

/// `GET /api/core/menu/search`.
pub fn search_action(
    call: crate::mvc::router::Call,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = crate::mvc::router::Reply> + Send>> {
    Box::pin(answer(call, search_items))
}

type Action = fn(&MenuSystem, &Acl, &Document, Viewer, &str) -> Value;

/// Reads the config and the installed menu off the request workers, then answers.
async fn answer(call: crate::mvc::router::Call, action: Action) -> crate::mvc::router::Reply {
    let state = std::sync::Arc::clone(&call.state);
    let Ok(doc) = state.document().await else {
        return crate::mvc::router::Reply::Json(
            hyper::StatusCode::INTERNAL_SERVER_ERROR,
            json!([]),
        );
    };
    let value = tokio::task::spawn_blocking(move || {
        let system = MenuSystem::load(&state.app_dir, &state.www_dir, &doc);
        let user = call.user.as_ref().map_or("", |user| user.name.as_str());
        let viewer = Viewer {
            user,
            remote: call.remote,
            should_change_password: call.should_change_password,
            catalog: &call.catalog,
        };
        action(&system, &state.acl(), &doc, viewer, &call.query)
    })
    .await
    .unwrap_or_else(|_| json!([]));
    crate::mvc::router::Reply::Json(hyper::StatusCode::OK, value)
}
