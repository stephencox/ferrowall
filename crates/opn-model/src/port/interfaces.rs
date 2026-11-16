use std::net::IpAddr;

use super::Context;

/// Leaf field types under `OPNsense/Interfaces/FieldTypes`.
///
/// Array fields (`NeighborField`, `NetworkInterfaceField`, `VipField`) are not
/// owned here. `type_name` is `.\ClassName` or `ClassName`.
pub fn validate(type_name: &str, value: &str, ctx: &Context<'_>) -> Option<Vec<String>> {
    let kind = kind_of(type_name)?;
    if value.is_empty() {
        return Some(Vec::new());
    }
    Some(match kind {
        Kind::Duid => duid_messages(value),
        Kind::IfDesc => if_desc_messages(value),
        Kind::VipNetwork => vip_network_messages(value, ctx),
        Kind::LinkAddress => link_address_messages(value, ctx),
        Kind::Dhcp4Request => dhcp4_request_messages(value),
        Kind::Dhcp4Send => dhcp4_send_messages(value),
        Kind::Dhcp6Request => dhcp6_messages(value, false),
        Kind::Dhcp6Send => dhcp6_messages(value, true),
        Kind::BridgeMember | Kind::VipInterface => interface_messages(value, ctx),
        // Device, lagg, and vlan options are device names. Media options are
        // media strings. Neither is an interface key. The live device list is
        // not loaded; do not fail closed on an empty catalog.
        Kind::Device | Kind::Lagg | Kind::Vlan | Kind::Media => Vec::new(),
        // Gateway names come from the routing table for one protocol. The live
        // gateway list is not loaded, and those names are not interface keys.
        Kind::Gateway => Vec::new(),
    })
}

/// These leaves do not rewrite their stored text. List normalization against a
/// live option catalog is skipped so an unknown device or gateway still round-trips.
pub fn normalize(type_name: &str, value: &str, _ctx: &Context<'_>) -> Option<String> {
    kind_of(type_name)?;
    Some(value.to_string())
}

enum Kind {
    BridgeMember,
    Device,
    Dhcp4Request,
    Dhcp4Send,
    Dhcp6Request,
    Dhcp6Send,
    Duid,
    Gateway,
    IfDesc,
    Lagg,
    LinkAddress,
    Media,
    VipInterface,
    VipNetwork,
    Vlan,
}

fn kind_of(type_name: &str) -> Option<Kind> {
    let name = type_name.strip_prefix(".\\").unwrap_or(type_name);
    Some(match name {
        "BridgeMemberField" => Kind::BridgeMember,
        "DeviceField" => Kind::Device,
        "Dhcp4RequestOptionsField" => Kind::Dhcp4Request,
        "Dhcp4SendOptionsField" => Kind::Dhcp4Send,
        "Dhcp6RequestOptionsField" => Kind::Dhcp6Request,
        "Dhcp6SendOptionsField" => Kind::Dhcp6Send,
        "DUIDField" => Kind::Duid,
        "GatewayField" => Kind::Gateway,
        "IfDescField" => Kind::IfDesc,
        "LaggInterfaceField" => Kind::Lagg,
        "LinkAddressField" => Kind::LinkAddress,
        "MediaTypesField" => Kind::Media,
        "VipInterfaceField" => Kind::VipInterface,
        "VipNetworkField" => Kind::VipNetwork,
        "VlanInterfaceField" => Kind::Vlan,
        _ => return None,
    })
}

fn duid_messages(value: &str) -> Vec<String> {
    if duid_ok(value) {
        Vec::new()
    } else {
        vec!["A valid DUID must be specified.".into()]
    }
}

