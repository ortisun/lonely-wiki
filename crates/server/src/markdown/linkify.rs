//! Finds the addresses written in plain text: `http://…`, `https://…`, `ftp://…`, `//…`,
//! `mailto:…`, and an email address written alone. It is the package linkify-it 6.1.2 as
//! markdown-it 15 makes it, `new LinkifyIt()` with nothing set, so a name without a scheme
//! such as `example.com` is **not** a link, and an email address is.
//!
//! The package is a set of regular expressions of JavaScript that backtrack, and which
//! address it finds depends on the order in which they try. So this file does not translate
//! them to another engine: it writes each one as a small tree ([`Node`]) with the same parts in
//! the same order, and runs it with a matcher that tries as JavaScript tries ([`Program`]).
//! Three habits of JavaScript are kept:
//!
//! *   **The text is UTF-16.** `.` takes one code unit and a limit such as `{1,100}` counts
//!     them, so the matcher runs on code units, and the places are turned into bytes at the end.
//! *   **The flag `i` folds only the letters of ASCII.** It was checked on every character
//!     that no class of the package matches another character with the flag than without.
//! *   **The classes of Unicode are those of uc.micro** ([`super::unicode`]).
//!
//! One thing cannot be the same. An address of more than 10,000 code units may end, in
//! JavaScript, between the two halves of a character outside the basic plane. A text of Rust
//! cannot end there, so here that address ends before the character.

use std::sync::LazyLock;

use super::unicode::{is_cc, is_p, is_z};

/// An address found in a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Match {
    /// The scheme in lower case: `http:`, `https:`, `ftp:`, `//` or `mailto:`, which is also
    /// the scheme of an email address written alone.
    pub schema: String,
    /// Where the address starts, in bytes.
    pub index: usize,
    /// Where it ends, in bytes.
    pub last_index: usize,
    /// The address as it is written.
    pub text: String,
    /// The address for a link: the same, with `mailto:` before an email address written alone.
    pub url: String,
}

