//! System: Configuration: Defaults (`Core\Api\DefaultsController` with
//! `ConfigMaintenance`): the factory LAN address, the full factory reset
//! (detached `system reset_factory_defaults`), and the per-section reset of
//! installed models and legacy sections.

use std::path::{Path, PathBuf};

use axum::response::Response;
use opn_model::{Document, Element, Model};
use serde_json::{json, Value};

use super::{configd_text, reply, user_exception, value_text};
use crate::areas::Request;
use crate::App;

/// `AppConfig::application->configDefault`.
const CONFIG_DEFAULT: &str = "/usr/local/etc/config.xml";

/// `ConfigMaintenance::$legacyPaths`.
const LEGACY_PATHS: [(&str, &str); 5] = [
    ("dhcpd", "Services: ISC DHCPv4 [legacy]"),
    ("dhcpdv6", "Services: ISC DHCPv6 [legacy]"),
    ("filter.rule", "Firewall: Rules [legacy]"),
    ("nat.outbound.rule", "Firewall: NAT: Outbound [legacy]"),
    ("openvpn", "VPN: OpenVPN [legacy]"),
];

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if request.module != "core" || request.controller != "defaults" {
        return None;
    }
    let post = !request.is_get;
    let value = match request.action {
        "get" => json!({"default_ip": default_ip(Path::new(CONFIG_DEFAULT))}),
        "factory_defaults" | "factoryDefaults" => {
            if let Some(denied) = read_only(app) {
                return Some(reply(denied));
            }
            if !post {
                return Some(reply(json!({"status": "failed"})));
            }
            configd_text(app, "&system reset_factory_defaults").await;
            json!({"status": "ok"})
        }
        "get_installed_sections" | "getInstalledSections" => match crate::load_config(app) {
            Ok(document) => json!({"items": installed_sections(&document, &model_map(&crate::models_root()))}),
            Err(_) => json!({"items": []}),
        },
        "reset" => {
            if let Some(denied) = read_only(app) {
                return Some(reply(denied));
            }
            let items: Vec<String> = match request.body.and_then(|body| body.get("items")) {
                Some(Value::Array(items)) if post && !items.is_empty() => items.iter().map(value_text).collect(),
                Some(Value::Object(items)) if post && !items.is_empty() => items.values().map(value_text).collect(),
                _ => return Some(reply(json!({"status": "failed"}))),
            };
            reset(app, &items, &model_map(&crate::models_root()))
        }
        _ => return None,
    };
    Some(reply(value))
}

/// `throwReadOnly()`.
fn read_only(app: &App) -> Option<Value> {
    let user = crate::session_user()?;
    let document = crate::load_config(app).ok()?;
    super::backup::has_privilege(&document, &user, "user-config-readonly")
        .then(|| user_exception(&format!("User {user} denied for write access (user-config-readonly set)"), "General access"))
}

/// The LAN address of the factory config, else `192.168.1.1`.
fn default_ip(path: &Path) -> String {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| Document::parse(text.trim()).ok())
        .and_then(|document| document.root.child("interfaces").and_then(|interfaces| interfaces.child("lan")).and_then(|lan| lan.child("ipaddr")).map(Element::text))
        .filter(|ip| !ip.is_empty())
        .unwrap_or_else(|| "192.168.1.1".into())
}

/// One installed model: `ConfigMaintenance::loadModels()` keyed by dotted mount.
#[derive(Clone, Debug)]
pub(super) struct Mapped {
    pub description: String,
    pub filename: PathBuf,
}

/// Every `<Vendor>/<Module>/<Name>.xml` whose `<Name>.php` extends
/// `BaseModel` directly and whose mount is a config path.
pub(super) fn model_map(root: &Path) -> Vec<(String, Mapped)> {
    let mut files = Vec::new();
    collect_xml(root, &mut files);
    files.sort();
    let mut map: Vec<(String, Mapped)> = Vec::new();
    for xml in files {
        let Ok(php) = std::fs::read_to_string(xml.with_extension("php")) else { continue };
        if !extends_base_model(&php) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&xml) else { continue };
        let mount = tag(&text, "mount");
        if !mount.starts_with('/') {
            continue;
        }
        let key = mount.trim_end_matches('+').trim_start_matches('/').replace('/', ".");
        let entry = Mapped { description: tag(&text, "description").trim().to_string(), filename: xml.clone() };
        match map.iter_mut().find(|(existing, _)| *existing == key) {
            Some(slot) => slot.1 = entry,
            None => map.push((key, entry)),
        }
    }
    map
}

fn collect_xml(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_xml(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "xml") {
            out.push(path);
        }
    }
}

/// `$reflClass->getParentClass()->name == 'OPNsense\Base\BaseModel'`.
fn extends_base_model(php: &str) -> bool {
    php.split("class ").skip(1).any(|declaration| {
        let head: String = declaration.chars().take_while(|c| *c != '{').collect();
        let mut words = head.split_whitespace();
        let _name = words.next();
        words.next() == Some("extends") && words.next().is_some_and(|parent| parent == "BaseModel" || parent == "\\OPNsense\\Base\\BaseModel" || parent == "OPNsense\\Base\\BaseModel")
    })
}

