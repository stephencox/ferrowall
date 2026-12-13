//! Services: Dnsmasq DNS & DHCP's leases (`Dnsmasq/Api/LeasesController.php`) against the
//! stock answers recorded over the Dnsmasq lab (`dnsmasq_leases_`): the interface and
//! protocol filters, a lease a host reserves by MAC, and a DHCPv6 one.

use crate::lab::{lab_with, recording, replay, with_dnsmasq_lab};

#[tokio::test]
async fn the_dnsmasq_leases_answer_like_php() {
    let lab = lab_with(&[]);
    with_dnsmasq_lab(&lab);
    let macdb = recording("interfaces_overview_macdb")["body"]
        .as_str()
        .unwrap()
        .to_string();
    lab.configd.answer("interface list macdb", &macdb);
    assert_eq!(
        replay(&lab, |name| name.starts_with("dnsmasq_leases_")).await,
        5
    );
}

/// The leases, the interfaces and the vendors' list are asked together, the list cut to the
/// leases' own vendors (`vendors_of`).
#[tokio::test]
async fn the_leases_interfaces_and_vendors_are_asked_together() {
    let lab = lab_with(&[]);
    with_dnsmasq_lab(&lab);
    let leases = recording("dnsmasq_leases_answer")["body"]
        .as_str()
        .unwrap()
        .to_string();
    lab.configd
        .answer("interface list macdb", &crate::lab::vendors_of(&leases));
    replay(&lab, |name| name == "dnsmasq_leases_answer").await;
    crate::lab::replay_together(&lab, "dnsmasq_leases_search", str::to_string).await;
    assert_eq!(lab.configd.most_at_once(), 3);
}
