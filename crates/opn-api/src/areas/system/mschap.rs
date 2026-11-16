//! MS-CHAPv2 for the RADIUS authenticator, as PHP's `Auth\Radius` builds it
//! through PEAR `Crypt_CHAP_MSv2` (RFC 2759) and sends it in the Microsoft
//! vendor attributes of RFC 2548.
//!
//! `Crypt_CHAP_MSv2` hashes with `hash('md4')` and `hash('sha1')` and encrypts
//! with mcrypt DES-ECB; MD4 and DES are implemented here (SHA-1 lives with the
//! other digests in `authservers`).

/// RADIUS vendor id of Microsoft (`RADIUS_VENDOR_MICROSOFT`).
pub(super) const VENDOR_MICROSOFT: u32 = 311;
/// `RADIUS_MICROSOFT_MS_CHAP_CHALLENGE`.
pub(super) const MS_CHAP_CHALLENGE: u8 = 11;
/// `RADIUS_MICROSOFT_MS_CHAP2_RESPONSE`.
pub(super) const MS_CHAP2_RESPONSE: u8 = 25;

/// The values `new Crypt_CHAP_MSv2()` draws, plus the identity it sends.
#[derive(Clone, Debug)]
pub(super) struct ChapMsV2 {
    /// `$crpt->chapid` (always 1 in `Crypt_CHAP`).
    pub chapid: u8,
    pub peer_challenge: [u8; 16],
    pub auth_challenge: [u8; 16],
}

impl ChapMsV2 {
    /// `Crypt_CHAP::generateChallenge`: each byte is `1 + mt_rand() % 255`,
    /// so a challenge never holds a NUL byte.
    pub(super) fn generate(random: &[u8]) -> Self {
        let mut bytes = random.iter().map(|byte| 1 + byte % 255);
        let mut take = || {
            let mut out = [0u8; 16];
            for slot in out.iter_mut() {
                *slot = bytes.next().unwrap_or(1);
            }
            out
        };
        let peer_challenge = take();
        let auth_challenge = take();
        ChapMsV2 { chapid: 1, peer_challenge, auth_challenge }
    }

    /// `challengeHash()` (RFC 2759 8.2).
    pub(super) fn challenge_hash(&self, username: &str) -> [u8; 8] {
        let mut input = self.peer_challenge.to_vec();
        input.extend_from_slice(&self.auth_challenge);
        input.extend_from_slice(username.as_bytes());
        let digest = super::authservers::sha1(&input);
        let mut out = [0u8; 8];
        out.copy_from_slice(&digest[..8]);
        out
    }

    /// `challengeResponse()`: the 24-byte NT-Response (RFC 2759 8.1).
    pub(super) fn nt_response(&self, username: &str, password: &str) -> [u8; 24] {
        challenge_response(&self.challenge_hash(username), &nt_password_hash(password))
    }

    /// `pack('CCa16a8a24', chapid, 1, peerChallenge, "\0" x 8, response)`:
    /// the MS-CHAP2-Response value (RFC 2548 2.3.2).
    pub(super) fn response_attribute(&self, username: &str, password: &str) -> Vec<u8> {
        let mut out = vec![self.chapid, 1];
        out.extend_from_slice(&self.peer_challenge);
        out.extend_from_slice(&[0u8; 8]);
        out.extend_from_slice(&self.nt_response(username, password));
        out
    }
}

/// `radius_put_vendor_attr`: a Vendor-Specific attribute (type 26) holding
/// one vendor sub-attribute.
pub(super) fn vendor_attribute(vendor: u32, kind: u8, value: &[u8]) -> Vec<u8> {
    let mut out = vendor.to_be_bytes().to_vec();
    out.push(kind);
    out.push((value.len() + 2) as u8);
    out.extend_from_slice(value);
    out
}

/// `Crypt_CHAP_MSv1::str2unicode`: every byte `b` becomes the hex text of
/// `b << 8` and the concatenation is `pack('H*')`ed. For bytes >= 0x10 that is
/// "UTF-16LE of Latin-1"; the quirk for smaller bytes (3 or 1 hex digits) is
/// kept as PHP has it.
pub(super) fn str2unicode(text: &str) -> Vec<u8> {
    let hex: String = text.bytes().map(|byte| format!("{:X}", u32::from(byte) << 8)).collect();
    let digits: Vec<u8> = hex.bytes().map(|digit| (digit as char).to_digit(16).unwrap_or(0) as u8).collect();
    digits.chunks(2).map(|pair| (pair[0] << 4) | pair.get(1).copied().unwrap_or(0)).collect()
}

