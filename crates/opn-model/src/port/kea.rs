use super::Context;

/// `.\KeaPoolsField`, `.\KeaStaticRoutesField`, `.\KeaClasslessStaticRouteField`,
/// and `.\KeaOptionDataField`. The `.\` prefix is optional.
pub fn validate(type_name: &str, value: &str, ctx: &Context<'_>) -> Option<Vec<String>> {
    let name = field_name(type_name)?;
    // PHP skips the callback when the stored value is null or `""`.
    // Required-field messages come from the base field, not these types.
    if value.is_empty() {
        return Some(Vec::new());
    }
    Some(match name {
        "KeaPoolsField" => pools(value, ctx),
        "KeaStaticRoutesField" => static_routes(value),
        "KeaClasslessStaticRouteField" => classless_routes(value),
        "KeaOptionDataField" => option_data(value, ctx),
        _ => return None,
    })
}

/// None of these fields rewrite the stored value. `encodeValue()` is config
/// generation, not `setValue()`.
pub fn normalize(type_name: &str, value: &str, _ctx: &Context<'_>) -> Option<String> {
    field_name(type_name).map(|_| value.to_string())
}

fn field_name(type_name: &str) -> Option<&str> {
    let name = type_name.strip_prefix(".\\").unwrap_or(type_name);
    matches!(
        name,
        "KeaPoolsField"
            | "KeaStaticRoutesField"
            | "KeaClasslessStaticRouteField"
            | "KeaOptionDataField"
    )
    .then_some(name)
}

fn pools(value: &str, ctx: &Context<'_>) -> Vec<String> {
    let mut messages = Vec::new();
    let dynamic = sibling(ctx, "dynamic_prefix").unwrap_or("");
    if !dynamic.is_empty() && dynamic != "0" {
        messages.push(
            "Pools cannot be configured when dynamic prefix is enabled, they are automatically generated.".into(),
        );
        return messages;
    }
    let parent = sibling(ctx, "subnet").unwrap_or("");
    for entry in value.split('\n') {
        if entry.is_empty() {
            continue;
        }
        let parts: Vec<&str> = entry.split('-').collect();
        let valid = if parts.len() == 2 {
            ip_address(php_trim(parts[0])) && ip_address(php_trim(parts[1]))
        } else {
            parts.len() == 1 && subnet(parts[0])
        };
        if !valid {
            messages.push(format!("Entry \"{entry}\" is not a valid range or subnet."));
            continue;
        }
        if parent.is_empty() {
            continue;
        }
        let addresses = if parts.len() == 2 {
            vec![php_trim(parts[0]).to_string(), php_trim(parts[1]).to_string()]
        } else {
            match cidr_bounds(php_trim(parts[0])) {
                Some((start, end)) => vec![start, end],
                None => Vec::new(),
            }
        };
        if addresses.iter().any(|addr| !addr_in_cidr(addr, parent)) {
            messages.push(format!("Pool \"{entry}\" not in specified subnet."));
        }
    }
    messages
}

fn cidr_bounds(cidr: &str) -> Option<(String, String)> {
    let (addr, prefix) = cidr.split_once('/')?;
    let bits: u32 = prefix.parse().ok()?;
    if let Ok(ip) = addr.parse::<std::net::Ipv4Addr>() {
        if bits > 32 {
            return None;
        }
        let ip = u32::from(ip);
        let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
        let start = ip & mask;
        let end = start | !mask;
        return Some((
            std::net::Ipv4Addr::from(start).to_string(),
            std::net::Ipv4Addr::from(end).to_string(),
        ));
    }
    if let Ok(ip) = addr.parse::<std::net::Ipv6Addr>() {
        if bits > 128 {
            return None;
        }
        let ip = u128::from(ip);
        let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
        let start = ip & mask;
        let end = start | !mask;
        return Some((
            std::net::Ipv6Addr::from(start).to_string(),
            std::net::Ipv6Addr::from(end).to_string(),
        ));
    }
    None
}

