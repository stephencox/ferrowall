//! `models/OPNsense/Radvd/Radvd.php`'s own `performValidation()`: per changed entry (every
//! one in full), the constructor that is the entry's own interface, a NAT64 prefix of a size
//! RFC 6052 doesn't allow, and the router advertisement intervals and default lifetime
//! against the maximum interval.

use crate::fields::Context;
use crate::validation::Message;
use crate::{php, Field};

pub const CLASS: &str = r"OPNsense\Radvd\Radvd";

fn value(entry: &Field, tag: &str) -> String {
    entry
        .child(tag)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

pub fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    let Some(entries) = root.child("entries") else {
        return messages;
    };
    for (_, entry) in entries.items() {
        if !full && !entry.is_changed() {
            continue;
        }
        let key = &entry.state.reference;
        let mut push = |field: &str, message: String| {
            messages.push(Message {
                field: format!("{key}.{field}"),
                message,
            });
        };
        let constructor = value(entry, "Base6Interface");
        if !constructor.is_empty() && constructor == value(entry, "interface") {
            push(
                "Base6Interface",
                ctx.catalog
                    .gettext("Constructor cannot be the same as interface.")
                    .into(),
            );
        }
        let prefix = value(entry, "nat64prefix");
        if let Some((_, size)) = prefix.split_once('/') {
            let size = size.split('/').next().unwrap_or_default();
            if !matches!(size, "32" | "40" | "48" | "56" | "64" | "96") {
                push(
                    "nat64prefix",
                    ctx.catalog
                        .gettext("Prefix size must be one of 32, 40, 48, 56, 64 or 96.")
                        .into(),
                );
            }
        }
        let max_field = entry.child("MaxRtrAdvInterval");
        let ra_max = php::intval(&value(entry, "MaxRtrAdvInterval"));
        let (low, high) = max_field
            .and_then(Field::bounds)
            .map(|(low, high)| (php::intval(&low), php::intval(&high)))
            .unwrap_or((i64::MIN, i64::MAX));
        // The other checks are skipped while the maximum interval itself is out of range.
        if ra_max < low || ra_max > high {
            continue;
        }
        let ra_min = php::intval(&value(entry, "MinRtrAdvInterval"));
        // floor($raMax * 0.75)
        let ra_min_allowed = (ra_max * 3).div_euclid(4);
        if ra_min > ra_min_allowed {
            push(
                "MinRtrAdvInterval",
                php::sprintf(
                    ctx.catalog.gettext("Value cannot be greater than %s."),
                    &[&ra_min_allowed.to_string()],
                ),
            );
        }
        let lifetime = value(entry, "AdvDefaultLifetime");
        // isEmpty(): PHP's empty(), so "0" (not a default router) skips the range.
        if !php::empty(&lifetime) {
            let lifetime = php::intval(&lifetime);
            if lifetime < ra_max || lifetime > 9000 {
                push(
                    "AdvDefaultLifetime",
                    php::sprintf(
                        ctx.catalog
                            .gettext("Value must be between %s and %s seconds."),
                        &[&ra_max.to_string(), "9000"],
                    ),
                );
            }
        }
    }
    messages
}
