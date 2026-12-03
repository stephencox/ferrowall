//! interfaces.php's IPv6 configuration types: static, the DHCPv6 client (basic, advanced and
//! file-override modes, the delegated prefix's ID and interface ID), link-local, SLAAC,
//! PPPoEv6, the 6rd and 6to4 tunnels (one each per system), and tracking another
//! interface's delegated prefix (`track6`, and `idassoc6`, kept in the track6 settings).
//!
//! Two of the page's checks are ported as 26.7 has them: the DHCPv6 prefix ID's "already in
//! use" walks the trackers of the posted `track6-interface`, not of this interface
//! (upstream-php-bugs #22), and `validate_track6_idassoc6()` compares the association ID with
//! itself, so it checks trackers on any delegation (#23).

use ferrowall_model::interfaces_inc::{
    config_section, interface_dhcpv6_id, legacy_config_get_interfaces, link_interface_to_track6,
};
use ferrowall_model::{is_numeric, sprintf};
use serde_json::{json, Map, Value};

use super::Form;
use crate::www::legacy::Visit;
use crate::www::legacy_util::{do_input_validation, empty, is_ipaddrv4, subnet_family, text};

/// The DHCPv6 client's settings the save copies when posted (26.7.10: `isset()`), in the
/// page's (alphabetical) order.
const DHCP6_FIELDS: &[&str] = &[
    "adv_dhcp6_authentication_statement_algorithm",
    "adv_dhcp6_authentication_statement_authname",
    "adv_dhcp6_authentication_statement_protocol",
    "adv_dhcp6_authentication_statement_rdm",
    "adv_dhcp6_config_advanced",
    "adv_dhcp6_config_file_override",
    "adv_dhcp6_config_file_override_path",
    "adv_dhcp6_id_assoc_statement_address",
    "adv_dhcp6_id_assoc_statement_address_enable",
    "adv_dhcp6_id_assoc_statement_address_id",
    "adv_dhcp6_id_assoc_statement_address_pltime",
    "adv_dhcp6_id_assoc_statement_address_vltime",
    "adv_dhcp6_id_assoc_statement_prefix",
    "adv_dhcp6_id_assoc_statement_prefix_enable",
    "adv_dhcp6_id_assoc_statement_prefix_id",
    "adv_dhcp6_id_assoc_statement_prefix_pltime",
    "adv_dhcp6_id_assoc_statement_prefix_vltime",
    "adv_dhcp6_interface_statement_information_only_enable",
    "adv_dhcp6_interface_statement_request_options",
    "adv_dhcp6_interface_statement_script",
    "adv_dhcp6_interface_statement_send_options",
    "adv_dhcp6_key_info_statement_expire",
    "adv_dhcp6_key_info_statement_keyid",
    "adv_dhcp6_key_info_statement_keyname",
    "adv_dhcp6_key_info_statement_realm",
    "adv_dhcp6_key_info_statement_secret",
    "adv_dhcp6_prefix_interface_statement_sla_len",
];