/// `DUIDField::isValidDuid`: 6..=254 colon-separated octets, and a type byte
/// the PHP helper accepts (LLT/LL only with hardware type 1, EN, UUID, or the
/// old `??:00:??:04` form).
fn duid_ok(value: &str) -> bool {
    let parts: Vec<&str> = value.split(':').collect();
    if !(6..=254).contains(&parts.len()) {
        return false;
    }
    let Some(second) = hex_octet(parts[1]) else {
        return false;
    };
    let Some(fourth) = hex_octet(parts[3]) else {
        return false;
    };
    let type_ok = (second == 1 && fourth == 1)
        || (second == 3 && fourth == 1)
        || second == 4
        || second == 2
        || (second == 0 && fourth == 4);
    type_ok && parts.iter().all(|part| hex_octet(part).is_some())
}

/// One DUID component: hex digits whose value fits in a byte. Leading zeros
/// may make the text longer than two characters (`0001` is byte 1).
fn hex_octet(part: &str) -> Option<u32> {
    if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let significant = part.trim_start_matches('0');
    if significant.len() > 2 {
        return None;
    }
    if significant.is_empty() {
        return Some(0);
    }
    u32::from_str_radix(significant, 16).ok()
}

/// `IfDescField` is a `DescriptionField`: no newlines, no special controls,
/// and 1..=255 characters when the value is present. The model XML mask on
/// `descr` is not part of this class.
fn if_desc_messages(value: &str) -> Vec<String> {
    let mut messages = Vec::new();
    if value.contains(['\n', '\r']) {
        messages.push("Text may not contain newlines.".into());
    }
    if value
        .chars()
        .any(|ch| matches!(ch, '\0' | '\u{000b}' | '\u{000c}'))
    {
        messages.push("Text may not contain special control characters.".into());
    }
    let length = value.chars().count();
    if !(1..=255).contains(&length) {
        messages.push("Description should be a string between 1 and 255 characters.".into());
    }
    messages
}

/// `VipNetworkField` checks the parent pair, not the callback argument.
/// `subnet` and `subnet_bits` are read from siblings. A side that is absent
/// is this field's `value`. PHP skips `subnet_bits` when `subnet` is already
/// marked changed; that flag is not in `Context`, so both sides are checked.
fn vip_network_messages(value: &str, ctx: &Context<'_>) -> Vec<String> {
    let subnet_sibling = sibling(ctx, "subnet");
    let bits_sibling = sibling(ctx, "subnet_bits");
    let (subnet, bits) = match (subnet_sibling, bits_sibling) {
        (Some(subnet), Some(bits)) => (subnet, bits),
        (None, Some(bits)) => (value, bits),
        (Some(subnet), None) => (subnet, value),
        (None, None) if value.bytes().all(|byte| byte.is_ascii_digit()) => ("", value),
        (None, None) => (value, ""),
    };
    if subnet.is_empty() || !is_ip_address(subnet) {
        return vec!["A valid network address is required.".into()];
    }
    if bits.is_empty() || !is_subnet(&format!("{subnet}/{bits}")) {
        return vec!["A valid network subnet is required.".into()];
    }
    Vec::new()
}

/// `LinkAddressField` accepts a configured address key or any IP address.
/// Interface names use `interface_keys`. An empty key list skips membership so
/// a stored name round-trips. CARP keys (`{iface}_vip{vhid}`) are not in that
/// list. IP-alias keys are the address itself and pass the IP check.
fn link_address_messages(value: &str, ctx: &Context<'_>) -> Vec<String> {
    if is_ip_address(value) {
        return Vec::new();
    }
    if ctx.interface_keys.is_empty() || ctx.interface_keys.contains(&value) {
        return Vec::new();
    }
    vec!["A valid network address is required.".into()]
}

fn is_ip_address(value: &str) -> bool {
    value.parse::<IpAddr>().is_ok()
}

/// `Util::isSubnet`: exactly one slash, an IP, and a digit prefix length.
/// IPv6 allows 0..=128. IPv4 allows 0..=32. Host bits may be set.
fn is_subnet(network: &str) -> bool {
    let Some((address, bits)) = network.split_once('/') else {
        return false;
    };
    if network.matches('/').count() != 1 || !is_ip_address(address) {
        return false;
    }
    if bits.is_empty() || !bits.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let Ok(bits) = bits.parse::<u32>() else {
        return false;
    };
    if address.contains(':') {
        bits <= 128
    } else {
        bits <= 32
    }
}

