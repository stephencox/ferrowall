//! System: Access: Tester: `www/diag_authentication.php` at `/ferrowall/www/`, against the
//! stock page's answers recorded on the throwaway VM with the lab servers (legacy.sh
//! `tester_`): here the LDAP server is the lab directory's recorded exchange replayed, and
//! RADIUS the scripted responder, answering as the lab's did.

use serde_json::{json, Value};

use crate::authenticators::responder;
use crate::lab::ROOT_PASSWORD;
use crate::ldap_wire;
use crate::legacy::{changes, config, form, lab, post, recordings};

const PAGE: &str = "/ferrowall/www/diag_authentication.php";

/// The LDAP exchange each case's sign-in makes.
fn exchange(name: &str) -> Option<&'static str> {
    match name {
        "ldap_ok" => Some("lisa_signs_in"),
        "ldap_wrong" => Some("lisa_wrong_password"),
        "ldap_unknown_user" => Some("nobody_unknown"),
        _ => None,
    }
}

/// The answer as the recorder reads the stock page's message: its HTML's text.
fn as_recorded(answer: &Value) -> Value {
    if answer["result"] != "tested" {
        return Value::Null;
    }
    let groups: String = answer["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|group| format!("{} ", group.as_str().unwrap()))
        .collect();
    let masks: String = answer["masks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|mask| {
            let networks: Vec<&str> = mask[1]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_str().unwrap())
                .collect();
            format!("{}{}", mask[0].as_str().unwrap(), networks.join(","))
        })
        .collect();
    let properties = answer["properties"].as_array().unwrap();
    let mut text = format!(
        "User: {} authenticated successfully.This user is a member of these groups:  {groups}May access the following locations, depending on source address: UriNetworks{masks}",
        answer["user"].as_str().unwrap()
    );
    if !properties.is_empty() {
        text.push_str("Attributes received from server: ");
        for property in properties {
            let value = property[1].as_str().unwrap().replace('\n', "");
            text.push_str(&format!("{} => {value}", property[0].as_str().unwrap()));
        }
    }
    json!(text.trim())
}

#[tokio::test]
async fn the_tester_answers_like_the_page_for_each_server_type() {
    let mut checked = 0;
    let radius = responder();
    for (name, case) in recordings("tester_") {
        if name.starts_with("bad_") {
            continue;
        }
        let lab = lab(&case);
        let path = lab.dir.path().join("config.xml");
        let mut text = std::fs::read_to_string(&path).unwrap();
        text = text.replace("<host>10.0.2.2</host>", "<host>127.0.0.1</host>");
        text = text.replace(
            "<radius_auth_port>11812<",
            &format!("<radius_auth_port>{radius}<"),
        );
        let mismatches = exchange(&name).map(|recorded| {
            let (port, mismatches) = ldap_wire::replay(ldap_wire::load(recorded));
            text = text.replace("<ldap_port>10389<", &format!("<ldap_port>{port}<"));
            mismatches
        });
        std::fs::write(&path, &text).unwrap();
        let before = config(&lab);
        let mut posted = form(&case["posted"]);
        if name == "totp_ok" {
            // The recorded token is long stale: the same seed's token now.
            let secret =
                ferrowall_api::auth::totp::base32_decode("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
            let token = ferrowall_api::auth::totp::Totp::default()
                .token(jiff::Timestamp::now().as_second(), &secret);
            posted["password"] = json!(format!("{token}opnsense"));
        }
        let (status, answer) = post(&lab, PAGE, "root", ROOT_PASSWORD, &posted, true).await;
        assert_eq!(status, 200, "{name}");
        if let Some(mismatches) = mismatches {
            assert_eq!(*mismatches.lock().unwrap(), Vec::<String>::new(), "{name}");
        }
        let errors = answer.get("input_errors").cloned().unwrap_or(json!([]));
        assert_eq!(errors, case["input_errors"], "{name}: {answer}");
        assert_eq!(as_recorded(&answer), case["savemsg"], "{name}: {answer}");
        let changed = changes(&before, &config(&lab));
        assert_eq!(changed, case["changes"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 8);
}

#[tokio::test]
async fn an_unknown_server_and_empty_fields_give_phps_errors() {
    let mut checked = 0;
    for (name, case) in recordings("tester_bad_") {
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
        assert_eq!(answer["result"], "failed", "{name}");
        assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 2);
}

/// The servers to choose from: Local Database first, then each configured one by name.
#[tokio::test]
async fn the_tester_lists_the_servers() {
    let case = recordings("tester_")
        .into_iter()
        .find(|(name, _)| name == "local_ok")
        .unwrap()
        .1;
    let lab = lab(&case);
    let (session, _) = crate::lab::sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = crate::lab::send(
        &lab.router,
        "GET",
        PAGE,
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    let page: Value = serde_json::from_str(&answer.body).unwrap();
    assert_eq!(
        page["servers"],
        json!(["Local Database", "Lab LDAP", "Lab RADIUS", "Lab TOTP"])
    );
}
