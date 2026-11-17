//! Routing and api.php's errors, against the stock GUI's answers recorded by
//! tools/goldens/http.sh on OPNsense 26.7.

use std::future::Future;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use bytes::Bytes;
use ferrowall_api::backend::Configd;
use ferrowall_api::mvc::router::{Call, Endpoints, Reply};
use ferrowall_api::{router, AppState, Router};
use http_body_util::{BodyExt, Full};
use hyper::{Request, StatusCode};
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

/// An app with `core/menu/tree` answered by `echo`, a controllers tree holding only
/// `OPNsense/Core/FirmwareController.php`, and a UI directory.
fn app(dir: &Path) -> Router {
    let app_dir = dir.join("app");
    std::fs::create_dir_all(app_dir.join("controllers/OPNsense/Core")).unwrap();
    std::fs::write(
        app_dir.join("controllers/OPNsense/Core/FirmwareController.php"),
        "",
    )
    .unwrap();
    let ui = dir.join("ui");
    std::fs::create_dir_all(ui.join("assets")).unwrap();
    std::fs::write(ui.join("index.html"), "<!doctype html><title>ui</title>").unwrap();
    std::fs::write(ui.join("assets/app.js"), "app()").unwrap();
    std::fs::write(dir.join("secret.txt"), "outside").unwrap();
    let mut api = Endpoints::default();
    api.route("core", "menu", "tree", echo);
    router(
        Arc::new(AppState {
            app_dir,
            config_path: dir.join("config.xml"),
            ui_dir: Some(ui),
            tls: false,
            configd: Configd::installed(),
        }),
        api,
    )
}

struct Answer {
    status: StatusCode,
    content_type: Option<String>,
    body: String,
}

async fn send(app: &Router, method: &str, uri: &str) -> Answer {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from_static(b"{}")))
        .unwrap();
    let remote: SocketAddr = "127.0.0.1:50000".parse().unwrap();
    let response = app.handle(request, remote).await;
    let status = response.status();
    let content_type = response
        .headers()
        .get("content-type")
        .map(|value| value.to_str().unwrap().to_string());
    let body = response.into_body().collect().await.unwrap().to_bytes();
    Answer {
        status,
        content_type,
        body: String::from_utf8(body.to_vec()).unwrap(),
    }
}

#[tokio::test]
async fn unknown_endpoints_answer_like_api_php() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    let mut checked = 0;
    for case in cases() {
        let name = case["name"].as_str().unwrap();
        let php = recording(name);
        if case["session"] == json!(true)
            || php["status"] != json!(404)
            || !name.starts_with("unknown")
        {
            continue;
        }
        let ours = send(
            &app,
            case["method"].as_str().unwrap(),
            case["path"].as_str().unwrap(),
        )
        .await;
        assert_eq!(ours.status.as_u16(), 404, "{name}");
        assert_eq!(
            ours.content_type.as_deref(),
            php["content_type"].as_str(),
            "{name}"
        );
        assert_eq!(ours.body, php["body"].as_str().unwrap(), "{name}");
        checked += 1;
    }
    assert_eq!(checked, 4);
}

#[tokio::test]
async fn route_names_resolve_like_php() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    for name in [
        "empty_segments",
        "namespace_case",
        "controller_case_title",
        "controller_case_upper",
        "action_case",
        "query",
    ] {
        let case = cases()
            .into_iter()
            .find(|case| case["name"] == format!("{name}_signed_out"))
            .unwrap();
        // Signed out, PHP redirects a call it resolved to the login page (302) and answers 404
        // for one it didn't.
        let php_resolves = recording(&format!("{name}_signed_out"))["status"] != json!(404);
        let ours = send(&app, "GET", case["path"].as_str().unwrap()).await;
        assert_eq!(
            ours.status == StatusCode::OK,
            php_resolves,
            "{name}: {}",
            ours.status
        );
    }
}

#[tokio::test]
async fn empty_segments_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let ours = send(&app(dir.path()), "GET", "/api//core///menu/tree/a").await;
    let body: Value = serde_json::from_str(&ours.body).unwrap();
    assert_eq!(body["params"], json!(["a"]));
}

#[tokio::test]
async fn params_reach_the_handler_undecoded() {
    let dir = tempfile::tempdir().unwrap();
    let ours = send(
        &app(dir.path()),
        "GET",
        "/api/core/menu/tree/a%2Fb/c?x=%3Cb%3E",
    )
    .await;
    let body: Value = serde_json::from_str(&ours.body).unwrap();
    assert_eq!(body["params"], json!(["a%2Fb", "c"]));
    assert_eq!(body["query"], json!("x=%3Cb%3E"));
}

#[tokio::test]
async fn an_unknown_ui_route_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    assert_eq!(
        send(&app, "GET", "/ui/nosuchmodule").await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&app, "GET", "/ui/core/Firmware").await.status,
        StatusCode::OK
    );
    assert_eq!(
        send(&app, "GET", "/ui/core/firmware").await.status,
        StatusCode::OK
    );
    assert_eq!(
        send(&app, "GET", "/ui/core/FIRMWARE").await.status,
        StatusCode::NOT_FOUND
    );
    let page = send(&app, "GET", "/ui/CORE/firmware").await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(page.body, "<!doctype html><title>ui</title>");
}

#[tokio::test]
async fn static_files_stay_inside_the_ui_directory() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    let script = send(&app, "GET", "/assets/app.js").await;
    assert_eq!(script.status, StatusCode::OK);
    assert_eq!(script.content_type.as_deref(), Some("text/javascript"));
    for path in [
        "/../secret.txt",
        "/assets/../../secret.txt",
        "/%2e%2e/secret.txt",
        "/assets/%2e%2e%2f%2e%2e%2fsecret.txt",
        "//etc/passwd",
    ] {
        let answer = send(&app, "GET", path).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{path}");
        assert!(!answer.body.contains("outside"), "{path}");
    }
}
