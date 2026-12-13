//! The slow reads behind the read cache: a read request serves configd's answer to an
//! allowlisted, read-only action from the cache; the next read after a write through ferrowall
//! shows the box as it is, and so does any read once the answer is 5 s old. A write request,
//! and any action off the list, always asks configd.

use std::sync::{Arc, Mutex};

use ferrowall_api::mvc::router::{Call, Reply};
use serde_json::json;

use crate::lab::{basic, lab_with, send, Lab};

/// A read whose answer depends on what configd answers to the actions starting `action`.
struct Read {
    method: &'static str,
    uri: &'static str,
    body: &'static str,
    action: &'static str,
}

/// configd's answer to the actions starting `action`, as the test sets it.
fn answering(lab: &Lab, action: &'static str) -> Arc<Mutex<String>> {
    let answer = Arc::new(Mutex::new(String::new()));
    let given = Arc::clone(&answer);
    lab.configd.handle(move |sent| {
        sent.starts_with(action)
            .then(|| given.lock().unwrap().clone())
    });
    answer
}

async fn body(lab: &Lab, read: &Read) -> String {
    let mut headers = vec![("authorization", basic(&lab.root_key))];
    if !read.body.is_empty() {
        headers.push(("content-type", "application/json".into()));
    }
    let answer = send(&lab.router, read.method, read.uri, &headers, read.body).await;
    assert_eq!(
        answer.status, 200,
        "{} {}: {answer:?}",
        read.method, read.uri
    );
    answer.body
}

/// The body `read` gets with configd answering `answer`, in a lab of its own.
async fn fresh(read: &Read, answer: &str) -> String {
    fresh_in(read, answer, |_| {}).await
}

/// [`fresh`] in a lab `setup` has prepared.
async fn fresh_in(read: &Read, answer: &str, setup: fn(&Lab)) -> String {
    let lab = lab_with(&[]);
    setup(&lab);
    *answering(&lab, read.action).lock().unwrap() = answer.to_string();
    body(&lab, read).await
}

/// An action through ferrowall: a service restart, which empties the read cache.
async fn write(lab: &Lab) {
    let answer = send(
        &lab.router,
        "POST",
        "/api/core/service/restart/ntpd",
        &[("authorization", basic(&lab.root_key))],
        "",
    )
    .await;
    assert_eq!(answer.status, 200, "{answer:?}");
}

/// `read` with configd answering each of `answers` in turn: the first is kept while configd's
/// answer changes, the second shows after a write, the third once the clock is 5 s on.
async fn shows_changes(read: Read, answers: [&str; 3]) {
    shows_changes_in(read, answers, |_| {}).await;
}

/// [`shows_changes`] in labs `setup` has prepared.
async fn shows_changes_in(read: Read, answers: [&str; 3], setup: fn(&Lab)) {
    let mut expected = Vec::new();
    for answer in answers {
        expected.push(fresh_in(&read, answer, setup).await);
    }
    assert_ne!(
        expected[0], expected[1],
        "{}: the answers must show",
        read.uri
    );
    assert_ne!(
        expected[1], expected[2],
        "{}: the answers must show",
        read.uri
    );

    let lab = lab_with(&[]);
    setup(&lab);
    let answer = answering(&lab, read.action);
    *answer.lock().unwrap() = answers[0].to_string();
    assert_eq!(body(&lab, &read).await, expected[0], "{}", read.uri);
    *answer.lock().unwrap() = answers[1].to_string();
    lab.advance(2000);
    assert_eq!(
        body(&lab, &read).await,
        expected[0],
        "{}: kept within 5 s",
        read.uri
    );

    write(&lab).await;
    assert_eq!(
        body(&lab, &read).await,
        expected[1],
        "{}: after a write",
        read.uri
    );

    *answer.lock().unwrap() = answers[2].to_string();
    lab.advance(5000);
    assert_eq!(
        body(&lab, &read).await,
        expected[2],
        "{}: never older than 5 s",
        read.uri
    );
}

