//! Firewall: Aliases (`Firewall/Api/AliasController.php`), against the stock API's sequence
//! recorded on the throwaway VM (`firewall_alias_`) from the firewall lab (firewall_seed.sh):
//! searches and lists, adds of each kind and the ones PHP refuses, a category set, a rename
//! the rules follow, toggles, deletes of aliases in use and not, and Apply.

use regex::Regex;
use serde_json::{json, Value};

use crate::lab::{lab_with, replay_masked, send, sign_in, with_firewall_lab, Lab, ROOT_PASSWORD};

const HOSTS: &str = "7afba05f-28ca-4a5b-bc47-40734051d420";

/// The firewall lab, configd answering Apply's steps.
fn alias_lab() -> Lab {
    let lab = lab_with(&[]);
    with_firewall_lab(&lab);
    for action in [
        "filter reload skip_alias",
        "template reload OPNsense/Filter",
        "cron restart",
    ] {
        lab.configd.answer(action, "OK");
    }
    lab.configd.answer("filter refresh_aliases", "{}");
    lab
}

/// A table's size and counters move with every packet pf checks against it.
fn counters(text: &str) -> String {
    let pattern = Regex::new(
        r#""(current_items|last_updated|count|updated|eval_nomatch|eval_match|(in|out)_(block|pass)_[pb])": ?("[^"]*"|-?[0-9.]+|null)"#,
    )
    .unwrap();
    pattern
        .replace_all(text, r#""$1":"<counter>""#)
        .into_owned()
}

fn config(lab: &Lab) -> String {
    std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap()
}

fn document(lab: &Lab) -> ferrowall_model::Document {
    ferrowall_model::Config::open(&lab.dir.path().join("config.xml"))
        .unwrap()
        .document
}

#[tokio::test]
async fn the_alias_controller_answers_like_php_in_sequence() {
    let lab = alias_lab();
    let alias =
        |name: &str| name.starts_with("firewall_alias_") && !name.starts_with("firewall_alias_io_");
    assert_eq!(replay_masked(&lab, alias, counters).await, 42);
}

#[tokio::test]
async fn an_alias_in_use_is_not_deleted() {
    let lab = alias_lab();
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let before = config(&lab);
    // lab_hosts (rules, a port forward, nesting aliases), lab_ports (rules, a scrub rule),
    // and lab_hosts after an alias in use by nothing: none of them deleted.
    let macs = "a14de7e8-473a-42c0-b64b-923f4c573821";
    let ports = "d10ac1e5-3e5a-447b-951a-1eb8282139da";
    for uuids in [
        HOSTS.to_string(),
        ports.to_string(),
        format!("{macs},{HOSTS}"),
    ] {
        let answer = send(
            &lab.router,
            "POST",
            &format!("/api/firewall/alias/del_item/{uuids}"),
            &[
                ("cookie", format!("ferrowall_session={session}")),
                ("x-csrftoken", token.clone()),
                ("content-type", "application/json".into()),
            ],
            "{}",
        )
        .await;
        assert_eq!(answer.status, 500, "{uuids}");
        let body: Value = serde_json::from_str(&answer.body).unwrap();
        assert_eq!(body["errorTitle"], "Alias in use", "{uuids}");
    }
    assert_eq!(config(&lab), before);
}

#[tokio::test]
async fn renaming_an_alias_rewrites_every_reference() {
    let lab = alias_lab();
    let until_rename = |name: &str| name == "firewall_alias_set_rename";
    assert_eq!(replay_masked(&lab, until_rename, counters).await, 1);
    let doc = document(&lab);
    let text = |path: &[&str]| {
        let mut element = Some(&doc.root);
        for name in path {
            element = element.and_then(|element| element.child(name));
        }
        element
            .map(ferrowall_model::Element::text)
            .unwrap_or_default()
    };
    assert_eq!(
        text(&["filter", "rule", "source", "address"]),
        "lab_renamed"
    );
    assert_eq!(text(&["nat", "rule", "target"]), "lab_renamed");
    let aliases = doc.find("OPNsense/Firewall/Alias/aliases/alias");
    let content = |name: &str| {
        aliases
            .iter()
            .find(|alias| alias.child("name").map(|n| n.text()).as_deref() == Some(name))
            .and_then(|alias| alias.child("content"))
            .map(|content| content.text())
    };
    assert_eq!(
        content("lab_nested").as_deref(),
        Some("lab_renamed\nlab_nets")
    );
    assert_eq!(
        content("lab_netgroup").as_deref(),
        Some("lab_renamed\nlab_nets")
    );
    assert_eq!(
        content("lab_renamed").as_deref(),
        Some("192.0.2.10\n192.0.2.11-192.0.2.12\nlab.example")
    );
    let rules = doc.find("OPNsense/Firewall/Filter/rules/rule");
    assert!(rules
        .iter()
        .any(|rule| rule.child("source_net").map(|n| n.text()).as_deref() == Some("lab_renamed")));
}

#[tokio::test]
async fn hostile_alias_content_is_refused_as_php_refuses_it() {
    let lab = alias_lab();
    let before = config(&lab);
    let hostile = |name: &str| {
        [
            "firewall_alias_add_hostile",
            "firewall_alias_add_bad_ports",
            "firewall_alias_add_reserved",
            "firewall_alias_add_bad_name",
            "firewall_alias_set_hostile",
        ]
        .contains(&name)
    };
    assert_eq!(replay_masked(&lab, hostile, counters).await, 5);
    assert_eq!(config(&lab), before);
    assert!(lab
        .configd
        .sent()
        .iter()
        .all(|event| !event.contains("$(id)") && !event.contains(";id")));
}

#[tokio::test]
async fn a_failed_alias_refresh_reports_its_messages() {
    let lab = alias_lab();
    lab.configd.answer(
        "filter refresh_aliases",
        r#"{"messages":["fetch failed","table full"]}"#,
    );
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "POST",
        "/api/firewall/alias/reconfigure",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        "{}",
    )
    .await;
    assert_eq!(answer.status, 500);
    let body: Value = serde_json::from_str(&answer.body).unwrap();
    assert_eq!(
        body,
        json!({"errorMessage": "fetch failed\ntable full", "errorTitle": "Alias"})
    );
    let sent = lab.configd.sent();
    assert!(sent.iter().any(|event| event == "filter refresh_aliases"));
    assert!(!sent.iter().any(|event| event == "cron restart"));
}

