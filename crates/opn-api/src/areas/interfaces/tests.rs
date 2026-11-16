//! Area tests: responses compared with bodies recorded from the stock 26.7
//! PHP API on the test VM (`testdata/interfaces/php/*.json`), configd answered
//! by `crate::tests::fake_configd` with output recorded on the same guest.

use serde_json::{json, Value};

use crate::tests::{fake_configd, send, uuid_nonce};
use crate::App;

const CONFIG: &str = r#"<?xml version="1.0"?>
<opnsense>
  <system><hostname>fw</hostname></system>
  <interfaces>
    <lan><enable>1</enable><if>vtnet0</if><ipaddr>192.168.1.1</ipaddr><subnet>24</subnet></lan>
    <lo0><internal_dynamic>1</internal_dynamic><descr>Loopback</descr><enable>1</enable><if>lo0</if><ipaddr>127.0.0.1</ipaddr><type>none</type><virtual>1</virtual></lo0>
  </interfaces>
  <OPNsense>
    <Hostwatch version="1.0.0"><general><enabled>1</enabled><promisc>0</promisc><verbose>0</verbose><skip_nets/><expire4_interval/><expire6_interval/><interface/></general></Hostwatch>
    <Interfaces>
      <loopbacks version="1.0.0"/>
      <neighbors version="1.0.0"/>
      <settings version="1.0.0"><disablechecksumoffloading>1</disablechecksumoffloading><disablesegmentationoffloading>1</disablesegmentationoffloading><disablelargereceiveoffloading>1</disablelargereceiveoffloading><disablevlanhwfilter>2</disablevlanhwfilter><disableipv6>0</disableipv6><dhcp6_norelease>0</dhcp6_norelease><dhcp6_debug>0</dhcp6_debug><dhcp6_duid/><dhcp6_ratimeout>10</dhcp6_ratimeout></settings>
      <vxlans version="1.0.2"/>
    </Interfaces>
  </OPNsense>
  <bridges version="1.0.0"/>
  <gifs version="1.0.0"/>
  <gres version="1.0.0"/>
  <laggs version="1.0.0"/>
  <virtualip version="1.0.1"/>
  <vlans version="1.0.0"/>
</opnsense>
"#;

fn guest_configd(event: &str) -> &'static str {
    match event {
        "interface list ifconfig" => include_str!("../../../testdata/interfaces/ifconfig.json"),
        "interface list assign-opts" => include_str!("../../../testdata/interfaces/assign-opts.json"),
        "interface list arp json" => include_str!("../../../testdata/interfaces/arp.json"),
        "interface show interfaces" => include_str!("../../../testdata/interfaces/netstat-interfaces.json"),
        "interface vlan configure" => "OK\n",
        "interface gif configure" => "OK\n",
        _ if event.starts_with("interface settings gen_duid") => r#"{"llt":"00:01","current":""}"#,
        _ => "",
    }
}

