//! `models/OPNsense/Diagnostics/Netflow.php`'s own `performValidation()`: when the listening
//! or the NAT (egress only) interfaces changed (either, in full), every NAT interface must
//! also be a listening one.

use crate::fields::Context;
use crate::validation::Message;
use crate::Field;

pub const CLASS: &str = r"OPNsense\Diagnostics\Netflow";

/// A comma-separated list as `explode(',', …)` gives it, empty when the value is.
fn listed(field: Option<&Field>) -> Vec<String> {
    let value = field
        .map(|field| field.value().to_string())
        .unwrap_or_default();
    if crate::php::empty(&value) {
        Vec::new()
    } else {
        value.split(',').map(String::from).collect()
    }
}

pub fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let Some(capture) = root.child("capture") else {
        return Vec::new();
    };
    let read = ["interfaces", "egress_only"].iter().any(|name| {
        capture
            .child(name)
            .is_some_and(|field| full || field.is_changed())
    });
    if !read {
        return Vec::new();
    }
    let listening = listed(capture.child("interfaces"));
    let missing: Vec<String> = listed(capture.child("egress_only"))
        .into_iter()
        .filter(|name| !listening.contains(name))
        .collect();
    if missing.is_empty() {
        return Vec::new();
    }
    vec![Message {
        field: "capture.interfaces".into(),
        message: crate::php::sprintf(
            ctx.catalog
                .gettext("WAN interfaces missing in listening interfaces: %s"),
            &[&missing.join(", ")],
        ),
    }]
}
