//! Diagnostics: ActivityController, SystemController and InterfaceController's routes, and
//! Core's ServiceController (tests in service.rs), against PHP's own controllers run on the
//! throwaway VM with a Backend answering what configd answered there
//! (testdata/diagnostics/configd.json → golden.json).

use serde_json::Value;

use crate::lab::{lab_with, send, sign_in, Lab, ROOT_PASSWORD};

fn testdata(name: &str) -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("testdata/diagnostics")
                .join(name),
        )
        .unwrap(),
    )
    .unwrap()
}

pub fn golden() -> Value {
    testdata("golden.json")
}

/// The lab, with configd answering as it did when the golden was made.
fn lab() -> Lab {
    let lab = lab_with(&[]);
    for (event, answer) in testdata("configd.json").as_object().unwrap() {
        lab.configd.answer(event, answer.as_str().unwrap());
    }
    // PHP's stand-in Backend answered an empty string to what it had no answer for.
    lab.configd
        .answer("interface route del 'inet' '192.0.2.0/24' '10.0.2.2'", "");
    lab
}

/// The URL of a golden case: `<Name>Controller::<name>Action` with its arguments.
fn path(case: &Value) -> String {
    let class = case["class"].as_str().unwrap();
    let (module, controller) = match class {
        r"OPNsense\Core\Api\ServiceController" => ("core", "service"),
        r"OPNsense\Diagnostics\Api\ActivityController" => ("diagnostics", "activity"),
        r"OPNsense\Diagnostics\Api\SystemController" => ("diagnostics", "system"),
        r"OPNsense\Diagnostics\Api\InterfaceController" => ("diagnostics", "interface"),
        other => panic!("no route for {other}"),
    };
    let action = case["action"]
        .as_str()
        .unwrap()
        .strip_suffix("Action")
        .unwrap();
    let mut snake = String::new();
    for c in action.chars() {
        if c.is_ascii_uppercase() {
            snake.push('_');
        }
        snake.push(c.to_ascii_lowercase());
    }
    let mut path = format!("/api/{module}/{controller}/{snake}");
    for arg in case
        .get("args")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        path.push('/');
        path.push_str(arg.as_str().unwrap());
    }
    if let Some(Value::Object(get)) = case.get("get") {
        let query: Vec<String> = get
            .iter()
            .map(|(name, value)| format!("{name}={}", value.as_str().unwrap()))
            .collect();
        path.push('?');
        path.push_str(&query.join("&"));
    }
    path
}

/// The actions whose configd reads are asked together, so in any order.
const TOGETHER: [&str; 1] = ["systemInformationAction"];

/// Each golden case of `action`s: ferrowall's answer and configd events against PHP's.
pub async fn check(actions: &[&str]) -> usize {
    let mut checked = 0;
    for entry in golden()["cases"].as_array().unwrap() {
        let case = &entry["case"];
        if !actions.contains(&case["action"].as_str().unwrap()) {
            continue;
        }
        let lab = lab();
        let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
        let method = case["method"].as_str().unwrap();
        let body = case.get("post").map(Value::to_string).unwrap_or_default();
        let answer = send(
            &lab.router,
            method,
            &path(case),
            &[
                ("cookie", format!("ferrowall_session={session}")),
                ("x-csrftoken", token),
                ("content-type", "application/json".into()),
            ],
            if method == "POST" { &body } else { "" },
        )
        .await;
        let ours: Value = serde_json::from_str(&answer.body)
            .unwrap_or_else(|_| panic!("{}: not JSON: {:?}", path(case), answer.body));
        assert_eq!(ours, entry["answer"], "{} {}", method, path(case));
        let mut sent = lab.configd.sent();
        let mut expected: Vec<String> = serde_json::from_value(entry["sent"].clone()).unwrap();
        if TOGETHER.contains(&case["action"].as_str().unwrap()) {
            sent.sort();
            expected.sort();
        }
        assert_eq!(sent, expected, "{} {}", method, path(case));
        checked += 1;
    }
    checked
}

#[tokio::test]
async fn activity_answers_like_php() {
    assert_eq!(check(&["getActivityAction"]).await, 1);
}

