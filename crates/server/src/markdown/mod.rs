//! Markdown to HTML. Raw HTML is shown as text, never run, so a page cannot carry a script.
//!
//! Ports `apps/server/src/markdown.ts`, and with it the libraries that the TypeScript calls,
//! since the HTML of a page must be the same bytes from both servers:
//!
//! | Here | What it ports |
//! |---|---|
//! | `chain`, `block`, `inline`, `render`, `token`, `common` | markdown-it 15.1.0, as `markdown.ts` sets it up: no raw HTML, addresses as links, tables, strikethrough |
//! | the notes in those files | markdown-it-footnote 4.1.0 |
//! | the formulas in those files | how `@vscode/markdown-it-katex` 1.1.2 finds `$…$` and `$$…$$` |
//! | `linkify`, `mdurl`, `punycode`, `unicode` | linkify-it 6.1.2, mdurl 2.1.0, punycode.js 2.3.1 and the tables of uc.micro 3.0.0 |
//!
//! All are under the MIT license. No crate does this: `docs/server-in-rust.md` says what was
//! compared. The text itself is read here, in Rust. Three things need a library that exists
//! only in JavaScript, and [`Engine`] runs them: the colors of a block of code, the drawing of
//! a formula, and (in `mermaid`) the check of a diagram.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `POST /api/preview`, which draws a text that is being written for whoever asks.
//!
//! `fixtures/markdown/` holds what the Node server answers for a few thousand pages, and
//! `tests/markdown.rs` asks the same of this module.
//!
//! **A page that was drawn is kept** ([`draw_page`]). The HTML of a text depends on the text,
//! on what each `[[link]]` of it finds, and on nothing else, so a drawing is kept under the
//! text with what each of its links found, and given again only to a reader for whom every
//! one of those links finds the same document, with the same path, title and version. It
//! depends on no database and no clock: a link that finds something else, for this reader or
//! since a change, is simply another drawing. `tests/kept.rs` holds this.

mod block;
mod chain;
mod common;
mod inline;
mod linkify;
mod mdurl;
mod punycode;
mod render;
mod token;
mod unicode;

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

use axum::Router;
use axum::extract::State;
use axum::response::Response;
use axum::routing::post;
use lonely_wiki_core::js::{self, Pattern};
use lonely_wiki_core::{Kind, block_kind, diagram_blocks, split_page};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use unicode_normalization::UnicodeNormalization;

use crate::db::Kept;
use crate::db::json_answer;
use crate::engine::Engine;
use crate::errors::Result;
use crate::input::{Input, object, string};
use crate::state::AppState;
use crate::view::View;
use block::Env;
use render::{Renderer, is_mermaid, language};
use token::{Meta, Token};

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new().route("/api/preview", post(preview))
}

#[derive(Deserialize)]
struct Written {
    path: String,
    content: String,
}

/// `POST /api/preview`: a text that is being written, drawn as the page at a path would be,
/// with the links that whoever asks may follow.
async fn preview(State(state): State<AppState>, view: View, input: Input) -> Result<Response> {
    let Written { path, content } = input.read(&object([("path", string()), ("content", string())]))?;
    let finder = view.finder(&path).await?;
    let find = |target: &str| {
        let found = finder.find(target)?;
        Some(Target {
            path: found.path.clone(),
            kind: found.kind.parse().ok()?,
            title: found.title.clone(),
            revision: found.current_revision_id,
        })
    };
    Ok(json_answer(&render_page(&state.part::<Engine>(), &content, &find, None, None).await))
}

/// The document that a `[[link]]` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The path of the document.
    pub path: String,
    /// What the document is.
    pub kind: Kind,
    /// Its title.
    pub title: String,
    /// The number of the version that readers see.
    pub revision: i32,
}

/// A heading of a page, for its table of contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Heading {
    /// From 1 for `#` to 6.
    pub level: u8,
    /// The words of the heading.
    pub text: String,
    /// The anchor of the heading in the page.
    pub id: String,
}

/// Finds the document that the target of a `[[link]]` names, or nothing.
pub type Find<'a> = &'a (dyn Fn(&str) -> Option<Target> + Send + Sync);

/// The words that a page drawn for a reader without scripts needs from whoever draws it: the
/// name of a kind, under a diagram that only a script draws, and the word of the link that
/// saves a file.
#[derive(Clone, Copy)]
pub struct Still<'a> {
    /// The name of a kind of document, in the language of the reader.
    pub kind_name: &'a (dyn Fn(Kind) -> String + Send + Sync),
    /// The word of the link that saves a file.
    pub download: &'a str,
}

