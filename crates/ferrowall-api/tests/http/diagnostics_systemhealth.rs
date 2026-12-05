//! Reporting: Health (`Diagnostics/Api/SystemhealthController.php`), against the stock API's
//! answers recorded on the Health lab (`diagnostics_systemhealth_`: the report list, the
//! interfaces, the lab file's sets, an unknown report, the CSV export, the list when
//! listReports.py can't run, the settings, reconfigure and the flushes). The lab file's
//! answer is fixed (health_seed.sh), so nothing is masked.

use crate::lab::{lab_with, replay_with_guests, sign_in, Lab, ROOT_PASSWORD};

/// What the recordings leave to the test: the actions that change the box, answered as
/// configd answers a script action.
pub(crate) fn with_health_lab(lab: &Lab) {
    lab.configd.answer("health flush 'lab-traffic.rrd'", "OK\n");
    lab.configd.answer("health flush *", "OK\n");
    lab.configd.answer("interface monitor configure", "OK\n");
    lab.configd.answer("service restart cron", "OK\n");
}

#[tokio::test]
async fn system_health_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    with_health_lab(&lab);
    let cases = |name: &str| name.starts_with("diagnostics_systemhealth_");
    // The guest steps make listReports.py unrunnable and runnable again; the configd
    // answers recorded around them already say so.
    assert_eq!(replay_with_guests(&lab, cases, |_| {}).await, 23);
}

async fn send(lab: &Lab, method: &str, path: &str) -> (u16, String) {
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    let body = if method == "POST" { "{}" } else { "" };
    let answer = crate::lab::send(&lab.router, method, path, &headers, body).await;
    (answer.status, answer.body)
}

/// One `health list` entry as listReports.py writes it.
fn report(topic: &str, item: &str, filename: &str) -> serde_json::Value {
    serde_json::json!({
        "title": "", "y-axis_label": "", "axis_formats": {}, "axis_labels": {},
        "field_axes": {}, "field_scales": {}, "field_units": {}, "tooltip_formats": {},
        "topic": topic, "itemName": item, "filename": filename,
    })
}

#[tokio::test]
async fn the_list_groups_and_sorts_as_php() {
    let lab = lab_with(&[]);
    let path = lab.dir.path().join("config.xml");
    let config = std::fs::read_to_string(&path).unwrap().replacen(
        "<interfaces>",
        "<interfaces><opt2><if>vtnet2</if><descr>b</descr></opt2>\
         <opt10><if>vtnet3</if><descr>A</descr></opt10>",
        1,
    );
    std::fs::write(&path, config).unwrap();
    let list = serde_json::json!({
        "system-processor": report("system", "processor", "system-processor.rrd"),
        "opt2-traffic": report("traffic", "opt2", "opt2-traffic.rrd"),
        "lan-traffic": report("traffic", "lan", "lan-traffic.rrd"),
        "ntpd": report("services", "ntpd", "ntpd.rrd"),
        "opt10-traffic": report("traffic", "opt10", "opt10-traffic.rrd"),
        "system-memory": report("system", "memory", "system-memory.rrd"),
    });
    lab.configd.answer("health list", &list.to_string());
    let (status, body) = send(&lab, "GET", "/api/diagnostics/systemhealth/get_rrd_list").await;
    assert_eq!(status, 200);
    let answer: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        answer["data"],
        serde_json::json!({
            "services": ["ntpd"],
            "system": ["memory", "processor"],
            "traffic": ["opt10", "opt2", "lan"],
        })
    );
    let keys: Vec<&str> = answer["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        [
            "lan-traffic",
            "ntpd",
            "opt10-traffic",
            "opt2-traffic",
            "system-memory",
            "system-processor"
        ]
    );
    assert_eq!(answer["interfaces"]["opt10"]["descr"], "A");
    assert_eq!(answer["interfaces"]["lan"]["descr"], "lan");
    assert_eq!(answer["result"], "ok");
}

#[tokio::test]
async fn an_unreadable_list_answers_as_php() {
    // getRrdListAction() sorts configd's answer before checking it is a list: ksort(null)
    // is PHP 8's TypeError (upstream-php-bugs.md row 120).
    let lab = lab_with(&[]);
    lab.configd.answer("health list", "Execute error");
    let (status, body) = send(&lab, "GET", "/api/diagnostics/systemhealth/get_rrd_list").await;
    assert_eq!(status, 500);
    assert!(body.contains("Unexpected error"));
}

#[tokio::test]
async fn del_rrd_flushes_the_named_report_or_all() {
    let lab = lab_with(&[]);
    lab.configd.answer("health flush 'x.rrd'", "OK\n");
    lab.configd.answer("health flush *", "OK\n");
    let (status, body) = send(&lab, "POST", "/api/diagnostics/systemhealth/del_rrd/x.rrd").await;
    assert_eq!((status, body.as_str()), (200, r#"{"status":"OK"}"#));
    let (status, _) = send(&lab, "POST", "/api/diagnostics/systemhealth/del_rrd").await;
    assert_eq!(status, 200);
    let sent = lab.configd.sent();
    assert!(sent.contains(&"health flush 'x.rrd'".to_string()));
    assert!(sent.contains(&"health flush *".to_string()));
    lab.configd.answer("health flush 'x.rrd'", "Error\n");
    let (status, body) = send(&lab, "POST", "/api/diagnostics/systemhealth/del_rrd/x.rrd").await;
    assert_eq!(status, 500);
    assert!(body.contains("failed to flush RRD data"));
}
