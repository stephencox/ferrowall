//! `Auth/TOTP.php`: a time-based one-time password (RFC 6238, HMAC-SHA1) in front of (or,
//! reversed, behind) the user's password, for the Local+TOTP and LDAP+TOTP servers.

use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;

/// A server's TOTP settings (`setTOTPProperties()`).
#[derive(Debug, Clone, Copy)]
pub struct Totp {
    /// `timeWindow`, seconds.
    pub window: i64,
    /// `otpLength`, digits.
    pub length: usize,
    /// `graceperiod`, seconds.
    pub grace: i64,
    /// `passwordFirst`: the token after the password.
    pub password_first: bool,
}

impl Default for Totp {
    fn default() -> Totp {
        Totp {
            window: 30,
            length: 6,
            grace: 10,
            password_first: false,
        }
    }
}

impl Totp {
    /// `setTOTPProperties($config)`: a setting that is set (PHP's `!empty()`) replaces the
    /// default.
    pub fn from_server(server: &ferrowall_model::Element) -> Totp {
        let text = |name: &str| super::text(server, name);
        let number = |name: &str| {
            text(name)
                .trim()
                .parse::<i64>()
                .ok()
                .filter(|value| *value != 0)
        };
        let defaults = Totp::default();
        Totp {
            window: number("timeWindow").unwrap_or(defaults.window),
            length: number("otpLength")
                .and_then(|value| usize::try_from(value).ok())
                .unwrap_or(defaults.length),
            grace: number("graceperiod").unwrap_or(defaults.grace),
            password_first: !super::php_empty(&text("passwordFirst")),
        }
    }

    /// `timesToCheck()`: the moments around `now` a token may be for.
    pub fn moments(&self, now: i64) -> Vec<i64> {
        let (step, start) = if self.grace > self.window {
            (self.window, -(self.grace / self.window) * self.window)
        } else {
            (self.grace, -self.grace)
        };
        let mut moments = Vec::new();
        let mut count = start;
        while count <= self.grace {
            moments.push(now + count);
            if self.grace == 0 || step == 0 {
                break;
            }
            count += step;
        }
        moments
    }

    /// `calculateToken($moment, $secret)`: HMAC-SHA1 over the 30 s counter (`pack("N")`, so
    /// 32 bits), truncated to `length` digits.
    pub fn token(&self, moment: i64, secret: &[u8]) -> String {
        let counter = u32::try_from((moment / self.window).rem_euclid(1 << 32)).unwrap_or(0);
        let mut message = [0u8; 8];
        message[4..].copy_from_slice(&counter.to_be_bytes());
        let mut mac = <Hmac<Sha1> as KeyInit>::new_from_slice(secret).expect("HMAC takes any key");
        mac.update(&message);
        let hash = mac.finalize().into_bytes();
        let offset = usize::from(hash[19] & 0xf);
        let code = (u32::from(hash[offset] & 0x7f) << 24)
            | (u32::from(hash[offset + 1]) << 16)
            | (u32::from(hash[offset + 2]) << 8)
            | u32::from(hash[offset + 3]);
        let modulus = 10u64.pow(u32::try_from(self.length).unwrap_or(6));
        format!("{:0width$}", u64::from(code) % modulus, width = self.length)
    }

    /// The token and the password in what was typed, when it is longer than a token.
    pub fn split<'a>(&self, typed: &'a str) -> Option<(&'a str, &'a str)> {
        if typed.len() <= self.length {
            return None;
        }
        let rest = typed.len() - self.length;
        let (code, password) = if self.password_first {
            (typed.get(rest..)?, typed.get(..rest)?)
        } else {
            (typed.get(..self.length)?, typed.get(self.length..)?)
        };
        Some((code, password))
    }

    /// `authTOTP()`: the code is one of the moments' tokens (26.7.10: `===`).
    pub fn verify(&self, seed: &str, code: &str, now: i64) -> bool {
        let secret = base32_decode(seed);
        self.moments(now)
            .into_iter()
            .any(|moment| code == self.token(moment, &secret))
    }

    /// `TOTP::_authenticate()`'s first half: the password after the token checks out, or
    /// `None`. A user without a seed never passes.
    pub fn password_after_token<'a>(
        &self,
        seed: &str,
        typed: &'a str,
        now: i64,
    ) -> Option<&'a str> {
        if seed.is_empty() {
            return None;
        }
        let (code, password) = self.split(typed)?;
        self.verify(seed, code, now).then_some(password)
    }
}

/// `\Base32\Base32::decode()`: RFC 4648, padding and characters outside the alphabet skipped.
pub fn base32_decode(text: &str) -> Vec<u8> {
    let mut bits: u64 = 0;
    let mut count = 0;
    let mut out = Vec::new();
    for byte in text.bytes() {
        let value = match byte.to_ascii_uppercase() {
            letter @ b'A'..=b'Z' => letter - b'A',
            digit @ b'2'..=b'7' => digit - b'2' + 26,
            _ => continue,
        };
        bits = (bits << 5) | u64::from(value);
        count += 5;
        if count >= 8 {
            count -= 8;
            out.push(u8::try_from((bits >> count) & 0xff).unwrap_or(0));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 26.7.10's `authTOTP()` compares with `===`: a code equal to the token only as a
    /// number (a sign, an exponent) no longer passes.
    #[test]
    fn only_the_token_itself_passes() {
        let eight = Totp {
            length: 8,
            ..Totp::default()
        };
        // "12345678901234567890" in base32; at 1111111109 the token is 07081804.
        let seed = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        assert!(eight.verify(seed, "07081804", 1_111_111_109));
        for loose in ["+7081804", "7081804.", " 7081804", "07081804 "] {
            assert!(!eight.verify(seed, loose, 1_111_111_109), "{loose:?}");
        }
    }

    /// RFC 6238, Appendix B, the SHA-1 rows.
    #[test]
    fn totp_matches_rfc_6238_and_phps_window() {
        let secret = b"12345678901234567890";
        let eight = Totp {
            length: 8,
            ..Totp::default()
        };
        for (time, token) in [
            (59, "94287082"),
            (1_111_111_109, "07081804"),
            (1_111_111_111, "14050471"),
            (1_234_567_890, "89005924"),
            (2_000_000_000, "69279037"),
            (20_000_000_000, "65353130"),
        ] {
            assert_eq!(eight.token(time, secret), token, "at {time}");
        }
        // The window PHP checks: 30 s steps of 10 s grace, so now-10, now, now+10.
        assert_eq!(Totp::default().moments(100), [90, 100, 110]);
        let wide = Totp {
            grace: 65,
            ..Totp::default()
        };
        assert_eq!(wide.moments(100), [40, 70, 100, 130, 160]);
    }

    #[test]
    fn the_token_comes_before_the_password_unless_reversed() {
        let totp = Totp::default();
        assert_eq!(totp.split("123456secret"), Some(("123456", "secret")));
        let reversed = Totp {
            password_first: true,
            ..Totp::default()
        };
        assert_eq!(reversed.split("secret123456"), Some(("123456", "secret")));
        assert_eq!(totp.split("123456"), None, "no password after the token");
    }

    #[test]
    fn a_seed_is_base32() {
        assert_eq!(
            base32_decode("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"),
            b"12345678901234567890".to_vec()
        );
    }
}
