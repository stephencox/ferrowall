//! Trust: Settings (`Trust/Api/SettingsController.php`), against the stock API's sequence.

use crate::lab::lab_with;

#[tokio::test]
async fn trust_settings_reconfigure_sends_phps_actions() {
    let lab = lab_with(&[]);
    let checked = crate::lab::replay(&lab, |name| name.starts_with("trust_settings_")).await;
    assert_eq!(checked, 6);
    let sent = lab.configd.sent();
    let at = |action: &str| sent.iter().position(|sent| sent.ends_with(action));
    let (configure, cron) = (at("system trust configure"), at("cron restart"));
    assert!(configure.is_some() && cron.is_some(), "{sent:#?}");
    assert!(configure < cron, "the store first, then cron");
}
