//! System: Gateways: Configuration and Group (`Routing/Api/SettingsController.php`,
//! `GroupSettingsController.php`), against the stock API's sequence recorded on the throwaway
//! VM (`routing_`), configd answering the gateway status and the interfaces as it did there
//! at each point.

use crate::lab::lab_with;

#[tokio::test]
async fn the_gateway_controllers_answer_like_php_in_sequence() {
    let lab = lab_with(&[]);
    let checked = crate::lab::replay(&lab, |name| name.starts_with("routing_")).await;
    assert_eq!(checked, 36);
    let reconfigured = lab
        .configd
        .sent()
        .iter()
        .filter(|sent| sent.as_str() == "interface routes configure")
        .count();
    assert_eq!(reconfigured, 1, "the POST only");
}

/// The interfaces and the gateways' status are asked together.
#[tokio::test]
async fn the_interfaces_and_the_gateway_status_are_asked_together() {
    let lab = lab_with(&[]);
    crate::lab::replay(&lab, |name| {
        ["routing_ifconfig", "routing_status_none"].contains(&name)
    })
    .await;
    crate::lab::replay_together(&lab, "routing_search_none", str::to_string).await;
}