/// Family A: `<svc> status` in `MutableServiceController::status`, the code every service
/// controller's status shares (captiveportal, ipsec, unbound, kea, hostdiscovery, radvd,
/// dnsmasq, ids, monit, syslog). Radvd's is always enabled, so all three statuses show.
#[tokio::test]
async fn a_service_status_shows_changes() {
    shows_changes(
        Read {
            method: "POST",
            uri: "/api/radvd/service/status",
            body: "",
            action: "'radvd' status",
        },
        [
            "radvd is running as pid 1.",
            "radvd is not running.",
            "nothing",
        ],
    )
    .await;
}

/// Families B and C: a model's populate actions, asked through `with_context`'s backend.
/// The Filter model's gateways (filter and source NAT `list_categories`, `source_nat/get`,
/// `one_to_one/search_rule`, `filter/search_rule`) and every other model loaded in a read
/// (initial setup's locales and time zones, the tunables' sysctl walk) go the same way.
#[tokio::test]
async fn a_models_populated_options_show_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/firewall/filter/get_rule",
            body: "",
            action: "interface gateways list",
        },
        [
            r#"{"GWA":"GWA - 10.0.0.1"}"#,
            r#"{"GWB":"GWB - 10.0.0.2"}"#,
            r#"{"GWC":"GWC - 10.0.0.3"}"#,
        ],
    )
    .await;
}

/// Family C, a field's own options: the assignments' device list (`interface list
/// assign-opts`).
#[tokio::test]
async fn the_assignable_devices_show_changes() {
    shows_changes(
        Read {
            method: "POST",
            uri: "/api/interfaces/assignment/search_item",
            body: "{}",
            action: "interface list assign-opts",
        },
        [
            r#"{"vtnet0":{"value":"vtnet0 (A)","optgroup":"Hardware","data":{"icon":"fa a"}}}"#,
            r#"{"vtnet0":{"value":"vtnet0 (B)","optgroup":"Hardware","data":{"icon":"fa b"}}}"#,
            r#"{"vtnet0":{"value":"vtnet0 (C)","optgroup":"Hardware","data":{"icon":"fa c"}}}"#,
        ],
    )
    .await;
}

/// Family D: `interface list ifconfig` (also asked by `search_gateway` and the Dnsmasq
/// leases) on `interfaces_info`.
#[tokio::test]
async fn the_interfaces_show_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/interfaces/overview/interfaces_info",
            body: "",
            action: "interface list ifconfig",
        },
        [
            r#"{"lo0":{"flags":["up"],"mtu":"16384","macaddr":"00:00:00:00:00:01"}}"#,
            r#"{"lo0":{"flags":["up"],"mtu":"16384","macaddr":"00:00:00:00:00:02"}}"#,
            r#"{"lo0":{"flags":["up"],"mtu":"16384","macaddr":"00:00:00:00:00:03"}}"#,
        ],
    )
    .await;
}

/// Kea's DHCPv4 leases (`kea list leases4`); the DHCPv6 ones share the code.
#[tokio::test]
async fn the_kea_leases_show_changes() {
    shows_changes(
        Read {
            method: "POST",
            uri: "/api/kea/leases4/search",
            body: "{}",
            action: "kea list leases4",
        },
        [
            r#"{"records":[{"address":"10.0.0.1","if":"vtnet0"}]}"#,
            r#"{"records":[{"address":"10.0.0.2","if":"vtnet0"}]}"#,
            r#"{"records":[{"address":"10.0.0.3","if":"vtnet0"}]}"#,
        ],
    )
    .await;
}

/// Dnsmasq's leases (`dnsmasq list leases`).
#[tokio::test]
async fn the_dnsmasq_leases_show_changes() {
    shows_changes(
        Read {
            method: "POST",
            uri: "/api/dnsmasq/leases/search",
            body: "{}",
            action: "dnsmasq list leases",
        },
        [
            r#"{"records":[{"address":"10.0.0.1","hwaddr":"00:00:00:00:00:01"}]}"#,
            r#"{"records":[{"address":"10.0.0.2","hwaddr":"00:00:00:00:00:02"}]}"#,
            r#"{"records":[{"address":"10.0.0.3","hwaddr":"00:00:00:00:00:03"}]}"#,
        ],
    )
    .await;
}