impl std::fmt::Debug for Still<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Still").field("download", &self.download).finish_non_exhaustive()
    }
}

/// The text of a page as HTML, with its headings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Page {
    /// The HTML.
    pub html: String,
    /// The headings, in the order of the page.
    pub headings: Vec<Heading>,
}

/// How many UTF-16 units of words [`words_of`] gives when the caller names no number.
pub const MOST_WORDS: usize = 200;

/// The address of a document in the screens.
///
/// ```
/// use lonely_wiki_server::markdown::page_url;
/// assert_eq!(page_url("guides/Olá mundo.md"), "/w/guides/Ol%C3%A1%20mundo.md");
/// ```
#[must_use]
pub fn page_url(path: &str) -> String {
    format!("/w/{}", path.split('/').map(js::encode_uri_component).collect::<Vec<_>>().join("/"))
}

/// The anchor of a heading: its words in small letters without accents, with `-` for what
/// is neither a letter nor a digit.
///
/// ```
/// use lonely_wiki_server::markdown::slug;
/// assert_eq!(slug("Olá, São Paulo!"), "ola-sao-paulo");
/// ```
#[must_use]
pub fn slug(text: &str) -> String {
    static MARKS: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\p{M}", "gu"));
    static OTHER: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"[^\p{L}\p{N}]+", "gu"));
    let apart: String = text.nfd().collect();
    let plain = MARKS.replace_all(&apart, |_| String::new()).to_lowercase();
    let dashed = OTHER.replace_all(&plain, |_| "-".to_owned());
    let dashed = dashed.strip_prefix('-').unwrap_or(&dashed);
    dashed.strip_suffix('-').unwrap_or(dashed).to_owned()
}

/// The Mermaid diagrams written in the text of a page, in their order.
///
/// ```
/// use lonely_wiki_server::markdown::mermaid_of;
/// assert_eq!(mermaid_of("Text\n\n```mermaid\nflowchart LR\n  a --> b\n```\n"), ["flowchart LR\n  a --> b\n"]);
/// ```
#[must_use]
pub fn mermaid_of(content: &str) -> Vec<String> {
    let tokens = chain::parse(&split_page(content).body, &mut Env::default());
    tokens.into_iter().filter(is_mermaid).map(|token| token.content).collect()
}

/// The start of the text of a page in plain words, for a description: what its paragraphs,
/// headings, lists and tables say, without code, formulas and what is embedded. A first
/// heading that is the title is left out, since the title is said beside it. `most` is how
/// many UTF-16 units the words may be, [`MOST_WORDS`] in the TypeScript when it is not named.
///
/// ```
/// use lonely_wiki_server::markdown::{MOST_WORDS, words_of};
/// let words = words_of("# Clearing\n\nThe bank sends **files**.", &|_| None, "Clearing", MOST_WORDS);
/// assert_eq!(words, "The bank sends files.");
/// ```
#[must_use]
pub fn words_of(content: &str, find: Find<'_>, title: &str, most: usize) -> String {
    let tokens = chain::parse(&split_page(content).body, &mut Env::default());
    let mut said = String::new();
    let mut said_units = 0;
    for (index, token) in tokens.iter().enumerate() {
        if token.kind != "inline" || said_units > most + 40 {
            continue;
        }
        let mut words = String::new();
        for child in token.children.as_deref().unwrap_or_default() {
            match child.kind {
                "text" | "code_inline" | "image" => words.push_str(&child.content),
                "softbreak" | "hardbreak" => words.push(' '),
                "wikilink" => {
                    if let Meta::Wikilink { target, label, embed, .. } = &child.meta
                        && !embed
                    {
                        match (label == target).then(|| find(target)).flatten() {
                            Some(found) => words.push_str(&found.title),
                            None => words.push_str(label),
                        }
                    }
                }
                _ => {}
            }
        }
        let first = index.checked_sub(1).map(|before| &tokens[before]);
        if first.is_some_and(|first| first.kind == "heading_open" && first.tag == "h1") && said.is_empty() && js::trim(&words) == title {
            continue;
        }
        said.push_str(&words);
        said.push(' ');
        said_units += js::len16(&words) + 1;
    }
    let said = squeeze_spaces(&said);
    if js::len16(&said) <= most {
        return said;
    }
    // The words are cut at the last space before the limit, and what ends a sentence there
    // is dropped before the mark that says the text goes on.
    let cut = js::start16(&said, most + 1);
    let end = cut.rfind(' ').map_or(1, |space| js::len16(&cut[..space]).max(1));
    let kept = js::start16(&cut, end);
    format!("{}…", kept.trim_end_matches(|character| js::is_space(character) || ".,;:!?".contains(character)))
}

