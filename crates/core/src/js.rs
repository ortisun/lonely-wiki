//! The pieces of JavaScript that a port must answer as the TypeScript does.
//!
//! The TypeScript of `packages/core` is the specification of this crate while both exist, and
//! the server took the place of one written for Node. Three habits of JavaScript show in what
//! they answer:
//!
//! *   **A place in a text is counted in UTF-16 code units.** `"é".length` is 1 and
//!     `"😀".length` is 2, where Rust counts 2 and 4 bytes. A place that goes to the browser,
//!     such as where a highlight starts, is counted as the browser counts ([`Places`],
//!     [`len16`], [`slice16`]).
//! *   **A pattern is a regular expression of JavaScript.** `\s`, `\d`, `\w`, `\b`, `.`, `^`
//!     and `$` do not mean in Rust what they mean there. [`Pattern::new`] takes the pattern as
//!     the TypeScript writes it and translates it.
//! *   **White space is the white space of JavaScript** ([`is_space`], [`trim`]): it has the
//!     byte order mark and has no "next line" character.

use std::borrow::Cow;
use std::fmt::Write as _;

use fancy_regex::{Captures, Regex, RegexBuilder};

/// Whether JavaScript counts a character as white space: what `\s` matches and `trim` removes.
///
/// ```
/// use lonely_wiki_core::js::is_space;
/// assert!(is_space('\u{feff}'));
/// assert!(!is_space('\u{85}'));
/// ```
#[must_use]
pub fn is_space(character: char) -> bool {
    matches!(
        character,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// A text without the white space at its ends, as `String.prototype.trim` gives it.
///
/// ```
/// use lonely_wiki_core::js::trim;
/// assert_eq!(trim("\u{feff} a b \n"), "a b");
/// ```
#[must_use]
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// A text without the white space at its start, as `trimStart` gives it.
#[must_use]
pub fn trim_start(text: &str) -> &str {
    text.trim_start_matches(is_space)
}

/// How long a text is for JavaScript: its UTF-16 code units.
///
/// ```
/// use lonely_wiki_core::js::len16;
/// assert_eq!(len16("é😀"), 3);
/// ```
#[must_use]
pub fn len16(text: &str) -> usize {
    if text.is_ascii() { text.len() } else { text.chars().map(char::len_utf16).sum() }
}

/// The part of a text between two places counted in UTF-16 code units, as `slice` gives it.
/// A place past the end is the end. A place in the middle of a character of two units gives
/// the replacement character for the half, which is also what PostgreSQL would keep of it.
///
/// ```
/// use lonely_wiki_core::js::slice16;
/// assert_eq!(slice16("aé😀b", 1, 4), "é😀");
/// assert_eq!(slice16("abc", 2, 99), "c");
/// ```
#[must_use]
pub fn slice16(text: &str, start: usize, end: usize) -> String {
    if text.is_ascii() {
        let end = end.min(text.len());
        return text.get(start.min(end)..end).unwrap_or_default().to_owned();
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let end = end.min(units.len());
    String::from_utf16_lossy(&units[start.min(end)..end])
}

/// The first `most` UTF-16 code units of a text, as `slice(0, most)` gives them.
#[must_use]
pub fn start16(text: &str, most: usize) -> String {
    slice16(text, 0, most)
}

/// Where each byte of a text is for JavaScript: the place, in UTF-16 code units, of a place
/// in bytes.
///
/// ```
/// use lonely_wiki_core::js::Places;
/// let places = Places::of("é😀b");
/// assert_eq!(places.at("é😀b".find('b').unwrap()), 3);
/// ```
#[derive(Debug)]
pub struct Places {
    /// The place in UTF-16 units of each character boundary, for a text that is not ASCII.
    units: Option<Vec<u32>>,
}

impl Places {
    /// Reads a text once. A text of ASCII alone needs no table.
    #[must_use]
    pub fn of(text: &str) -> Self {
        if text.is_ascii() {
            return Self { units: None };
        }
        let mut units = vec![0_u32; text.len() + 1];
        let mut at = 0_u32;
        for (byte, character) in text.char_indices() {
            for inside in 0..character.len_utf8() {
                units[byte + inside] = at;
            }
            at += u32::try_from(character.len_utf16()).unwrap_or(2);
        }
        units[text.len()] = at;
        Self { units: Some(units) }
    }

    /// The place in UTF-16 code units of a place in bytes.
    #[must_use]
    pub fn at(&self, byte: usize) -> usize {
        match &self.units {
            None => byte,
            Some(units) => units.get(byte).or(units.last()).map_or(byte, |unit| *unit as usize),
        }
    }
}

/// The place in bytes of a place counted in UTF-16 code units. A place past the end is the
/// end, and a place inside a character of two units is the start of that character.
///
/// ```
/// use lonely_wiki_core::js::byte_at;
/// assert_eq!(byte_at("é😀b", 3), 6);
/// ```
#[must_use]
pub fn byte_at(text: &str, unit: usize) -> usize {
    if text.is_ascii() {
        return unit.min(text.len());
    }
    let mut seen = 0;
    for (byte, character) in text.char_indices() {
        if seen + character.len_utf16() > unit {
            return byte;
        }
        seen += character.len_utf16();
    }
    text.len()
}

/// A number as JavaScript writes it with `String(number)`.
///
/// ```
/// use lonely_wiki_core::js::number;
/// assert_eq!(number(1.50), "1.5");
/// assert_eq!(number(1e21), "1e+21");
/// assert_eq!(number(-0.0), "0");
/// ```
#[must_use]
pub fn number(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    // The shortest digits that read back as the same number, and where the point is.
    let written = format!("{:e}", value.abs());
    let (mantissa, exponent) = written.split_once('e').unwrap_or((&written, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let point: i32 = exponent.parse::<i32>().unwrap_or(0) + 1;
    let count = i32::try_from(digits.len()).unwrap_or(i32::MAX);
    let mut out = String::new();
    if value < 0.0 {
        out.push('-');
    }
    if count <= point && point <= 21 {
        out.push_str(&digits);
        out.extend(std::iter::repeat_n('0', usize::try_from(point - count).unwrap_or(0)));
    } else if 0 < point && point <= 21 {
        let (whole, part) = digits.split_at(usize::try_from(point).unwrap_or(0));
        let _ = write!(out, "{whole}.{part}");
    } else if -6 < point && point <= 0 {
        out.push_str("0.");
        out.extend(std::iter::repeat_n('0', usize::try_from(-point).unwrap_or(0)));
        out.push_str(&digits);
    } else {
        let (first, rest) = digits.split_at(1);
        out.push_str(first);
        if !rest.is_empty() {
            let _ = write!(out, ".{rest}");
        }
        let _ = write!(out, "e{}{}", if point > 0 { '+' } else { '-' }, (point - 1).abs());
    }
    out
}

/// `JSON.stringify` of JavaScript for a value of JSON: no spaces, the keys in their order, and
/// each number as JavaScript writes it, so `1.0` is `1` and a very large one is `1e+21`.
///
/// ```
/// use lonely_wiki_core::js::stringify;
/// let value = serde_json::json!({ "a": 1.0, "b": [null, 1e21, 0.5], "c": "q\"\n" });
/// assert_eq!(stringify(&value), r#"{"a":1,"b":[null,1e+21,0.5],"c":"q\"\n"}"#);
/// ```
#[must_use]
pub fn stringify(value: &serde_json::Value) -> String {
    let mut out = String::new();
    write_json(value, &mut out);
    out
}

fn write_json(value: &serde_json::Value, out: &mut String) {
    use serde_json::Value;
    match value {
        Value::Number(one) => match (one.as_i64(), one.as_u64(), one.as_f64()) {
            (Some(whole), _, _) => {
                let _ = write!(out, "{whole}");
            }
            (None, Some(whole), _) => {
                let _ = write!(out, "{whole}");
            }
            // What JSON cannot write is null, as in JavaScript.
            (None, None, Some(float)) if float.is_finite() => out.push_str(&number(float)),
            _ => out.push_str("null"),
        },
        Value::Array(items) => {
            out.push('[');
            for (place, item) in items.iter().enumerate() {
                if place > 0 {
                    out.push(',');
                }
                write_json(item, out);
            }
            out.push(']');
        }
        Value::Object(fields) => {
            out.push('{');
            for (place, (key, item)) in fields.iter().enumerate() {
                if place > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                write_json(item, out);
            }
            out.push('}');
        }
        // A text, a truth value and null are written by `serde_json` as JavaScript writes them.
        other => out.push_str(&other.to_string()),
    }
}

/// `decodeURIComponent` of JavaScript: the text with each `%XX` read as a byte of UTF-8, or
/// nothing when an escape is not one or the bytes are not UTF-8, where JavaScript throws.
///
/// ```
/// use lonely_wiki_core::js::decode_uri_component;
/// assert_eq!(decode_uri_component("a%20b%C3%A7"), Some("a bç".to_owned()));
/// assert_eq!(decode_uri_component("100%"), None);
/// assert_eq!(decode_uri_component("%C3"), None);
/// ```
#[must_use]
pub fn decode_uri_component(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut escaped: Vec<u8> = Vec::new();
    let mut place = 0;
    let digit = |byte: Option<&u8>| byte.and_then(|byte| char::from(*byte).to_digit(16)).and_then(|digit| u8::try_from(digit).ok());
    while place < bytes.len() {
        if bytes[place] == b'%' {
            let byte = digit(bytes.get(place + 1))? * 16 + digit(bytes.get(place + 2))?;
            escaped.push(byte);
            place += 3;
            continue;
        }
        if !escaped.is_empty() {
            out.extend(std::str::from_utf8(&escaped).ok()?.as_bytes());
            escaped.clear();
        }
        out.push(bytes[place]);
        place += 1;
    }
    out.extend(std::str::from_utf8(&escaped).ok()?.as_bytes());
    String::from_utf8(out).ok()
}

/// `encodeURIComponent` of JavaScript: every byte of UTF-8 as `%XX`, but letters, digits and
/// `-_.!~*'()`.
///
/// ```
/// use lonely_wiki_core::js::encode_uri_component;
/// assert_eq!(encode_uri_component("Fees 2026.pdf"), "Fees%202026.pdf");
/// assert_eq!(encode_uri_component("ç&a"), "%C3%A7%26a");
/// ```
#[must_use]
pub fn encode_uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// What `\s` matches, written inside a character class.
const SPACE: &str = r"\t\n\x0B\x0C\r \u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";
/// What ends a line for `.`, `^` and `$`, written inside a character class.
const LINE_END: &str = r"\n\r\u{2028}\u{2029}";
/// What `\w` matches, written inside a character class.
const WORD: &str = "A-Za-z0-9_";

/// A regular expression of JavaScript, written as the TypeScript writes it.
///
/// `flags` are those of the TypeScript: `i` ignores case, `m` makes `^` and `$` match at each
/// line, and `g`, `u` and `s` change nothing here, since the caller chooses between the first
/// match and all of them. The translation covers what the wiki writes: `\s`, `\S`, `\d`, `\w`,
/// `\b`, `.`, `^`, `$`, `\uXXXX`, `\/`, classes, groups, lookarounds and back references.
///
/// ```
/// use lonely_wiki_core::js::Pattern;
/// let heading = Pattern::new(r"^#[ \t]+(.+?)[ \t]*#*$", "m");
/// let found = heading.first("text\r\n# Fees ##\r\n").unwrap();
/// assert_eq!(found.group(1), "Fees");
/// ```
#[derive(Debug)]
pub struct Pattern(Regex);

impl Pattern {
    /// Translates a pattern of JavaScript.
    ///
    /// # Panics
    ///
    /// When the pattern does not compile. Every pattern of the wiki is written in its code, so
    /// a wrong one fails the first test that reaches it.
    #[must_use]
    pub fn new(source: &str, flags: &str) -> Self {
        let translated = translate(source, flags);
        let built = RegexBuilder::new(&translated).backtrack_limit(usize::MAX).build();
        match built {
            Ok(regex) => Self(regex),
            Err(error) => panic!("the pattern /{source}/{flags} does not compile as `{translated}`: {error}"),
        }
    }

    /// Whether the pattern is found in a text, as `test` answers.
    #[must_use]
    pub fn test(&self, text: &str) -> bool {
        self.0.is_match(text).unwrap_or(false)
    }

    /// The first match with its groups, as `exec` answers for a pattern without `g`.
    #[must_use]
    pub fn first<'t>(&self, text: &'t str) -> Option<Found<'t>> {
        self.0.captures(text).ok().flatten().map(|found| Found::of(text, &found))
    }

    /// Every match with its groups, in order, as `matchAll` answers.
    #[must_use]
    pub fn all<'t>(&self, text: &'t str) -> Vec<Found<'t>> {
        self.0.captures_iter(text).map_while(Result::ok).map(|found| Found::of(text, &found)).collect()
    }

    /// The text with every match replaced by what `with` answers for it, as `replace` does for
    /// a pattern with `g`.
    #[must_use]
    pub fn replace_all<'t>(&self, text: &'t str, mut with: impl FnMut(&Found<'t>) -> String) -> Cow<'t, str> {
        self.replace(text, usize::MAX, &mut with)
    }

    /// The text with the first match replaced, as `replace` does for a pattern without `g`.
    #[must_use]
    pub fn replace_first<'t>(&self, text: &'t str, mut with: impl FnMut(&Found<'t>) -> String) -> Cow<'t, str> {
        self.replace(text, 1, &mut with)
    }

    fn replace<'t>(&self, text: &'t str, most: usize, with: &mut dyn FnMut(&Found<'t>) -> String) -> Cow<'t, str> {
        let mut out = String::new();
        let mut last = 0;
        let mut any = false;
        for found in self.0.captures_iter(text).map_while(Result::ok).take(most) {
            let found = Found::of(text, &found);
            out.push_str(&text[last..found.start()]);
            out.push_str(&with(&found));
            last = found.end();
            any = true;
        }
        if !any {
            return Cow::Borrowed(text);
        }
        out.push_str(&text[last..]);
        Cow::Owned(out)
    }
}

/// One match of a [`Pattern`] in a text: where it is, in bytes, and what each group took.
#[derive(Debug, Clone)]
pub struct Found<'t> {
    text: &'t str,
    /// The whole match first, then each group, absent when it took no part.
    spans: Vec<Option<(usize, usize)>>,
}

impl<'t> Found<'t> {
    fn of(text: &'t str, found: &Captures<'t, str>) -> Self {
        Self { text, spans: (0..found.len()).map(|index| found.get(index).map(|one| (one.start(), one.end()))).collect() }
    }

    /// Where the match starts, in bytes: `match.index`, before it is counted in UTF-16 units.
    #[must_use]
    pub fn start(&self) -> usize {
        self.spans.first().copied().flatten().map_or(0, |(start, _)| start)
    }

    /// Where the match ends, in bytes.
    #[must_use]
    pub fn end(&self) -> usize {
        self.spans.first().copied().flatten().map_or(0, |(_, end)| end)
    }

    /// The whole match: `match[0]`.
    #[must_use]
    pub fn whole(&self) -> &'t str {
        &self.text[self.start()..self.end()]
    }

    /// What a group took, or nothing when it took no part: `match[n]`.
    #[must_use]
    pub fn get(&self, group: usize) -> Option<&'t str> {
        self.spans.get(group).copied().flatten().map(|(start, end)| &self.text[start..end])
    }

    /// What a group took, or the empty text when it took no part: `match[n] ?? ""`.
    #[must_use]
    pub fn group(&self, group: usize) -> &'t str {
        self.get(group).unwrap_or_default()
    }
}

