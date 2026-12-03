//! `IPsec/FieldTypes/IPsecProposalField.php`: the cipher proposals of IKE (`Phase` 1) or of
//! ESP and AH (any other phase), each with its optgroup. The named suites come first, then
//! the post-quantum hybrids, every cipher, integrity and DH group combination, and for
//! phase 2 the AEAD ciphers with a PRF after those. PHP caches the list by phase in a
//! static.

use serde_json::{json, Map, Value};

use super::super::base_list_field::{BaseList, Choice, NOT_IN_LIST};
use super::super::{setter_text, Context, FieldState, FieldType, Scope};
use crate::validation::Validator;
use crate::{php, Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct IPsecProposalField {
    list: BaseList,
    phase: String,
    options: Vec<(String, Choice)>,
}

/// `AeadPhase1()`: a PRF is mandatory for IKE proposals with AEAD algorithms.
const AEAD_PHASE1: [(&str, Option<&str>); 22] = [
    ("aes256gcm16-sha256-modp2048", None),
    ("aes256gcm16-sha512-modp2048", None),
    ("aes256gcm16-sha256-ecp521", None),
    ("aes256gcm16-sha512-ecp521", None),
    (
        "aes256gcm16-sha256-x25519",
        Some("aes256gcm16-sha256-curve25519 [DH31, Modern EC]"),
    ),
    (
        "aes256gcm16-sha512-x25519",
        Some("aes256gcm16-sha512-curve25519 [DH31, Modern EC]"),
    ),
    (
        "aes256gcm16-sha256-x448",
        Some("aes256gcm16-sha256-curve448 [DH32, Modern EC]"),
    ),
    (
        "aes256gcm16-sha512-x448",
        Some("aes256gcm16-sha512-curve448 [DH32, Modern EC]"),
    ),
    ("aes128gcm16-sha256-modp2048", None),
    ("aes128gcm16-sha512-modp2048", None),
    ("aes128gcm16-sha256-ecp521", None),
    ("aes128gcm16-sha512-ecp521", None),
    (
        "aes128gcm16-sha256-x25519",
        Some("aes128gcm16-sha256-curve25519 [DH31, Modern EC]"),
    ),
    // PHP's own label, without its dash.
    (
        "aes128gcm16-sha512-x25519",
        Some("aes128gcm16-sha512curve25519 [DH31, Modern EC]"),
    ),
    (
        "aes128gcm16-sha256-x448",
        Some("aes128gcm16-sha256-curve448 [DH32, Modern EC]"),
    ),
    (
        "aes128gcm16-sha512-x448",
        Some("aes128gcm16-sha512-curve448 [DH32, Modern EC]"),
    ),
    (
        "chacha20poly1305-sha256-x25519",
        Some("chacha20poly1305-sha256-curve25519 [DH31, Modern EC]"),
    ),
    (
        "chacha20poly1305-sha384-x25519",
        Some("chacha20poly1305-sha384-curve25519 [DH31, Modern EC]"),
    ),
    (
        "chacha20poly1305-sha512-x25519",
        Some("chacha20poly1305-sha512-curve25519 [DH31, Modern EC]"),
    ),
    (
        "chacha20poly1305-sha256-x448",
        Some("chacha20poly1305-sha256-curve448 [DH32, Modern EC]"),
    ),
    (
        "chacha20poly1305-sha384-x448",
        Some("chacha20poly1305-sha384-curve448 [DH32, Modern EC]"),
    ),
    (
        "chacha20poly1305-sha512-x448",
        Some("chacha20poly1305-sha512-curve448 [DH32, Modern EC]"),
    ),
];

/// `AeadPhase2()`.
const AEAD_PHASE2: [(&str, Option<&str>); 12] = [
    ("aes256gcm16-modp2048", None),
    ("aes256gcm16-ecp521", None),
    (
        "aes256gcm16-x25519",
        Some("aes256gcm16-curve25519 [DH31, Modern EC]"),
    ),
    (
        "aes256gcm16-x448",
        Some("aes256gcm16-curve448 [DH32, Modern EC]"),
    ),
    ("aes128gcm16-modp2048", None),
    ("aes128gcm16-ecp521", None),
    (
        "aes128gcm16-x25519",
        Some("aes128gcm16-curve25519 [DH31, Modern EC]"),
    ),
    (
        "aes128gcm16-x448",
        Some("aes128gcm16-curve448 [DH32, Modern EC]"),
    ),
    ("aes256gcm16", Some("aes256gcm16 [no PFS]")),
    (
        "chacha20poly1305-x25519",
        Some("chacha20poly1305-curve25519 [DH31, Modern EC]"),
    ),
    (
        "chacha20poly1305-x448",
        Some("chacha20poly1305-curve448 [DH32, Modern EC]"),
    ),
    ("chacha20poly1305", Some("chacha20poly1305 [no PFS]")),
];

const COMMON_AES: [&str; 8] = [
    "aes256-sha256-modp2048",
    "aes256-sha512-modp2048",
    "aes128-sha256-modp2048",
    "aes128-sha512-modp2048",
    "aes256-sha256-modp4096",
    "aes256-sha512-modp4096",
    "aes256-sha256-ecp521",
    "aes256-sha512-ecp521",
];

const INSECURE: [(&str, &str); 12] = [
    ("aes256-sha1-modp2048", "aes256-sha1-modp2048 [DH14]"),
    ("aes192-sha1-modp2048", "aes192-sha1-modp2048 [DH14]"),
    ("aes128-sha1-modp2048", "aes128-sha1-modp2048 [DH14]"),
    ("aes256-sha1-modp4096", "aes256-sha1-modp4096 [DH16]"),
    ("aes256-sha1-ecp521", "aes256-sha1-ecp521 [DH21, NIST EC]"),
    ("aes256-sha256-modp1024", "aes256-sha256-modp1024 [DH2]"),
    ("aes256-sha512-modp1024", "aes256-sha512-modp1024 [DH2]"),
    ("aes256-sha256-modp1536", "aes256-sha256-modp1536 [DH5]"),
    ("aes128-sha256-modp1536", "aes128-sha256-modp1536 [DH5]"),
    (
        "aes256gcm16-sha256-modp1536",
        "aes256gcm16-sha256-modp1536 [DH5]",
    ),
    ("aes256-sha1", "aes256-sha1"),
    ("aes256-sha256", "aes256-sha256"),
];

const DH_GROUPS: [(&str, &str); 15] = [
    ("modp2048", "DH14"),
    ("modp3072", "DH15"),
    ("modp4096", "DH16"),
    ("modp6144", "DH17"),
    ("modp8192", "DH18"),
    ("ecp224", "DH26, NIST EC"),
    ("ecp256", "DH19, NIST EC"),
    ("ecp384", "DH20, NIST EC"),
    ("ecp521", "DH21, NIST EC"),
    ("ecp224bp", "DH27, Brainpool EC"),
    ("ecp256bp", "DH28, Brainpool EC"),
    ("ecp384bp", "DH29, Brainpool EC"),
    ("ecp512bp", "DH30, Brainpool EC"),
    ("x25519", "DH31, Modern EC"),
    ("x448", "DH32, Modern EC"),
];

fn entry(value: Value, optgroup: &str) -> Value {
    json!({"value": value, "optgroup": optgroup})
}

/// `postQuantumCiphers()` for phase 1: hybrid key exchanges, a classical group with one
/// ML-KEM exchange (KE1) added.
const POST_QUANTUM_PHASE1: [(&str, &str); 3] = [
    (
        "aes256gcm16-sha256-x25519-ke1_mlkem768",
        "aes256gcm16-sha256-x25519-ke1_mlkem768 [DH31, ML-KEM-768 (ID 36)]",
    ),
    (
        "aes256gcm16-sha256-ecp256-ke1_mlkem768",
        "aes256gcm16-sha256-ecp256-ke1_mlkem768 [DH19, ML-KEM-768 (ID 36)]",
    ),
    (
        "aes256gcm16-sha384-ecp384-ke1_mlkem1024",
        "aes256gcm16-sha384-ecp384-ke1_mlkem1024 [DH20, ML-KEM-1024 (ID 37)]",
    ),
];

/// `postQuantumCiphers()` for the other phases.
const POST_QUANTUM_PHASE2: [(&str, &str); 3] = [
    (
        "aes256gcm16-x25519-ke1_mlkem768",
        "aes256gcm16-x25519-ke1_mlkem768 [DH31, ML-KEM-768 (ID 36)]",
    ),
    (
        "aes256gcm16-ecp256-ke1_mlkem768",
        "aes256gcm16-ecp256-ke1_mlkem768 [DH19, ML-KEM-768 (ID 36)]",
    ),
    (
        "aes256gcm16-ecp384-ke1_mlkem1024",
        "aes256gcm16-ecp384-ke1_mlkem1024 [DH20, ML-KEM-1024 (ID 37)]",
    ),
];

/// `actionPostLoadingEvent()`'s list for `phase`.
fn options(phase: &str, ctx: &Context) -> Vec<(String, Choice)> {
    let gettext = |text| ctx.catalog.gettext(text).to_string();
    let mut list = Map::new();
    list.insert(
        "default".into(),
        entry(json!(gettext("default")), &gettext("Internal")),
    );
    let aes = gettext("Commonly used AES");
    for cipher in COMMON_AES {
        list.insert(cipher.into(), entry(Value::Null, &aes));
    }
    let aead = gettext("Commonly used combined-mode (AEAD) ciphers");
    let aead_list: &[(&str, Option<&str>)] = if phase == "1" {
        &AEAD_PHASE1
    } else {
        &AEAD_PHASE2
    };
    for (cipher, label) in aead_list {
        list.insert((*cipher).into(), entry(json!(label), &aead));
    }
    let insecure = gettext("Commonly used, but insecure cipher suites");
    for (cipher, label) in INSECURE {
        list.insert(cipher.into(), entry(json!(label), &insecure));
    }
    list.insert(
        "null".into(),
        entry(
            json!(gettext(
                "null (testing only, no encryption and no integrity checking!)"
            )),
            &insecure,
        ),
    );
    let post_quantum = gettext("Post-quantum options");
    let hybrid: &[(&str, &str)] = if phase == "1" {
        &POST_QUANTUM_PHASE1
    } else {
        &POST_QUANTUM_PHASE2
    };
    for (cipher, label) in hybrid {
        list.insert((*cipher).into(), entry(json!(label), &post_quantum));
    }
    let miscellaneous = gettext("Miscellaneous");
    let mut gcm_prf = Map::new();
    for encryption in [
        "aes128",
        "aes192",
        "aes256",
        "aes128gcm16",
        "aes192gcm16",
        "aes256gcm16",
    ] {
        for integrity in ["sha256", "sha384", "sha512", "aesxcbc"] {
            for (group, label) in DH_GROUPS {
                let mut cipher = format!("{encryption}-{integrity}-{group}");
                if encryption.contains("gcm") && phase != "1" {
                    gcm_prf.insert(
                        cipher.clone(),
                        entry(json!(format!("{cipher} [{label}]")), &miscellaneous),
                    );
                    cipher = format!("{encryption}-{group}");
                }
                let described = json!(format!("{cipher} [{label}]"));
                match list.get_mut(&cipher) {
                    None => {
                        list.insert(cipher, entry(described, &miscellaneous));
                    }
                    Some(existing) if empty(&existing["value"]) => existing["value"] = described,
                    Some(_) => {}
                }
            }
        }
    }
    for (cipher, value) in gcm_prf {
        if !list.contains_key(&cipher) {
            list.insert(cipher, value);
        }
    }
    list.into_iter()
        .map(|(cipher, value)| {
            let Value::Object(map) = value else {
                unreachable!("every option is an entry")
            };
            (cipher, Choice::Entry(map))
        })
        .collect()
}

/// PHP's `empty()` of a label: none, `""` or `"0"`.
fn empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => php::empty(text),
        _ => false,
    }
}

impl FieldType for IPsecProposalField {
    fn class(&self) -> &'static str {
        r"OPNsense\IPsec\FieldTypes\IPsecProposalField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        if setter == "phase" {
            self.phase = setter_text(data).trim().to_string();
            return Ok(true);
        }
        Ok(self.list.configure(setter, data))
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        self.options = options(&self.phase, ctx);
        Ok(())
    }

    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        self.list.node_options(state, &self.options, ctx.catalog)
    }

    fn description(&self, state: &FieldState, _ctx: &Context) -> String {
        BaseList::description(state, &self.options)
    }

    fn default_message(&self) -> &'static str {
        NOT_IN_LIST
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.list
            .validators(state, ctx.catalog.gettext(self.default_message()), |item| {
                self.options.iter().any(|(key, _)| key == item)
            })
    }
}