/// `text.replace(/\s+/g, " ").trim()`.
fn squeeze_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_space = false;
    for character in text.chars() {
        if js::is_space(character) {
            if !in_space {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(character);
            in_space = false;
        }
    }
    js::trim(&out).to_owned()
}

/// The text of a page as HTML. `id` names this text among others on the same screen, a
/// comment under a page for one, so that the anchors of its notes are its own. With `still`,
/// the text is whole without a script: each embed and each diagram carries what stands for it.
///
/// A block of code named by a kind of diagram is a diagram of the page: an empty place with
/// its kind, its text and its number among the diagrams of the page, where the screens draw
/// it. A text with an `id`, such as a comment, draws only the Mermaid diagrams, as before.
///
/// The colors of the code and the formulas come from the [`Engine`], which this waits for
/// without holding a thread of the server. The answer is the one of the TypeScript, byte for
/// byte. It is [`draw_page`], which keeps what it drew.
pub async fn render_page(engine: &Engine, content: &str, find: Find<'_>, id: Option<&str>, still: Option<Still<'_>>) -> Page {
    draw_page(engine, content, find, id, still).await.page.clone()
}

/// A page that was drawn, with what the drawing asked of whoever asked for it. The page is
/// right for another reader exactly when the same questions get the same answers.
#[derive(Debug)]
pub struct Drawn {
    page: Page,
    /// Each target of a `[[link]]` that the drawing looked for, and what it found.
    targets: Vec<(String, Option<Target>)>,
    /// Each kind whose name the drawing asked, and the name it got.
    kinds: Vec<(Kind, String)>,
    /// The page as the highlights read it, made the first time it is asked.
    text: OnceLock<String>,
}

impl Drawn {
    /// The HTML and the headings.
    #[must_use]
    pub fn page(&self) -> &Page {
        &self.page
    }

    /// The text of the page without its tags, where a highlight and a comment find their
    /// words: [`crate::highlights::text_of`] of the HTML, read once and kept with the page.
    #[must_use]
    pub fn text(&self) -> &str {
        self.text.get_or_init(|| crate::highlights::text_of(&self.page.html))
    }

    /// Whether whoever asks now would be drawn the same page: every link finds what it found.
    fn holds(&self, find: Find<'_>, still: Option<&Still<'_>>) -> bool {
        self.targets.iter().all(|(target, found)| find(target) == *found)
            && self.kinds.iter().all(|(kind, name)| still.is_some_and(|still| (still.kind_name)(*kind) == *name))
    }

    /// About what the drawing holds: the HTML, and the text of the highlights, which is no
    /// longer than the HTML and is counted from the start so that the store never grows after.
    fn bytes(&self) -> usize {
        let targets: usize = self
            .targets
            .iter()
            .map(|(target, found)| 64 + target.len() + found.as_ref().map_or(0, |found| found.path.len() + found.title.len()))
            .sum();
        let headings: usize = self.page.headings.iter().map(|heading| 56 + heading.text.len() + heading.id.len()).sum();
        let kinds: usize = self.kinds.iter().map(|(_, name)| 32 + name.len()).sum();
        2 * self.page.html.len() + targets + headings + kinds + 96
    }
}

/// The most that the drawn pages hold together: 32 MiB, the ones read longest ago leaving first.
/// A drawing of more than a quarter of that is not kept.
const MOST_DRAWN: usize = 32 * 1024 * 1024;

/// How many drawings of one text are kept: readers with different rights, and a wiki before
/// and after a change, find different documents behind the same links.
const WAYS: usize = 4;

/// The drawings, by the fingerprint of their text. It is one store for the whole program: a
/// drawing depends on no database, so two wikis in one program may share it.
static DRAWINGS: LazyLock<Kept<[u8; 32], Ways>> = LazyLock::new(|| Kept::new(MOST_DRAWN));

/// The drawings of one text, the newest first.
type Ways = Arc<Vec<Arc<Drawn>>>;

/// How many bytes the drawn pages hold now, and of how many texts.
#[must_use]
pub fn drawn_size() -> (usize, usize) {
    DRAWINGS.size()
}

