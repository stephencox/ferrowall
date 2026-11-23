//! `models/OPNsense/IPsec/Swanctl.php` and `IPsec.php`: the classes' own code.

/// Swanctl's class.
pub const SWANCTL: &str = r"OPNsense\IPsec\Swanctl";
/// IPsec's class.
pub const IPSEC: &str = r"OPNsense\IPsec\IPsec";

use crate::fields::Context;
use crate::validation::Message;
use crate::{php, Field};

fn value(item: &Field, tag: &str) -> String {
    item.child(tag)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

/// `strpos($address, ':') > 0 ? 'inet6' : 'inet'`, `-` when empty.
fn family(address: &str) -> &'static str {
    if address.is_empty() {
        "-"
    } else if address.find(':').is_some_and(|at| at > 0) {
        "inet6"
    } else {
        "inet"
    }
}

/// The items of `path` (`VTIs.VTI`) that changed, or all of them with `full`.
fn checked<'a>(root: &'a Field, path: &str, full: bool) -> Vec<&'a Field> {
    root.find(path)
        .map(|array| {
            array
                .items()
                .map(|(_, item)| item)
                .filter(|item| full || item.is_changed())
                .collect()
        })
        .unwrap_or_default()
}

/// `Swanctl::performValidation()`: each changed VTI (not a legacy one) has both of its
/// addresses or neither, and each pair one family; each changed SPD has a reqid or a child,
/// not both; each changed remote matches certificates or authorities, not both.
pub(crate) fn swanctl_validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    let mut add = |key: &str, field: &str, text: &str| {
        messages.push(Message {
            field: format!("{key}.{field}"),
            message: ctx.catalog.gettext(text).into(),
        });
    };
    for vti in checked(root, "VTIs.VTI", full) {
        if php::loose_eq(value(vti, "origin").as_bytes(), b"legacy") {
            continue;
        }
        let key = &vti.state.reference;
        let get = |tag: &str| value(vti, tag);
        if get("local").is_empty() != get("remote").is_empty() {
            add(
                key,
                "local",
                "A local and remote address should be provided or both should be left empty",
            );
        }
        for (left, right) in [
            ("local", "remote"),
            ("tunnel_local", "tunnel_remote"),
            ("tunnel_local2", "tunnel_remote2"),
        ] {
            if family(&get(left)) != family(&get(right)) {
                add(key, left, "Protocol families should match");
            }
        }
    }
    for spd in checked(root, "SPDs.SPD", full) {
        let (reqid, child) = (value(spd, "reqid"), value(spd, "connection_child"));
        if reqid.is_empty() == child.is_empty() {
            add(
                &spd.state.reference,
                "connection_child",
                "Either reqid or child must be set",
            );
        }
    }
    for remote in checked(root, "remotes.remote", full) {
        if !php::empty(&value(remote, "cacerts")) && !php::empty(&value(remote, "certs")) {
            add(
                &remote.state.reference,
                "certs",
                "Either match on a certificate or an autority, but not both.",
            );
        }
    }
    messages
}

/// `Swanctl::isEnabled()`: any connection enabled.
pub fn is_enabled(model: &crate::Model) -> bool {
    model
        .get_node_by_reference("Connections.Connection")
        .is_some_and(|connections| {
            connections
                .items()
                .any(|(_, connection)| !php::empty(&value(connection, "enabled")))
        })
}
