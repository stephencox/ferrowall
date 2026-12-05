//! The legacy pages' saves against the stock pages' recorded on the throwaway VM
//! (tools/goldens/legacy.sh): the lab set up as each case's config was, the recorded form
//! posted to ferrowall, and the config's changes found as the recorder finds them.

use std::path::PathBuf;

use serde_json::{json, Map, Value};

use crate::lab::{lab_with, send, sign_in, Lab};

pub fn testdata(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/legacy")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

pub fn recordings(prefix: &str) -> Vec<(String, Value)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/legacy");
    let mut found: Vec<(String, Value)> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let name = name
                .strip_prefix(prefix)?
                .strip_suffix(".json")?
                .to_string();
            Some((name.clone(), testdata(&format!("{prefix}{name}.json"))))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// The lab with the case's config changes, and configd answering as it did for that config.
/// The config with interfaces_lab.xml's top-level sections in place of its own (or added),
/// as legacy.sh's `with_lab()` puts them for a case with `"lab": "interfaces"`.
pub fn with_interfaces_lab(mut config: String) -> String {
    let lab = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/legacy/interfaces_lab.xml"),
    )
    .unwrap();
    for tag in ["interfaces", "ppps", "wireless"] {
        let pattern =
            regex::Regex::new(&format!(r"(?s)\n  <{tag}\b[^>]*?(?:/>|>.*?\n  </{tag}>)")).unwrap();
        let section = pattern.find(&lab).unwrap().as_str().to_string();
        config = if pattern.is_match(&config) {
            pattern
                .replace(&config, regex::NoExpand(&section))
                .into_owned()
        } else {
            config.replacen("\n</opnsense>", &format!("{section}\n</opnsense>"), 1)
        };
    }
    config
}

/// The config with the OpenDNS lab account in `<opendns>`, as legacy.sh's `with_lab()` puts
/// it for a case with `"lab": "opendns"` (its password masked as the recordings mask it).
pub fn with_opendns_lab(config: String) -> String {
    let section = "\n  <opendns>\n    <username>lab-opendns</username>\n    <password>masked-password</password>\n    <host>lab-net</host>\n  </opendns>";
    let pattern = regex::Regex::new(r"(?s)\n  <opendns\b[^>]*?(?:/>|>.*?\n  </opendns>)").unwrap();
    if pattern.is_match(&config) {
        pattern
            .replace(&config, regex::NoExpand(section))
            .into_owned()
    } else {
        config.replacen("\n</opnsense>", &format!("{section}\n</opnsense>"), 1)
    }
}

pub fn lab(case: &Value) -> Lab {
    let lab = lab_with(&[]);
    if case["lab"] == "rules" {
        crate::lab::with_rules_lab(&lab);
    }
    if case["lab"] == "ntp" {
        crate::lab::with_ntp_lab(&lab);
    }
    let path = lab.dir.path().join("config.xml");
    let mut config = std::fs::read_to_string(&path).unwrap();
    if case["lab"] == "interfaces" {
        config = with_interfaces_lab(config);
    }
    if case["lab"] == "opendns" {
        config = with_opendns_lab(config);
    }
    let replaced = case["replace"].as_array().map_or(&[][..], Vec::as_slice);
    for pair in replaced {
        let (old, new) = (pair[0].as_str().unwrap(), pair[1].as_str().unwrap());
        assert!(config.contains(old), "{old}");
        config = config.replacen(old, new, 1);
    }
    std::fs::write(&path, &config).unwrap();
    let variant = if config.contains("<gateway_item") {
        "gateways"
    } else {
        "base"
    };
    for (event, answer) in testdata("configd.json")[variant].as_object().unwrap() {
        lab.configd.answer(event, answer.as_str().unwrap());
    }
    for (event, answer) in case["configd"].as_object().into_iter().flatten() {
        lab.configd.answer(event, answer.as_str().unwrap());
    }
    lab
}

