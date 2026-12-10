//! The twin of `models/OPNsense/OpenVPN/OpenVPN.php`'s own code: `performValidation()` over
//! the instances, `getInstanceById()` for the export, and the legacy ids `usedVPNIds()`
//! starts from. The model's other helpers (`getOverwrite()`, `isEnabled()`,
//! `serverDevices()`, the config writers) serve the scripts configd runs, not the API, and
//! stay PHP.

use serde_json::{json, Map, Value};

use crate::fields::Context;
use crate::firewall::util::{is_ip_in_cidr, is_ipv4_address};
use crate::validation::Message;
use crate::{php, Document, Element, Field, Model};

pub const CLASS: &str = r"OPNsense\OpenVPN\OpenVPN";

/// The legacy sections, `openvpn-server` then `openvpn-client`, in config order.
fn legacy_sections(doc: &Document) -> impl Iterator<Item = (&'static str, &Element)> {
    let openvpn = doc.root.child("openvpn");
    [("server", "openvpn-server"), ("client", "openvpn-client")]
        .into_iter()
        .flat_map(move |(role, tag)| {
            openvpn
                .into_iter()
                .flat_map(move |openvpn| openvpn.children_named(tag))
                .map(move |item| (role, item))
        })
}

/// The vpnids of the legacy sections that have one, as `usedVPNIds()` lists them first.
pub(crate) fn legacy_vpn_ids(doc: &Document) -> Vec<String> {
    legacy_sections(doc)
        .filter_map(|(_, item)| item.child("vpnid").map(Element::text))
        .collect()
}

