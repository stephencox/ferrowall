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