fn addr_in_cidr(addr: &str, cidr: &str) -> bool {
    let Some((net, prefix)) = cidr.split_once('/') else {
        return false;
    };
    let Ok(bits) = prefix.parse::<u32>() else {
        return false;
    };
    if let (Ok(ip), Ok(network)) = (addr.parse::<std::net::Ipv4Addr>(), net.parse::<std::net::Ipv4Addr>()) {
        if bits > 32 {
            return false;
        }
        let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
        return (u32::from(ip) & mask) == (u32::from(network) & mask);
    }
    if let (Ok(ip), Ok(network)) = (addr.parse::<std::net::Ipv6Addr>(), net.parse::<std::net::Ipv6Addr>()) {
        if bits > 128 {
            return false;
        }
        let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
        return (u128::from(ip) & mask) == (u128::from(network) & mask);
    }
    false
}

fn static_routes(value: &str) -> Vec<String> {
    let entries: Vec<&str> = value.split(',').map(php_trim).collect();
    let mut messages = Vec::new();
    let mut index = 0;
    while index < entries.len() {
        let dest = entries[index];
        let router = entries.get(index + 1).copied().unwrap_or("");
        if !ip_address(dest) || !ip_address(router) {
            messages.push(format!(
                "Entry \"{dest},{router}\" is not a valid dest-ip,router-ip pair."
            ));
        }
        index += 2;
    }
    messages
}

fn classless_routes(value: &str) -> Vec<String> {
    let mut messages = Vec::new();
    for item in value.split(',') {
        let entries: Vec<&str> = item.split('-').map(php_trim).collect();
        let dest = entries.first().copied().unwrap_or("");
        let router = entries.get(1).copied().unwrap_or("");
        let network = dest.split('/').next().unwrap_or("");
        if entries.len() != 2 || !subnet_strict(dest) || !ipv4(network) || !ipv4(router) {
            messages.push(format!(
                "Entry \"{dest},{router}\" is not a valid dest_net - router_ip pair."
            ));
        }
    }
    messages
}

/// `CodeSource`, `EncodingSource`, and `OptionSpace` are field attributes.
/// They are not sibling values. When those names are present in `ctx.siblings`
/// they select the source field and option space; otherwise the PHP defaults
/// apply (`code`, `encoding`, `dhcp4`).
fn option_data(value: &str, ctx: &Context<'_>) -> Vec<String> {
    let Some(encoding) = sibling(ctx, sibling(ctx, "EncodingSource").unwrap_or("encoding")) else {
        return vec!["Unsupported encoding type. Use hex for complex options.".into()];
    };
    if !known_encoding(encoding) {
        return vec!["Unsupported encoding type. Use hex for complex options.".into()];
    }
    if let Some(message) = rejected_encoding(encoding, ctx) {
        return vec![message];
    }
    match encoding {
        "hex" => hex_value(value),
        "ipv4-address" => ip_list(value, false),
        "ipv6-address" => ip_list(value, true),
        "uint8" => uint_value(value, 8),
        "uint16" => uint_value(value, 16),
        "uint32" => uint_value(value, 32),
        "int32" => int32_value(value),
        "boolean" => boolean_value(value),
        "string" => string_value(value),
        "fqdn" => fqdn_value(value),
        _ => vec!["Unsupported encoding type. Use hex for complex options.".into()],
    }
}

fn rejected_encoding(encoding: &str, ctx: &Context<'_>) -> Option<String> {
    // Hex is the bailout for unknown and complex options.
    if encoding == "hex" {
        return None;
    }
    let code_key = sibling(ctx, "CodeSource").unwrap_or("code");
    let code = php_int(sibling(ctx, code_key).unwrap_or(""));
    match allowed_encoding(option_space(ctx), code) {
        Some(allowed) if allowed == encoding => None,
        Some(allowed) => Some(format!(
            "Encoding '{encoding}' is not valid for option {code}, use {allowed} or hex."
        )),
        None => Some(format!(
            "Encoding '{encoding}' is not valid for this DHCP option, use hex instead."
        )),
    }
}

