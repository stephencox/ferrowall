//! The PHP `openssl_*` calls the VPN controllers make (key generation, key
//! and certificate inspection, PKCS#12 export), done with `/usr/bin/openssl`.
//! Every call passes its arguments as an argv list and its data on stdin
//! (passwords through the child's environment), never through a shell.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const OPENSSL: &str = "/usr/bin/openssl";

/// What OpenSSL 3 queues (and PHP's `openssl_error_string()` reports) when no
/// decoder accepts the input; the CLI prints no error stack for it.
pub const DECODER_UNSUPPORTED: &str = "error:1E08010C:DECODER routines::unsupported";

/// Run `openssl <args>` with `input` on stdin; stdout on success.
pub fn run(args: &[&str], input: &[u8], env: &[(&str, &str)]) -> Result<Vec<u8>, String> {
    let mut command = Command::new(OPENSSL);
    command.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (key, value) in env {
        command.env(key, value);
    }
    let mut child = command.spawn().map_err(|err| err.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        // A failing write (openssl exited early) shows up in the exit status.
        let _ = stdin.write_all(input);
    }
    let output = child.wait_with_output().map_err(|err| err.to_string())?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

/// PHP's lenient `base64_decode`: characters outside the alphabet are skipped.
pub fn base64_decode(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0;
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    out
}

pub fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
    }
    out
}

