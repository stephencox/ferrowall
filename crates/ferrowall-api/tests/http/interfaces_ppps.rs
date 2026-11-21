//! Interfaces: Point-to-Point: Devices: `www/interfaces_ppps.php`,
//! `www/interfaces_ppps_edit.php` and the edit page's `www/getserviceproviders.php`, against
//! the stock pages recorded on the throwaway VM (tools/goldens/legacy.sh `ppps_` and
//! `providers_`), from the lab's PPPoE link on vtnet2 (assigned as opt2).

use serde_json::Value;

use crate::lab::{send, sign_in, Lab, ROOT_PASSWORD};
use crate::legacy::{changes, config, form, lab, post, recordings, testdata};

const LIST: &str = "/ferrowall/www/interfaces_ppps.php";
const EDIT: &str = "/ferrowall/www/interfaces_ppps_edit.php";

/// The secrets the cases post or the lab holds, as typed and as config.xml keeps them.
const SECRETS: &[&str] = &[
    "lab-ppp-secret",
    "bGFiLXBwcC1zZWNyZXQ=",
    "second-ppp-secret",
    "c2Vjb25kLXBwcC1zZWNyZXQ=",
];

fn path(case: &Value) -> &'static str {
    if case["page"]
        .as_str()
        .unwrap_or_default()
        .starts_with("interfaces_ppps.php")
    {
        LIST
    } else {
        EDIT
    }
}

async fn replay(case: &Value) -> (Lab, String, Value) {
    let lab = lab(case);
    lab.configd.handle(|event| {
        event
            .starts_with("ferrowall interfaces ppps ")
            .then(|| "OK".to_string())
    });
    let before = config(&lab);
    let (status, answer) = post(
        &lab,
        path(case),
        "root",
        ROOT_PASSWORD,
        &form(&case["posted"]),
        true,
    )
    .await;
    assert_eq!(status, 200);
    (lab, before, answer)
}

#[tokio::test]
async fn ppp_saves_write_what_php_writes() {
    let mut checked = 0;
    for (name, case) in recordings("ppps_") {
        if case["status"] != 302 {
            continue;
        }
        let (lab, before, answer) = replay(&case).await;
        assert_eq!(answer["result"], "saved", "{name}: {answer}");
        assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 7);
}

#[tokio::test]
async fn ppp_messages_are_phps_in_order() {
    let mut checked = 0;
    for (name, case) in recordings("ppps_") {
        if case["status"] == 302 || case["input_errors"].as_array().is_none_or(Vec::is_empty) {
            continue;
        }
        let (lab, before, answer) = replay(&case).await;
        assert_eq!(answer["result"], "failed", "{name}: {answer}");
        assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
        assert_eq!(config(&lab), before, "{name}");
        checked += 1;
    }
    assert_eq!(checked, 5);
}

#[tokio::test]
async fn saving_an_assigned_link_reconfigures_its_interface() {
    let ppps = |lab: &Lab| -> Vec<String> {
        lab.configd
            .sent()
            .into_iter()
            .filter(|event| event.starts_with("ferrowall interfaces ppps "))
            .collect()
    };
    // `get_configured_interface_with_descr()`: only an enabled interface is reconfigured.
    let (lab, _, _) = replay(&testdata("ppps_mtu_enabled.json")).await;
    assert_eq!(ppps(&lab), ["ferrowall interfaces ppps 'opt2'"]);
    let (lab, _, _) = replay(&testdata("ppps_mtu.json")).await;
    assert!(ppps(&lab).is_empty());
    let (lab, _, _) = replay(&testdata("ppps_add_pppoe.json")).await;
    assert!(ppps(&lab).is_empty());
}

#[tokio::test]
async fn a_ppp_password_never_reaches_configd() {
    for (name, case) in recordings("ppps_") {
        let (lab, _, answer) = replay(&case).await;
        let answer = answer.to_string();
        for event in lab.configd.sent() {
            for secret in SECRETS {
                assert!(!event.contains(secret), "{name}: {event}");
            }
        }
        for secret in SECRETS {
            assert!(!answer.contains(secret), "{name}: {answer}");
        }
    }
}

#[tokio::test]
async fn the_edit_page_gives_only_the_edited_links_password() {
    let lab = lab(&testdata("ppps_add_pppoe.json"));
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let cookie = ("cookie", format!("ferrowall_session={session}"));
    for (query, shown) in [
        ("?id=0", true),
        ("", false),
        ("?id=1", false),
        ("?id=x", false),
    ] {
        let answer = send(
            &lab.router,
            "GET",
            &format!("{EDIT}{query}"),
            std::slice::from_ref(&cookie),
            "",
        )
        .await;
        assert_eq!(answer.status, 200, "{query}");
        let page: Value = serde_json::from_str(&answer.body).unwrap();
        // The stock page renders the one link it edits, or a new one.
        assert_eq!(
            page["pconfig"]["password"] == "lab-ppp-secret",
            shown,
            "{query}"
        );
        assert_eq!(answer.body.contains("lab-ppp-secret"), shown, "{query}");
        assert_eq!(
            page["id"],
            if shown { Value::from(0) } else { Value::Null },
            "{query}"
        );
    }
}

#[tokio::test]
async fn an_unknown_ppp_id_edits_a_new_link() {
    let case = testdata("ppps_unknown_id.json");
    let (lab, before, answer) = replay(&case).await;
    assert_eq!(answer["result"], "saved");
    let ppp = &case["changes"]["ppps"]["ppp"];
    assert_eq!(
        ppp.as_array().map(Vec::len),
        Some(2),
        "a second link, the first kept"
    );
    assert_eq!(changes(&before, &config(&lab)), case["changes"]);
    let case = testdata("ppps_delete_unknown.json");
    let (lab, before, _) = replay(&case).await;
    assert_eq!(config(&lab), before);
}

#[tokio::test]
async fn service_providers_answer_as_php_does() {
    let mut checked = 0;
    for (name, case) in recordings("providers_") {
        let lab = lab(&case);
        let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
        let cookie = ("cookie", format!("ferrowall_session={session}"));
        let answer = match case["body"].as_object() {
            None => {
                send(
                    &lab.router,
                    "GET",
                    "/getserviceproviders.php",
                    &[cookie],
                    "",
                )
                .await
            }
            Some(body) => {
                let form: String = body
                    .iter()
                    .map(|(key, value)| format!("{key}={}", urlencode(value.as_str().unwrap())))
                    .collect::<Vec<_>>()
                    .join("&");
                let headers = [
                    cookie,
                    ("x-csrftoken", token),
                    (
                        "content-type",
                        "application/x-www-form-urlencoded".to_string(),
                    ),
                ];
                send(
                    &lab.router,
                    "POST",
                    "/getserviceproviders.php",
                    &headers,
                    &form,
                )
                .await
            }
        };
        assert_eq!(answer.status, 200, "{name}");
        assert_eq!(answer.body, case["answer"], "{name}");
        assert_eq!(
            answer.content_type.as_deref(),
            case["content_type"].as_str(),
            "{name}"
        );
        checked += 1;
    }
    assert_eq!(checked, 7);
}

fn urlencode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' => {
                (byte as char).to_string()
            }
            b' ' => "+".to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}