fn option_space(ctx: &Context<'_>) -> &'static str {
    match sibling(ctx, "OptionSpace").or_else(|| sibling(ctx, "option_space")) {
        Some("dhcp6") => "dhcp6",
        _ => "dhcp4",
    }
}

fn known_encoding(encoding: &str) -> bool {
    matches!(
        encoding,
        "hex"
            | "ipv4-address"
            | "ipv6-address"
            | "uint8"
            | "uint16"
            | "uint32"
            | "int32"
            | "boolean"
            | "string"
            | "fqdn"
    )
}

fn hex_value(data: &str) -> Vec<String> {
    let bytes = data.as_bytes();
    if !bytes.is_empty()
        && bytes.len().is_multiple_of(2)
        && bytes.iter().all(|byte| byte.is_ascii_hexdigit())
    {
        Vec::new()
    } else {
        vec!["Hex value must contain valid hexadecimal byte pairs.".into()]
    }
}

fn ip_list(data: &str, v6: bool) -> Vec<String> {
    let mut messages = Vec::new();
    for ip in data.split(',').map(php_trim).filter(|ip| !ip.is_empty()) {
        let valid = if v6 { ipv6(ip) } else { ipv4(ip) };
        if !valid {
            let family = if v6 { "IPv6" } else { "IPv4" };
            messages.push(format!("Invalid {family} address: {ip}"));
        }
    }
    messages
}

fn uint_value(data: &str, bits: u32) -> Vec<String> {
    if data.is_empty() || !data.bytes().all(|byte| byte.is_ascii_digit()) {
        return vec!["Value must be a positive integer.".into()];
    }
    let max = (1u128 << bits) - 1;
    match unsigned(data) {
        Some(number) if number <= max => Vec::new(),
        _ => vec![format!("Value exceeds {bits}-bit limit.")],
    }
}

fn int32_value(data: &str) -> Vec<String> {
    let digits = data.strip_prefix('-').unwrap_or(data);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return vec!["Value must be an integer.".into()];
    }
    match signed(data) {
        Some(number) if (-2_147_483_648..=2_147_483_647).contains(&number) => Vec::new(),
        _ => vec!["Value exceeds int32 range.".into()],
    }
}

fn boolean_value(data: &str) -> Vec<String> {
    let data = php_trim(data).to_ascii_lowercase();
    if matches!(data.as_str(), "true" | "false" | "0" | "1") {
        Vec::new()
    } else {
        vec!["Boolean must be true/false or 0/1.".into()]
    }
}

fn string_value(data: &str) -> Vec<String> {
    if data.contains(['\'', '"']) {
        vec!["String must not contain quotes.".into()]
    } else {
        Vec::new()
    }
}

fn fqdn_value(data: &str) -> Vec<String> {
    let labels = data.split('.').collect::<Vec<_>>();
    let valid = !labels.is_empty()
        && labels.iter().all(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        });
    if valid {
        Vec::new()
    } else {
        vec!["Invalid FQDN.".into()]
    }
}

fn sibling<'a>(ctx: &Context<'a>, name: &str) -> Option<&'a str> {
    ctx.siblings
        .iter()
        .find_map(|(key, value)| (*key == name).then_some(*value))
}

/// PHP `(int)` cast: skip leading spaces, optional sign, then digits.
fn php_int(value: &str) -> i64 {
    let bytes = value.as_bytes();
    let mut index = 0;
    while index < bytes.len()
        && matches!(
            bytes[index],
            b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c'
        )
    {
        index += 1;
    }
    let mut sign = 1i64;
    if index < bytes.len() && (bytes[index] == b'+' || bytes[index] == b'-') {
        if bytes[index] == b'-' {
            sign = -1;
        }
        index += 1;
    }
    let mut number = 0i64;
    let mut saw_digit = false;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        saw_digit = true;
        number = number
            .saturating_mul(10)
            .saturating_add(i64::from(bytes[index] - b'0'));
        index += 1;
    }
    if saw_digit {
        sign.saturating_mul(number)
    } else {
        0
    }
}

fn unsigned(data: &str) -> Option<u128> {
    let digits = data.trim_start_matches('0');
    if digits.is_empty() {
        return Some(0);
    }
    digits.parse().ok()
}

fn signed(data: &str) -> Option<i128> {
    let (negative, digits) = match data.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, data),
    };
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return Some(0);
    }
    let number: i128 = digits.parse().ok()?;
    Some(if negative { -number } else { number })
}

/// PHP `trim()` default mask: space, tab, LF, CR, NUL, vertical tab.
fn php_trim(value: &str) -> &str {
    value.trim_matches(|ch: char| matches!(ch, ' ' | '\t' | '\n' | '\r' | '\0' | '\u{000b}'))
}