#[tokio::test]
async fn each_system_statistic_answers_like_php() {
    let checked = check(&[
        "memoryAction",
        "systemInformationAction",
        "systemResourcesAction",
        "systemDiskAction",
        "systemMbufAction",
        "systemSwapAction",
        "systemTemperatureAction",
    ])
    .await;
    assert_eq!(checked, 7);
}

/// The product and the OpenSSL version are asked together.
#[tokio::test]
async fn the_system_information_asks_its_reads_together() {
    let entry = golden()["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["case"]["action"] == "systemInformationAction")
        .unwrap()
        .clone();
    let lab = lab();
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = crate::lab::together(
        &lab,
        send(
            &lab.router,
            "GET",
            "/api/diagnostics/system/system_information",
            &[("cookie", format!("ferrowall_session={session}"))],
            "",
        ),
    )
    .await;
    assert_eq!(
        serde_json::from_str::<Value>(&answer.body).unwrap(),
        entry["answer"]
    );
}

#[tokio::test]
async fn the_route_table_answers_like_php() {
    assert_eq!(check(&["getRoutesAction"]).await, 2);
}

/// `diagnostics_routes_`, the stock API's answers over HTTP: the table, a route that isn't
/// there (`not_found`), and a delete without its family (`error`).
#[tokio::test]
async fn the_routes_answer_like_php_over_http() {
    let checked = crate::lab::replay(&lab(), |name| name.starts_with("diagnostics_routes_")).await;
    assert_eq!(checked, 3);
}

#[tokio::test]
async fn del_route_needs_post_and_sends_the_route() {
    assert_eq!(check(&["delRouteAction"]).await, 4);
}

/// systemTime's parts, which PHP formats from the clock: its uptime and dates, against
/// formatUptime() and date() run on the VM (UTC there).
#[test]
fn uptime_and_dates_format_as_php() {
    let golden = golden();
    let catalog = ferrowall_model::gettext::Catalog::english();
    for (seconds, expected) in golden["uptimes"].as_object().unwrap() {
        assert_eq!(
            ferrowall_api::diagnostics::system::format_uptime(seconds.parse().unwrap(), catalog),
            expected.as_str().unwrap()
        );
    }
    let utc = jiff::tz::TimeZone::UTC;
    for (timestamp, expected) in golden["dates"].as_object().unwrap() {
        assert_eq!(
            ferrowall_api::php::date(timestamp.parse().unwrap(), &utc),
            expected.as_str().unwrap()
        );
    }
}

#[tokio::test]
async fn system_time_reports_the_boot_and_the_load() {
    let lab = lab();
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "GET",
        "/api/diagnostics/system/system_time",
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    let time: Value = serde_json::from_str(&answer.body).unwrap();
    let zone = jiff::tz::TimeZone::system();
    // kern.boottime and vm.loadavg as recorded.
    let recorded: Value = serde_json::from_str(
        testdata("configd.json")["system sysctl values kern.boottime,vm.loadavg"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let boot: i64 = recorded["kern.boottime"]
        .as_str()
        .unwrap()
        .split("sec = ")
        .nth(1)
        .and_then(|rest| rest.split(',').next())
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(time["boottime"], ferrowall_api::php::date(boot, &zone));
    let load: Vec<&str> = recorded["vm.loadavg"]
        .as_str()
        .unwrap()
        .trim_matches(['{', '}', ' '])
        .split_whitespace()
        .collect();
    assert_eq!(time["loadavg"], load.join(", "));
    let catalog = ferrowall_model::gettext::Catalog::english();
    let now = jiff::Timestamp::now().as_second();
    let since = |at: i64| ferrowall_api::diagnostics::system::format_uptime(at - boot, catalog);
    // The clock may have ticked between the answer and here.
    assert!(
        [since(now), since(now - 1)].contains(&time["uptime"].as_str().unwrap().to_string()),
        "{}",
        time["uptime"]
    );
    assert_eq!(
        lab.configd.sent(),
        ["system sysctl values kern.boottime,vm.loadavg"]
    );
}
