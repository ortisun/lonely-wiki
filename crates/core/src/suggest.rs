//! What a page could gain while it is written, found in its text alone: the words that name
//! another document and are not a link yet, and the places that a reader would stumble on.
//! No model reads the text: each finding is a rule that a person can check. Ports
//! `packages/core/src/suggest.ts`, which runs in the browser at every pause of the person who
//! writes. Every place is counted in UTF-16 code units, as the browser counts.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::js::{Pattern, Places, len16, slice16, trim, trim_start};
use crate::kinds::Kind;
use crate::links::{Resolvable, Resolver, fold, parse_wiki_link};
use crate::review::FRONT_MATTER;

/// A document as the suggestions know it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    /// The path of the document.
    pub path: String,
    /// Its title.
    pub title: String,
    /// Its kind.
    pub kind: Kind,
}

/// Words of the text that name a document, and the link that would replace them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mention {
    /// Where the words start.
    pub from: usize,
    /// Where the words end.
    pub to: usize,
    /// The words, as the page writes them.
    pub words: String,
    /// The path of the document that they name.
    pub path: String,
    /// The title of that document.
    pub title: String,
    /// The link that would replace the words.
    pub link: String,
}

/// What a piece of advice is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AdviceKind {
    /// Another document has the title of this page, so two pages hold one subject.
    SameTitle,
    /// The page has sections and no words before the first.
    NoOpening,
    /// A sentence of more than [`MOST_SENTENCE`] words.
    LongSentence,
    /// A paragraph of more than [`MOST_PARAGRAPH`] words.
    LongParagraph,
    /// A word written twice in a row.
    RepeatedWord,
    /// `TODO`, `TBD`, `FIXME` or `???` left in the text.
    LeftForLater,
    /// A heading two levels below the one before it.
    HeadingSkips,
    /// A picture with no description for who cannot see it.
    PictureWithoutWords,
    /// A link to a document that nobody wrote.
    NamesNothing,
}

/// A place of the text that could be better, and the words that show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Advice {
    /// What the advice is about.
    pub kind: AdviceKind,
    /// Where the place starts.
    pub from: usize,
    /// Where the place ends.
    pub to: usize,
    /// The words that show it.
    pub words: String,
    /// The other document, when the advice is about one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
}

/// A name shorter than this is too often a common word.
const LEAST_NAME: usize = 4;
/// More words than this, and a reader loses the start of the sentence before its end.
pub const MOST_SENTENCE: usize = 40;
/// More words than this, and a paragraph is a wall that nobody scans.
pub const MOST_PARAGRAPH: usize = 150;

/// What stands in the place of text that is not prose: not a space, so two words around it do
/// not become neighbors. One for each UTF-16 code unit, so that every place stays where it is.
fn gone(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        if character == '\n' {
            out.push('\n');
        } else {
            out.extend(std::iter::repeat_n('\0', character.len_utf16()));
        }
    }
    out
}

static FENCED: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new(r"^( {0,3})(`{3,}|~{3,})[^\n]*\n[\s\S]*?(?:^ {0,3}\2[`~]*[ \t]*$|$(?![\s\S]))", "gm"));
static INLINE_CODE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(`+)(?!`)[\s\S]*?[^`]\1(?!`)", "g"));
static NOT_PROSE: LazyLock<[Pattern; 8]> = LazyLock::new(|| {
    [
        // A note at the foot cites a work in the words of its authors: they are not the words of the page.
        Pattern::new(r"^\[\^[^\]\n]+\]:[^\n]*", "gm"),
        Pattern::new(r"\[\^[^\]\n]+\]", "g"),
        Pattern::new(r"\$\$[\s\S]*?\$\$", "g"),
        Pattern::new(r"\$[^$\n]+\$", "g"),
        Pattern::new(r"!?\[\[[^[\]\n]+\]\]", "g"),
        Pattern::new(r"!?\[[^\]\n]*\]\([^)\n]*\)", "g"),
        Pattern::new(r"<[^>\n]+>", "g"),
        Pattern::new(r"\b(?:https?:\/\/|www\.)\S+", "g"),
    ]
});
static HEADING_LINE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^ {0,3}#{1,6}[ \t][^\n]*", "gm"));
static WIKI_LINK: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"!?\[\[([^[\]\n]+)\]\]", "g"));
static LETTER: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\p{L}", "u"));
static WORD_CHARACTER: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"[\p{L}\p{N}_]", "u"));
static MARKDOWN_END: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\.md$", "i"));
static WORD: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\p{L}[\p{L}\p{N}'’-]*", "gu"));
static TITLE_LINE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^title:[ \t]*(.+?)[ \t]*$", "m"));
static QUOTED_LINE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r#"^(["'])(.*)\1$"#, ""));
static FIRST_HEADING: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^#[ \t]+(.+?)[ \t]*#*$", "m"));
static HEADINGS: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^ {0,3}(#{1,6})[ \t]+[^\n]*", "gm"));
static BLOCK: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"[^\n]+(?:\n[^\n]+)*", "g"));
static LISTED: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\s*(?:[-*+]|\d+[.)]|\||>)\s?", "m"));
static LISTED_LINE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\s*(?:[-*+]|\d+[.)]|\||>| {2,})", ""));
static SENTENCE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"[^.!?]+(?:[.!?]+(?=\s|$)|$)|[.!?]+", "g"));
static REPEATED: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(?<![\p{L}\p{N}])(\p{L}{2,})[ \t]+\1(?![\p{L}\p{N}])", "giu"));
static LEFT: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\b(?:TODO|TBD|FIXME)\b|\?{3,}", "g"));
static PICTURE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"!\[\s*\]\([^)\n]*\)", "g"));

