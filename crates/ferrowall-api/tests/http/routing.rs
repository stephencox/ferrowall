//! Routing and api.php's errors, against the stock GUI's answers recorded by
//! tools/goldens/http.sh on OPNsense 26.7.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;

use crate::lab::{basic, lab_with, send, sign_in, ROOT_PASSWORD};
use ferrowall_api::mvc::router::{Call, Reply};
use hyper::StatusCode;
use serde_json::{json, Value};

fn recording(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/http")
        .join(format!("{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn cases() -> Vec<Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/http/cases.json");
    serde_json::from_str::<Value>(&std::fs::read_to_string(path).unwrap())
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

fn echo(call: Call) -> Pin<Box<dyn Future<Output = Reply> + Send>> {
    Box::pin(async move {
        Reply::Json(
            StatusCode::OK,
            json!({"action": call.route.action, "params": call.route.params, "query": call.query}),
        )
    })
}

fn lab() -> crate::lab::Lab {
    let lab = lab_with(&[("core", "menu", "echo", echo)]);
    let ui = lab.dir.path().join("ui");
    std::fs::create_dir_all(ui.join("assets")).unwrap();
    std::fs::write(ui.join("assets/app.js"), "app()").unwrap();
    std::fs::write(lab.dir.path().join("secret.txt"), "outside").unwrap();
    lab
}

async fn get(
    lab: &crate::lab::Lab,
    method: &str,
    uri: &str,
    headers: &[(&str, String)],
) -> crate::lab::Answer {
    send(&lab.router, method, uri, headers, "").await
}

#[tokio::test]
async fn unknown_endpoints_answer_like_api_php() {
    let lab = lab();
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let signed_in = vec![
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
    ];
    let mut checked = 0;
    for case in cases() {
        let name = case["name"].as_str().unwrap();
        if !name.starts_with("unknown") {
            continue;
        }
        let php = recording(name);
        let headers = if case["session"] == json!(true) {
            signed_in.clone()
        } else {
            Vec::new()
        };
        let ours = get(
            &lab,
            case["method"].as_str().unwrap(),
            case["path"].as_str().unwrap(),
            &headers,
        )
        .await;
        assert_eq!(json!(ours.status), php["status"], "{name}");
        assert_eq!(
            ours.content_type.as_deref(),
            php["content_type"].as_str(),
            "{name}"
        );
        assert_eq!(ours.body, php["body"].as_str().unwrap(), "{name}");
        checked += 1;
    }
    assert_eq!(checked, 8);
}

#[tokio::test]
async fn route_names_resolve_like_php() {
    let lab = lab();
    for name in [
        "empty_segments",
        "namespace_case",
        "controller_case_title",
        "controller_case_upper",
        "action_case",
        "query",
    ] {
        let name = format!("{name}_signed_out");
        let case = cases()
            .into_iter()
            .find(|case| case["name"] == name.as_str())
            .unwrap();
        // Signed out, a call that resolves is sent to the login page, and one that doesn't is
        // 404, before any check of who is calling.
        let php = recording(&name);
        let ours = get(&lab, "GET", case["path"].as_str().unwrap(), &[]).await;
        assert_eq!(json!(ours.status), php["status"], "{name}");
        assert_eq!(ours.location.as_deref(), php["location"].as_str(), "{name}");
    }
}

#[tokio::test]
async fn empty_segments_are_dropped() {
    let lab = lab();
    let key = vec![("authorization", basic(&lab.root_key))];
    let ours = get(&lab, "GET", "/api//core///menu/echo/a", &key).await;
    let body: Value = serde_json::from_str(&ours.body).unwrap();
    assert_eq!(body["params"], json!(["a"]));
}

#[tokio::test]
async fn params_reach_the_handler_undecoded() {
    let lab = lab();
    let key = vec![("authorization", basic(&lab.root_key))];
    let ours = get(&lab, "GET", "/api/core/menu/echo/a%2Fb/c?x=%3Cb%3E", &key).await;
    let body: Value = serde_json::from_str(&ours.body).unwrap();
    assert_eq!(body["params"], json!(["a%2Fb", "c"]));
    assert_eq!(body["query"], json!("x=%3Cb%3E"));
}

#[tokio::test]
async fn an_unknown_ui_route_is_not_found() {
    let lab = lab();
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let cookie = vec![("cookie", format!("ferrowall_session={session}"))];
    for (uri, status) in [
        ("/ui/nosuchmodule", 404),
        ("/ui/core/Firmware", 200),
        ("/ui/core/firmware", 200),
        ("/ui/core/FIRMWARE", 404),
        ("/ui/CORE/firmware", 200),
    ] {
        assert_eq!(get(&lab, "GET", uri, &cookie).await.status, status, "{uri}");
    }
}

/// The MVC `index.php`: exactly `/ui/user_portal`, which no controller routes, is sent to the
/// legacy password page before any controller's sign-in check, signed in or not. It is where
/// a user who must change their password lands. Anything else unroutable is not found.
#[tokio::test]
async fn the_user_portal_is_the_password_page() {
    let lab = lab();
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let cookie = vec![("cookie", format!("ferrowall_session={session}"))];
    for headers in [cookie.clone(), Vec::new()] {
        let answer = get(&lab, "GET", "/ui/user_portal", &headers).await;
        assert_eq!(
            (answer.status, answer.location.as_deref()),
            (302, Some("/system_usermanager_passwordmg.php"))
        );
    }
    let other = get(&lab, "GET", "/ui/user_portal?x=1", &cookie).await;
    assert_eq!(other.status, 404);
}

#[tokio::test]
async fn static_files_stay_inside_the_ui_directory() {
    let lab = lab();
    let script = get(&lab, "GET", "/assets/app.js", &[]).await;
    assert_eq!(script.status, 200);
    assert_eq!(script.content_type.as_deref(), Some("text/javascript"));
    for path in [
        "/../secret.txt",
        "/assets/../../secret.txt",
        "/%2e%2e/secret.txt",
        "/assets/%2e%2e%2f%2e%2e%2fsecret.txt",
        "//etc/passwd",
    ] {
        let answer = get(&lab, "GET", path, &[]).await;
        assert_eq!(answer.status, 404, "{path}");
        assert!(!answer.body.contains("outside"), "{path}");
    }
}

#[tokio::test]
async fn a_deeply_nested_body_does_not_crash_the_server() {
    let lab = lab();
    let body = format!("a{}=1", "[b]".repeat(100_000));
    let headers = vec![(
        "content-type",
        "application/x-www-form-urlencoded".to_string(),
    )];
    let answer = send(&lab.router, "POST", "/", &headers, &body).await;
    // Refused by the CSRF check, as any login without the form's token is.
    assert_eq!(answer.status, 403);
    let again = get(&lab, "GET", "/", &[]).await;
    assert_eq!(again.status, 200);
}

#[tokio::test]
async fn a_body_over_four_mebibytes_is_refused_before_signing_in() {
    let lab = lab();
    let body = "x".repeat(4 * 1024 * 1024 + 1);
    let answer = send(&lab.router, "POST", "/api/core/menu/tree", &[], &body).await;
    assert_eq!(answer.status, 413);
}
