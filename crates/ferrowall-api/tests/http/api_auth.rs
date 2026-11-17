//! API authentication and answers, replaying the stock GUI's recorded answers
//! (tools/goldens/http.sh): API keys, sessions with and without CSRF tokens, the ACL, request
//! bodies, and the menu API itself.

use std::future::Future;
use std::pin::Pin;

use crate::lab::{
    basic, case, lab_with, recording, send, sign_in, Lab, LIMITED_PASSWORD, ROOT_PASSWORD,
};
use ferrowall_api::mvc::router::{Call, Reply};
use hyper::StatusCode;
use serde_json::{json, Value};

fn status_action(_call: Call) -> Pin<Box<dyn Future<Output = Reply> + Send>> {
    Box::pin(async { Reply::Json(StatusCode::OK, json!({ "status": "ok" })) })
}

fn lab() -> Lab {
    lab_with(&[("core", "firmware", "status", status_action)])
}

/// Sends a recorded case the way http.sh sent it, and compares status, content type,
/// location and body with the stock GUI's.
async fn assert_answers_like_php(lab: &Lab, name: &str) {
    let case = case(name);
    let php = recording(name);
    let client = case["client"]
        .as_str()
        .unwrap_or(if case["session"] == json!(true) {
            "root"
        } else {
            "anonymous"
        });
    let mut headers: Vec<(&str, String)> = Vec::new();
    match client {
        "root" | "limited" => {
            let password = if client == "root" {
                ROOT_PASSWORD
            } else {
                LIMITED_PASSWORD
            };
            let (session, token) = sign_in(&lab.router, client, password).await;
            headers.push(("cookie", format!("ferrowall_session={session}")));
            if case["csrf"] != json!(false) {
                headers.push(("x-csrftoken", token));
            }
        }
        "apikey" => headers.push(("authorization", basic(&lab.root_key))),
        "apikey_bad" => headers.push(("authorization", basic(&format!("{}x", lab.root_key)))),
        "apikey_limited" => headers.push(("authorization", basic(&lab.limited_key))),
        _ => {}
    }
    let method = case["method"].as_str().unwrap();
    let body = case["body"].as_str().unwrap_or("{}");
    let sends_body = case.get("body").is_some() || matches!(method, "POST" | "PUT" | "PATCH");
    if sends_body {
        headers.push(("content-type", "application/json".into()));
    }
    let ours = send(
        &lab.router,
        method,
        case["path"].as_str().unwrap(),
        &headers,
        if sends_body { body } else { "" },
    )
    .await;
    assert_eq!(Value::from(ours.status), php["status"], "{name}: status");
    assert_eq!(
        ours.content_type.as_deref(),
        php["content_type"].as_str(),
        "{name}: content type"
    );
    assert_eq!(
        ours.location.as_deref(),
        php["location"].as_str(),
        "{name}: location"
    );
    assert_eq!(ours.body, php["body"].as_str().unwrap(), "{name}: body");
}

macro_rules! answers_like_php {
    ($($test:ident => $case:literal,)*) => {
        $(
            #[tokio::test]
            async fn $test() {
                assert_answers_like_php(&lab(), $case).await;
            }
        )*
    };
}

answers_like_php! {
    api_key_ok_answers_like_php => "api_key_ok",
    api_key_bad_answers_like_php => "api_key_bad",
    api_key_denied_answers_like_php => "api_key_denied",
    api_key_empty_json_answers_like_php => "api_key_empty_json",
    api_key_menu_search_answers_like_php => "api_key_menu_search",
    api_session_menu_search_answers_like_php => "api_session_menu_search",
    api_session_no_csrf_answers_like_php => "api_session_no_csrf",
    api_session_patch_no_csrf_answers_like_php => "api_session_patch_no_csrf",
    api_session_denied_answers_like_php => "api_session_denied",
    api_session_empty_json_answers_like_php => "api_session_empty_json",
    api_signed_out_answers_like_php => "query_signed_out",
    api_signed_in_menu_answers_like_php => "query_signed_in",
}