/// `ntPasswordHash()` (RFC 2759 8.3).
pub(super) fn nt_password_hash(password: &str) -> [u8; 16] {
    md4(&str2unicode(password))
}

/// `_challengeResponse()`: the hash is NUL padded to 21 bytes and each 7-byte
/// third, made a DES key by `_desAddParity`, encrypts the challenge.
pub(super) fn challenge_response(challenge: &[u8; 8], password_hash: &[u8; 16]) -> [u8; 24] {
    let mut padded = [0u8; 21];
    padded[..16].copy_from_slice(password_hash);
    let mut out = [0u8; 24];
    for (index, third) in padded.chunks(7).enumerate() {
        let key = des_add_parity(third);
        out[index * 8..index * 8 + 8].copy_from_slice(&des_encrypt(&key, challenge));
    }
    out
}

/// `_desAddParity`: 56 key bits -> 8 bytes of 7 bits plus an odd parity bit.
pub(super) fn des_add_parity(key: &[u8]) -> [u8; 8] {
    let bits: u64 = key.iter().take(7).fold(0u64, |acc, byte| (acc << 8) | u64::from(*byte));
    let mut out = [0u8; 8];
    for (index, slot) in out.iter_mut().enumerate() {
        let seven = ((bits >> (49 - 7 * index)) & 0x7f) as u8;
        let byte = seven << 1;
        *slot = if byte.count_ones().is_multiple_of(2) { byte | 1 } else { byte };
    }
    out
}

// --- MD4 (RFC 1320) ----------------------------------------------------------

