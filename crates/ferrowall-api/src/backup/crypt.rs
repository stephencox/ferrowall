//! `OPNsense\Backup\Base::encrypt()` and `decrypt()`, which run `openssl enc`: AES-256-CBC
//! with a key from PBKDF2-SHA512 (100000 iterations) and openssl's `Salted__` header,
//! base64 under the `---- BEGIN config.xml ----` armour and its headers; decrypting also
//! takes a pre-21.7 file (the key from MD5, as `openssl enc -md md5` derived it).

use aes::Aes256;
use base64::Engine;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};

/// `encrypt()`'s defaults: the cipher, hash and iterations it writes in the headers.
const CIPHER: &str = "aes-256-cbc";
const HASH: &str = "sha512";
const ITERATIONS: u32 = 100_000;

/// openssl's `-pass file:` password: the file's first line, without its newline, at most
/// 1023 bytes (`APP_PASS_LEN`); an empty file is an error.
fn pass(password: &str) -> Option<&[u8]> {
    if password.is_empty() {
        return None;
    }
    let line = password.split('\n').next().unwrap_or_default().as_bytes();
    Some(&line[..line.len().min(1023)])
}

/// `-md <hash>`'s digest of `data`.
fn digest(hash: &str, data: &[u8]) -> Option<Vec<u8>> {
    use md5::Digest as _;
    match hash {
        "md5" => Some(md5::Md5::digest(data).to_vec()),
        "sha256" => Some(<sha2::Sha256 as sha2::Digest>::digest(data).to_vec()),
        "sha512" => Some(<sha2::Sha512 as sha2::Digest>::digest(data).to_vec()),
        _ => None,
    }
}

/// openssl's key and IV for AES-256-CBC: PBKDF2-HMAC-`hash` with `iterations`, or
/// `EVP_BytesToKey()` with `hash` and one round, as before `-pbkdf2`.
fn key_and_iv(
    password: &[u8],
    salt: &[u8],
    hash: &str,
    iterations: Option<u32>,
) -> Option<[u8; 48]> {
    let mut out = [0u8; 48];
    match iterations {
        Some(rounds) => match hash {
            "sha256" => pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password, salt, rounds, &mut out),
            "sha512" => pbkdf2::pbkdf2_hmac::<sha2::Sha512>(password, salt, rounds, &mut out),
            _ => return None,
        },
        None => {
            let mut derived: Vec<u8> = Vec::new();
            let mut previous: Vec<u8> = Vec::new();
            while derived.len() < out.len() {
                let input = [previous.as_slice(), password, salt].concat();
                previous = digest(hash, &input)?;
                derived.extend_from_slice(&previous);
            }
            let length = out.len();
            out.copy_from_slice(&derived[..length]);
        }
    }
    Some(out)
}

/// `chunk_split($text, 76, "\n")`.
fn chunk_split(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 76 + 1);
    for chunk in text.as_bytes().chunks(76) {
        out.push_str(std::str::from_utf8(chunk).unwrap_or_default());
        out.push('\n');
    }
    out
}

/// `encrypt($data, $pass)`: the armoured file, `None` when openssl would fail.
pub fn encrypt(data: &[u8], password: &str, version: &str) -> Option<String> {
    let mut salt = [0u8; 8];
    getrandom::fill(&mut salt).ok()?;
    encrypt_with_salt(data, password, version, salt)
}

/// `encrypt()` with the salt given rather than openssl's random one.
pub(crate) fn encrypt_with_salt(
    data: &[u8],
    password: &str,
    version: &str,
    salt: [u8; 8],
) -> Option<String> {
    let derived = key_and_iv(pass(password)?, &salt, HASH, Some(ITERATIONS))?;
    let encryptor =
        cbc::Encryptor::<Aes256>::new_from_slices(&derived[..32], &derived[32..]).ok()?;
    let body = encryptor.encrypt_padded_vec::<Pkcs7>(data);
    let file = [b"Salted__".as_slice(), &salt, &body].concat();
    let encoded = base64::engine::general_purpose::STANDARD.encode(file);
    Some(format!(
        "---- BEGIN config.xml ----\nVersion: {version}\nCipher: {}\nPBKDF2: {ITERATIONS}\nHash: {}\n\n{}---- END config.xml ----\n",
        CIPHER.to_uppercase(),
        HASH.to_uppercase(),
        chunk_split(&encoded),
    ))
}

