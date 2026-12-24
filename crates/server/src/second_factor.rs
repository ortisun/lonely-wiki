//! The second factor of a person who signs in with a password: the codes that an authenticator
//! app shows (TOTP, RFC 6238), the address that ties the app to the account, and the recovery
//! codes for when the phone is lost. Ports `apps/server/src/second-factor.ts`. Nothing here
//! reads the database: [`crate::principals`] keeps what these functions make and check.

use hmac::{Hmac, KeyInit as _, Mac as _};
use lonely_wiki_core::js::{encode_uri_component, is_space};
use qrcode::{Color, EcLevel, QrCode};
use sha1::Sha1;
use subtle::ConstantTimeEq;

use crate::errors::{Error, Result};

/// What every authenticator app reads without being told: SHA-1, six digits, thirty seconds.
const DIGITS: u32 = 6;
const PERIOD: i64 = 30;
/// How many recovery codes a person gets.
pub const RECOVERY_CODES: usize = 10;

const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// Bytes as base32 (RFC 4648), without the `=` at the end, as an app expects a secret.
///
/// ```
/// use lonely_wiki_server::second_factor::base32;
/// assert_eq!(base32(b"foobar"), "MZXW6YTBOI");
/// ```
#[must_use]
pub fn base32(bytes: &[u8]) -> String {
    let (mut text, mut bits, mut held) = (String::new(), 0_u32, 0_u32);
    for byte in bytes {
        held = ((held << 8) | u32::from(*byte)) & 0xffff;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            text.push(char::from(ALPHABET[((held >> bits) & 31) as usize]));
        }
    }
    if bits > 0 {
        text.push(char::from(ALPHABET[((held << (5 - bits)) & 31) as usize]));
    }
    text
}

/// The bytes of a base32 text. Spaces, padding and small letters are those of someone typing.
///
/// # Errors
/// 400 when a character is not one of base32.
pub fn from_base32(text: &str) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let (mut bits, mut held) = (0_u32, 0_u32);
    let typed: String = text.chars().filter(|one| !is_space(*one) && *one != '=').collect();
    for one in typed.to_uppercase().chars() {
        let Some(value) = ALPHABET.iter().position(|letter| char::from(*letter) == one) else {
            return Err(Error::wiki(400, format!("`{one}` is not a character of base32.")));
        };
        held = ((held << 5) | u32::try_from(value).unwrap_or(0)) & 0xfff;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push(u8::try_from((held >> bits) & 255).unwrap_or(0));
        }
    }
    Ok(bytes)
}

/// The code of a counter (HOTP, RFC 4226): the HMAC-SHA-1 of the counter, cut to some digits.
///
/// ```
/// use lonely_wiki_server::second_factor::hotp;
/// assert_eq!(hotp(b"12345678901234567890", 0, 6), "755224");
/// ```
#[must_use]
pub fn hotp(secret: &[u8], counter: u64, digits: u32) -> String {
    // A key of any length is one that HMAC takes, so this never fails.
    let Ok(mut mac) = Hmac::<Sha1>::new_from_slice(secret) else { return String::new() };
    mac.update(&counter.to_be_bytes());
    let mac = mac.finalize().into_bytes();
    let at = usize::from(mac[mac.len() - 1] & 15);
    let cut = u32::from_be_bytes([mac[at], mac[at + 1], mac[at + 2], mac[at + 3]]) & 0x7fff_ffff;
    format!("{:0width$}", u64::from(cut) % 10_u64.pow(digits), width = digits as usize)
}

/// The step of a moment: how many periods of thirty seconds passed since 1970.
#[must_use]
pub fn step_of(time: i64) -> i64 {
    time.div_euclid(1000 * PERIOD)
}

/// The six digits that an app shows at a moment, given in milliseconds (TOTP, RFC 6238).
#[must_use]
pub fn totp(secret: &[u8], time: i64) -> String {
    totp_of(secret, time, DIGITS)
}

/// The code of a moment with another number of digits, as the vectors of the RFC have.
#[must_use]
pub fn totp_of(secret: &[u8], time: i64, digits: u32) -> String {
    hotp(secret, u64::try_from(step_of(time)).unwrap_or(0), digits)
}

/// The step whose code this is: the current one, or the one before or after it, since the clock
/// of a phone drifts. Nothing when it is the code of none of them. Every candidate is compared,
/// so the time does not tell which one matched.
#[must_use]
pub fn step_of_code(secret: &[u8], code: &str, time: i64) -> Option<i64> {
    let now = step_of(time);
    let mut found = None;
    for step in [now + 1, now, now - 1] {
        let shown = hotp(secret, u64::try_from(step).unwrap_or(0), DIGITS);
        if shown.len() == code.len() && bool::from(shown.as_bytes().ct_eq(code.as_bytes())) {
            found = Some(step);
        }
    }
    found
}

