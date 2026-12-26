//! A person named in a comment with `@` and their name. The names of the people of the wiki
//! have spaces, so a mention is the longest name that fits after the `@`, whatever its case.
//!
//! `notices` asks [`mentioned`] who a comment names, and the address that lists the comments
//! marks them with [`mark_mentions`].
//!
//! A place in a text is counted as JavaScript counts it, in UTF-16 code units. A mention is
//! found in the text in lower case, and the text as it was written is cut where the mention is
//! written: the two texts are not as long, since the letter `İ` is one unit as written and two
//! in lower case, so each place found is counted again in the text as written ([`Written`]).
//!
//! It has no address of its own.

use std::sync::LazyLock;

use axum::Router;
use lonely_wiki_core::js::{Pattern, len16, slice16};

use crate::state::AppState;

/// The addresses of this module: none.
pub fn routes() -> Router<AppState> {
    Router::new()
}

static WORD: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"[\p{L}\p{N}]", "u"));
/// What is in a span of code.
static CODE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(`+)[\s\S]*?\1", "g"));

/// Whether a character is a letter or a digit, as `/[\p{L}\p{N}]/u` tests one UTF-16 code
/// unit. A character outside the first plane is two units, and half of it is no letter.
fn is_word(character: char) -> bool {
    character.len_utf16() == 1 && WORD.test(character.encode_utf8(&mut [0; 4]))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Where the characters of a text in lower case are in the text as it was written.
struct Written {
    /// For each character as written, in order: the byte at which its lower case starts, and
    /// the UTF-16 code unit at which the character starts. Empty for a text of ASCII, where
    /// the two are the same number.
    starts: Vec<(usize, usize)>,
    /// How long the text as written is, in UTF-16 code units.
    units: usize,
}

impl Written {
    /// Reads a text once. The lower case of a text is as long as the lower cases of its
    /// characters one after the other: the one letter that the text around it changes, the
    /// last sigma of a word, is as long in both of its lower cases.
    fn of(text: &str) -> Self {
        if text.is_ascii() {
            return Self { starts: Vec::new(), units: text.len() };
        }
        let mut starts = Vec::with_capacity(text.len());
        let (mut byte, mut unit) = (0, 0);
        for character in text.chars() {
            starts.push((byte, unit));
            byte += character.to_lowercase().map(char::len_utf8).sum::<usize>();
            unit += character.len_utf16();
        }
        Self { starts, units: unit }
    }

    /// The place as written, in UTF-16 code units, of a byte of the text in lower case. A byte
    /// inside the lower case of a character, which only `İ` has, is the end of that character.
    fn at(&self, byte: usize) -> usize {
        if self.starts.is_empty() {
            return byte.min(self.units);
        }
        let next = self.starts.partition_point(|(low, _)| *low < byte);
        self.starts.get(next).map_or(self.units, |(_, unit)| *unit)
    }
}

/// Where a mention is in a text as it was written, in UTF-16 code units, with which of the names it is.
struct Place {
    start: usize,
    end: usize,
    name: usize,
}

/// Where each mention is in a text, with which of the names it is.
fn places<S: AsRef<str>>(text: &str, names: &[S]) -> Vec<Place> {
    // The longest name first. Two names as long stay in the order of the list.
    let mut order: Vec<(String, usize, usize)> = names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let low = name.as_ref().to_lowercase();
            let length = len16(&low);
            (low, length, index)
        })
        .filter(|(low, ..)| !low.is_empty())
        .collect();
    order.sort_by_key(|(_, length, _)| std::cmp::Reverse(*length));
    let low = text.to_lowercase();
    let written = Written::of(text);
    let mut found = Vec::new();
    for (at, _) in low.match_indices('@') {
        // `mail@example.com` names nobody.
        if low[..at].chars().next_back().is_some_and(|before| is_word(before) || matches!(before, '.' | '_' | '@' | '-')) {
            continue;
        }
        let rest = &low[at + 1..];
        let hit = order
            .iter()
            .find(|(name, ..)| rest.strip_prefix(name.as_str()).is_some_and(|after| !after.chars().next().is_some_and(is_word)));
        if let Some((name, _, index)) = hit {
            found.push(Place { start: written.at(at), end: written.at(at + 1 + name.len()), name: *index });
        }
    }
    found
}

/// The people that a text names, each once, in the order of the text. `name` gives the name
/// of a person.
///
/// ```
/// use lonely_wiki_server::mentions::mentioned;
/// let people = ["Ana", "Ana Lima"];
/// assert_eq!(mentioned("@ana lima, see this", &people, |name| name), [&"Ana Lima"]);
/// // What is in a span of code, and the address of an email, name nobody.
/// assert!(mentioned("`@Ana` and mail@ana.com", &people, |name| name).is_empty());
/// ```
#[must_use]
pub fn mentioned<'p, T>(text: &str, people: &'p [T], name: impl Fn(&T) -> &str) -> Vec<&'p T> {
    // What is in a span of code is shown as it is written, and names nobody.
    let outside = CODE.replace_all(text, |code| " ".repeat(len16(code.whole())));
    let names: Vec<&str> = people.iter().map(name).collect();
    let mut seen: Vec<usize> = Vec::new();
    for Place { name, .. } in places(&outside, &names) {
        if !seen.contains(&name) {
            seen.push(name);
        }
    }
    seen.into_iter().filter_map(|index| people.get(index)).collect()
}

