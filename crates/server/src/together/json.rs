//! JSON as JavaScript reads and writes it, for the state of a cursor. `y-protocols` keeps what
//! `JSON.parse` made of the text that a browser sent, and sends the others what
//! `JSON.stringify` makes of that. So the others do not get the text as it came: the spaces
//! are gone, a key that came twice comes once, a number is written as JavaScript writes it,
//! and a number too large for a double is `null`. `serde_json` reads fewer texts than
//! `JSON.parse` does (it refuses `1e999` and half a pair written as `\ud83d`), so the reader is
//! written here, and it keeps a text in the units of JavaScript.

use std::fmt::Write as _;

use lonely_wiki_core::js::number;

use super::wire::Broken;

/// How deep a state may be nested. `JSON.parse` of Node reads any depth and its
/// `JSON.stringify` fails some thousands of levels down. A cursor is four levels deep.
pub const DEEPEST: usize = 128;

/// A value of JSON as JavaScript holds it after `JSON.parse`.
#[derive(Debug, Clone, PartialEq)]
pub enum Js {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A double.
    Number(f64),
    /// A text, in UTF-16 units: half a pair may stand alone.
    Text(Vec<u16>),
    /// A list.
    List(Vec<Js>),
    /// An object, its keys in the order in which JavaScript lists them.
    Object(Vec<(Vec<u16>, Js)>),
}

impl Js {
    /// Whether JavaScript takes the value for false: `states.get(client) || null` of
    /// `y-protocols` sends such a state as `null`.
    #[must_use]
    pub fn falsy(&self) -> bool {
        match self {
            Self::Null | Self::Bool(false) => true,
            Self::Number(one) => *one == 0.0 || one.is_nan(),
            Self::Text(units) => units.is_empty(),
            _ => false,
        }
    }

    /// The value of a key of an object: `value.key` of JavaScript, for a key that no object
    /// has by itself. Nothing for a value that is not an object, which is `undefined` there.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Self> {
        let Self::Object(entries) = self else { return None };
        entries.iter().find(|(name, _)| name.iter().copied().eq(key.encode_utf16())).map(|(_, value)| value)
    }
}

/// `JSON.parse(text)`.
///
/// # Errors
/// When the text is not JSON, and when it is nested deeper than [`DEEPEST`].
pub fn parse(text: &str) -> Result<Js, Broken> {
    let mut reader = Parser { bytes: text.as_bytes(), text, at: 0 };
    reader.blank();
    let value = reader.value(0)?;
    reader.blank();
    if reader.at == reader.bytes.len() { Ok(value) } else { Err(NOT_JSON) }
}

const NOT_JSON: Broken = Broken("The state of a cursor is not JSON");

