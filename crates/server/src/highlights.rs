//! What a person highlights in the text of a page, as in a reader of books. A highlight and its
//! note are for the person alone. What everyone sees is only how many people highlighted the
//! same words, once they are enough, and never who.
//!
//! Ports `apps/server/src/highlights.ts`, and its four addresses of `apps/server/src/app.ts`:
//!
//! | Address | Who | What |
//! |---|---|---|
//! | `GET /api/highlights?path=` | a person who signed in | The highlights of that person in a page, and the passages that enough people highlighted, each with how many. |
//! | `GET /api/highlights` | a person who signed in | The highlights of that person in the whole wiki, the document highlighted last first. |
//! | `POST /api/highlights` | a person who signed in | Highlights a passage of a page, with a note or without one. |
//! | `POST /api/highlights/{id}` | the author of the highlight | Writes its note again. |
//! | `DELETE /api/highlights/{id}` | the author of the highlight | Removes it. |
//!
//! **What keeps a highlight private.** Every statement that reads or changes a highlight names
//! the person who asks, so the highlight of another person answers as one that does not
//! exist. An agent and a visitor of a public wiki have none and are refused. The page is read
//! through the view of who asks, so a folder that is closed to them answers as a page that
//! nobody wrote, and their highlights there leave the list of the whole wiki. What everyone
//! gets is a passage and a number: the statement that counts reads no note, and the answer has
//! no name and no number of a person.
//!
//! A passage is kept by its words and by the words around it, and is found again in the text
//! of the page as it is now ([`lonely_wiki_core::locate`]). The places are counted in UTF-16
//! units, as the screens count them.
//!
//! [`Highlights::shared`] is what the tools for agents say of a page. That address belongs to
//! `mcp`.
//!
//! Its tests: `crates/server/tests/highlights.rs`, which is
//! `apps/server/test/highlights.test.ts`, and the cases of `fixtures/server/highlights.json`.

use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, RawQuery, State};
use axum::response::Response;
use axum::routing::{get, post};
use lonely_wiki_core::js::{len16, trim};
use lonely_wiki_core::{MOST_QUOTE, Marked, Passage, Placed, locate, passage_at, popular, squeeze};
use serde::ser::SerializeStruct as _;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Value, json};
use tokio_postgres::Row;

use crate::auth::query;
use crate::auth::{User, number};
use crate::db::json_answer;
use crate::db::{Db, Moment, Queries};
use crate::engine::Engine;
use crate::errors::{Error, Result};
use crate::input::{Input, object, string};
use crate::markdown::{Target, draw_page};
use crate::principals::{Kind, Principal};
use crate::state::AppState;
use crate::view::{Finder, View};

/// The most UTF-16 units of the note of a highlight.
pub const MOST_NOTE: usize = 2000;
/// The most highlights that a person keeps in one page.
pub const MOST_ON_A_PAGE: usize = 500;

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new().route("/api/highlights", get(list).post(add)).route("/api/highlights/{id}", post(set_note).delete(remove))
}

/// The highlights of this server, with the number of people that its installation asks for.
#[must_use]
pub fn of(state: &AppState) -> Highlights {
    Highlights { db: state.db().clone(), least: least_of(state.config().popular), engine: state.part::<Engine>() }
}

async fn list(State(state): State<AppState>, view: View, RawQuery(raw): RawQuery) -> Result<Response> {
    let highlights = of(&state);
    Ok(match query(raw.as_deref(), "path") {
        None => json_answer(&highlights.all(&view).await?),
        Some(path) => json_answer(&highlights.of(&view, &path).await?),
    })
}

async fn add(State(state): State<AppState>, view: View, input: Input) -> Result<Response> {
    let input: New = input.read(&object([
        ("quote", string().max(20_000)),
        ("prefix", string().max(200).optional()),
        ("suffix", string().max(200).optional()),
        ("path", string()),
        ("note", string().optional()),
    ]))?;
    Ok(json_answer(&json!({ "id": of(&state).add(&view, &input).await? })))
}

#[derive(Deserialize)]
struct Note {
    note: String,
}

async fn set_note(State(state): State<AppState>, User(user): User, Path(id): Path<String>, input: Input) -> Result<Response> {
    let Note { note } = input.read(&object([("note", string())]))?;
    of(&state).note(&user, number(&id)?, &note).await?;
    Ok(json_answer(&json!({})))
}