/// Whether a part of HTML is the tag that opens or closes a link or code: `Some(true)` when
/// it closes one. What `/^<(\/?)(a|code|pre)\b/i` finds.
fn code_or_link(tag: &str) -> Option<bool> {
    let rest = tag.strip_prefix('<')?;
    let (closes, rest) = rest.strip_prefix('/').map_or((false, rest), |rest| (true, rest));
    ["a", "code", "pre"]
        .iter()
        .any(|name| {
            rest.get(..name.len()).is_some_and(|start| start.eq_ignore_ascii_case(name))
                && !rest[name.len()..].chars().next().is_some_and(|after| after.is_ascii_alphanumeric() || after == '_')
        })
        .then_some(closes)
}

/// The parts of HTML, a text and then a tag in turns, as `html.split(/(<[^>]*>)/)` gives them.
fn parts(html: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = html;
    while let Some((start, end)) = rest.find('<').and_then(|start| rest[start..].find('>').map(|length| (start, start + length + 1))) {
        found.push(&rest[..start]);
        found.push(&rest[start..end]);
        rest = &rest[end..];
    }
    found.push(rest);
    found
}

/// Mark each mention in the HTML of a comment, outside code and outside a link.
///
/// ```
/// use lonely_wiki_server::mentions::mark_mentions;
/// let html = "<p>@Ana Lima: see <code>@Ana</code>.</p>";
/// assert_eq!(mark_mentions(html, &["Ana", "Ana Lima"]), "<p><span class=\"mention\">@Ana Lima</span>: see <code>@Ana</code>.</p>");
/// ```
#[must_use]
pub fn mark_mentions<S: AsRef<str>>(html: &str, names: &[S]) -> String {
    let escaped: Vec<String> = names.iter().map(|name| escape(name.as_ref())).collect();
    let mut inside: usize = 0;
    let mut marked = String::with_capacity(html.len());
    for part in parts(html) {
        if part.starts_with('<') {
            match code_or_link(part) {
                Some(true) => inside = inside.saturating_sub(1),
                Some(false) => inside += 1,
                None => {}
            }
            marked.push_str(part);
            continue;
        }
        if inside > 0 || !part.contains('@') {
            marked.push_str(part);
            continue;
        }
        let mut from = 0;
        for Place { start, end, .. } in places(part, &escaped) {
            marked.push_str(&slice16(part, from, start));
            marked.push_str("<span class=\"mention\">");
            marked.push_str(&slice16(part, start, end));
            marked.push_str("</span>");
            from = end;
        }
        marked.push_str(&slice16(part, from, usize::MAX));
    }
    marked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_a_place_of_the_lower_case_in_the_text_as_written() {
        // ASCII: the same number, and the end for what is past it.
        let written = Written::of("@Ana");
        assert_eq!((written.at(0), written.at(4), written.at(9)), (0, 4, 4));
        // `İ` is 2 bytes and 1 unit as written, 3 bytes and 2 units in lower case. `𝒜` is 4
        // bytes and 2 units in both, and the Kelvin sign is 3 bytes as written and 1 in lower case.
        let text = "İ@𝒜K é";
        let low = text.to_lowercase();
        assert_eq!(low, "i\u{307}@𝒜k é");
        let written = Written::of(text);
        for (found, unit) in [("i", 0), ("@", 1), ("𝒜", 2), ("k", 4), (" ", 5), ("é", 6)] {
            assert_eq!(written.at(low.find(found).unwrap()), unit, "{found}");
        }
        assert_eq!(written.at(low.len()), 7);
        // Inside the lower case of `İ`, before its dot: the end of the letter.
        assert_eq!(written.at(1), 1);
        // The last sigma of a word is another letter in lower case, and as long.
        assert_eq!("ΟΣ Σ".to_lowercase(), "ος σ");
        let written = Written::of("ΟΣ Σé");
        assert_eq!(written.at("ος σ".len()), 4);
    }
}