/// The text with its properties and its code struck out, where `[[x]]` is an example and not
/// a link.
fn without_code(content: &str) -> String {
    let text = FRONT_MATTER.replace_first(content, |found| gone(found.whole()));
    let text = FENCED.replace_all(&text, |found| gone(found.whole())).into_owned();
    INLINE_CODE.replace_all(&text, |found| gone(found.whole())).into_owned()
}

/// The text with everything that is not prose struck out, each character in its place: the
/// properties, code, formulas, links, pictures, addresses, tags of HTML and the notes at the
/// foot. With `headings`, the headings too.
fn prose(content: &str, headings: bool) -> String {
    let mut text = without_code(content);
    for pattern in NOT_PROSE.iter() {
        text = pattern.replace_all(&text, |found| gone(found.whole())).into_owned();
    }
    if headings {
        text = HEADING_LINE.replace_all(&text, |found| gone(found.whole())).into_owned();
    }
    text
}

/// Whether a character is of a word. JavaScript looks at one UTF-16 code unit, so a character
/// outside the first plane is never one.
fn is_word(character: Option<char>) -> bool {
    character.is_some_and(|character| character.len_utf16() == 1 && WORD_CHARACTER.test(character.encode_utf8(&mut [0; 4])))
}

/// A text without accents and in lower case, with the place of each of its code units in the
/// original.
fn folded(text: &str) -> (String, Vec<usize>) {
    let mut out = String::with_capacity(text.len());
    let mut at = Vec::with_capacity(text.len() + 1);
    let mut place = 0;
    for character in text.chars() {
        if character.len_utf16() == 2 {
            // JavaScript folds each half alone, which changes nothing.
            out.push(character);
            at.extend([place, place + 1]);
        } else {
            for one in fold(character.encode_utf8(&mut [0; 4])).chars() {
                out.push(one);
                at.extend(std::iter::repeat_n(place, one.len_utf16()));
            }
        }
        place += character.len_utf16();
    }
    at.push(place);
    (out, at)
}

fn name_of_path(path: &str) -> String {
    let name = path.rfind('/').map_or(path, |slash| &path[slash + 1..]);
    MARKDOWN_END.replace_first(name, |_| String::new()).into_owned()
}

fn is_template(path: &str) -> bool {
    fold(path).starts_with("templates/")
}

fn resolver_of(documents: &[Named]) -> Resolver {
    let documents: Vec<Resolvable> = documents
        .iter()
        .enumerate()
        .map(|(id, one)| Resolvable { id: i32::try_from(id).unwrap_or(i32::MAX), path: one.path.clone(), title: one.title.clone() })
        .collect();
    Resolver::new(&documents, &[])
}