/// The posted form as the page's JSON: `name[]` fields as lists.
pub fn form(posted: &Value) -> Value {
    let mut out = Map::new();
    for pair in posted.as_array().unwrap() {
        let (name, value) = (pair[0].as_str().unwrap(), pair[1].clone());
        match name.strip_suffix("[]") {
            Some(list) => out
                .entry(list.to_string())
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .unwrap()
                .push(value),
            None => {
                out.insert(name.to_string(), value);
            }
        }
    }
    Value::Object(out)
}

pub async fn post(
    lab: &Lab,
    page: &str,
    user: &str,
    password: &str,
    body: &Value,
    csrf: bool,
) -> (u16, Value) {
    let (session, token) = sign_in(&lab.router, user, password).await;
    let mut headers = vec![
        ("cookie", format!("ferrowall_session={session}")),
        ("content-type", "application/json".to_string()),
        // As the recordings' requests came in, through their tunnel.
        ("host", "127.0.0.1:10641".to_string()),
    ];
    if csrf {
        headers.push(("x-csrftoken", token));
    }
    let answer = send(&lab.router, "POST", page, &headers, &body.to_string()).await;
    (
        answer.status,
        serde_json::from_str(&answer.body).unwrap_or(Value::Null),
    )
}

/// An element as the recorder records it.
pub fn node(element: &ferrowall_model::Element) -> Value {
    node_in(element, "")
}

/// An element as legacy.sh compares it: a revision stamp's `<time>` (in `<created>` or
/// `<updated>`) is `{time}`, as it changes on every save.
fn node_in(element: &ferrowall_model::Element, parent: &str) -> Value {
    let mut attrs: Vec<(String, String)> = element.attributes.clone();
    attrs.sort();
    let text = if element.name == "time" && matches!(parent, "created" | "updated") {
        "{time}".to_string()
    } else {
        element.text().trim().to_string()
    };
    json!({
        "attrs": Value::Object(attrs.into_iter().map(|(k, v)| (k, json!(v))).collect()),
        "text": text,
        "children": element
            .elements()
            .map(|child| json!([child.name, node_in(child, &element.name)]))
            .collect::<Vec<_>>(),
    })
}

/// What changed between two configs, per section and child tag, as legacy.sh records it.
pub fn changes(before: &str, after: &str) -> Value {
    let (a, b) = (
        ferrowall_model::Document::parse(before).unwrap(),
        ferrowall_model::Document::parse(after).unwrap(),
    );
    let mut names: Vec<String> = a
        .root
        .elements()
        .chain(b.root.elements())
        .map(|e| e.name.clone())
        .collect();
    names.sort();
    names.dedup();
    let mut result = Map::new();
    for name in names.iter().filter(|name| *name != "revision") {
        let (old, new) = (a.root.child(name), b.root.child(name));
        let empty =
            |e: Option<&ferrowall_model::Element>| e.is_none_or(|e| e.elements().next().is_none());
        if old.is_none() || new.is_none() || (empty(old) && empty(new)) {
            if old.map(node) != new.map(node) {
                result.insert(
                    name.clone(),
                    json!({"": new.map(node).into_iter().collect::<Vec<_>>()}),
                );
            }
            continue;
        }
        let (old, new) = (old.unwrap(), new.unwrap());
        let mut tags: Vec<String> = old
            .elements()
            .chain(new.elements())
            .map(|e| e.name.clone())
            .collect();
        tags.sort();
        tags.dedup();
        let mut changed = Map::new();
        for tag in tags {
            let was: Vec<Value> = old.children_named(&tag).map(node).collect();
            let now: Vec<Value> = new.children_named(&tag).map(node).collect();
            if was != now {
                changed.insert(tag, Value::Array(now));
            }
        }
        if !changed.is_empty() {
            result.insert(name.clone(), Value::Object(changed));
        }
    }
    Value::Object(result)
}

pub fn config(lab: &Lab) -> String {
    std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap()
}

pub fn pluginctl_log(lab: &Lab) -> Vec<String> {
    std::fs::read_to_string(lab.dir.path().join("pluginctl.log"))
        .map(|log| log.lines().map(String::from).collect())
        .unwrap_or_default()
}