/// A new secret: 160 bits, the length that RFC 4226 recommends.
///
/// # Errors
/// When the machine gives no random bytes.
pub fn new_secret() -> Result<Vec<u8>> {
    let mut secret = vec![0_u8; 20];
    getrandom::fill(&mut secret).map_err(Error::internal)?;
    Ok(secret)
}

/// The address that an app reads from the QR code. It names the wiki and the person, so the app
/// lists the code under both, and says the parameters even though they are the defaults.
#[must_use]
pub fn otpauth(secret: &[u8], account: &str, issuer: &str) -> String {
    // A colon separates the wiki from the person, so neither has one.
    let wiki: String = issuer.chars().filter(|one| !matches!(one, ':' | '[' | ']')).collect();
    let wiki = if wiki.is_empty() { "lonely-wiki".to_owned() } else { wiki };
    let person = account.replace(':', "");
    let values = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("secret", &base32(secret))
        .append_pair("issuer", &wiki)
        .append_pair("algorithm", "SHA1")
        .append_pair("digits", &DIGITS.to_string())
        .append_pair("period", &PERIOD.to_string())
        .finish();
    format!("otpauth://totp/{}:{}?{values}", encode_uri_component(&wiki), encode_uri_component(&person))
}

/// A text as a QR code: its rows from the top, each a text of `1` for a dark module and `0` for
/// a light one, without the quiet zone around it. The screens draw it; nothing leaves the wiki.
///
/// # Errors
/// When the text is longer than a QR code holds.
pub fn qr(text: &str) -> Result<Vec<String>> {
    let code = QrCode::with_error_correction_level(text, EcLevel::M)
        .map_err(|error| Error::internal(format!("The address does not fit in a QR code: {error}")))?;
    let modules: Vec<char> = code.to_colors().into_iter().map(|color| if color == Color::Dark { '1' } else { '0' }).collect();
    Ok(modules.chunks(code.width()).map(|row| row.iter().collect()).collect())
}

/// The letters of a recovery code: Crockford's base32, which has no `i`, `l`, `o` or `u`.
const READABLE: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// Ten codes of 60 bits each, written in three groups: `7k2m-9xw4-c0de`.
///
/// # Errors
/// When the machine gives no random bytes.
pub fn new_recovery_codes() -> Result<Vec<String>> {
    (0..RECOVERY_CODES)
        .map(|_| {
            let mut random = [0_u8; 12];
            getrandom::fill(&mut random).map_err(Error::internal)?;
            // Five bits of each byte: every letter is as likely as another.
            let letters: Vec<char> = random.iter().map(|byte| char::from(READABLE[usize::from(byte & 31)])).collect();
            Ok(letters.chunks(4).map(|group| group.iter().collect::<String>()).collect::<Vec<_>>().join("-"))
        })
        .collect()
}

/// What someone typed where the wiki asks for a code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed {
    /// The six digits of the app.
    App(String),
    /// Anything else, read as a recovery code.
    Recovery(String),
}

