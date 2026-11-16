//! IPsec leaf types: `CharonLogLevelField`, `IKEAddressField`,
//! `IPsecProposalField`, and `PoolsField`.
//!
//! `type_name` is `.\ClassName` or `ClassName`. Other IPsec classes
//! (`ConnnectionField`, `SPDField`, `VTIField`) are not owned here.

use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::OnceLock;

use regex::Regex;

use super::Context;

/// Log levels from `CharonLogLevelField::actionPostLoadingEvent`.
const LOG_LEVELS: &[&str] = &["-1", "0", "1", "2", "3", "4"];

const PROPOSAL_AES: &[&str] = &[
    "aes256-sha256-modp2048",
    "aes256-sha512-modp2048",
    "aes128-sha256-modp2048",
    "aes128-sha512-modp2048",
    "aes256-sha256-modp4096",
    "aes256-sha512-modp4096",
    "aes256-sha256-ecp521",
    "aes256-sha512-ecp521",
];

const PROPOSAL_INSECURE: &[&str] = &[
    "aes256-sha1-modp2048",
    "aes192-sha1-modp2048",
    "aes128-sha1-modp2048",
    "aes256-sha1-modp4096",
    "aes256-sha1-ecp521",
    "aes256-sha256-modp1024",
    "aes256-sha512-modp1024",
    "aes256-sha256-modp1536",
    "aes128-sha256-modp1536",
    "aes256gcm16-sha256-modp1536",
    "aes256-sha1",
    "aes256-sha256",
    "null",
];

/// `IPsecProposalField::AeadPhase1`. A PRF is included.
const AEAD_PHASE1: &[&str] = &[
    "aes256gcm16-sha256-modp2048",
    "aes256gcm16-sha512-modp2048",
    "aes256gcm16-sha256-ecp521",
    "aes256gcm16-sha512-ecp521",
    "aes256gcm16-sha256-x25519",
    "aes256gcm16-sha512-x25519",
    "aes256gcm16-sha256-x448",
    "aes256gcm16-sha512-x448",
    "aes128gcm16-sha256-modp2048",
    "aes128gcm16-sha512-modp2048",
    "aes128gcm16-sha256-ecp521",
    "aes128gcm16-sha512-ecp521",
    "aes128gcm16-sha256-x25519",
    "aes128gcm16-sha512-x25519",
    "aes128gcm16-sha256-x448",
    "aes128gcm16-sha512-x448",
    "chacha20poly1305-sha256-x25519",
    "chacha20poly1305-sha384-x25519",
    "chacha20poly1305-sha512-x25519",
    "chacha20poly1305-sha256-x448",
    "chacha20poly1305-sha384-x448",
    "chacha20poly1305-sha512-x448",
];

/// `IPsecProposalField::AeadPhase2`.
const AEAD_PHASE2: &[&str] = &[
    "aes256gcm16-modp2048",
    "aes256gcm16-ecp521",
    "aes256gcm16-x25519",
    "aes256gcm16-x448",
    "aes128gcm16-modp2048",
    "aes128gcm16-ecp521",
    "aes128gcm16-x25519",
    "aes128gcm16-x448",
    "aes256gcm16",
    "chacha20poly1305-x25519",
    "chacha20poly1305-x448",
    "chacha20poly1305",
];

const PQ_PHASE1: &[&str] = &[
    "aes256gcm16-sha256-x25519-ke1_mlkem768",
    "aes256gcm16-sha256-ecp256-ke1_mlkem768",
    "aes256gcm16-sha384-ecp384-ke1_mlkem1024",
];

const PQ_PHASE2: &[&str] = &[
    "aes256gcm16-x25519-ke1_mlkem768",
    "aes256gcm16-ecp256-ke1_mlkem768",
    "aes256gcm16-ecp384-ke1_mlkem1024",
];

const DH_GROUPS: &[&str] = &[
    "modp2048", "modp3072", "modp4096", "modp6144", "modp8192", "ecp224", "ecp256", "ecp384",
    "ecp521", "ecp224bp", "ecp256bp", "ecp384bp", "ecp512bp", "x25519", "x448",
];

const ENCODERS: &[&str] = &[
    "aes128",
    "aes192",
    "aes256",
    "aes128gcm16",
    "aes192gcm16",
    "aes256gcm16",
];

