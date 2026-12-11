//! ferrowall's own endpoints for its UI, under `/ferrowall/`: the signed-in user's facts,
//! their catalog, and the installed forms.

use std::path::PathBuf;

use ferrowall_api::forms::{form, form_grid};
use ferrowall_model::gettext::Catalog;
use serde_json::{json, Value};

use crate::lab::{lab_with, send, sign_in, Answer, Lab, LIMITED_PASSWORD, ROOT_PASSWORD};

async fn get(lab: &Lab, session: &str, path: &str) -> Answer {
    send(
        &lab.router,
        "GET",
        path,
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await
}

fn body(answer: &Answer) -> Value {
    serde_json::from_str(&answer.body).unwrap()
}

/// Rewrites the lab's `system/webgui` to `webgui`.
fn set_webgui(lab: &Lab, webgui: &str) {
    let path = lab.dir.path().join("config.xml");
    let config = std::fs::read_to_string(&path).unwrap();
    let start = config.find("<webgui>").unwrap();
    let end = config.find("</webgui>").unwrap() + "</webgui>".len();
    std::fs::write(
        &path,
        format!("{}{webgui}{}", &config[..start], &config[end..]),
    )
    .unwrap();
}

const PATHS: [&str; 5] = [
    "/ferrowall/shell",
    "/ferrowall/menu",
    "/ferrowall/translations",
    "/ferrowall/forms/OPNsense/Cron/dialogEdit",
    "/ferrowall/forms/OPNsense/Cron/dialogEdit/grid/grid_jobs",
];

#[tokio::test]
async fn the_shell_endpoints_need_a_signed_in_session() {
    let lab = lab_with(&[]);
    for path in PATHS {
        for cookie in [None, Some("ferrowall_session=nosuchsession")] {
            let headers: Vec<(&str, String)> = cookie
                .map(|c| ("cookie", c.to_string()))
                .into_iter()
                .collect();
            let answer = send(&lab.router, "GET", path, &headers, "").await;
            assert_eq!(answer.status, 401, "{path} {cookie:?}");
            assert_eq!(
                body(&answer),
                json!({"status": 401, "message": "Authentication Failed"}),
                "{path}"
            );
            assert!(answer.cookies.is_empty(), "{path}");
        }
    }
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    for path in PATHS {
        let answer = get(&lab, &session, path).await;
        assert_eq!(answer.status, 200, "{path}");
        assert_eq!(
            answer.content_type.as_deref(),
            Some("application/json; charset=UTF-8"),
            "{path}"
        );
    }
}

#[tokio::test]
async fn shell_answers_are_never_cached() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let request = hyper::Request::get("/ferrowall/shell")
        .header("host", "localhost")
        .header("cookie", format!("ferrowall_session={session}"))
        .body(http_body_util::Full::new(bytes::Bytes::new()))
        .unwrap();
    let response = lab
        .router
        .handle(request, "127.0.0.1:50000".parse().unwrap())
        .await;
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
}

#[tokio::test]
async fn an_expired_session_is_refused_and_cleared() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let mut stored = lab.state.sessions.find(&session).unwrap();
    stored.set("last_access", 1000);
    lab.state.sessions.save(&stored).unwrap();
    let answer = get(&lab, &session, "/ferrowall/shell").await;
    assert_eq!(answer.status, 401);
    assert_eq!(lab.state.sessions.find(&session).unwrap().username(), None);
}

#[tokio::test]
async fn a_signed_in_request_renews_the_session() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let mut stored = lab.state.sessions.find(&session).unwrap();
    stored.set("last_access", ferrowall_now() - 60);
    lab.state.sessions.save(&stored).unwrap();
    assert_eq!(get(&lab, &session, "/ferrowall/shell").await.status, 200);
    let renewed = lab.state.sessions.find(&session).unwrap();
    assert!(renewed.number("last_access").unwrap() >= ferrowall_now() - 5);
}

fn ferrowall_now() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap()
}

