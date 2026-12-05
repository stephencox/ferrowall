//! `www/services_ntpd_pps.php`: Services: Network Time: PPS. The GET is the page's
//! `$pconfig` (each stored field or null) and the serial ports the page lists; the POST
//! checks the stratum as the GPS page does, writes `<ntpd><pps>` anew from the fields that
//! aren't empty (an empty `<pps/>` when none are), and restarts ntpd.

use ferrowall_model::Error;
use serde_json::{json, Value};

use super::legacy::{Page, Saved, Step, Visit, Write};
use super::services_ntpd_gps::{copied, replace, stored, stratum_errors};

pub const PAGE: Page = Page {
    name: "services_ntpd_pps.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// `$copy_fields`, in the page's order.
const COPY_FIELDS: [&str; 7] = [
    "port", "fudge1", "stratum", "flag2", "flag3", "flag4", "refid",
];

fn get(visit: &Visit) -> Result<Value, Error> {
    let (pconfig, ports) = stored(visit, "pps", &COPY_FIELDS);
    Ok(json!({"pconfig": pconfig, "serialports": ports}))
}

fn post(visit: &mut Visit, post: &Value) -> Saved {
    let errors = stratum_errors(visit, post);
    if !errors.is_empty() {
        return Saved::Invalid(errors);
    }
    replace(visit, "pps", copied(&COPY_FIELDS, post));
    Saved::Page {
        answer: json!({"result": "saved"}),
        write: Some(Write::Described("Updated NTP PPS Settings".into())),
        steps: vec![Step::configd("service restart ntpd", &[])],
    }
}
