//! Firewall: Diagnostics: Aliases (`Firewall/Api/AliasUtilController.php`), against the stock
//! API's sequence recorded on the throwaway VM (`firewall_alias_util_`) from the firewall lab
//! with its tables loaded: the tables, a table's entries, adds and deletes (a host or
//! network alias's stored content following), a flush, and an address's references.

use crate::lab::{
    lab_with, replay_masked, send, sign_in, table_counters, with_firewall_lab, Lab, ROOT_PASSWORD,
};

fn util_lab() -> Lab {
    let lab = lab_with(&[]);
    with_firewall_lab(&lab);
    for action in [
        "filter reload skip_alias",
        "template reload OPNsense/Filter",
        "cron restart",
    ] {
        lab.configd.answer(action, "OK");
    }
    lab.configd.answer("filter refresh_aliases", "{}");
    lab
}

fn content(lab: &Lab, name: &str) -> String {
    let doc = ferrowall_model::Config::open(&lab.dir.path().join("config.xml"))
        .unwrap()
        .document;
    doc.find("OPNsense/Firewall/Alias/aliases/alias")
        .into_iter()
        .find(|alias| alias.child("name").map(|n| n.text()).as_deref() == Some(name))
        .and_then(|alias| alias.child("content"))
        .map(|content| content.text())
        .unwrap_or_default()
}

#[tokio::test]
async fn the_alias_util_controller_answers_like_php_in_sequence() {
    let lab = util_lab();
    let util = |name: &str| name.starts_with("firewall_alias_util_");
    assert_eq!(replay_masked(&lab, util, table_counters).await, 27);
    // What the adds and deletes left (26.7.10 fixed upstream-php-bugs #30 and #31): the
    // first address isn't added again, `::1` got `/128`; the read-only user changed nothing.
    assert_eq!(
        content(&lab, "lab_hosts"),
        "192.0.2.10\n192.0.2.11-192.0.2.12\nlab.example"
    );
    assert_eq!(
        content(&lab, "lab_nets"),
        "192.0.2.0/24\n2001:db8::/48\n::1/128"
    );
}

#[tokio::test]
async fn a_table_name_reaches_configd_as_one_parameter() {
    let lab = util_lab();
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".into()),
    ];
    // The router passes a path's parameter on as it came, not decoded (as the stock API
    // does: `get_alias_u_u_i_d/lab%5Fhosts` finds nothing).
    for (path, body) in [
        ("list/x;id", "{}"),
        ("list/$(id)", "{}"),
        ("list/..%2Fx", "{}"),
        ("flush/x;id", "{}"),
        ("delete/..%2Fx", r#"{"address":"192.0.2.1 ;reboot"}"#),
        ("add/x;id", r#"{"address":"192.0.2.1"}"#),
        ("find_references", r#"{"ip":"192.0.2.1;id"}"#),
    ] {
        let answer = send(
            &lab.router,
            "POST",
            &format!("/api/firewall/alias_util/{path}"),
            &headers,
            body,
        )
        .await;
        assert_eq!(answer.status, 200, "{path}");
    }
    let sent: Vec<String> = lab
        .configd
        .sent()
        .into_iter()
        .filter(|event| event.starts_with("filter ") && !event.starts_with("filter diag"))
        .collect();
    assert_eq!(
        sent,
        [
            "filter list table 'x;id'",
            "filter list table '$(id)'",
            "filter list table '..%2Fx'",
            "filter delete table 'x;id' 'ALL'",
            "filter delete table '..%2Fx' '192.0.2.1 ;reboot'",
        ]
    );
}

#[tokio::test]
async fn only_a_host_or_network_alias_keeps_its_content_in_step() {
    // A port alias's stored content stays as it is; only the table is changed.
    let lab = util_lab();
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "POST",
        "/api/firewall/alias_util/delete/lab_ports",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        r#"{"address":"80"}"#,
    )
    .await;
    assert_eq!(answer.body, r#"{"status":"done"}"#);
    assert_eq!(content(&lab, "lab_ports"), "80\n443\n8000:8080");
    assert!(lab
        .configd
        .sent()
        .contains(&"filter delete table 'lab_ports' '80'".to_string()));
}
