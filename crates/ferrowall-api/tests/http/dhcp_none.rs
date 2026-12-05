//! The DHCP relay's and Kea's searches on the golden box, with neither configured
//! (`dhcp_none_relay_`, `dhcp_none_kea_`).

use crate::lab::{lab_with, replay};

#[tokio::test]
async fn a_relay_search_on_the_golden_box_answers_as_php_does() {
    let lab = lab_with(&[]);
    assert_eq!(
        replay(&lab, |name| name.starts_with("dhcp_none_relay_")).await,
        1
    );
}

#[tokio::test]
async fn kea_on_the_golden_box_answers_as_php_does() {
    let lab = lab_with(&[]);
    assert_eq!(
        replay(&lab, |name| name.starts_with("dhcp_none_kea_")).await,
        6
    );
}

#[tokio::test]
async fn dnsmasq_on_the_golden_box_answers_as_php_does() {
    let lab = lab_with(&[]);
    let macdb = crate::lab::recording("interfaces_overview_macdb")["body"]
        .as_str()
        .unwrap()
        .to_string();
    lab.configd.answer("interface list macdb", &macdb);
    assert_eq!(
        replay(&lab, |name| name.starts_with("dhcp_none_dnsmasq_")).await,
        3
    );
}
