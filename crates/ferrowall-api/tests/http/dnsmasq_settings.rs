//! Services: Dnsmasq DNS & DHCP's settings and service (`Dnsmasq/Api/SettingsController.php`,
//! `ServiceController.php`) against the stock API's sequence recorded on the throwaway VM
//! over the Dnsmasq lab (`dnsmasq_settings_`, `dnsmasq_service_`), and the configd calls the
//! service's reconfigure sends.

use serde_json::json;

use crate::lab::{lab_with, replay, with_dnsmasq_lab, Lab};
use crate::radvd::post_body;

fn dnsmasq_lab() -> Lab {
    let lab = lab_with(&[]);
    with_dnsmasq_lab(&lab);
    lab
}

/// Each prefix is its own recorded run (`{uuidN}` counted from 0).
#[tokio::test]
async fn the_dnsmasq_settings_answer_like_php_in_sequence() {
    let mut checked = Vec::new();
    for prefix in ["dnsmasq_settings_", "dnsmasq_service_"] {
        let lab = dnsmasq_lab();
        checked.push(replay(&lab, |name| name.starts_with(prefix)).await);
    }
    assert_eq!(checked, [56, 3]);
}

#[tokio::test]
async fn the_dnsmasq_service_sends_phps_configd_calls() {
    let lab = dnsmasq_lab();
    lab.configd
        .answer("'dnsmasq' status", "dnsmasq is running as pid 1.");
    let from = lab.configd.sent().len();
    assert_eq!(
        post_body(&lab, "/api/dnsmasq/service/reconfigure", "{}").await,
        json!({"status": "ok"})
    );
    let mut sent: Vec<String> = lab.configd.sent().into_iter().skip(from).collect();
    // The model loading asks its two option lists together, ahead of the firewall's
    // table size, so these three in any order.
    sent[..3].sort();
    assert_eq!(
        sent,
        [
            // The model loading: the option lists and the firewall's table size.
            "dnsmasq list dhcp_options",
            "dnsmasq list dhcp_options6",
            "filter diag table_size",
            // reconfigureForceRestart() is the base's own: true.
            "'dnsmasq' stop",
            // invokeFirewallReload(): true.
            "filter reload skip_alias",
            "'dnsmasq' start",
        ]
    );
}
