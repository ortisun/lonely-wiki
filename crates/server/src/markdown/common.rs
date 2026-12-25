//! What every rule of the parser uses: `src/common/utils.ts` and `src/helpers/` of markdown-it
//! 15.1.0, with the same names in snake case.
//!
//! The JavaScript reads a text as UTF-16 code units and this port reads bytes of UTF-8. The
//! two agree wherever a rule looks for an ASCII character, since no byte of a longer
//! character is an ASCII byte. Where the JavaScript counts units or looks at a character that
//! may not be ASCII, the function here says so.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::unicode;

/// The byte at a place, or -1 past the end, where `charCodeAt` gives `NaN`. Both compare
/// unequal to every character code, which is all that the rules ask of them.
pub(crate) fn byte(src: &str, pos: usize) -> i32 {
    src.as_bytes().get(pos).map_or(-1, |byte| i32::from(*byte))
}

/// The character that starts at a place, when the place is the start of one.
pub(crate) fn char_at(src: &str, pos: usize) -> Option<char> {
    src.get(pos..)?.chars().next()
}

/// The character that ends at a place.
pub(crate) fn char_before(src: &str, pos: usize) -> Option<char> {
    src.get(..pos)?.chars().next_back()
}

/// `isValidEntityCode`.
pub(crate) fn is_valid_entity_code(code: u32) -> bool {
    !((0xD800..=0xDFFF).contains(&code)
        || (0xFDD0..=0xFDEF).contains(&code)
        || (code & 0xFFFF) == 0xFFFF
        || (code & 0xFFFF) == 0xFFFE
        || code <= 0x08
        || code == 0x0B
        || (0x0E..=0x1F).contains(&code)
        || (0x7F..=0x9F).contains(&code)
        || code > 0x0010_FFFF)
}

/// The text of a named entity such as `&amp;`, written with its `&` and `;`, when HTML has it.
/// The names and their case are those of the HTML standard, as `decodeHTMLStrict` reads them.
pub(crate) fn named_entity(entity: &str) -> Option<&'static str> {
    static NAMES: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
        entities::ENTITIES.iter().filter(|one| one.entity.ends_with(';')).map(|one| (one.entity, one.characters)).collect()
    });
    NAMES.get(entity).copied()
}

/// Where an entity that starts at `&` ends, with its name between `&` and `;`: the pattern
/// `&([a-z#][a-z0-9]{1,31});` with the flag `i`.
fn entity_span(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let first = *bytes.get(start + 1)?;
    if !(first.is_ascii_alphabetic() || first == b'#') {
        return None;
    }
    let mut end = start + 2;
    while end < bytes.len() && end - (start + 2) < 31 && bytes[end].is_ascii_alphanumeric() {
        end += 1;
    }
    // The pattern is greedy and then gives back: the name ends where `;` follows, and that is
    // the first place where the run of letters and digits stops.
    (end > start + 2 && bytes.get(end) == Some(&b';')).then_some(end + 1)
}