/// The text of the first `<name>` element of a model file.
fn tag(text: &str, name: &str) -> String {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    text.split_once(&open).and_then(|(_, rest)| rest.split_once(&close)).map(|(inner, _)| inner.to_string()).unwrap_or_default()
}

/// `ConfigMaintenance::traverseConfig()` sorted by description (`strcasecmp`).
pub(super) fn installed_sections(document: &Document, map: &[(String, Mapped)]) -> Vec<Value> {
    let mut found: Vec<String> = Vec::new();
    let mut items = Vec::new();
    traverse(&document.root, "", map, &mut found, &mut items);
    items.sort_by(|left: &Value, right: &Value| {
        let left = left["description"].as_str().unwrap_or("").to_lowercase();
        let right = right["description"].as_str().unwrap_or("").to_lowercase();
        left.cmp(&right)
    });
    items
}

fn traverse(node: &Element, path: &str, map: &[(String, Mapped)], found: &mut Vec<String>, items: &mut Vec<Value>) {
    for child in node.element_children() {
        let version = child.attr("version").unwrap_or("");
        if !child.has_element_child() && version.is_empty() {
            continue;
        }
        let this = if path.is_empty() { child.name.clone() } else { format!("{path}.{}", child.name) };
        if found.contains(&this) {
            continue;
        }
        let model = map.iter().find(|(key, _)| *key == this);
        let legacy = LEGACY_PATHS.iter().find(|(key, _)| *key == this);
        if model.is_some() || legacy.is_some() || !version.is_empty() {
            found.push(this.clone());
            let (description, installed) = match (model, legacy) {
                (Some((_, mapped)), _) => (mapped.description.clone(), "1"),
                (None, Some((_, text))) => (text.to_string(), "1"),
                (None, None) => {
                    let described = child.attr("description").unwrap_or("").to_string();
                    let last = this.rsplit('.').next().unwrap_or("");
                    let fallback = last.chars().next().map(|first| first.to_uppercase().collect::<String>() + &last[first.len_utf8()..]).unwrap_or_default();
                    (if described.is_empty() { fallback } else { described }, "0")
                }
            };
            items.push(json!({"description": description, "installed": installed, "id": this}));
        } else {
            traverse(child, &this, map, found, items);
        }
    }
}

/// `resetAction()`: an installed model is set to its defaults, anything else
/// with a version tag (or a legacy path) is removed; then the config is saved.
fn reset(app: &App, items: &[String], map: &[(String, Mapped)]) -> Value {
    let _guard = app.inner.gate.lock().expect("lock");
    let Ok(mut document) = crate::load_config(app) else { return json!({"status": "failed"}) };
    for section in items {
        match map.iter().find(|(key, _)| key == section) {
            Some((_, mapped)) => {
                let Ok(model) = Model::load_file(&mapped.filename) else { return json!({"status": "failed"}) };
                let empty = Document::parse("<opnsense/>").expect("static xml");
                let defaults = model.bind(&empty);
                model.write(&mut document, &defaults);
            }
            None => del_item(&mut document.root, section, ""),
        }
    }
    if super::backup::write_config(app, &mut document, "/api/core/defaults/reset made changes").is_err() {
        return json!({"status": "failed"});
    }
    json!({"status": "ok"})
}

