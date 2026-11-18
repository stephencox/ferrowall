//! `controllers/OPNsense/Diagnostics/Api/ActivityController.php`: `top`'s view, as configd's
//! `system diag activity json` gives it.

use std::future::Future;
use std::pin::Pin;

use crate::mvc::router::{Call, Reply};

/// `getActivityAction()`.
pub fn get_activity(call: Call) -> Pin<Box<dyn Future<Output = Reply> + Send>> {
    Box::pin(async move {
        let answer = call
            .state
            .configd
            .run_async("system diag activity json")
            .await
            .unwrap_or_default();
        Reply::from_php(serde_json::from_str(&answer).ok())
    })
}
