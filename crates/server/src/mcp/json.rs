//! JSON as JavaScript reads and writes it, where `serde_json` does something else and a client
//! of the protocol could tell.
//!
//! `JSON.parse` reads a number too large for a float as `Infinity`, and zod then says so in
//! its words. It keeps the keys of an object that are whole numbers first, in their order,
//! which is the order of what zod says of a record. `serde_json` refuses the first and keeps
//! the keys as they were written, so the body of a request is read here.
//!
//! Two things are not as in JavaScript, and `docs/server-in-rust.md` lists them. Half of a
//! character outside the basic plane, written as an escape, is U+FFFD here: no text of Rust
//! holds a half. A value nested more than [`DEEPEST`] deep is refused, as everywhere else in
//! this server, so that no body makes the program run out of stack.

use std::collections::HashMap;
use std::fmt::Write as _;

use lonely_wiki_core::js::stringify;
use serde_json::Value;

/// How deep a value may be nested: the limit of `serde_json`, which reads every other body of
/// this server.
const DEEPEST: usize = 128;

/// A value of JSON, as JavaScript holds it after `JSON.parse`.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Js {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number, which may be `Infinity` when it was written too large for a float.
    Number(f64),
    /// A text.
    Text(String),
    /// A list.
    List(Vec<Js>),
    /// An object, its keys in the order of JavaScript: the whole numbers first, from the
    /// smallest, then the others as they were written. A key written twice has its last value
    /// at its first place.
    Object(Vec<(String, Js)>),
}

impl Js {
    /// The value of a key of an object. Nothing for a key that is absent, and for what is no
    /// object.
    pub(super) fn get(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Object(entries) => entries.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    /// The text, when it is one.
    pub(super) fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// What `typeof` and zod call the value in a message: `received ...`.
    pub(super) fn named(&self) -> String {
        match self {
            Self::Null => "null".to_owned(),
            Self::Bool(_) => "boolean".to_owned(),
            Self::Number(number) if number.is_infinite() => (if *number > 0.0 { "Infinity" } else { "-Infinity" }).to_owned(),
            Self::Number(_) => "number".to_owned(),
            Self::Text(_) => "string".to_owned(),
            Self::List(_) => "array".to_owned(),
            Self::Object(_) => "object".to_owned(),
        }
    }

    /// The value for `serde_json`. A number that is no number of JSON is `null`, as
    /// `JSON.stringify` writes it.
    pub(super) fn value(&self) -> Value {
        match self {
            Self::Null => Value::Null,
            Self::Bool(value) => Value::Bool(*value),
            Self::Number(number) => number_value(*number),
            Self::Text(text) => Value::String(text.clone()),
            Self::List(items) => Value::Array(items.iter().map(Self::value).collect()),
            Self::Object(entries) => Value::Object(entries.iter().map(|(key, value)| (key.clone(), value.value())).collect()),
        }
    }
}

/// The largest whole number that a float of JavaScript counts without a gap: `Number.MAX_SAFE_INTEGER`.
pub(super) const SAFE: f64 = 9_007_199_254_740_991.0;

/// Whether a number is whole and JavaScript counts it without a gap: `Number.isSafeInteger`.
pub(super) fn is_safe_integer(number: f64) -> bool {
    number.is_finite() && number.fract() == 0.0 && number.abs() <= SAFE
}

/// A number for `serde_json`: a whole one as a whole one, so that it is written without `.0`.
pub(super) fn number_value(number: f64) -> Value {
    if is_safe_integer(number) {
        // The check above is what makes the cast exact: the number is whole and within 2^53.
        #[expect(clippy::cast_possible_truncation, reason = "a safe integer of JavaScript is within the range of an i64")]
        return Value::from(number as i64);
    }
    serde_json::Number::from_f64(number).map_or(Value::Null, Value::Number)
}

/// `JSON.parse` of a text: the value, or nothing when the text is not JSON.
pub(super) fn parse(text: &str) -> Option<Js> {
    let mut reader = Reader { bytes: text.as_bytes(), at: 0 };
    reader.blank();
    let value = reader.value(0)?;
    reader.blank();
    (reader.at == reader.bytes.len()).then_some(value)
}

struct Reader<'t> {
    bytes: &'t [u8],
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    /// The white space of JSON: a space, a tab, and the two ends of a line.
    fn blank(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn word(&mut self, word: &str, value: Js) -> Option<Js> {
        let end = self.at + word.len();
        (self.bytes.get(self.at..end)? == word.as_bytes()).then(|| {
            self.at = end;
            value
        })
    }

    fn value(&mut self, depth: usize) -> Option<Js> {
        match self.peek()? {
            b'n' => self.word("null", Js::Null),
            b't' => self.word("true", Js::Bool(true)),
            b'f' => self.word("false", Js::Bool(false)),
            b'"' => self.text().map(Js::Text),
            b'[' if depth < DEEPEST => self.list(depth + 1),
            b'{' if depth < DEEPEST => self.object(depth + 1),
            b'-' | b'0'..=b'9' => self.number(),
            _ => None,
        }
    }

    fn list(&mut self, depth: usize) -> Option<Js> {
        self.at += 1;
        let mut items = Vec::new();
        self.blank();
        if self.peek()? == b']' {
            self.at += 1;
            return Some(Js::List(items));
        }
        loop {
            self.blank();
            items.push(self.value(depth)?);
            self.blank();
            match self.peek()? {
                b',' => self.at += 1,
                b']' => {
                    self.at += 1;
                    return Some(Js::List(items));
                }
                _ => return None,
            }
        }
    }

    fn object(&mut self, depth: usize) -> Option<Js> {
        self.at += 1;
        let mut entries: Vec<(String, Js)> = Vec::new();
        // Where each key is, once there are enough of them that looking through them costs.
        let mut places: Option<HashMap<String, usize>> = None;
        self.blank();
        if self.peek()? == b'}' {
            self.at += 1;
            return Some(Js::Object(entries));
        }
        loop {
            self.blank();
            if self.peek()? != b'"' {
                return None;
            }
            let key = self.text()?;
            self.blank();
            if self.peek()? != b':' {
                return None;
            }
            self.at += 1;
            self.blank();
            let value = self.value(depth)?;
            let place = match &places {
                Some(places) => places.get(&key).copied(),
                None => entries.iter().position(|(name, _)| *name == key),
            };
            match place {
                Some(place) => entries[place].1 = value,
                None => {
                    if let Some(places) = &mut places {
                        places.insert(key.clone(), entries.len());
                    }
                    entries.push((key, value));
                    if places.is_none() && entries.len() > 16 {
                        places = Some(entries.iter().enumerate().map(|(place, (name, _))| (name.clone(), place)).collect());
                    }
                }
            }
            self.blank();
            match self.peek()? {
                b',' => self.at += 1,
                b'}' => {
                    self.at += 1;
                    return Some(Js::Object(ordered(entries)));
                }
                _ => return None,
            }
        }
    }

    fn number(&mut self) -> Option<Js> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        match self.peek()? {
            b'0' => self.at += 1,
            b'1'..=b'9' => self.digits(),
            _ => return None,
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            if !self.peek()?.is_ascii_digit() {
                return None;
            }
            self.digits();
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if !self.peek()?.is_ascii_digit() {
                return None;
            }
            self.digits();
        }
        // The grammar above is a part of what Rust reads as a float, and a number too large for
        // one is infinite in both languages.
        std::str::from_utf8(&self.bytes[start..self.at]).ok()?.parse().ok().map(Js::Number)
    }

