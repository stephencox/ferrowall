//! PHP's `password_verify()` and the hashes `User::generatePasswordHash()` makes.
//!
//! OPNsense stores Argon2id (`password_hash()`'s defaults) by default, SHA-512 crypt (`$6$`)
//! in password compliance mode and for API key secrets (`crypt($secret, '$6$')`, an empty
//! salt), and may hold older bcrypt (`$2y$`), `$5$` or `$1$` hashes, all of which
//! `password_verify()` accepts. Anything else does not verify.

use argon2::{PasswordHasher, PasswordVerifier};
use md5::{Digest, Md5};
use sha_crypt::Params;

/// `password_verify($password, $hash)`.
pub fn verify(password: &str, hash: &str) -> bool {
    if hash.starts_with("$2") {
        bcrypt::verify(password, hash).unwrap_or(false)
    } else if hash.starts_with("$6$") || hash.starts_with("$5$") {
        sha_crypt(password, hash).is_some_and(|computed| same(&computed, hash))
    } else if hash.starts_with("$argon2") {
        argon2::Argon2::default()
            .verify_password(password.as_bytes(), hash)
            .is_ok()
    } else if let Some(rest) = hash.strip_prefix("$1$") {
        let salt = rest.split('$').next().unwrap_or("");
        same(&md5_crypt(password.as_bytes(), salt.as_bytes()), hash)
    } else {
        false
    }
}

/// `User::generatePasswordHash()`: `password_hash($password, PASSWORD_ARGON2ID)`, PHP's
/// defaults (64 MiB, 4 passes, one lane, a 16-byte random salt); in password compliance
/// mode SHA-512 crypt with a 16-character random salt, as `openssl passwd -6` writes it.
pub fn hash(password: &str, compliance: bool) -> String {
    if compliance {
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).expect("the system's random source");
        let salt: String = random
            .iter()
            .map(|byte| char::from(ITOA64[usize::from(byte & 0x3f)]))
            .collect();
        sha_crypt(password, &format!("$6${salt}$")).expect("a well-formed SHA-512 crypt setting")
    } else {
        let mut salt = [0u8; 16];
        getrandom::fill(&mut salt).expect("the system's random source");
        let params = argon2::Params::new(65536, 4, 1, Some(32)).expect("PHP's Argon2 defaults");
        argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
            .hash_password_with_salt(password.as_bytes(), &salt)
            .expect("an Argon2id hash")
            .to_string()
    }
}

/// `crypt($text, $setting)` for a `$6$` setting (an API key secret's is the empty salt).
pub fn sha512_crypt(text: &str, setting: &str) -> String {
    sha_crypt(text, setting).expect("a well-formed SHA-512 crypt setting")
}

/// crypt()'s base64 alphabet.
const ITOA64: &[u8] = b"./0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// Compares a computed hash with the stored one in constant time: the stored hash is what is
/// being guessed against.
fn same(computed: &str, stored: &str) -> bool {
    computed.len() == stored.len()
        && computed
            .bytes()
            .zip(stored.bytes())
            .fold(0u8, |diff, (a, b)| diff | (a ^ b))
            == 0
}

/// `crypt()`'s `b64_from_24bit`: three bytes as `count` characters, low bits first.
fn push_b64(out: &mut String, high: u8, middle: u8, low: u8, count: usize) {
    let mut value = (u32::from(high) << 16) | (u32::from(middle) << 8) | u32::from(low);
    for _ in 0..count {
        out.push(char::from(ITOA64[(value & 0x3f) as usize]));
        value >>= 6;
    }
}

/// SHA-512 or SHA-256 crypt (`$6$`/`$5$`) of a password for the setting in `hash`, written as
/// glibc and FreeBSD write it: `rounds=N$` only when not the default 5000, the salt cut to 16
/// characters and allowed to be empty (`crypt($secret, '$6$')`).
pub fn sha_crypt(password: &str, hash: &str) -> Option<String> {
    let (id, rest) = if let Some(rest) = hash.strip_prefix("$6$") {
        ("6", rest)
    } else {
        ("5", hash.strip_prefix("$5$")?)
    };
    let (rounds, rest) = match rest.strip_prefix("rounds=") {
        Some(after) => {
            let (number, rest) = after.split_once('$')?;
            (
                Some(number.parse::<u64>().ok()?.clamp(1000, 999_999_999)),
                rest,
            )
        }
        None => (None, rest),
    };
    let salt = rest.split('$').next().unwrap_or("");
    let salt = &salt[..salt.len().min(16)];
    let params = Params::new(u32::try_from(rounds.unwrap_or(5000)).ok()?).ok()?;
    let mut out = format!("${id}$");
    if let Some(rounds) = rounds {
        out.push_str(&format!("rounds={rounds}$"));
    }
    out.push_str(salt);
    out.push('$');
    if id == "6" {
        let digest = sha_crypt::sha512_crypt(password.as_bytes(), salt.as_bytes(), params);
        for at in 0..21 {
            let (a, b, c) = (at, at + 21, at + 42);
            // The spec's order rotates which of the three is the high byte.
            let order = [(a, b, c), (b, c, a), (c, a, b)][at % 3];
            push_b64(
                &mut out,
                digest[order.0],
                digest[order.1],
                digest[order.2],
                4,
            );
        }
        push_b64(&mut out, 0, 0, digest[63], 2);
    } else {
        let digest = sha_crypt::sha256_crypt(password.as_bytes(), salt.as_bytes(), params);
        for at in 0..10 {
            let (a, b, c) = (at, at + 10, at + 20);
            // SHA-256 crypt rotates the other way: (0,10,20), (21,1,11), (12,22,2), …
            let order = [(a, b, c), (c, a, b), (b, c, a)][at % 3];
            push_b64(
                &mut out,
                digest[order.0],
                digest[order.1],
                digest[order.2],
                4,
            );
        }
        push_b64(&mut out, 0, digest[31], digest[30], 3);
    }
    Some(out)
}

/// MD5 crypt (`$1$`), as FreeBSD's `crypt()` computes it for old hashes.
fn md5_crypt(password: &[u8], salt: &[u8]) -> String {
    let salt = &salt[..salt.len().min(8)];
    let alternate = Md5::new()
        .chain_update(password)
        .chain_update(salt)
        .chain_update(password)
        .finalize();
    let mut context = Md5::new()
        .chain_update(password)
        .chain_update(b"$1$")
        .chain_update(salt);
    let mut left = password.len();
    while left > 0 {
        context.update(&alternate[..left.min(16)]);
        left = left.saturating_sub(16);
    }
    let mut bits = password.len();
    while bits > 0 {
        if bits & 1 == 1 {
            context.update([0u8]);
        } else {
            context.update(&password[..1]);
        }
        bits >>= 1;
    }
    let mut digest = context.finalize();
    for round in 0..1000 {
        let mut next = Md5::new();
        if round & 1 == 1 {
            next.update(password);
        } else {
            next.update(digest);
        }
        if round % 3 != 0 {
            next.update(salt);
        }
        if round % 7 != 0 {
            next.update(password);
        }
        if round & 1 == 1 {
            next.update(digest);
        } else {
            next.update(password);
        }
        digest = next.finalize();
    }
    let mut out = format!("$1${}$", String::from_utf8_lossy(salt));
    for (a, b, c) in [(0, 6, 12), (1, 7, 13), (2, 8, 14), (3, 9, 15), (4, 10, 5)] {
        push_b64(&mut out, digest[a], digest[b], digest[c], 4);
    }
    push_b64(&mut out, 0, 0, digest[11], 2);
    out
}