#[tokio::test]
async fn alias_export_and_geoip_answer_like_php() {
    let lab = alias_lab();
    let io = |name: &str| name.starts_with("firewall_alias_io_");
    assert_eq!(replay_masked(&lab, io, counters).await, 24);
}

/// POSTs `body` to `path` as root, the answer as its status and JSON.
async fn post(lab: &Lab, path: &str, body: &Value) -> (u16, Value) {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "POST",
        path,
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        &body.to_string(),
    )
    .await;
    (
        answer.status,
        serde_json::from_str(&answer.body).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn an_import_saves_all_or_nothing_as_php_does() {
    let lab = alias_lab();
    let before = config(&lab);
    // A valid alias beside an invalid one: neither saved, the message by the file's key.
    let mixed = json!({"data": {"aliases": {"alias": {
        "file-d": {"name": "imp_d", "type": "host", "content": "192.0.2.1"},
        "file-e": {"name": "imp_e", "type": "port", "content": "0"},
    }}}});
    let (_, answer) = post(&lab, "/api/firewall/alias/import", &mixed).await;
    assert_eq!(answer["status"], "failed");
    assert_eq!(answer["new"], 2);
    assert!(answer["validations"]["file-e.content"].is_string());
    assert_eq!(config(&lab), before);
    // An alias nesting another of the same file is valid: the checks see the import.
    let nested = json!({"data": {"aliases": {"alias": {
        "file-a": {"name": "imp_a", "type": "host", "content": "192.0.2.60"},
        "file-b": {"name": "imp_b", "type": "networkgroup", "content": "imp_a\nlab_hosts"},
    }}}});
    let (_, answer) = post(&lab, "/api/firewall/alias/import", &nested).await;
    assert_eq!(answer, json!({"existing": 0, "new": 2, "status": "ok"}));
    let doc = document(&lab);
    let names: Vec<String> = doc
        .find("OPNsense/Firewall/Alias/aliases/alias")
        .iter()
        .filter_map(|alias| alias.child("name").map(|name| name.text()))
        .collect();
    assert!(names.contains(&"imp_a".to_string()) && names.contains(&"imp_b".to_string()));
}

#[tokio::test]
async fn the_alias_update_runs_only_its_two_actions() {
    let lab = alias_lab();
    lab.configd.answer("filter update 'geoip'", "OK");
    lab.configd.answer("filter update 'bogons'", "OK");
    for action in ["geoip", "bogons"] {
        let (status, answer) = post(
            &lab,
            &format!("/api/firewall/alias/update/{action}"),
            &json!({}),
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(
            answer,
            json!({"status": "ok", "message": "Update completed"})
        );
    }
    for path in ["update/x", "update", "update/geoip;id"] {
        let (_, answer) = post(&lab, &format!("/api/firewall/alias/{path}"), &json!({})).await;
        assert_eq!(
            answer,
            json!({"status": "failed", "message": "Error updating action"}),
            "{path}"
        );
    }
    let updates: Vec<String> = lab
        .configd
        .sent()
        .into_iter()
        .filter(|event| event.starts_with("filter update"))
        .collect();
    assert_eq!(updates, ["filter update 'geoip'", "filter update 'bogons'"]);
}