const INTEGRITY: &[&str] = &["sha256", "sha384", "sha512", "aesxcbc"];

pub fn validate(type_name: &str, value: &str, ctx: &Context<'_>) -> Option<Vec<String>> {
    let name = class_name(type_name)?;
    // `"" != null` is false in PHP, so the callback does not run.
    // Required text is not emitted here. `CharonLogLevelField` sets
    // `internalIsRequired` in the class; the model XML does not.
    if value.is_empty() {
        return Some(Vec::new());
    }
    Some(match name {
        "CharonLogLevelField" => list_messages(value, ctx.multiple, log_level_ok),
        "IKEAddressField" => ike_address_messages(value),
        "IPsecProposalField" => list_messages(value, ctx.multiple, |item| proposal_ok(item, ctx)),
        "PoolsField" => pool_messages(),
        _ => return None,
    })
}

/// None of these classes override `setValue`. `BaseListField::normalizeValue`
/// is a separate hook and is not applied while storing the leaf.
pub fn normalize(type_name: &str, value: &str, _ctx: &Context<'_>) -> Option<String> {
    class_name(type_name)?;
    Some(value.to_string())
}

fn class_name(type_name: &str) -> Option<&str> {
    let name = type_name.strip_prefix(".\\").unwrap_or(type_name);
    matches!(
        name,
        "CharonLogLevelField" | "IKEAddressField" | "IPsecProposalField" | "PoolsField"
    )
    .then_some(name)
}

fn log_level_ok(value: &str) -> bool {
    LOG_LEVELS.contains(&value)
}

/// `BaseListField`: multiple splits on `,` with no trim. A single select
/// leaves `%s` blank (`Option [] not in list.`).
fn list_messages(value: &str, multiple: bool, known: impl Fn(&str) -> bool) -> Vec<String> {
    if multiple {
        let mut messages = Vec::new();
        for item in value.split(',') {
            if !known(item) {
                messages.push(format!("Option [{item}] not in list."));
            }
        }
        messages
    } else if known(value) {
        Vec::new()
    } else {
        vec!["Option [] not in list.".into()]
    }
}

/// `IKEAddressField` always splits on commas. Entries are not trimmed.
fn ike_address_messages(value: &str) -> Vec<String> {
    let mut messages = Vec::new();
    for entry in value.split(',') {
        if is_ip_address(entry) || is_subnet(entry) || is_domain(entry) {
            continue;
        }
        messages.push(format!(
            "Entry \"{entry}\" is not a valid hostname, IP address or range."
        ));
    }
    messages
}

/// `Util::isIpAddress`: `FILTER_VALIDATE_IP`.
fn is_ip_address(value: &str) -> bool {
    value.parse::<IpAddr>().is_ok()
}

/// `Util::isSubnet`: one slash, an IP, and a digit prefix length.
/// IPv6 allows 0..=128. IPv4 allows 0..=32. Host bits may be set.
fn is_subnet(value: &str) -> bool {
    crate::fields::network_ok(value, false, "", true, true, false, "")
}

/// `Util::isDomain`. Both end labels being all digits is rejected (RFC 1123
/// dotted-decimal), then the unicode hostname pattern must match.
fn is_domain(domain: &str) -> bool {
    let mut parts = domain.split('.');
    let Some(first) = parts.next() else {
        return false;
    };
    let last = parts.next_back().unwrap_or(first);
    if ctype_digit(first) && ctype_digit(last) {
        return false;
    }
    domain_pattern().is_match(domain)
}

fn ctype_digit(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn domain_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(
            r"(?iu)^(?:(?:[a-z\p{L}0-9]|[a-z\p{L}0-9][a-z\p{L}0-9-]*[a-z\p{L}0-9])\.)*(?:[a-z\p{L}0-9]|[a-z\p{L}0-9][a-z\p{L}0-9-]*[a-z\p{L}0-9])$",
        )
        .expect("ike domain")
    })
}

/// `<Phase>` is a field attribute. It is not on `Context`. A `Phase` sibling
/// selects the list (`1` is phase 1, anything else is phase 2, matching
/// `setPhase` plus `phase == '1'`). Without that sibling, a value is accepted
/// when it is in either static list, so a phase-only suite is not rejected.
fn proposal_ok(item: &str, ctx: &Context<'_>) -> bool {
    match sibling(ctx, "Phase").map(php_trim) {
        Some("1") => phase_keys(true).contains(item),
        Some(_) => phase_keys(false).contains(item),
        None => phase_keys(true).contains(item) || phase_keys(false).contains(item),
    }
}