/// Bridge members and VIP interfaces are config interface keys. `multiple`
/// splits on commas the way `BaseListField` does, without trimming. A single
/// select leaves `%s` blank (`Option [] not in list.`).
fn interface_messages(value: &str, ctx: &Context<'_>) -> Vec<String> {
    if ctx.interface_keys.is_empty() {
        return Vec::new();
    }
    let items: Vec<&str> = if ctx.multiple {
        value.split(',').collect()
    } else {
        vec![value]
    };
    let mut messages = Vec::new();
    for item in items {
        if ctx.interface_keys.contains(&item) {
            continue;
        }
        let shown = if ctx.multiple { item } else { "" };
        messages.push(format!("Option [{shown}] not in list."));
    }
    messages
}

fn sibling<'a>(ctx: &'a Context<'a>, name: &str) -> Option<&'a str> {
    ctx.siblings
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| *value)
}

fn dhcp4_request_messages(value: &str) -> Vec<String> {
    let mut messages = Vec::new();
    for line in value.split('\n') {
        let trimmed = php_trim_end(line);
        let mut parts = trimmed.splitn(2, ' ');
        let name = parts.next().unwrap_or("");
        let has_parameter = parts.next().is_some();
        if has_parameter || !DHCP4_OPTIONS.contains(&name) {
            messages.push(invalid_option(line));
        }
    }
    messages
}

/// Send options ignore the dhclient type code. The payload allows an optional
/// single pair of double quotes, then the character class in the PHP field.
fn dhcp4_send_messages(value: &str) -> Vec<String> {
    let mut messages = Vec::new();
    for line in value.split('\n') {
        let mut parts = line.splitn(2, ' ');
        let name = parts.next().unwrap_or("");
        let payload = strip_one_pair(php_trim(parts.next().unwrap_or("")));
        if !DHCP4_OPTIONS.contains(&name) || !dhcp4_payload_ok(payload) {
            messages.push(invalid_option(line));
        }
    }
    messages
}

fn dhcp4_payload_ok(payload: &str) -> bool {
    payload.chars().all(|ch| {
        ch.is_ascii_alphanumeric() || matches!(ch, ' ' | '.' | ',' | ':' | '_' | '+' | '-' | '\\')
    })
}

fn dhcp6_messages(value: &str, send: bool) -> Vec<String> {
    let mut messages = Vec::new();
    for line in value.split('\n') {
        let mut parts = line.splitn(2, ' ');
        let name = parts.next().unwrap_or("");
        let param = parts.next().unwrap_or("");
        let kind = if send {
            dhcp6_send_kind(name)
        } else {
            dhcp6_request_kind(name)
        };
        if !kind.is_some_and(|kind| dhcp6_param_ok(kind, param)) {
            messages.push(invalid_option(line));
        }
    }
    messages
}

enum Dhcp6Rule {
    Empty,
    Number,
    Auth,
    Raw,
}

fn dhcp6_request_kind(name: &str) -> Option<Dhcp6Rule> {
    match name {
        "domain-name-servers"
        | "domain-name"
        | "ntp-servers"
        | "refreshtime"
        | "sip-server-address"
        | "sip-server-domain-name"
        | "nis-server-address"
        | "nis-domain-name"
        | "nisp-server-address"
        | "nisp-domain-name"
        | "bcmcs-server-address"
        | "bcmcs-server-domain-name" => Some(Dhcp6Rule::Empty),
        _ => None,
    }
}

fn dhcp6_send_kind(name: &str) -> Option<Dhcp6Rule> {
    match name {
        "authentication" => Some(Dhcp6Rule::Auth),
        "ia-pd" | "ia-na" => Some(Dhcp6Rule::Number),
        "raw-option" => Some(Dhcp6Rule::Raw),
        // Request options do not include this; send options require an empty payload.
        "rapid-commit" => Some(Dhcp6Rule::Empty),
        other => dhcp6_request_kind(other),
    }
}

