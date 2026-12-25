//! A name of the internet with letters outside ASCII, written in ASCII and read back
//! (`xn--mnchen-3ya` for `münchen`). It is `toASCII` and `toUnicode` of the package
//! punycode.js 2.3.1, which markdown-it calls on the host of a link: the address of a link is
//! written for a machine in ASCII, and its words are written for a person in letters.
//!
//! The package does only this: no check of the letters, no lower case, no rule of IDNA. So does
//! this file, since the HTML of a page must be the same bytes.

/// The numbers of RFC 3492, as the package names them.
const BASE: i64 = 36;
const T_MIN: i64 = 1;
const T_MAX: i64 = 26;
const SKEW: i64 = 38;
const DAMP: i64 = 700;
const INITIAL_BIAS: i64 = 72;
const INITIAL_N: i64 = 128;
/// The largest number that the package counts to before it gives up.
const MAX_INT: i64 = 2_147_483_647;

/// A name with every label outside ASCII written as `xn--…`. Nothing where the package throws,
/// which markdown-it takes as "leave the host as it was written".
pub(crate) fn to_ascii(input: &str) -> Option<String> {
    map_domain(input, |label| if label.is_ascii() { Some(label.to_owned()) } else { encode(label).map(|coded| format!("xn--{coded}")) })
}

/// A name with every label `xn--…` read back as letters. Nothing where the package throws.
///
/// A label that decodes to half of a surrogate pair, which JavaScript keeps as half a
/// character, is written with the replacement character: a text of Rust cannot hold the half.
pub(crate) fn to_unicode(input: &str) -> Option<String> {
    // Only a lower case `xn--` marks a coded label, and the rest is lowered before it is read.
    map_domain(input, |label| match label.strip_prefix("xn--") {
        Some(coded) => decode(&coded.to_lowercase()),
        None => Some(label.to_owned()),
    })
}

/// Changes each label of a name. Of an email address only the part after the first `@` is a
/// name, and what follows a second `@` is dropped, as the package does.
fn map_domain(domain: &str, change: impl Fn(&str) -> Option<String>) -> Option<String> {
    let mut parts = domain.split('@');
    let first = parts.next().unwrap_or_default();
    let (mut result, name) = match parts.next() {
        Some(second) => (format!("{first}@"), second),
        None => (String::new(), first),
    };
    // The full stops of other scripts divide a name too (RFC 3490).
    let name = name.replace(['\u{3002}', '\u{ff0e}', '\u{ff61}'], ".");
    let labels: Option<Vec<String>> = name.split('.').map(change).collect();
    result.push_str(&labels?.join("."));
    Some(result)
}

/// How far the next number may reach, after each letter that was placed.
fn adapt(delta: i64, points: i64, first_time: bool) -> i64 {
    let mut delta = if first_time { delta / DAMP } else { delta >> 1 };
    delta += delta / points;
    let mut k = 0;
    while delta > ((BASE - T_MIN) * T_MAX) >> 1 {
        delta /= BASE - T_MIN;
        k += BASE;
    }
    k + (BASE - T_MIN + 1) * delta / (delta + SKEW)
}

/// The threshold of a digit at the place `k`.
fn threshold(k: i64, bias: i64) -> i64 {
    if k <= bias {
        T_MIN
    } else if k >= bias + T_MAX {
        T_MAX
    } else {
        k - bias
    }
}

/// A digit as its letter: `a` to `z` for 0 to 25, `0` to `9` for 26 to 35.
fn digit_to_basic(digit: i64) -> char {
    let code = if digit < 26 { digit + 97 } else { digit + 22 };
    u8::try_from(code).map_or('?', char::from)
}

/// The number of a letter of the code, or `BASE` for what is not one.
fn basic_to_digit(byte: u8) -> i64 {
    match byte {
        b'0'..=b'9' => i64::from(byte - b'0') + 26,
        b'A'..=b'Z' => i64::from(byte - b'A'),
        b'a'..=b'z' => i64::from(byte - b'a'),
        _ => BASE,
    }
}