/// The words of a page that name another document and are not a link: the first place of
/// each document, the longest name first. A document that the page already links to is left,
/// since the first mention is the one that carries the link. So are a name that two documents
/// have, a template, a name of fewer than four letters, and the page itself.
///
/// ```
/// use lonely_wiki_core::{Kind, Named, mentions};
/// let documents = [Named { path: "payments/Chargeback.md".into(), title: "Chargeback".into(), kind: Kind::Page }];
/// let found = mentions("A chargeback returns the money.", &documents, "notes.md");
/// assert_eq!((found[0].from, found[0].to), (2, 12));
/// assert_eq!(found[0].link, "[[Chargeback|chargeback]]");
/// ```
#[must_use]
pub fn mentions(content: &str, documents: &[Named], path: &str) -> Vec<Mention> {
    let resolver = resolver_of(documents);
    let resolve = |target: &str| resolver.resolve(target, path).and_then(|id| usize::try_from(id).ok());
    let own = fold(path);
    let no_code = without_code(content);
    let linked: Vec<usize> = WIKI_LINK
        .all(&no_code)
        .iter()
        .filter_map(|found| resolve(&parse_wiki_link(found.group(1)).map(|link| link.target).unwrap_or_default()))
        .collect();

    // Every name that finds one document, and only it.
    let mut names: Vec<(String, usize)> = Vec::new();
    for (id, one) in documents.iter().enumerate() {
        if fold(&one.path) == own || is_template(&one.path) || linked.contains(&id) {
            continue;
        }
        let file = name_of_path(&one.path);
        let candidates = if file == one.title { vec![one.title.as_str()] } else { vec![one.title.as_str(), file.as_str()] };
        for name in candidates {
            let folded = fold(name);
            let key = trim(&folded);
            if len16(key) >= LEAST_NAME && LETTER.test(key) && resolve(name) == Some(id) {
                names.push((key.to_owned(), id));
            }
        }
    }
    names.sort_by_key(|(name, _)| std::cmp::Reverse(len16(name)));

    let (text, at) = folded(&prose(content, true));
    let places = Places::of(&text);
    let mut taken: Vec<(usize, usize)> = Vec::new();
    let mut found: Vec<(usize, Mention)> = Vec::new();
    for (name, id) in &names {
        if found.iter().any(|(one, _)| one == id) {
            continue;
        }
        let mut from_byte = 0;
        while let Some(start_byte) = text[from_byte..].find(name.as_str()).map(|start| from_byte + start) {
            let end_byte = start_byte + name.len();
            from_byte = start_byte + text[start_byte..].chars().next().map_or(1, char::len_utf8);
            let (start, end) = (places.at(start_byte), places.at(end_byte));
            let before = text[..start_byte].chars().next_back();
            let after = text[end_byte..].chars().next();
            if is_word(before) || is_word(after) || taken.iter().any(|(from, to)| start < *to && end > *from) {
                continue;
            }
            let (from, to) = (at[start], at[end]);
            let words = slice16(content, from, to);
            let document = &documents[*id];
            let file = name_of_path(&document.path);
            // The shortest target that finds the document: its title, else the name of its file, else its path.
            let candidates = [document.title.as_str(), file.as_str()];
            let named = candidates
                .iter()
                .find(|candidate| fold(candidate) == *name && resolve(candidate) == Some(*id))
                .or_else(|| candidates.iter().find(|candidate| resolve(candidate) == Some(*id)))
                .map_or(document.path.as_str(), |candidate| *candidate);
            let link = if words == named { format!("[[{named}]]") } else { format!("[[{named}|{words}]]") };
            found.push((*id, Mention { from, to, words, path: document.path.clone(), title: document.title.clone(), link }));
            taken.push((start, end));
            break;
        }
    }
    let mut found: Vec<Mention> = found.into_iter().map(|(_, mention)| mention).collect();
    found.sort_by_key(|mention| mention.from);
    found
}

fn count(text: &str) -> usize {
    WORD.all(text).len()
}

fn start(text: &str, most: usize) -> String {
    let words = WORD.all(text);
    if words.len() > most {
        format!("{}…", words.iter().take(most).map(|word| word.whole()).collect::<Vec<_>>().join(" "))
    } else {
        trim(text).to_owned()
    }
}

/// The title that a page gives itself: in its properties, else its first heading.
fn title_of(content: &str) -> String {
    let properties = FRONT_MATTER.first(content).map(|found| found.group(1)).unwrap_or_default();
    let named = TITLE_LINE.first(properties).map(|found| {
        let value = found.group(1);
        trim(QUOTED_LINE.first(value).map_or(value, |quoted| quoted.group(2))).to_owned()
    });
    match named {
        Some(named) if !named.is_empty() => named,
        _ => {
            let prose = prose(content, false);
            FIRST_HEADING.first(&prose).map(|found| trim(found.group(1)).to_owned()).unwrap_or_default()
        }
    }
}