/// `replaceEntityPattern`: the text that an entity stands for, or the entity as it was written.
fn replace_entity(whole: &str, out: &mut String) {
    let name = &whole[1..whole.len() - 1];
    let Some(digits) = name.strip_prefix('#') else {
        out.push_str(named_entity(whole).unwrap_or(whole));
        return;
    };
    let (radix, digits) = match digits.strip_prefix(['x', 'X']) {
        Some(hexadecimal) => (16, hexadecimal),
        None => (10, digits),
    };
    if digits.is_empty() || !digits.bytes().all(|digit| char::from(digit).is_digit(radix)) {
        out.push_str(whole);
        return;
    }
    // More digits than a code point needs still fit a number of 64 bits when they start with
    // zeros, and anything larger is past the last code point whatever it is.
    let code = digits.bytes().fold(0_u64, |code, digit| {
        code.saturating_mul(u64::from(radix)).saturating_add(u64::from(char::from(digit).to_digit(radix).unwrap_or(0)))
    });
    let code = u32::try_from(code).unwrap_or(u32::MAX);
    // `DIGITAL_ENTITY_TEST_RE` takes up to eight digits, and markdown-it reads those itself.
    if digits.len() <= 8 {
        match char::from_u32(code).filter(|_| is_valid_entity_code(code)) {
            Some(character) => out.push(character),
            None => out.push_str(whole),
        }
        return;
    }
    // A longer number goes to `decodeHTMLStrict` of the package `entities`, which reads it as
    // a browser does: `replaceCodePoint`.
    const C1: [u32; 32] = [
        8364, 0, 8218, 402, 8222, 8230, 8224, 8225, 710, 8240, 352, 8249, 338, 0, 381, 0, 0, 8216, 8217, 8220, 8221, 8226, 8211, 8212, 732,
        8482, 353, 8250, 339, 0, 382, 376,
    ];
    let replaced = match code {
        0 | 0xD800..=0xDFFF | 0x0011_0000.. => 0xFFFD,
        128..=159 => Some(C1[(code - 128) as usize]).filter(|mapped| *mapped != 0).unwrap_or(code),
        _ => code,
    };
    out.push(char::from_u32(replaced).unwrap_or('\u{fffd}'));
}

/// `unescapeAll`: a backslash before a mark of ASCII is dropped, and an entity becomes its text.
pub(crate) fn unescape_all(text: &str) -> String {
    if !text.contains(['\\', '&']) {
        return text.to_owned();
    }
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut pos = 0;
    while pos < bytes.len() {
        match bytes[pos] {
            b'\\' if bytes.get(pos + 1).is_some_and(|next| is_md_ascii_punct(i32::from(*next))) => {
                out.push_str(&text[last..pos]);
                out.push(char::from(bytes[pos + 1]));
                pos += 2;
                last = pos;
            }
            b'&' => match entity_span(text, pos) {
                Some(end) => {
                    out.push_str(&text[last..pos]);
                    replace_entity(&text[pos..end], &mut out);
                    pos = end;
                    last = pos;
                }
                None => pos += 1,
            },
            _ => pos += 1,
        }
    }
    out.push_str(&text[last..]);
    out
}

/// `escapeHtml`: the four characters that HTML reads as its own.
pub(crate) fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    push_escaped(&mut out, text);
    out
}

/// Writes a text with `escapeHtml` at the end of another.
pub(crate) fn push_escaped(out: &mut String, text: &str) {
    let mut last = 0;
    for (index, byte) in text.bytes().enumerate() {
        let with = match byte {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            _ => continue,
        };
        out.push_str(&text[last..index]);
        out.push_str(with);
        last = index + 1;
    }
    out.push_str(&text[last..]);
}

/// `isSpace`: a space or a tab.
pub(crate) fn is_space(code: i32) -> bool {
    code == 0x09 || code == 0x20
}