async fn remove(State(state): State<AppState>, User(user): User, Path(id): Path<String>) -> Result<Response> {
    of(&state).remove(&user, number(&id)?).await?;
    Ok(json_answer(&json!({})))
}

/// A highlight of the person who asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Highlight {
    /// The number of the highlight.
    pub id: i32,
    /// The words that were highlighted.
    pub quote: String,
    /// The words just before them.
    pub prefix: String,
    /// The words just after them.
    pub suffix: String,
    /// What the person wrote about the passage, or the empty text.
    pub note: String,
    /// When it was made, as `toISOString` writes it.
    pub created_at: String,
    /// Whether the words are still in the page.
    pub found: bool,
}

/// A passage that enough people highlighted. It has no name and no note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Underlined {
    /// The words that they all highlighted.
    pub quote: String,
    /// The words just before them.
    pub prefix: String,
    /// The words just after them.
    pub suffix: String,
    /// The most people that highlighted a part of it.
    pub people: usize,
}

/// What a person sees highlighted in a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Highlighted {
    /// The highlights of the person, in the order of the page, and then the ones whose words
    /// left it.
    pub mine: Vec<Highlight>,
    /// The passages that at least `least` people highlighted, each with how many.
    pub popular: Vec<Underlined>,
    /// How many people make a passage one that everyone sees underlined.
    pub least: usize,
    /// Whether the document is a page. A diagram has no text to highlight.
    page: bool,
}

impl Serialize for Highlighted {
    /// The keys in the order of the TypeScript, which is not the same for a page and for a
    /// document that is not one.
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut answer = serializer.serialize_struct("Highlighted", 3)?;
        answer.serialize_field("mine", &self.mine)?;
        if self.page {
            answer.serialize_field("least", &self.least)?;
            answer.serialize_field("popular", &self.popular)?;
        } else {
            answer.serialize_field("popular", &self.popular)?;
            answer.serialize_field("least", &self.least)?;
        }
        answer.end()
    }
}

/// A passage of a page that enough people highlighted, as an agent is told it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SharedPassage {
    /// The words.
    pub quote: String,
    /// The most people that highlighted a part of it.
    pub readers: usize,
}

/// What an agent is told of the highlights of a page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shared {
    /// The path of the document.
    pub path: String,
    /// How many people make a passage one that is told.
    pub at_least: usize,
    /// The passages, in the order of the page.
    pub passages: Vec<SharedPassage>,
}

/// A highlight of a person in the list of the whole wiki.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Kept {
    /// The number of the highlight.
    pub id: i32,
    /// The words that were highlighted.
    pub quote: String,
    /// What the person wrote about them, or the empty text.
    pub note: String,
    /// When it was made, as `toISOString` writes it.
    pub created_at: String,
}

/// The highlights of a person in one document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InDocument {
    /// The path of the document.
    pub path: String,
    /// Its title.
    pub title: String,
    /// The highlights, the oldest first.
    pub highlights: Vec<Kept>,
}

/// The words that a reader chose, and the words around them when the same words are in the
/// page more than once.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Chosen {
    /// The words.
    pub quote: String,
    /// The words just before them.
    pub prefix: Option<String>,
    /// The words just after them.
    pub suffix: Option<String>,
}

/// A highlight to make.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct New {
    /// The page.
    pub path: String,
    /// The words, and the words around them.
    #[serde(flatten)]
    pub passage: Chosen,
    /// What the person writes about them.
    pub note: Option<String>,
}

/// A number as `toLocaleString("en")` writes it: `2,000`.
pub(crate) fn english(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The character of a name of HTML that a page of the wiki writes, among the six that are
/// read. `constructor` is here because the TypeScript looks the name up in an object of
/// JavaScript, and every object has a member of that name: the answer is what JavaScript
/// writes for it.
fn named(name: &str) -> Option<&'static str> {
    Some(match name.to_ascii_lowercase().as_str() {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        "constructor" => "function Object() { [native code] }",
        _ => return None,
    })
}

/// The number of `&#65;` or `&#x41;`, or more than any character has when it is too long to
/// count.
fn code_of(digits: &str, radix: u32) -> u32 {
    digits.chars().try_fold(0_u32, |code, digit| code.checked_mul(radix)?.checked_add(digit.to_digit(radix)?)).unwrap_or(u32::MAX)
}