fn setup(expect: usize) -> (App, std::path::PathBuf, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    let dir = std::env::temp_dir().join(format!("opn-ifc-{}", uuid_nonce()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("config.xml");
    std::fs::write(&config, CONFIG).unwrap();
    let (socket, seen, _thread) = fake_configd(guest_configd, expect);
    let model = opn_model::Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap();
    (App::with_socket(config.clone(), model, socket), config, seen)
}

fn php(name: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("testdata/interfaces/php/{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[tokio::test]
async fn get_item_matches_php_for_every_device() {
    let (app, _, _) = setup(4);
    for (controller, file) in [
        ("vlan_settings", "get_vlan"),
        ("bridge_settings", "get_bridge"),
        ("gif_settings", "get_gif"),
        ("gre_settings", "get_gre"),
        ("lagg_settings", "get_lagg"),
        ("loopback_settings", "get_loopback"),
        ("vxlan_settings", "get_vxlan"),
        ("neighbor_settings", "get_neighbor"),
        ("vip_settings", "get_vip"),
    ] {
        let body = send(&app, "GET", &format!("/api/interfaces/{controller}/get_item"), "").await;
        assert_eq!(body, php(file), "{controller}");
    }
    let options = send(&app, "GET", "/api/interfaces/gif_settings/get_if_options", "").await;
    assert_eq!(options, php("gif_ifopts"));
}

#[tokio::test]
async fn validations_match_php() {
    let (app, config, _) = setup(4);
    let before = std::fs::read(&config).unwrap();
    let bogus = send(&app, "POST", "/api/interfaces/vlan_settings/add_item", r#"{"vlan":{"if":"bogus","tag":"99999","pcp":"9","descr":"agent-interfaces-test"}}"#).await;
    assert_eq!(bogus, json!({"result":"failed","validations":{"vlan.tag":"Invalid integer value.","vlan.if":"Option [] not in list.","vlan.pcp":"Option [] not in list."}}));
    let empty = send(&app, "POST", "/api/interfaces/vlan_settings/add_item", r#"{"vlan":{}}"#).await;
    assert_eq!(empty, json!({"result":"failed","validations":{"vlan.tag":"A value is required.","vlan.if":["A value is required.","VLAN can not be assigned to itself."],"vlan.vlanif":"VLAN can not be assigned to itself."}}));
    let vip = send(&app, "POST", "/api/interfaces/vip_settings/add_item", r#"{"vip":{"network":"1.2.3","interface":"x","mode":"carp"}}"#).await;
    assert_eq!(vip, json!({"result":"failed","validations":{"vip.interface":"Option [] not in list.","vip.password":"You must specify a CARP password that is shared between the two VHID members.","vip.vhid":"A VHID must be selected for this CARP VIP.","vip.network":["A valid network address is required."]}}));
    let gif = send(&app, "POST", "/api/interfaces/gif_settings/add_item", r#"{"gif":{"local-addr":"zz"}}"#).await;
    assert_eq!(gif, json!({"result":"failed","validations":{"gif.local-addr":"A valid network address is required."}}));
    let hostwatch = send(&app, "POST", "/api/hostdiscovery/settings/set", r#"{"hostdiscovery":{"general":{"interface":"zz,lan","skip_nets":"x","expire4_interval":"5"}}}"#).await;
    assert_eq!(hostwatch, json!({"result":"failed","validations":{"hostdiscovery.general.skip_nets":"Please specify a valid network segment or IP address.","hostdiscovery.general.expire4_interval":"Invalid integer value.","hostdiscovery.general.interface":"Option [zz] not in list."}}));
    assert_eq!(std::fs::read(&config).unwrap(), before, "refused writes leave config.xml alone");
}

#[tokio::test]
async fn vlan_add_search_set_delete_round_trip() {
    let (app, config, seen) = setup(6);
    let added = send(&app, "POST", "/api/interfaces/vlan_settings/add_item", r#"{"vlan":{"if":"vtnet0","tag":"42","pcp":"0","proto":"","descr":"agent-interfaces-test","vlanif":""}}"#).await;
    assert_eq!(added["result"], "saved", "{added}");
    let uuid = added["uuid"].as_str().unwrap().to_string();
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(text.contains("<vlanif>vlan01</vlanif>") && text.contains("<tag>42</tag>"), "{text}");
    let found = send(&app, "POST", "/api/interfaces/vlan_settings/search_item", r#"{"current":1,"rowCount":7,"searchPhrase":"agent"}"#).await;
    assert_eq!(found["total"], 1);
    assert_eq!(found["rows"][0]["vlanif"], "vlan01");
    assert_eq!(found["rows"][0]["%if"], "vtnet0 (52:54:00:12:34:56) [LAN]");
    assert_eq!(found["rows"][0]["%pcp"], "Best Effort (0, default)");
    let set = send(&app, "POST", &format!("/api/interfaces/vlan_settings/set_item/{uuid}"), r#"{"vlan":{"if":"vtnet0","tag":"43","pcp":"0","proto":"","descr":"agent-interfaces-test","vlanif":""}}"#).await;
    assert_eq!(set, json!({"result": "saved"}));
    let deleted = send(&app, "POST", &format!("/api/interfaces/vlan_settings/del_item/{uuid}"), "{}").await;
    assert_eq!(deleted, json!({"result": "deleted"}));
    assert!(!std::fs::read_to_string(&config).unwrap().contains("vlan01"));
    let applied = send(&app, "POST", "/api/interfaces/vlan_settings/reconfigure", "{}").await;
    assert_eq!(applied, json!({"status": "ok"}));
    assert!(seen.lock().unwrap().iter().any(|event| event == "interface vlan configure"));
}

#[tokio::test]
async fn assigned_vlan_cannot_be_deleted() {
    let (app, config, _) = setup(4);
    let text = CONFIG
        .replace("<vlans version=\"1.0.0\"/>", "<vlans version=\"1.0.0\"><vlan uuid=\"7a1f0c33-0f4b-4b52-9b51-6c1d1c1e2f01\"><if>vtnet0</if><tag>5</tag><pcp>0</pcp><proto/><descr/><vlanif>vlan05</vlanif></vlan></vlans>")
        .replace("</lo0>", "</lo0><opt1><if>vlan05</if></opt1>");
    std::fs::write(&config, text).unwrap();
    let body = send(&app, "POST", "/api/interfaces/vlan_settings/del_item/7a1f0c33-0f4b-4b52-9b51-6c1d1c1e2f01", "{}").await;
    assert_eq!(body, json!({"errorMessage": "This VLAN cannot be deleted because it is assigned as an interface.", "errorTitle": ""}));
}

#[tokio::test]
async fn settings_and_hostwatch_get_match_php() {
    let (app, _, _) = setup(4);
    let settings = send(&app, "GET", "/api/interfaces/settings/get", "").await;
    assert_eq!(settings["settings"], php("settings_get")["settings"]);
    assert_eq!(settings["duids"]["llt"], "00:01");
    let hostwatch = send(&app, "GET", "/api/hostdiscovery/settings/get", "").await;
    assert_eq!(hostwatch, php("hd_get"));
}

#[tokio::test]
async fn arp_and_interface_names_are_live() {
    let (app, _, seen) = setup(4);
    let names = send(&app, "GET", "/api/diagnostics/interface/get_interface_names", "").await;
    assert_eq!(names, json!({"vtnet0": "LAN", "lo0": "Loopback"}));
    let arp = send(&app, "POST", "/api/diagnostics/interface/search_arp", r#"{"current":1,"rowCount":7,"searchPhrase":""}"#).await;
    assert!(arp["total"].as_u64().unwrap() >= 1, "{arp}");
    assert_eq!(arp["rows"][0]["intf_description"], "LAN");
    let stats = send(&app, "GET", "/api/diagnostics/interface/get_interface_statistics", "").await;
    assert!(stats["statistics"].as_object().unwrap().keys().any(|key| key.starts_with("[LAN] (vtnet0)")), "{stats}");
    assert!(seen.lock().unwrap().iter().any(|event| event == "interface list arp json"));
}

#[tokio::test]
async fn assignments_match_php_and_queue_device_changes() {
    let (app, config, _) = setup(8);
    let listed = send(&app, "POST", "/api/interfaces/assignment/search_item", r#"{"current":1,"rowCount":-1}"#).await;
    assert_eq!(listed, php("assign_search"));
    let blank = send(&app, "GET", "/api/interfaces/assignment/get_item", "").await;
    let reference = php("assign_get");
    assert_eq!(blank["interface"]["if"]["vtnet0"], reference["interface"]["if"]["vtnet0"]);
    assert_eq!(blank["interface"]["lock"], "1");
    let taken = send(&app, "POST", "/api/interfaces/assignment/add_item", r#"{"interface":{"descr":"agent-interfaces-test","if":"vtnet0","lock":"0"}}"#).await;
    assert_eq!(taken, json!({"result": "failed", "validations": {"interface.if": "Can not assign a device to more interfaces."}}));
    let added = send(&app, "POST", "/api/interfaces/assignment/add_item", r#"{"interface":{"descr":"agent-interfaces-test","if":"ovpns1","lock":"0"}}"#).await;
    assert_eq!(added["result"], "saved", "{added}");
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(text.contains("<opt1>") && text.contains("<if>ovpns1</if>"), "{text}");
    let locked = send(&app, "POST", "/api/interfaces/assignment/set_item/opt1", r#"{"interface":{"descr":"agent-interfaces-test","if":"ovpns1","lock":"1"}}"#).await;
    assert_eq!(locked, json!({"result": "saved"}));
    let refused = send(&app, "POST", "/api/interfaces/assignment/del_item/opt1", "{}").await;
    assert_eq!(refused, json!({"errorMessage": "Interface locked, unset lock first before removal", "errorTitle": "locked"}));
}

#[tokio::test]
async fn ppp_links_follow_the_legacy_edit_page() {
    let (app, config, _) = setup(4);
    let before = std::fs::read(&config).unwrap();
    let missing = send(&app, "POST", "/api/interfaces/ppp_settings/set_item", r#"{"ppp":{"type":"pppoe","ptpid":"0","ports":["vtnet0"]}}"#).await;
    assert_eq!(missing, json!({"result": "failed", "input_errors": ["The field Username is required.", "The field Password is required."]}));
    assert_eq!(std::fs::read(&config).unwrap(), before);
    let saved = send(
        &app,
        "POST",
        "/api/interfaces/ppp_settings/set_item",
        r#"{"ppp":{"type":"pppoe","ptpid":"0","ports":["vtnet0"],"username":"agent-interfaces-test","password":"secret-pass","descr":"agent-interfaces-test"}}"#,
    )
    .await;
    assert_eq!(saved, json!({"result": "saved"}));
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(text.contains("<if>pppoe0</if>") && text.contains("<password>c2VjcmV0LXBhc3M=</password>"), "{text}");
    let listed = send(&app, "GET", "/api/interfaces/ppp_settings/search_item", "").await;
    assert_eq!(listed["rows"][0]["if"], "pppoe0");
    let edit = send(&app, "GET", "/api/interfaces/ppp_settings/get_item/0", "").await;
    assert_eq!(edit["ppp"]["password"], "secret-pass");
    assert_eq!(edit["ppp"]["ports"], json!(["vtnet0"]));
    let fresh = send(&app, "GET", "/api/interfaces/ppp_settings/get_item", "").await;
    assert_eq!(fresh["ppp"]["ptpid"], "1", "next free ptpid");
    let deleted = send(&app, "POST", "/api/interfaces/ppp_settings/del_item/0", "{}").await;
    assert_eq!(deleted, json!({"result": "deleted"}));
    assert!(!std::fs::read_to_string(&config).unwrap().contains("pppoe0"));
}

#[tokio::test]
async fn ping_job_is_queued_with_its_settings() {
    let (app, _, _) = setup(4);
    let blank = send(&app, "GET", "/api/diagnostics/ping/get", "").await;
    assert_eq!(blank["ping"]["settings"]["fam"]["ip"]["selected"], 1, "{blank}");
    let bad = send(&app, "POST", "/api/diagnostics/ping/set", r#"{"ping":{"settings":{"hostname":"bad host!"}}}"#).await;
    assert_eq!(bad["result"], "failed", "{bad}");
    assert!(bad["validations"]["ping.settings.hostname"].is_string(), "{bad}");
    let ok = send(&app, "POST", "/api/diagnostics/ping/set", r#"{"ping":{"settings":{"hostname":"127.0.0.1","fam":"ip","description":"agent-interfaces-test"}}}"#).await;
    assert_eq!(ok["result"], "ok", "{ok}");
    let uuid = ok["uuid"].as_str().unwrap();
    let job = std::fs::read_to_string(std::env::temp_dir().join("opn-interfaces-ping").join(format!("{uuid}.json"))).unwrap();
    let job: Value = serde_json::from_str(&job).unwrap();
    assert_eq!(job["hostname"], "127.0.0.1");
    assert_eq!(job["fam"], "ip");
}

fn assign_apply_configd(event: &str) -> &'static str {
    match event {
        "interface apply" => "OK\n",
        "filter reload skip_alias" => "OK\n",
        _ => guest_configd(event),
    }
}

/// Assignments: Apply (`AssignmentController::reconfigureAction`) proven against
/// a stand-in configd (it reconfigures every interface on the guest, LAN
/// included): `interface apply` first, the queued relink/delete only when it
/// answers OK (with `cleanRules`), then `filter reload skip_alias`.
#[tokio::test]
async fn assignment_apply_runs_interface_apply_then_the_queue_and_filter_reload() {
    let dir = std::env::temp_dir().join(format!("opn-ifc-assign-{}", uuid_nonce()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("config.xml");
    let extra = "<opt1><descr>agent_c2_relink</descr><if>ovpnc2</if><enable>1</enable></opt1><opt2><descr>agent_c2_drop</descr><if>ovpnc9</if></opt2>";
    let rules = "<filter><rule><interface>opt2</interface><descr>only-opt2</descr></rule><rule><interface>lan,opt2</interface><descr>both</descr></rule><rule><interface>lan</interface><descr>lan</descr></rule></filter>";
    std::fs::write(&config, CONFIG.replace("</interfaces>", &format!("{extra}</interfaces>")).replace("<bridges", &format!("{rules}<bridges"))).unwrap();
    let model = || opn_model::Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap();
    // configd refusing `interface apply`: nothing is applied, no filter reload.
    let (socket, seen, _thread) = fake_configd(guest_configd, 8);
    let refusing = App::with_socket(config.clone(), model(), socket);
    assert_eq!(send(&refusing, "GET", "/api/interfaces/assignment/reconfigure", "").await, json!({"status": "failed"}));
    let relinked = send(&refusing, "POST", "/api/interfaces/assignment/set_item/opt1", r#"{"interface":{"descr":"agent_c2_relink","if":"ovpns1","lock":"0"}}"#).await;
    assert_eq!(relinked, json!({"result": "saved"}));
    let dropped = send(&refusing, "POST", "/api/interfaces/assignment/del_item/opt2", "{}").await;
    assert_eq!(dropped["result"], "deleted", "{dropped}");
    let before = std::fs::read_to_string(&config).unwrap();
    assert!(before.contains("<if>ovpnc2</if>") && before.contains("<opt2>"), "device change and removal are queued, not written");
    assert_eq!(send(&refusing, "POST", "/api/interfaces/assignment/reconfigure", "{}").await, json!({"status": "failed"}));
    assert_eq!(std::fs::read_to_string(&config).unwrap(), before);
    assert!(!seen.lock().unwrap().iter().any(|event| event.starts_with("filter")));
    // configd answering OK: the queue is applied, then the filter is reloaded.
    let (socket, seen, _thread) = fake_configd(assign_apply_configd, 2);
    let applying = App::with_socket(config.clone(), model(), socket);
    assert_eq!(send(&applying, "POST", "/api/interfaces/assignment/reconfigure", "{}").await, json!({"status": "ok"}));
    assert_eq!(*seen.lock().unwrap(), ["interface apply", "filter reload skip_alias"]);
    let after = opn_model::Document::parse(&std::fs::read_to_string(&config).unwrap()).unwrap();
    let interfaces = after.root.child("interfaces").unwrap();
    assert_eq!(interfaces.child("opt1").unwrap().child("if").unwrap().text(), "ovpns1");
    assert!(interfaces.child("opt2").is_none() && interfaces.child("lan").is_some());
    let kept: Vec<(String, String)> =
        after.root.child("filter").unwrap().children_named("rule").map(|rule| (rule.child("descr").unwrap().text(), rule.child("interface").unwrap().text())).collect();
    assert_eq!(kept, [("both".to_string(), "lan".to_string()), ("lan".to_string(), "lan".to_string())]);
}