fn dhcp6_param_ok(kind: Dhcp6Rule, param: &str) -> bool {
    match kind {
        Dhcp6Rule::Empty => param.is_empty(),
        Dhcp6Rule::Number => !param.is_empty() && param.bytes().all(|byte| byte.is_ascii_digit()),
        Dhcp6Rule::Auth => {
            !param.is_empty()
                && param
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
        }
        Dhcp6Rule::Raw => raw_option_param(param),
    }
}

/// `raw-option` pattern: `/^[0-9]+\s+([0-9a-f]{2}:)+([0-9a-f]{2})$/i`.
fn raw_option_param(param: &str) -> bool {
    let bytes = param.as_bytes();
    let mut index = 0;
    if !bytes.first().is_some_and(|byte| byte.is_ascii_digit()) {
        return false;
    }
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    let space_at = index;
    while index < bytes.len() && is_php_whitespace(bytes[index]) {
        index += 1;
    }
    if index == space_at {
        return false;
    }
    hex_pairs(&bytes[index..])
}

fn is_php_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

fn hex_pairs(bytes: &[u8]) -> bool {
    if bytes.len() < 5 || !((bytes.len() + 1).is_multiple_of(3)) {
        return false;
    }
    let mut index = 0;
    let mut groups = 0;
    while index < bytes.len() {
        if index + 1 >= bytes.len()
            || !bytes[index].is_ascii_hexdigit()
            || !bytes[index + 1].is_ascii_hexdigit()
        {
            return false;
        }
        index += 2;
        groups += 1;
        if index == bytes.len() {
            break;
        }
        if bytes[index] != b':' {
            return false;
        }
        index += 1;
    }
    groups >= 2
}

fn invalid_option(line: &str) -> String {
    format!("Invalid option or parameters \"{line}\".")
}

fn strip_one_pair(payload: &str) -> &str {
    if payload.starts_with('"') && payload.ends_with('"') && payload.len() >= 2 {
        &payload[1..payload.len() - 1]
    } else if payload == "\"" {
        ""
    } else {
        payload
    }
}

/// PHP `trim` / `rtrim` default mask: space, `\\n`, `\\r`, `\\t`, vertical tab, NUL.
fn php_trim(value: &str) -> &str {
    php_trim_end(php_trim_start(value))
}

fn php_trim_start(value: &str) -> &str {
    value.trim_start_matches(php_trim_char)
}

fn php_trim_end(value: &str) -> &str {
    value.trim_end_matches(php_trim_char)
}

fn php_trim_char(ch: char) -> bool {
    matches!(ch, ' ' | '\n' | '\r' | '\t' | '\u{000b}' | '\0')
}