/// The fingerprint of everything that a drawing is made from, but what its links find: the
/// text, the name of the text on its screen, and the words of a page without scripts.
fn fingerprint(content: &str, id: Option<&str>, still: Option<&Still<'_>>) -> [u8; 32] {
    let mut hash = Sha256::new();
    // Each part with its length, so that two lists of parts never join into the same bytes.
    let mut part = |bytes: &[u8]| {
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    };
    part(content.as_bytes());
    part(id.unwrap_or_default().as_bytes());
    part(&[u8::from(id.is_some()), u8::from(still.is_some())]);
    part(still.map_or("", |still| still.download).as_bytes());
    hash.finalize().into()
}

/// [`render_page`], kept: the page as it was drawn before for the same text, when every link
/// of it finds for `find` what it found then, and a new drawing otherwise.
///
/// A drawing is not kept when the interpreter may have stopped at a limit while it colored a
/// block of code or drew a formula: the [`Engine`] tries those again after a while, and a
/// page kept here would not. The text of such a page is drawn at each request, as before.
pub async fn draw_page(engine: &Engine, content: &str, find: Find<'_>, id: Option<&str>, still: Option<Still<'_>>) -> Arc<Drawn> {
    let key = fingerprint(content, id, still.as_ref());
    let ways = DRAWINGS.get(&key);
    if let Some(drawn) = ways.as_ref().and_then(|ways| ways.iter().find(|drawn| drawn.holds(find, still.as_ref()))) {
        return Arc::clone(drawn);
    }
    // What the drawing asks is written down as it asks.
    let targets: Mutex<Vec<(String, Option<Target>)>> = Mutex::new(Vec::new());
    let kinds: Mutex<Vec<(Kind, String)>> = Mutex::new(Vec::new());
    let finding = |target: &str| {
        let found = find(target);
        let mut targets = targets.lock().unwrap_or_else(PoisonError::into_inner);
        if !targets.iter().any(|(asked, _)| asked == target) {
            targets.push((target.to_owned(), found.clone()));
        }
        found
    };
    let naming = |kind: Kind| {
        let name = still.as_ref().map(|still| (still.kind_name)(kind)).unwrap_or_default();
        let mut kinds = kinds.lock().unwrap_or_else(PoisonError::into_inner);
        if !kinds.iter().any(|(asked, _)| *asked == kind) {
            kinds.push((kind, name.clone()));
        }
        name
    };
    let watched = still.as_ref().map(|still| Still { kind_name: &naming, download: still.download });
    let (page, settled) = draw_new(engine, content, &finding, id, watched).await;
    let drawn = Arc::new(Drawn {
        page,
        targets: targets.into_inner().unwrap_or_else(PoisonError::into_inner),
        kinds: kinds.into_inner().unwrap_or_else(PoisonError::into_inner),
        text: OnceLock::new(),
    });
    if settled {
        // The newest first, and the oldest of more than a few leaves.
        let mut all = vec![Arc::clone(&drawn)];
        all.extend(ways.iter().flat_map(|ways| ways.iter()).take(WAYS - 1).cloned());
        let bytes = all.iter().map(|drawn| drawn.bytes()).sum();
        DRAWINGS.put(key, Arc::new(all), bytes);
    }
    drawn
}

/// Draws a page, and says whether the drawing is the one that this text always gets: false
/// when the interpreter may have stopped at a limit.
async fn draw_new(engine: &Engine, content: &str, find: Find<'_>, id: Option<&str>, still: Option<Still<'_>>) -> (Page, bool) {
    let body = split_page(content).body;
    let mut tokens = chain::parse(&body, &mut Env::default());
    // An empty name is no name, as in the TypeScript.
    let id = id.filter(|id| !id.is_empty());
    // A text with a name is not the page of the screen, and draws no diagram but Mermaid's.
    if id.is_none() {
        diagrams(content, &body, &mut tokens);
    }
    let mut headings = Vec::new();
    let mut used: HashMap<String, usize> = HashMap::new();
    for index in 0..tokens.len() {
        if tokens[index].kind != "heading_open" {
            continue;
        }
        let children = tokens.get(index + 1).and_then(|next| next.children.as_deref()).unwrap_or_default();
        let text: String = children
            .iter()
            .map(|child| match &child.meta {
                Meta::Wikilink { label, .. } if child.kind == "wikilink" => label.as_str(),
                _ => child.content.as_str(),
            })
            .collect();
        let base = Some(slug(&text)).filter(|base| !base.is_empty()).unwrap_or_else(|| "section".to_owned());
        let count = used.entry(base.clone()).or_insert(0);
        // A heading that repeats takes a number after its anchor.
        let anchor = if *count == 0 { base } else { format!("{base}-{count}") };
        *count += 1;
        let token = &mut tokens[index];
        token.attr_set("id", anchor.clone());
        let level = token.tag.as_bytes().get(1).map_or(1, |digit| digit - b'0');
        headings.push(Heading { level, text, id: anchor });
    }
    let settled = draw(engine, &mut tokens).await;
    let renderer = Renderer { find, still: still.as_ref(), doc_id: id };
    (Page { html: renderer.render(&tokens), headings }, settled)
}

