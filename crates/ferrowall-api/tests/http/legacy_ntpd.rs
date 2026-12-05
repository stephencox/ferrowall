//! Services: Network Time's legacy pages (`www/services_ntpd.php`, `_gps.php`, `_pps.php`)
//! against the stock pages' saves and refusals recorded on the throwaway VM over the NTP lab
//! (tools/goldens/legacy.sh, `ntpd_`, "lab": "ntp"): the switches stored as the pages store
//! them (five inverted, `noquery` as `query`), the server rows' lists, the leap-second table
//! and file, the GPS and PPS sections written anew, the messages in each page's order, and
//! a post PHP stops at with a TypeError (nothing saved). Each page's GET is checked against
//! the form the stock page drew: what it reads back, posted unchanged, writes nothing.

use serde_json::{json, Value};

use crate::lab::{send, sign_in, LIMITED_PASSWORD, ROOT_PASSWORD};
use crate::legacy::{changes, config, form, lab, post, recordings};

fn page(case: &Value) -> String {
    format!("/ferrowall/www/{}", case["page"].as_str().unwrap())
}

fn password(user: &str) -> &'static str {
    if user == "root" {
        ROOT_PASSWORD
    } else {
        LIMITED_PASSWORD
    }
}

/// The recorded form as posted, an uploaded file as the text the browser reads from it.
fn posted(case: &Value) -> Value {
    let mut pairs = case["posted"].as_array().unwrap().clone();
    for pair in &mut pairs {
        if pair[1] == "<upload>" {
            pair[1] = case["upload"]["content"].clone();
        }
    }
    form(&Value::Array(pairs))
}

#[tokio::test]
async fn the_ntp_pages_save_and_refuse_like_php() {
    let mut checked = 0;
    for (name, case) in recordings("ntpd_") {
        let lab = lab(&case);
        let before = config(&lab);
        let user = case["user"].as_str().unwrap();
        let (status, answer) = post(
            &lab,
            &page(&case),
            user,
            password(user),
            &posted(&case),
            true,
        )
        .await;
        assert_eq!(status, 200, "{name}: {answer}");
        if case["status"] == 302 {
            assert_eq!(answer["result"], "saved", "{name}: {answer}");
            assert_eq!(answer["failed_steps"], json!([]), "{name}");
            assert_eq!(changes(&before, &config(&lab)), case["changes"], "{name}");
        } else {
            assert_eq!(answer["result"], "failed", "{name}: {answer}");
            assert_eq!(answer["input_errors"], case["input_errors"], "{name}");
            assert_eq!(config(&lab), before, "{name}: nothing written");
        }
        checked += 1;
    }
    assert_eq!(checked, 28);
}

#[tokio::test]
async fn a_save_restarts_ntpd_and_the_general_page_cron_too() {
    for (name, steps) in [
        (
            "ntpd_general_untick_kod",
            vec!["service restart ntpd", "cron restart"],
        ),
        ("ntpd_gps_unchanged", vec!["service restart ntpd"]),
        ("ntpd_pps_unchanged", vec!["service restart ntpd"]),
    ] {
        let case = recordings(name).remove(0).1;
        let lab = lab(&case);
        let (_, answer) = post(
            &lab,
            &page(&case),
            "root",
            ROOT_PASSWORD,
            &posted(&case),
            true,
        )
        .await;
        assert_eq!(answer["result"], "saved", "{name}");
        let sent = lab.configd.sent();
        assert_eq!(&sent[sent.len() - steps.len()..], steps, "{name}");
    }
}

async fn read(case: &Value) -> Value {
    let lab = lab(case);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "GET",
        &page(case),
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    serde_json::from_str(&answer.body).unwrap()
}

/// `!empty()` of a GET value.
fn filled(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => false,
        Value::String(text) => !text.is_empty() && text != "0",
        Value::Array(items) => !items.is_empty(),
        _ => true,
    }
}