struct Parser<'a> {
    bytes: &'a [u8],
    text: &'a str,
    at: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    /// The four characters that JSON takes between its marks.
    fn blank(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn word(&mut self, word: &str, value: Js) -> Result<Js, Broken> {
        if self.bytes[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(value)
        } else {
            Err(NOT_JSON)
        }
    }

    fn value(&mut self, depth: usize) -> Result<Js, Broken> {
        match self.peek().ok_or(NOT_JSON)? {
            b'n' => self.word("null", Js::Null),
            b't' => self.word("true", Js::Bool(true)),
            b'f' => self.word("false", Js::Bool(false)),
            b'"' => Ok(Js::Text(self.string()?)),
            b'[' => self.list(depth + 1),
            b'{' => self.object(depth + 1),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(NOT_JSON),
        }
    }

    fn number(&mut self) -> Result<Js, Broken> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        let digits = |parser: &mut Self| {
            let from = parser.at;
            while matches!(parser.peek(), Some(b'0'..=b'9')) {
                parser.at += 1;
            }
            parser.at - from
        };
        // A whole part is `0` or starts with another digit.
        if self.peek() == Some(b'0') {
            self.at += 1;
        } else if digits(self) == 0 {
            return Err(NOT_JSON);
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            if digits(self) == 0 {
                return Err(NOT_JSON);
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if digits(self) == 0 {
                return Err(NOT_JSON);
            }
        }
        // The closest double, and `Infinity` past the largest, as JavaScript reads it.
        self.text[start..self.at].parse::<f64>().map(Js::Number).map_err(|_| NOT_JSON)
    }

    fn string(&mut self) -> Result<Vec<u16>, Broken> {
        self.at += 1;
        let mut units = Vec::new();
        loop {
            let start = self.at;
            while self.peek().is_some_and(|byte| byte != b'"' && byte != b'\\' && byte >= 0x20) {
                self.at += 1;
            }
            units.extend(self.text[start..self.at].encode_utf16());
            match self.peek().ok_or(NOT_JSON)? {
                b'"' => {
                    self.at += 1;
                    return Ok(units);
                }
                b'\\' => {
                    self.at += 1;
                    let escape = self.peek().ok_or(NOT_JSON)?;
                    self.at += 1;
                    units.push(match escape {
                        b'"' => 0x22,
                        b'\\' => 0x5c,
                        b'/' => 0x2f,
                        b'b' => 0x08,
                        b'f' => 0x0c,
                        b'n' => 0x0a,
                        b'r' => 0x0d,
                        b't' => 0x09,
                        b'u' => {
                            let hex =
                                self.bytes.get(self.at..self.at + 4).filter(|hex| hex.iter().all(u8::is_ascii_hexdigit)).ok_or(NOT_JSON)?;
                            self.at += 4;
                            hex.iter().fold(0_u16, |unit, digit| {
                                unit * 16 + u16::from(char::from(*digit).to_digit(16).unwrap_or(0).to_le_bytes()[0])
                            })
                        }
                        _ => return Err(NOT_JSON),
                    });
                }
                // A character under U+0020 is not written as it is inside a text.
                _ => return Err(NOT_JSON),
            }
        }
    }

    fn list(&mut self, depth: usize) -> Result<Js, Broken> {
        if depth > DEEPEST {
            return Err(Broken("The state of a cursor is nested too deep"));
        }
        self.at += 1;
        let mut values = Vec::new();
        self.blank();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Js::List(values));
        }
        loop {
            self.blank();
            values.push(self.value(depth)?);
            self.blank();
            match self.peek().ok_or(NOT_JSON)? {
                b',' => self.at += 1,
                b']' => {
                    self.at += 1;
                    return Ok(Js::List(values));
                }
                _ => return Err(NOT_JSON),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Js, Broken> {
        if depth > DEEPEST {
            return Err(Broken("The state of a cursor is nested too deep"));
        }
        self.at += 1;
        let mut entries: Vec<(Vec<u16>, Js)> = Vec::new();
        self.blank();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Js::Object(entries));
        }
        loop {
            self.blank();
            if self.peek() != Some(b'"') {
                return Err(NOT_JSON);
            }
            let key = self.string()?;
            self.blank();
            if self.peek() != Some(b':') {
                return Err(NOT_JSON);
            }
            self.at += 1;
            self.blank();
            let value = self.value(depth)?;
            // A key that comes twice keeps its first place and its last value.
            match entries.iter_mut().find(|(name, _)| *name == key) {
                Some(entry) => entry.1 = value,
                None => entries.push((key, value)),
            }
            self.blank();
            match self.peek().ok_or(NOT_JSON)? {
                b',' => self.at += 1,
                b'}' => {
                    self.at += 1;
                    break;
                }
                _ => return Err(NOT_JSON),
            }
        }
        // JavaScript lists the keys that are whole numbers first, the smallest first, and then
        // the others in the order in which they came.
        if entries.iter().any(|(key, _)| index(key).is_some()) {
            let (mut numbered, named): (Vec<_>, Vec<_>) = entries.into_iter().partition(|(key, _)| index(key).is_some());
            numbered.sort_by_key(|(key, _)| index(key));
            numbered.extend(named);
            entries = numbered;
        }
        Ok(Js::Object(entries))
    }
}

/// The number that a key is, when JavaScript takes it for the index of a list: a whole number
/// from 0 to 2^32 - 2, written without a zero in front.
fn index(key: &[u16]) -> Option<u32> {
    if key.is_empty() || key.len() > 10 || (key.len() > 1 && key[0] == 0x30) {
        return None;
    }
    let mut number = 0_u64;
    for unit in key {
        if !(0x30..=0x39).contains(unit) {
            return None;
        }
        number = number * 10 + u64::from(unit - 0x30);
    }
    u32::try_from(number).ok().filter(|number| *number < u32::MAX)
}

/// `JSON.stringify(value)`.
#[must_use]
pub fn stringify(value: &Js) -> String {
    let mut out = String::new();
    write(value, &mut out);
    out
}

fn write(value: &Js, out: &mut String) {
    match value {
        Js::Null => out.push_str("null"),
        Js::Bool(one) => out.push_str(if *one { "true" } else { "false" }),
        // What is not a number of JSON, such as `Infinity`, is written as `null`.
        Js::Number(one) => out.push_str(&if one.is_finite() { number(*one) } else { "null".to_owned() }),
        Js::Text(units) => quote(units, out),
        Js::List(values) => {
            out.push('[');
            for (place, one) in values.iter().enumerate() {
                if place > 0 {
                    out.push(',');
                }
                write(one, out);
            }
            out.push(']');
        }
        Js::Object(entries) => {
            out.push('{');
            for (place, (key, one)) in entries.iter().enumerate() {
                if place > 0 {
                    out.push(',');
                }
                quote(key, out);
                out.push(':');
                write(one, out);
            }
            out.push('}');
        }
    }
}