/// What the [`Engine`] writes as the title of a formula that it did not draw because a limit
/// was hit. KaTeX never writes it. `tests/kept.rs` fails if the engine changes its words.
const NOT_DRAWN: &str = "title=\"This formula is too large to draw.\"";

/// Whether a formula is the drawing of KaTeX, and not what stands for it after a limit.
fn is_drawn(formula: &str) -> bool {
    !formula.contains(NOT_DRAWN)
}

/// Marks the blocks of code that are diagrams of the page, each with its kind and its number
/// among the diagrams of the page. The rule is the one of the core, `diagram_blocks`, which
/// the screens use too: a block is a diagram when both the rule and the parser of the page
/// find it on the same line, so the number that the screens read here names the same block
/// in the text. A block of the parser that the rule does not find stays code, and a Mermaid
/// diagram is written as before, with or without a number.
fn diagrams(content: &str, body: &str, tokens: &mut [Token]) {
    // No fence, no diagram: most pages are not read again.
    if !content.contains("```") && !content.contains("~~~") {
        return;
    }
    let blocks = diagram_blocks(content);
    if blocks.iter().all(|block| block.kind == Kind::Mermaid) {
        return;
    }
    // The parser reads the page after its properties, so its first line is not the first of the text.
    let before = &content.as_bytes()[..content.len() - body.len()];
    let above = (0..before.len()).filter(|at| before[*at] == b'\n' || (before[*at] == b'\r' && before.get(at + 1) != Some(&b'\n'))).count();
    // The tokens and the blocks are both in the order of the text, so one pass reads both: a
    // page holds as many blocks as its size allows, and looking each one up from the start
    // would cost the square of that number.
    let mut block = 0;
    for token in tokens.iter_mut().filter(|token| token.kind == "fence" && token.level == 0) {
        let Some(kind) = block_kind(&token.info).filter(|kind| *kind != Kind::Mermaid) else { continue };
        let line = token.line + above;
        while blocks.get(block).is_some_and(|before| before.line < line) {
            block += 1;
        }
        if blocks.get(block).is_some_and(|found| found.line == line && found.kind == kind) {
            token.meta = Meta::Diagram { kind, block };
        }
    }
}

/// Asks the interpreter for what the renderer of JavaScript asks its libraries while it
/// writes: the colors of each block of code and the drawing of each formula. They are kept on
/// the tokens, so that the renderer writes without waiting.
///
/// False when an answer may be the plain one that the engine gives after a limit: a formula
/// with the title of one that was not drawn, and a block of code that names a language and
/// came back without colors. The second is also what a language that highlight.js does not
/// know gets, and the engine does not say which it was.
async fn draw(engine: &Engine, tokens: &mut [Token]) -> bool {
    let mut settled = true;
    for token in tokens {
        match token.kind {
            // A diagram is drawn by the screens, and its text is not code to color.
            "fence" if !is_mermaid(token) && !matches!(token.meta, Meta::Diagram { .. }) => {
                // A block that names no language is not colored, and nothing is asked.
                let language = language(token);
                if !language.is_empty() {
                    let colors = engine.color(&token.content, &language).await;
                    settled &= !colors.is_empty() || token.content.is_empty();
                    token.drawn = Some(colors);
                }
            }
            "math_block" => {
                let formula = engine.formula(&token.content, true).await;
                settled &= is_drawn(&formula);
                token.drawn = Some(formula);
            }
            "inline" => {
                for child in token.children.as_deref_mut().unwrap_or_default() {
                    let block = match child.kind {
                        "math_inline" => false,
                        "math_block" => true,
                        _ => continue,
                    };
                    let formula = engine.formula(&child.content, block).await;
                    settled &= is_drawn(&formula);
                    child.drawn = Some(formula);
                }
            }
            _ => {}
        }
    }
    settled
}