/// `ConfigMaintenance::delItem()`.
fn del_item(node: &mut Element, item: &str, path: &str) {
    let removable = |child: &Element| {
        let this = if path.is_empty() { child.name.clone() } else { format!("{path}.{}", child.name) };
        let version = child.attr("version").unwrap_or("");
        (child.has_element_child() || !version.is_empty()) && (!version.is_empty() || LEGACY_PATHS.iter().any(|(key, _)| *key == this))
    };
    node.retain_elements(|child| {
        let this = if path.is_empty() { child.name.clone() } else { format!("{path}.{}", child.name) };
        !(removable(child) && this == item)
    });
    let names: Vec<String> = node.element_children().filter(|child| child.has_element_child() && !removable(child)).map(|child| child.name.clone()).collect();
    let mut seen: Vec<String> = Vec::new();
    for name in names {
        let occurrence = seen.iter().filter(|done| **done == name).count();
        seen.push(name.clone());
        let mut index = 0;
        let child = node.child_where_mut(&name, |_| {
            index += 1;
            index == occurrence + 1
        });
        if let Some(child) = child {
            let this = if path.is_empty() { name.clone() } else { format!("{path}.{name}") };
            del_item(child, item, &this);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::areas::system::testing::app_with;
    use crate::tests::{fake_configd, send};

    fn models() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("opn-defaults-models-{}", crate::tests::uuid_nonce()));
        let cron = dir.join("OPNsense/Cron");
        std::fs::create_dir_all(&cron).unwrap();
        std::fs::write(cron.join("Cron.xml"), "<model><mount>//OPNsense/cron</mount><version>1.0.4</version><description>Cron settings</description><items><jobs><job type=\"ArrayField\"><enabled type=\"BooleanField\"><Default>1</Default></enabled></job></jobs></items></model>").unwrap();
        std::fs::write(cron.join("Cron.php"), "<?php\nnamespace OPNsense\\Cron;\nuse OPNsense\\Base\\BaseModel;\nclass Cron extends BaseModel\n{\n}\n").unwrap();
        let other = dir.join("OPNsense/Other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("Other.xml"), "<model><mount>//OPNsense/other</mount><description>Not a base model</description><items/></model>").unwrap();
        std::fs::write(other.join("Other.php"), "<?php\nclass Other extends Something\n{\n}\n").unwrap();
        let users = dir.join("OPNsense/Auth");
        std::fs::create_dir_all(&users).unwrap();
        std::fs::write(users.join("User.xml"), "<model><mount>/system/user+</mount><description>User configuration</description><items/></model>").unwrap();
        std::fs::write(users.join("User.php"), "<?php\nclass User extends BaseModel\n{\n}\n").unwrap();
        dir
    }

    const CONFIG: &str = "<opnsense><system><hostname>fw</hostname><user><name>root</name></user></system><dhcpd><lan><enable>1</enable></lan></dhcpd><OPNsense><cron version=\"1.0.4\"><jobs><job uuid=\"a\"><enabled>0</enabled></job></jobs></cron><Ghost version=\"0.1\" description=\"Old plugin\"><x>1</x></Ghost><plain><y>1</y></plain><zeta version=\"1\"><z>1</z></zeta></OPNsense></opnsense>";

    #[test]
    fn sections_follow_config_maintenance() {
        let dir = models();
        let map = model_map(&dir);
        assert!(map.iter().any(|(key, mapped)| key == "OPNsense.cron" && mapped.description == "Cron settings"));
        assert!(map.iter().any(|(key, _)| key == "system.user"));
        assert!(!map.iter().any(|(key, _)| key == "OPNsense.other"), "only direct BaseModel children");
        let document = Document::parse(CONFIG).unwrap();
        let items = installed_sections(&document, &map);
        assert_eq!(
            items,
            vec![
                json!({"description": "Cron settings", "installed": "1", "id": "OPNsense.cron"}),
                json!({"description": "Old plugin", "installed": "0", "id": "OPNsense.Ghost"}),
                json!({"description": "Services: ISC DHCPv4 [legacy]", "installed": "1", "id": "dhcpd"}),
                json!({"description": "User configuration", "installed": "1", "id": "system.user"}),
                json!({"description": "Zeta", "installed": "0", "id": "OPNsense.zeta"}),
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn reset_defaults_models_and_drops_legacy_sections() {
        let models = models();
        let map = model_map(&models);
        let (app, dir) = app_with(CONFIG, PathBuf::from("/nonexistent"));
        assert_eq!(reset(&app, &["OPNsense.cron".into(), "dhcpd".into(), "OPNsense.Ghost".into(), "OPNsense.plain".into()], &map), json!({"status": "ok"}));
        let text = std::fs::read_to_string(dir.join("config.xml")).unwrap();
        assert!(!text.contains("<job uuid") && text.contains("<jobs/>"), "the cron model is back to its defaults: {text}");
        assert!(text.contains("<cron version=\"1.0.4\""));
        assert!(!text.contains("<dhcpd>") && !text.contains("Ghost"));
        assert!(text.contains("<plain>"), "a section without a version tag is not removed");
        assert!(text.contains("/api/core/defaults/reset made changes"));
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(models);
    }

    #[tokio::test]
    async fn factory_reset_is_a_detached_post_and_reset_needs_items() {
        fn ok(_: &str) -> &'static str {
            "OK"
        }
        let (socket, seen, handle) = fake_configd(ok, 1);
        let (app, dir) = app_with(CONFIG, socket);
        assert_eq!(send(&app, "GET", "/api/core/defaults/factory_defaults", "").await, json!({"status": "failed"}));
        assert_eq!(send(&app, "POST", "/api/core/defaults/factory_defaults", "{}").await, json!({"status": "ok"}));
        handle.join().unwrap();
        assert_eq!(*seen.lock().unwrap(), vec!["&system reset_factory_defaults".to_string()]);
        assert_eq!(send(&app, "POST", "/api/core/defaults/reset", r#"{"items":[]}"#).await, json!({"status": "failed"}));
        assert_eq!(send(&app, "GET", "/api/core/defaults/reset", "").await, json!({"status": "failed"}));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn default_ip_reads_the_factory_lan() {
        let dir = std::env::temp_dir().join(format!("opn-default-ip-{}", crate::tests::uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.xml");
        std::fs::write(&file, "<opnsense><interfaces><lan><ipaddr>10.1.1.1</ipaddr></lan></interfaces></opnsense>").unwrap();
        assert_eq!(default_ip(&file), "10.1.1.1");
        assert_eq!(default_ip(&dir.join("missing.xml")), "192.168.1.1");
        let _ = std::fs::remove_dir_all(dir);
    }
}