/// `ctype_xdigit()`: one or more hex digits.
fn xdigit(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// `ctype_digit()`: one or more decimal digits.
fn digit(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// `intval($text, 16)`: the leading hex digits' value, saturating as PHP's does.
fn hex_value(text: &str) -> i64 {
    let digits: String = text
        .trim_start()
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .collect();
    if digits.is_empty() {
        return 0;
    }
    i64::from_str_radix(&digits, 16).unwrap_or(i64::MAX)
}

/// A setting as PHP compares it with a number: its numeric value, else 0.
fn number(value: &str) -> f64 {
    value.trim().parse::<f64>().unwrap_or(0.0)
}

/// `$a == $b` of two values PHP holds as strings or numbers.
fn loose(a: &str, b: &str) -> bool {
    crate::php::loose_eq(a, b)
}

/// `calculate_ipv6_delegation_length($if)`: how many bits of prefix IDs the interface's
/// delegated prefix leaves, -1 when unknown.
fn delegation_length(visit: &Visit, name: &str) -> i64 {
    let interfaces = config_section(visit.doc, "interfaces");
    let Some(cfg) = interfaces
        .get(name)
        .filter(|cfg| cfg.get("ipaddrv6").is_some())
    else {
        return -1;
    };
    match text(cfg, "ipaddrv6").as_str() {
        "6to4" => 16,
        "6rd" => {
            let prefix = text(cfg, "prefix-6rd");
            let bits = prefix.split('/').nth(1).map_or(0.0, number);
            let length = 64.0 - (bits + (32.0 - number(&text(cfg, "prefix-6rd-v4plen"))));
            // "bug reports this is not working, needs investigation"
            if length == 0.0 {
                -1
            } else {
                length as i64
            }
        }
        "dhcp6" => {
            if !empty(cfg.get("adv_dhcp6_config_file_override")) {
                -1
            } else if !empty(cfg.get("adv_dhcp6_config_advanced"))
                && is_numeric(&text(cfg, "adv_dhcp6_prefix_interface_statement_sla_len"))
            {
                number(&text(cfg, "adv_dhcp6_prefix_interface_statement_sla_len")) as i64
            } else if is_numeric(&text(cfg, "dhcp6-ia-pd-len")) {
                number(&text(cfg, "dhcp6-ia-pd-len")) as i64
            } else {
                -1
            }
        }
        _ => -1,
    }
}

/// `find_track6_idassoc6($ifdescrs)`: the interfaces a tracking one may follow.
pub fn track6_parents(visit: &Visit) -> Vec<Value> {
    legacy_config_get_interfaces(visit.doc, Some(false))
        .into_iter()
        .filter(|(_, cfg)| matches!(text(cfg, "ipaddrv6").as_str(), "6rd" | "6to4" | "dhcp6"))
        .map(|(name, cfg)| json!([name, text(&cfg, "descr")]))
        .collect()
}

/// The type's checks (the page's `switch ($pconfig['type6'])`).
pub fn validate_type6(visit: &Visit, name: &str, form: &Form, errors: &mut Vec<String>) {
    let posted = Value::Object(form.clone());
    let t = |text: &str| visit.catalog.gettext(text).to_string();
    let get = |key: &str| text(&posted, key);
    let kind = get("type6");
    match kind.as_str() {
        "staticv6" => do_input_validation(
            &posted,
            &[
                ("ipaddrv6", "IPv6 address"),
                ("subnetv6", "Subnet bit count"),
                ("gatewayv6", "Gateway"),
            ],
            visit.catalog,
            errors,
        ),
        "dhcp6" => validate_dhcp6(visit, name, form, errors),
        "6rd" => {
            if get("type") == "none" {
                errors.push(t("6RD requires an IPv4 configuration type to operate on."));
            }
            if empty(form.get("gateway-6rd")) || !is_ipaddrv4(&get("gateway-6rd")) {
                errors.push(t("6RD border relay gateway must be a valid IPv4 address."));
            }
            if empty(form.get("prefix-6rd")) || subnet_family(&get("prefix-6rd")) != Some(6) {
                errors.push(t("6RD prefix must be a valid IPv6 subnet."));
            }
            if !empty(form.get("prefix-6rd-v4addr")) && !is_ipaddrv4(&get("prefix-6rd-v4addr")) {
                errors.push(t("6RD IPv4 prefix address must be a valid IPv4 address."));
            }
            if !is_numeric(&get("prefix-6rd-v4plen")) {
                errors.push(t("6RD IPv4 prefix length must be a number."));
            }
            if others_with(visit, name, &kind)
                .iter()
                .any(|cfg| text(cfg, "prefix-6rd") == get("prefix-6rd"))
            {
                errors.push(t(
                    "You can only have one interface configured in 6rd with same prefix.",
                ));
            }
        }
        "6to4" => {
            if get("type") == "none" {
                errors.push(t("6to4 requires an IPv4 configuration type to operate on."));
            }
            if !others_with(visit, name, &kind).is_empty() {
                errors.push(t("You can only have one interface configured as 6to4."));
            }
        }
        "idassoc6" | "track6" => validate_track6_idassoc6(visit, name, form, errors),
        _ => {}
    }
}

/// The other interfaces (`$ifdescrs`) whose saved IPv6 type is `kind`.
fn others_with(visit: &Visit, name: &str, kind: &str) -> Vec<Value> {
    let interfaces = config_section(visit.doc, "interfaces");
    legacy_config_get_interfaces(visit.doc, Some(false))
        .keys()
        .filter(|other| *other != name)
        .filter_map(|other| interfaces.get(other.as_str()).cloned())
        .filter(|cfg| text(cfg, "ipaddrv6") == kind)
        .collect()
}

fn validate_dhcp6(visit: &Visit, name: &str, form: &Form, errors: &mut Vec<String>) {
    let posted = Value::Object(form.clone());
    let t = |text: &str| visit.catalog.gettext(text).to_string();
    let get = |key: &str| text(&posted, key);
    let advanced = !empty(form.get("adv_dhcp6_config_advanced"))
        || !empty(form.get("adv_dhcp6_config_file_override"));
    if advanced
        && !visit
            .state
            .acl()
            .has_privilege(visit.doc, visit.user, "page-all", visit.remote)
    {
        errors.push(t("Advanced options may only be edited by system administrators due to the increased possibility of privilege escalation."));
    }
    let path = get("adv_dhcp6_config_file_override_path");
    if !empty(form.get("adv_dhcp6_config_file_override")) && !std::path::Path::new(&path).exists() {
        errors.push(sprintf(
            visit
                .catalog
                .gettext("The DHCPv6 override file \"%s\" does not exist."),
            &[&path],
        ));
    }
    let hex = get("dhcp6-prefix-id--hex");
    if form
        .get("dhcp6-prefix-id--hex")
        .is_some_and(|value| !value.is_null())
        && !hex.is_empty()
    {
        if !xdigit(&hex) {
            errors.push(t(
                "You must enter a valid hexadecimal number for the IPv6 prefix ID.",
            ));
        } else {
            let length = delegation_length(visit, name);
            let prefix_id = hex_value(&hex);
            if length >= 0 {
                let count = 2f64.powi(i32::try_from(length).unwrap_or(i32::MAX));
                if prefix_id < 0 || prefix_id as f64 >= count {
                    errors.push(t("You specified an IPv6 prefix ID that is out of range."));
                }
            }
            let default_id = interface_dhcpv6_id(visit.doc, name);
            let reference = if !empty(form.get("dhcp6_assoc_pd")) && digit(&get("dhcp6_assoc_pd")) {
                get("dhcp6_assoc_pd")
            } else {
                default_id.clone()
            };
            for cfg in link_interface_to_track6(visit.doc, &get("track6-interface")).values() {
                let link = if empty(cfg.get("track6_assoc_pd")) {
                    default_id.clone()
                } else {
                    text(cfg, "track6_assoc_pd")
                };
                if loose(&reference, &link)
                    && loose(&text(cfg, "track6-prefix-id"), &prefix_id.to_string())
                {
                    errors.push(t("You specified an IPv6 prefix ID that is already in use."));
                    break;
                }
            }
        }
    }
    if !empty(form.get("dhcp6_assoc_pd")) && !digit(&get("dhcp6_assoc_pd")) {
        errors.push(t(
            "You must enter a valid number for the IPv6 prefix association identity.",
        ));
    }
    let ifid = get("dhcp6_ifid--hex");
    if form
        .get("dhcp6_ifid--hex")
        .is_some_and(|value| !value.is_null())
        && !ifid.is_empty()
        && !xdigit(&ifid)
    {
        errors.push(t(
            "You must enter a valid hexadecimal number for the IPv6 interface ID.",
        ));
    }
}

/// The first tracking interface of `parent` (but `name`) on the same association whose
/// prefix id, or range, overlaps this one's: the message for it.
fn prefix_clash(
    visit: &Visit,
    name: &str,
    parent: &str,
    reference: &str,
    default_id: &str,
    prefix_id: i64,
    range: &str,
) -> Option<&'static str> {
    for (tracker, cfg) in link_interface_to_track6(visit.doc, parent) {
        if tracker == name {
            continue;
        }
        // 26.7.10 compares with the tracking interface's own association (26.7.0
        // compared the reference with itself: upstream-php-bugs #23).
        let link = if empty(cfg.get("track6_assoc_pd")) {
            default_id.to_string()
        } else {
            text(&cfg, "track6_assoc_pd")
        };
        if !loose(reference, &link) {
            continue;
        }
        // "the end of non-overlapping intervals needs to specify 0 ... n-1"
        let end = if empty(Some(&json!(range))) {
            0.0
        } else {
            number(range) - 1.0
        };
        let end = end + prefix_id as f64;
        let theirs = number(&text(&cfg, "track6-prefix-id"));
        let their_range = text(&cfg, "track6_prefix_range");
        let their_end = if empty(cfg.get("track6_prefix_range")) {
            0.0
        } else {
            number(&their_range) - 1.0
        };
        let their_end = their_end + theirs;
        if loose(&text(&cfg, "track6-prefix-id"), &prefix_id.to_string()) {
            return Some("You specified an IPv6 prefix ID that is already in use.");
        } else if theirs <= end && prefix_id as f64 <= their_end {
            return Some("You specified an IPv6 prefix range that is already in use.");
        }
    }
    None
}

/// `validate_track6_idassoc6($pconfig, $if)`, its fields named after the type (`track6-` or
/// `idassoc6-`).
fn validate_track6_idassoc6(visit: &Visit, name: &str, form: &Form, errors: &mut Vec<String>) {
    let posted = Value::Object(form.clone());
    let t = |text: &str| visit.catalog.gettext(text).to_string();
    let kind = text(&posted, "type6");
    let field = |suffix: &str| format!("{kind}{suffix}");
    let get = |suffix: &str| text(&posted, &field(suffix));
    let hex = get("-prefix-id--hex");
    let parent = get("-interface");
    if !empty(form.get(&field("-prefix-id--hex"))) && !xdigit(&hex) {
        errors.push(t(
            "You must enter a valid hexadecimal number for the IPv6 prefix ID.",
        ));
    } else if !empty(form.get(&field("-interface"))) {
        let length = delegation_length(visit, &parent);
        if length >= 0 {
            let count = 2f64.powi(i32::try_from(length).unwrap_or(i32::MAX));
            let prefix_id = hex_value(&hex);
            let range = get("_prefix_range");
            if prefix_id < 0 || prefix_id as f64 >= count {
                errors.push(t("You specified an IPv6 prefix ID that is out of range."));
            } else if !range.is_empty() {
                if !digit(&range) {
                    errors.push(t("You specified an IPv6 prefix range that is not valid."));
                } else if number(&range) < 1.0 || prefix_id as f64 + number(&range) > count {
                    errors.push(t(
                        "You specified an IPv6 prefix range that is out of range.",
                    ));
                }
            }
            let default_id = interface_dhcpv6_id(visit.doc, &parent);
            let reference = if !empty(form.get(&field("_assoc_pd"))) && digit(&get("_assoc_pd")) {
                get("_assoc_pd")
            } else {
                default_id.clone()
            };
            if let Some(clash) = prefix_clash(
                visit,
                name,
                &parent,
                &reference,
                &default_id,
                prefix_id,
                &range,
            ) {
                errors.push(t(clash));
            }
            let interfaces = config_section(visit.doc, "interfaces");
            let parent_cfg = interfaces.get(&parent).cloned().unwrap_or(Value::Null);
            if parent_cfg
                .get("dhcp6-prefix-id")
                .is_some_and(|id| !id.is_null())
            {
                let parent_pd = if empty(parent_cfg.get("dhcp6_assoc_pd")) {
                    default_id
                } else {
                    text(&parent_cfg, "dhcp6_assoc_pd")
                };
                if loose(&reference, &parent_pd)
                    && loose(
                        &text(&parent_cfg, "dhcp6-prefix-id"),
                        &prefix_id.to_string(),
                    )
                {
                    errors.push(t("You specified an IPv6 prefix ID that is already in use."));
                }
            }
        }
    }
    if !empty(form.get(&field("_assoc_pd"))) && !digit(&get("_assoc_pd")) {
        errors.push(t(
            "You must enter a valid number for the IPv6 prefix association identity.",
        ));
    }
    let ifid = get("_ifid--hex");
    if form
        .get(&field("_ifid--hex"))
        .is_some_and(|value| !value.is_null())
        && !ifid.is_empty()
        && !xdigit(&ifid)
    {
        errors.push(t(
            "You must enter a valid hexadecimal number for the IPv6 interface ID.",
        ));
    }
}

/// The type's settings in `$new_config` (the page's `switch ($pconfig['type6'])`).
pub fn store_type6(form: &Form, new_config: &mut Map<String, Value>) {
    let posted = Value::Object(form.clone());
    let value = |key: &str| form.get(key).cloned().unwrap_or(Value::Null);
    let get = |key: &str| text(&posted, key);
    let set = |key: &str| form.get(key).is_some_and(|found| !found.is_null());
    let kind = get("type6");
    match kind.as_str() {
        "staticv6" => {
            new_config.insert("ipaddrv6".into(), value("ipaddrv6"));
            new_config.insert("subnetv6".into(), value("subnetv6"));
            if get("gatewayv6") != "none" {
                new_config.insert("gatewayv6".into(), value("gatewayv6"));
            }
        }
        "linklocal" | "slaac" | "6to4" | "pppoev6" => {
            new_config.insert("ipaddrv6".into(), json!(kind));
        }
        "dhcp6" => {
            new_config.insert("ipaddrv6".into(), json!("dhcp6"));
            new_config.insert("dhcp6-ia-pd-len".into(), value("dhcp6-ia-pd-len"));
            for key in ["dhcp6-ia-pd-send-hint", "dhcp6prefixonly"] {
                if !empty(form.get(key)) {
                    new_config.insert(key.into(), json!(true));
                }
            }
            if set("dhcp6vlanprio") && !get("dhcp6vlanprio").is_empty() {
                new_config.insert("dhcp6vlanprio".into(), value("dhcp6vlanprio"));
            }
            for (hexed, key) in [
                ("dhcp6-prefix-id--hex", "dhcp6-prefix-id"),
                ("dhcp6_ifid--hex", "dhcp6_ifid"),
            ] {
                if set(hexed) && xdigit(&get(hexed)) {
                    new_config.insert(key.into(), json!(hex_value(&get(hexed))));
                }
            }
            // "inverted for better default"
            if empty(form.get("dhcp6_request_dns")) {
                new_config.insert("dhcp6_norequest_dns".into(), json!(true));
            }
            if !empty(form.get("dhcp6_rapid_commit")) {
                new_config.insert("dhcp6_rapid_commit".into(), json!(true));
            }
            if !empty(form.get("dhcp6_assoc_pd")) {
                new_config.insert("dhcp6_assoc_pd".into(), value("dhcp6_assoc_pd"));
            }
            for key in DHCP6_FIELDS {
                if form.get(*key).is_some_and(|posted| !posted.is_null()) {
                    new_config.insert((*key).into(), value(key));
                }
            }
        }
        "6rd" => {
            new_config.insert("ipaddrv6".into(), json!("6rd"));
            for key in [
                "prefix-6rd",
                "prefix-6rd-v4addr",
                "prefix-6rd-v4plen",
                "gateway-6rd",
            ] {
                new_config.insert(key.into(), value(key));
            }
        }
        "idassoc6" | "track6" => store_track6_idassoc6(form, new_config),
        _ => {}
    }
}

/// `store_track6_idassoc6()`: either type kept in the track6 settings ("for easy overlay").
fn store_track6_idassoc6(form: &Form, new_config: &mut Map<String, Value>) {
    let posted = Value::Object(form.clone());
    let kind = text(&posted, "type6");
    let field = |suffix: &str| format!("{kind}{suffix}");
    let get = |suffix: &str| text(&posted, &field(suffix));
    new_config.insert("ipaddrv6".into(), json!(kind));
    new_config.insert(
        "track6-interface".into(),
        form.get(&field("-interface"))
            .cloned()
            .unwrap_or(Value::Null),
    );
    let prefix = get("-prefix-id--hex");
    new_config.insert(
        "track6-prefix-id".into(),
        json!(if xdigit(&prefix) {
            hex_value(&prefix)
        } else {
            0
        }),
    );
    let ifid_set = form
        .get(&field("_ifid--hex"))
        .is_some_and(|value| !value.is_null());
    if ifid_set && xdigit(&get("_ifid--hex")) {
        new_config.insert("track6_ifid".into(), json!(hex_value(&get("_ifid--hex"))));
    }
    for (suffix, key) in [
        ("_prefix_range", "track6_prefix_range"),
        ("_assoc_pd", "track6_assoc_pd"),
    ] {
        if !empty(form.get(&field(suffix))) {
            new_config.insert(key.into(), form[&field(suffix)].clone());
        }
    }
    if kind == "track6" {
        // "this is not needed in the new world"
        new_config.insert(
            "dhcpd6track6allowoverride".into(),
            json!(!empty(form.get("dhcpd6track6allowoverride"))),
        );
    }
}