fn phase_keys(phase1: bool) -> &'static HashSet<String> {
    static PHASE1: OnceLock<HashSet<String>> = OnceLock::new();
    static PHASE2: OnceLock<HashSet<String>> = OnceLock::new();
    if phase1 {
        PHASE1.get_or_init(|| proposal_keys(true))
    } else {
        PHASE2.get_or_init(|| proposal_keys(false))
    }
}

/// Keys from `commonOptions`, `postQuantumCiphers`, and the enc/prf/dh loops.
fn proposal_keys(phase1: bool) -> HashSet<String> {
    let mut keys = HashSet::new();
    insert_all(&mut keys, &["default"]);
    insert_all(&mut keys, PROPOSAL_AES);
    insert_all(&mut keys, PROPOSAL_INSECURE);
    if phase1 {
        insert_all(&mut keys, AEAD_PHASE1);
        insert_all(&mut keys, PQ_PHASE1);
    } else {
        insert_all(&mut keys, AEAD_PHASE2);
        insert_all(&mut keys, PQ_PHASE2);
    }
    let mut gcm_prf = HashSet::new();
    for enc in ENCODERS {
        for integrity in INTEGRITY {
            for group in DH_GROUPS {
                let with_prf = format!("{enc}-{integrity}-{group}");
                // Phase 2 GCM keeps the PRF form as an extra option and also
                // offers encryption-group with no integrity algorithm.
                if !phase1 && enc.contains("gcm") {
                    gcm_prf.insert(with_prf);
                    keys.insert(format!("{enc}-{group}"));
                } else {
                    keys.insert(with_prf);
                }
            }
        }
    }
    if !phase1 {
        keys.extend(gcm_prf);
    }
    keys
}

fn insert_all(keys: &mut HashSet<String>, items: &[&str]) {
    for item in items {
        keys.insert((*item).to_string());
    }
}

/// Options are pool UUIDs from this model's `Pools.Pool` rows, plus the
/// static key `radius`. Context has no pool catalog, so membership is skipped.
fn pool_messages() -> Vec<String> {
    Vec::new()
}

fn sibling<'a>(ctx: &Context<'a>, name: &str) -> Option<&'a str> {
    ctx.siblings
        .iter()
        .find_map(|(key, value)| (*key == name).then_some(*value))
}

/// PHP `trim()` default mask: space, tab, LF, CR, NUL, vertical tab.
fn php_trim(value: &str) -> &str {
    value.trim_matches(|ch: char| matches!(ch, ' ' | '\t' | '\n' | '\r' | '\0' | '\u{000b}'))
}

#[cfg(test)]
mod tests {
    use super::super::Context;
    use super::{normalize, validate};

    #[test]
    fn charon_log_level_is_the_static_list() {
        // Class default and the "Generic control flow" option.
        assert_eq!(
            validate(r".\CharonLogLevelField", "1", &Context::default()),
            Some(vec![])
        );
        // "Absolutely silent".
        assert_eq!(
            validate("CharonLogLevelField", "-1", &Context::default()),
            Some(vec![])
        );
        assert_eq!(
            validate(r".\CharonLogLevelField", "4", &Context::default()),
            Some(vec![])
        );
        assert_eq!(
            validate(r".\CharonLogLevelField", "", &Context::default()),
            Some(vec![])
        );
        assert_eq!(
            validate(r".\CharonLogLevelField", "5", &Context::default()),
            Some(vec!["Option [] not in list.".into()])
        );
        assert_eq!(
            normalize("CharonLogLevelField", "1", &Context::default()),
            Some("1".to_string())
        );
    }

