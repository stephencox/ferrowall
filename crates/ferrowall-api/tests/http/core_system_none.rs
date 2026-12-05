//! The system status on the golden box (`power_none_`): nothing pending, configd's
//! `system status` answering `[]`.

use crate::core_system::without_age;
use crate::lab::{lab_with, replay_masked};

#[tokio::test]
async fn the_system_status_with_nothing_pending_answers_like_php() {
    let lab = lab_with(&[]);
    lab.configd.answer("system status ''", "[]\n");
    lab.configd
        .answer("system status '/ui/unbound/general'", "[]\n");
    lab.configd.answer("system status", "[]\n");
    let checked = replay_masked(&lab, |name| name.starts_with("power_none_"), without_age).await;
    assert_eq!(checked, 3);
}