fn ip_address(value: &str) -> bool {
    crate::fields::network_ok(value, false, "", false, false, false, "")
}

fn ipv4(value: &str) -> bool {
    crate::fields::network_ok(value, false, "", false, false, false, "ipv4")
}

fn ipv6(value: &str) -> bool {
    crate::fields::network_ok(value, false, "", false, false, false, "ipv6")
}

fn subnet(value: &str) -> bool {
    crate::fields::network_ok(value, false, "", true, true, false, "")
}

fn subnet_strict(value: &str) -> bool {
    crate::fields::network_ok(value, false, "", true, true, true, "")
}

fn allowed_encoding(space: &str, code: i64) -> Option<&'static str> {
    let Ok(code) = u16::try_from(code) else {
        return None;
    };
    let table = if space == "dhcp6" { DHCP6 } else { DHCP4 };
    table
        .binary_search_by_key(&code, |row| row.0)
        .ok()
        .map(|index| table[index].1)
}

/// Codes and encodings from `KeaOptionDataField::DHCPV4_OPTION_TYPES`.
const DHCP4: &[(u16, &str)] = &[
    (1, "ipv4-address"),
    (2, "int32"),
    (3, "ipv4-address"),
    (4, "ipv4-address"),
    (5, "ipv4-address"),
    (6, "ipv4-address"),
    (7, "ipv4-address"),
    (8, "ipv4-address"),
    (9, "ipv4-address"),
    (10, "ipv4-address"),
    (11, "ipv4-address"),
    (12, "string"),
    (13, "uint16"),
    (14, "string"),
    (15, "fqdn"),
    (16, "ipv4-address"),
    (17, "string"),
    (18, "string"),
    (19, "boolean"),
    (20, "boolean"),
    (21, "ipv4-address"),
    (22, "uint16"),
    (23, "uint8"),
    (24, "uint32"),
    (25, "uint16"),
    (26, "uint16"),
    (27, "boolean"),
    (28, "ipv4-address"),
    (29, "boolean"),
    (30, "boolean"),
    (31, "boolean"),
    (32, "ipv4-address"),
    (33, "ipv4-address"),
    (34, "boolean"),
    (35, "uint32"),
    (36, "boolean"),
    (37, "uint8"),
    (38, "uint32"),
    (39, "boolean"),
    (40, "string"),
    (41, "ipv4-address"),
    (42, "ipv4-address"),
    (43, "hex"),
    (44, "ipv4-address"),
    (45, "ipv4-address"),
    (46, "uint8"),
    (47, "string"),
    (48, "ipv4-address"),
    (49, "ipv4-address"),
    (50, "ipv4-address"),
    (51, "uint32"),
    (52, "uint8"),
    (53, "uint8"),
    (54, "ipv4-address"),
    (55, "uint8"),
    (56, "string"),
    (57, "uint16"),
    (58, "uint32"),
    (59, "uint32"),
    (60, "string"),
    (61, "hex"),
    (62, "string"),
    (63, "hex"),
    (64, "string"),
    (65, "ipv4-address"),
    (66, "string"),
    (67, "string"),
    (68, "ipv4-address"),
    (69, "ipv4-address"),
    (70, "ipv4-address"),
    (71, "ipv4-address"),
    (72, "ipv4-address"),
    (73, "ipv4-address"),
    (74, "ipv4-address"),
    (75, "ipv4-address"),
    (76, "ipv4-address"),
    (77, "hex"),
    (78, "hex"),
    (79, "hex"),
    (81, "hex"),
    (82, "hex"),
    (85, "ipv4-address"),
    (86, "string"),
    (87, "string"),
    (88, "fqdn"),
    (89, "ipv4-address"),
    (90, "hex"),
    (91, "uint32"),
    (92, "ipv4-address"),
    (93, "uint16"),
    (94, "hex"),
    (97, "hex"),
    (98, "string"),
    (99, "hex"),
    (100, "string"),
    (101, "string"),
    (108, "uint32"),
    (112, "ipv4-address"),
    (113, "string"),
    (114, "string"),
    (116, "uint8"),
    (117, "uint16"),
    (118, "ipv4-address"),
    (119, "fqdn"),
    (124, "hex"),
    (125, "uint32"),
    (136, "ipv4-address"),
    (137, "fqdn"),
    (138, "ipv4-address"),
    (141, "fqdn"),
    (146, "hex"),
    (159, "hex"),
    (212, "hex"),
    (213, "fqdn"),
];

