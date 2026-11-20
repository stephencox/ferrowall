//! MS-CHAPv2 (RFC 2759) for the RADIUS authenticator, as PHP's `Auth\Radius` builds it with
//! PEAR's `Crypt_CHAP_MSv2` and sends it in the Microsoft vendor attributes (RFC 2548).

use des::cipher::{BlockCipherEncrypt, KeyInit};
use md4::{Digest, Md4};
use sha1::Sha1;

/// `str2unicode()`: each byte followed by a NUL, as PEAR writes it (UTF-16LE for ASCII; a
/// byte above 127 stays a single byte, as PHP's does).
fn str2unicode(text: &str) -> Vec<u8> {
    text.bytes().flat_map(|byte| [byte, 0]).collect()
}

/// `ChallengeHash()`: SHA-1 of the peer's and the authenticator's challenges and the user
/// name, its first 8 bytes.
pub fn challenge_hash(peer: &[u8], authenticator: &[u8], user: &str) -> Vec<u8> {
    let mut sha = Sha1::new();
    sha.update(peer);
    sha.update(authenticator);
    sha.update(user.as_bytes());
    sha.finalize()[..8].to_vec()
}

/// `NtPasswordHash()`: MD4 of the password as `str2unicode()` writes it.
pub fn password_hash(password: &str) -> [u8; 16] {
    let mut md4 = Md4::new();
    md4.update(str2unicode(password));
    md4.finalize().into()
}

/// A DES key from 7 bytes: each 7 bits followed by a (parity) bit DES ignores.
fn des_key(seven: &[u8]) -> [u8; 8] {
    let mut bits: u64 = 0;
    for byte in seven {
        bits = (bits << 8) | u64::from(*byte);
    }
    let mut key = [0u8; 8];
    for (index, byte) in key.iter_mut().enumerate() {
        let shift = 49 - 7 * index;
        *byte = u8::try_from(((bits >> shift) & 0x7f) << 1).unwrap_or(0);
    }
    key
}

/// `ChallengeResponse()`: the challenge DES-encrypted under each third of the zero-padded
/// password hash.
fn challenge_response(challenge: &[u8], hash: &[u8; 16]) -> [u8; 24] {
    let mut padded = [0u8; 21];
    padded[..16].copy_from_slice(hash);
    let mut out = [0u8; 24];
    for (third, chunk) in padded.chunks(7).enumerate() {
        let cipher = des::Des::new_from_slice(&des_key(chunk)).expect("an 8-byte DES key");
        let mut block = [0u8; 8];
        block.copy_from_slice(&challenge[..8]);
        let mut block = block.into();
        cipher.encrypt_block(&mut block);
        out[third * 8..third * 8 + 8].copy_from_slice(&block);
    }
    out
}

/// `GenerateNTResponse()`: the 24-byte NT-Response for `user` and `password`.
pub fn nt_response(authenticator: &[u8], peer: &[u8], user: &str, password: &str) -> [u8; 24] {
    challenge_response(
        &challenge_hash(peer, authenticator, user),
        &password_hash(password),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    }

    /// RFC 2759, section 9.2.
    #[test]
    fn ms_chap_v2_matches_rfc_2759() {
        let authenticator = hex("5B5D7C7D7B3F2F3E3C2C602132262628");
        let peer = hex("21402324255E262A28295F2B3A337C7E");
        assert_eq!(
            challenge_hash(&peer, &authenticator, "User"),
            hex("D02E4386BCE91226")
        );
        assert_eq!(
            password_hash("clientPass").to_vec(),
            hex("44EBBA8D5312B8D611474411F56989AE")
        );
        assert_eq!(
            nt_response(&authenticator, &peer, "User", "clientPass").to_vec(),
            hex("82309ECD8D708B5EA08FAA3981CD83544233114A3D85D6DF")
        );
    }
}
