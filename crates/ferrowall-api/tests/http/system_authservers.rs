//! System: Access: Servers: `www/system_authservers.php` and its container picker
//! `www/system_usermanager_settings_ldapacpicker.php`, at `/ferrowall/www/`, against the stock
//! page's saves recorded on the throwaway VM (tools/goldens/legacy.sh) and the lab directory's
//! recorded answer to the picker.

use serde_json::{json, Value};

use crate::lab::{send, sign_in, ROOT_PASSWORD};
use crate::legacy::{changes, config, form, lab, post, recordings};

use crate::ldap_wire;

const PAGE: &str = "/ferrowall/www/system_authservers.php";
const PICKER: &str = "/ferrowall/www/system_usermanager_settings_ldapacpicker.php";

fn saved(case: &Value) -> bool {
    case["input_errors"] == json!([])
}

/// `uniqid()` differs on every save: each `refid` as one value.
fn masked(mut value: Value) -> Value {
    fn walk(value: &mut Value) {
        match value {
            Value::Array(items) => {
                if items.len() == 2 && items[0] == "refid" {
                    items[1]["text"] = json!("<uniqid>");
                }
                items.iter_mut().for_each(walk);
            }
            Value::Object(fields) => fields.values_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut value);
    value
}

#[tokio::test]
async fn authserver_saves_write_what_php_writes() {
    let mut checked = 0;
    for (name, case) in recordings("authservers_") {
        if !saved(&case) {
            continue;
        }
        let lab = lab(&case);
        let before = config(&lab);
        let (status, answer) = post(
            &lab,
            PAGE,
            "root",
            ROOT_PASSWORD,
            &form(&case["posted"]),
            true,
        )
        .await;
        assert_eq!(status, 200, "{name}");
        assert_eq!(answer["result"], "saved", "{name}: {answer}");
        assert_eq!(answer["savemsg"], case["savemsg"], "{name}");
        assert_eq!(
            masked(changes(&before, &config(&lab))),
            masked(case["changes"].clone()),
            "{name}"
        );
        checked += 1;
    }
    assert_eq!(checked, 10);
}

#[tokio::test]
async fn authserver_messages_are_phps_in_order() {
    let mut checked = 0;
    for (name, case) in recordings("authservers_") {
        if saved(&case) {
            continue;
        }
        let lab = lab(&case);
        let before = config(&lab);
        let (_, answer) = post(
            &lab,
            PAGE,
            "root",
            ROOT_PASSWORD,
            &form(&case["posted"]),
            true,
        )
        .await;
        assert_eq!(answer["result"], "failed", "{name}");
        assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
        assert_eq!(config(&lab), before, "{name}: nothing written");
        checked += 1;
    }
    assert_eq!(checked, 9);
}

/// 26.7.10: a server name is letters, digits, `_+-.` and spaces only (it was any name but
/// one with a comma).
#[tokio::test]
async fn a_server_name_outside_its_characters_is_refused() {
    let (_, comma) = recordings("authservers_")
        .into_iter()
        .find(|(name, _)| name == "bad_comma")
        .unwrap();
    for (name, refused) in [
        ("Lab/LDAP", true),
        ("Lab<b>", true),
        ("Lab é", true),
        ("Lab_LDAP+2 v.1-a", false),
    ] {
        let mut case = comma.clone();
        for pair in case["posted"].as_array_mut().unwrap() {
            if pair[0] == "name" {
                pair[1] = serde_json::json!(name);
            }
        }
        let lab = lab(&case);
        let (_, answer) = post(
            &lab,
            PAGE,
            "root",
            ROOT_PASSWORD,
            &form(&case["posted"]),
            true,
        )
        .await;
        let errors = answer["input_errors"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            errors.contains(&serde_json::json!("Invalid server name given.")),
            refused,
            "{name}: {answer}"
        );
    }
}

/// A new refid is `uniqid()`'s: 13 hex digits.
#[tokio::test]
async fn a_new_server_gets_a_uniqid_refid() {
    let case = recordings("authservers_")
        .into_iter()
        .find(|(name, _)| name == "totp_new")
        .unwrap()
        .1;
    let lab = lab(&case);
    post(
        &lab,
        PAGE,
        "root",
        ROOT_PASSWORD,
        &form(&case["posted"]),
        true,
    )
    .await;
    let doc = ferrowall_model::Document::parse(&config(&lab)).unwrap();
    let server = doc
        .root
        .child("system")
        .unwrap()
        .child("authserver")
        .unwrap();
    let refid = server.child("refid").unwrap().text();
    assert!(
        refid.len() == 13 && refid.chars().all(|c| c.is_ascii_hexdigit()),
        "{refid}"
    );
}

#[tokio::test]
async fn the_servers_page_lists_each_server_and_its_edit_values() {
    let case = recordings("authservers_")
        .into_iter()
        .find(|(name, _)| name == "radius_edit")
        .unwrap()
        .1;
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
    let names: Vec<&str> = page["servers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|server| server["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Seed LDAP", "Seed RADIUS", "Local Database"]);
    let radius = &page["servers"][1]["pconfig"];
    assert_eq!(radius["radius_host"], "radius.example.test");
    assert_eq!(radius["radius_srvcs"], "auth", "no accounting port");
    assert_eq!(radius["radius_auth_port"], "1812");
    let types: Vec<&str> = page["types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|kind| kind["type"].as_str().unwrap())
        .collect();
    assert_eq!(types, ["ldap", "ldap-totp", "totp", "radius", "voucher"]);
    assert_eq!(page["new"]["type"], "ldap");
    assert_eq!(page["new"]["ldap_protver"], 3);
    assert_eq!(page["new"]["radius_protocol"], "PAP");
}

#[tokio::test]
async fn the_picker_lists_the_lab_directorys_containers() {
    let case = recordings("authservers_")
        .into_iter()
        .find(|(name, _)| name == "ldap_new")
        .unwrap()
        .1;
    let lab = lab(&case);
    let (port, mismatches) = ldap_wire::replay(ldap_wire::load("containers"));
    let [host, port, urltype, basedn, binddn, bindpw] = ldap_wire::picker(port);
    let body = json!({
        "host": host, "port": port, "urltype": urltype, "basedn": basedn, "binddn": binddn,
        "bindpw": bindpw, "proto": "3", "authcn": "ou=people,dc=lab,dc=internal",
    });
    let (status, answer) = post(&lab, PICKER, "root", ROOT_PASSWORD, &body, true).await;
    assert_eq!(*mismatches.lock().unwrap(), Vec::<String>::new());
    assert_eq!(status, 200);
    let mut found = answer.as_array().unwrap().clone();
    found.sort_by_key(|item| item["value"].as_str().unwrap().to_string());
    assert_eq!(
        found,
        [
            json!({"value": "ou=groups,dc=lab,dc=internal", "selected": false}),
            json!({"value": "ou=people,dc=lab,dc=internal", "selected": true}),
        ]
    );
    // Without a host and a base DN the picker answers an empty list, as PHP's does.
    let (_, empty) = post(
        &lab,
        PICKER,
        "root",
        ROOT_PASSWORD,
        &json!({"host": "x"}),
        true,
    )
    .await;
    assert_eq!(empty, json!([]));
}
