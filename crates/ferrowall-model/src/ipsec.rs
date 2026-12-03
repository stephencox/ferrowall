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

/// `Swanctl::performValidation()`: each changed connection offers post-quantum (ML-KEM)
/// proposals only with IKEv2; each changed VTI (not a legacy one) has both of its addresses
/// or neither, and each pair one family; each changed SPD has a reqid or a child, not both;
/// each changed remote matches certificates or authorities, not both; and each changed
/// child offers ML-KEM only on an IKEv2 connection.
pub(crate) fn swanctl_validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    let mut add = |key: &str, field: &str, text: &str| {
        messages.push(Message {
            field: format!("{key}.{field}"),
            message: ctx.catalog.gettext(text).into(),
        });
    };
    const PQ_IKEV2: &str = "A post-quantum key exchange method (mlkem) can only be used with IKEv2";
    for connection in checked(root, "Connections.Connection", full) {
        if value(connection, "proposals").contains("mlkem") && value(connection, "version") != "2" {
            add(&connection.state.reference, "proposals", PQ_IKEV2);
        }
    }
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
    for child in checked(root, "children.child", full) {
        let on_ikev1 = root
            .find(&format!(
                "Connections.Connection.{}",
                value(child, "connection")
            ))
            .is_some_and(|connection| value(connection, "version") != "2");
        if on_ikev1 && value(child, "esp_proposals").contains("mlkem") {
            add(&child.state.reference, "esp_proposals", PQ_IKEV2);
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

/// What `validateKeyPair()` found of one key pair: its messages, and the `keySize` and
/// `keyFingerprint` stored from its public key (0 and "" when that didn't parse).
struct KeyPairCheck {
    reference: String,
    messages: Vec<Message>,
    size: String,
    fingerprint: String,
}

/// One parsed key: `parseCryptographicKey()`'s size and fingerprint, or its message.
enum Parsed {
    Key { size: String, fingerprint: String },
    Failed(String),
}

/// The key pairs `IPsec::performValidation()` validates: those with a changed `keyType`,
/// `privateKey` or `publicKey` (every one with `full`) that have a `keyType`, each parsed
/// through the IPsec helper (`key`), all in one call, as PHP parses them in one process.
fn key_pairs(root: &Field, ctx: &Context, full: bool) -> Vec<KeyPairCheck> {
    let Some(pairs) = root.find("keyPairs.keyPair") else {
        return Vec::new();
    };
    let checked: Vec<&Field> = pairs
        .items()
        .map(|(_, pair)| pair)
        .filter(|pair| {
            full || ["keyType", "privateKey", "publicKey"]
                .iter()
                .any(|tag| pair.child(tag).is_some_and(Field::is_changed))
        })
        .filter(|pair| !php::empty(&value(pair, "keyType")))
        .collect();
    let mut requests = Vec::new();
    for pair in &checked {
        for (tag, kind) in [("publicKey", "public"), ("privateKey", "private")] {
            let key = value(pair, tag);
            if !php::empty(&key) {
                requests.push(serde_json::json!({"key": key, "type": kind}));
            }
        }
    }
    let mut answers = parse_keys(ctx, requests).into_iter();
    checked
        .into_iter()
        .map(|pair| {
            let key = pair.state.reference.clone();
            let mut messages = Vec::new();
            let mut parsed = [None, None];
            for (index, (tag, kind)) in [("publicKey", "public"), ("privateKey", "private")]
                .into_iter()
                .enumerate()
            {
                if php::empty(&value(pair, tag)) {
                    continue;
                }
                match answers.next() {
                    Some(Parsed::Key { size, fingerprint }) => {
                        parsed[index] = Some((size, fingerprint));
                    }
                    Some(Parsed::Failed(message)) => messages.push(Message {
                        field: format!("{key}.{kind}Key"),
                        message,
                    }),
                    None => {}
                }
            }
            if let [Some((_, public)), Some((_, private))] = &parsed {
                if public != private {
                    messages.push(Message {
                        field: format!("{key}.privateKey"),
                        message: ctx
                            .catalog
                            .gettext("This private key does not belong to the given public key.")
                            .into(),
                    });
                }
            }
            let (size, fingerprint) = parsed[0]
                .clone()
                .unwrap_or_else(|| ("0".to_string(), String::new()));
            KeyPairCheck {
                reference: key,
                messages,
                size,
                fingerprint,
            }
        })
        .collect()
}

/// The helper's answer for each key, in order; a failing helper fails every key with its
/// error.
fn parse_keys(ctx: &Context, requests: Vec<serde_json::Value>) -> Vec<Parsed> {
    if requests.is_empty() {
        return Vec::new();
    }
    let count = requests.len();
    let answer = crate::trust::helper(
        ctx.backend,
        ctx.system.trust_dir(),
        "ipsec",
        "key",
        &serde_json::json!({ "keys": requests }),
    );
    let keys = match answer {
        Ok(answer) => answer["keys"].as_array().cloned().unwrap_or_default(),
        Err(error) => {
            return (0..count)
                .map(|_| Parsed::Failed(error.to_string()))
                .collect()
        }
    };
    keys.iter()
        .map(
            |key| match key.get("message").and_then(serde_json::Value::as_str) {
                Some(message) => Parsed::Failed(message.to_string()),
                None => Parsed::Key {
                    size: match &key["size"] {
                        serde_json::Value::Number(size) => size.to_string(),
                        other => other.as_str().unwrap_or_default().to_string(),
                    },
                    fingerprint: key["fingerprint"].as_str().unwrap_or_default().to_string(),
                },
            },
        )
        .collect()
}

/// `IPsec::performValidation()`'s own messages: each validated key pair's.
pub(crate) fn ipsec_validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    key_pairs(root, ctx, full)
        .into_iter()
        .flat_map(|check| check.messages)
        .collect()
}

/// What `IPsec::performValidation()` stores: each validated key pair's `keySize` and
/// `keyFingerprint`.
pub(crate) fn ipsec_derive(root: &mut Field, ctx: &Context, full: bool) {
    for check in key_pairs(root, ctx, full) {
        if let Some(pair) = root.find_mut(&check.reference) {
            for (tag, text) in [
                ("keySize", &check.size),
                ("keyFingerprint", &check.fingerprint),
            ] {
                if let Some(field) = pair.child_mut(tag) {
                    field.set_value(text);
                }
            }
        }
    }
}
