use super::*;
use crate::tests::{fake_configd, send};

/// The forms the stock 26.7 edit page was POSTed on the guest (see testdata/g1/natout-php-rules.xml).
const FORM_ONE: &str = r#"{"interface":"lan","ipprotocol":"inet","protocol":"tcp","source":"192.168.5.7","source_subnet":"24","sourceport":"","destination":"any","destination_subnet":"24","dstport":"443","targetip":"","targetip_subnet":"32","natport":"","poolopts":"","poolopts_sourcehashkey":"","tag":"","tagged":"","category":["agent-g1-cat"],"descr":"agent-g1-test one"}"#;
const FORM_TWO: &str = r#"{"interface":"lan","ipprotocol":"inet","protocol":"udp","source":"lan","source_subnet":"24","source_not":"yes","sourceport":"1000:2000","destination":"10.1.2.3","destination_subnet":"32","destination_not":"yes","dstport":"domain","targetip":"10.9.9.9","targetip_subnet":"32","natport":"5000","staticnatport":"on","poolopts":"round-robin","poolopts_sourcehashkey":"","tag":"t1","tagged":"t2","log":"yes","nosync":"yes","descr":"agent-g1-test two"}"#;

fn app_on_config(socket: Option<PathBuf>) -> (App, PathBuf) {
    mvc::use_test_models();
    let dir = std::env::temp_dir().join(format!("opn-g1-natout-{}", crate::tests::uuid_nonce()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("config.xml");
    std::fs::copy(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/g1/natout-config.xml"), &config).unwrap();
    MARKERS.with(|cell| *cell.borrow_mut() = Some(dir.clone()));
    let app = match socket {
        Some(socket) => App::with_socket(config, opn_model::Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap(), socket),
        None => crate::tests::app_on(&config),
    };
    (app, dir)
}

/// Element text with whitespace between tags dropped, comments removed, empty elements as
/// `<x/>`, and the revision user/time masked.
fn normalized(xml: &str) -> String {
    let mut text = xml.to_string();
    while let (Some(open), Some(close)) = (text.find("<!--"), text.find("-->")) {
        text.replace_range(open..close + 3, "");
    }
    let mut out = String::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let line = if line.starts_with("<username>") { "<username/>" } else if line.starts_with("<time>") { "<time/>" } else { line };
        out.push_str(line);
    }
    let mut collapsed = String::new();
    let mut rest = out.as_str();
    while let Some(at) = rest.find("></") {
        let open = rest[..at].rfind('<').unwrap_or(0);
        let name = &rest[open + 1..at];
        let close = format!("</{name}>");
        if !name.contains('/') && !name.contains(' ') && rest[at + 1..].starts_with(&close) {
            collapsed.push_str(&rest[..open]);
            collapsed.push_str(&format!("<{name}/>"));
            rest = &rest[at + 1 + close.len()..];
        } else {
            collapsed.push_str(&rest[..at + 1]);
            rest = &rest[at + 1..];
        }
    }
    collapsed.push_str(rest);
    collapsed
}

fn outbound_section(config: &std::path::Path) -> String {
    let text = std::fs::read_to_string(config).unwrap();
    let start = text.find("<outbound>").unwrap();
    let end = text.find("</outbound>").unwrap() + "</outbound>".len();
    text[start..end].to_string()
}

#[tokio::test]
async fn edit_page_posts_write_the_xml_php_writes() {
    let (app, dir) = app_on_config(None);
    for form in [FORM_ONE, FORM_TWO] {
        let saved = send(&app, "POST", "/api/firewall/nat_out/add_rule", &format!(r#"{{"rule":{form},"after":""}}"#)).await;
        assert_eq!(saved["result"], "saved", "{saved}");
    }
    let ours = normalized(&outbound_section(&dir.join("config.xml")));
    let php = normalized(include_str!("../../../../testdata/g1/natout-php-rules.xml"));
    assert_eq!(ours, php, "\nours: {ours}\nphp:  {php}");
    // Category::sync() added the auto category, as PHP did.
    let config = std::fs::read_to_string(dir.join("config.xml")).unwrap();
    assert!(config.contains("<name>agent-g1-cat</name>") && config.contains("<auto>1</auto>"), "{config}");
    assert!(dir.join("natconf.dirty").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn validation_lists_php_input_errors_in_order() {
    let (app, dir) = app_on_config(None);
    // The stock page answered this POST with exactly these eight errors.
    let bad = r#"{"rule":{"interface":"lan","ipprotocol":"inet","protocol":"tcp","source":"any","source_not":"yes","sourceport":"99999","destination":"nope","dstport":"x:y","natport":"abc","targetip":"fe80::1","poolopts":"random","poolopts_sourcehashkey":"0xzz","descr":"agent-g1-bad"}}"#;
    let refused = send(&app, "POST", "/api/firewall/nat_out/add_rule", bad).await;
    assert_eq!(
        refused["errors"],
        json!([
            "You must supply either a valid port or port alias for the source port entry.",
            "You must supply either a valid port or port alias for the destination port entry.",
            "You must supply a valid port for the NAT port entry.",
            "Negating source address of \"any\" is invalid.",
            "A valid destination must be specified.",
            "Source Hash Key is only valid for Source Hash type",
            "Source Hash Key must be 0x followed by 32 hexadecimal digits",
            "fe80::1 is not a valid IPv4 address.",
        ]),
        "{refused}"
    );
    let required = send(&app, "POST", "/api/firewall/nat_out/add_rule", r#"{"rule":{"source":"any","destination":"any"}}"#).await;
    assert_eq!(required["errors"], json!(["The field Interface is required.", "The field Protocol is required."]));
    assert!(!outbound_section(&dir.join("config.xml")).contains("<rule>"));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn list_actions_follow_firewall_nat_out_php() {
    let (socket, seen, thread) = fake_configd(|_| "OK", 1);
    let (app, dir) = app_on_config(Some(socket));
    for form in [FORM_ONE, FORM_TWO] {
        send(&app, "POST", "/api/firewall/nat_out/add_rule", &format!(r#"{{"rule":{form}}}"#)).await;
    }
    let config = dir.join("config.xml");
    assert_eq!(
        send(&app, "GET", "/api/firewall/nat_out/menu", "").await["items"],
        json!([
            {"parent": "Firewall", "key": "Migration", "name": "Migration assistant", "url": "/ui/firewall/migration", "icon": "fa-gears", "order": 0},
            {"parent": "Firewall.Rule", "key": "lan", "name": "LAN", "url": "/ui/firewall/filter/#interface=lan", "order": 1, "visibility": "menu"},
            {"parent": "Firewall.Rule", "key": "wan", "name": "WAN", "url": "/ui/firewall/filter/#interface=wan", "order": 2, "visibility": "menu"},
            {"parent": "Firewall.NAT", "key": "Outbound", "name": "Outbound", "url": "/firewall_nat_out.php", "order": 300},
        ])
    );
    // act=toggle on rule 0 appends <disabled>1</disabled> (as PHP did on the guest).
    let toggled = send(&app, "POST", "/api/firewall/nat_out/toggle_rule/0", "{}").await;
    assert_eq!(toggled["result"], "Disabled");
    // act=toggle_disable [1]: the filter subsystem, not natconf, is marked dirty.
    std::fs::remove_file(dir.join("natconf.dirty")).unwrap();
    send(&app, "POST", "/api/firewall/nat_out/toggle_rules", r#"{"rules":["1"],"enabled":"0"}"#).await;
    assert!(dir.join("filter.dirty").exists() && !dir.join("natconf.dirty").exists());
    // act=move [1] before 0.
    send(&app, "POST", "/api/firewall/nat_out/move_rule/0", r#"{"rules":["1"]}"#).await;
    let page = send(&app, "GET", "/api/firewall/nat_out/get", "").await;
    assert_eq!(page["rules"][0]["descr"], "agent-g1-test two", "{page}");
    assert_eq!(page["rules"][0]["disabled"], true);
    assert_eq!(page["rules"][1]["disabled"], true);
    assert_eq!(page["rules"][0]["source"], json!({"not": true, "value": "lan", "alias": false, "label": "LAN net"}));
    assert_eq!(page["rules"][0]["sourceport"]["label"], "1000:2000");
    assert_eq!(page["rules"][0]["sourceport"]["prefix"], "udp/");
    assert_eq!(page["rules"][0]["destination"]["label"], "10.1.2.3/32");
    assert_eq!(page["rules"][0]["nat_address"]["label"], "10.9.9.9/32");
    assert_eq!(page["rules"][0]["staticnatport"], "YES");
    assert_eq!(page["rules"][1]["nat_address"]["label"], "Interface address");
    assert_eq!(page["rules"][1]["destination"]["label"], "*");
    // Automatic mode: the automatic table (from config.xml without php): WAN with LAN networks.
    assert_eq!(page["automatic"][0]["interface"], "WAN", "{page}");
    assert_eq!(page["automatic"][0]["source"], "LAN networks, Loopback networks, 127.0.0.0/8");
    assert_eq!(page["automatic"][0]["dstport"], "500");
    assert_eq!(page["automatic"][1]["descr"], "Auto created rule");
    // toggle_enable removes the element (`false` is not written).
    send(&app, "POST", "/api/firewall/nat_out/toggle_rules", r#"{"rules":["0","1"],"enabled":"1"}"#).await;
    assert!(!outbound_section(&config).contains("<disabled>"));
    // Mode: manual hides the automatic table; an unknown mode is refused.
    assert_eq!(send(&app, "POST", "/api/firewall/nat_out/set_mode", r#"{"mode":"advanced"}"#).await["result"], "saved");
    assert_eq!(send(&app, "POST", "/api/firewall/nat_out/set_mode", r#"{"mode":"bogus"}"#).await["result"], "failed");
    let page = send(&app, "GET", "/api/firewall/nat_out/get", "").await;
    assert_eq!((page["mode"].clone(), page["automatic"].clone(), page["dirty"].clone()), (json!("advanced"), json!([]), json!(true)));
    // del (single) and del_x.
    assert_eq!(send(&app, "POST", "/api/firewall/nat_out/del_rule/1", "{}").await["result"], "deleted");
    assert_eq!(send(&app, "POST", "/api/firewall/nat_out/del_rules", r#"{"rules":["0"]}"#).await["result"], "deleted");
    assert!(!outbound_section(&config).contains("<rule>"));
    // without legacy rules only the per-interface (search-only) entries remain
    let names: Vec<Value> = send(&app, "GET", "/api/firewall/nat_out/menu", "").await["items"].as_array().unwrap().iter().map(|item| item["key"].clone()).collect();
    assert_eq!(names, [json!("lan"), json!("wan")]);
    // apply: filter_configure() and both subsystems clean.
    assert_eq!(send(&app, "POST", "/api/firewall/nat_out/apply", "{}").await["status"], "ok");
    thread.join().unwrap();
    assert_eq!(seen.lock().unwrap().as_slice(), ["filter reload"]);
    assert!(!dir.join("natconf.dirty").exists() && !dir.join("filter.dirty").exists());
    assert_eq!(send(&app, "GET", "/api/firewall/nat_out/apply", "").await["result"], "failed");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn edit_page_loads_like_php() {
    let (app, dir) = app_on_config(None);
    for form in [FORM_ONE, FORM_TWO] {
        send(&app, "POST", "/api/firewall/nat_out/add_rule", &format!(r#"{{"rule":{form}}}"#)).await;
    }
    let two = send(&app, "GET", "/api/firewall/nat_out/get_rule/1", "").await;
    let rule = &two["rule"];
    assert_eq!((rule["source"].clone(), rule["source_subnet"].clone(), rule["source_not"].clone()), (json!("lan"), json!("24"), json!(true)), "{two}");
    assert_eq!((rule["destination"].clone(), rule["destination_subnet"].clone(), rule["destination_not"].clone()), (json!("10.1.2.3"), json!("32"), json!(true)));
    assert_eq!((rule["targetip"].clone(), rule["target"].clone(), rule["natport"].clone()), (json!("10.9.9.9"), json!("other-subnet"), json!("5000")));
    assert_eq!(two["id"], "1");
    assert!(two["created"]["time"].is_string());
    let dup = send(&app, "GET", "/api/firewall/nat_out/get_rule?dup=0", "").await;
    assert_eq!((dup["id"].clone(), dup["after"].clone(), dup["rule"]["category"].clone()), (Value::Null, json!("0"), json!(["agent-g1-cat"])));
    assert_eq!(dup["rule"]["targetip"], "", "empty target is the Interface address option");
    // Saving the loaded form unchanged, as the dialog posts it (every key; a checked box as the
    // value the PHP checkbox posts, an unchecked one as ""), keeps the rule; only `created`
    // moves behind `ipprotocol`, as the PHP edit page re-creates the entry in that order.
    let strip = |xml: String| {
        let mut out = xml;
        for tag in ["created", "updated"] {
            while let (Some(a), Some(b)) = (out.find(&format!("<{tag}>")), out.find(&format!("</{tag}>"))) {
                out.replace_range(a..b + tag.len() + 3, "");
            }
        }
        out
    };
    let before = strip(normalized(&outbound_section(&dir.join("config.xml"))));
    for id in ["0", "1"] {
        let page = send(&app, "GET", &format!("/api/firewall/nat_out/get_rule/{id}"), "").await;
        let mut rule = page["rule"].clone();
        for (key, value) in rule.as_object_mut().unwrap().iter_mut() {
            let on = match value {
                Value::Bool(b) => *b,
                Value::String(text) => !text.is_empty() && text != "0",
                _ => false,
            };
            *value = match (key.as_str(), on) {
                ("disabled" | "log" | "nosync" | "source_not" | "destination_not", true) => json!("yes"),
                ("nonat" | "staticnatport", true) => json!("on"),
                ("disabled" | "log" | "nosync" | "source_not" | "destination_not" | "nonat" | "staticnatport", false) => json!(""),
                (_, _) if value.is_null() => json!(""),
                _ => value.clone(),
            };
        }
        let saved = send(&app, "POST", &format!("/api/firewall/nat_out/set_rule/{id}"), &json!({"rule": rule}).to_string()).await;
        assert_eq!(saved["result"], "saved", "{saved}");
    }
    assert_eq!(strip(normalized(&outbound_section(&dir.join("config.xml")))), before);
    let blank = send(&app, "GET", "/api/firewall/nat_out/get_rule/99", "").await;
    assert_eq!((blank["rule"]["interface"].clone(), blank["rule"]["source"].clone(), blank["rule"]["ipprotocol"].clone()), (json!("wan"), json!("any"), json!("inet")));
    let options = &blank["options"];
    assert_eq!(options["interfaces"], json!([["lan", "LAN"], ["wan", "WAN"]]));
    assert_eq!(options["networks"][1], json!(["(self)", "This Firewall"]));
    assert!(options["translate"].as_array().unwrap().contains(&json!(["wanip", "WAN address"])));
    assert_eq!(options["categories"], json!(["agent-g1-cat"]));
    // $wkports: port number keys, 465 keeps its place and the later name (as the stock page lists it).
    let wellknown = options["wellknown"].as_array().unwrap();
    assert!(wellknown.contains(&json!(["443", "HTTPS (443)"])));
    assert!(wellknown.contains(&json!(["465", "URD (465)"])) && !wellknown.iter().any(|w| w[1] == "IGMPV3LITE (465)"));
    // dup=0 saved with after=0 lands right after rule 0.
    let mut form: Value = serde_json::from_str(FORM_ONE).unwrap();
    form["descr"] = json!("agent-g1-test clone");
    send(&app, "POST", "/api/firewall/nat_out/add_rule", &json!({"rule": form, "after": "0"}).to_string()).await;
    let page = send(&app, "GET", "/api/firewall/nat_out/get", "").await;
    assert_eq!(page["rules"][1]["descr"], "agent-g1-test clone");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn migration_exports_the_configd_rows_like_php() {
    fn reply(event: &str) -> &'static str {
        if event.contains("legacy_outbound_nat") {
            include_str!("../../../../testdata/g1/natout-legacy-outbound.json")
        } else {
            "[]"
        }
    }
    let (socket, _seen, _thread) = fake_configd(reply, 3);
    let (app, dir) = app_on_config(Some(socket));
    let response = app_response(&app, "/api/firewall/migration/download_outbound").await;
    let php = include_str!("../../../../testdata/g1/natout-php-download.txt");
    let expected = php.lines().next().unwrap().trim_matches('\'').replace("\\n", "\n");
    assert_eq!(response, expected);
    assert_eq!(send(&app, "GET", "/api/firewall/migration/count_outbound", "").await, json!({"status": "ok", "count": 2}));
    assert_eq!(send(&app, "GET", "/api/firewall/migration/count_rules", "").await, json!({"status": "ok", "count": 0}));
    send(&app, "POST", "/api/firewall/nat_out/add_rule", &format!(r#"{{"rule":{FORM_ONE}}}"#)).await;
    assert_eq!(send(&app, "GET", "/api/firewall/migration/flush_outbound", "").await["status"], "failed");
    assert_eq!(send(&app, "POST", "/api/firewall/migration/flush_outbound", "{}").await["status"], "ok");
    let section = outbound_section(&dir.join("config.xml"));
    assert!(!section.contains("<rule>") && section.contains("<mode>automatic</mode>"), "{section}");
    let _ = std::fs::remove_dir_all(dir);
}

async fn app_response(app: &App, uri: &str) -> String {
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let request = axum::http::Request::builder().method("GET").uri(uri).body(axum::body::Body::empty()).unwrap();
    let response = app.clone().router().oneshot(request).await.unwrap();
    String::from_utf8(response.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
}