/// Whether a text has an address. It is asked of every paragraph, so a text with no `@`, no
/// `//` and no scheme is answered without looking further.
pub(crate) fn test(text: &str) -> bool {
    if !may_hold(text) {
        return false;
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut from = 0;
    while let Some(prefix) = schema_search(&units, from) {
        if test_schema_at(&units, prefix.schema, prefix.end) > 0 {
            return true;
        }
        from = prefix.end;
    }
    let mut from = 0;
    while let Some((at, end)) = mail_host_search(&units, from) {
        if mail_name_length(&units, at).is_some() {
            return true;
        }
        from = end;
    }
    false
}

/// Every address of a text, in order: `match` of the package, with nothing where it gives `null`.
pub(crate) fn matches(text: &str) -> Vec<Match> {
    if !may_hold(text) {
        return Vec::new();
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut found: Vec<(Schema, Span)> = Vec::new();
    // Where each search goes on from, as `lastIndex` of the two patterns of the package.
    let (mut schema_from, mut mail_from) = (0, 0);
    let (mut schema_done, mut mail_done) = (false, false);
    let mut mail_candidate: Option<Span> = None;
    let mut waiting: Option<Prefix> = None;
    let mut pos: usize = 0;
    loop {
        // The character before `pos` may be what stands before the next address.
        let scan_from = pos.saturating_sub(1);

        if !mail_done && mail_candidate.is_none_or(|candidate| candidate.index < pos) {
            mail_from = mail_from.max(scan_from);
            loop {
                let Some((at, end)) = mail_host_search(&units, mail_from) else {
                    mail_done = true;
                    mail_candidate = None;
                    break;
                };
                mail_from = end;
                let Some(name) = mail_name_length(&units, at) else { continue };
                let candidate = Span { index: at - name, last: end };
                mail_candidate = Some(candidate);
                if candidate.index >= pos {
                    break;
                }
                mail_from = mail_from.max(scan_from);
            }
        }

        let mut schema_candidate: Option<(Schema, Span)> = None;
        while !schema_done {
            let prefix = match waiting.take() {
                Some(prefix) => prefix,
                None => {
                    schema_from = schema_from.max(scan_from);
                    let Some(prefix) = schema_search(&units, schema_from) else {
                        schema_done = true;
                        break;
                    };
                    schema_from = prefix.end;
                    prefix
                }
            };
            if prefix.start < pos {
                continue;
            }
            // An email address that starts earlier goes first, and this scheme waits its turn.
            if mail_candidate.is_some_and(|mail| prefix.start > mail.index) {
                waiting = Some(prefix);
                break;
            }
            let length = test_schema_at(&units, prefix.schema, prefix.end);
            if length > 0 {
                schema_candidate = Some((prefix.schema, Span { index: prefix.start, last: prefix.end + length }));
                break;
            }
        }

        // The one that starts first wins, and of two that start together the longer.
        let mail_first = match (schema_candidate, mail_candidate) {
            (Some((_, schema)), Some(mail)) => mail.index < schema.index || (mail.index == schema.index && mail.last > schema.last),
            (None, Some(_)) => true,
            (_, None) => false,
        };
        let candidate = if mail_first { mail_candidate.take().map(|span| (Schema::Mailto, span)) } else { schema_candidate };
        let Some((schema, span)) = candidate else { break };
        found.push((schema, span));
        pos = span.last;
    }
    if found.is_empty() {
        return Vec::new();
    }
    let places = Places::of(text);
    found.into_iter().map(|(schema, span)| places.matched(schema, span)).collect()
}

/// The address with a scheme that a text starts with, or nothing: `matchAtStart` of the package.
pub(crate) fn match_at_start(text: &str) -> Option<Match> {
    if !may_hold(text) {
        return None;
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    // `^(^|(?!_)(?:[><｜]|ZPCc))(scheme)`: the scheme at the start, or after one character
    // that may stand before an address.
    let (before, (schema, name)) = match schema_at(&units, 0) {
        Some(found) => (0, found),
        None => {
            let before = before_schema(&units, 0);
            (before, schema_at(&units, before).filter(|_| before > 0)?)
        }
    };
    let length = test_schema_at(&units, schema, before + name);
    if length == 0 {
        return None;
    }
    Some(Places::of(text).matched(schema, Span { index: before, last: before + name + length }))
}

/// Whether a text has what any address needs: an `@`, two slashes, or a scheme with its colon.
fn may_hold(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.iter().enumerate().any(|(index, &byte)| match byte {
        b'@' => true,
        b'/' => bytes.get(index + 1) == Some(&b'/'),
        b':' => ["http", "https", "ftp", "mailto"]
            .iter()
            .any(|scheme| index >= scheme.len() && bytes[index - scheme.len()..index].eq_ignore_ascii_case(scheme.as_bytes())),
        _ => false,
    })
}

/// A scheme that the package knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Schema {
    Http,
    Https,
    Ftp,
    Slashes,
    Mailto,
}

impl Schema {
    /// In the order of the pattern of the package, which tries `http:` before `https:`.
    const ALL: [Self; 5] = [Self::Http, Self::Https, Self::Ftp, Self::Slashes, Self::Mailto];

    const fn name(self) -> &'static str {
        match self {
            Self::Http => "http:",
            Self::Https => "https:",
            Self::Ftp => "ftp:",
            Self::Slashes => "//",
            Self::Mailto => "mailto:",
        }
    }
}

/// From where to where, in UTF-16 code units.
#[derive(Debug, Clone, Copy)]
struct Span {
    index: usize,
    last: usize,
}

/// A scheme found in a text, with what stands before it.
#[derive(Debug, Clone, Copy)]
struct Prefix {
    schema: Schema,
    /// Where the scheme starts.
    start: usize,
    /// Where it ends.
    end: usize,
}

/// The places of a text in bytes, for places counted in UTF-16 code units.
struct Places<'t> {
    text: &'t str,
    /// Nothing for a text of ASCII, where the two counts are the same.
    bytes: Option<Vec<usize>>,
}

impl<'t> Places<'t> {
    fn of(text: &'t str) -> Self {
        if text.is_ascii() {
            return Self { text, bytes: None };
        }
        let mut bytes = Vec::with_capacity(text.len() + 1);
        for (index, character) in text.char_indices() {
            // The second half of a character of two units is the place of its start, so an
            // address that JavaScript would end between the halves ends before the character.
            bytes.extend(std::iter::repeat_n(index, character.len_utf16()));
        }
        bytes.push(text.len());
        Self { text, bytes: Some(bytes) }
    }

    fn byte(&self, unit: usize) -> usize {
        match &self.bytes {
            Some(bytes) => bytes.get(unit).copied().unwrap_or(self.text.len()),
            None => unit.min(self.text.len()),
        }
    }

    fn matched(&self, schema: Schema, span: Span) -> Match {
        let (index, last_index) = (self.byte(span.index), self.byte(span.last));
        let raw = self.text.get(index..last_index).unwrap_or_default();
        let has_scheme = raw.as_bytes().get(..7).is_some_and(|start| start.eq_ignore_ascii_case(b"mailto:"));
        let url = if schema == Schema::Mailto && !has_scheme { format!("mailto:{raw}") } else { raw.to_owned() };
        Match { schema: schema.name().to_owned(), index, last_index, text: raw.to_owned(), url }
    }
}