/// Family E: a log page (`system diag log`), core/configd and core/audit alike.
#[tokio::test]
async fn a_log_shows_changes() {
    shows_changes(
        Read {
            method: "POST",
            uri: "/api/diagnostics/log/core/audit",
            body: r#"{"current":1,"rowCount":20,"searchPhrase":""}"#,
            action: "system diag log",
        },
        [
            r#"{"total_rows":1,"rows":[{"line":"a"}]}"#,
            r#"{"total_rows":1,"rows":[{"line":"b"}]}"#,
            r#"{"total_rows":1,"rows":[{"line":"c"}]}"#,
        ],
    )
    .await;
}

/// Family F: Unbound's rolling statistics (`unbound qstats rolling`; the per-client
/// `clients` read shares the code).
#[tokio::test]
async fn the_unbound_rolling_statistics_show_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/unbound/overview/rolling/24",
            body: "",
            action: "unbound qstats rolling",
        },
        [r#"{"a":1}"#, r#"{"b":2}"#, r#"{"c":3}"#],
    )
    .await;
}

/// Family F: Unbound's totals (`unbound qstats totals`).
#[tokio::test]
async fn the_unbound_totals_show_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/unbound/overview/totals/10",
            body: "",
            action: "unbound qstats totals",
        },
        [
            r#"{"total":1,"blocked":{"total":0}}"#,
            r#"{"total":2,"blocked":{"total":0}}"#,
            r#"{"total":3,"blocked":{"total":0}}"#,
        ],
    )
    .await;
}

/// Family G: the services (`service list`), GET and POST alike.
#[tokio::test]
async fn the_services_show_changes() {
    shows_changes(
        Read {
            method: "POST",
            uri: "/api/core/service/search",
            body: r#"{"current":1,"rowCount":-1,"sort":{}}"#,
            action: "service list",
        },
        [
            r#"[{"name":"ntpd","description":"Ntpd","status":"ntpd is running."}]"#,
            r#"[{"name":"ntpd","description":"Ntpd","status":"ntpd is not running."}]"#,
            r#"[{"name":"cron","description":"Cron","status":"cron is running."}]"#,
        ],
    )
    .await;
}

/// The top talkers (`interface show top`).
#[tokio::test]
async fn the_top_talkers_show_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/diagnostics/traffic/top/lan",
            body: "",
            action: "interface show top",
        },
        [
            r#"{"vtnet0":{"records":[{"address":"10.0.0.1"}]}}"#,
            r#"{"vtnet0":{"records":[{"address":"10.0.0.2"}]}}"#,
            r#"{"vtnet0":{"records":[{"address":"10.0.0.3"}]}}"#,
        ],
    )
    .await;
}

/// The activity (`system diag activity json`).
#[tokio::test]
async fn the_activity_shows_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/diagnostics/activity/get_activity",
            body: "",
            action: "system diag activity json",
        },
        [
            r#"{"headers":["a"],"details":[]}"#,
            r#"{"headers":["b"],"details":[]}"#,
            r#"{"headers":["c"],"details":[]}"#,
        ],
    )
    .await;
}

/// The firewall's live log (`filter read log`).
#[tokio::test]
async fn the_firewall_log_shows_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/diagnostics/firewall/log/",
            body: "",
            action: "filter read log",
        },
        [
            r#"[{"rid":"a","digest":"1"}]"#,
            r#"[{"rid":"b","digest":"2"}]"#,
            r#"[{"rid":"c","digest":"3"}]"#,
        ],
    )
    .await;
}

