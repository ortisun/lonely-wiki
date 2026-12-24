//! A passage of a text, kept by its own words and by the words around it, so that it is found
//! again after the text around it changes. It is the text quote selector of the Web Annotation
//! model of the W3C: no position is kept, since a position is wrong after the first edit.
//! Ports `packages/core/src/passages.ts`.
//!
//! Every place here is counted in UTF-16 code units, since the places go to the browser, which
//! counts so ([`crate::js`]).

use std::collections::BTreeSet;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::js::Pattern;

/// A passage, by its words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Passage {
    /// The words of the passage.
    pub quote: String,
    /// The words just before it, which tell it from the same words elsewhere.
    pub prefix: String,
    /// The words just after it.
    pub suffix: String,
}

/// A stretch of a text, from `start` up to `end`, which is not included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stretch {
    /// Where it starts, in UTF-16 code units.
    pub start: usize,
    /// Where it ends, in UTF-16 code units.
    pub end: usize,
}

/// A passage and where it is in the text it was taken from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    /// The words of the passage and the words around it.
    #[serde(flatten)]
    pub passage: Passage,
    /// Where the words are.
    #[serde(flatten)]
    pub stretch: Stretch,
}

/// The longest passage that is kept, in characters.
pub const MOST_QUOTE: usize = 2000;
const AROUND: usize = 32;

static WHITE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\s+", "g"));

/// A text as passages see it: every run of white space is one space.
///
/// ```
/// use lonely_wiki_core::squeeze;
/// assert_eq!(squeeze("One  retry.\n\nNo more."), "One retry. No more.");
/// ```
#[must_use]
pub fn squeeze(text: &str) -> String {
    WHITE.replace_all(text, |_| " ".to_owned()).into_owned()
}

/// The units that places count: bytes for a text of ASCII, where a byte is a unit, and UTF-16
/// code units otherwise.
enum Units {
    Bytes,
    Wide(Vec<u16>),
}

impl Units {
    fn of(text: &str) -> Self {
        if text.is_ascii() { Self::Bytes } else { Self::Wide(text.encode_utf16().collect()) }
    }

    fn len(&self, text: &str) -> usize {
        match self {
            Self::Bytes => text.len(),
            Self::Wide(units) => units.len(),
        }
    }

    fn is_space(&self, text: &str, at: usize) -> bool {
        match self {
            Self::Bytes => text.as_bytes().get(at) == Some(&b' '),
            Self::Wide(units) => units.get(at) == Some(&0x20),
        }
    }

    fn slice(&self, text: &str, start: usize, end: usize) -> String {
        let end = end.min(self.len(text));
        let start = start.min(end);
        match self {
            Self::Bytes => text[start..end].to_owned(),
            Self::Wide(units) => String::from_utf16_lossy(&units[start..end]),
        }
    }
}

/// The passage between two places of a squeezed text, without the spaces at its ends, and where
/// it is. Nothing when only spaces are between them.
///
/// ```
/// use lonely_wiki_core::passage_at;
/// let found = passage_at("One retry, by the acquirer.", 4, 9).unwrap();
/// assert_eq!(found.passage.quote, "retry");
/// assert_eq!(found.passage.prefix, "One ");
/// assert_eq!(found.passage.suffix, ", by the acquirer.");
/// assert_eq!((found.stretch.start, found.stretch.end), (4, 9));
/// ```
#[must_use]
pub fn passage_at(text: &str, mut start: usize, mut end: usize) -> Option<Placed> {
    let units = Units::of(text);
    while start < end && units.is_space(text, start) {
        start += 1;
    }
    while end > start && units.is_space(text, end - 1) {
        end -= 1;
    }
    if end <= start {
        return None;
    }
    Some(Placed {
        passage: Passage {
            quote: units.slice(text, start, end),
            prefix: units.slice(text, start.saturating_sub(AROUND), start),
            suffix: units.slice(text, end, end.saturating_add(AROUND)),
        },
        stretch: Stretch { start, end },
    })
}

/// Where a passage is in a squeezed text, or nothing when its words are not there any more.
/// When the words are there more than once, the place whose surroundings fit best wins.
///
/// ```
/// use lonely_wiki_core::{Passage, Stretch, locate};
/// let text = "The acquirer retries once. Later the acquirer retries once more.";
/// let passage = Passage { quote: "acquirer retries once".into(), prefix: "Later the ".into(), suffix: " more".into() };
/// assert_eq!(locate(text, &passage), Some(Stretch { start: 37, end: 58 }));
/// ```
#[must_use]
pub fn locate(text: &str, passage: &Passage) -> Option<Stretch> {
    if passage.quote.is_empty() {
        return None;
    }
    if text.is_ascii() {
        return best(text.as_bytes(), passage.quote.as_bytes(), passage.prefix.as_bytes(), passage.suffix.as_bytes());
    }
    let wide = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
    best(&wide(text), &wide(&passage.quote), &wide(&passage.prefix), &wide(&passage.suffix))
}

fn best<T: PartialEq>(text: &[T], quote: &[T], prefix: &[T], suffix: &[T]) -> Option<Stretch> {
    let mut found: Option<(usize, usize)> = None;
    if quote.len() > text.len() {
        return None;
    }
    for at in 0..=text.len() - quote.len() {
        if text[at..at + quote.len()] != *quote {
            continue;
        }
        let before = &text[at.saturating_sub(prefix.len())..at];
        let after = &text[at + quote.len()..(at + quote.len() + suffix.len()).min(text.len())];
        let score = before.iter().rev().zip(prefix.iter().rev()).take_while(|(one, other)| one == other).count();
        let ahead = after.iter().zip(suffix.iter()).take_while(|(one, other)| one == other).count();
        if found.is_none_or(|(_, fit)| score + ahead > fit) {
            found = Some((at, score + ahead));
        }
    }
    found.map(|(start, _)| Stretch { start, end: start + quote.len() })
}

/// A stretch that someone marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marked {
    /// The number of the person.
    pub person: i32,
    /// Where the mark starts.
    pub start: usize,
    /// Where the mark ends.
    pub end: usize,
}

/// A stretch that enough people marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Popular {
    /// Where it starts.
    pub start: usize,
    /// Where it ends.
    pub end: usize,
    /// The most people that marked a part of it.
    pub people: usize,
}

/// The stretches that at least `least` different people marked, each with the most people that
/// marked a part of it. A stretch shorter than three characters is two marks that only touch.
///
/// ```
/// use lonely_wiki_core::{Marked, Popular, popular};
/// let marks = [Marked { person: 1, start: 0, end: 10 }, Marked { person: 2, start: 4, end: 14 }];
/// assert_eq!(popular(&marks, 2), [Popular { start: 4, end: 10, people: 2 }]);
/// ```
#[must_use]
pub fn popular(marks: &[Marked], least: usize) -> Vec<Popular> {
    let cuts: Vec<usize> = marks.iter().flat_map(|mark| [mark.start, mark.end]).collect::<BTreeSet<_>>().into_iter().collect();
    let mut found: Vec<Popular> = Vec::new();
    for pair in cuts.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let people = marks.iter().filter(|one| one.start <= start && one.end >= end).map(|one| one.person).collect::<BTreeSet<_>>().len();
        if people < least {
            continue;
        }
        match found.last_mut() {
            Some(last) if last.end == start => {
                last.end = end;
                last.people = last.people.max(people);
            }
            _ => found.push(Popular { start, end, people }),
        }
    }
    found.retain(|one| one.end - one.start >= 3);
    found
}