/// What someone typed, as the wiki compares it: no spaces and no hyphens, in small letters. In a
/// recovery code the letters that it never has are read as the digits they look like.
///
/// ```
/// use lonely_wiki_server::second_factor::{Typed, typed};
/// assert_eq!(typed(" 123 456 "), Typed::App("123456".to_owned()));
/// assert_eq!(typed("7K2M-9XW4-COIL"), Typed::Recovery("7k2m9xw4c011".to_owned()));
/// ```
#[must_use]
pub fn typed(code: &str) -> Typed {
    let plain = code.chars().filter(|one| !is_space(*one) && *one != '-').collect::<String>().to_lowercase();
    if plain.len() == 6 && plain.bytes().all(|byte| byte.is_ascii_digit()) {
        return Typed::App(plain);
    }
    Typed::Recovery(
        plain
            .chars()
            .map(|one| match one {
                'o' => '0',
                'i' | 'l' => '1',
                other => other,
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // The tests of `base32` and of `the codes` in `apps/server/test/second-factor.test.ts`.

    const VECTORS: [(&str, &str); 7] = [
        ("", ""),
        ("f", "MY======"),
        ("fo", "MZXQ===="),
        ("foo", "MZXW6==="),
        ("foob", "MZXW6YQ="),
        ("fooba", "MZXW6YTB"),
        ("foobar", "MZXW6YTBOI======"),
    ];
    const SECRET: &[u8] = b"12345678901234567890";

    #[test]
    fn base32_writes_the_vectors_of_the_rfc_without_the_padding() {
        for (text, encoded) in VECTORS {
            assert_eq!(base32(text.as_bytes()), encoded.trim_end_matches('='));
        }
    }

    #[test]
    fn base32_reads_them_back_with_or_without_padding_spaces_and_small_letters() {
        for (text, encoded) in VECTORS {
            assert_eq!(from_base32(encoded).unwrap(), text.as_bytes());
            assert_eq!(from_base32(&encoded.trim_end_matches('=').to_lowercase()).unwrap(), text.as_bytes());
        }
        assert_eq!(from_base32("mzxw 6ytb oi").unwrap(), b"foobar");
        let refused = from_base32("MZXW1").unwrap_err();
        assert_eq!((refused.status(), refused.to_string().as_str()), (400, "`1` is not a character of base32."));
    }

    #[test]
    fn the_codes_are_those_of_rfc_4226_appendix_d() {
        let expected = ["755224", "287082", "359152", "969429", "338314", "254676", "287922", "162583", "399871", "520489"];
        for (counter, code) in expected.iter().enumerate() {
            assert_eq!(hotp(SECRET, counter as u64, 6), *code);
        }
    }

    #[test]
    fn the_codes_are_those_of_rfc_6238_appendix_b_for_sha_1() {
        let vectors: [(i64, &str); 6] = [
            (59, "94287082"),
            (1_111_111_109, "07081804"),
            (1_111_111_111, "14050471"),
            (1_234_567_890, "89005924"),
            (2_000_000_000, "69279037"),
            (20_000_000_000, "65353130"),
        ];
        for (seconds, code) in vectors {
            assert_eq!(totp_of(SECRET, seconds * 1000, 8), code);
            // Six digits are the last six of the eight.
            assert_eq!(totp(SECRET, seconds * 1000), &code[2..]);
        }
    }

    #[test]
    fn the_codes_change_every_30_seconds() {
        assert_eq!(totp(SECRET, 0), totp(SECRET, 29_999));
        assert_ne!(totp(SECRET, 30_000), totp(SECRET, 29_999));
        assert_eq!(step_of_code(SECRET, &totp(SECRET, 60_000), 45_000), Some(2));
        assert_eq!(step_of_code(SECRET, &totp(SECRET, 90_000), 45_000), None);
    }

    #[test]
    fn the_codes_go_to_an_app_as_an_address_that_says_the_wiki_the_person_and_the_parameters() {
        // The text is what `otpauth` of the TypeScript answers for the same three values.
        assert_eq!(
            otpauth(SECRET, "bia@x.test", "wiki.example.com"),
            "otpauth://totp/wiki.example.com:bia%40x.test?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=wiki.example.com&algorithm=SHA1&digits=6&period=30"
        );
        assert_eq!(
            otpauth(SECRET, "Ana: Lima & co", "[::1]"),
            "otpauth://totp/1:Ana%20Lima%20%26%20co?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=1&algorithm=SHA1&digits=6&period=30"
        );
        assert_eq!(
            otpauth(SECRET, "x", ":"),
            "otpauth://totp/lonely-wiki:x?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=lonely-wiki&algorithm=SHA1&digits=6&period=30"
        );
        assert_eq!(
            otpauth(SECRET, "x", "wiki of ana"),
            "otpauth://totp/wiki%20of%20ana:x?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=wiki+of+ana&algorithm=SHA1&digits=6&period=30"
        );
    }

    #[test]
    fn the_codes_are_drawn_as_a_square_of_dark_and_light_modules_with_the_three_corners_of_a_qr_code() {
        let rows = qr(&otpauth(SECRET, "bia@x.test", "wiki.example.com")).unwrap();
        assert!(rows.len() >= 21);
        for row in &rows {
            assert!(row.len() == rows.len() && row.bytes().all(|byte| byte == b'0' || byte == b'1'), "{row}");
        }
        let finder = ["1111111", "1000001", "1011101", "1011101", "1011101", "1000001", "1111111"];
        let side = rows.len();
        assert_eq!(rows[..7].iter().map(|row| &row[..7]).collect::<Vec<_>>(), finder);
        assert_eq!(rows[..7].iter().map(|row| &row[side - 7..]).collect::<Vec<_>>(), finder);
        assert_eq!(rows[side - 7..].iter().map(|row| &row[..7]).collect::<Vec<_>>(), finder);
    }

    #[test]
    fn recovery_codes_are_ten_of_three_groups() {
        let codes = new_recovery_codes().unwrap();
        assert_eq!(codes.len(), 10);
        for code in &codes {
            let groups: Vec<&str> = code.split('-').collect();
            assert!(
                groups.len() == 3 && groups.iter().all(|group| group.len() == 4 && group.bytes().all(|byte| READABLE.contains(&byte))),
                "{code}"
            );
        }
    }
}