/// The live log's polls (`filter read log '<limit>' '<digest>'`, the entries after the
/// newest one shown) always reach configd: a quiet log keeps its digest, and a kept empty
/// answer would hold the next entries back for seconds.
#[tokio::test]
async fn the_live_logs_polls_are_never_cached() {
    let lab = lab_with(&[]);
    let answer = answering(&lab, "filter read log");
    let poll = Read {
        method: "GET",
        uri: "/api/diagnostics/firewall/log/?digest=a1b2c3&limit=1000",
        body: "",
        action: "filter read log",
    };
    *answer.lock().unwrap() = "[]".into();
    assert_eq!(body(&lab, &poll).await, "[]");
    *answer.lock().unwrap() = r#"[{"rid":"b","digest":"d4e5f6"}]"#.into();
    lab.advance(1000);
    assert_eq!(
        body(&lab, &poll).await,
        r#"[{"rid":"b","digest":"d4e5f6"}]"#
    );
    let polls = lab
        .configd
        .sent()
        .iter()
        .filter(|sent| *sent == "filter read log '1000' 'a1b2c3'")
        .count();
    assert_eq!(polls, 2);
}

/// The firewall's statistics, counted from `filter read log 5000`.
#[tokio::test]
async fn the_firewall_statistics_show_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/diagnostics/firewall/stats",
            body: "",
            action: "filter read log",
        },
        [
            r#"[{"interface":"lo0"}]"#,
            r#"[{"interface":"lo0"},{"interface":"lo0"}]"#,
            r#"[{"interface":"lo0"},{"interface":"lo0"},{"interface":"lo0"}]"#,
        ],
    )
    .await;
}

/// pftop (`filter diag top`).
#[tokio::test]
async fn pftop_shows_changes() {
    shows_changes(
        Read {
            method: "POST",
            uri: "/api/diagnostics/firewall/query_pf_top",
            body: r#"{"current":1,"rowCount":10}"#,
            action: "filter diag top",
        },
        [
            r#"{"details":[{"label":"a","rule":"1"}],"total_entries":1}"#,
            r#"{"details":[{"label":"b","rule":"1"}],"total_entries":1}"#,
            r#"{"details":[{"label":"c","rule":"1"}],"total_entries":1}"#,
        ],
    )
    .await;
}

/// The states (`filter list states`).
#[tokio::test]
async fn the_states_show_changes() {
    shows_changes(
        Read {
            method: "POST",
            uri: "/api/diagnostics/firewall/query_states",
            body: r#"{"current":1,"rowCount":10}"#,
            action: "filter list states",
        },
        [
            r#"{"details":[{"label":"a","iface":"lo0"}],"total_entries":1,"total":1}"#,
            r#"{"details":[{"label":"b","iface":"lo0"}],"total_entries":1,"total":1}"#,
            r#"{"details":[{"label":"c","iface":"lo0"}],"total_entries":1,"total":1}"#,
        ],
    )
    .await;
}

/// The rules' ids, for the states and pftop pages (`filter list rule_ids`).
#[tokio::test]
async fn the_rule_ids_show_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/diagnostics/firewall/list_rule_ids",
            body: "",
            action: "filter list rule_ids",
        },
        [
            r#"{"a":"rule a"}"#,
            r#"{"b":"rule b"}"#,
            r#"{"c":"rule c"}"#,
        ],
    )
    .await;
}

/// The health graphs' list (`health list`).
#[tokio::test]
async fn the_health_list_shows_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/diagnostics/systemhealth/get_rrd_list",
            body: "",
            action: "health list",
        },
        [
            r#"{"system-a":{"topic":"system","itemName":"a","filename":"system-a.rrd"}}"#,
            r#"{"system-b":{"topic":"system","itemName":"b","filename":"system-b.rrd"}}"#,
            r#"{"system-c":{"topic":"system","itemName":"c","filename":"system-c.rrd"}}"#,
        ],
    )
    .await;
}

/// A health graph's data (`health fetch` of the report's file).
#[tokio::test]
async fn a_health_graph_shows_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/diagnostics/systemhealth/get_system_health/system-a/0",
            body: "",
            action: "health fetch",
        },
        [
            r#"{"sets":[{"ds":[{"key":"a","values":[[0,1]]}],"step_size":60}]}"#,
            r#"{"sets":[{"ds":[{"key":"b","values":[[0,2]]}],"step_size":60}]}"#,
            r#"{"sets":[{"ds":[{"key":"c","values":[[0,3]]}],"step_size":60}]}"#,
        ],
    )
    .await;
}