/// The definitions are the installed package's and the same for everyone; the data behind
/// them stays behind the ACL (`limited` may not open the cron page or its API).
#[tokio::test]
async fn a_limited_user_may_read_forms_of_pages_they_cannot_open() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "limited", LIMITED_PASSWORD).await;
    let answer = get(&lab, &session, "/ferrowall/forms/OPNsense/Cron/dialogEdit").await;
    assert_eq!(answer.status, 200);
    let page = get(&lab, &session, "/ui/cron").await;
    assert_eq!(page.status, 302);
}

#[tokio::test]
async fn the_shell_names_the_user_and_host() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let shell = body(&get(&lab, &session, "/ferrowall/shell").await);
    assert_eq!(shell["user"], "root");
    assert_eq!(shell["hostname"], "labgate.internal");
    assert_eq!(shell["language"], "en_US");
    assert_eq!(
        shell["php_gui"],
        json!({"protocol": "http", "port": "8441"})
    );
    // The core's version (`opnsense-version -v`), for what a page renders from it.
    assert_eq!(shell["product_version"], "26.7.11");
}

#[tokio::test]
async fn the_shell_names_the_php_gui_address() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    for (webgui, expected) in [
        (
            "<webgui><protocol>https</protocol></webgui>",
            json!({"protocol": "https", "port": "443"}),
        ),
        (
            "<webgui><protocol>http</protocol><port/></webgui>",
            json!({"protocol": "http", "port": "80"}),
        ),
        (
            "<webgui><protocol>https</protocol><port>4443</port></webgui>",
            json!({"protocol": "https", "port": "4443"}),
        ),
        ("<webgui/>", json!({"protocol": "https", "port": "443"})),
    ] {
        set_webgui(&lab, webgui);
        let shell = body(&get(&lab, &session, "/ferrowall/shell").await);
        assert_eq!(shell["php_gui"], expected, "{webgui}");
    }
}

#[tokio::test]
async fn translations_follow_the_users_language() {
    let lab = lab_with(&[]);
    let (root, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    assert_eq!(
        body(&get(&lab, &root, "/ferrowall/translations").await),
        json!({})
    );
    let (deutsch, _) = sign_in(&lab.router, "deutsch", LIMITED_PASSWORD).await;
    let german = body(&get(&lab, &deutsch, "/ferrowall/translations").await);
    assert_eq!(german["A value is required."], "Ein Wert ist erforderlich.");
    assert!(german.as_object().unwrap().len() > 1000);
    let shell = body(&get(&lab, &deutsch, "/ferrowall/shell").await);
    assert_eq!(shell["language"], "de_DE");
}

#[tokio::test]
async fn form_names_outside_their_alphabet_are_not_found() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    for path in [
        "/ferrowall/forms/OPNsense/Cron/..",
        "/ferrowall/forms/OPNsense/../Cron/dialogEdit",
        "/ferrowall/forms/OPNsense/Cron/%2e%2e",
        "/ferrowall/forms/OPNsense/Cron/a.b",
        "/ferrowall/forms/OPNsense/Cron/nosuchform",
        "/ferrowall/forms/OPNsense/Cron",
        "/ferrowall/forms/OPNsense/Cron/dialogEdit/grid",
        "/ferrowall/forms/OPNsense/Cron/dialogEdit/other/x",
        "/ferrowall/nosuch",
    ] {
        let answer = get(&lab, &session, path).await;
        assert_eq!(answer.status, 404, "{path}");
        assert_eq!(
            body(&answer),
            json!({"errorMessage": "Endpoint not found"}),
            "{path}"
        );
    }
}

#[tokio::test]
async fn forms_answer_as_forms_rs_builds_them() {
    let lab = lab_with(&[]);
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/app");
    let (session, _) = sign_in(&lab.router, "deutsch", LIMITED_PASSWORD).await;
    let german = lab.state.catalog("de_DE");
    let answer = get(&lab, &session, "/ferrowall/forms/OPNsense/Cron/dialogEdit").await;
    assert_eq!(
        body(&answer),
        form(&app, "OPNsense/Cron", "dialogEdit", &german).unwrap()
    );
    let grid = get(
        &lab,
        &session,
        "/ferrowall/forms/OPNsense/Cron/dialogEdit/grid/grid_jobs",
    )
    .await;
    assert_eq!(
        body(&grid),
        form_grid(
            &app,
            "OPNsense/Cron",
            "dialogEdit",
            Some("grid_jobs"),
            None,
            &german
        )
        .unwrap()
    );
    let english = form(&app, "OPNsense/Cron", "dialogEdit", Catalog::english()).unwrap();
    assert_ne!(body(&answer), english);
}