/// The text of some HTML that the wiki drew, as a reader sees it: without the marks, with each
/// run of white space as one space. The screens read the same text from the page they show, so
/// a passage chosen there is found here.
///
/// ```
/// use lonely_wiki_server::highlights::text_of;
/// assert_eq!(text_of("<p>Fees &amp; <em>taxes</em></p>"), "Fees & taxes");
/// ```
#[must_use]
pub fn text_of(html: &str) -> String {
    // `/<[^>]*>/g`: from each `<` to the next `>`. A `<` with no `>` after it stays.
    let mut bare = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        let Some(close) = rest[open..].find('>') else { break };
        bare.push_str(&rest[..open]);
        rest = &rest[open + close + 1..];
    }
    bare.push_str(rest);

    // `/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi`.
    let mut plain = String::with_capacity(bare.len());
    // The first half of a character of two units, written as a number of its own. JavaScript
    // joins it with the second half when that comes next.
    let mut half: Option<u32> = None;
    let mut rest = bare.as_str();
    while let Some(at) = rest.find('&') {
        if at > 0 {
            if half.take().is_some() {
                plain.push('\u{fffd}');
            }
            plain.push_str(&rest[..at]);
        }
        let after = &rest[at + 1..];
        let digits = |text: &str, radix: u32| text.bytes().take_while(|byte| char::from(*byte).is_digit(radix)).count();
        // The name, and what it says: a number of a character, or one of the names.
        let read: Option<(usize, std::result::Result<u32, &str>)> = if let Some(number) = after.strip_prefix('#') {
            let sixteen = number.strip_prefix(['x', 'X']).map(|hex| (hex, digits(hex, 16))).filter(|(_, count)| *count > 0);
            match sixteen {
                Some((hex, count)) if hex[count..].starts_with(';') => Some((count + 2, Ok(code_of(&hex[..count], 16)))),
                _ => {
                    let count = digits(number, 10);
                    (count > 0 && number[count..].starts_with(';')).then(|| (count + 1, Ok(code_of(&number[..count], 10))))
                }
            }
        } else {
            let count = after.bytes().take_while(u8::is_ascii_alphabetic).count();
            (count > 0 && after[count..].starts_with(';')).then(|| (count, Err(&after[..count])))
        };
        let Some((length, said)) = read else {
            if half.take().is_some() {
                plain.push('\u{fffd}');
            }
            plain.push('&');
            rest = after;
            continue;
        };
        let whole = &rest[at..at + 1 + length + 1];
        match said {
            Ok(code @ 0xD800..=0xDBFF) => {
                if half.replace(code).is_some() {
                    plain.push('\u{fffd}');
                }
            }
            Ok(code @ 0xDC00..=0xDFFF) => {
                let joined = half.take().and_then(|first| char::from_u32(0x10000 + ((first - 0xD800) << 10) + (code - 0xDC00)));
                plain.push(joined.unwrap_or('\u{fffd}'));
            }
            other => {
                if half.take().is_some() {
                    plain.push('\u{fffd}');
                }
                match other {
                    Ok(code) => match char::from_u32(code).filter(|_| code > 0) {
                        Some(character) => plain.push(character),
                        None => plain.push_str(whole),
                    },
                    Err(name) => plain.push_str(named(name).unwrap_or(whole)),
                }
            }
        }
        rest = &rest[at + 1 + length + 1..];
    }
    if half.is_some() {
        plain.push('\u{fffd}');
    }
    plain.push_str(rest);
    trim(&squeeze(&plain)).to_owned()
}

/// The document that a `[[link]]` names, as [`draw_page`] asks for it, among those that
/// the reader of a finder may see.
#[must_use]
pub fn target_of(finder: &Finder, target: &str) -> Option<Target> {
    let found = finder.find(target)?;
    Some(Target {
        path: found.path.clone(),
        kind: found.kind.parse().ok()?,
        title: found.title.clone(),
        revision: found.current_revision_id,
    })
}

/// The number of a document that a view read.
pub(crate) fn id_of(document: &Value) -> Result<i32> {
    document["id"].as_i64().and_then(|id| i32::try_from(id).ok()).ok_or_else(|| Error::internal("A document has no number."))
}

/// The text of a page that the reader of a view may read, and its document.
///
/// # Errors
/// 404 when the reader does not read the document, 400 when it is not a page.
pub async fn page_text(engine: &Engine, view: &View, path: &str) -> Result<(Value, String)> {
    let document = view.read(path).await?;
    if document["kind"] != "page" {
        let at = document["path"].as_str().unwrap_or_default();
        return Err(Error::wiki(400, format!("Only the text of a page is highlighted, and `{at}` is not a page.")));
    }
    let text = text_of_page(engine, view, &document).await?;
    Ok((document, text))
}

