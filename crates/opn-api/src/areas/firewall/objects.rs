//! `Firewall\Api\CategoryController` and `Firewall\Api\GroupController` (26.7).

use axum::response::Response;
use opn_model::{Document, Element};
use serde_json::{json, Value};

use super::mvc::{self, ok, reply, Ctl};
use crate::areas::Request;
use crate::App;

const CATEGORY: Ctl = Ctl { model: "OPNsense/Firewall/Category.xml", path: "categories.category", key: "category" };
const GROUP: Ctl = Ctl { model: "OPNsense/Firewall/Group.xml", path: "ifgroupentry", key: "group" };

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "firewall" {
        return None;
    }
    match request.controller {
        "category" => category(app, request).await,
        "group" => group(app, request).await,
        _ => None,
    }
}

fn post_only(request: &Request<'_>) -> bool {
    !request.is_get
}

fn item_name(app: &App, ctl: Ctl, uuid: &str, field: &str) -> Option<String> {
    let loaded = ctl.load(app).ok()?;
    let item = ctl.items(&loaded).into_iter().find(|item| item.uuid == uuid)?;
    mvc::leaves(&item.children, "").get(field).cloned()
}

async fn category(app: &App, request: &Request<'_>) -> Option<Response> {
    let body = mvc::query_and_body(request.uri, request.body);
    match request.action {
        "search_item" => {
            let mut result = CATEGORY.search(app, &body, &["name"], &|_| true).await;
            if request.arg(0).is_some_and(|arg| !arg.is_empty() && arg != "0") {
                if let Some(rows) = result.get_mut("rows").and_then(Value::as_array_mut) {
                    rows.insert(0, json!({"uuid": "", "name": "(No Category)", "auto": "", "color": ""}));
                }
            }
            ok(result)
        }
        "get_item" => Some(reply(CATEGORY.get(app, request.arg(0)).await)),
        "add_item" if post_only(request) => ok(CATEGORY.add(app, request.body)),
        "set_item" if post_only(request) => {
            let uuid = request.arg(0).unwrap_or("");
            let new_name = request.body.and_then(|b| b.get("category")).and_then(|c| c.get("name")).and_then(Value::as_str).map(str::to_string);
            if let (Some(old), Some(new)) = (item_name(app, CATEGORY, uuid, "name"), new_name) {
                if old != new {
                    refactor_legacy(app, |rule| rename_in_list(rule, "category", &old, &new));
                }
            }
            ok(CATEGORY.set(app, uuid, request.body))
        }
        "del_item" if post_only(request) => {
            let uuid = request.arg(0).unwrap_or("");
            if let Some(name) = item_name(app, CATEGORY, uuid, "name") {
                if category_is_used(app, &name) {
                    return ok(json!({"errorMessage": "Cannot delete a category which is still in use.", "errorTitle": "Category in use"}));
                }
                // $internalModelUseSafeDelete: categories are referenced by uuid
                if let Ok(doc) = mvc::load_doc(app) {
                    let usages = mvc::value_in_use(&doc, uuid);
                    if !usages.is_empty() {
                        let message = usages.iter().map(|u| format!("{u}\n")).collect::<String>();
                        return ok(json!({"errorMessage": message, "errorTitle": format!("Item categories.category {{{name}}} in use by:")}));
                    }
                }
            }
            ok(CATEGORY.del(app, uuid))
        }
        "download" => {
            if !request.is_get {
                return ok(Value::Null);
            }
            Some(mvc::export_csv(&CATEGORY.record_set(app, &["auto"])))
        }
        "upload" => {
            let payload = request.body.and_then(|b| b.get("payload")).and_then(Value::as_str);
            match payload {
                Some(payload) if !request.is_get => ok(CATEGORY.import_csv(app, payload, &["name"])),
                _ => ok(json!({"status": "failed"})),
            }
        }
        "add_item" | "set_item" | "del_item" => ok(json!({"result": "failed"})),
        _ => None,
    }
}

/// Category in use by a legacy rule (`filter/rule`, `nat/rule`, `nat/outbound/rule`) by name.
fn category_is_used(app: &App, name: &str) -> bool {
    let Ok(doc) = mvc::load_doc(app) else { return false };
    legacy_rules(&doc).iter().any(|rule| {
        rule.child("category").map(|c| c.text()).unwrap_or_default().split(',').any(|cat| cat == name)
    })
}