// ---------------------------------------------------------------------------------------------
// The characters, as code units of UTF-16.

/// A code unit that is a character by itself, and nothing for half of a pair.
fn alone(unit: u16) -> Option<char> {
    char::from_u32(u32::from(unit))
}

/// The character of two units that starts at a place.
fn pair_at(text: &[u16], at: usize) -> Option<char> {
    let (high, low) = (u32::from(*text.get(at)?), u32::from(*text.get(at + 1)?));
    if !(0xD800..0xDC00).contains(&high) || !(0xDC00..0xE000).contains(&low) {
        return None;
    }
    char::from_u32(0x1_0000 + ((high - 0xD800) << 10) + (low - 0xDC00))
}

fn is(text: &[u16], at: usize, character: u8) -> bool {
    text.get(at) == Some(&u16::from(character))
}

/// Whether the unit at a place is one of a few characters of ASCII.
fn among(text: &[u16], at: usize, set: &[u8]) -> bool {
    text.get(at).is_some_and(|&unit| u8::try_from(unit).is_ok_and(|byte| set.contains(&byte)))
}

fn ascii_at(text: &[u16], at: usize, fits: fn(&u8) -> bool) -> bool {
    text.get(at).is_some_and(|&unit| u8::try_from(unit).is_ok_and(|byte| fits(&byte)))
}

/// `[><｜]`: what the package takes for the edge of a text beside the spaces and the punctuation.
fn is_edge(unit: u16) -> bool {
    unit == u16::from(b'>') || unit == u16::from(b'<') || unit == 0xFF5C
}

/// A space or a control: `Z` or `Cc`. Both have only characters of one unit.
fn is_zcc(unit: u16) -> bool {
    alone(unit).is_some_and(|character| !character.is_ascii_alphanumeric() && (is_z(character) || is_cc(character)))
}

/// How many units the space, punctuation or control at a place takes, zero when it is none:
/// `Z`, `P` or `Cc`.
fn zpcc(text: &[u16], at: usize) -> usize {
    let Some(&unit) = text.get(at) else { return 0 };
    match alone(unit) {
        Some(character) if character.is_ascii_alphanumeric() => 0,
        Some(character) => usize::from(is_z(character) || is_cc(character) || is_p(character)),
        None => 2 * usize::from(pair_at(text, at).is_some_and(is_p)),
    }
}

fn at_end(text: &[u16], at: usize) -> bool {
    at >= text.len()
}

// ---------------------------------------------------------------------------------------------
// The searches that the package writes as patterns with the flag `g`.

/// The scheme written at a place, without minding the case, and its length.
fn schema_at(text: &[u16], at: usize) -> Option<(Schema, usize)> {
    let rest = text.get(at..)?;
    Schema::ALL.into_iter().find_map(|schema| {
        let name = schema.name().as_bytes();
        let same = rest.len() >= name.len()
            && name.iter().zip(rest).all(|(&letter, &unit)| u8::try_from(unit).is_ok_and(|byte| byte.eq_ignore_ascii_case(&letter)));
        same.then_some((schema, name.len()))
    })
}

/// How many units the character at a place takes when an address may start after it, zero
/// when none may: `(?!_)(?:[><｜]|ZPCc)`.
fn before_schema(text: &[u16], at: usize) -> usize {
    match text.get(at) {
        Some(&unit) if unit == u16::from(b'_') => 0,
        Some(&unit) if is_edge(unit) => 1,
        _ => zpcc(text, at),
    }
}

/// The next scheme at or after a place that stands where an address may start: at the start
/// of the text or after a space, a mark of punctuation or a control, but not after `_`.
/// It is `(^|(?!_)(?:[><｜]|ZPCc))(http:|https:|ftp:|//|mailto:)` with the flags `ig`: the
/// character before the scheme is part of what is found, so it must be at or after `from` too.
fn schema_search(text: &[u16], from: usize) -> Option<Prefix> {
    for start in from..text.len() {
        let Some((schema, length)) = schema_at(text, start) else { continue };
        let found = Prefix { schema, start, end: start + length };
        if start == 0 {
            return Some(found);
        }
        // What stands before is one character: of one unit, or of two.
        let one = start > from && before_schema(text, start - 1) == 1;
        let two = start >= from + 2 && before_schema(text, start - 2) == 2;
        if one || two {
            return Some(found);
        }
    }
    None
}

/// The longest address that the text after a scheme may hold.
const MAX_LENGTH: usize = 10_000;

