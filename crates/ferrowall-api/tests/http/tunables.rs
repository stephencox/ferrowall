//! System: Settings: Tunables: `Core/Api/TunablesController.php` over `OPNsense\Core\Tunables`,
//! whose TunableField lists OPNsense's default tunables beside the stored ones.

use serde_json::{json, Value};

use crate::lab::{lab_with, replay_masked, send, sign_in, Lab, ROOT_PASSWORD};

fn lab() -> Lab {
    let lab = lab_with(&[]);
    // The factory config.xml (AppConfig's configDefault) has no tunables.
    std::fs::write(
        lab.dir.path().join("factory.xml"),
        "<?xml version=\"1.0\"?>\n<opnsense><system/></opnsense>\n",
    )
    .unwrap();
    lab
}

async fn call(lab: &Lab, method: &str, path: &str, body: &str) -> Value {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        method,
        path,
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        body,
    )
    .await;
    serde_json::from_str(&answer.body).unwrap()
}

fn stored(lab: &Lab) -> String {
    let config = std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap();
    let start = config.find("<sysctl").unwrap();
    let end = config[start..].find("</sysctl>").map_or_else(
        || start + config[start..].find("/>").unwrap() + 2,
        |at| start + at + 9,
    );
    config[start..end].to_string()
}

/// kern.randompid masked: it is drawn again at every boot of the box.
fn random_pid(text: &str) -> String {
    regex::Regex::new(r#""tunable":"kern\.randompid","value":"[0-9]+""#)
        .unwrap()
        .replace_all(text, r#""tunable":"kern.randompid","value":"N""#)
        .into_owned()
}

#[tokio::test]
async fn the_tunables_controller_answers_like_php_in_sequence() {
    let lab = lab();
    let checked = replay_masked(&lab, |name| name.starts_with("tunables_"), random_pid).await;
    assert_eq!(checked, 18);
}

/// What the system reports and OPNsense's defaults are asked together.
#[tokio::test]
async fn the_system_values_and_the_defaults_are_asked_together() {
    crate::lab::replay_together(&lab(), "tunables_search", random_pid).await;
}

#[tokio::test]
async fn a_default_tunable_is_listed_without_being_stored() {
    let lab = lab();
    let found = call(
        &lab,
        "POST",
        "/api/core/tunables/search_item",
        r#"{"current":1,"rowCount":-1,"sort":{},"searchPhrase":"kern.coredump"}"#,
    )
    .await;
    assert_eq!(
        found["rows"],
        json!([{"uuid": "84e7d743f1d5911964ac319a3a6dbd1d", "tunable": "kern.coredump",
            "value": "0", "descr": "Enable/Disable coredumps", "default_value": "0", "type": "w"}])
    );
    // Saving something else leaves the default out of config.xml.
    call(
        &lab,
        "POST",
        "/api/core/tunables/add_item",
        r#"{"sysctl":{"tunable":"net.inet.ip.portrange.first","value":"2048","descr":""}}"#,
    )
    .await;
    let section = stored(&lab);
    assert!(section.contains("net.inet.ip.portrange.first"), "{section}");
    assert!(!section.contains("kern.coredump"), "{section}");
    assert!(
        !section.contains("84e7d743f1d5911964ac319a3a6dbd1d"),
        "{section}"
    );
    // The volatile fields stay out too.
    assert!(!section.contains("default_value"), "{section}");
}

#[tokio::test]
async fn a_default_saved_gets_a_uuid_and_leaves_the_defaults() {
    let lab = lab();
    let saved = call(
        &lab,
        "POST",
        "/api/core/tunables/set_item/84e7d743f1d5911964ac319a3a6dbd1d",
        r#"{"sysctl":{"tunable":"kern.coredump","value":"1","descr":""}}"#,
    )
    .await;
    assert_eq!(saved, json!({"result": "saved"}));
    let section = stored(&lab);
    assert!(
        section.contains("<tunable>kern.coredump</tunable>"),
        "{section}"
    );
    assert!(
        !section.contains("84e7d743f1d5911964ac319a3a6dbd1d"),
        "{section}"
    );
    let found = call(
        &lab,
        "POST",
        "/api/core/tunables/search_item",
        r#"{"current":1,"rowCount":-1,"sort":{},"searchPhrase":"kern.coredump"}"#,
    )
    .await;
    let rows = found["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_ne!(rows[0]["uuid"], "84e7d743f1d5911964ac319a3a6dbd1d");
    assert_eq!(rows[0]["value"], "1");
    assert_eq!(rows[0]["default_value"], "0");
}

#[tokio::test]
async fn reconfigure_restarts_login_and_sysctl() {
    let lab = lab();
    lab.configd.answer("service restart 'login'", "OK\n");
    lab.configd.answer("service restart 'sysctl'", "OK\n");
    assert_eq!(
        call(&lab, "POST", "/api/core/tunables/reconfigure", "{}").await,
        json!({"status": "ok"})
    );
    let sent = lab.configd.sent();
    let at = |action: &str| sent.iter().position(|sent| sent == action);
    assert!(at("service restart 'login'") < at("service restart 'sysctl'"));
    lab.configd
        .answer("service restart 'sysctl'", "Execute error\n");
    assert_eq!(
        call(&lab, "POST", "/api/core/tunables/reconfigure", "{}").await,
        json!({"status": "failed"})
    );
}

#[tokio::test]
async fn reset_without_a_factory_config_says_so() {
    let lab = lab();
    std::fs::remove_file(lab.dir.path().join("factory.xml")).unwrap();
    assert_eq!(
        call(&lab, "POST", "/api/core/tunables/reset", "{}").await,
        json!({"status": "no_default"})
    );
}

#[tokio::test]
async fn reset_takes_the_factory_tunables() {
    let lab = lab();
    std::fs::write(
        lab.dir.path().join("factory.xml"),
        "<?xml version=\"1.0\"?>\n<opnsense><sysctl><item><tunable>kern.coredump</tunable>\
         <value>1</value><descr>factory</descr></item></sysctl></opnsense>\n",
    )
    .unwrap();
    call(
        &lab,
        "POST",
        "/api/core/tunables/add_item",
        r#"{"sysctl":{"tunable":"net.inet.ip.portrange.first","value":"2048","descr":""}}"#,
    )
    .await;
    assert_eq!(
        call(&lab, "POST", "/api/core/tunables/reset", "{}").await,
        json!({"status": "ok"})
    );
    let section = stored(&lab);
    assert!(!section.contains("portrange"), "{section}");
    assert!(
        section.contains("<tunable>kern.coredump</tunable>"),
        "{section}"
    );
    assert!(section.contains("<descr>factory</descr>"), "{section}");
}