/// Codes and encodings from `KeaOptionDataField::DHCPV6_OPTION_TYPES`.
const DHCP6: &[(u16, &str)] = &[
    (1, "hex"),
    (2, "hex"),
    (3, "hex"),
    (4, "hex"),
    (5, "hex"),
    (6, "uint16"),
    (7, "uint8"),
    (8, "uint16"),
    (9, "hex"),
    (11, "hex"),
    (12, "ipv6-address"),
    (13, "uint16"),
    (14, "hex"),
    (15, "hex"),
    (16, "hex"),
    (17, "hex"),
    (18, "hex"),
    (21, "fqdn"),
    (22, "ipv6-address"),
    (23, "ipv6-address"),
    (24, "fqdn"),
    (25, "hex"),
    (26, "hex"),
    (27, "ipv6-address"),
    (28, "ipv6-address"),
    (29, "fqdn"),
    (30, "fqdn"),
    (31, "ipv6-address"),
    (32, "uint32"),
    (33, "fqdn"),
    (34, "ipv6-address"),
    (36, "hex"),
    (37, "hex"),
    (38, "hex"),
    (39, "hex"),
    (40, "ipv6-address"),
    (41, "string"),
    (42, "string"),
    (43, "uint16"),
    (44, "hex"),
    (45, "hex"),
    (46, "uint32"),
    (47, "hex"),
    (48, "ipv6-address"),
    (51, "fqdn"),
    (52, "ipv6-address"),
    (53, "hex"),
    (56, "hex"),
    (57, "fqdn"),
    (58, "fqdn"),
    (59, "string"),
    (60, "hex"),
    (61, "uint16"),
    (62, "hex"),
    (64, "fqdn"),
    (65, "fqdn"),
    (66, "hex"),
    (67, "hex"),
    (74, "hex"),
    (79, "hex"),
    (80, "ipv6-address"),
    (82, "uint32"),
    (83, "uint32"),
    (88, "ipv6-address"),
    (89, "hex"),
    (90, "ipv6-address"),
    (91, "hex"),
    (92, "hex"),
    (93, "hex"),
    (94, "hex"),
    (95, "hex"),
    (96, "hex"),
    (103, "string"),
    (136, "hex"),
    (143, "ipv6-address"),
    (144, "hex"),
    (148, "hex"),
];

#[cfg(test)]
mod tests {
    use super::super::Context;
    use super::{normalize, validate};