/// The General page's form as the stock page draws it from `$pconfig`: one row per server
/// (a pool host's box disabled, sent as a hidden copy), the switches (five inverted).
fn general_form(data: &Value) -> Vec<(String, String)> {
    let p = &data["pconfig"];
    let listed =
        |list: &str, host: &str| p[list].as_array().unwrap().iter().any(|item| item == host);
    let mut fields = Vec::new();
    let mut hosts: Vec<String> = p["timeservers_host"]
        .as_array()
        .unwrap()
        .iter()
        .map(|host| host.as_str().unwrap().to_string())
        .collect();
    if hosts.is_empty() {
        hosts.push(String::new());
    }
    for host in &hosts {
        let pool = host.ends_with(".pool.ntp.org");
        fields.push(("timeservers_host[]".to_string(), host.clone()));
        for (list, name) in [
            ("timeservers_prefer", "timeservers_prefer[]"),
            ("timeservers_ispool", "timeservers_ispool[]"),
            ("timeservers_iburst", "timeservers_iburst[]"),
            ("timeservers_noselect", "timeservers_noselect[]"),
        ] {
            let sent = if list == "timeservers_ispool" && pool {
                true
            } else {
                listed(list, host)
            };
            if sent {
                fields.push((name.to_string(), host.clone()));
            }
        }
    }
    let on = |fields: &mut Vec<(String, String)>, name: &str, ticked: bool| {
        if ticked {
            fields.push((name.to_string(), "on".to_string()));
        }
    };
    on(&mut fields, "clientmode", filled(&p["clientmode"]));
    for interface in p["interface"].as_array().unwrap() {
        fields.push(("interface[]".into(), interface.as_str().unwrap().into()));
    }
    for name in ["orphan", "maxclock"] {
        fields.push((name.into(), p[name].as_str().unwrap().into()));
    }
    for name in [
        "statsgraph",
        "logpeer",
        "logsys",
        "clockstats",
        "loopstats",
        "peerstats",
    ] {
        on(&mut fields, name, filled(&p[name]));
    }
    for name in ["kod", "limited", "nomodify"] {
        on(&mut fields, name, !filled(&p[name]));
    }
    on(&mut fields, "noquery", p["noquery"] == true);
    on(&mut fields, "noserve", filled(&p["noserve"]));
    for name in ["nopeer", "notrap"] {
        on(&mut fields, name, !filled(&p[name]));
    }
    fields.push(("leapsec".into(), p["leapsec"].as_str().unwrap().into()));
    fields.push((
        "custom_options".into(),
        p["custom_options"].as_str().unwrap().into(),
    ));
    fields
}

/// The GPS or PPS page's form as the stock page draws it.
fn clock_form(data: &Value, gps: bool) -> Vec<(String, String)> {
    let p = &data["pconfig"];
    let text = |name: &str| p[name].as_str().unwrap_or_default().to_string();
    let mut fields = Vec::new();
    if gps {
        let kind = text("type");
        fields.push((
            "type".into(),
            if kind.is_empty() {
                "Generic".into()
            } else {
                kind
            },
        ));
    }
    if !data["serialports"].as_array().unwrap().is_empty() {
        fields.push(("port".into(), text("port")));
    }
    if gps {
        let speed = text("speed");
        fields.push((
            "speed".into(),
            if filled(&p["speed"]) {
                speed
            } else {
                "0".into()
            },
        ));
        fields.push(("nmea".into(), text("nmea")));
        fields.push(("fudge1".into(), text("fudge1")));
        fields.push(("fudge2".into(), text("fudge2")));
    } else {
        fields.push(("fudge1".into(), text("fudge1")));
    }
    fields.push(("stratum".into(), text("stratum")));
    let on = |fields: &mut Vec<(String, String)>, name: &str, ticked: bool| {
        if ticked {
            fields.push((name.to_string(), "on".to_string()));
        }
    };
    if gps {
        on(&mut fields, "prefer", !filled(&p["prefer"]));
        on(&mut fields, "noselect", filled(&p["noselect"]));
        on(&mut fields, "flag1", filled(&p["flag1"]));
    }
    for name in ["flag2", "flag3", "flag4"] {
        on(&mut fields, name, filled(&p[name]));
    }
    if gps {
        on(&mut fields, "subsec", filled(&p["subsec"]));
    }
    fields.push(("refid".into(), text("refid")));
    if gps {
        fields.push(("initcmd".into(), text("initcmd")));
        fields.push(("nmeastring".into(), String::new()));
    }
    fields
}

fn sorted(mut fields: Vec<(String, String)>) -> Vec<(String, String)> {
    fields.sort();
    fields
}

#[tokio::test]
async fn each_page_reads_back_the_form_the_stock_page_drew() {
    for (name, gps) in [
        ("ntpd_general_unchanged_save_writes_nothing_new", None),
        ("ntpd_gps_unchanged", Some(true)),
        ("ntpd_pps_unchanged", Some(false)),
    ] {
        let case = recordings(name).remove(0).1;
        let data = read(&case).await;
        let ours = match gps {
            None => general_form(&data),
            Some(gps) => clock_form(&data, gps),
        };
        let stock: Vec<(String, String)> = case["posted"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pair| {
                (
                    pair[0].as_str().unwrap().to_string(),
                    pair[1].as_str().unwrap().to_string(),
                )
            })
            .filter(|(field, _)| field != "Submit")
            .collect();
        assert_eq!(sorted(ours), sorted(stock), "{name}");
    }
    let general = read(&recordings("ntpd_general_unchanged").remove(0).1).await;
    assert_eq!(general["interfaces"][0], json!(["lan", "LAN"]));
}