    fn digits(&mut self) {
        while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
            self.at += 1;
        }
    }

    fn text(&mut self) -> Option<String> {
        self.at += 1;
        let mut text = String::new();
        loop {
            let start = self.at;
            while !matches!(self.peek()?, b'"' | b'\\' | 0..=0x1f) {
                self.at += 1;
            }
            // The body is UTF-8 and the three bytes above are whole characters, so this is a
            // whole piece of it.
            text.push_str(std::str::from_utf8(&self.bytes[start..self.at]).ok()?);
            match self.peek()? {
                b'"' => {
                    self.at += 1;
                    return Some(text);
                }
                b'\\' => {
                    self.at += 1;
                    let escaped = self.peek()?;
                    self.at += 1;
                    match escaped {
                        b'"' => text.push('"'),
                        b'\\' => text.push('\\'),
                        b'/' => text.push('/'),
                        b'b' => text.push('\u{8}'),
                        b'f' => text.push('\u{c}'),
                        b'n' => text.push('\n'),
                        b'r' => text.push('\r'),
                        b't' => text.push('\t'),
                        b'u' => text.push(self.escaped()?),
                        _ => return None,
                    }
                }
                // A character of control is not written in a text of JSON as it is.
                _ => return None,
            }
        }
    }

    fn unit(&mut self) -> Option<u32> {
        let digits = self.bytes.get(self.at..self.at + 4)?;
        if !digits.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        self.at += 4;
        u32::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
    }

    /// The character of `\uXXXX`, the `\u` already read. Two halves that belong together are
    /// one character, and a half alone is U+FFFD.
    fn escaped(&mut self) -> Option<char> {
        let unit = self.unit()?;
        if (0xd800..0xdc00).contains(&unit) && self.bytes.get(self.at..self.at + 2) == Some(b"\\u") {
            let back = self.at;
            self.at += 2;
            let low = self.unit()?;
            if (0xdc00..0xe000).contains(&low) {
                return char::from_u32(0x1_0000 + ((unit - 0xd800) << 10) + (low - 0xdc00));
            }
            // What follows is a character of its own, read at the next turn.
            self.at = back;
        }
        Some(char::from_u32(unit).unwrap_or('\u{fffd}'))
    }
}

/// The index that a key is for JavaScript, when it is one: a whole number below 2^32 - 1,
/// written without a zero in front.
fn index(key: &str) -> Option<u32> {
    if key.is_empty() || key.len() > 10 || (key.len() > 1 && key.starts_with('0')) || !key.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    key.parse().ok().filter(|index| *index < u32::MAX)
}