fn legacy_rules(doc: &Document) -> Vec<&Element> {
    let mut out = Vec::new();
    if let Some(filter) = doc.root.child("filter") {
        out.extend(filter.children_named("rule"));
    }
    if let Some(nat) = doc.root.child("nat") {
        out.extend(nat.children_named("rule"));
        if let Some(outbound) = nat.child("outbound") {
            out.extend(outbound.children_named("rule"));
        }
    }
    out
}

fn rename_in_list(rule: &mut Element, field: &str, old: &str, new: &str) -> bool {
    let Some(node) = rule.child_where_mut(field, |_| true) else { return false };
    let mut items: Vec<String> = node.text().split(',').map(str::to_string).collect();
    let Some(index) = items.iter().position(|item| item == old) else { return false };
    items.remove(index);
    items.push(new.to_string());
    node.set_text(&items.join(","));
    true
}

/// Apply `change` to every legacy rule and save when something changed.
fn refactor_legacy(app: &App, change: impl Fn(&mut Element) -> bool) -> bool {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut doc) = mvc::load_doc(app) else { return false };
    let mut changed = false;
    for path in [&["filter"][..], &["nat"][..], &["nat", "outbound"][..]] {
        let mut node = Some(&mut doc.root);
        for step in path {
            node = node.and_then(|n| n.child_where_mut(step, |_| true));
        }
        let Some(section) = node else { continue };
        for index in 0..count_rules(section) {
            if let Some(rule) = nth_rule(section, index) {
                changed |= change(rule);
            }
        }
    }
    if changed {
        let _ = mvc::store_doc(app, &doc);
    }
    changed
}

fn count_rules(section: &Element) -> usize {
    section.children_named("rule").count()
}

fn nth_rule(section: &mut Element, index: usize) -> Option<&mut Element> {
    let mut seen = 0;
    section.child_where_mut("rule", |_| {
        let hit = seen == index;
        seen += 1;
        hit
    })
}

const STATIC_GROUPS: [(&str, &str); 3] = [("openvpn", "OpenVPN (Group)"), ("enc0", "IPsec encapsulation"), ("wireguard", "WireGuard (Group)")];

async fn group(app: &App, request: &Request<'_>) -> Option<Response> {
    let body = mvc::query_and_body(request.uri, request.body);
    match request.action {
        "search_item" => {
            let statics: Vec<(String, Vec<(String, String)>)> = STATIC_GROUPS
                .iter()
                .map(|(name, descr)| {
                    (name.to_string(), vec![("sequence".into(), "10".into()), ("ifname".into(), name.to_string()), ("descr".into(), descr.to_string())])
                })
                .collect();
            ok(GROUP.search_with(app, &body, &["ifname"], &|_| true, &statics).await)
        }
        "get_item" => Some(reply(GROUP.get(app, request.arg(0)).await)),
        "get" if request.args.is_empty() => {
            // getAction: the static groups (keyed by name) from the new-item
            // template, then the configured groups by uuid.
            let template = serde_json::to_value(GROUP.get(app, None).await).ok()?.get("group").cloned().unwrap_or_else(|| json!({}));
            let mut entries = serde_json::Map::new();
            for (name, descr) in STATIC_GROUPS {
                let mut item = template.clone();
                item["ifname"] = json!(name);
                item["nogroup"] = json!("");
                item["sequence"] = json!("10");
                item["descr"] = json!(descr);
                entries.insert(name.to_string(), item);
            }
            let uuids: Vec<String> = GROUP.load(app).map(|loaded| GROUP.items(&loaded).into_iter().map(|item| item.uuid).collect()).unwrap_or_default();
            for uuid in uuids {
                if let Ok(Value::Object(mut node)) = serde_json::to_value(GROUP.get(app, Some(&uuid)).await) {
                    if let Some(item) = node.shift_remove("group") {
                        entries.insert(uuid, item);
                    }
                }
            }
            ok(json!({"group": {"ifgroupentry": Value::Object(entries)}}))
        }
        "add_item" if post_only(request) => ok(GROUP.add(app, request.body)),
        "set_item" if post_only(request) => {
            let uuid = request.arg(0).unwrap_or("");
            let new_name = request.body.and_then(|b| b.get("group")).and_then(|c| c.get("ifname")).and_then(Value::as_str).map(str::to_string);
            let mut refactored = false;
            if let (Some(old), Some(new)) = (item_name(app, GROUP, uuid, "ifname"), new_name) {
                if old != new {
                    refactored = refactor_group(app, &old, &new);
                }
            }
            let result = GROUP.set(app, uuid, request.body);
            if refactored {
                mvc::configd(app, "interface invoke registration").await;
            }
            ok(result)
        }
        "del_item" if post_only(request) => {
            let uuid = request.arg(0).unwrap_or("");
            if let Some(name) = item_name(app, GROUP, uuid, "ifname") {
                let uses = group_uses(app, &name);
                if !uses.is_empty() {
                    let listed: String = uses.iter().map(|(key, value)| format!("\n[{key}] {value}")).collect();
                    return ok(json!({"errorMessage": format!("Cannot delete group. Currently in use by {listed}"), "errorTitle": "Group in use"}));
                }
            }
            ok(GROUP.del(app, uuid))
        }
        "reconfigure" => {
            if request.is_get {
                return ok(json!({"status": "failed"}));
            }
            mvc::configd(app, "interface invoke registration").await;
            mvc::configd(app, "filter reload skip_alias").await;
            ok(json!({"status": "ok"}))
        }
        "add_item" | "set_item" | "del_item" => ok(json!({"result": "failed"})),
        _ => None,
    }
}