/// The text of a page that [`View::read`] gave to the reader of a view, as the reader is drawn it.
async fn text_of_page(engine: &Engine, view: &View, document: &Value) -> Result<String> {
    let finder = view.finder(document["path"].as_str().unwrap_or_default()).await?;
    // The page as it is drawn for this reader, and its text, both kept from the last time.
    let drawn = draw_page(engine, document["content"].as_str().unwrap_or_default(), &|target| target_of(&finder, target), None, None).await;
    Ok(drawn.text().to_owned())
}

/// Where the words that a reader chose are in the text of a page, with the words around them.
///
/// ```
/// use lonely_wiki_server::highlights::{Chosen, passage_in};
/// let chosen = Chosen { quote: " by  the acquirer ".to_owned(), prefix: None, suffix: None };
/// let found = passage_in("One retry, by the acquirer.", "Retries.md", &chosen).unwrap();
/// assert_eq!(found.passage.quote, "by the acquirer");
/// assert_eq!((found.stretch.start, found.stretch.end), (11, 26));
/// ```
///
/// # Errors
/// 400 when the passage is empty or too long, or when its words are not in the text.
pub fn passage_in(text: &str, path: &str, input: &Chosen) -> Result<Placed> {
    let squeezed = squeeze(&input.quote);
    let quote = trim(&squeezed);
    if quote.is_empty() {
        return Err(Error::wiki(400, "Select the words to highlight."));
    }
    if len16(quote) > MOST_QUOTE {
        return Err(Error::wiki(400, format!("A passage has up to {} characters.", english(MOST_QUOTE))));
    }
    let around = |words: &Option<String>| squeeze(words.as_deref().unwrap_or_default());
    let passage = Passage { quote: quote.to_owned(), prefix: around(&input.prefix), suffix: around(&input.suffix) };
    locate(text, &passage)
        .and_then(|at| passage_at(text, at.start, at.end))
        .ok_or_else(|| Error::wiki(400, format!("These words are not in the text of `{path}`. The page may have changed: open it again.")))
}

fn person(user: &Principal) -> Result<()> {
    if user.is_visitor() || user.kind != Kind::Person {
        return Err(Error::wiki(403, "Only a person who signed in highlights."));
    }
    Ok(())
}

fn check_note(input: &str) -> Result<&str> {
    let note = trim(input);
    if len16(note) > MOST_NOTE {
        return Err(Error::wiki(400, format!("A note has up to {} characters.", english(MOST_NOTE))));
    }
    Ok(note)
}

/// `Math.max(2, Math.floor(least) || 3)`: with one, the highlights of each person would be
/// shown to all.
fn least_of(least: u32) -> usize {
    if least == 0 { 3 } else { usize::try_from(least).unwrap_or(usize::MAX).max(2) }
}

fn passage_of(row: &Row) -> Result<Passage> {
    Ok(Passage { quote: row.try_get("quote")?, prefix: row.try_get("prefix")?, suffix: row.try_get("suffix")? })
}

/// The marks of the people with access on the text of a page, for [`popular`].
fn marks(text: &str, rows: &[Row]) -> Result<Vec<Marked>> {
    let mut marks = Vec::new();
    for row in rows {
        if let Some(at) = locate(text, &passage_of(row)?) {
            marks.push(Marked { person: row.try_get("principal_id")?, start: at.start, end: at.end });
        }
    }
    Ok(marks)
}

/// What people highlight: `Highlights` of the TypeScript.
#[derive(Debug, Clone)]
pub struct Highlights {
    db: Db,
    least: usize,
    engine: Arc<Engine>,
}

impl Highlights {
    /// The highlights of a database. `least` is how many people make a passage one that
    /// everyone sees underlined: never fewer than two, and three when it is zero.
    #[must_use]
    pub fn new(db: Db, least: u32) -> Self {
        Self { db, least: least_of(least), engine: Engine::shared() }
    }