/// The entries of an object in the order in which JavaScript keeps its keys.
fn ordered(entries: Vec<(String, Js)>) -> Vec<(String, Js)> {
    if !entries.iter().any(|(key, _)| index(key).is_some()) {
        return entries;
    }
    let (mut numbered, named): (Vec<_>, Vec<_>) = entries.into_iter().partition(|(key, _)| index(key).is_some());
    numbered.sort_by_key(|(key, _)| index(key));
    numbered.extend(named);
    numbered
}

/// `JSON.stringify(value, null, indent)`: one key or one item on each line, with `indent`
/// spaces for each level. A list and an object with nothing in them are `[]` and `{}`.
pub(super) fn pretty(value: &Value, indent: usize) -> String {
    let mut out = String::new();
    write_pretty(value, indent, 0, &mut out);
    out
}

fn write_pretty(value: &Value, indent: usize, level: usize, out: &mut String) {
    let line = |out: &mut String, level: usize| {
        out.push('\n');
        out.extend(std::iter::repeat_n(' ', indent * level));
    };
    match value {
        Value::Array(items) if !items.is_empty() => {
            out.push('[');
            for (place, item) in items.iter().enumerate() {
                if place > 0 {
                    out.push(',');
                }
                line(out, level + 1);
                write_pretty(item, indent, level + 1, out);
            }
            line(out, level);
            out.push(']');
        }
        Value::Object(fields) if !fields.is_empty() => {
            out.push('{');
            for (place, (key, item)) in fields.iter().enumerate() {
                if place > 0 {
                    out.push(',');
                }
                line(out, level + 1);
                let _ = write!(out, "{}: ", quoted(key));
                write_pretty(item, indent, level + 1, out);
            }
            line(out, level);
            out.push('}');
        }
        other => out.push_str(&stringify(other)),
    }
}

/// A text as JSON writes it, between quotes.
pub(super) fn quoted(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails where it unwraps nothing")]

    use serde_json::json;

    use super::*;

    #[test]
    fn reads_what_json_parse_reads() {
        assert_eq!(
            parse(" [1, -0, 1.5e2, true, null, \"a\\u00e9\\ud83d\\ude00\"] ").unwrap().value(),
            json!([1, 0, 150, true, null, "aé😀"])
        );
        assert_eq!(parse("1e400"), Some(Js::Number(f64::INFINITY)));
        assert_eq!(parse("-1e400"), Some(Js::Number(f64::NEG_INFINITY)));
        assert_eq!(parse("\"\\ud800x\\udc00\""), Some(Js::Text("\u{fffd}x\u{fffd}".to_owned())));
        for wrong in [
            "",
            "{",
            "01",
            "1.",
            ".5",
            "+1",
            "1e",
            "'a'",
            "[1,]",
            "{\"a\":1,}",
            "\"\t\"",
            "\"\\x41\"",
            "nul",
            "1 2",
            "NaN",
            "{a:1}",
            "\"\\u12\"",
        ] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn keeps_the_keys_in_the_order_of_javascript() {
        let Some(Js::Object(entries)) = parse(r#"{"b":1,"10":2,"a":3,"2":4,"b":5,"01":6,"4294967295":7,"0":8}"#) else {
            panic!("an object")
        };
        let keys: Vec<&str> = entries.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["0", "2", "10", "b", "a", "01", "4294967295"]);
        assert_eq!(entries[3].1, Js::Number(5.0));
        // Many keys are found as fast, and the same way.
        let many = format!("{{{}}}", (0..100).map(|at| format!("\"k{}\":{at}", at % 60)).collect::<Vec<_>>().join(","));
        let Some(Js::Object(entries)) = parse(&many) else { panic!("an object") };
        assert_eq!(entries.len(), 60);
        assert_eq!(entries[5], ("k5".to_owned(), Js::Number(65.0)));
    }

    #[test]
    fn refuses_what_is_nested_too_deep_and_reads_what_is_not() {
        let deep = |levels: usize| format!("{}{}", "[".repeat(levels), "]".repeat(levels));
        assert!(parse(&deep(DEEPEST)).is_some());
        assert!(parse(&deep(DEEPEST + 1)).is_none());
        assert!(parse(&"[".repeat(3_000_000)).is_none());
        assert!(parse(&format!("{}1{}", "{\"a\":".repeat(DEEPEST + 1), "}".repeat(DEEPEST + 1))).is_none());
    }

    #[test]
    fn writes_what_json_stringify_writes_with_an_indent() {
        let value = json!({ "a": 1.0, "b": [], "c": {}, "d": [1, { "e": "q\"\n" }], "f": null });
        assert_eq!(
            pretty(&value, 1),
            "{\n \"a\": 1,\n \"b\": [],\n \"c\": {},\n \"d\": [\n  1,\n  {\n   \"e\": \"q\\\"\\n\"\n  }\n ],\n \"f\": null\n}"
        );
        assert_eq!(pretty(&json!([]), 2), "[]");
        assert_eq!(pretty(&json!([{ "a": [1] }]), 2), "[\n  {\n    \"a\": [\n      1\n    ]\n  }\n]");
    }
}