pub(super) fn md4(input: &[u8]) -> [u8; 16] {
    let mut state: [u32; 4] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476];
    let mut message = input.to_vec();
    let bits = (input.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bits.to_le_bytes());
    for chunk in message.chunks(64) {
        let mut x = [0u32; 16];
        for (slot, word) in x.iter_mut().zip(chunk.chunks(4)) {
            *slot = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);
        }
        let [mut a, mut b, mut c, mut d] = state;
        let f = |x: u32, y: u32, z: u32| (x & y) | (!x & z);
        let g = |x: u32, y: u32, z: u32| (x & y) | (x & z) | (y & z);
        let h = |x: u32, y: u32, z: u32| x ^ y ^ z;
        for &i in &[0usize, 4, 8, 12] {
            a = a.wrapping_add(f(b, c, d)).wrapping_add(x[i]).rotate_left(3);
            d = d.wrapping_add(f(a, b, c)).wrapping_add(x[i + 1]).rotate_left(7);
            c = c.wrapping_add(f(d, a, b)).wrapping_add(x[i + 2]).rotate_left(11);
            b = b.wrapping_add(f(c, d, a)).wrapping_add(x[i + 3]).rotate_left(19);
        }
        for i in 0..4usize {
            a = a.wrapping_add(g(b, c, d)).wrapping_add(x[i]).wrapping_add(0x5a827999).rotate_left(3);
            d = d.wrapping_add(g(a, b, c)).wrapping_add(x[i + 4]).wrapping_add(0x5a827999).rotate_left(5);
            c = c.wrapping_add(g(d, a, b)).wrapping_add(x[i + 8]).wrapping_add(0x5a827999).rotate_left(9);
            b = b.wrapping_add(g(c, d, a)).wrapping_add(x[i + 12]).wrapping_add(0x5a827999).rotate_left(13);
        }
        for &i in &[0usize, 2, 1, 3] {
            a = a.wrapping_add(h(b, c, d)).wrapping_add(x[i]).wrapping_add(0x6ed9eba1).rotate_left(3);
            d = d.wrapping_add(h(a, b, c)).wrapping_add(x[i + 8]).wrapping_add(0x6ed9eba1).rotate_left(9);
            c = c.wrapping_add(h(d, a, b)).wrapping_add(x[i + 4]).wrapping_add(0x6ed9eba1).rotate_left(11);
            b = b.wrapping_add(h(c, d, a)).wrapping_add(x[i + 12]).wrapping_add(0x6ed9eba1).rotate_left(15);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d]) {
            *slot = slot.wrapping_add(value);
        }
    }
    let mut out = [0u8; 16];
    for (index, word) in state.iter().enumerate() {
        out[index * 4..index * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    out
}

// --- DES (FIPS 46-3), one ECB block --------------------------------------------

const IP: [u8; 64] = [
    58, 50, 42, 34, 26, 18, 10, 2, 60, 52, 44, 36, 28, 20, 12, 4, 62, 54, 46, 38, 30, 22, 14, 6, 64, 56, 48, 40, 32, 24, 16, 8, 57, 49, 41, 33, 25, 17, 9, 1, 59, 51, 43, 35, 27, 19, 11, 3, 61, 53, 45, 37, 29, 21, 13, 5,
    63, 55, 47, 39, 31, 23, 15, 7,
];
const FP: [u8; 64] = [
    40, 8, 48, 16, 56, 24, 64, 32, 39, 7, 47, 15, 55, 23, 63, 31, 38, 6, 46, 14, 54, 22, 62, 30, 37, 5, 45, 13, 53, 21, 61, 29, 36, 4, 44, 12, 52, 20, 60, 28, 35, 3, 43, 11, 51, 19, 59, 27, 34, 2, 42, 10, 50, 18, 58, 26,
    33, 1, 41, 9, 49, 17, 57, 25,
];
const E: [u8; 48] = [
    32, 1, 2, 3, 4, 5, 4, 5, 6, 7, 8, 9, 8, 9, 10, 11, 12, 13, 12, 13, 14, 15, 16, 17, 16, 17, 18, 19, 20, 21, 20, 21, 22, 23, 24, 25, 24, 25, 26, 27, 28, 29, 28, 29, 30, 31, 32, 1,
];
const P: [u8; 32] = [16, 7, 20, 21, 29, 12, 28, 17, 1, 15, 23, 26, 5, 18, 31, 10, 2, 8, 24, 14, 32, 27, 3, 9, 19, 13, 30, 6, 22, 11, 4, 25];
const PC1: [u8; 56] = [
    57, 49, 41, 33, 25, 17, 9, 1, 58, 50, 42, 34, 26, 18, 10, 2, 59, 51, 43, 35, 27, 19, 11, 3, 60, 52, 44, 36, 63, 55, 47, 39, 31, 23, 15, 7, 62, 54, 46, 38, 30, 22, 14, 6, 61, 53, 45, 37, 29, 21, 13, 5, 28, 20, 12, 4,
];
const PC2: [u8; 48] = [
    14, 17, 11, 24, 1, 5, 3, 28, 15, 6, 21, 10, 23, 19, 12, 4, 26, 8, 16, 7, 27, 20, 13, 2, 41, 52, 31, 37, 47, 55, 30, 40, 51, 45, 33, 48, 44, 49, 39, 56, 34, 53, 46, 42, 50, 36, 29, 32,
];
const SHIFTS: [u32; 16] = [1, 1, 2, 2, 2, 2, 2, 2, 1, 2, 2, 2, 2, 2, 2, 1];
const SBOX: [[u8; 64]; 8] = [
    [
        14, 4, 13, 1, 2, 15, 11, 8, 3, 10, 6, 12, 5, 9, 0, 7, 0, 15, 7, 4, 14, 2, 13, 1, 10, 6, 12, 11, 9, 5, 3, 8, 4, 1, 14, 8, 13, 6, 2, 11, 15, 12, 9, 7, 3, 10, 5, 0, 15, 12, 8, 2, 4, 9, 1, 7, 5, 11, 3, 14, 10, 0, 6, 13,
    ],
    [
        15, 1, 8, 14, 6, 11, 3, 4, 9, 7, 2, 13, 12, 0, 5, 10, 3, 13, 4, 7, 15, 2, 8, 14, 12, 0, 1, 10, 6, 9, 11, 5, 0, 14, 7, 11, 10, 4, 13, 1, 5, 8, 12, 6, 9, 3, 2, 15, 13, 8, 10, 1, 3, 15, 4, 2, 11, 6, 7, 12, 0, 5, 14, 9,
    ],
    [
        10, 0, 9, 14, 6, 3, 15, 5, 1, 13, 12, 7, 11, 4, 2, 8, 13, 7, 0, 9, 3, 4, 6, 10, 2, 8, 5, 14, 12, 11, 15, 1, 13, 6, 4, 9, 8, 15, 3, 0, 11, 1, 2, 12, 5, 10, 14, 7, 1, 10, 13, 0, 6, 9, 8, 7, 4, 15, 14, 3, 11, 5, 2, 12,
    ],
    [
        7, 13, 14, 3, 0, 6, 9, 10, 1, 2, 8, 5, 11, 12, 4, 15, 13, 8, 11, 5, 6, 15, 0, 3, 4, 7, 2, 12, 1, 10, 14, 9, 10, 6, 9, 0, 12, 11, 7, 13, 15, 1, 3, 14, 5, 2, 8, 4, 3, 15, 0, 6, 10, 1, 13, 8, 9, 4, 5, 11, 12, 7, 2, 14,
    ],
    [
        2, 12, 4, 1, 7, 10, 11, 6, 8, 5, 3, 15, 13, 0, 14, 9, 14, 11, 2, 12, 4, 7, 13, 1, 5, 0, 15, 10, 3, 9, 8, 6, 4, 2, 1, 11, 10, 13, 7, 8, 15, 9, 12, 5, 6, 3, 0, 14, 11, 8, 12, 7, 1, 14, 2, 13, 6, 15, 0, 9, 10, 4, 5, 3,
    ],
    [
        12, 1, 10, 15, 9, 2, 6, 8, 0, 13, 3, 4, 14, 7, 5, 11, 10, 15, 4, 2, 7, 12, 9, 5, 6, 1, 13, 14, 0, 11, 3, 8, 9, 14, 15, 5, 2, 8, 12, 3, 7, 0, 4, 10, 1, 13, 11, 6, 4, 3, 2, 12, 9, 5, 15, 10, 11, 14, 1, 7, 6, 0, 8, 13,
    ],
    [
        4, 11, 2, 14, 15, 0, 8, 13, 3, 12, 9, 7, 5, 10, 6, 1, 13, 0, 11, 7, 4, 9, 1, 10, 14, 3, 5, 12, 2, 15, 8, 6, 1, 4, 11, 13, 12, 3, 7, 14, 10, 15, 6, 8, 0, 5, 9, 2, 6, 11, 13, 8, 1, 4, 10, 7, 9, 5, 0, 15, 14, 2, 3, 12,
    ],
    [
        13, 2, 8, 4, 6, 15, 11, 1, 10, 9, 3, 14, 5, 0, 12, 7, 1, 15, 13, 8, 10, 3, 7, 4, 12, 5, 6, 11, 0, 14, 9, 2, 7, 11, 4, 1, 9, 12, 14, 2, 0, 6, 10, 13, 15, 3, 5, 8, 2, 1, 14, 7, 4, 10, 8, 13, 15, 12, 9, 0, 3, 5, 6, 11,
    ],
];

/// Bit `position` (1-based, MSB first) of a `width`-bit value, permuted by `table`.
fn permute(input: u64, width: u32, table: &[u8]) -> u64 {
    table.iter().fold(0u64, |acc, &position| (acc << 1) | ((input >> (width - u32::from(position))) & 1))
}

/// DES-ECB encryption of one 8-byte block (mcrypt `MCRYPT_DES`, `MCRYPT_MODE_ECB`).
pub(super) fn des_encrypt(key: &[u8; 8], block: &[u8; 8]) -> [u8; 8] {
    let key = permute(u64::from_be_bytes(*key), 64, &PC1);
    let (mut c, mut d) = ((key >> 28) & 0x0fff_ffff, key & 0x0fff_ffff);
    let mut subkeys = [0u64; 16];
    for (slot, shift) in subkeys.iter_mut().zip(SHIFTS) {
        c = ((c << shift) | (c >> (28 - shift))) & 0x0fff_ffff;
        d = ((d << shift) | (d >> (28 - shift))) & 0x0fff_ffff;
        *slot = permute((c << 28) | d, 56, &PC2);
    }
    let block = permute(u64::from_be_bytes(*block), 64, &IP);
    let (mut left, mut right) = (block >> 32, block & 0xffff_ffff);
    for subkey in subkeys {
        let expanded = permute(right, 32, &E) ^ subkey;
        let mut substituted = 0u64;
        for (index, sbox) in SBOX.iter().enumerate() {
            let six = ((expanded >> (42 - 6 * index)) & 0x3f) as usize;
            let row = ((six & 0x20) >> 4) | (six & 1);
            let column = (six >> 1) & 0x0f;
            substituted = (substituted << 4) | u64::from(sbox[row * 16 + column]);
        }
        let next = left ^ permute(substituted, 32, &P);
        left = right;
        right = next;
    }
    permute((right << 32) | left, 64, &FP).to_be_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02X}")).collect()
    }

    fn unhex(text: &str) -> Vec<u8> {
        let text: String = text.split_whitespace().collect();
        (0..text.len()).step_by(2).map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap()).collect()
    }

    /// RFC 2759 8.7: GenerateAuthenticatorResponse, to check the hashes
    /// against the RFC's final value too.
    fn authenticator_response(password: &str, nt_response: &[u8; 24], peer: &[u8; 16], auth: &[u8; 16], username: &str) -> String {
        let magic1 = b"Magic server to client signing constant";
        let magic2 = b"Pad to make it do more than one iteration";
        let hash_hash = md4(&nt_password_hash(password));
        let mut first = hash_hash.to_vec();
        first.extend_from_slice(nt_response);
        first.extend_from_slice(magic1);
        let digest = crate::areas::system::authservers::sha1(&first);
        let chap = ChapMsV2 { chapid: 1, peer_challenge: *peer, auth_challenge: *auth };
        let mut second = digest.to_vec();
        second.extend_from_slice(&chap.challenge_hash(username));
        second.extend_from_slice(magic2);
        format!("S={}", hex(&crate::areas::system::authservers::sha1(&second)))
    }

    #[test]
    fn md4_matches_rfc_1320() {
        assert_eq!(hex(&md4(b"")), "31D6CFE0D16AE931B73C59D7E0C089C0");
        assert_eq!(hex(&md4(b"abc")), "A448017AAF21D8525FC10AE87AA6729D");
        assert_eq!(hex(&md4(b"message digest")), "D9130A8164549FE818874806E1C7014B");
        assert_eq!(hex(&md4(b"12345678901234567890123456789012345678901234567890123456789012345678901234567890")), "E33B4DDC9C38F2199C3E7B164FCC0536");
    }

    #[test]
    fn des_matches_the_classic_vector() {
        let key: [u8; 8] = unhex("133457799BBCDFF1").try_into().unwrap();
        let block: [u8; 8] = unhex("0123456789ABCDEF").try_into().unwrap();
        assert_eq!(hex(&des_encrypt(&key, &block)), "85E813540F0AB405");
    }

    #[test]
    fn parity_spreads_seven_bytes_over_eight() {
        // 0xFF.. -> every 7-bit group is 1111111, already odd -> 0xFE.
        assert_eq!(des_add_parity(&[0xff; 7]), [0xfe; 8]);
        // all zero bits get the parity bit set.
        assert_eq!(des_add_parity(&[0; 7]), [0x01; 8]);
    }

    /// RFC 2759 9.2 "Hash Example" and the MS-CHAP-V2 message it builds.
    #[test]
    fn ms_chap_v2_matches_rfc_2759_test_vectors() {
        let username = "User";
        let password = "clientPass";
        let auth: [u8; 16] = unhex("5B5D7C7D7B3F2F3E3C2C602132262628").try_into().unwrap();
        let peer: [u8; 16] = unhex("21402324255E262A28295F2B3A337C7E").try_into().unwrap();
        let chap = ChapMsV2 { chapid: 1, peer_challenge: peer, auth_challenge: auth };
        assert_eq!(hex(&str2unicode(password)), "63006C00690065006E0074005000610073007300");
        assert_eq!(hex(&chap.challenge_hash(username)), "D02E4386BCE91226");
        assert_eq!(hex(&nt_password_hash(password)), "44EBBA8D5312B8D611474411F56989AE");
        assert_eq!(hex(&md4(&nt_password_hash(password))), "41C00C584BD2D91C4017A2A12FA59F3F");
        let response = chap.nt_response(username, password);
        assert_eq!(hex(&response), "82309ECD8D708B5EA08FAA3981CD83544233114A3D85D6DF");
        assert_eq!(authenticator_response(password, &response, &peer, &auth, username), "S=407A5589115FD0D6209F510FE9C04566932CDA56");
        // pack('CCa16a8a24', chapid, 1, peer, zeros, response): RFC 2548 2.3.2.
        let attribute = chap.response_attribute(username, password);
        assert_eq!(attribute.len(), 50);
        assert_eq!(hex(&attribute), format!("0101{}{}{}", hex(&peer), "0".repeat(16), hex(&response)));
        // RFC 2548 2.3 Vendor-Specific framing: vendor id 311, type, length.
        let wrapped = vendor_attribute(VENDOR_MICROSOFT, MS_CHAP2_RESPONSE, &attribute);
        assert_eq!(&wrapped[..6], &[0, 0, 1, 0x37, 25, 52]);
    }

    /// RFC 2759 8 (DES test vector for ChallengeResponse) as in RFC 2433 B.
    #[test]
    fn challenge_response_uses_three_des_keys() {
        // PasswordHash of "MyPw" (RFC 2433 B.2) against challenge 102DB5DF085D3041.
        let hash: [u8; 16] = unhex("FC156AF7EDCD6C0EDDE3337D427F4EAC").try_into().unwrap();
        let challenge: [u8; 8] = unhex("102DB5DF085D3041").try_into().unwrap();
        assert_eq!(hex(&nt_password_hash("MyPw")), "FC156AF7EDCD6C0EDDE3337D427F4EAC");
        assert_eq!(hex(&challenge_response(&challenge, &hash)), "4E9D3C8F9CFD385D5BF4D3246791956CA4C351AB409A3D61");
    }

    /// Values computed on the 26.7 guest by PEAR `Crypt_CHAP_MSv2` itself
    /// (with openssl DES-ECB standing in for mcrypt, see the module notes),
    /// for a password with a multi-byte and a control character.
    #[test]
    fn ms_chap_v2_matches_php_crypt_chap_on_the_guest() {
        let auth: [u8; 16] = unhex("5B5D7C7D7B3F2F3E3C2C602132262628").try_into().unwrap();
        let peer: [u8; 16] = unhex("21402324255E262A28295F2B3A337C7E").try_into().unwrap();
        let chap = ChapMsV2 { chapid: 1, peer_challenge: peer, auth_challenge: auth };
        let password = "p\u{e9}\u{5}w";
        assert_eq!(hex(&nt_password_hash(password)), "A56324D4C070D71E8D7DF0E9325ADCAF");
        assert_eq!(hex(&chap.nt_response("ada", password)), "B271418793379C0979DBD6B9D166544DBCE3C727950684E4");
        assert_eq!(hex(&chap.nt_response("User", "clientPass")), "82309ECD8D708B5EA08FAA3981CD83544233114A3D85D6DF");
    }

    #[test]
    fn str2unicode_keeps_the_php_quirk_for_low_bytes() {
        // 0x05 << 8 = 0x500 -> "500"; "A" -> "4100": "5004100" -> 50 04 10 00.
        assert_eq!(str2unicode("\u{5}A"), vec![0x50, 0x04, 0x10, 0x00]);
        // Multi-byte UTF-8 is converted byte by byte, as PHP's strlen() loop does.
        assert_eq!(str2unicode("é"), vec![0xC3, 0x00, 0xA9, 0x00]);
    }

    #[test]
    fn challenges_never_contain_nul() {
        let chap = ChapMsV2::generate(&[0u8; 32]);
        assert!(chap.peer_challenge.iter().all(|byte| *byte == 1));
        let chap = ChapMsV2::generate(&[255u8; 32]);
        assert!(chap.auth_challenge.iter().all(|byte| *byte == 1));
        let chap = ChapMsV2::generate(&[254u8; 32]);
        assert!(chap.auth_challenge.iter().all(|byte| *byte == 255));
        assert_eq!(chap.chapid, 1);
    }
}