    #[test]
    fn ike_address_accepts_ip_subnet_or_domain() {
        let addresses = "192.168.1.1,10.0.0.0/24,vpn.example.com";
        assert_eq!(
            validate(r".\IKEAddressField", addresses, &Context::default()),
            Some(vec![])
        );
        assert_eq!(
            validate("IKEAddressField", "2001:db8::1", &Context::default()),
            Some(vec![])
        );
        assert_eq!(
            validate(r".\IKEAddressField", "", &Context::default()),
            Some(vec![])
        );
        assert_eq!(
            validate(r".\IKEAddressField", "not a host", &Context::default()),
            Some(vec![
                "Entry \"not a host\" is not a valid hostname, IP address or range.".into()
            ])
        );
        // Entries are not trimmed. A leading-zero IPv4 is not an address.
        assert_eq!(
            validate(
                "IKEAddressField",
                "192.168.1.1, vpn.example.com",
                &Context::default()
            ),
            Some(vec![
                "Entry \" vpn.example.com\" is not a valid hostname, IP address or range.".into()
            ])
        );
        assert_eq!(
            validate(r".\IKEAddressField", "192.168.001.1", &Context::default()),
            Some(vec![
                "Entry \"192.168.001.1\" is not a valid hostname, IP address or range.".into()
            ])
        );
        assert_eq!(
            normalize(r".\IKEAddressField", addresses, &Context::default()),
            Some(addresses.to_string())
        );
    }

    #[test]
    fn proposal_matches_the_php_cipher_lists() {
        let multiple = Context {
            multiple: true,
            ..Context::default()
        };
        // Literal from `AeadPhase1`, also generated for phase 2.
        let suite = "aes256gcm16-sha256-x25519";
        assert_eq!(
            validate(r".\IPsecProposalField", suite, &multiple),
            Some(vec![])
        );
        assert_eq!(
            validate("IPsecProposalField", "default", &Context::default()),
            Some(vec![])
        );
        assert_eq!(
            validate(
                r".\IPsecProposalField",
                "default,aes256-sha256-modp2048",
                &multiple
            ),
            Some(vec![])
        );
        // Phase-only suites. Without `<Phase>`, either static list is enough.
        assert_eq!(
            validate(
                r".\IPsecProposalField",
                "chacha20poly1305-sha256-x25519",
                &multiple
            ),
            Some(vec![])
        );
        assert_eq!(
            validate(r".\IPsecProposalField", "chacha20poly1305", &multiple),
            Some(vec![])
        );
        let phase1 = Context {
            siblings: &[("Phase", "1")],
            multiple: true,
            ..Context::default()
        };
        let phase2 = Context {
            siblings: &[("Phase", "2")],
            multiple: true,
            ..Context::default()
        };
        assert_eq!(
            validate(r".\IPsecProposalField", "chacha20poly1305", &phase1),
            Some(vec!["Option [chacha20poly1305] not in list.".into()])
        );
        assert_eq!(
            validate(
                r".\IPsecProposalField",
                "chacha20poly1305-sha256-x25519",
                &phase2
            ),
            Some(vec![
                "Option [chacha20poly1305-sha256-x25519] not in list.".into()
            ])
        );
        assert_eq!(
            validate(r".\IPsecProposalField", "", &multiple),
            Some(vec![])
        );
        assert_eq!(
            validate(r".\IPsecProposalField", "blowfish-sha1-modp1024", &multiple),
            Some(vec!["Option [blowfish-sha1-modp1024] not in list.".into()])
        );
        assert_eq!(
            normalize(r".\IPsecProposalField", suite, &multiple),
            Some(suite.to_string())
        );
    }

    #[test]
    fn pool_radius_skips_membership_without_a_catalog() {
        // Static internal pool added in `PoolsField::actionPostLoadingEvent`.
        assert_eq!(
            validate(r".\PoolsField", "radius", &Context::default()),
            Some(vec![])
        );
        assert_eq!(
            validate("PoolsField", "radius", &Context::default()),
            Some(vec![])
        );
        assert_eq!(
            validate(r".\PoolsField", "", &Context::default()),
            Some(vec![])
        );
        // A pool UUID cannot be checked. The catalog is missing.
        assert_eq!(
            validate(
                r".\PoolsField",
                "11111111-1111-1111-1111-111111111111",
                &Context::default()
            ),
            Some(vec![])
        );
        assert_eq!(
            normalize("PoolsField", "radius", &Context::default()),
            Some("radius".to_string())
        );
    }

    #[test]
    fn other_types_are_not_owned_here() {
        assert_eq!(validate(r".\SPDField", "1", &Context::default()), None);
        assert_eq!(validate("ConnnectionField", "1", &Context::default()), None);
        assert_eq!(normalize(r".\VTIField", "1", &Context::default()), None);
        assert_eq!(normalize("TextField", "1", &Context::default()), None);
    }
}