/// One label as its code, without the `xn--`.
fn encode(label: &str) -> Option<String> {
    let input: Vec<i64> = label.chars().map(|character| i64::from(u32::from(character))).collect();
    let mut output: String = label.chars().filter(char::is_ascii).collect();
    let basic_length = i64::try_from(output.len()).ok()?;
    let mut handled = basic_length;
    if basic_length > 0 {
        output.push('-');
    }
    let (mut n, mut delta, mut bias) = (INITIAL_N, 0_i64, INITIAL_BIAS);
    let length = i64::try_from(input.len()).ok()?;
    while handled < length {
        // The smallest letter that was not written yet.
        let m = input.iter().copied().filter(|&value| value >= n).min().unwrap_or(MAX_INT);
        if m - n > (MAX_INT - delta) / (handled + 1) {
            return None;
        }
        delta += (m - n) * (handled + 1);
        n = m;
        for &value in &input {
            if value < n {
                delta += 1;
                if delta > MAX_INT {
                    return None;
                }
            }
            if value == n {
                let mut q = delta;
                let mut k = BASE;
                loop {
                    let t = threshold(k, bias);
                    if q < t {
                        break;
                    }
                    output.push(digit_to_basic(t + (q - t) % (BASE - t)));
                    q = (q - t) / (BASE - t);
                    k += BASE;
                }
                output.push(digit_to_basic(q));
                bias = adapt(delta, handled + 1, handled == basic_length);
                delta = 0;
                handled += 1;
            }
        }
        delta += 1;
        n += 1;
    }
    Some(output)
}

/// The letters of one code, which comes without its `xn--` and in lower case.
fn decode(input: &str) -> Option<String> {
    // A letter outside ASCII is refused wherever it stands: before the last hyphen it is "not
    // basic", and after it, it is not a digit.
    if !input.is_ascii() {
        return None;
    }
    let bytes = input.as_bytes();
    let basic = input.rfind('-').unwrap_or(0);
    let mut output: Vec<i64> = bytes.iter().take(basic).map(|&byte| i64::from(byte)).collect();
    let (mut i, mut n, mut bias) = (0_i64, INITIAL_N, INITIAL_BIAS);
    let mut index = if basic > 0 { basic + 1 } else { 0 };
    while index < bytes.len() {
        let old = i;
        let (mut w, mut k) = (1_i64, BASE);
        loop {
            let digit = basic_to_digit(*bytes.get(index)?);
            index += 1;
            if digit >= BASE || digit > (MAX_INT - i) / w {
                return None;
            }
            i += digit * w;
            let t = threshold(k, bias);
            if digit < t {
                break;
            }
            if w > MAX_INT / (BASE - t) {
                return None;
            }
            w *= BASE - t;
            k += BASE;
        }
        let out = i64::try_from(output.len()).ok()? + 1;
        bias = adapt(i - old, out, old == 0);
        if i / out > MAX_INT - n {
            return None;
        }
        n += i / out;
        i %= out;
        output.insert(usize::try_from(i).ok()?, n);
        i += 1;
    }
    let mut text = String::with_capacity(output.len());
    for point in output {
        // `String.fromCodePoint` throws for a number past the last character of Unicode.
        let point = u32::try_from(point).ok().filter(|&point| point <= 0x0010_FFFF)?;
        text.push(char::from_u32(point).unwrap_or(char::REPLACEMENT_CHARACTER));
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::{to_ascii, to_unicode};

    #[test]
    fn answers_as_the_package_does() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/markdown/links-punycode.json");
        let fixture: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let cases = fixture["cases"].as_array().unwrap();
        assert!(cases.len() > 1500, "the fixture has its cases");
        let mut wrong = Vec::new();
        for case in cases {
            let input = case["input"].as_str().unwrap();
            let expected = (case["ascii"].as_str().map(str::to_owned), case["unicode"].as_str().map(str::to_owned));
            let answered = (to_ascii(input), to_unicode(input));
            if answered != expected {
                wrong.push(format!("{input:?}: expected {expected:?}, answered {answered:?}"));
            }
        }
        assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
    }

    #[test]
    fn writes_a_name_in_ascii_and_reads_it_back() {
        assert_eq!(to_ascii("münchen.de").as_deref(), Some("xn--mnchen-3ya.de"));
        assert_eq!(to_unicode("xn--mnchen-3ya.de").as_deref(), Some("münchen.de"));
        assert_eq!(to_ascii("user@пример.рф").as_deref(), Some("user@xn--e1afmkfd.xn--p1ai"));
        // The full stop of Japanese divides a name, and comes back as a plain one.
        assert_eq!(to_ascii("ü。de").as_deref(), Some("xn--tda.de"));
    }

    #[test]
    fn gives_nothing_where_the_package_throws() {
        assert_eq!(to_unicode("xn--é"), None);
        assert_eq!(to_unicode("xn--99999999"), None);
        // Only a lower case prefix marks a code.
        assert_eq!(to_unicode("XN--MNCHEN-3YA").as_deref(), Some("XN--MNCHEN-3YA"));
    }

    #[test]
    fn writes_half_a_pair_as_the_replacement_character() {
        // `ib9b` is the code of U+D800, which JavaScript keeps as half a character.
        assert_eq!(to_unicode("a.xn--ib9b.b").as_deref(), Some("a.\u{fffd}.b"));
    }
}