/// `isWhiteSpace`, for a character.
pub(crate) fn is_white_space(character: char) -> bool {
    matches!(
        character,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

/// `isPunctCharCode`, for a character: a mark of ASCII, or punctuation or a symbol of Unicode.
pub(crate) fn is_punct_char(character: char) -> bool {
    if character.is_ascii() {
        return is_md_ascii_punct(character as i32);
    }
    unicode::is_p(character) || unicode::is_s(character)
}

/// `isMdAsciiPunct`.
pub(crate) fn is_md_ascii_punct(code: i32) -> bool {
    matches!(code, 0x21..=0x2F | 0x3A..=0x40 | 0x5B..=0x60 | 0x7B..=0x7E)
}

/// `isAsciiTrimmable`.
fn is_ascii_trimmable(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r')
}

/// `asciiTrim`: without the spaces, tabs and line breaks at both ends.
pub(crate) fn ascii_trim(text: &str) -> &str {
    text.trim_matches(is_ascii_trimmable)
}

/// `normalizeReference`: the label of a link as two ways of writing it compare.
pub(crate) fn normalize_reference(label: &str) -> String {
    let trimmed = ascii_trim(label);
    let mut one = String::with_capacity(trimmed.len());
    let mut in_space = false;
    for character in trimmed.chars() {
        if is_ascii_trimmable(character) {
            if !in_space {
                one.push(' ');
            }
            in_space = true;
        } else {
            one.push(character);
            in_space = false;
        }
    }
    one.to_lowercase().to_uppercase()
}

/// What `parseLinkDestination` answers.
#[derive(Debug, Default)]
pub(crate) struct Destination {
    pub ok: bool,
    pub pos: usize,
    pub text: String,
}

/// `parseLinkDestination`: the address of a link, between `<` and `>` or up to a space.
pub(crate) fn parse_link_destination(src: &str, start: usize, max: usize) -> Destination {
    let mut pos = start;
    let mut result = Destination::default();
    if byte(src, pos) == 0x3C {
        pos += 1;
        while pos < max {
            let code = byte(src, pos);
            if code == 0x0A || code == 0x3C {
                return result;
            }
            if code == 0x3E {
                result.pos = pos + 1;
                result.text = unescape_all(&src[start + 1..pos]);
                result.ok = true;
                return result;
            }
            if code == 0x5C && pos + 1 < max {
                pos += 2;
                continue;
            }
            pos += 1;
        }
        return result;
    }
    let mut level = 0;
    while pos < max {
        let code = byte(src, pos);
        if code == 0x20 {
            break;
        }
        if (0..0x20).contains(&code) || code == 0x7F {
            break;
        }
        if code == 0x5C && pos + 1 < max {
            if byte(src, pos + 1) == 0x20 {
                pos += 1;
                continue;
            }
            // The JavaScript steps over two units. A character after the backslash that is
            // longer than one unit is stepped over whole here, which ends at the same place.
            pos += 1 + char_at(src, pos + 1).map_or(1, char::len_utf8);
            continue;
        }
        if code == 0x28 {
            level += 1;
            if level > 32 {
                return result;
            }
        }
        if code == 0x29 {
            if level == 0 {
                break;
            }
            level -= 1;
        }
        pos += 1;
    }
    let pos = pos.min(max);
    if start == pos || level != 0 {
        return result;
    }
    result.text = unescape_all(&src[start..pos]);
    result.pos = pos;
    result.ok = true;
    result
}

/// What `parseLinkTitle` answers, and takes again when the title goes on in another line.
#[derive(Debug, Default, Clone)]
pub(crate) struct Title {
    pub ok: bool,
    pub can_continue: bool,
    pub pos: usize,
    pub text: String,
    pub marker: i32,
}

/// `parseLinkTitle`: the title of a link, between quotes or parentheses.
pub(crate) fn parse_link_title(src: &str, start: usize, max: usize, previous: Option<&Title>) -> Title {
    let mut start = start;
    let mut pos = start;
    let mut state = Title::default();
    if let Some(previous) = previous {
        state.text.clone_from(&previous.text);
        state.marker = previous.marker;
    } else {
        if pos >= max {
            return state;
        }
        let mut marker = byte(src, pos);
        if marker != 0x22 && marker != 0x27 && marker != 0x28 {
            return state;
        }
        start += 1;
        pos += 1;
        if marker == 0x28 {
            marker = 0x29;
        }
        state.marker = marker;
    }
    while pos < max {
        let code = byte(src, pos);
        if code == state.marker {
            state.pos = pos + 1;
            state.text.push_str(&unescape_all(&src[start..pos]));
            state.ok = true;
            return state;
        } else if code == 0x28 && state.marker == 0x29 {
            return state;
        } else if code == 0x5C && pos + 1 < max {
            pos += 1;
        }
        // A character after a backslash that is longer than one byte is stepped over whole.
        pos += char_at(src, pos).map_or(1, char::len_utf8);
    }
    let pos = pos.min(max);
    state.can_continue = true;
    state.text.push_str(&unescape_all(&src[start..pos]));
    state
}