/// Rule sections `Group::ruleIterator()` walks: legacy, then the MVC filter sections.
const GROUP_SOURCES: [&[&str]; 7] = [
    &["filter", "rule"],
    &["nat", "rule"],
    &["nat", "outbound", "rule"],
    &["OPNsense", "Firewall", "Filter", "rules", "rule"],
    &["OPNsense", "Firewall", "Filter", "snatrules", "rule"],
    &["OPNsense", "Firewall", "Filter", "npt", "rule"],
    &["OPNsense", "Firewall", "Filter", "onetoone", "rule"],
];

fn section_mut<'a>(root: &'a mut Element, path: &[&str]) -> Option<&'a mut Element> {
    let mut node = root;
    for step in path {
        node = node.child_where_mut(step, |_| true)?;
    }
    Some(node)
}

/// `Group::refactor`: rename the group in rule interfaces, networks and NAT targets.
fn refactor_group(app: &App, old: &str, new: &str) -> bool {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut doc) = mvc::load_doc(app) else { return false };
    let mut changed = false;
    for source in GROUP_SOURCES {
        let (parent, leaf) = source.split_at(source.len() - 1);
        let Some(section) = section_mut(&mut doc.root, parent) else { continue };
        for index in 0..section.children_named(leaf[0]).count() {
            let mut seen = 0;
            let Some(rule) = section.child_where_mut(leaf[0], |_| {
                let hit = seen == index;
                seen += 1;
                hit
            }) else {
                continue;
            };
            changed |= replace_in_csv(rule, "interface", old, new);
            for net in ["source", "destination"] {
                if let Some(block) = rule.child_where_mut(net, |_| true) {
                    if let Some(network) = block.child_where_mut("network", |n| n.text() == old) {
                        network.set_text(new);
                        changed = true;
                    }
                }
                changed |= replace_in_csv(rule, &format!("{net}_net"), old, new);
            }
            if let Some(target) = rule.child_where_mut("target", |n| n.text() == old) {
                target.set_text(new);
                changed = true;
            }
        }
    }
    if changed {
        let _ = mvc::store_doc(app, &doc);
    }
    changed
}

fn replace_in_csv(rule: &mut Element, field: &str, old: &str, new: &str) -> bool {
    let Some(node) = rule.child_where_mut(field, |_| true) else { return false };
    let text = node.text();
    if text.is_empty() {
        return false;
    }
    let mut items: Vec<String> = text.split(',').map(str::to_string).collect();
    let Some(index) = items.iter().position(|item| item == old) else { return false };
    items[index] = new.to_string();
    node.set_text(&items.join(","));
    true
}

