//! Services area: PHP controller behaviour against a temp config and a fake configd.

use serde_json::{json, Value};

use crate::tests::{fake_configd, send, uuid_nonce};
use crate::App;

const STATUS_RUNNING: &str = include_str!("../../../testdata/services/unbound-status.txt");
const STATUS_STOPPED: &str = include_str!("../../../testdata/services/dnsmasq-status.txt");
// Captured from the 26.7 guest (`system diag log` via this API, `ntpd status` via configd).
const LOG_RESOLVER: &str = include_str!("../../../testdata/services/system-diag-log-resolver.json");
const NTPD_STATUS: &str = include_str!("../../../testdata/services/ntpd-status.json");

fn app_with(socket: std::path::PathBuf) -> (App, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("opn-services-{}", uuid_nonce()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("config.xml");
    std::fs::write(&config, include_str!("../../../testdata/services/config.xml")).unwrap();
    let model = opn_model::Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap();
    (App::with_socket(config, model, socket), dir)
}

fn no_socket() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("opn-services-none-{}.sock", uuid_nonce()))
}

#[tokio::test]
async fn service_status_reads_configd_like_php() {
    let (socket, seen, thread) = fake_configd(|event| if event.starts_with("'unbound'") { STATUS_RUNNING } else { STATUS_STOPPED }, 3);
    let (app, dir) = app_with(socket);
    let unbound = send(&app, "POST", "/api/unbound/service/status", "{}").await;
    assert_eq!(unbound["status"], "running", "{unbound}");
    assert_eq!(unbound["widget"]["caption_restart"], "Restart");
    // dnsmasq is not running and not enabled in this config: disabled, not stopped.
    let dnsmasq = send(&app, "POST", "/api/dnsmasq/service/status", "{}").await;
    assert_eq!(dnsmasq["status"], "disabled", "{dnsmasq}");
    let restart = send(&app, "POST", "/api/unbound/service/restart", "{}").await;
    assert!(restart.get("response").is_some(), "{restart}");
    thread.join().unwrap();
    assert_eq!(seen.lock().unwrap().as_slice(), ["'unbound' status", "'dnsmasq' status", "'unbound' restart"]);
    let get_start = send(&app, "GET", "/api/unbound/service/start", "").await;
    assert_eq!(get_start, json!({"response": []}));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn kea_reconfigure_follows_the_base_controller() {
    let (socket, seen, thread) = fake_configd(|_| "OK", 2);
    let (app, dir) = app_with(socket);
    // Kea is disabled: stop, template reload, no start.
    let result = send(&app, "POST", "/api/kea/service/reconfigure", "{}").await;
    assert_eq!(result, json!({"status": "ok"}));
    thread.join().unwrap();
    assert_eq!(seen.lock().unwrap().as_slice(), ["'kea' stop", "template reload OPNsense/Kea"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn dhcrelay_and_radvd_reconfigure_send_their_configure_events() {
    let (socket, seen, thread) = fake_configd(|_| "OK", 2);
    let (app, dir) = app_with(socket);
    assert_eq!(send(&app, "POST", "/api/dhcrelay/service/reconfigure", "{}").await, json!({"status": "ok"}));
    assert_eq!(send(&app, "POST", "/api/radvd/service/reconfigure", "{}").await, json!({"status": "ok"}));
    assert_eq!(send(&app, "GET", "/api/radvd/service/reconfigure", "").await, json!({"status": "failed"}));
    thread.join().unwrap();
    assert_eq!(seen.lock().unwrap().as_slice(), ["dhcrelay configure", "radvd configure"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn unbound_settings_answer_in_php_shapes() {
    let (app, dir) = app_with(no_socket());
    let get = send(&app, "GET", "/api/unbound/settings/get", "").await;
    let general = &get["unbound"]["general"];
    assert_eq!(general["port"], "53", "{get}");
    // OptionField: every option with value/selected, the stored one selected.
    assert_eq!(general["local_zone_type"]["transparent"]["selected"], 1, "{general}");
    assert_eq!(general["local_zone_type"]["static"]["selected"], 0);
    // UnboundInterfaceField lists non-virtual interfaces by description.
    assert_eq!(general["active_interface"]["lan"]["value"], "LAN", "{general}");
    assert!(general["active_interface"].get("lo0").is_none(), "{general}");
    // POST to get answers [] as PHP does.
    assert_eq!(send(&app, "POST", "/api/unbound/settings/get", "{}").await, json!([]));

    let bad = send(&app, "POST", "/api/unbound/settings/set", r#"{"unbound":{"general":{"port":"70000"}}}"#).await;
    assert_eq!(bad["result"], "failed", "{bad}");
    assert!(bad["validations"].get("unbound.general.port").is_some(), "{bad}");

    let host = send(
        &app,
        "POST",
        "/api/unbound/settings/add_host_override",
        r#"{"host":{"enabled":"1","hostname":"agent-services-test","domain":"example.com","rr":"A","server":"192.0.2.10","description":"t"}}"#,
    )
    .await;
    assert_eq!(host["result"], "saved", "{host}");
    let host_uuid = host["uuid"].as_str().unwrap().to_string();
    let alias = send(
        &app,
        "POST",
        "/api/unbound/settings/add_host_alias",
        &format!(r#"{{"alias":{{"enabled":"1","host":"{host_uuid}","hostname":"alias1","domain":"example.com","description":"a"}}}}"#),
    )
    .await;
    assert_eq!(alias["result"], "saved", "{alias}");
    let search = send(&app, "POST", "/api/unbound/settings/search_host_override", r#"{"current":1,"rowCount":7,"searchPhrase":""}"#).await;
    let row = &search["rows"][0];
    assert_eq!(row["hostname"], "agent-services-test", "{search}");
    assert_eq!(row["rr"], "A");
    assert_eq!(row["%rr"], "A (IPv4 address)", "{row}");
    assert_eq!(row["isAlias"], false);
    assert_eq!(row["_children"][0]["isAlias"], true, "{row}");
    assert_eq!(row["_children"][0]["hostname"], "alias1");
    // camelCase action names reach the same action.
    let camel = send(&app, "POST", "/api/unbound/settings/searchHostOverride", "{}").await;
    assert_eq!(camel["total"], 1, "{camel}");
    let missing = send(&app, "POST", "/api/unbound/settings/search_host_override", r#"{"searchPhrase":"nomatch"}"#).await;
    assert_eq!(missing["total"], 0, "{missing}");

    // Deleting the host deletes its alias too.
    let deleted = send(&app, "POST", &format!("/api/unbound/settings/del_host_override/{host_uuid}"), "{}").await;
    assert_eq!(deleted["result"], "deleted", "{deleted}");
    let aliases = send(&app, "POST", "/api/unbound/settings/search_host_alias", "{}").await;
    assert_eq!(aliases["total"], 0, "{aliases}");

    // Forward and DoT share dots.dot, split by type.
    let forward = send(&app, "POST", "/api/unbound/settings/add_forward", r#"{"dot":{"enabled":"1","server":"192.0.2.53","port":"53"}}"#).await;
    assert_eq!(forward["result"], "saved", "{forward}");
    assert_eq!(send(&app, "POST", "/api/unbound/settings/search_dot", "{}").await["total"], 0);
    let forwards = send(&app, "POST", "/api/unbound/settings/search_forward", "{}").await;
    assert_eq!(forwards["rows"][0]["type"], "forward", "{forwards}");
    let uuid = forwards["rows"][0]["uuid"].as_str().unwrap().to_string();
    let toggled = send(&app, "POST", &format!("/api/unbound/settings/toggle_forward/{uuid}/0"), "{}").await;
    assert_eq!(toggled, json!({"result": "Disabled", "changed": true}));
    let stored = std::fs::read_to_string(dir.join("config.xml")).unwrap();
    assert!(stored.contains("<marker>keep-me</marker>"), "{stored}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn dnsmasq_refuses_to_delete_a_tag_in_use() {
    let (app, dir) = app_with(no_socket());
    let tag = send(&app, "POST", "/api/dnsmasq/settings/add_tag", r#"{"tag":{"tag":"agentservicestest"}}"#).await;
    assert_eq!(tag["result"], "saved", "{tag}");
    let tag_uuid = tag["uuid"].as_str().unwrap().to_string();
    let host = send(
        &app,
        "POST",
        "/api/dnsmasq/settings/add_host",
        &format!(r#"{{"host":{{"host":"printer","domain":"lab.internal","ip":"192.0.2.10","set_tag":"{tag_uuid}"}}}}"#),
    )
    .await;
    assert_eq!(host["result"], "saved", "{host}");
    // Dnsmasq's own HostnameField: `domain` (IsDomain) takes labels, `host` one label, `*` only where allowed.
    let bad = send(&app, "POST", "/api/dnsmasq/settings/add_host", r#"{"host":{"host":"a.b","domain":"lab..internal","ip":"192.0.2.11"}}"#).await;
    assert_eq!(bad["result"], "failed", "{bad}");
    assert!(bad["validations"]["host.host"].as_str().unwrap_or("").starts_with("Labels must be"), "{bad}");
    assert!(bad["validations"]["host.domain"].as_str().unwrap_or("").starts_with("Labels must be"), "{bad}");
    let wildcard = send(&app, "POST", "/api/dnsmasq/settings/add_host", r#"{"host":{"host":"*","domain":"lab.internal","ip":"192.0.2.12"}}"#).await;
    assert_eq!(wildcard["result"], "saved", "{wildcard}");
    let refused = send(&app, "POST", &format!("/api/dnsmasq/settings/del_tag/{tag_uuid}"), "{}").await;
    assert!(refused["errorMessage"].as_str().unwrap_or("").contains("dnsmasq"), "{refused}");
    // The host search filtered on that tag finds the host.
    let filtered = send(&app, "POST", "/api/dnsmasq/settings/search_host", &format!(r#"{{"tags":["{tag_uuid}"]}}"#)).await;
    assert_eq!(filtered["total"], 1, "{filtered}");
    let get = send(&app, "GET", "/api/dnsmasq/settings/get", "").await;
    assert_eq!(get["dnsmasq"]["dhcp"]["%domain"], "internal", "{get}");
    let tags = send(&app, "GET", "/api/dnsmasq/settings/get_tag_list", "").await;
    assert_eq!(tags["tags"]["items"][0]["label"], "agentservicestest", "{tags}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn log_search_passes_php_parameters_to_configd() {
    let (socket, seen, thread) = fake_configd(|_| LOG_RESOLVER, 2);
    let (app, dir) = app_with(socket);
    let result = send(&app, "POST", "/api/diagnostics/log/core/resolver", r#"{"current":2,"rowCount":50,"searchPhrase":"x","severity":["Emergency","Alert"],"validFrom":"1700000000"}"#).await;
    assert!(result["total"].as_i64().unwrap_or(0) >= 2, "{result}");
    assert_eq!(result["rowCount"], 2);
    assert_eq!(result["rows"][0]["process_name"], "unbound");
    assert_eq!(result["current"], 2);
    let clear = send(&app, "POST", "/api/diagnostics/log/core/resolver/clear", "{}").await;
    assert_eq!(clear, json!({"status": "ok"}));
    thread.join().unwrap();
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        ["system diag log '50' '50' 'x' 'core' 'resolver' 'Emergency,Alert' '1700000000'", "system clear log 'core' 'resolver'"]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn ntpd_meta_and_monit_status_without_a_socket() {
    let (app, dir) = app_with(no_socket());
    let meta = send(&app, "GET", "/api/ntpd/service/meta", "").await;
    assert_eq!(meta["symbols"]["status"]["*"]["status"], "Active Peer", "{meta}");
    let status: Value = send(&app, "POST", "/api/ntpd/service/status", "{}").await;
    assert_eq!(status["total"], 0, "{status}");
    let names = send(&app, "GET", "/api/diagnostics/interface/get_interface_names", "").await;
    assert_eq!(names["vtnet0"], "LAN", "{names}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn monit_reconfigure_checks_before_it_starts() {
    // Monit disabled and not running: check (template + monit check), nothing else.
    let (socket, seen, thread) = fake_configd(|event| if event == "monit check" { "Control file syntax OK" } else if event.contains("status") { "monit is not running." } else { "OK" }, 3);
    let (app, dir) = app_with(socket);
    let result = send(&app, "POST", "/api/monit/service/reconfigure", "{}").await;
    assert_eq!(result["function"], "check", "{result}");
    assert_eq!(result["result"], "Control file syntax OK", "{result}");
    thread.join().unwrap();
    assert_eq!(seen.lock().unwrap().as_slice(), ["'monit' status", "template reload OPNsense/Monit", "monit check"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn captive_portal_reconfigure_reloads_ipfw_first() {
    let (socket, seen, thread) = fake_configd(|_| "OK", 5);
    let (app, dir) = app_with(socket);
    let result = send(&app, "POST", "/api/captiveportal/service/reconfigure", "{}").await;
    assert_eq!(result, json!({"status": "ok"}));
    thread.join().unwrap();
    // no zone is enabled: stop, firewall reload, template, no start
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        ["template reload OPNsense/IPFW", "ipfw reload", "'captiveportal' stop", "filter reload skip_alias", "template reload OPNsense/Captiveportal"]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn kea_subnets_sort_and_refuse_deleting_a_used_subnet() {
    let (app, dir) = app_with(no_socket());
    let subnet = send(&app, "POST", "/api/kea/dhcpv4/add_subnet", r#"{"subnet4":{"subnet":"192.0.2.0/24","description":"agent-services-test"}}"#).await;
    assert_eq!(subnet["result"], "saved", "{subnet}");
    let uuid = subnet["uuid"].as_str().unwrap().to_string();
    let reservation = send(
        &app,
        "POST",
        "/api/kea/dhcpv4/add_reservation",
        &format!(r#"{{"reservation":{{"subnet":"{uuid}","ip_address":"192.0.2.10","hw_address":"00:11:22:33:44:55"}}}}"#),
    )
    .await;
    assert_eq!(reservation["result"], "saved", "{reservation}");
    let rows = send(&app, "POST", "/api/kea/dhcpv4/search_reservation", "{}").await;
    assert_eq!(rows["rows"][0]["%subnet"], "192.0.2.0/24", "{rows}");
    let refused = send(&app, "POST", &format!("/api/kea/dhcpv4/del_subnet/{uuid}"), "{}").await;
    assert!(refused.get("errorMessage").is_some(), "{refused}");
    let get = send(&app, "GET", "/api/kea/dhcpv4/get", "").await;
    assert_eq!(get["dhcpv4"]["ha"]["%this_server_name"], "labgate", "{get}");
    assert!(get["dhcpv4"].get("subnets").is_none(), "{get}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn ntp_and_opendns_follow_the_legacy_pages() {
    let (app, dir) = app_with(no_socket());
    let bad = send(&app, "POST", "/api/ntpd/settings/general", r#"{"ntpd":{"orphan":"16"}}"#).await;
    assert_eq!(bad["input_errors"][0], "Orphan mode must be a value between 0..15", "{bad}");
    let saved = send(
        &app,
        "POST",
        "/api/ntpd/settings/general",
        r#"{"ntpd":{"timeservers_host":["0.opnsense.pool.ntp.org","192.0.2.123"],"timeservers_prefer":["192.0.2.123"],"kod":"on","noquery":"","interface":["lan"]}}"#,
    )
    .await;
    assert_eq!(saved["result"], "saved", "{saved}");
    let stored = std::fs::read_to_string(dir.join("config.xml")).unwrap();
    assert!(stored.contains("<timeservers>0.opnsense.pool.ntp.org 192.0.2.123</timeservers>"), "{stored}");
    // kod checked -> stored empty (removed); limited unchecked -> stored 1; query stored when noquery is off.
    assert!(!stored.contains("<kod>"), "{stored}");
    assert!(stored.contains("<limited>1</limited>"), "{stored}");
    assert!(stored.contains("<query>1</query>"), "{stored}");
    let get = send(&app, "GET", "/api/ntpd/settings/general", "").await;
    assert_eq!(get["ntpd"]["timeservers_ispool"][0], "0.opnsense.pool.ntp.org", "{get}");
    assert_eq!(get["ntpd"]["timeservers_prefer"][0], "192.0.2.123", "{get}");
    let gps = send(&app, "POST", "/api/ntpd/settings/gps", r#"{"gps":{"type":"Generic","initcmd":"hi"}}"#).await;
    assert_eq!(gps["result"], "saved", "{gps}");
    let gps = send(&app, "GET", "/api/ntpd/settings/gps", "").await;
    assert_eq!(gps["gps"]["initcmd"], "hi", "{gps}");
    // prefer is swapped on save: unchecked in the form means stored "on".
    assert_eq!(gps["gps"]["prefer"], "on", "{gps}");

    let refused = send(&app, "POST", "/api/opendns/settings/general", r#"{"opendns":{"enable":"yes","username":"","host":"not a host"}}"#).await;
    assert_eq!(refused["result"], "failed", "{refused}");
    let dns = send(&app, "POST", "/api/opendns/settings/general", r#"{"opendns":{"enable":"yes","username":"ada","password":"pw","host":"home"}}"#).await;
    assert_eq!(dns["result"], "saved", "{dns}");
    let stored = std::fs::read_to_string(dir.join("config.xml")).unwrap();
    assert!(stored.contains("<dnsserver>208.67.222.222</dnsserver>"), "{stored}");
    assert!(stored.contains("<dnsallowoverride>0</dnsallowoverride>"), "{stored}");
    let get = send(&app, "GET", "/api/opendns/settings/general", "").await;
    assert_eq!(get["opendns"]["enable"], true, "{get}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn ntpd_status_is_a_recordset_of_ntpq_servers() {
    let (socket, seen, thread) = fake_configd(|_| NTPD_STATUS, 2);
    let (app, dir) = app_with(socket);
    let status = send(&app, "POST", "/api/ntpd/service/status", r#"{"current":1,"rowCount":2}"#).await;
    assert_eq!(status["total"], 4, "{status}");
    assert_eq!(status["rowCount"], 2);
    assert_eq!(status["rows"][0]["status"], "__pool", "{status}");
    let gps = send(&app, "GET", "/api/ntpd/service/gps", "").await;
    assert!(gps.get("ntpq_servers").is_some(), "{gps}");
    thread.join().unwrap();
    assert_eq!(seen.lock().unwrap().as_slice(), ["ntpd status", "ntpd status"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn unbound_host_aliases_field_reflects_alias_rows() {
    let (app, dir) = app_with(no_socket());
    let host = send(
        &app,
        "POST",
        "/api/unbound/settings/add_host_override",
        r#"{"host":{"enabled":"1","hostname":"h","domain":"example.com","rr":"A","server":"192.0.2.1","aliases":"web.example.com,mail.other.org"}}"#,
    )
    .await;
    assert_eq!(host["result"], "saved", "{host}");
    let uuid = host["uuid"].as_str().unwrap().to_string();
    let aliases = send(&app, "POST", "/api/unbound/settings/search_host_alias", "{}").await;
    assert_eq!(aliases["total"], 2, "{aliases}");
    let search = send(&app, "POST", "/api/unbound/settings/search_host_override", "{}").await;
    assert_eq!(search["rows"][0]["aliases"], "web.example.com,mail.other.org", "{search}");
    // dropping one name from the field deletes that alias row
    let set = send(&app, "POST", &format!("/api/unbound/settings/set_host_override/{uuid}"), r#"{"host":{"aliases":"web.example.com"}}"#).await;
    assert_eq!(set["result"], "saved", "{set}");
    let aliases = send(&app, "POST", "/api/unbound/settings/search_host_alias", "{}").await;
    assert_eq!(aliases["total"], 1, "{aliases}");
    assert_eq!(aliases["rows"][0]["hostname"], "web", "{aliases}");
    assert_eq!(aliases["rows"][0]["domain"], "", "{aliases}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `ids query rules` with one installed rule (the shape `queryInstalledRules.py` prints).
const IDS_RULES: &str = r#"{"total_rows": 1, "parameters": {"limit": "9999", "offset": "0", "sort_by": "sid", "filter": ""}, "rows": [{"sid": 9900001, "msg": "agent-f3-test rule", "rev": "1", "gid": "1", "source": "agent-f3-test.rules", "enabled": true, "reference": "url,example.org/agent\ncve,2026-0001", "classtype": "misc-activity", "action": "alert", "status": "enabled", "matched_policy": null, "installed_action": "alert"}]}"#;

#[tokio::test]
async fn ids_rules_overlay_local_changes_and_toggle_writes_them() {
    let (socket, seen, thread) = fake_configd(|event| if event.contains("ids query rules") { IDS_RULES } else { "{}" }, 100);
    let (app, dir) = app_with(socket);
    let search = send(&app, "POST", "/api/ids/settings/search_installed_rules", r#"{"current":1,"rowCount":7,"searchPhrase":"agent"}"#).await;
    assert_eq!(search["total"], 1, "{search}");
    assert_eq!(search["rowCount"], 1, "{search}");
    assert_eq!(search["rows"][0]["sid"], 9900001, "{search}");
    assert_eq!(search["rows"][0]["action"], "alert", "{search}");
    let info = send(&app, "GET", "/api/ids/settings/get_rule_info/9900001", "").await;
    assert_eq!(info["reference_html"], r#"<small><a href="https://example.org/agent" target="_blank">example.org/agent</a></small><br/><small><a href="https://cve.mitre.org/cgi-bin/cvename.cgi?name=2026-0001" target="_blank">2026-0001</a></small><br/>"#, "{info}");
    // "drop" enables the rule with the drop action as a local override in config.xml.
    let dropped = send(&app, "POST", "/api/ids/settings/toggle_rule/9900001/drop", "{}").await;
    assert_eq!(dropped["result"], "saved", "{dropped}");
    let stored = std::fs::read_to_string(dir.join("config.xml")).unwrap();
    assert!(stored.contains("<sid>9900001</sid>") && stored.contains("<action>drop</action>"), "{stored}");
    let search = send(&app, "POST", "/api/ids/settings/search_installed_rules", r#"{"current":1,"rowCount":7}"#).await;
    assert_eq!(search["rows"][0]["action"], "drop", "{search}");
    assert_eq!(search["rows"][0]["enabled"], "1", "{search}");
    let off = send(&app, "POST", "/api/ids/settings/toggle_rule/9900001/0", "{}").await;
    assert_eq!(off["result"], "saved", "{off}");
    let search = send(&app, "POST", "/api/ids/settings/search_installed_rules", r#"{"current":1,"rowCount":7}"#).await;
    assert_eq!(search["rows"][0]["enabled"], "0", "{search}");
    assert_eq!(search["rows"][0]["action"], "drop", "{search}");
    // setRuleAction validates the changed override only (PHP's validate()), not e.g. general.interfaces.
    let set = send(&app, "POST", "/api/ids/settings/set_rule/9900001", r#"{"enabled":"1","action":"alert"}"#).await;
    assert_eq!(set["result"], "saved", "{set}");
    let search = send(&app, "POST", "/api/ids/settings/search_installed_rules", r#"{"current":1,"rowCount":7}"#).await;
    assert_eq!((search["rows"][0]["enabled"].as_str(), search["rows"][0]["action"].as_str()), (Some("1"), Some("alert")), "{search}");
    thread.join().unwrap();
    let events = seen.lock().unwrap().clone();
    // PHP: limit, offset, the search filter and the sort.
    assert!(events.iter().any(|event| event.contains("ids query rules") && event.contains("7") && event.contains("msg,source,sid/\"*agent\"") && event.contains("sid")), "{events:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `ids query alerts` with one eve.json alert (the shape `queryAlertLog.py` prints).
const IDS_ALERTS: &str = r#"{"filters": "", "total_rows": 1, "origin": "/var/log/suricata/eve.json", "rows": [{"timestamp": "2026-11-15T07:00:01.000000+0000", "flow_id": 1, "in_iface": "vtnet0", "event_type": "alert", "src_ip": "10.0.2.2", "src_port": 51234, "dest_ip": "10.0.2.15", "dest_port": 443, "proto": "TCP", "alert": "agent-f3-test rule", "alert_sid": 9900001, "alert_action": "allowed", "filepos": 0, "fileid": ""}]}"#;

#[tokio::test]
async fn ids_alerts_page_like_php() {
    let (socket, seen, thread) = fake_configd(|event| if event.contains("ids query alerts") { IDS_ALERTS } else { "{}" }, 100);
    let (app, dir) = app_with(socket);
    let alerts = send(&app, "POST", "/api/ids/service/query_alerts", r#"{"current":2,"rowCount":5,"searchPhrase":"agent","fileid":"3"}"#).await;
    assert_eq!(alerts["rowCount"], 1, "{alerts}");
    assert_eq!(alerts["total"], 1, "{alerts}");
    assert_eq!(alerts["current"], 2, "{alerts}");
    assert!(alerts.get("total_rows").is_none(), "{alerts}");
    assert_eq!(alerts["rows"][0]["alert_sid"], 9900001, "{alerts}");
    let info = send(&app, "GET", "/api/ids/service/get_alert_info/0/", "").await;
    assert_eq!(info["alert"], "agent-f3-test rule", "{info}");
    assert_eq!(send(&app, "GET", "/api/ids/service/query_alerts", "").await, serde_json::json!([]));
    thread.join().unwrap();
    let events = seen.lock().unwrap().clone();
    assert!(events.iter().any(|event| event.contains("ids query alerts") && event.contains("'5'") && event.contains("'5'") && event.contains("*agent*") && event.contains("'3'")), "{events:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

// Model-level performValidation() rules; expected replies captured from the 26.7 PHP API.
#[tokio::test]
async fn model_level_rules_reject_like_php() {
    let (app, dir) = app_with(no_socket());
    let cases: &[(&str, &str, Value)] = &[
        (
            "/api/dnsmasq/settings/add_host",
            r#"{"host":{"host":"agentc3","ip":"192.0.2.1,192.0.2.2","hwaddr":"00:11:22:33:44:55"}}"#,
            json!({"result": "failed", "validations": {"host.ip": "For IPv4 dhcp reservations, only a single address is allowed."}}),
        ),
        (
            "/api/dnsmasq/settings/add_option",
            r#"{"option":{"type":"match","option":"6","value":"dns.example"}}"#,
            json!({"result": "failed", "validations": {"option.set_tag": "When type is 'Match', a tag must be set.", "option.value": "Only IPv4 addresses are allowed for the selected DHCP option."}}),
        ),
        (
            "/api/dnsmasq/settings/add_range",
            r#"{"range":{"start_addr":"192.0.2.10"}}"#,
            json!({"result": "failed", "validations": {"range.end_addr": "End address may only be left empty for static ipv4 ranges."}}),
        ),
        (
            "/api/monit/settings/add_service",
            r#"{"service":{"name":"agentc3svc","type":"file"}}"#,
            json!({"result": "failed", "validations": {"service.path": "Path is mandatory."}}),
        ),
        (
            "/api/monit/settings/add_alert",
            r#"{"alert":{"recipient":"a@example.invalid","noton":"1","events":""}}"#,
            json!({"result": "failed", "validations": {"alert.noton": "At least one event should be selected when using an inverted selection.", "alert.events": "At least one event should be selected when using an inverted selection."}}),
        ),
        (
            "/api/dhcrelay/settings/add_dest",
            r#"{"destination":{"name":"agentc3","server":"192.0.2.1,2001:db8::1"}}"#,
            json!({"result": "failed", "validations": {"destination.server": "You cannot mix address families for destinations."}}),
        ),
        (
            "/api/unbound/settings/add_dnsbl",
            r#"{"blocklist":{"enabled":"0","source_nets":"10.0.0.0/24,fd00::/64","description":"agent-c3-test"}}"#,
            json!({"result": "failed", "validations": {"blocklist.source_nets": ["All offered networks should be equally sized to avoid overlaps.", "All offered networks should use the same IP protocol."]}}),
        ),
        (
            "/api/radvd/settings/add_entry",
            r#"{"entries":{"interface":"lan","Base6Interface":"lan","nat64prefix":"64:ff9b::/33","MaxRtrAdvInterval":"600","MinRtrAdvInterval":"500","AdvDefaultLifetime":"100"}}"#,
            json!({"result": "failed", "validations": {
                "entries.Base6Interface": "Constructor cannot be the same as interface.",
                "entries.nat64prefix": "Prefix size must be one of 32, 40, 48, 56, 64 or 96.",
                "entries.MinRtrAdvInterval": "Value cannot be greater than 450.",
                "entries.AdvDefaultLifetime": "Value must be between 600 and 9000 seconds."
            }}),
        ),
        (
            "/api/kea/dhcpv6/add_pd_pool",
            r#"{"pd_pool":{"prefix":"fd00:c3::1","prefix_len":"56","delegated_len":"48"}}"#,
            json!({"result": "failed", "validations": {
                "pd_pool.subnet": "A value is required.",
                "pd_pool.delegated_len": "Delegated length must be longer than or equal to prefix length",
                "pd_pool.prefix": "Invalid Pool boundaries, offered address is not the first address in the prefix."
            }}),
        ),
        (
            "/api/kea/dhcpv6/add_subnet",
            r#"{"subnet6":{"subnet":"fd00:c3::/64","interface":"lan"}}"#,
            json!({"result": "failed", "validations": {"subnet6.interface": "Interface is not selected in the general settings."}}),
        ),
    ];
    let before = std::fs::read(dir.join("config.xml")).unwrap();
    for (url, body, expected) in cases {
        let reply = send(&app, "POST", url, body).await;
        assert_eq!(&reply, expected, "{url}");
    }
    assert_eq!(std::fs::read(dir.join("config.xml")).unwrap(), before, "a rejected add wrote the config");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn monit_test_type_follows_the_condition() {
    let (app, dir) = app_with(no_socket());
    let added = send(&app, "POST", "/api/monit/settings/add_test", r#"{"test":{"name":"cpu","type":"Custom","condition":"cpu usage is greater than 99%","action":"alert"}}"#).await;
    assert_eq!(added["result"], "saved", "{added}");
    let uuid = added["uuid"].as_str().unwrap();
    let stored = send(&app, "GET", &format!("/api/monit/settings/get_test/{uuid}"), "").await;
    assert_eq!(stored["test"]["type"]["SystemResource"]["selected"], 1, "{stored}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn dns_port_check_asks_configd_service_list() {
    const SERVICES: &str = include_str!("../../../testdata/services/service-list.json");
    let (socket, seen, thread) = fake_configd(|_| SERVICES, 1);
    let (app, dir) = app_with(socket);
    // Unbound (enabled, port 53 in this config) holds 53: dnsmasq may not take it.
    let reply = send(&app, "POST", "/api/dnsmasq/settings/set", r#"{"dnsmasq":{"enable":"1","port":"53"}}"#).await;
    thread.join().unwrap();
    assert_eq!(reply, json!({"result": "failed", "validations": {"dnsmasq.port": "Unbound is currently using this port."}}));
    assert_eq!(seen.lock().unwrap().as_slice(), ["service list"]);
    // Unchanged enable/port: no service list, nothing to check.
    let unchanged = send(&app, "POST", "/api/dnsmasq/settings/set", r#"{"dnsmasq":{"port":""}}"#).await;
    assert_eq!(unchanged["result"], "saved", "{unchanged}");
    let _ = std::fs::remove_dir_all(&dir);
}
