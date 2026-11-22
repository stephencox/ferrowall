//! `www/firewall_rule_lookup.php`: from a log line's rule id to the page that rule is
//! edited on. The GET with a `rid` asks the firewall helper (`ferrowall firewall lookup`,
//! the page's own block over the rule set the filter plugin system builds) where the page
//! would redirect, and answers that address; with none (no such rule, a rule without a
//! reference, no rid) it answers none, and the page closes its window as the stock one does.
//! Only an address on this host is answered: the helper prints the rule's reference, and one
//! that names another host (`//…`) is not followed.

use ferrowall_model::Error;
use serde_json::{json, Value};

use super::firewall_scrub::unchanged;
use super::legacy::{Page, Saved, Visit};
use super::legacy_util::{empty, text};
use crate::backend::configdp;

pub const PAGE: Page = Page {
    name: "firewall_rule_lookup.php",
    get,
    post,
    prefetch: &[],
    reads: false,
};

/// An address the browser may be sent to: a path on this host.
fn local(address: &str) -> bool {
    address.starts_with('/') && !address.starts_with("//") && !address.contains('\\')
}

fn get(visit: &Visit) -> Result<Value, Error> {
    if empty(visit.query.get("rid")) {
        return Ok(json!({ "location": null }));
    }
    let rid = text(&visit.query, "rid");
    let answer = visit.configd(&configdp("ferrowall firewall lookup", &[&rid]));
    let location = answer
        .lines()
        .next()
        .map(str::trim)
        .filter(|address| local(address))
        .map(String::from);
    Ok(json!({ "location": location }))
}

/// The page takes no form.
fn post(_visit: &mut Visit, _post: &Value) -> Saved {
    unchanged()
}
