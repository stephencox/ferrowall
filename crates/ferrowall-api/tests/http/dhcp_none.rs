//! The DHCP relay's search on the golden box, with no relay configured
//! (`dhcp_none_relay_`).

use crate::lab::{lab_with, replay};

#[tokio::test]
async fn a_relay_search_on_the_golden_box_answers_as_php_does() {
    let lab = lab_with(&[]);
    assert_eq!(
        replay(&lab, |name| name.starts_with("dhcp_none_relay_")).await,
        1
    );
}