/// The system information widget's OpenSSL version (`system openssl version`).
#[tokio::test]
async fn the_openssl_version_shows_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/diagnostics/system/system_information",
            body: "",
            action: "system openssl version",
        },
        [
            "OpenSSL 3.0.1 14 Dec 2021",
            "OpenSSL 3.0.2 15 Mar 2022",
            "OpenSSL 3.0.3 3 May 2022",
        ],
    )
    .await;
}

/// The DHCP relays' statuses (`service list 'dhcrelay'`), over the DHCP lab's two relays.
#[tokio::test]
async fn the_relay_statuses_show_changes() {
    shows_changes_in(
        Read {
            method: "POST",
            uri: "/api/dhcrelay/settings/search_relay",
            body: r#"{"current":1,"rowCount":-1,"sort":{},"searchPhrase":""}"#,
            action: "service list 'dhcrelay'",
        },
        [
            r#"[{"id":"178f70ba-2fc6-45db-979f-c8f79b72a13c","status":"dhcrelay is running."}]"#,
            r#"[{"id":"178f70ba-2fc6-45db-979f-c8f79b72a13c","status":"dhcrelay is not running."}]"#,
            "[]",
        ],
        crate::lab::with_dhcp_lab,
    )
    .await;
}

/// The tunables' system values (`system sysctl gather`), which fill in a default's value and
/// description where OPNsense's defaults leave them out.
#[tokio::test]
async fn the_tunables_system_values_show_changes() {
    fn defaults(lab: &Lab) {
        lab.configd
            .answer("system sysctl defaults", r#"{"kern.lab":{"default":"1"}}"#);
    }
    shows_changes_in(
        Read {
            method: "POST",
            uri: "/api/core/tunables/search_item",
            body: r#"{"current":1,"rowCount":-1,"sort":{},"searchPhrase":"kern.lab"}"#,
            action: "system sysctl gather",
        },
        [
            r#"{"kern.lab":{"name":"kern.lab","value":"1","type":"w","description":"a"}}"#,
            r#"{"kern.lab":{"name":"kern.lab","value":"2","type":"w","description":"b"}}"#,
            r#"{"kern.lab":{"name":"kern.lab","value":"3","type":"w","description":"c"}}"#,
        ],
        defaults,
    )
    .await;
}

/// OPNsense's default tunables (`system sysctl defaults`), each listed beside the stored ones.
#[tokio::test]
async fn the_default_tunables_show_changes() {
    shows_changes(
        Read {
            method: "POST",
            uri: "/api/core/tunables/search_item",
            body: r#"{"current":1,"rowCount":-1,"sort":{},"searchPhrase":"kern.lab"}"#,
            action: "system sysctl defaults",
        },
        [
            r#"{"kern.lab":{"default":"1","description":"a","type":"w"}}"#,
            r#"{"kern.lab":{"default":"2","description":"b","type":"w"}}"#,
            r#"{"kern.lab":{"default":"3","description":"c","type":"w"}}"#,
        ],
    )
    .await;
}

/// The wizard's languages (`system list locales`).
#[tokio::test]
async fn the_wizards_languages_show_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/core/initial_setup/get",
            body: "",
            action: "system list locales",
        },
        [
            r#"{"en_US":"English (a)"}"#,
            r#"{"en_US":"English (b)"}"#,
            r#"{"en_US":"English (c)"}"#,
        ],
    )
    .await;
}

/// The wizard's time zones (`system list timezones`).
#[tokio::test]
async fn the_wizards_time_zones_show_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/core/initial_setup/get",
            body: "",
            action: "system list timezones",
        },
        [
            r#"{"Etc/UTC":"UTC (a)"}"#,
            r#"{"Etc/UTC":"UTC (b)"}"#,
            r#"{"Etc/UTC":"UTC (c)"}"#,
        ],
    )
    .await;
}

/// The temperatures (`system sysctl values` of the sensors `system sensors` names).
#[tokio::test]
async fn the_temperatures_show_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/diagnostics/system/system_temperature",
            body: "",
            action: "system sysctl values",
        },
        [
            r#"{"dev.cpu.0.temperature":"40.0C"}"#,
            r#"{"dev.cpu.0.temperature":"50.0C"}"#,
            r#"{"dev.cpu.0.temperature":"60.0C"}"#,
        ],
    )
    .await;
}