/// A text between quotes, as `JSON.stringify` writes it: half a pair that stands alone is
/// written as an escape, so the text is always one that every reader takes.
fn quote(units: &[u16], out: &mut String) {
    out.push('"');
    for unit in char::decode_utf16(units.iter().copied()) {
        match unit {
            Ok('"') => out.push_str("\\\""),
            Ok('\\') => out.push_str("\\\\"),
            Ok('\u{8}') => out.push_str("\\b"),
            Ok('\u{c}') => out.push_str("\\f"),
            Ok('\n') => out.push_str("\\n"),
            Ok('\r') => out.push_str("\\r"),
            Ok('\t') => out.push_str("\\t"),
            Ok(control) if u32::from(control) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(control));
            }
            Ok(other) => out.push(other),
            Err(half) => {
                let _ = write!(out, "\\u{:04x}", half.unpaired_surrogate());
            }
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `JSON.stringify(JSON.parse(text))`, or nothing when `JSON.parse` throws.
    fn again(text: &str) -> Option<String> {
        parse(text).ok().map(|value| stringify(&value))
    }

    #[test]
    fn writes_again_what_javascript_writes_again() {
        // Each pair is a text and `JSON.stringify(JSON.parse(text))` of Node 26.
        for (text, written) in [
            (r#"{ "user" : { "name" : "Eva" }, "s" : "\u00e9\/" }"#, r#"{"user":{"name":"Eva"},"s":"é/"}"#),
            (r#"{"user":{"name":"Eva"},"n":1e999}"#, r#"{"user":{"name":"Eva"},"n":null}"#),
            (r#"{"user":{"name":"Eva"},"s":"\ud83d"}"#, r#"{"user":{"name":"Eva"},"s":"\ud83d"}"#),
            (r#"{"s":"\ud83d\ude00 \uDE00"}"#, r#"{"s":"😀 \ude00"}"#),
            (r#"{"user":{"name":"Eva"},"user":{"name":"Ana"}}"#, r#"{"user":{"name":"Ana"}}"#),
            (r#"{"b":1,"a":2,"b":3}"#, r#"{"b":3,"a":2}"#),
            (
                r#"{"b":1,"10":2,"2":3,"01":4,"4294967295":5,"4294967294":6,"-1":7}"#,
                r#"{"2":3,"10":2,"4294967294":6,"b":1,"01":4,"4294967295":5,"-1":7}"#,
            ),
            (
                "[1.0, -0, 1e21, 1E-7, 0.000001, 12345678901234567890, 5e-324, -1e-999]",
                "[1,0,1e+21,1e-7,0.000001,12345678901234567000,5e-324,0]",
            ),
            ("\t[ true , false,null ]\r\n", "[true,false,null]"),
            (r#""a\"\\\b\f\n\r\t\u0001\u001f\u007f\u2028""#, "\"a\\\"\\\\\\b\\f\\n\\r\\t\\u0001\\u001f\u{7f}\u{2028}\""),
            ("0", "0"),
            ("\"\"", "\"\""),
            ("{}", "{}"),
            (r#"{"__proto__":{"user":1}}"#, r#"{"__proto__":{"user":1}}"#),
        ] {
            assert_eq!(again(text).as_deref(), Some(written), "{text}");
        }
    }

    #[test]
    fn refuses_what_json_parse_refuses() {
        for text in [
            "",
            " ",
            "{not json",
            "{'a':1}",
            "[1,]",
            "{\"a\":1,}",
            "01",
            "1.",
            ".5",
            "+1",
            "1e",
            "- 1",
            "NaN",
            "Infinity",
            "undefined",
            "nul",
            "\"a",
            "\"\\x41\"",
            "\"\\u12\"",
            "\"a\nb\"",
            "\"\u{1}\"",
            "[1] 2",
            "{\"a\" 1}",
            "{a:1}",
            "\u{feff}{}",
            "\u{a0}1",
            "[",
            "{",
            "tru",
            "\"\\ud83d",
            "1 //x",
        ] {
            assert_eq!(again(text), None, "{text:?}");
        }
    }

    #[test]
    fn reads_no_deeper_than_its_limit() {
        let nested = |depth: usize| format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        assert!(parse(&nested(DEEPEST)).is_ok());
        assert_eq!(parse(&nested(DEEPEST + 1)), Err(Broken("The state of a cursor is nested too deep")));
        assert!(parse(&"{\"a\":".repeat(100_000)).is_err());
    }

    #[test]
    fn knows_what_javascript_takes_for_false_and_what_a_key_holds() {
        for text in ["null", "false", "0", "-0", "0.0", "1e-999", "\"\""] {
            assert!(parse(text).is_ok_and(|value| value.falsy()), "{text}");
        }
        for text in ["true", "1", "\"0\"", "[]", "{}", "\" \""] {
            assert!(parse(text).is_ok_and(|value| !value.falsy()), "{text}");
        }
        let state = parse(r#"{"user":{"name":"Eva"},"cursor":null}"#).unwrap_or(Js::Null);
        assert_eq!(state.get("user").and_then(|user| user.get("name")), Some(&Js::Text("Eva".encode_utf16().collect())));
        assert_eq!(state.get("cursor"), Some(&Js::Null));
        assert_eq!(state.get("name"), None);
        assert_eq!(Js::List(vec![]).get("user"), None);
        assert_eq!(Js::Text(vec![0x61]).get("user"), None);
    }
}