/// How long the rest of an address is after its scheme, zero when what follows the scheme is
/// no address: `testSchemaAt` of the package, which looks at most `MAX_LENGTH` units ahead.
fn test_schema_at(text: &[u16], schema: Schema, pos: usize) -> usize {
    let text = &text[..text.len().min(pos + MAX_LENGTH)];
    let program = match schema {
        Schema::Http | Schema::Https | Schema::Ftp => &PROGRAMS.http,
        Schema::Slashes => {
            // `//` after `:` or `/` is the middle of an address or of a path, not a start.
            if pos >= 3 && (is(text, pos - 3, b':') || is(text, pos - 3, b'/')) {
                return 0;
            }
            &PROGRAMS.relative
        }
        Schema::Mailto => &PROGRAMS.mailto,
    };
    program.run(text, pos).map_or(0, |end| end - pos)
}

/// The next `@` at or after a place that has the host of an email address after it, and where
/// that host ends: `@` and the fuzzy host of the package, with the flags `ig`.
fn mail_host_search(text: &[u16], from: usize) -> Option<(usize, usize)> {
    (from..text.len()).filter(|&at| is(text, at, b'@')).find_map(|at| PROGRAMS.fuzzy_mail_host.run(text, at + 1).map(|end| (at, end)))
}

/// A character of the name of an email address, before the `@`.
fn is_mail_character(byte: &u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-!#$%&'*+/=?^_`{|}~".contains(byte)
}

/// How long the name before an `@` is, or nothing when no name of an email address ends there.
/// It is `(?:^|[><｜]|"|\(|ZCc)(name)$` of the package, asked of the 65 units before the `@`:
/// the name is at most 64 characters, starts with one that is not a full stop, has no two full
/// stops together and none at its end, and stands at the start of the text or after a space,
/// a control, `<`, `>`, `｜`, `"` or `(`.
fn mail_name_length(text: &[u16], at: usize) -> Option<usize> {
    let window = at.saturating_sub(65);
    let mut start = at;
    while start > window && (ascii_at(text, start - 1, is_mail_character) || is(text, start - 1, b'.')) {
        start -= 1;
    }
    if start == window {
        // The name fills what the package looks at. That is a name only when the text starts there.
        if window > 0 {
            return None;
        }
    } else {
        let before = text[start - 1];
        if !(is_edge(before) || before == u16::from(b'"') || before == u16::from(b'(') || is_zcc(before)) {
            return None;
        }
    }
    let name = &text[start..at];
    let dots_are_inside =
        (0..name.len()).all(|index| !is(name, index, b'.') || (index > 0 && ascii_at(name, index + 1, is_mail_character)));
    (!name.is_empty() && name.len() <= 64 && dots_are_inside).then_some(name.len())
}

// ---------------------------------------------------------------------------------------------
// The patterns of the package, each part where the package has it and in the same order.

