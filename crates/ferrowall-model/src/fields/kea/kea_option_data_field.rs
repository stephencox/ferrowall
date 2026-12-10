//! `Kea/FieldTypes/KeaOptionDataField.php`: a DHCP option's data, validated for the encoding
//! its sibling names (`setEncodingSource`, default `encoding`) and allowed for the option code
//! its other sibling names (`setCodeSource`, default `code`) in its option space
//! (`setOptionSpace`, `dhcp4` or `dhcp6`). Hex is always allowed; an option the space doesn't
//! know takes hex only. (`encodeValue()` only serves `generateConfig()`, which configd runs.)

use super::super::{setter_text, Context, Field, FieldState, FieldType};
use crate::fields::hostname_field::php_trim;
use crate::firewall::util::{is_ipv4_address, is_ipv6_address};
use crate::php::{self, sprintf};
use crate::validation::Validator;
use crate::{Error, OptionData};

/// `KeaEncoding`'s values: the encodings there are.
const ENCODINGS: [&str; 10] = [
    "hex",
    "ipv4-address",
    "ipv6-address",
    "uint8",
    "uint16",
    "uint32",
    "int32",
    "boolean",
    "string",
    "fqdn",
];

/// `DHCPV4_OPTION_TYPES`: the encoding each known DHCPv4 option takes besides hex.
const DHCPV4_OPTION_TYPES: &[(i64, &str)] = &[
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
    (252, "string"),
];

/// `DHCPV6_OPTION_TYPES`.
const DHCPV6_OPTION_TYPES: &[(i64, &str)] = &[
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

#[derive(Debug, Clone)]
pub(super) struct KeaOptionDataField {
    code_source: String,
    encoding_source: String,
    v6: bool,
}

impl Default for KeaOptionDataField {
    fn default() -> Self {
        KeaOptionDataField {
            code_source: "code".to_string(),
            encoding_source: "encoding".to_string(),
            v6: false,
        }
    }
}

/// `preg_match()` with a pattern ending in `$`, which also matches before a final newline.
fn full_match(pattern: &regex::Regex, data: &str) -> bool {
    pattern.is_match(data.strip_suffix('\n').unwrap_or(data))
}

static HEX: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new("^(?:[0-9A-Fa-f]{2})+$").unwrap());
static INT32: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new("^-?[0-9]+$").unwrap());
static FQDN: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new("^(?:[a-zA-Z0-9-]+\\.)*[a-zA-Z0-9-]+$").unwrap());

/// `toList()`: the comma-separated items, trimmed, without empty ones.
fn to_list(data: &str) -> impl Iterator<Item = &str> {
    data.split(',')
        .map(php_trim)
        .filter(|item| !item.is_empty())
}

/// `validateUInt($data, $bits)`.
fn validate_uint(ctx: &Context, data: &str, bits: u32) -> Vec<String> {
    if !php::ctype_digit(data) {
        return vec![ctx
            .catalog
            .gettext("Value must be a positive integer.")
            .to_string()];
    }
    let max = (1_i64 << bits) - 1;
    if php::intval(data) > max {
        let limit = bits.to_string();
        return vec![sprintf(
            ctx.catalog.gettext("Value exceeds %d-bit limit."),
            &[&limit],
        )];
    }
    Vec::new()
}

/// The validator `VALIDATOR_MAP` names for `encoding`, over `data`.
fn validate(ctx: &Context, encoding: &str, data: &str) -> Vec<String> {
    let one = |message: &str| vec![ctx.catalog.gettext(message).to_string()];
    let each = |valid: fn(&str) -> bool, message: &str| -> Vec<String> {
        let format = ctx.catalog.gettext(message);
        to_list(data)
            .filter(|address| !valid(address))
            .map(|address| sprintf(format, &[address]))
            .collect()
    };
    match encoding {
        "hex" if !full_match(&HEX, data) => {
            one("Hex value must contain valid hexadecimal byte pairs.")
        }
        "ipv4-address" => each(is_ipv4_address, "Invalid IPv4 address: %s"),
        "ipv6-address" => each(is_ipv6_address, "Invalid IPv6 address: %s"),
        "uint8" => validate_uint(ctx, data, 8),
        "uint16" => validate_uint(ctx, data, 16),
        "uint32" => validate_uint(ctx, data, 32),
        "int32" if !full_match(&INT32, data) => one("Value must be an integer."),
        "int32" => {
            let value = php::intval(data);
            if !(-2_147_483_648..=2_147_483_647).contains(&value) {
                one("Value exceeds int32 range.")
            } else {
                Vec::new()
            }
        }
        "boolean" => {
            let value = php_trim(data).to_ascii_lowercase();
            if ["true", "false", "0", "1"].contains(&value.as_str()) {
                Vec::new()
            } else {
                one("Boolean must be true/false or 0/1.")
            }
        }
        "string" if data.contains(['\'', '"']) => one("String must not contain quotes."),
        "fqdn" if !full_match(&FQDN, data) => one("Invalid FQDN."),
        _ => Vec::new(),
    }
}

impl KeaOptionDataField {
    /// `getOptionTypeMap()`.
    fn option_types(&self) -> &'static [(i64, &'static str)] {
        if self.v6 {
            DHCPV6_OPTION_TYPES
        } else {
            DHCPV4_OPTION_TYPES
        }
    }

    /// The callback `getValidators()` adds while the field is set.
    fn messages(&self, ctx: &Context, parent: &Field, data: &str) -> Vec<String> {
        let sibling = |name: &str| {
            parent
                .child(name)
                .map(|field| field.value().to_string())
                .unwrap_or_default()
        };
        // getEncoding(): KeaEncoding::tryFrom() of the encoding sibling.
        let encoding = sibling(&self.encoding_source);
        if !ENCODINGS.contains(&encoding.as_str()) {
            return vec![ctx
                .catalog
                .gettext("Unsupported encoding type. Use hex for complex options.")
                .to_string()];
        }
        if encoding != "hex" {
            let code = php::intval(&sibling(&self.code_source));
            let allowed: Vec<&str> = self
                .option_types()
                .iter()
                .filter(|(known, _)| *known == code)
                .map(|(_, allowed)| *allowed)
                .collect();
            if allowed.is_empty() {
                return vec![sprintf(
                    ctx.catalog.gettext(
                        "Encoding '%s' is not valid for this DHCP option, use hex instead.",
                    ),
                    &[&encoding],
                )];
            }
            if !allowed.contains(&encoding.as_str()) {
                return vec![sprintf(
                    ctx.catalog
                        .gettext("Encoding '%s' is not valid for option %d, use %s or hex."),
                    &[&encoding, &code.to_string(), &allowed.join(", ")],
                )];
            }
        }
        validate(ctx, &encoding, data)
    }
}

impl FieldType for KeaOptionDataField {
    fn class(&self) -> &'static str {
        r"OPNsense\Kea\FieldTypes\KeaOptionDataField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        let value = setter_text(data);
        match setter {
            "codesource" if !php::empty(value) => self.code_source = value.to_string(),
            "encodingsource" if !php::empty(value) => self.encoding_source = value.to_string(),
            "optionspace" => match value {
                "dhcp4" => self.v6 = false,
                "dhcp6" => self.v6 = true,
                _ => {}
            },
            "codesource" | "encodingsource" => {}
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn parent_validators(
        &self,
        state: &FieldState,
        ctx: &Context,
        parent: &Field,
    ) -> Vec<Validator> {
        // isSet(): getValue() !== ''.
        if state.value.is_empty() {
            return Vec::new();
        }
        vec![Validator::Callback {
            messages: self.messages(ctx, parent, &state.value),
        }]
    }
}
