//! System: Settings: General: `www/system_general.php` at `/ferrowall/www/system_general.php`,
//! against the stock page's saves recorded on the throwaway VM (tools/goldens/legacy.sh):
//! its messages, and what each save changed in the config.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::lab::{lab_with, send, sign_in, Lab, LIMITED_PASSWORD, ROOT_PASSWORD};

const PAGE: &str = "/ferrowall/www/system_general.php";

fn testdata(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/legacy")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn recordings() -> Vec<(String, Value)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/legacy");
    let mut found: Vec<(String, Value)> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let name = name
                .strip_prefix("general_")?
                .strip_suffix(".json")?
                .to_string();
            Some((name.clone(), testdata(&format!("general_{name}.json"))))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// The lab with the case's config changes, and configd answering as it did for that config.
fn lab(case: &Value) -> Lab {
    let lab = lab_with(&[]);
    let path = lab.dir.path().join("config.xml");
    let mut config = std::fs::read_to_string(&path).unwrap();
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
    lab
}

/// The posted form as the page's JSON: `name[]` fields as lists.
fn form(posted: &Value) -> Value {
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

async fn post(lab: &Lab, user: &str, password: &str, body: &Value, csrf: bool) -> (u16, Value) {
    let (session, token) = sign_in(&lab.router, user, password).await;
    let mut headers = vec![
        ("cookie", format!("ferrowall_session={session}")),
        ("content-type", "application/json".to_string()),
    ];
    if csrf {
        headers.push(("x-csrftoken", token));
    }
    let answer = send(&lab.router, "POST", PAGE, &headers, &body.to_string()).await;
    (
        answer.status,
        serde_json::from_str(&answer.body).unwrap_or(Value::Null),
    )
}

/// An element as the recorder records it.
fn node(element: &ferrowall_model::Element) -> Value {
    let mut attrs: Vec<(String, String)> = element.attributes.clone();
    attrs.sort();
    json!({
        "attrs": Value::Object(attrs.into_iter().map(|(k, v)| (k, json!(v))).collect()),
        "text": element.text().trim(),
        "children": element.elements().map(|child| json!([child.name, node(child)])).collect::<Vec<_>>(),
    })
}

/// What changed between two configs, per section and child tag, as legacy.sh records it.
fn changes(before: &str, after: &str) -> Value {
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

fn config(lab: &Lab) -> String {
    std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap()
}

fn pluginctl_log(lab: &Lab) -> Vec<String> {
    std::fs::read_to_string(lab.dir.path().join("pluginctl.log"))
        .map(|log| log.lines().map(String::from).collect())
        .unwrap_or_default()
}

#[tokio::test]
async fn general_settings_saves_write_what_php_writes() {
    let mut checked = 0;
    for (name, case) in recordings() {
        if case["status"] != 302 {
            continue;
        }
        let lab = lab(&case);
        let before = config(&lab);
        let (status, answer) =
            post(&lab, "root", ROOT_PASSWORD, &form(&case["posted"]), true).await;
        assert_eq!(status, 200, "{name}");
        assert_eq!(answer["result"], "saved", "{name}: {answer}");
        assert_eq!(answer["savemsg"], case["savemsg"], "{name}");
        assert_eq!(answer["failed_steps"], json!([]), "{name}");
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 9);
}

#[tokio::test]
async fn general_settings_messages_are_phps_in_order() {
    let mut checked = 0;
    for (name, case) in recordings() {
        if case["status"] == 302 {
            continue;
        }
        let lab = lab(&case);
        let (_, answer) = post(&lab, "root", ROOT_PASSWORD, &form(&case["posted"]), true).await;
        assert_eq!(answer["result"], "failed", "{name}");
        assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 12);
}

#[tokio::test]
async fn an_invalid_save_writes_nothing_and_runs_nothing() {
    let case = testdata("general_many_errors.json");
    let lab = lab(&case);
    let before = config(&lab);
    let sent_before = lab.configd.sent().len();
    post(&lab, "root", ROOT_PASSWORD, &form(&case["posted"]), true).await;
    assert_eq!(config(&lab), before);
    assert!(pluginctl_log(&lab).is_empty());
    let sent = lab.configd.sent();
    // Only what the validation reads.
    for event in &sent[sent_before..] {
        assert!(
            event.starts_with("interface ") || event.starts_with("system list"),
            "{event}"
        );
    }
}

#[tokio::test]
async fn the_steps_run_in_phps_order_after_the_save() {
    let case = testdata("general_dns_stale_route.json");
    let lab = lab(&case);
    post(&lab, "root", ROOT_PASSWORD, &form(&case["posted"]), true).await;
    let sent = lab.configd.sent();
    let at = |event: &str| {
        sent.iter()
            .position(|sent| sent == event)
            .unwrap_or_else(|| panic!("{event} not in {sent:?}"))
    };
    // The old server's host route through GW4 (10.0.2.1), then the time zone and host name.
    assert!(
        at("interface route del '198.51.100.53' '10.0.2.1'") < at("ferrowall configure 'timezone'")
    );
    assert!(at("ferrowall configure 'timezone'") < at("ferrowall configure 'hostname'"));
    assert_eq!(pluginctl_log(&lab), ["dns_reload", "dns", "dhcp"]);
    assert!(at("ferrowall configure 'hostname'") < at("filter reload"));
}

#[tokio::test]
async fn a_failed_reload_is_reported_after_the_save() {
    let case = testdata("general_hostname.json");
    let lab = lab(&case);
    std::fs::write(lab.dir.path().join("pluginctl.fail"), "dns_reload").unwrap();
    let (_, answer) = post(&lab, "root", ROOT_PASSWORD, &form(&case["posted"]), true).await;
    assert_eq!(answer["result"], "saved");
    assert_eq!(answer["failed_steps"], json!(["pluginctl -c dns_reload"]));
    assert!(config(&lab).contains("<hostname>fw2</hostname>"));
    // The later steps ran all the same.
    assert_eq!(pluginctl_log(&lab), ["dns_reload", "dns", "dhcp"]);
    assert!(lab.configd.sent().contains(&"filter reload".to_string()));
}

#[tokio::test]
async fn a_user_without_the_pages_privilege_is_refused() {
    let case = testdata("general_hostname.json");
    let lab = lab(&case);
    let before = config(&lab);
    let (status, answer) = post(
        &lab,
        "limited",
        LIMITED_PASSWORD,
        &form(&case["posted"]),
        true,
    )
    .await;
    assert_eq!(status, 403);
    assert_eq!(answer, json!({"status": 403, "message": "Forbidden"}));
    assert_eq!(config(&lab), before);
    assert!(pluginctl_log(&lab).is_empty());
}

#[tokio::test]
async fn a_post_without_the_csrf_token_is_refused() {
    let case = testdata("general_hostname.json");
    let lab = lab(&case);
    let before = config(&lab);
    let (status, answer) = post(&lab, "root", ROOT_PASSWORD, &form(&case["posted"]), false).await;
    assert_eq!(status, 403);
    assert_eq!(answer["message"], "CSRF check failed");
    assert_eq!(config(&lab), before);
}

#[tokio::test]
async fn a_legacy_save_waits_for_the_config_lock() {
    let case = testdata("general_hostname.json");
    let lab = lab(&case);
    let path = lab.dir.path().join("config.xml");
    let mut held = ferrowall_model::Config::open(&path).unwrap();
    held.lock().unwrap();
    let router = lab.router.clone();
    let body = form(&case["posted"]);
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let saving = tokio::spawn(async move {
        send(
            &router,
            "POST",
            PAGE,
            &[
                ("cookie", format!("ferrowall_session={session}")),
                ("content-type", "application/json".to_string()),
                ("x-csrftoken", token),
            ],
            &body.to_string(),
        )
        .await
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!saving.is_finished(), "saved while the config was locked");
    assert!(!config(&lab).contains("<hostname>fw2</hostname>"));
    held.unlock().unwrap();
    let answer = tokio::time::timeout(Duration::from_secs(10), saving)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(answer.status, 200);
    assert!(config(&lab).contains("<hostname>fw2</hostname>"));
}

#[tokio::test]
async fn the_get_lists_what_the_page_draws() {
    let case = testdata("general_dns_gateway.json");
    let lab = lab(&case);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "GET",
        PAGE,
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    let page: Value = serde_json::from_str(&answer.body).unwrap();
    let pconfig = &page["pconfig"];
    assert_eq!(pconfig["hostname"], "labgate");
    assert_eq!(pconfig["domain"], "internal");
    assert_eq!(pconfig["timezone"], "Etc/UTC");
    assert_eq!(pconfig["dnsallowoverride"], true);
    assert_eq!(pconfig["dns1"], Value::Null);
    assert_eq!(pconfig["dns1gw"], "none");
    assert_eq!(page["themes"], json!(["opnsense"]));
    assert!(page["timezones"]
        .as_array()
        .unwrap()
        .contains(&json!("Pacific/Auckland")));
    assert_eq!(page["languages"]["de_DE"], "German");
    assert_eq!(page["interfaces"], json!([{"name": "lan", "descr": "LAN"}]));
    assert_eq!(
        page["gateways"],
        json!([
            {"name": "GW6", "label": "GW6 - lan - fd00::1"},
            {"name": "GW4", "label": "GW4 - lan - 10.0.2.1"}
        ])
    );
}

/// write_config() writes the whole config from PHP's array: repeated elements together at
/// the first one's place (the users added after the others among them), and a key in the
/// order the page first set it (`dnsserver` before the `dns<n>gw` keys). The order is the
/// stock page's, from the same save on the throwaway VM.
#[tokio::test]
async fn a_save_writes_the_config_in_phps_order() {
    let case = testdata("general_unchanged.json");
    let lab = lab(&case);
    post(&lab, "root", ROOT_PASSWORD, &form(&case["posted"]), true).await;
    let doc = ferrowall_model::Document::parse(&config(&lab)).unwrap();
    let order: Vec<&str> = doc
        .root
        .child("system")
        .unwrap()
        .elements()
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(
        order,
        [
            "optimization",
            "hostname",
            "domain",
            "dnsallowoverride",
            "dnsallowoverride_exclude",
            "group",
            "user",
            "user",
            "user",
            "user",
            "timezone",
            "timeservers",
            "webgui",
            "disablenatreflection",
            "usevirtualterminal",
            "disableconsolemenu",
            "powerd_ac_mode",
            "powerd_battery_mode",
            "powerd_normal_mode",
            "bogons",
            "pf_share_forward",
            "lb_use_sticky",
            "ssh",
            "firmware",
            "primaryconsole",
            "secondaryconsole",
            "serialspeed",
            "serialusb",
            "language",
            "dnsserver",
            "dns1gw",
            "dns2gw",
            "dns3gw",
            "dns4gw",
            "dns5gw",
            "dns6gw",
            "dns7gw",
            "dns8gw"
        ]
    );
}