/// A part of a pattern.
enum Node {
    /// One code unit of ASCII between two, both included: `[0-4]`.
    Range(u8, u8),
    /// One code unit that is one of a few characters of ASCII: `[/?#]`.
    Among(&'static str),
    /// A class that a function knows. It says how many units it takes, zero when it does not match.
    Class(fn(&[u16], usize) -> usize),
    /// What must be true at a place and takes nothing: `(?=…)`, `(?!…)` and `$`.
    Check(fn(&[u16], usize) -> bool),
    /// Characters of ASCII as they are written, without minding the case of a letter.
    Text(&'static str),
    /// One part after another.
    Seq(Vec<Self>),
    /// The first part that matches, tried in order: `a|b`.
    Alt(Vec<Self>),
    /// A part as many times as it can, between a least and a most: `a{2,20}`.
    Repeat(Box<Self>, u32, u32),
}

fn seq<const N: usize>(parts: [Node; N]) -> Node {
    Node::Seq(parts.into())
}

fn alt<const N: usize>(parts: [Node; N]) -> Node {
    Node::Alt(parts.into())
}

fn repeat(part: Node, least: u32, most: u32) -> Node {
    Node::Repeat(Box::new(part), least, most)
}

fn optional(part: Node) -> Node {
    repeat(part, 0, 1)
}

use Node::{Among, Check, Class, Range, Text};

const DIGIT: Node = Range(b'0', b'9');

/// `[0-9A-Fa-f]{1,4}`, a group of an IPv6 address.
fn h16() -> Node {
    repeat(Class(|text, at| usize::from(ascii_at(text, at, u8::is_ascii_hexdigit))), 1, 4)
}

/// A number from 0 to 255 without a zero before it.
fn octet() -> Node {
    alt([
        seq([Text("25"), Range(b'0', b'5')]),
        seq([Text("2"), Range(b'0', b'4'), DIGIT]),
        seq([Text("1"), repeat(DIGIT, 2, 2)]),
        seq([Range(b'1', b'9'), DIGIT]),
        DIGIT,
    ])
}

fn ipv4() -> Node {
    seq([repeat(seq([octet(), Text(".")]), 3, 3), octet()])
}

/// An IPv6 address, in the nine shapes of RFC 3986.
fn ipv6() -> Node {
    let group = || seq([h16(), Text(":")]);
    let ls32 = || alt([seq([h16(), Text(":"), h16()]), ipv4()]);
    let start = |most: u32| optional(seq([repeat(group(), 0, most), h16()]));
    alt([
        seq([repeat(group(), 6, 6), ls32()]),
        seq([Text("::"), repeat(group(), 5, 5), ls32()]),
        seq([optional(h16()), Text("::"), repeat(group(), 4, 4), ls32()]),
        seq([start(1), Text("::"), repeat(group(), 3, 3), ls32()]),
        seq([start(2), Text("::"), repeat(group(), 2, 2), ls32()]),
        seq([start(3), Text("::"), h16(), Text(":"), ls32()]),
        seq([start(4), Text("::"), ls32()]),
        seq([start(5), Text("::"), h16()]),
        seq([start(6), Text("::")]),
    ])
}

/// A letter of a name of the internet: anything that is not a space, a mark of punctuation, a
/// control, `<`, `>` or `｜`. A character of two units is one letter.
fn pseudo_letter(text: &[u16], at: usize) -> usize {
    let Some(&unit) = text.get(at) else { return 0 };
    if is_edge(unit) || zpcc(text, at) > 0 {
        return 0;
    }
    match alone(unit) {
        Some(_) => 1,
        None if pair_at(text, at).is_some() => 2,
        // Half of a pair alone: the first half is a letter, and the second only at the start.
        None => usize::from(unit < 0xDC00 || at == 0),
    }
}

/// One label of a name: a letter, or letters and hyphens between two letters, at most 63.
fn domain() -> Node {
    alt([Class(pseudo_letter), seq([Class(pseudo_letter), repeat(alt([Text("-"), Class(pseudo_letter)]), 0, 61), Class(pseudo_letter)])])
}

/// The last label of the host of an email address written alone.
fn domain_root() -> Node {
    let coded = Class(|text, at| usize::from(ascii_at(text, at, |byte| byte.is_ascii_alphanumeric() || *byte == b'-')));
    alt([seq([Text("xn--"), repeat(coded, 1, 59)]), repeat(Class(pseudo_letter), 1, 63)])
}

/// `:` and a number up to 65535, or nothing.
fn port() -> Node {
    let to_65535 = seq([
        Text("6"),
        alt([
            seq([Range(b'0', b'4'), repeat(DIGIT, 3, 3)]),
            seq([
                Text("5"),
                alt([
                    seq([Range(b'0', b'4'), repeat(DIGIT, 2, 2)]),
                    seq([Text("5"), alt([seq([Range(b'0', b'2'), DIGIT]), seq([Text("3"), Range(b'0', b'5')])])]),
                ]),
            ]),
        ]),
    ]);
    optional(seq([Text(":"), alt([to_65535, seq([optional(Range(b'1', b'5')), repeat(DIGIT, 1, 4)])])]))
}

/// Where a host may end: before the end of the text, a space, a mark of punctuation or a
/// control, but not before `-`, `_`, a port that was not read, `.-`, or a full stop with more
/// of a name after it. `(?=$|[><｜]|ZPCc)(?!-|_|:\d|\.-|\.(?!$|ZPCc))`.
fn host_terminator(text: &[u16], at: usize) -> bool {
    let Some(&unit) = text.get(at) else { return true };
    if !is_edge(unit) && zpcc(text, at) == 0 {
        return false;
    }
    let more_of_a_name = is(text, at, b'.') && !at_end(text, at + 1) && zpcc(text, at + 1) == 0;
    let refused = is(text, at, b'-')
        || is(text, at, b'_')
        || (is(text, at, b':') && ascii_at(text, at + 1, u8::is_ascii_digit))
        || (is(text, at, b'.') && is(text, at + 1, b'-'))
        || more_of_a_name;
    !refused
}

/// `(?!ZCc|X|Y).`: one unit that is no space, no control and neither of two characters.
fn unit_but<const X: u8, const Y: u8>(text: &[u16], at: usize) -> usize {
    usize::from(text.get(at).is_some_and(|&unit| !is_zcc(unit) && unit != u16::from(X) && unit != u16::from(Y)))
}

/// `(?!ZCc|X|$)`: what follows is no space, no control, not `X` and not the end.
fn goes_on_but<const X: u8>(text: &[u16], at: usize) -> bool {
    text.get(at).is_some_and(|&unit| !is_zcc(unit) && unit != u16::from(X))
}

/// A pair of brackets with anything but spaces inside, and pairs inside it down to four deep.
fn nested_pair<const OPEN: u8, const CLOSE: u8>(open: &'static str, close: &'static str) -> Node {
    let atom = || Class(unit_but::<OPEN, CLOSE>);
    let mut pair = seq([Text(open), repeat(atom(), 0, 1000), Text(close)]);
    for _ in 2..=4 {
        pair = seq([Text(open), repeat(alt([atom(), pair]), 0, 1000), Text(close)]);
    }
    pair
}

/// The path, the query and the fragment of an address, or nothing. A mark of punctuation is
/// part of it only where an address would have it: brackets in pairs, a full stop or a comma
/// with more after it, and so on. That is what leaves the full stop of a sentence outside.
fn path() -> Node {
    let item = alt([
        nested_pair::<b'[', b']'>("[", "]"),
        nested_pair::<b'(', b')'>("(", ")"),
        nested_pair::<b'{', b'}'>("{", "}"),
        seq([Text("\""), repeat(Class(unit_but::<b'"', b'"'>), 1, 100), Text("\"")]),
        seq([Text("'"), repeat(Class(unit_but::<b'\'', b'\''>), 1, 100), Text("'")]),
        // `'` before a letter, a hyphen, or a colon and a letter or digit.
        seq([
            Text("'"),
            Check(|text, at| {
                pseudo_letter(text, at) > 0
                    || is(text, at, b'-')
                    || (is(text, at, b':') && ascii_at(text, at + 1, u8::is_ascii_alphanumeric))
            }),
        ]),
        seq([
            repeat(Text("."), 2, 20),
            optional(Text(":")),
            Class(|text, at| usize::from(ascii_at(text, at, |byte| byte.is_ascii_alphanumeric() || b"%/&".contains(byte)))),
        ]),
        seq([Text("."), Check(|text, at| goes_on_but::<b'.'>(text, at) && !is(text, at, b')'))]),
        repeat(Text("-"), 1, 20),
        seq([Text(","), Check(|text, at| text.get(at).is_some_and(|&unit| !is_zcc(unit)))]),
        seq([Text(";"), Check(|text, at| text.get(at).is_some_and(|&unit| !is_zcc(unit)))]),
        seq([repeat(Text("!"), 1, 20), Check(goes_on_but::<b'!'>)]),
        seq([Text("?"), Check(goes_on_but::<b'?'>)]),
        Among("\\/:%@#&=_~*"),
        // Anything else that is no space, no punctuation, no control and not `<`, `>` or `｜`.
        // A character of two units is taken half by half, as `.` of JavaScript takes it.
        Class(|text, at| usize::from(text.get(at).is_some_and(|&unit| !is_edge(unit) && zpcc(text, at) == 0))),
    ]);
    optional(alt([seq([Among("/?#"), repeat(item, 1, 10_000)]), Text("/")]))
}

/// The patterns that the package runs at one place of a text (its flag `y`).
struct Programs {
    /// After `http:`, `https:` or `ftp:`: `//`, a host, a port and a path.
    http: Program,
    /// After `//`: `localhost`, an IPv6 address or a name with at least one full stop.
    relative: Program,
    /// After `mailto:`: a name, `@` and a host.
    mailto: Program,
    /// After the `@` of an email address written alone: a host with at least one full stop.
    fuzzy_mail_host: Program,
}

static PROGRAMS: LazyLock<Programs> = LazyLock::new(|| {
    let ipv6_host = || seq([Text("["), ipv6(), Text("]")]);
    let ipv6_mail_host = || seq([Text("[IPv6:"), ipv6(), Text("]")]);
    let labels = |least: u32, most: u32| repeat(seq([domain(), Text(".")]), least, most);
    let mail_character = || Class(|text, at| usize::from(ascii_at(text, at, is_mail_character)));
    let mail_name = seq([
        mail_character(),
        repeat(alt([mail_character(), seq([Text("."), Check(|text, at| ascii_at(text, at, is_mail_character))])]), 0, 63),
    ]);
    Programs {
        http: Program::of(&seq([Text("//"), alt([ipv6_host(), seq([labels(0, 10), domain()])]), port(), Check(host_terminator), path()])),
        relative: Program::of(&seq([
            alt([Text("localhost"), ipv6_host(), seq([labels(1, 10), domain_root()])]),
            port(),
            Check(host_terminator),
            path(),
        ])),
        mailto: Program::of(&seq([mail_name, Text("@"), alt([ipv6_mail_host(), seq([labels(0, 4), domain()])]), Check(host_terminator)])),
        fuzzy_mail_host: Program::of(&seq([alt([ipv6_mail_host(), seq([labels(1, 4), domain_root()])]), Check(host_terminator)])),
    }
});

// ---------------------------------------------------------------------------------------------
// The matcher: it tries as a regular expression of JavaScript tries.

/// One step of a pattern.
enum Op {
    Range(u16, u16),
    Among(&'static [u8]),
    Class(fn(&[u16], usize) -> usize),
    Check(fn(&[u16], usize) -> bool),
    /// One letter, in its two cases.
    Letter(u16, u16),
    /// Go on with the next step, and come back to another one if that fails.
    Split(usize),
    Jump(usize),
    /// Start counting the turns of a loop.
    Start(usize),
    /// The head of a loop: below the least it must turn, below the most it turns and may
    /// come back to leave, and at the most it leaves.
    Loop {
        slot: usize,
        least: u32,
        most: u32,
        exit: usize,
    },
    /// The end of a turn: count it and go back to the head.
    Next {
        slot: usize,
        head: usize,
    },
    Match,
}

/// What the matcher comes back to when a step fails.
enum Back {
    /// Another way to try, from a step and a place.
    Branch(usize, usize),
    /// The count of a loop as it was before the way that failed changed it.
    Count(usize, u32),
}

/// A pattern as steps.
struct Program {
    ops: Vec<Op>,
    /// How many loops count their turns.
    slots: usize,
}

impl Program {
    fn of(node: &Node) -> Self {
        let mut program = Self { ops: Vec::new(), slots: 0 };
        program.add(node);
        program.ops.push(Op::Match);
        program
    }

    fn add(&mut self, node: &Node) {
        match node {
            Node::Range(first, last) => self.ops.push(Op::Range(u16::from(*first), u16::from(*last))),
            Node::Among(set) => self.ops.push(Op::Among(set.as_bytes())),
            Node::Class(class) => self.ops.push(Op::Class(*class)),
            Node::Check(check) => self.ops.push(Op::Check(*check)),
            Node::Text(text) => {
                for byte in text.bytes() {
                    self.ops.push(Op::Letter(u16::from(byte.to_ascii_lowercase()), u16::from(byte.to_ascii_uppercase())));
                }
            }
            Node::Seq(parts) => parts.iter().for_each(|part| self.add(part)),
            Node::Alt(parts) => {
                // Each part but the last is tried with a way back to the next one, and jumps
                // to the end when it matches.
                let mut jumps = Vec::new();
                for (index, part) in parts.iter().enumerate() {
                    if index + 1 == parts.len() {
                        self.add(part);
                        break;
                    }
                    let split = self.ops.len();
                    self.ops.push(Op::Split(0));
                    self.add(part);
                    jumps.push(self.ops.len());
                    self.ops.push(Op::Jump(0));
                    self.ops[split] = Op::Split(self.ops.len());
                }
                let end = self.ops.len();
                for jump in jumps {
                    self.ops[jump] = Op::Jump(end);
                }
            }
            Node::Repeat(part, least, most) => {
                let slot = self.slots;
                self.slots += 1;
                self.ops.push(Op::Start(slot));
                let head = self.ops.len();
                self.ops.push(Op::Loop { slot, least: *least, most: *most, exit: 0 });
                self.add(part);
                self.ops.push(Op::Next { slot, head });
                let exit = self.ops.len();
                self.ops[head] = Op::Loop { slot, least: *least, most: *most, exit };
            }
        }
    }

    /// Where the pattern ends when it matches from a place of the text, or nothing. It is the
    /// first way that matches, in the order that a regular expression of JavaScript tries:
    /// the first alternative first, and a loop as many turns as it can before fewer.
    fn run(&self, text: &[u16], start: usize) -> Option<usize> {
        let mut counts = vec![0_u32; self.slots];
        let mut backs: Vec<Back> = Vec::new();
        let (mut pc, mut pos) = (0, start);
        loop {
            let went_on = match self.ops.get(pc)? {
                Op::Match => return Some(pos),
                Op::Range(first, last) => {
                    let fits = text.get(pos).is_some_and(|unit| first <= unit && unit <= last);
                    pos += usize::from(fits);
                    fits
                }
                Op::Among(set) => {
                    let fits = among(text, pos, set);
                    pos += usize::from(fits);
                    fits
                }
                Op::Letter(lower, upper) => {
                    let fits = text.get(pos).is_some_and(|unit| unit == lower || unit == upper);
                    pos += usize::from(fits);
                    fits
                }
                Op::Class(class) => {
                    let taken = class(text, pos);
                    pos += taken;
                    taken > 0
                }
                Op::Check(check) => check(text, pos),
                Op::Split(other) => {
                    backs.push(Back::Branch(*other, pos));
                    true
                }
                Op::Jump(to) => {
                    pc = *to;
                    continue;
                }
                Op::Start(slot) => {
                    backs.push(Back::Count(*slot, counts[*slot]));
                    counts[*slot] = 0;
                    true
                }
                Op::Loop { slot, least, most, exit } => {
                    let turns = counts[*slot];
                    if turns >= *most {
                        pc = *exit;
                        continue;
                    }
                    if turns >= *least {
                        backs.push(Back::Branch(*exit, pos));
                    }
                    true
                }
                Op::Next { slot, head } => {
                    backs.push(Back::Count(*slot, counts[*slot]));
                    counts[*slot] += 1;
                    pc = *head;
                    continue;
                }
            };
            if went_on {
                pc += 1;
                continue;
            }
            // The step failed: undo the counts back to the last other way, and take it.
            loop {
                match backs.pop()? {
                    Back::Count(slot, count) => counts[slot] = count,
                    Back::Branch(to, place) => {
                        (pc, pos) = (to, place);
                        break;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::{Match, match_at_start, matches, test};

    /// A match as the fixture writes it.
    fn expected(value: &Value) -> Option<Match> {
        if value.is_null() {
            return None;
        }
        let text = |key: &str| value[key].as_str().unwrap().to_owned();
        let place = |key: &str| usize::try_from(value[key].as_u64().unwrap()).unwrap();
        Some(Match { schema: text("schema"), index: place("index"), last_index: place("lastIndex"), text: text("text"), url: text("url") })
    }

    #[test]
    fn answers_as_the_package_does() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/markdown/links-linkify.json");
        let fixture: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let cases = fixture["cases"].as_array().unwrap();
        assert!(cases.len() > 5000, "the fixture has its cases");
        let mut wrong = Vec::new();
        for case in cases {
            let text = case["text"].as_str().unwrap();
            let all: Vec<Match> = case["match"].as_array().map(|list| list.iter().filter_map(expected).collect()).unwrap_or_default();
            let short: String = text.chars().take(160).collect();
            if test(text) != case["test"].as_bool().unwrap() {
                wrong.push(format!("test {short:?}: expected {}", case["test"]));
            }
            let found = matches(text);
            if found != all {
                wrong.push(format!("match {short:?}:\n  expected {all:?}\n  answered {found:?}"));
            }
            let first = match_at_start(text);
            if first != expected(&case["atStart"]) {
                wrong.push(format!("matchAtStart {short:?}:\n  expected {:?}\n  answered {first:?}", expected(&case["atStart"])));
            }
        }
        assert!(wrong.is_empty(), "{} answers of {} cases differ:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
    }

    #[test]
    fn finds_an_address_with_a_scheme_and_an_email_address() {
        let found = matches("See http://example.com/a_(b), or write to who@example.org.");
        let texts: Vec<&str> = found.iter().map(|one| one.text.as_str()).collect();
        assert_eq!(texts, ["http://example.com/a_(b)", "who@example.org"]);
        assert_eq!(found[1].url, "mailto:who@example.org");
        assert_eq!(found[1].schema, "mailto:");
    }

    #[test]
    fn leaves_a_name_without_a_scheme_alone() {
        // markdown-it makes the package with nothing set, and then only an email address is
        // found without a scheme.
        assert!(!test("see github.com and www.example.com, or 192.168.0.1"));
        assert!(matches("see github.com and www.example.com").is_empty());
    }

    #[test]
    fn counts_the_places_in_bytes() {
        let found = matches("é😀 https://é.example/😀 fim");
        assert_eq!(found.len(), 1);
        assert_eq!(&"é😀 https://é.example/😀 fim"[found[0].index..found[0].last_index], "https://é.example/😀");
        assert_eq!(found[0].text, "https://é.example/😀");
    }

    #[test]
    fn ends_before_a_character_that_javascript_would_cut_in_two() {
        // The package looks 10,000 code units past the scheme, which is 10,005 from the start.
        // The last of them here is the first half of the face, where a text of Rust cannot end.
        let text = format!("http://a.b/{}😀 end", "x".repeat(9_993));
        let found = matches(&text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].text.len(), "http://a.b/".len() + 9_993);
        assert_eq!(match_at_start(&text), Some(found[0].clone()));
    }

    #[test]
    fn answers_a_long_text_without_an_address_at_once() {
        let text = "Words and more words: nothing here is an address, only prose. ".repeat(2_000);
        let started = std::time::Instant::now();
        for _ in 0..100 {
            assert!(!test(&text));
        }
        assert!(started.elapsed().as_secs() < 5, "a text without an address took {:?} a hundred times", started.elapsed());
    }
}
