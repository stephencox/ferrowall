//! Model-level `performValidation()` rules of `OpenVPN.php` and
//! `Swanctl.php` that the field types alone do not express. They run on the
//! item being added or set, like PHP's "changed items only" loop.

use opn_model::{Document, NodeValue};

use super::meta::leaf_text;

fn empty(text: &str) -> bool {
    text.is_empty() || text == "0"
}

fn family(value: &str) -> &'static str {
    if value.is_empty() {
        "-"
    } else if value.find(':').is_some_and(|at| at > 0) {
        "inet6"
    } else {
        "inet"
    }
}

fn ipv4(text: &str) -> Option<u32> {
    text.trim().parse::<std::net::Ipv4Addr>().ok().map(u32::from)
}

fn in_cidr(address: &str, cidr: &str) -> bool {
    let Some((net, bits)) = cidr.split_once('/') else {
        return false;
    };
    let (Some(address), Some(net), Ok(bits)) = (ipv4(address), ipv4(net), bits.trim().parse::<u32>()) else {
        return false;
    };
    let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits.min(32)) };
    address & mask == net & mask
}

/// `(field, message)` pairs for one item of `path` in the model mounted at `mount`.
pub fn item_issues(mount: &str, path: &str, nodes: &[(String, NodeValue)], document: &Document) -> Vec<(String, String)> {
    let field = |name: &str| leaf_text(nodes, name);
    let mut out: Vec<(String, String)> = Vec::new();
    let mut push = |name: &str, message: &str| out.push((name.to_string(), message.to_string()));
    match (mount, path) {
        ("//OPNsense/OpenVPN", "Instances.Instance") => {
            let role = field("role");
            if role == "client" {
                if field("remote").is_empty() {
                    push("remote", "Remote required");
                }
                if field("username").is_empty() != field("password").is_empty() {
                    push("username", "When using password authentication, both username and password are required");
                }
                if field("cert").is_empty() && field("ca").is_empty() {
                    push("cert", "When no certificate is provided a CA needs to be provided.");
                }
            } else if role == "server" {
                let dev = field("dev_type");
                if dev == "tun" || dev == "ovpn" {
                    if field("server").is_empty() && field("server_ipv6").is_empty() {
                        push("server", "At least one IPv4 or IPv6 tunnel network is required.");
                        push("server_ipv6", "At least one IPv4 or IPv6 tunnel network is required.");
                    }
                    if let Some((_, bits)) = field("server").split_once('/') {
                        if bits.trim().parse::<u32>().unwrap_or(0) > 29 && !(dev == "tun" && field("topology") == "p2p") {
                            push("server", "Server directive must define a subnet of /29 or lower unless topology equals p2p.");
                        }
                    }
                } else if dev == "tap" {
                    let gateway = field("bridge_gateway");
                    let pool = field("bridge_pool");
                    if !(gateway.is_empty() ^ empty(&pool)) {
                        push("bridge_gateway", "When specifying a bridge gateway, a pool should also be provided.");
                    } else if !pool.is_empty() {
                        let parts: Vec<&str> = pool.split('-').map(str::trim).collect();
                        if parts.len() != 2 || ipv4(parts[0]).is_none() || ipv4(parts[1]).is_none() {
                            push("bridge_pool", "Invalid range provided.");
                        } else if !in_cidr(parts[0], &gateway) || !in_cidr(parts[1], &gateway) {
                            push("bridge_pool", "Range does not match specified subnet.");
                        }
                    }
                }
                if field("verify_client_cert") != "none" {
                    if field("cert").is_empty() {
                        push("verify_client_cert", "To validate a certificate one has to be provided.");
                    }
                } else if field("authmode").is_empty() {
                    push("verify_client_cert", "Please select an authentication option, at least one type of authentication is required.");
                }
                if !empty(&field("username_as_common_name")) && field("authmode").is_empty() {
                    push("authmode", "Username as CN requires one or more authentication modes.");
                }
                let token = field("auth-gen-token");
                if !empty(&token) && field("reneg-sec") == "0" {
                    push("auth-gen-token", "A token lifetime requires a non zero Renegotiate time.");
                } else if token == "0" && field("reneg-sec") == "0" {
                    push("auth-gen-token", "A disabled renegotiation time requires a token lifetime.");
                }
                if !empty(&field("auth-gen-token-renewal")) && token.is_empty() {
                    push("auth-gen-token-renewal", "A token renewal requires a token lifetime.");
                }
                if !field("auth-gen-token-secret").is_empty() && token.is_empty() {
                    push("auth-gen-token-secret", "A token secret requires a token lifetime.");
                }
                if !field("port-share").is_empty() && !field("proto").contains("tcp") {
                    push("port-share", "Port sharing is only supported when using tcp.");
                }
            }
            let cert = field("cert");
            if !cert.is_empty() && field("ca").is_empty() {
                let caref = document
                    .root
                    .children_named("cert")
                    .find(|item| item.child("refid").map(|node| node.text()).as_deref() == Some(cert.as_str()))
                    .and_then(|item| item.child("caref").map(|node| node.text()));
                let found = caref.is_some_and(|caref| document.root.children_named("ca").any(|ca| ca.child("refid").map(|node| node.text()) == Some(caref.clone())));
                if !found {
                    push("cert", "Unable to locate a CA for this certificate.");
                }
            }
            let number = |name: &str| field(name).parse::<f64>().unwrap_or(0.0);
            if number("keepalive_timeout") < number("keepalive_interval") * 2.0 || field("keepalive_timeout").is_empty() != field("keepalive_interval").is_empty() {
                push("keepalive_timeout", "Timeout must be at least twice the interval value.");
            }
            let dev = field("dev_type");
            let flags = field("various_flags");
            let fast_io = flags.split(',').any(|flag| flag == "fast-io");
            if dev == "ovpn" && !field("proto").contains("udp") {
                push("proto", "DCO type instances only support UDP mode.");
            }
            if dev == "ovpn" && !empty(&field("fragment")) {
                push("fragment", "DCO type instances do not support fragment size.");
            }
            if dev == "ovpn" && fast_io {
                push("various_flags", "DCO type instances do not support fast-io.");
            }
            if !field("proto").starts_with("udp") && fast_io {
                push("various_flags", "fast-io requires UDP.");
            }
        }
        ("//OPNsense/Swanctl", "VTIs.VTI") if field("origin") != "legacy" => {
            if field("local").is_empty() != field("remote").is_empty() {
                push("local", "A local and remote address should be provided or both should be left empty");
            }
            for (left, right) in [("local", "remote"), ("tunnel_local", "tunnel_remote"), ("tunnel_local2", "tunnel_remote2")] {
                if family(&field(left)) != family(&field(right)) {
                    push(left, "Protocol families should match");
                }
            }
        }
        ("//OPNsense/Swanctl", "SPDs.SPD") if field("reqid").is_empty() == field("connection_child").is_empty() => {
            push("connection_child", "Either reqid or child must be set");
        }
        ("//OPNsense/Swanctl", "remotes.remote") if !field("cacerts").is_empty() && !field("certs").is_empty() => {
            push("certs", "Either match on a certificate or an autority, but not both.");
        }
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nodes(pairs: &[(&str, &str)]) -> Vec<(String, NodeValue)> {
        pairs.iter().map(|(key, value)| (key.to_string(), NodeValue::Leaf(value.to_string()))).collect()
    }

    #[test]
    fn openvpn_server_rules() {
        let document = Document::parse("<opnsense/>").unwrap();
        let issues = item_issues("//OPNsense/OpenVPN", "Instances.Instance", &nodes(&[("role", "server"), ("dev_type", "tun"), ("verify_client_cert", "require"), ("proto", "udp")]), &document);
        let fields: Vec<&str> = issues.iter().map(|(field, _)| field.as_str()).collect();
        assert_eq!(fields, ["server", "server_ipv6", "verify_client_cert"]);
        let vti = item_issues("//OPNsense/Swanctl", "VTIs.VTI", &nodes(&[("local", "10.0.0.1"), ("remote", "fd00::1"), ("origin", "vti")]), &document);
        assert_eq!(vti, [("local".to_string(), "Protocol families should match".to_string())]);
    }
}