/// The mbufs (`system show mbuf`).
#[tokio::test]
async fn the_mbufs_show_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/diagnostics/system/system_mbuf",
            body: "",
            action: "system show mbuf",
        },
        [r#"{"mbuf":1}"#, r#"{"mbuf":2}"#, r#"{"mbuf":3}"#],
    )
    .await;
}

/// The memory (`system show vmstat_mem`).
#[tokio::test]
async fn the_memory_shows_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/diagnostics/system/memory",
            body: "",
            action: "system show vmstat_mem",
        },
        [r#"{"a":1}"#, r#"{"b":2}"#, r#"{"c":3}"#],
    )
    .await;
}

/// The dashboard's news (`firmware feed`).
#[tokio::test]
async fn the_product_feed_shows_changes() {
    shows_changes(
        Read {
            method: "GET",
            uri: "/api/core/dashboard/product_info_feed",
            body: "",
            action: "firmware feed",
        },
        [
            "<rss><channel><item><title>a</title></item></channel></rss>",
            "<rss><channel><item><title>b</title></item></channel></rss>",
            "<rss><channel><item><title>c</title></item></channel></rss>",
        ],
    )
    .await;
}

/// IPsec's security policies (`ipsec list spd`); the associations (`ipsec list sad`) share
/// the code.
#[tokio::test]
async fn the_ipsec_policies_show_changes() {
    shows_changes(
        Read {
            method: "POST",
            uri: "/api/ipsec/spd/search",
            body: "{}",
            action: "ipsec list spd",
        },
        [
            r#"{"records":[{"reqid":"1","src":"10.0.0.1"}]}"#,
            r#"{"records":[{"reqid":"1","src":"10.0.0.2"}]}"#,
            r#"{"records":[{"reqid":"1","src":"10.0.0.3"}]}"#,
        ],
    )
    .await;
}