/// The places of a page that a reader would stumble on, in the order of the text. Each one is
/// a rule with a number or a fact behind it, never a taste. [`AdviceKind`] lists them.
///
/// ```
/// use lonely_wiki_core::{AdviceKind, advice};
/// let found = advice("This is is left for later: TODO.", &[], "notes.md");
/// assert_eq!(found[0].kind, AdviceKind::RepeatedWord);
/// assert_eq!((found[0].from, found[0].to, found[0].words.as_str()), (5, 10, "is is"));
/// assert_eq!(found[1].kind, AdviceKind::LeftForLater);
/// ```
#[must_use]
pub fn advice(content: &str, documents: &[Named], path: &str) -> Vec<Advice> {
    let mut found: Vec<Advice> = Vec::new();
    let mut add = |kind: AdviceKind, from: usize, to: usize, words: &str, other: Option<&str>| {
        found.push(Advice { kind, from, to, words: words.to_owned(), other: other.map(str::to_owned) });
    };
    let own = fold(path);
    let title = title_of(content);
    if !title.is_empty() {
        let same = fold(&title);
        let twin = documents
            .iter()
            .find(|one| fold(&one.path) != own && !is_template(&one.path) && one.kind == Kind::Page && fold(&one.title) == same);
        if let Some(twin) = twin {
            add(AdviceKind::SameTitle, 0, 0, &title, Some(&twin.path));
        }
    }

    let kept = prose(content, false);
    let text = prose(content, true);
    let kept_places = Places::of(&kept);
    let places = Places::of(&text);

    // Headings: an opening before the first section, and no level skipped.
    struct Heading<'t> {
        level: usize,
        from: usize,
        words: &'t str,
    }
    let headings: Vec<Heading<'_>> = HEADINGS
        .all(&kept)
        .iter()
        .map(|found| Heading { level: found.group(1).len(), from: kept_places.at(found.start()), words: trim(found.whole()) })
        .collect();
    let sections: Vec<&Heading<'_>> = headings.iter().filter(|heading| heading.level == 2).collect();
    if let Some(first) = sections.first()
        && sections.len() >= 2
        && count(&slice16(&text, 0, first.from)) == 0
    {
        add(AdviceKind::NoOpening, first.from, first.from + len16(first.words), first.words, None);
    }
    for pair in headings.windows(2) {
        if pair[1].level > pair[0].level + 1 {
            add(AdviceKind::HeadingSkips, pair[1].from, pair[1].from + len16(pair[1].words), pair[1].words, None);
        }
    }

    // Paragraphs and their sentences. A list, a table and a quotation are scanned by their shape.
    for block in BLOCK.all(&text) {
        let paragraph = block.whole();
        if LISTED.test(paragraph) && paragraph.split('\n').all(|line| LISTED_LINE.test(line)) {
            continue;
        }
        let from = places.at(block.start());
        if count(paragraph) > MOST_PARAGRAPH {
            add(AdviceKind::LongParagraph, from, from + len16(paragraph), &start(paragraph, 6), None);
        }
        for sentence in SENTENCE.all(paragraph) {
            let said = sentence.whole();
            if count(said) > MOST_SENTENCE {
                let lead = len16(said) - len16(trim_start(said));
                let at = from + len16(&paragraph[..sentence.start()]);
                add(AdviceKind::LongSentence, at + lead, at + len16(said), &start(said, 6), None);
            }
        }
    }

    for found in REPEATED.all(&text) {
        let from = places.at(found.start());
        add(AdviceKind::RepeatedWord, from, from + len16(found.whole()), found.whole(), None);
    }
    for found in LEFT.all(&text) {
        let from = places.at(found.start());
        add(AdviceKind::LeftForLater, from, from + len16(found.whole()), found.whole(), None);
    }

    // A picture and a link are not prose, so they are read in the text without code.
    let no_code = without_code(content);
    let code_places = Places::of(&no_code);
    for found in PICTURE.all(&no_code) {
        let from = code_places.at(found.start());
        add(AdviceKind::PictureWithoutWords, from, from + len16(found.whole()), found.whole(), None);
    }
    let resolver = resolver_of(documents);
    for found in WIKI_LINK.all(&no_code) {
        let Some(link) = parse_wiki_link(found.group(1)) else { continue };
        if !link.target.is_empty() && resolver.resolve(&link.target, path).is_none() {
            let from = code_places.at(found.start());
            add(AdviceKind::NamesNothing, from, from + len16(found.whole()), &link.target, None);
        }
    }
    found.sort_by_key(|advice| advice.from);
    found
}

/// The paragraph where the cursor is, without the properties of the page: what the person
/// writes now. With the cursor between two paragraphs, the one before it; with the cursor in
/// the properties, the first.
///
/// ```
/// use lonely_wiki_core::paragraph_at;
/// let page = "---\ntitle: Fees\n---\nFirst.\n\nSecond.\n";
/// assert_eq!(paragraph_at(page, 0), "First.");
/// assert_eq!(paragraph_at(page, 30), "Second.");
/// ```
#[must_use]
pub fn paragraph_at(content: &str, cursor: usize) -> String {
    let top_bytes = FRONT_MATTER.first(content).map_or(0, |found| found.end());
    let top = len16(&content[..top_bytes]);
    let body = &content[top_bytes..];
    let at = cursor.min(len16(content)).saturating_sub(top);
    let places = Places::of(body);
    let mut last = "";
    for block in BLOCK.all(body) {
        let from = places.at(block.start());
        if from > at {
            return if last.is_empty() { block.whole() } else { last }.to_owned();
        }
        last = block.whole();
        if at <= from + len16(last) {
            return last.to_owned();
        }
    }
    last.to_owned()
}