fn value(item: &Field, tag: &str) -> String {
    item.child(tag)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

fn text(element: &Element, tag: &str) -> String {
    element.child(tag).map(Element::text).unwrap_or_default()
}

/// `Store::getCaChain($caref)`: each CA up the chain, its certificate decoded, until one
/// repeats; joined by newlines.
fn ca_chain(doc: &Document, caref: &str) -> Vec<u8> {
    let find = |refid: &str| {
        doc.root.children_named("ca").find(|ca| {
            ca.child("refid")
                .is_some_and(|own| php::loose_eq(refid.as_bytes(), own.text().as_bytes()))
        })
    };
    let mut chain: Vec<Vec<u8>> = Vec::new();
    let mut next = find(caref);
    while let Some(ca) = next {
        let data = php::base64_decode(&text(ca, "crt"));
        if chain.contains(&data) {
            break;
        }
        chain.push(data);
        next = find(&text(ca, "caref"));
    }
    chain.join(&b"\n"[..])
}

/// Whether `Store::getCertificate($certref)` finds the certificate and gives it a `ca`.
fn certificate_has_ca(doc: &Document, certref: &str) -> bool {
    doc.root
        .children_named("cert")
        .find(|cert| {
            cert.child("refid")
                .is_some_and(|own| php::loose_eq(certref.as_bytes(), own.text().as_bytes()))
        })
        .is_some_and(|cert| !ca_chain(doc, &text(cert, "caref")).is_empty())
}

/// PHP's `$text > $number` for a string against an int: numerically when the string is
/// numeric, otherwise as strings.
fn greater_than(text: &str, number: i64) -> bool {
    if php::is_numeric(text) {
        php::floatval(text) > number as f64
    } else {
        text.as_bytes() > number.to_string().as_bytes()
    }
}

/// `BaseListField::getValues()`: the value's non-empty parts.
fn values(item: &Field, tag: &str) -> Vec<String> {
    value(item, tag)
        .split(',')
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

/// `performValidation()`'s own checks: each changed instance (every one with `full`).
pub(crate) fn validation(root: &Field, ctx: &Context, full: bool) -> Vec<Message> {
    let mut messages = Vec::new();
    let Some(instances) = root.child("Instances").and_then(|i| i.child("Instance")) else {
        return messages;
    };
    for (_, instance) in instances.items() {
        if !full && !instance.is_changed() {
            continue;
        }
        let key = instance.state.reference.clone();
        let mut add = |field: &str, text: &str| {
            messages.push(Message {
                field: format!("{key}.{field}"),
                message: ctx.catalog.gettext(text).into(),
            });
        };
        let get = |tag: &str| value(instance, tag);
        let empty = |tag: &str| php::empty(&get(tag));
        match get("role").as_str() {
            "client" => client(&mut add, &empty),
            "server" => server(&mut add, &get, &empty),
            _ => {}
        }
        if !empty("cert") && empty("ca") && !certificate_has_ca(ctx.document, &get("cert")) {
            add("cert", "Unable to locate a CA for this certificate.");
        }
        let timeout = php::floatval(&get("keepalive_timeout"));
        let interval = php::floatval(&get("keepalive_interval"));
        // 26.7.11 asks for both values before comparing them.
        if empty("keepalive_interval") != empty("keepalive_timeout") {
            add(
                "keepalive_timeout",
                "To configure keepalive, both interval and timout need to be specified.",
            );
        } else if timeout < interval * 2.0 {
            add(
                "keepalive_timeout",
                "Timeout must be at least twice the interval value.",
            );
        }
        let dco = get("dev_type") == "ovpn";
        let proto = get("proto");
        let fast_io = values(instance, "various_flags")
            .iter()
            .any(|f| f == "fast-io");
        if dco && !proto.contains("udp") {
            add("proto", "DCO type instances only support UDP mode.");
        }
        if dco && !empty("fragment") {
            add(
                "fragment",
                "DCO type instances do not support fragment size.",
            );
        }
        if dco && fast_io {
            add(
                "various_flags",
                "DCO type instances do not support fast-io.",
            );
        }
        if !proto.starts_with("udp") && fast_io {
            add("various_flags", "fast-io requires UDP.");
        }
    }
    messages
}

fn client(add: &mut impl FnMut(&str, &str), empty: &impl Fn(&str) -> bool) {
    if empty("remote") {
        add("remote", "Remote required");
    }
    if empty("username") ^ empty("password") {
        add(
            "username",
            "When using password authentication, both username and password are required",
        );
    }
    if empty("cert") && empty("ca") {
        add(
            "cert",
            "When no certificate is provided a CA needs to be provided.",
        );
    }
}

fn server(
    add: &mut impl FnMut(&str, &str),
    get: &impl Fn(&str) -> String,
    empty: &impl Fn(&str) -> bool,
) {
    let dev_type = get("dev_type");
    if dev_type == "tun" || dev_type == "ovpn" {
        if empty("server") && empty("server_ipv6") {
            let text = "At least one IPv4 or IPv6 tunnel network is required.";
            add("server", text);
            add("server_ipv6", text);
        }
        let network = get("server");
        if !empty("server") {
            if let Some((_, bits)) = network.split_once('/') {
                let bits = bits.split('/').next().unwrap_or_default();
                if greater_than(bits, 29) && !(dev_type == "tun" && get("topology") == "p2p") {
                    add(
                        "server",
                        "Server directive must define a subnet of /29 or lower unless topology equals p2p.",
                    );
                }
            }
        }
    } else if dev_type == "tap" {
        let gateway = get("bridge_gateway");
        if !(empty("bridge_gateway") ^ !empty("bridge_pool")) {
            add(
                "bridge_gateway",
                "When specifying a bridge gateway, a pool should also be provided.",
            );
        } else if !empty("bridge_pool") {
            let pool = get("bridge_pool");
            let parts: Vec<&str> = pool.split('-').map(php_trim).collect();
            if parts.len() != 2 || !is_ipv4_address(parts[0]) || !is_ipv4_address(parts[1]) {
                add("bridge_pool", "Invalid range provided.");
            } else if !is_ip_in_cidr(parts[0], &gateway) || !is_ip_in_cidr(parts[1], &gateway) {
                add("bridge_pool", "Range does not match specified subnet.");
            }
        }
    }
    if get("verify_client_cert") != "none" {
        if empty("cert") {
            add(
                "verify_client_cert",
                "To validate a certificate one has to be provided.",
            );
        }
    } else if empty("authmode") {
        add(
            "verify_client_cert",
            "Please select an authentication option, at least one type of authentication is required.",
        );
    }
    if !empty("username_as_common_name") && empty("authmode") {
        add(
            "authmode",
            "Username as CN requires one or more authentication modes.",
        );
    }
    let token = get("auth-gen-token");
    let reneg_zero = php::loose_eq(get("reneg-sec").as_bytes(), b"0");
    if !empty("auth-gen-token") && reneg_zero {
        add(
            "auth-gen-token",
            "A token lifetime requires a non zero Renegotiate time.",
        );
    } else if php::loose_eq(token.as_bytes(), b"0") && reneg_zero {
        add(
            "auth-gen-token",
            "A disabled renegotiation time requires a token lifetime.",
        );
    }
    if !empty("auth-gen-token-renewal") && token.is_empty() {
        add(
            "auth-gen-token-renewal",
            "A token renewal requires a token lifetime.",
        );
    }
    if !empty("auth-gen-token-secret") && token.is_empty() {
        add(
            "auth-gen-token-secret",
            "A token secret requires a token lifetime.",
        );
    }
    if !empty("port-share") && !get("proto").contains("tcp") {
        add(
            "port-share",
            "Port sharing is only supported when using tcp.",
        );
    }
}

/// PHP's `trim()`.
fn php_trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
}

/// `getInstanceById()`'s record of an MVC instance, in the shape the legacy code used.
fn instance_record(model: &Model, ctx: &Context, node: &Field) -> Map<String, Value> {
    let loose = |a: &str, b: &str| php::loose_eq(a.as_bytes(), b.as_bytes());
    let get = |tag: &str| value(node, tag);
    let (mut tls, mut tls_mode) = (Value::Null, Value::Null);
    if !php::empty(&get("tls_key")) {
        let key = model.get_node_by_reference(&format!("StaticKeys.StaticKey.{}", get("tls_key")));
        let of = |tag: &str| key.map(|key| value(key, tag)).unwrap_or_default();
        tls_mode = json!(of("mode"));
        tls = json!(php::base64_encode(of("key").as_bytes()));
    }
    let caref = if !php::empty(&get("ca")) {
        json!(get("ca"))
    } else {
        let mut found = Value::Null;
        for cert in ctx.document.root.children_named("cert") {
            if cert
                .child("refid")
                .is_some_and(|refid| loose(&get("cert"), &refid.text()))
            {
                found = json!(text(cert, "caref"));
            }
        }
        found
    };
    let local_group = if php::empty(&get("local_group")) {
        Value::Null
    } else {
        node.child("local_group")
            .map(|field| field.kind.node_data(&field.state, ctx))
            .and_then(|options| options.get(get("local_group")).cloned())
            .map_or(Value::Null, |option| option["value"].clone())
    };
    let mut found = Map::new();
    for (name, entry) in [
        ("role", json!(get("role"))),
        ("vpnid", json!(get("vpnid"))),
        ("authmode", json!(get("authmode"))),
        ("local_group", local_group),
        ("cso_login_matching", json!(get("username_as_common_name"))),
        ("strictusercn", json!(get("strictusercn"))),
        ("dev_mode", json!(get("dev_type"))),
        (
            "topology_subnet",
            json!(if get("topology") == "subnet" {
                "1"
            } else {
                "0"
            }),
        ),
        ("local_port", json!(get("port"))),
        ("protocol", json!(get("proto"))),
        (
            "mode",
            json!(if php::empty(&get("authmode")) {
                ""
            } else {
                "server_tls_user"
            }),
        ),
        ("reneg-sec", json!(get("reneg-sec"))),
        ("tls", tls),
        ("tlsmode", tls_mode),
        ("certref", json!(get("cert"))),
        ("caref", caref),
        ("cert_depth", json!(get("cert_depth"))),
        ("digest", json!(get("auth"))),
        ("description", json!(get("description"))),
        ("use_ocsp", json!(!php::empty(&get("use_ocsp")))),
        ("crypto", json!(get("data-ciphers-fallback"))),
    ] {
        found.insert(name.into(), entry);
    }
    found
}

/// `getInstanceById($server_id, $role)`: an enabled instance by vpnid or uuid, else a legacy
/// section by vpnid (enabled or not), in the shape the legacy code used.
pub fn instance_by_id(
    model: &Model,
    ctx: &Context,
    server_id: &str,
    role: Option<&str>,
) -> Option<Map<String, Value>> {
    let loose = |a: &str, b: &str| php::loose_eq(a.as_bytes(), b.as_bytes());
    let role_matches = |own: &str| role.is_none_or(|role| loose(role, own));
    let instances = model.get_node_by_reference("Instances.Instance")?;
    for (uuid, node) in instances.items() {
        let get = |tag: &str| value(node, tag);
        if php::empty(&get("enabled"))
            || !(loose(&get("vpnid"), server_id) || loose(server_id, uuid))
            || !role_matches(&get("role"))
        {
            continue;
        }
        return Some(instance_record(model, ctx, node));
    }
    for (own_role, item) in legacy_sections(ctx.document) {
        let Some(vpnid) = item.child("vpnid") else {
            continue;
        };
        if !loose(&vpnid.text(), server_id) || !role_matches(own_role) {
            continue;
        }
        let mut found = Map::new();
        found.insert("role".into(), json!(own_role));
        for (name, tag) in [
            ("vpnid", "vpnid"),
            ("authmode", "authmode"),
            ("local_group", "local_group"),
            ("cso_login_matching", "cso_login_matching"),
            ("strictusercn", "strictusercn"),
            ("dev_mode", "dev_mode"),
            ("topology_subnet", "topology_subnet"),
            ("local_port", "local_port"),
            ("protocol", "protocol"),
            ("mode", "mode"),
            ("reneg-sec", "reneg-sec"),
            ("tls", "tls"),
            ("tlsmode", "tlsmode"),
            ("certref", "certref"),
            ("caref", "caref"),
            ("cert_depth", "cert_depth"),
            ("description", "description"),
            ("compression", "compression"),
            ("crypto", "crypto"),
            ("digest", "digest"),
            ("interface", "interface"),
        ] {
            found.insert(name.into(), json!(text(item, tag)));
        }
        found.insert("use_ocsp".into(), json!(false));
        return Some(found);
    }
    None
}