/// Names shared by `Dhcp4RequestOptionsField` and `Dhcp4SendOptionsField`.
const DHCP4_OPTIONS: &[&str] = &[
    "subnet-mask",
    "time-offset",
    "routers",
    "time-servers",
    "ien116-name-servers",
    "domain-name-servers",
    "log-servers",
    "cookie-servers",
    "lpr-servers",
    "impress-servers",
    "resource-location-servers",
    "host-name",
    "boot-size",
    "merit-dump",
    "domain-name",
    "swap-server",
    "root-path",
    "extensions-path",
    "ip-forwarding",
    "non-local-source-routing",
    "policy-filter",
    "max-dgram-reassembly",
    "default-ip-ttl",
    "path-mtu-aging-timeout",
    "path-mtu-plateau-table",
    "interface-mtu",
    "all-subnets-local",
    "broadcast-address",
    "perform-mask-discovery",
    "mask-supplier",
    "router-discovery",
    "router-solicitation-address",
    "static-routes",
    "trailer-encapsulation",
    "arp-cache-timeout",
    "ieee802-3-encapsulation",
    "default-tcp-ttl",
    "tcp-keepalive-interval",
    "tcp-keepalive-garbage",
    "nis-domain",
    "nis-servers",
    "ntp-servers",
    "vendor-encapsulated-options",
    "netbios-name-servers",
    "netbios-dd-server",
    "netbios-node-type",
    "netbios-scope",
    "font-servers",
    "x-display-manager",
    "dhcp-requested-address",
    "dhcp-lease-time",
    "dhcp-option-overload",
    "dhcp-message-type",
    "dhcp-server-identifier",
    "dhcp-parameter-request-list",
    "dhcp-message",
    "dhcp-max-message-size",
    "dhcp-renewal-time",
    "dhcp-rebinding-time",
    "dhcp-class-identifier",
    "dhcp-client-identifier",
    "option-62",
    "option-63",
    "nisplus-domain",
    "nisplus-servers",
    "tftp-server-name",
    "bootfile-name",
    "mobile-ip-home-agent",
    "smtp-server",
    "pop-server",
    "nntp-server",
    "www-server",
    "finger-server",
    "irc-server",
    "streettalk-server",
    "streettalk-directory-assistance-server",
    "user-class",
    "option-78",
    "option-79",
    "option-80",
    "option-81",
    "option-82",
    "option-83",
    "option-84",
    "nds-servers",
    "nds-tree-name",
    "nds-context",
    "option-88",
    "option-89",
    "option-90",
    "option-91",
    "option-92",
    "option-93",
    "option-94",
    "option-95",
    "option-96",
    "option-97",
    "option-98",
    "option-99",
    "option-100",
    "option-101",
    "option-102",
    "option-103",
    "option-104",
    "option-105",
    "option-106",
    "option-107",
    "option-108",
    "option-109",
    "option-110",
    "option-111",
    "option-112",
    "option-113",
    "url",
    "option-115",
    "option-116",
    "option-117",
    "option-118",
    "domain-search",
    "option-120",
    "classless-routes",
    "option-122",
    "option-123",
    "option-124",
    "option-125",
    "option-126",
    "option-127",
    "option-128",
    "option-129",
    "option-130",
    "option-131",
    "option-132",
    "option-133",
    "option-134",
    "option-135",
    "option-136",
    "option-137",
    "option-138",
    "option-139",
    "option-140",
    "option-141",
    "option-142",
    "option-143",
    "option-144",
    "option-145",
    "option-146",
    "option-147",
    "option-148",
    "option-149",
    "option-150",
    "option-151",
    "option-152",
    "option-153",
    "option-154",
    "option-155",
    "option-156",
    "option-157",
    "option-158",
    "option-159",
    "option-160",
    "option-161",
    "option-162",
    "option-163",
    "option-164",
    "option-165",
    "option-166",
    "option-167",
    "option-168",
    "option-169",
    "option-170",
    "option-171",
    "option-172",
    "option-173",
    "option-174",
    "option-175",
    "option-176",
    "option-177",
    "option-178",
    "option-179",
    "option-180",
    "option-181",
    "option-182",
    "option-183",
    "option-184",
    "option-185",
    "option-186",
    "option-187",
    "option-188",
    "option-189",
    "option-190",
    "option-191",
    "option-192",
    "option-193",
    "option-194",
    "option-195",
    "option-196",
    "option-197",
    "option-198",
    "option-199",
    "option-200",
    "option-201",
    "option-202",
    "option-203",
    "option-204",
    "option-205",
    "option-206",
    "option-207",
    "option-208",
    "option-209",
    "option-210",
    "option-211",
    "option-212",
    "option-213",
    "option-214",
    "option-215",
    "option-216",
    "option-217",
    "option-218",
    "option-219",
    "option-220",
    "option-221",
    "option-222",
    "option-223",
    "option-224",
    "option-225",
    "option-226",
    "option-227",
    "option-228",
    "option-229",
    "option-230",
    "option-231",
    "option-232",
    "option-233",
    "option-234",
    "option-235",
    "option-236",
    "option-237",
    "option-238",
    "option-239",
    "option-240",
    "option-241",
    "option-242",
    "option-243",
    "option-244",
    "option-245",
    "option-246",
    "option-247",
    "option-248",
    "option-249",
    "option-250",
    "option-251",
    "option-252",
    "option-253",
    "option-254",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx<'a>(keys: &'a [&'a str]) -> Context<'a> {
        Context {
            interface_keys: keys,
            ..Context::default()
        }
    }

    #[test]
    fn duid_matches_php_types_and_length() {
        let ctx = Context::default();
        for value in [
            "00:01:00:01:aa:bb:cc:dd:ee:ff",
            "00:02:00:00:11:22",
            "00:03:00:01:aa:bb",
            "00:04:11:22:33:44",
            "00:00:00:04:aa:bb",
            "0:1:0:1:a:b",
            "00:01:00:01:0001:bb",
        ] {
            assert!(
                validate("DUIDField", value, &ctx).unwrap().is_empty(),
                "{value}"
            );
            assert_eq!(normalize(".\\DUIDField", value, &ctx).unwrap(), value);
        }
        for value in [
            "00:01:00:06:aa:bb",
            "00:01:00:01:gg:bb",
            "00:01:00:01:100:bb",
            "00:01:00:01:aa",
        ] {
            assert_eq!(
                validate(".\\DUIDField", value, &ctx).unwrap(),
                vec!["A valid DUID must be specified.".to_string()],
                "{value}"
            );
        }
        assert!(validate("DUIDField", "", &ctx).unwrap().is_empty());
        let mut parts = vec!["00", "04", "00", "00"];
        while parts.len() < 254 {
            parts.push("aa");
        }
        assert!(validate("DUIDField", &parts.join(":"), &ctx)
            .unwrap()
            .is_empty());
        parts.push("aa");
        assert_eq!(
            validate("DUIDField", &parts.join(":"), &ctx).unwrap(),
            vec!["A valid DUID must be specified.".to_string()]
        );
    }

    #[test]
    fn if_desc_length_and_newlines() {
        let ctx = Context::default();
        assert!(validate("IfDescField", "", &ctx).unwrap().is_empty());
        assert!(validate(".\\IfDescField", "LAN 1", &ctx)
            .unwrap()
            .is_empty());
        assert!(validate("IfDescField", &"a".repeat(255), &ctx)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate("IfDescField", &"a".repeat(256), &ctx).unwrap(),
            vec!["Description should be a string between 1 and 255 characters.".to_string()]
        );
        assert_eq!(
            validate("IfDescField", "a\nb", &ctx).unwrap(),
            vec!["Text may not contain newlines.".to_string()]
        );
        assert_eq!(
            validate("IfDescField", "a\rb", &ctx).unwrap(),
            vec!["Text may not contain newlines.".to_string()]
        );
        assert_eq!(normalize("IfDescField", "kept", &ctx).unwrap(), "kept");
    }

    #[test]
    fn vip_network_and_link_address() {
        let bits = Context {
            siblings: &[("subnet_bits", "24")],
            ..Context::default()
        };
        assert!(validate("VipNetworkField", "10.0.0.1", &bits)
            .unwrap()
            .is_empty());
        assert!(validate(".\\VipNetworkField", "10.0.0.1", &bits)
            .unwrap()
            .is_empty());
        let wide = Context {
            siblings: &[("subnet", "2001:db8::1"), ("subnet_bits", "64")],
            ..Context::default()
        };
        assert!(validate("VipNetworkField", "2001:db8::1", &wide)
            .unwrap()
            .is_empty());
        let bad_bits = Context {
            siblings: &[("subnet", "10.0.0.1")],
            ..Context::default()
        };
        assert_eq!(
            validate("VipNetworkField", "33", &bad_bits).unwrap(),
            vec!["A valid network subnet is required.".to_string()]
        );
        assert_eq!(
            validate("VipNetworkField", "not-an-ip", &bits).unwrap(),
            vec!["A valid network address is required.".to_string()]
        );
        assert!(validate("VipNetworkField", "", &bits).unwrap().is_empty());

        let open = Context::default();
        assert!(validate("LinkAddressField", "10.1.2.3", &open)
            .unwrap()
            .is_empty());
        assert!(validate("LinkAddressField", "wan", &open)
            .unwrap()
            .is_empty());
        assert!(validate("LinkAddressField", "wan", &ctx(&["wan", "lan"]))
            .unwrap()
            .is_empty());
        assert!(validate("LinkAddressField", "10.1.2.3", &ctx(&["lan"]))
            .unwrap()
            .is_empty());
        assert_eq!(
            validate("LinkAddressField", "opt1", &ctx(&["wan", "lan"])).unwrap(),
            vec!["A valid network address is required.".to_string()]
        );
        assert_eq!(normalize("LinkAddressField", "wan", &open).unwrap(), "wan");
    }

    #[test]
    fn dhcp_send_option_from_php_pattern() {
        let ctx = Context::default();
        let raw = "raw-option 15 00:01:ff";
        assert!(validate("Dhcp6SendOptionsField", raw, &ctx)
            .unwrap()
            .is_empty());
        assert_eq!(
            normalize(".\\Dhcp6SendOptionsField", raw, &ctx).unwrap(),
            raw
        );
        assert_eq!(
            validate("Dhcp6SendOptionsField", "raw-option 15 zz", &ctx).unwrap(),
            vec!["Invalid option or parameters \"raw-option 15 zz\".".to_string()]
        );
        assert!(
            validate("Dhcp6SendOptionsField", "ia-pd 1\nrapid-commit", &ctx)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            validate("Dhcp6SendOptionsField", "rapid-commit now", &ctx).unwrap(),
            vec!["Invalid option or parameters \"rapid-commit now\".".to_string()]
        );
        let v4 = "host-name \"firewall\"\ndomain-name-servers 8.8.8.8";
        assert!(validate(".\\Dhcp4SendOptionsField", v4, &ctx)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate("Dhcp4SendOptionsField", "url http://example", &ctx).unwrap(),
            vec!["Invalid option or parameters \"url http://example\".".to_string()]
        );
        assert!(
            validate("Dhcp4RequestOptionsField", "routers\ndomain-name", &ctx)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            validate("Dhcp4RequestOptionsField", "routers 1.2.3.4", &ctx).unwrap(),
            vec!["Invalid option or parameters \"routers 1.2.3.4\".".to_string()]
        );
        assert!(
            validate("Dhcp6RequestOptionsField", "domain-name-servers", &ctx)
                .unwrap()
                .is_empty()
        );
        assert!(validate("Dhcp4SendOptionsField", "", &ctx)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn interface_keys_apply_only_to_interface_selectors() {
        let keys = ctx(&["wan", "lan"]);
        let multiple = Context {
            interface_keys: &["wan", "lan"],
            multiple: true,
            ..Context::default()
        };
        assert!(validate("BridgeMemberField", "wan,lan", &multiple)
            .unwrap()
            .is_empty());
        assert_eq!(
            validate("BridgeMemberField", "wan,opt1", &multiple).unwrap(),
            vec!["Option [opt1] not in list.".to_string()]
        );
        assert!(validate("BridgeMemberField", "opt1", &Context::default())
            .unwrap()
            .is_empty());
        assert_eq!(
            validate(".\\VipInterfaceField", "opt1", &keys).unwrap(),
            vec!["Option [] not in list.".to_string()]
        );
        assert!(validate("VipInterfaceField", "lan", &keys)
            .unwrap()
            .is_empty());
        for (type_name, value) in [
            ("DeviceField", "igb0"),
            ("LaggInterfaceField", "igb0,igb1"),
            ("VlanInterfaceField", "em0"),
            ("MediaTypesField", "1000baseT full-duplex"),
            ("GatewayField", "WAN_GW"),
        ] {
            assert!(
                validate(type_name, value, &keys).unwrap().is_empty(),
                "{type_name}"
            );
            assert_eq!(normalize(type_name, value, &keys).unwrap(), value);
        }
        assert!(validate("NeighborField", "aa:bb", &keys).is_none());
        assert!(validate("NetworkInterfaceField", "lan", &keys).is_none());
        assert!(validate(".\\VipField", "x", &keys).is_none());
        assert!(normalize("TextField", "x", &keys).is_none());
    }
}