    fn context<'a>(siblings: &'a [(&'a str, &'a str)]) -> Context<'a> {
        Context {
            siblings,
            ..Context::default()
        }
    }

    #[test]
    fn pools_accept_a_range_or_a_subnet() {
        let pools = "192.168.1.100-192.168.1.200\n\n192.168.1.0/24\n2001:db8::1 - 2001:db8::10";
        assert_eq!(
            validate(r".\KeaPoolsField", pools, &Context::default()),
            Some(vec![])
        );
        assert_eq!(
            validate("KeaPoolsField", "192.168.1.1/24", &Context::default()),
            Some(vec![])
        );
        assert_eq!(
            validate(r".\KeaPoolsField", "", &Context::default()),
            Some(vec![])
        );
        assert_eq!(
            validate(
                r".\KeaPoolsField",
                "192.168.1.10\nnope",
                &Context::default()
            ),
            Some(vec![
                "Entry \"192.168.1.10\" is not a valid range or subnet.".into(),
                "Entry \"nope\" is not a valid range or subnet.".into(),
            ])
        );
        assert_eq!(
            normalize(r".\KeaPoolsField", pools, &Context::default()),
            Some(pools.to_string())
        );
    }

    #[test]
    fn pool_must_sit_inside_the_sibling_subnet() {
        let inside = context(&[("subnet", "192.0.2.0/24")]);
        assert_eq!(
            validate(r".\KeaPoolsField", "192.0.2.10-192.0.2.20", &inside),
            Some(vec![])
        );
        let outside = context(&[("subnet", "192.0.2.0/24")]);
        assert_eq!(
            validate(r".\KeaPoolsField", "10.0.0.10-10.0.0.20", &outside),
            Some(vec!["Pool \"10.0.0.10-10.0.0.20\" not in specified subnet.".into()])
        );
        let v6 = context(&[("subnet", "2001:db8::/64")]);
        assert_eq!(
            validate(r".\KeaPoolsField", "2001:db8:1::1-2001:db8:1::2", &v6),
            Some(vec!["Pool \"2001:db8:1::1-2001:db8:1::2\" not in specified subnet.".into()])
        );
        let dynamic = context(&[("subnet", "2001:db8::/64"), ("dynamic_prefix", "1")]);
        assert_eq!(
            validate(r".\KeaPoolsField", "2001:db8::1-2001:db8::2", &dynamic),
            Some(vec!["Pools cannot be configured when dynamic prefix is enabled, they are automatically generated.".into()])
        );
    }

    #[test]
    fn static_route_is_a_destination_router_pair() {
        assert_eq!(
            validate(
                r".\KeaStaticRoutesField",
                "192.168.1.10, 192.168.1.1",
                &Context::default()
            ),
            Some(vec![])
        );
        assert_eq!(
            validate(r".\KeaStaticRoutesField", "1.2.3.4", &Context::default()),
            Some(vec![
                "Entry \"1.2.3.4,\" is not a valid dest-ip,router-ip pair.".into()
            ])
        );
        assert_eq!(
            validate("KeaStaticRoutesField", "", &Context::default()),
            Some(vec![])
        );
        assert_eq!(
            normalize(
                r".\KeaStaticRoutesField",
                "192.168.1.10, 192.168.1.1",
                &Context::default()
            ),
            Some("192.168.1.10, 192.168.1.1".to_string())
        );
    }

    #[test]
    fn classless_route_is_a_strict_ipv4_subnet_and_router() {
        let route = "192.168.1.0/24-192.168.1.1";
        assert_eq!(
            validate(
                r".\KeaClasslessStaticRouteField",
                route,
                &Context::default()
            ),
            Some(vec![])
        );
        assert_eq!(
            validate(
                "KeaClasslessStaticRouteField",
                "192.168.1.1/24-192.168.1.1",
                &Context::default()
            ),
            Some(vec![
                "Entry \"192.168.1.1/24,192.168.1.1\" is not a valid dest_net - router_ip pair."
                    .into()
            ])
        );
        assert_eq!(
            validate(r".\KeaClasslessStaticRouteField", "", &Context::default()),
            Some(vec![])
        );
        assert_eq!(
            normalize(
                r".\KeaClasslessStaticRouteField",
                route,
                &Context::default()
            ),
            Some(route.to_string())
        );
    }

    #[test]
    fn option_data_checks_encoding_against_the_php_code_map() {
        // Encoder comment in KeaOptionDataField: "192.168.1.1".
        // Code 3 is routers, which the v4 map types as ipv4-address.
        let routers = context(&[("code", "3"), ("encoding", "ipv4-address")]);
        assert_eq!(
            validate(r".\KeaOptionDataField", "192.168.1.1", &routers),
            Some(vec![])
        );
        assert_eq!(
            validate(
                r".\KeaOptionDataField",
                "192.168.1.1",
                &context(&[("code", "3"), ("encoding", "string"),])
            ),
            Some(vec![
                "Encoding 'string' is not valid for option 3, use ipv4-address or hex.".into()
            ])
        );
        // Same comment's FQDN example, option 15 (domain name).
        assert_eq!(
            validate(
                "KeaOptionDataField",
                "example.com",
                &context(&[("code", "15"), ("encoding", "fqdn")])
            ),
            Some(vec![])
        );
        assert_eq!(
            validate(r".\KeaOptionDataField", "", &routers),
            Some(vec![])
        );
        assert_eq!(
            normalize(r".\KeaOptionDataField", "192.168.1.1", &routers),
            Some("192.168.1.1".to_string())
        );
    }

    #[test]
    fn other_types_are_not_owned_here() {
        assert_eq!(
            validate(r".\TextField", "192.168.1.1", &Context::default()),
            None
        );
        assert_eq!(
            normalize("TextField", "192.168.1.1", &Context::default()),
            None
        );
    }
}