/// PHP's non-strict `base64_decode()`: characters outside the alphabet are skipped.
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let kept: String = text
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/'))
        .collect();
    let engine = base64::engine::GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::GeneralPurposeConfig::new()
            .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent)
            .with_decode_allow_trailing_bits(true),
    );
    engine.decode(kept).ok()
}

/// `decrypt($data, $pass)`: the plain file, `None` when openssl fails (a wrong password).
pub fn decrypt(text: &str, password: &str) -> Option<Vec<u8>> {
    // "pre-21.7 compat defaults, do not change"
    let (mut cipher, mut hash, mut iterations) = (CIPHER.to_string(), "md5".to_string(), None);
    let mut body = Vec::new();
    for line in text.split('\n') {
        if line.contains(':') {
            // `list ($header, $value) = explode(':', $val)`
            let mut parts = line.split(':');
            let header = parts.next().unwrap_or_default().trim().to_lowercase();
            let value = parts.next().unwrap_or_default().trim().to_string();
            match header.as_str() {
                "cipher" => cipher = value.to_lowercase(),
                "hash" => hash = value.to_lowercase(),
                "pbkdf2" => iterations = Some(value),
                _ => {}
            }
        } else if !line.contains("---- BEGIN config.xml ----")
            && !line.contains("---- END config.xml ----")
        {
            body.push(line);
        }
    }
    if cipher != CIPHER {
        return None;
    }
    let file = base64_decode(&body.join("\n"))?;
    let rest = file.strip_prefix(b"Salted__")?;
    if rest.len() < 8 {
        return None;
    }
    let (salt, sealed) = rest.split_at(8);
    let rounds = match iterations {
        Some(value) => Some(value.parse::<u32>().ok().filter(|rounds| *rounds > 0)?),
        None => None,
    };
    let derived = key_and_iv(pass(password)?, salt, &hash, rounds)?;
    let decryptor =
        cbc::Decryptor::<Aes256>::new_from_slices(&derived[..32], &derived[32..]).ok()?;
    decryptor.decrypt_padded_vec::<Pkcs7>(sealed).ok()
}

#[cfg(test)]
mod tests {
    use super::{decrypt, encrypt, encrypt_with_salt};
    use std::path::PathBuf;

    /// tools/goldens/backup_crypt.sh's password and salt.
    const PASSWORD: &str = "lab-backup-pass-1";
    const SALT: [u8; 8] = [0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef];

    fn recorded(name: &str) -> Vec<u8> {
        std::fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("testdata/backup")
                .join(name),
        )
        .unwrap()
    }

    fn text(name: &str) -> String {
        String::from_utf8(recorded(name)).unwrap()
    }

    /// Review Focus 5: what the stock GUI encrypted (now, and before 21.7) decrypts, and a
    /// wrong password fails.
    #[test]
    fn backups_decrypt_what_php_encrypted() {
        let sample = recorded("sample.xml");
        assert_eq!(
            decrypt(&text("php_pbkdf2.txt"), PASSWORD),
            Some(sample.clone())
        );
        assert_eq!(decrypt(&text("php_md5.txt"), PASSWORD), Some(sample));
        assert_eq!(decrypt(&text("php_pbkdf2.txt"), "not-the-password"), None);
        assert_eq!(decrypt(&text("php_md5.txt"), "not-the-password"), None);
    }

    /// ferrowall's file is openssl's byte for byte (with its salt), which PHP decrypted to
    /// the sample on the throwaway VM.
    #[test]
    fn ferrowall_encrypts_what_php_decrypts() {
        let sample = recorded("sample.xml");
        let version = text("version.txt");
        let ours = encrypt_with_salt(&sample, PASSWORD, &version, SALT).unwrap();
        assert_eq!(ours, text("openssl_salt.txt"));
        assert_eq!(recorded("php_decrypted.txt"), sample);
    }

    #[test]
    fn an_encrypted_file_decrypts_with_its_password_only() {
        let sample = recorded("sample.xml");
        let first = encrypt(&sample, PASSWORD, "OPNsense 26.7").unwrap();
        let second = encrypt(&sample, PASSWORD, "OPNsense 26.7").unwrap();
        assert_ne!(first, second, "a new salt each time");
        assert_eq!(decrypt(&first, PASSWORD), Some(sample));
        assert_eq!(decrypt(&first, "other"), None);
        assert_eq!(encrypt(b"data", "", "OPNsense 26.7"), None, "no password");
    }
}
