//! Reporting: NetFlow on the golden box, nothing configured (`netflow_none_`):
//! capture off, the settings at their defaults, inactive, no cache statistics.

use crate::lab::{lab_with, replay};

#[tokio::test]
async fn netflow_with_nothing_configured_answers_like_php() {
    let lab = lab_with(&[]);
    let cases = |name: &str| name.starts_with("netflow_none_");
    assert_eq!(replay(&lab, cases).await, 4);
}