/// The traffic graph's counters (`interface show traffic`) are not on the list: a read
/// asks configd every time.
#[tokio::test]
async fn an_action_off_the_list_is_never_cached() {
    let read = Read {
        method: "GET",
        uri: "/api/diagnostics/traffic/interface",
        body: "",
        action: "interface show traffic",
    };
    let expected = [
        fresh(&read, r#"{"interfaces":{"a":1}}"#).await,
        fresh(&read, r#"{"interfaces":{"b":2}}"#).await,
    ];
    assert_ne!(expected[0], expected[1]);
    let lab = lab_with(&[]);
    let answer = answering(&lab, read.action);
    *answer.lock().unwrap() = r#"{"interfaces":{"a":1}}"#.into();
    assert_eq!(body(&lab, &read).await, expected[0]);
    *answer.lock().unwrap() = r#"{"interfaces":{"b":2}}"#.into();
    assert_eq!(body(&lab, &read).await, expected[1]);
}

/// A write that asks an allowlisted action twice, its answer changing in between.
fn status_twice(call: Call) -> std::pin::Pin<Box<dyn std::future::Future<Output = Reply> + Send>> {
    Box::pin(async move {
        let configd = call.configd();
        let first = configd
            .run_async("'radvd' status")
            .await
            .unwrap_or_default();
        let second = configd
            .run_async("'radvd' status")
            .await
            .unwrap_or_default();
        Reply::Json(hyper::StatusCode::OK, json!([first, second]))
    })
}

/// A write runs under the generation its own `forget_all` started, so an answer it kept
/// would be served again later in that write (`reconfigure_now`'s status after its stop).
#[tokio::test]
async fn a_write_request_never_reads_a_cached_answer() {
    let lab = lab_with(&[("core", "menu", "status_twice", status_twice)]);
    let calls = Arc::new(Mutex::new(0));
    let counted = Arc::clone(&calls);
    lab.configd.handle(move |sent| {
        (sent == "'radvd' status").then(|| {
            let mut calls = counted.lock().unwrap();
            *calls += 1;
            format!("answer {calls}")
        })
    });
    let answer = send(
        &lab.router,
        "POST",
        "/api/core/menu/status_twice",
        &[("authorization", basic(&lab.root_key))],
        "",
    )
    .await;
    assert_eq!(answer.body, r#"["answer 1","answer 2"]"#);
}

/// A read asks the cache for an allowlisted action only: firmware and IDS actions, and
/// actions that change the box, always reach configd.
#[test]
fn the_cached_actions_are_the_read_only_list() {
    use ferrowall_api::backend::is_cached_action;
    for action in [
        "'ipsec' status",
        "'radvd' status",
        "service list",
        "service list 'dhcrelay'",
        "interface list ifconfig",
        "interface list ifconfig 'vtnet0'",
        "interface list macdb",
        "interface list assign-opts",
        "interface list stats ''",
        "interface routes list -n json",
        "interface address",
        "interface gateways list",
        "interface gateways list -g",
        "interface gateways status",
        "interface show top 'lan,wan'",
        "filter list diverts",
        "filter list rule_ids",
        "filter list states '' '50' '0' '' ''",
        "filter list non_mvc_rules",
        "filter diag top",
        // The statistics' read, and the live log's seed (no digest yet).
        "filter read log '5000'",
        "filter read log '1000' ''",
        "filter read log",
        "system list locales",
        "system list timezones",
        "system sysctl gather",
        "system sysctl defaults",
        "system sysctl values 'kern.boottime,vm.loadavg'",
        "system show mbuf",
        "system show vmstat_mem",
        "system sensors",
        "system diag activity json",
        "system diag log '20' '0' '' 'core' 'audit' '' ''",
        "system openssl version",
        "health list",
        "health fetch 'system-a.rrd'",
        "unbound qstats rolling '600' '24'",
        "unbound qstats clients '600' '24'",
        "unbound qstats totals '10'",
        "ipsec list spd",
        "ipsec list sad",
        "kea list leases4",
        "kea list leases6",
        "dnsmasq list leases",
        "firmware feed",
    ] {
        assert!(is_cached_action(action), "{action}");
    }
    for action in [
        "firmware product",
        "firmware info",
        "firmware remote",
        "firmware status",
        "ids list rules",
        "ids query rules '1' '0' ''",
        "'ipsec' restart",
        "'ipsec' status extra",
        "service restart 'ntpd'",
        "unbound qstats reset",
        "health flush 'x.rrd'",
        "filter reload",
        "filter kill state 'a' 'b'",
        "interface show traffic",
        "interface reconfigure 'lan'",
        "system clear log 'core' 'audit'",
        "system diag disk",
        "service listing",
        "interface addresses",
        // The live log's polls: the entries after a digest.
        "filter read log '1000' 'a1b2c3'",
        "filter read log '1000' ' '",
        "filter read log '1000' 'x'\\'' '\\'''",
        "filter read log '1000'\\''' ''",
        "filter read logs",
    ] {
        assert!(!is_cached_action(action), "{action}");
    }
}

/// Prefetched reads (`interfaces_info` asks its three together) are refreshed in the
/// background past half their age, as any cached read is.
#[tokio::test]
async fn prefetched_reads_are_refreshed_in_the_background() {
    let lab = lab_with(&[]);
    let read = Read {
        method: "GET",
        uri: "/api/interfaces/overview/interfaces_info",
        body: "",
        action: "interface list ifconfig",
    };
    let actions = [
        "interface list ifconfig",
        "interface routes list -n json",
        "interface address",
    ];
    let asked = |lab: &Lab| -> Vec<usize> {
        let sent = lab.configd.sent();
        actions
            .iter()
            .map(|action| sent.iter().filter(|sent| sent.starts_with(action)).count())
            .collect()
    };
    body(&lab, &read).await;
    assert_eq!(asked(&lab), [1, 1, 1]);
    lab.advance(3000);
    body(&lab, &read).await;
    // The refreshes run on the blocking pool, after the kept answers were served.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while asked(&lab) != [2, 2, 2] && std::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(asked(&lab), [2, 2, 2]);
}