/// SHA-1 (FIPS 180-4), for PHP's `hash('sha1', ...)` key fingerprints.
pub fn sha1(message: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let mut data = message.to_vec();
    let length = (message.len() as u64).wrapping_mul(8);
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&length.to_be_bytes());
    for block in data.chunks(64) {
        let mut w = [0u32; 80];
        for (index, word) in block.chunks(4).enumerate() {
            w[index] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for index in 16..80 {
            w[index] = (w[index - 3] ^ w[index - 8] ^ w[index - 14] ^ w[index - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (index, word) in w.iter().enumerate() {
            let (f, k) = match index {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let next = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = next;
        }
        for (slot, value) in h.iter_mut().zip([a, b, c, d, e]) {
            *slot = slot.wrapping_add(value);
        }
    }
    let mut out = [0u8; 20];
    for (index, word) in h.iter().enumerate() {
        out[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// The base64 body of the first `-----BEGIN <label>-----` block.
fn pem_block<'a>(text: &'a str, label: &str) -> Option<&'a str> {
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let start = text.find(&begin)? + begin.len();
    let stop = start + text[start..].find(&end)?;
    Some(&text[start..stop])
}

/// `openssl_pkey_get_details()` of a loaded key, as far as the controllers use it.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyDetails {
    /// `OPENSSL_KEYTYPE_*`: RSA 0, DSA 1, DH 2, EC 3, X25519 4, ED25519 5, X448 6, ED448 7, else -1.
    pub kind: i64,
    pub bits: u64,
    /// The SubjectPublicKeyInfo PEM (`$details['key']`).
    pub public_pem: String,
}

fn details_from(output: &str) -> Option<KeyDetails> {
    let body = pem_block(output, "PUBLIC KEY")?;
    let public_pem = format!("-----BEGIN PUBLIC KEY-----{body}-----END PUBLIC KEY-----\n");
    let text = &output[output.find("-----END PUBLIC KEY-----")? + 24..];
    let first = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("");
    let kind = if first.starts_with("ED25519") {
        5
    } else if first.starts_with("X25519") {
        4
    } else if first.starts_with("ED448") {
        7
    } else if first.starts_with("X448") {
        6
    } else if first.starts_with("DH") {
        2
    } else if first.starts_with("Public-Key:") && text.contains("Modulus:") {
        0
    } else if first.starts_with("Public-Key:") && (text.contains("ASN1 OID:") || text.contains("Field Type:")) {
        3
    } else if first.starts_with("Public-Key:") && text.contains("P:") && text.contains("Q:") {
        1
    } else {
        -1
    };
    let bits = first.split_once('(').and_then(|(_, rest)| rest.split_whitespace().next()).and_then(|value| value.parse().ok()).unwrap_or(0);
    Some(KeyDetails { kind, bits, public_pem })
}

/// `openssl_pkey_get_public()` (a public key or a certificate) or
/// `openssl_pkey_get_private()` (no passphrase) followed by
/// `openssl_pkey_get_details()`; `Err` when the key does not load.
pub fn load_key(text: &str, public: bool) -> Result<KeyDetails, String> {
    let output = if public {
        let key = if text.contains("-----BEGIN CERTIFICATE-----") {
            run(&["x509", "-noout", "-pubkey"], text.as_bytes(), &[]).map_err(|_| DECODER_UNSUPPORTED.to_string())?
        } else {
            text.as_bytes().to_vec()
        };
        run(&["pkey", "-pubin", "-pubout", "-text_pub"], &key, &[])
    } else {
        run(&["pkey", "-passin", "pass:", "-pubout", "-text_pub"], text.as_bytes(), &[])
    };
    let output = output.map_err(|_| DECODER_UNSUPPORTED.to_string())?;
    details_from(&String::from_utf8_lossy(&output)).ok_or_else(|| DECODER_UNSUPPORTED.to_string())
}

/// `substr(chunk_split(hash('sha1', base64_decode(<SPKI body>)), 2, ':'), 0, -1)`.
pub fn fingerprint(public_pem: &str) -> String {
    let der = base64_decode(pem_block(public_pem, "PUBLIC KEY").unwrap_or(""));
    sha1(&der).iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().join(":")
}

/// `openssl_pkey_new()` + `openssl_pkey_export()` + `$details['key']`:
/// (public PEM, PKCS#8 private PEM).
pub fn generate_key(rsa_bits: Option<u32>, curve: Option<&str>) -> Result<(String, String), String> {
    let private = match (rsa_bits, curve) {
        (Some(bits), _) => run(&["genpkey", "-algorithm", "RSA", "-pkeyopt", &format!("rsa_keygen_bits:{bits}")], b"", &[])?,
        (None, Some(curve)) => run(&["genpkey", "-algorithm", "EC", "-pkeyopt", &format!("ec_paramgen_curve:{curve}"), "-pkeyopt", "ec_param_enc:named_curve"], b"", &[])?,
        (None, None) => return Err("no key type".into()),
    };
    let public = run(&["pkey", "-pubout"], &private, &[])?;
    Ok((String::from_utf8_lossy(&public).into_owned(), String::from_utf8_lossy(&private).into_owned()))
}

/// The parts of `openssl_x509_parse()` the OpenVPN export reads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CertInfo {
    /// Subject RDNs in certificate order with PHP's short names; a name
    /// that occurs more than once collects its values (PHP makes it an array).
    pub subject: Vec<(String, Vec<String>)>,
    pub key_usage: String,
    pub extended_key_usage: String,
}

impl CertInfo {
    pub fn common_name(&self) -> Option<&str> {
        self.subject.iter().find(|(key, _)| key == "CN").and_then(|(_, values)| values.first()).map(String::as_str)
    }

    /// `Store::getCertificate()['is_server']`.
    pub fn is_server(&self) -> bool {
        self.extended_key_usage.contains("TLS Web Server Authentication")
            && self.key_usage.contains("Digital Signature")
            && (self.key_usage.contains("Key Encipherment") || self.key_usage.contains("Key Agreement"))
    }
}

fn parse_cert_output(output: &str) -> CertInfo {
    let mut info = CertInfo::default();
    let mut section = "";
    for line in output.lines() {
        if let Some(rest) = line.strip_prefix("subject=") {
            section = "subject";
            if !rest.trim().is_empty() {
                push_rdn(&mut info.subject, rest.trim());
            }
            continue;
        }
        if line.starts_with("X509v3 Key Usage") {
            section = "ku";
            continue;
        }
        if line.starts_with("X509v3 Extended Key Usage") {
            section = "eku";
            continue;
        }
        if !line.starts_with(' ') {
            section = "";
            continue;
        }
        let value = line.trim();
        match section {
            "subject" => push_rdn(&mut info.subject, value),
            "ku" => info.key_usage = value.to_string(),
            "eku" => info.extended_key_usage = value.to_string(),
            _ => {}
        }
    }
    info
}

fn push_rdn(subject: &mut Vec<(String, Vec<String>)>, line: &str) {
    for part in line.split(" + ") {
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        match subject.iter_mut().find(|(name, _)| name == key) {
            Some((_, values)) => values.push(value.to_string()),
            None => subject.push((key.to_string(), vec![value.to_string()])),
        }
    }
}

/// Subject and key usage of a PEM certificate (`openssl_x509_parse`).
pub fn cert_info(pem: &str) -> Option<CertInfo> {
    let output = run(&["x509", "-noout", "-subject", "-nameopt", "sep_multiline,sname,utf8,-esc_msb", "-ext", "keyUsage,extendedKeyUsage"], pem.as_bytes(), &[]).ok()?;
    Some(parse_cert_output(&String::from_utf8_lossy(&output)))
}

pub fn create_private_dir(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(path).map_err(|err| err.to_string())
}

/// A private (0700) scratch directory, removed on drop.
pub struct TempDir {
    pub path: PathBuf,
}

impl TempDir {
    pub fn new(prefix: &str) -> Result<TempDir, String> {
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.as_nanos()).unwrap_or(0);
        let path = std::env::temp_dir().join(format!("{prefix}{}{:x}", std::process::id(), nonce));
        if path.exists() {
            return Err("temporary directory exists".into());
        }
        create_private_dir(&path)?;
        Ok(TempDir { path })
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// `openssl_pkcs12_export($crt, $p12, $prv, $pass, ['extracerts' => <CA list>])`.
/// The key and certificates go through files in a private scratch dir
/// (openssl reads `-in` twice), the password through the environment.
pub fn pkcs12(crt: &str, prv: &str, pass: &str, cas: Option<&str>) -> Option<Vec<u8>> {
    let dir = TempDir::new("_p12").ok()?;
    let write = |name: &str, text: &str| -> Option<String> {
        let path = dir.path.join(name);
        std::fs::write(&path, text).ok()?;
        Some(path.to_string_lossy().into_owned())
    };
    let crt_path = write("crt.pem", crt)?;
    let key_path = write("key.pem", prv)?;
    let mut args = vec!["pkcs12".to_string(), "-export".into(), "-in".into(), crt_path, "-inkey".into(), key_path];
    if let Some(cas) = cas {
        // preg_match_all of every BEGIN/END CERTIFICATE block.
        let mut extra = String::new();
        let mut rest = cas;
        while let Some(start) = rest.find("-----BEGIN CERTIFICATE-----") {
            let Some(len) = rest[start..].find("-----END CERTIFICATE-----") else {
                break;
            };
            let end = start + len + "-----END CERTIFICATE-----".len();
            extra.push_str(&rest[start..end]);
            extra.push('\n');
            rest = &rest[end..];
        }
        if !extra.is_empty() {
            args.push("-certfile".into());
            args.push(write("cas.pem", &extra)?);
        }
    }
    args.push("-passout".into());
    args.push("env:OPN_PKCS12_PASS".into());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    run(&args, b"", &[("OPN_PKCS12_PASS", pass)]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_matches_the_standard_vectors() {
        let hex = |bytes: [u8; 20]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
        assert_eq!(hex(sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex(sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(hex(sha1(&[b'a'; 1000])), "291e9a6c66994949b57ba5e650361e98fc36b1ba");
    }

    #[test]
    fn base64_round_trips_and_skips_newlines() {
        assert_eq!(base64_encode(b"ab"), "YWI=");
        assert_eq!(base64_decode("YW\nJj\nZA=="), b"abcd");
    }

    /// Captured from `openssl pkey -pubout -text_pub` of the EC key PHP
    /// accepted on the guest (keySize 384, fingerprint below).
    #[test]
    fn details_and_fingerprint_follow_php() {
        let output = "-----BEGIN PUBLIC KEY-----\nMHYwEAYHKoZIzj0CAQYFK4EEACIDYgAEgQUL0ZePpVtsTHkvr4b+OhEks3H4wx8t\nXQpCQw3RD4oq2yaHQr2+xop3Iq7yLZXBkfKnEX51nFf5UeHb7MOk/I+dZR18vmRt\nOROR0rNvIeA+2ruMS1UlDZTi5xEBXn3D\n-----END PUBLIC KEY-----\nPublic-Key: (384 bit)\npub:\n    04:81\nASN1 OID: secp384r1\nNIST CURVE: P-384\n";
        let details = details_from(output).unwrap();
        assert_eq!((details.kind, details.bits), (3, 384));
        assert_eq!(fingerprint(&details.public_pem), "15:50:ec:5c:d5:e5:a2:10:e3:61:cd:16:76:5f:d7:c8:b9:3d:13:65");
        let rsa = details_from("-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----\nPublic-Key: (2048 bit)\nModulus:\n    00:aa\nExponent: 65537 (0x10001)\n").unwrap();
        assert_eq!((rsa.kind, rsa.bits), (0, 2048));
        let ed = details_from("-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----\nED25519 Public-Key:\npub:\n    3b\n").unwrap();
        assert_eq!(ed.kind, 5);
    }

    #[test]
    fn certificate_output_parses_subject_and_usage() {
        let output = "subject=\n    C=NZ\n    O=Lab\n    OU=a + OU=b\n    CN=agent-f2-test\nX509v3 Key Usage: critical\n    Digital Signature, Key Encipherment\nX509v3 Extended Key Usage: \n    TLS Web Server Authentication\n";
        let info = parse_cert_output(output);
        assert_eq!(info.common_name(), Some("agent-f2-test"));
        assert_eq!(info.subject[2], ("OU".to_string(), vec!["a".to_string(), "b".to_string()]));
        assert!(info.is_server());
        let client = parse_cert_output("subject=CN = x\nX509v3 Extended Key Usage: \n    TLS Web Client Authentication\n");
        assert!(!client.is_server());
    }

    /// Real openssl round trip, when the host has `/usr/bin/openssl`.
    #[test]
    fn generated_keys_load_back_with_matching_fingerprints() {
        if !std::path::Path::new(OPENSSL).exists() {
            return;
        }
        let (public, private) = generate_key(None, Some("prime256v1")).unwrap();
        assert!(public.starts_with("-----BEGIN PUBLIC KEY-----"));
        assert!(private.starts_with("-----BEGIN PRIVATE KEY-----"));
        let a = load_key(&public, true).unwrap();
        let b = load_key(&private, false).unwrap();
        assert_eq!((a.kind, a.bits), (3, 256));
        assert_eq!(fingerprint(&a.public_pem), fingerprint(&b.public_pem));
        assert_eq!(load_key("garbage", true), Err(DECODER_UNSUPPORTED.to_string()));
        assert!(load_key(&private, true).is_err());
    }

    /// A self-signed cert exported like `export_pkcs12` reads back with its key and CA.
    #[test]
    fn pkcs12_bundles_key_cert_and_ca() {
        if !std::path::Path::new(OPENSSL).exists() {
            return;
        }
        let dir = TempDir::new("_p12test").unwrap();
        let key = dir.path.join("k.pem");
        let crt = dir.path.join("c.pem");
        let made = Command::new(OPENSSL)
            .args(["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-days", "1", "-subj", "/CN=agent-f2-test"])
            .arg("-keyout")
            .arg(&key)
            .arg("-out")
            .arg(&crt)
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(made.success());
        let (crt, key) = (std::fs::read_to_string(crt).unwrap(), std::fs::read_to_string(key).unwrap());
        let p12 = pkcs12(&crt, &key, "pw", Some(&format!("{crt}\n{crt}"))).unwrap();
        let info = run(&["pkcs12", "-nodes", "-passin", "pass:pw"], &p12, &[]).unwrap();
        let info = String::from_utf8_lossy(&info);
        assert_eq!(info.matches("BEGIN CERTIFICATE").count(), 3);
        assert_eq!(info.matches("BEGIN PRIVATE KEY").count(), 1);
        assert_eq!(cert_info(&crt).unwrap().common_name(), Some("agent-f2-test"));
    }
}