    /// The highlights of the reader in a page, and what enough people highlighted in it.
    ///
    /// # Errors
    /// 403 for an agent and for a visitor, and 404 when the reader does not read the document.
    pub async fn of(&self, view: &View, path: &str) -> Result<Highlighted> {
        person(view.user())?;
        // A diagram has no text to highlight, and its screen asks all the same.
        let document = view.read(path).await?;
        if document["kind"] != "page" {
            return Ok(Highlighted { mine: Vec::new(), popular: Vec::new(), least: self.least, page: false });
        }
        let text = text_of_page(&self.engine, view, &document).await?;
        let rows = self
            .db
            .query(
                "select h.id, h.principal_id, h.quote, h.prefix, h.suffix, h.note, h.created_at from highlights h join principals p on p.id = h.principal_id
       where h.document_id = $1 and p.revoked_at is null order by h.id",
                &[&id_of(&document)?],
            )
            .await?;
        let mut mine = Vec::new();
        let mut all = Vec::with_capacity(rows.len());
        for row in &rows {
            let passage = passage_of(row)?;
            let at = locate(&text, &passage);
            let principal: i32 = row.try_get("principal_id")?;
            if let Some(at) = at {
                all.push(Marked { person: principal, start: at.start, end: at.end });
            }
            if principal == view.user().id {
                let Passage { quote, prefix, suffix } = passage;
                let highlight = Highlight {
                    id: row.try_get("id")?,
                    quote,
                    prefix,
                    suffix,
                    note: row.try_get("note")?,
                    created_at: row.try_get::<_, Moment>("created_at")?.iso(),
                    found: at.is_some(),
                };
                mine.push((at.map_or(usize::MAX, |at| at.start), highlight));
            }
        }
        // In the order of the page, and the ones whose words left it last, the oldest first.
        mine.sort_by_key(|(start, highlight)| (*start, highlight.id));
        let underlined = popular(&all, self.least)
            .into_iter()
            .filter_map(|one| {
                let Passage { quote, prefix, suffix } = passage_at(&text, one.start, one.end)?.passage;
                Some(Underlined { quote, prefix, suffix, people: one.people })
            })
            .collect();
        Ok(Highlighted {
            mine: mine.into_iter().map(|(_, highlight)| highlight).collect(),
            popular: underlined,
            least: self.least,
            page: true,
        })
    }

    /// The passages of a page that enough people highlighted, each with how many: what an agent
    /// is told, since it has no highlights of its own. Nothing of who highlighted, and no note.
    ///
    /// # Errors
    /// 404 when the reader does not read the document.
    pub async fn shared(&self, view: &View, path: &str) -> Result<Shared> {
        let document = view.read(path).await?;
        let at = document["path"].as_str().unwrap_or_default().to_owned();
        // Only the text of a page is highlighted. A diagram has none, and says so with an empty list.
        if document["kind"] != "page" {
            return Ok(Shared { path: at, at_least: self.least, passages: Vec::new() });
        }
        let finder = view.finder(&at).await?;
        let content = document["content"].as_str().unwrap_or_default();
        let drawn = draw_page(&self.engine, content, &|target| target_of(&finder, target), None, None).await;
        let text = drawn.text();
        let rows = self
            .db
            .query(
                "select h.principal_id, h.quote, h.prefix, h.suffix from highlights h join principals p on p.id = h.principal_id
       where h.document_id = $1 and p.revoked_at is null order by h.id",
                &[&id_of(&document)?],
            )
            .await?;
        let passages = popular(&marks(text, &rows)?, self.least)
            .into_iter()
            .filter_map(|one| Some(SharedPassage { quote: passage_at(text, one.start, one.end)?.passage.quote, readers: one.people }))
            .collect();
        Ok(Shared { path: at, at_least: self.least, passages })
    }

    /// The highlights of the reader in the whole wiki, the document highlighted last first.
    ///
    /// # Errors
    /// 403 for an agent and for a visitor.
    pub async fn all(&self, view: &View) -> Result<Vec<InDocument>> {
        person(view.user())?;
        let rows = self
            .db
            .query(
                "select h.id, d.path, d.title, h.quote, h.note, h.created_at from highlights h join documents d on d.id = h.document_id
       where h.principal_id = $1 and not d.deleted order by h.id",
                &[&view.user().id],
            )
            .await?;
        // Each document with the number of its last highlight, in the order of its first one.
        let mut documents: Vec<(i32, InDocument)> = Vec::new();
        for row in &rows {
            let path: String = row.try_get("path")?;
            if !view.sees(&path) {
                continue;
            }
            let highlight = Kept {
                id: row.try_get("id")?,
                quote: row.try_get("quote")?,
                note: row.try_get("note")?,
                created_at: row.try_get::<_, Moment>("created_at")?.iso(),
            };
            let place = match documents.iter().position(|(_, document)| document.path == path) {
                Some(place) => place,
                None => {
                    documents.push((0, InDocument { path, title: row.try_get("title")?, highlights: Vec::new() }));
                    documents.len() - 1
                }
            };
            let (last, document) = &mut documents[place];
            *last = highlight.id;
            document.highlights.push(highlight);
        }
        documents.sort_by_key(|(last, _)| std::cmp::Reverse(*last));
        Ok(documents.into_iter().map(|(_, document)| document).collect())
    }