/// The entry at `path` (by VisibleName) in a menu answer.
fn entry<'a>(menu: &'a Value, path: &[&str]) -> &'a Value {
    let mut level = menu;
    let mut found = &Value::Null;
    for name in path {
        found = level
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["VisibleName"] == *name)
            .unwrap_or_else(|| panic!("no {name} in {path:?}"));
        level = &found["Children"];
    }
    found
}

/// base_menu_system.volt draws each link the user may open, and external links (Help)
/// whatever the ACL says; the layout's script then removes sections left empty.
#[tokio::test]
async fn the_sidebar_is_the_stock_layouts() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "limited", LIMITED_PASSWORD).await;
    let menu = body(&get(&lab, &session, "/ferrowall/menu").await);
    let visible = |path: &[&str]| entry(&menu, path)["isVisible"].as_bool().unwrap();
    assert!(visible(&["Help", "Documentation"]));
    assert!(visible(&["System", "Configuration", "Backups"]));
    assert!(!visible(&["System", "Settings", "Cron"]));
    // A section shows when it holds something to open.
    assert!(visible(&["System"]));
    assert!(visible(&["System", "Configuration"]));
    assert!(visible(&["Help"]));
    assert!(!visible(&["Firewall"]));
    assert!(!visible(&["System", "Settings"]));
    // The tree API, by contrast, leaves out what the ACL doesn't allow, Help included.
    let tree = body(&get(&lab, &session, "/api/core/menu/tree").await);
    assert!(tree
        .as_array()
        .unwrap()
        .iter()
        .all(|section| section["VisibleName"] != "Help"));
}

#[tokio::test]
async fn the_sidebar_is_in_the_users_language() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "deutsch", LIMITED_PASSWORD).await;
    let menu = body(&get(&lab, &session, "/ferrowall/menu").await);
    let visible = |path: &[&str]| entry(&menu, path)["isVisible"].as_bool().unwrap();
    assert!(visible(&["Hilfe", "Dokumentation"]));
    // deutsch may open the cron page, so the section holding it shows.
    assert!(visible(&[
        "System",
        "Einstellungen",
        "Geplante Aufgaben (Cron)"
    ]));
    assert!(visible(&["System", "Einstellungen"]));
}

/// `getFormGrid($form, $grid_id, $root)`: with a root, a column's id is its field's path
/// after that part (Kea's subnets: `option_data.routers`, not `routers`).
#[tokio::test]
async fn a_form_grid_with_a_root_keeps_the_path_after_it() {
    let lab = lab_with(&[]);
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/app");
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let grid = get(
        &lab,
        &session,
        "/ferrowall/forms/OPNsense/Kea/dialogSubnet4/grid/subnet/subnet4",
    )
    .await;
    let expected = form_grid(
        &app,
        "OPNsense/Kea",
        "dialogSubnet4",
        Some("subnet"),
        Some("subnet4"),
        Catalog::english(),
    )
    .unwrap();
    assert_eq!(body(&grid), expected);
    assert_eq!(expected["table_id"], "subnet");
    assert!(expected["fields"]
        .as_array()
        .unwrap()
        .iter()
        .any(|field| field["column-id"] == "option_data.routers"));
}

/// License's facts (`views/OPNsense/Core/license.volt` renders the product's name, website
/// and copyright from `opnsense-version`), as the box's version file gives them.
#[tokio::test]
async fn the_shell_names_the_product_for_the_license() {
    let lab = lab_with(&[]);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = get(&lab, &session, "/ferrowall/shell").await;
    let facts: serde_json::Value = serde_json::from_str(&answer.body).unwrap();
    assert_eq!(
        facts["product"],
        serde_json::json!({
            "name": "OPNsense",
            "website": "https://opnsense.org/",
            "copyright_years": "2014-2026",
            "copyright_owner": "Deciso B.V.",
        })
    );
}