/// A pattern of JavaScript in the syntax of the `fancy-regex` crate.
fn translate(source: &str, flags: &str) -> String {
    let lines = flags.contains('m');
    let mut out = String::with_capacity(source.len() + 16);
    if flags.contains('i') {
        out.push_str("(?i)");
    }
    let mut characters = source.chars().peekable();
    let mut in_class = false;
    // Whether the next character is the first of a class, where `^` negates it.
    let mut class_start = false;
    while let Some(character) = characters.next() {
        let first = std::mem::take(&mut class_start);
        match character {
            '\\' => {
                let Some(escaped) = characters.next() else { break };
                match escaped {
                    's' if in_class => out.push_str(SPACE),
                    's' => {
                        let _ = write!(out, "[{SPACE}]");
                    }
                    // `[\s\S]` is any character at all.
                    'S' if in_class => out.push_str(r"\x{0}-\x{10FFFF}"),
                    'S' => {
                        let _ = write!(out, "[^{SPACE}]");
                    }
                    'd' if in_class => out.push_str("0-9"),
                    'd' => out.push_str("[0-9]"),
                    'w' if in_class => out.push_str(WORD),
                    'w' => {
                        let _ = write!(out, "[{WORD}]");
                    }
                    'b' if !in_class => {
                        let _ = write!(out, "(?:(?<=[{WORD}])(?![{WORD}])|(?<![{WORD}])(?=[{WORD}]))");
                    }
                    'u' => {
                        let code: String = characters.by_ref().take(4).collect();
                        let _ = write!(out, r"\u{{{code}}}");
                    }
                    '/' => out.push('/'),
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                }
            }
            '[' if in_class => out.push_str(r"\["),
            '[' => {
                in_class = true;
                class_start = true;
                out.push('[');
            }
            ']' if in_class => {
                in_class = false;
                out.push(']');
            }
            '^' if in_class && first => out.push('^'),
            // Two of these in a row are an operation between sets for the Rust syntax.
            '&' | '~' if in_class => {
                out.push('\\');
                out.push(character);
            }
            '.' if !in_class => {
                let _ = write!(out, "[^{LINE_END}]");
            }
            '^' if !in_class && lines => {
                let _ = write!(out, "(?:^|(?<=[{LINE_END}]))");
            }
            '$' if !in_class && lines => {
                let _ = write!(out, r"(?=[{LINE_END}]|\z)");
            }
            '$' if !in_class => out.push_str(r"\z"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_json_as_javascript_does() {
        // The expected text is what `JSON.stringify` of Node 26 writes for the same value.
        let value = serde_json::json!({
            "a": 1.0, "b": 1e21, "c": 1.5e-7, "d": -0.0, "e": "q\"\\\n\u{1}\u{7f}\u{2028}é😀",
            "f": [null, true, 123_456_789_012_345_680_000.0, 0.1, 1e300, -5], "g": {}
        });
        let expected = "{\"a\":1,\"b\":1e+21,\"c\":1.5e-7,\"d\":0,\"e\":\"q\\\"\\\\\\n\\u0001\u{7f}\u{2028}é😀\",\"f\":[null,true,123456789012345680000,0.1,1e+300,-5],\"g\":{}}";
        assert_eq!(stringify(&value), expected);
    }

    #[test]
    fn writes_numbers_as_javascript_does() {
        let cases: [(f64, &str); 14] = [
            (0.0, "0"),
            (1.0, "1"),
            (-1.5, "-1.5"),
            (1000.0, "1000"),
            (0.5, "0.5"),
            (31.0, "31"),
            (12_345_678_901_234_567_890.0, "12345678901234567000"),
            (1e21, "1e+21"),
            (1.5e22, "1.5e+22"),
            (0.000_001, "0.000001"),
            (1e-7, "1e-7"),
            (1.25e-9, "1.25e-9"),
            (123_456.789, "123456.789"),
            (1e20, "100000000000000000000"),
        ];
        for (value, written) in cases {
            assert_eq!(number(value), written);
        }
        assert_eq!(number(f64::NAN), "NaN");
        assert_eq!(number(f64::NEG_INFINITY), "-Infinity");
    }

    #[test]
    fn counts_places_as_javascript_does() {
        let text = "aé😀b";
        let places = Places::of(text);
        assert_eq!([places.at(0), places.at(1), places.at(3), places.at(7), places.at(8)], [0, 1, 2, 4, 5]);
        assert_eq!(
            [byte_at(text, 0), byte_at(text, 1), byte_at(text, 2), byte_at(text, 3), byte_at(text, 4), byte_at(text, 9)],
            [0, 1, 3, 3, 7, 8]
        );
        assert_eq!(slice16(text, 2, 3), "\u{fffd}");
        assert_eq!(start16(text, 2), "aé");
    }

    #[test]
    fn matches_what_a_pattern_of_javascript_matches() {
        // A line ends at `\r` and at U+2028 for `.` and `$`, and `\s` has the byte order mark.
        assert_eq!(Pattern::new(r"^(.*)$", "m").first("a\u{2028}b").unwrap().group(1), "a");
        assert!(Pattern::new(r"^\s+$", "").test("\u{feff}\u{a0} \t"));
        assert!(!Pattern::new(r"^\s$", "").test("\u{85}"));
        // `$` without `m` is the end of the text only, and `\d` and `\w` are ASCII.
        assert!(!Pattern::new(r"a$", "").test("a\n"));
        assert!(!Pattern::new(r"^\d$", "").test("٣"));
        assert!(!Pattern::new(r"^\w$", "").test("é"));
        assert!(Pattern::new(r"\bTODO\b", "").test("a TODO."));
        assert!(!Pattern::new(r"\bTODO\b", "").test("aTODO"));
        // A class with a bracket in it, a back reference, and a look behind.
        assert_eq!(Pattern::new(r"\[\[([^[\]\n]+)\]\]", "g").all("[[a]] [[b|c]]").len(), 2);
        assert!(Pattern::new(r"(?<![\p{L}\p{N}])(\p{L}{2,})[ \t]+\1(?![\p{L}\p{N}])", "giu").test("Não não"));
        assert_eq!(Pattern::new(r"[\s\S]*?b", "").first("a\n\u{1F600}b").unwrap().whole(), "a\n\u{1F600}b");
        assert_eq!(Pattern::new(r"[\u0000-\u001f\\:*?<>|[\]#^]", "").all("a\u{1}b:c^").len(), 3);
        assert_eq!(Pattern::new(r"a", "").replace_first("aa", |_| "b".to_owned()), "ba");
        assert_eq!(Pattern::new(r"x", "g").replace_all("aa", |_| "b".to_owned()), "aa");
    }
}