    /// Highlight a passage of a page, with a note or without one. A highlight that overlaps
    /// others of the same person becomes one with them, and keeps every note. Answers the
    /// number of the highlight.
    ///
    /// # Errors
    /// 403 for an agent and for a visitor, 404 when the reader does not read the document,
    /// 400 when it is not a page, when the words are not in it and when the note is too long,
    /// and 409 when the page was deleted or holds 500 highlights of the person.
    pub async fn add(&self, view: &View, input: &New) -> Result<i32> {
        person(view.user())?;
        let note = check_note(input.note.as_deref().unwrap_or_default())?;
        let (document, text) = page_text(&self.engine, view, &input.path).await?;
        let path = document["path"].as_str().unwrap_or_default();
        if document["deleted"] == true {
            return Err(Error::wiki(409, format!("`{path}` was deleted.")));
        }
        let chosen = passage_in(&text, path, &input.passage)?.stretch;
        let (document, user) = (id_of(&document)?, view.user().id);
        let tx = self.db.begin().await?;
        let own = tx
            .query(
                "select id, quote, prefix, suffix, note from highlights where document_id = $1 and principal_id = $2 order by id",
                &[&document, &user],
            )
            .await?;
        if own.len() >= MOST_ON_A_PAGE {
            return Err(Error::wiki(409, format!("A person keeps up to {MOST_ON_A_PAGE} highlights in one page. Remove some first.")));
        }
        let (mut start, mut end) = (chosen.start, chosen.end);
        let mut joined: Vec<i32> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        for one in &own {
            // What touches the words that were chosen now, not what touches what they grew to.
            if let Some(at) = locate(&text, &passage_of(one)?).filter(|at| at.start <= chosen.end && at.end >= chosen.start) {
                (start, end) = (start.min(at.start), end.max(at.end));
                joined.push(one.try_get("id")?);
                notes.push(one.try_get("note")?);
            }
        }
        let Some(Placed { passage, .. }) = passage_at(&text, start, end) else {
            return Err(Error::wiki(400, "Select the words to highlight."));
        };
        tx.execute("delete from highlights where id = any($1::int[])", &[&joined]).await?;
        notes.push(note.to_owned());
        let note = notes.into_iter().filter(|note| !note.is_empty()).collect::<Vec<_>>().join("\n\n");
        let row = tx
            .one(
                "insert into highlights (document_id, principal_id, quote, prefix, suffix, note) values ($1, $2, $3, $4, $5, $6) returning id",
                &[&document, &user, &passage.quote, &passage.prefix, &passage.suffix, &note],
            )
            .await?;
        let id = row.try_get("id")?;
        tx.commit().await?;
        Ok(id)
    }

    /// Write the note of a highlight again.
    ///
    /// # Errors
    /// 400 when the note is too long, and 404 when the user has no such highlight.
    pub async fn note(&self, user: &Principal, id: i32, note: &str) -> Result<()> {
        let note = check_note(note)?;
        let rows = self
            .db
            .query("update highlights set note = $3 where id = $1 and principal_id = $2 returning id", &[&id, &user.id, &note])
            .await?;
        if rows.is_empty() {
            return Err(Error::wiki(404, format!("There is no highlight {id}.")));
        }
        Ok(())
    }

    /// Remove a highlight.
    ///
    /// # Errors
    /// 404 when the user has no such highlight.
    pub async fn remove(&self, user: &Principal, id: i32) -> Result<()> {
        let rows = self.db.query("delete from highlights where id = $1 and principal_id = $2 returning id", &[&id, &user.id]).await?;
        if rows.is_empty() {
            return Err(Error::wiki(404, format!("There is no highlight {id}.")));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_number_as_english_does() {
        for (number, written) in [(0, "0"), (999, "999"), (1000, "1,000"), (2000, "2,000"), (10_000, "10,000"), (1_234_567, "1,234,567")] {
            assert_eq!(english(number), written);
        }
    }

    #[test]
    fn asks_for_two_people_at_least() {
        assert_eq!([least_of(0), least_of(1), least_of(2), least_of(3), least_of(40)], [3, 2, 2, 3, 40]);
    }
}
