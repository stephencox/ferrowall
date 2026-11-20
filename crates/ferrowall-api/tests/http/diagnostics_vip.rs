//! Virtual IPs: Status (`Diagnostics/Api/InterfaceController.php`'s `getVipStatus`,
//! `carpStatus`, `getPfsyncNodes`), against the stock API's sequence recorded on the
//! throwaway VM (`diagnostics_vip_`): the lab's CARP VIP before it is applied (DISABLED),
//! after (MASTER), filtered by mode, the pfsync nodes, and CARP maintenance mode entered.

use crate::lab::{lab_with, recording, replay_with_guests, Lab};

/// The lab, configd answering the maintenance switch as the stock GUI passed it on (its
/// answer is the page's).
fn status_lab() -> Lab {
    let lab = lab_with(&[]);
    let answer = recording("diagnostics_vip_maintenance")["body"]
        .as_str()
        .unwrap()
        .to_string();
    lab.configd
        .answer("interface carp_set_status 'maintenance'", &answer);
    lab
}

/// The guest steps applied the VIPs and waited; configd's recorded answers carry their effect.
fn guest(name: &str) {
    assert!(["diagnostics_vip_apply", "diagnostics_vip_settle"].contains(&name));
}

#[tokio::test]
async fn the_vip_status_answers_like_php() {
    let lab = status_lab();
    let checked =
        replay_with_guests(&lab, |name| name.starts_with("diagnostics_vip_"), guest).await;
    assert_eq!(checked, 7);
}

/// Maintenance mode is switched on a POST only, once.
#[tokio::test]
async fn carp_status_changes_only_on_post() {
    let lab = status_lab();
    replay_with_guests(&lab, |name| name.starts_with("diagnostics_vip_"), guest).await;
    let switched = lab
        .configd
        .sent()
        .iter()
        .filter(|sent| sent.starts_with("interface carp_set_status"))
        .count();
    assert_eq!(switched, 1);
}