/// `Group::whereUsed`: `[path] description` for each rule naming the group.
fn group_uses(app: &App, name: &str) -> Vec<(String, String)> {
    let Ok(doc) = mvc::load_doc(app) else { return Vec::new() };
    let mut uses = Vec::new();
    for source in GROUP_SOURCES {
        let (parent, leaf) = source.split_at(source.len() - 1);
        let mut node = Some(&doc.root);
        for step in parent {
            node = node.and_then(|n| n.child(step));
        }
        let Some(section) = node else { continue };
        for (index, rule) in section.children_named(leaf[0]).enumerate() {
            let csv = |field: &str| rule.child(field).map(|n| n.text()).unwrap_or_default().split(',').any(|item| item == name);
            let mut used = csv("interface") || csv("source_net") || csv("destination_net");
            for net in ["source", "destination"] {
                used |= rule.child(net).and_then(|b| b.child("network")).is_some_and(|n| n.text() == name);
            }
            used |= rule.child("target").is_some_and(|n| n.text() == name);
            if used {
                let id = rule.attr("uuid").map(str::to_string).unwrap_or_else(|| index.to_string());
                let descr = rule.child("descr").or_else(|| rule.child("description")).map(|n| n.text()).unwrap_or_default();
                uses.push((format!("{}.{id}", source.join(".")), descr));
            }
        }
    }
    uses
}

#[cfg(test)]
mod tests {
    use crate::areas::firewall::mvc::tests::test_app;
    use crate::tests::send;

    #[tokio::test]
    async fn categories_round_trip_with_php_shapes() {
        let (app, dir) = test_app();
        let added = send(&app, "POST", "/api/firewall/category/add_item", r#"{"category":{"name":"agent-firewall-test","color":"ff0000","auto":"0"}}"#).await;
        assert_eq!(added["result"], "saved", "{added}");
        let uuid = added["uuid"].as_str().unwrap().to_string();
        let found = send(&app, "POST", "/api/firewall/category/search_item/1", r#"{"current":1,"rowCount":50,"sort":{}}"#).await;
        assert_eq!(found["rows"][0]["name"], "(No Category)", "{found}");
        assert_eq!(found["rows"][1]["name"], "agent-firewall-test");
        let bad = send(&app, "POST", &format!("/api/firewall/category/set_item/{uuid}"), r#"{"category":{"color":"zz"}}"#).await;
        assert_eq!(bad["result"], "failed", "{bad}");
        assert!(bad["validations"]["category.color"].is_string(), "{bad}");
        let imported = send(&app, "POST", "/api/firewall/category/upload", r#"{"payload":"name;color\nagent-firewall-test;00ff00\nagent-firewall-test2;0000ff\n"}"#).await;
        assert_eq!(imported["updated"], 1, "{imported}");
        assert_eq!(imported["inserted"], 1, "{imported}");
        let listed = send(&app, "POST", "/api/firewall/category/search_item", r#"{"searchPhrase":"test2"}"#).await;
        assert_eq!(listed["total"], 1, "{listed}");
        let second = listed["rows"][0]["uuid"].as_str().unwrap().to_string();
        let _ = send(&app, "POST", &format!("/api/firewall/category/del_item/{second}"), "{}").await;
        let gone = send(&app, "POST", &format!("/api/firewall/category/del_item/{uuid}"), "{}").await;
        assert_eq!(gone["result"], "deleted", "{gone}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn groups_list_static_children_first_and_refuse_get_reconfigure() {
        let (app, dir) = test_app();
        let listed = send(&app, "POST", "/api/firewall/group/search_item", r#"{"current":1,"rowCount":50,"sort":{}}"#).await;
        let names: Vec<&str> = listed["rows"].as_array().unwrap().iter().map(|r| r["ifname"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["enc0", "openvpn", "wireguard"], "{listed}");
        assert_eq!(listed["rows"][0]["uuid"], "enc0");
        assert_eq!(listed["rows"][0]["descr"], "IPsec encapsulation");
        let get = send(&app, "GET", "/api/firewall/group/reconfigure", "").await;
        assert_eq!(get["status"], "failed");
        let _ = std::fs::remove_dir_all(dir);
    }
}
