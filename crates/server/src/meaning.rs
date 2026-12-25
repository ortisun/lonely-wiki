//! Search by meaning, beside the search by words. A model turns each passage of a document into
//! a vector, and a question finds the passages whose vectors point the same way. The model is
//! one that the installation chooses, through the address that Ollama, LM Studio, vLLM, `OpenAI`
//! and others answer. Without it this is off, and no text leaves the wiki.
//!
//! Ports `apps/server/src/meaning.ts`: the reading of what was published ([`Meaning::sync`]),
//! the question ([`Meaning::search`]) and the cut of a text in passages ([`split`]).
//!
//! The address that `apps/server/src/app.ts` declares for it:
//!
//! *   `GET /api/close?q=`, for whoever signed in: the ten documents whose passages are closest
//!     to a question, among those that who asks may read. An empty list without a model.
//!
//! The wiki waits two minutes for the vectors of a document and ten seconds for the vector of
//! a question, follows no answer that sends it elsewhere, and reads at most [`MOST_ANSWER`]
//! bytes of an answer, where the Node server reads without a limit.
//!
//! Its tests: `crates/server/tests/meaning.rs`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use axum::Router;
use axum::extract::{RawQuery, State};
use axum::response::Response;
use axum::routing::get;
use lonely_wiki_core::js::{Pattern, len16, start16, stringify, trim};
use lonely_wiki_core::{Kind, extract, is_bytes};
use serde::Serialize;
use serde_json::{Value, json};

use crate::auth::query;
use crate::config::Embeddings;
use crate::db::{Db, Queries as _};
use crate::errors::{Error, Result};
use crate::fetch::{self, Keep, Redirect, Request, Sender};
use crate::reply;
use crate::state::{AppState, Part};
use crate::view::View;

/// Characters of a passage, in the units of JavaScript: some paragraphs, under what the
/// smaller models read.
const PASSAGE: usize = 1200;
const MOST_PASSAGES: usize = 200;
const BATCH: usize = 32;
/// The most of a snippet, before the mark that says it goes on.
const SNIPPET: usize = 220;
/// The most that is read of an answer of the model. 32 vectors of some thousands of numbers
/// are a hundred times smaller.
pub const MOST_ANSWER: usize = 64 * 1024 * 1024;

static TAG: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(?:^|\s)tag:\S+", "g"));
static WHITE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\s+", "g"));
static BREAK: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\n\s*\n", ""));
/// Models that were trained with a word before each text, and answer worse without it.
static PREFIXES: LazyLock<[(Pattern, Prefix); 2]> = LazyLock::new(|| {
    [
        (Pattern::new(r"nomic-embed", "i"), Prefix { passage: "search_document: ", question: "search_query: " }),
        (Pattern::new(r"(^|[-/])e5-", "i"), Prefix { passage: "passage: ", question: "query: " }),
    ]
});

/// What goes before a passage and before a question.
#[derive(Debug, Clone, Copy, Default)]
struct Prefix {
    passage: &'static str,
    question: &'static str,
}

/// A document close to a question, with its closest passage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Close {
    /// The path of the document.
    pub path: String,
    /// Its title.
    pub title: String,
    /// Its kind.
    pub kind: String,
    /// Its tags.
    pub tags: Vec<String>,
    /// The number of its current revision.
    pub revision: Option<i32>,
    /// The start of its closest passage, in one line.
    pub snippet: String,
}

struct Passage {
    document: i32,
    text: String,
    vector: Vec<f32>,
}

/// The search by meaning of a wiki whose installation names a model.
pub struct Meaning {
    /// Why the last reading failed, or an empty text.
    problem: Mutex<String>,
    db: Db,
    options: Embeddings,
    prefix: Prefix,
    send: Sender,
    /// Held by the reading that runs: the others wait for it.
    work: tokio::sync::Mutex<()>,
    /// Whether a reading asked by [`Meaning::follow`] waits for its turn.
    waiting: AtomicBool,
    /// The passages of this model, as the database has them, until one changes.
    passages: Mutex<Option<Arc<Vec<Passage>>>>,
}

impl std::fmt::Debug for Meaning {
    /// Without the key of the model.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Meaning").field("url", &self.options.url).field("model", &self.options.model).finish_non_exhaustive()
    }
}

impl Meaning {
    /// The search by meaning with a model, asked through a sender. A test gives a sender that
    /// asks no network.
    #[must_use]
    pub fn new(db: Db, options: Embeddings, send: Sender) -> Self {
        let prefix = PREFIXES.iter().find(|(name, _)| name.test(&options.model)).map(|(_, prefix)| *prefix).unwrap_or_default();
        Self {
            problem: Mutex::new(String::new()),
            db,
            options,
            prefix,
            send,
            work: tokio::sync::Mutex::new(()),
            waiting: AtomicBool::new(false),
            passages: Mutex::new(None),
        }
    }

    /// Why the last reading failed, or an empty text. The upkeep of the wiki shows it.
    #[must_use]
    pub fn problem(&self) -> String {
        self.problem.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Read what was published and has no vectors of this model yet. Calls wait for each
    /// other. A reading that fails says why in [`Meaning::problem`] and in the log, and is
    /// tried again at the next call.
    pub async fn sync(&self) {
        let _turn = self.work.lock().await;
        self.turn().await;
    }

    /// Ask for a reading beside the caller, as a publication does. While a reading asked this
    /// way waits for its turn, another call starts nothing: the one that waits looks, when its
    /// turn comes, for every document that has no vectors, so a burst of publications starts
    /// one reading after the one that runs and not one for each, and a document that changed
    /// many times meanwhile is sent to the model once.
    pub fn follow(self: &Arc<Self>) {
        if self.waiting.swap(true, Ordering::AcqRel) {
            return;
        }
        let meaning = Arc::clone(self);
        tokio::spawn(async move {
            let _turn = meaning.work.lock().await;
            // From here on a publication asks for a reading of its own: this one may have looked already.
            meaning.waiting.store(false, Ordering::Release);
            meaning.turn().await;
        });
    }

    /// One reading, by whoever holds the turn.
    async fn turn(&self) {
        let problem = match self.read_all().await {
            Ok(()) => String::new(),
            Err(error) => {
                let problem = error.to_string();
                eprintln!("The search by meaning is behind, and is tried again after the next change. {problem}");
                problem
            }
        };
        *self.problem.lock().unwrap_or_else(PoisonError::into_inner) = problem;
    }

    /// The documents closest to a question, each with its closest passage, the closest first,
    /// at most `limit`. `hidden` are the folders and the documents, folded, that who asks may
    /// not read. A question of tags only asks nothing.
    ///
    /// # Errors
    /// 502 when the model cannot be reached, refuses, or answers something that is not one
    /// vector for the question.
    pub async fn search(&self, question: &str, limit: usize, hidden: &[String]) -> Result<Vec<Close>> {
        let without_tags = TAG.replace_all(question, |_| " ".to_owned());
        let asked = trim(&without_tags);
        if asked.is_empty() {
            return Ok(Vec::new());
        }
        let vectors = self.embed(&[format!("{}{asked}", self.prefix.question)], 10_000).await?;
        let Some(vector) = vectors.first() else { return Ok(Vec::new()) };
        let passages = self.load().await?;
        // The best passage of each document, and the documents in the order they were met.
        let mut best: HashMap<i32, (f64, &str)> = HashMap::new();
        let mut documents: Vec<i32> = Vec::new();
        for passage in passages.iter() {
            let score = dot(vector, &passage.vector);
            if score > best.get(&passage.document).map_or(-1.0, |(score, _)| *score)
                && best.insert(passage.document, (score, &passage.text)).is_none()
            {
                documents.push(passage.document);
            }
        }
        let mut rows = self
            .db
            .query(
                "select id, path, title, kind, tags, current_revision_id as revision from documents
                 where not deleted and id = any($1) and not exists (select 1 from unnest($2::text[]) h where starts_with(path_key, h))",
                &[&documents, &hidden],
            )
            .await?;
        let score = |row: &tokio_postgres::Row| best.get(&row.get::<_, i32>("id")).map_or(0.0, |(score, _)| *score);
        // The order of the database stays between two documents that are as close.
        rows.sort_by(|a, b| score(b).partial_cmp(&score(a)).unwrap_or(std::cmp::Ordering::Equal));
        Ok(rows
            .iter()
            .take(limit)
            .map(|row| Close {
                path: row.get("path"),
                title: row.get("title"),
                kind: row.get("kind"),
                tags: row.get("tags"),
                revision: row.get("revision"),
                snippet: shortened(best.get(&row.get::<_, i32>("id")).map_or("", |(_, text)| text)),
            })
            .collect())
    }

    async fn read_all(&self) -> Result<()> {
        let gone = self
            .db
            .query(
                "delete from passages p using documents d where d.id = p.document_id and (d.deleted or p.model <> $1) returning p.id",
                &[&self.options.model],
            )
            .await?;
        if !gone.is_empty() {
            self.forget();
        }
        let waiting = self
            .db
            .query(
                "select d.id from documents d where not d.deleted and d.kind <> 'image'
                 and not exists (select 1 from passages p where p.document_id = d.id and p.revision_id = d.current_revision_id) order by d.id",
                &[],
            )
            .await?;
        // One document that the model refuses does not hold the others; a model that is off does.
        let mut failed = 0;
        let mut first = None;
        for row in waiting {
            match self.read(row.get("id")).await {
                Ok(()) => failed = 0,
                Err(error) => {
                    first.get_or_insert(error);
                    failed += 1;
                    if failed == 3 {
                        break;
                    }
                }
            }
        }
        first.map_or(Ok(()), Err)
    }

    async fn read(&self, id: i32) -> Result<()> {
        let Some(document) = self
            .db
            .first(
                "select d.path, d.kind, d.title, r.id as revision, r.content from documents d join revisions r on r.id = d.current_revision_id where d.id = $1",
                &[&id],
            )
            .await?
        else {
            return Ok(());
        };
        let (path, kind, title, revision, content): (String, String, String, i32, String) =
            (document.get("path"), document.get("kind"), document.get("title"), document.get("revision"), document.get("content"));
        // An image or a file has no passages, and its bytes may be in a storage outside.
        let text = match kind.parse::<Kind>() {
            Ok(kind) if !is_bytes(Some(kind)) => extract(kind, &path, &content).text,
            _ => String::new(),
        };
        // The title goes with every passage, since a passage alone may not say what it is about.
        let mut texts = split(&text);
        texts.truncate(MOST_PASSAGES);
        if texts.is_empty() {
            texts.push(String::new());
        }
        let mut vectors: Vec<Vec<f32>> = Vec::with_capacity(texts.len());
        for batch in texts.chunks(BATCH) {
            let asked: Vec<String> = batch.iter().map(|one| format!("{}{title}\n\n{one}", self.prefix.passage)).collect();
            vectors.extend(self.embed(&asked, 120_000).await?);
        }
        let tx = self.db.begin().await?;
        tx.execute("delete from passages where document_id = $1", &[&id]).await?;
        for (text, vector) in texts.iter().zip(&vectors) {
            let text = if text.is_empty() { &title } else { text };
            let bytes: Vec<u8> = vector.iter().flat_map(|one| one.to_le_bytes()).collect();
            tx.execute(
                "insert into passages (document_id, revision_id, model, text, vector) values ($1, $2, $3, $4, $5)",
                &[&id, &revision, &self.options.model, text, &bytes],
            )
            .await?;
        }
        tx.commit().await?;
        self.forget();
        Ok(())
    }

    fn forget(&self) {
        *self.passages.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    async fn load(&self) -> Result<Arc<Vec<Passage>>> {
        if let Some(passages) = self.passages.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            return Ok(passages);
        }
        let rows =
            self.db.query("select document_id, text, vector from passages where model = $1 order by id", &[&self.options.model]).await?;
        let passages: Arc<Vec<Passage>> = Arc::new(
            rows.iter()
                .map(|row| {
                    let bytes: Vec<u8> = row.get("vector");
                    let vector = bytes.as_chunks::<4>().0.iter().map(|four| f32::from_le_bytes(*four)).collect();
                    Passage { document: row.get("document_id"), text: row.get("text"), vector }
                })
                .collect(),
        );
        *self.passages.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&passages));
        Ok(passages)
    }

    /// The vector of each text, as long as one, in the order of the texts.
    async fn embed(&self, texts: &[String], patience: u64) -> Result<Vec<Vec<f32>>> {
        let Embeddings { url, model, key } = &self.options;
        let does_not_work = |cause: &str| Error::wiki(502, format!("The model for the search by meaning, {model}, does not work: {cause}"));
        let mut request =
            Request::post(format!("{}/embeddings", url.trim_end_matches('/')), stringify(&json!({ "model": model, "input": texts })))
                .header("content-type", "application/json")
                .redirect(Redirect::Refuse)
                .wait(patience)
                .keep(Keep::AtMost(MOST_ANSWER));
        if let Some(key) = key.as_deref().filter(|key| !key.is_empty()) {
            request = request.header("authorization", format!("Bearer {key}"));
        }
        let response = (self.send)(request).await.map_err(|failure| does_not_work(failure.reason()))?;
        if !response.ok() {
            return Err(does_not_work(&format!("it answered {}: {}", response.status, start16(&response.text(), 300))));
        }
        let answer = response.json_or_reason().map_err(|reason| does_not_work(&reason))?;
        let vectors = vectors_of(&answer)?;
        if vectors.len() != texts.len() {
            return Err(Error::wiki(502, format!("The model {model} gave {} vectors for {} texts.", vectors.len(), texts.len())));
        }
        Ok(vectors)
    }
}

/// The vectors of an answer of the model, in the order of their `index`, each as long as one.
///
/// What is not shaped as the services answer fails as the TypeScript does, which reads the
/// answer without looking at its shape first: the words are those of Node for the same answer,
/// and they go to the log and to the upkeep, not to who asks.
fn vectors_of(answer: &Value) -> Result<Vec<Vec<f32>>> {
    const NOT_A_LIST: &str = "undefined is not iterable (cannot read property Symbol(Symbol.iterator))";
    let mut items: Vec<&Value> = match answer {
        Value::Null => return Err(Error::internal("Cannot read properties of null (reading 'data')")),
        other => match other.as_object().and_then(|answer| answer.get("data")) {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => items.iter().collect(),
            Some(Value::String(letters)) if letters.is_empty() => Vec::new(),
            Some(Value::String(_)) => return Err(Error::internal(NOT_A_LIST)),
            Some(_) => return Err(Error::internal("(answer.data ?? []) is not iterable")),
        },
    };
    if items.len() > 1 {
        if items.iter().any(|item| item.is_null()) {
            return Err(Error::internal("Cannot read properties of null (reading 'index')"));
        }
        // Without an index everywhere the order of the answer stays.
        let index = |item: &Value| fetch::number(item.as_object().and_then(|item| item.get("index")));
        if items.iter().all(|item| !index(item).is_nan()) {
            items.sort_by(|a, b| index(a).partial_cmp(&index(b)).unwrap_or(std::cmp::Ordering::Equal));
        }
    }
    items
        .into_iter()
        .map(|item| {
            if item.is_null() {
                return Err(Error::internal("Cannot destructure property 'embedding' of 'object null' as it is null."));
            }
            #[allow(clippy::cast_possible_truncation)]
            let numbers: Vec<f32> = match item.as_object().and_then(|item| item.get("embedding")) {
                None => return Err(Error::internal(NOT_A_LIST)),
                Some(Value::Null) => {
                    return Err(Error::internal("object null is not iterable (cannot read property Symbol(Symbol.iterator))"));
                }
                Some(Value::Array(numbers)) => numbers.iter().map(|one| fetch::number(Some(one)) as f32).collect(),
                Some(Value::String(letters)) => {
                    letters.chars().map(|one| fetch::number(Some(&Value::String(one.to_string()))) as f32).collect()
                }
                Some(_) => Vec::new(),
            };
            Ok(unit(&numbers))
        })
        .collect()
}

/// Passages at the limits of paragraphs, then of lines, then of words. Lengths are counted in
/// the units of JavaScript.
///
/// ```
/// use lonely_wiki_server::meaning::split;
/// assert_eq!(split("One.\n\n\nTwo.\n"), ["One.\n\nTwo."]);
/// assert_eq!(split(&format!("{}\n\nTwo.", "a".repeat(1200))), ["a".repeat(1200), "Two.".to_owned()]);
/// assert!(split("  \n\n ").is_empty());
/// ```
#[must_use]
pub fn split(text: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let (mut current, mut length) = (String::new(), 0);
    let mut add = |paragraph: &str| {
        let trimmed = trim(paragraph);
        if trimmed.is_empty() {
            return;
        }
        if !current.is_empty() && length + len16(paragraph) > PASSAGE {
            pieces.push(std::mem::take(&mut current));
            length = 0;
        }
        if !current.is_empty() {
            current.push_str("\n\n");
            length += 2;
        }
        current.push_str(trimmed);
        length += len16(trimmed);
    };
    let mut from = 0;
    let mut blocks: Vec<&str> = Vec::new();
    for found in BREAK.all(text) {
        blocks.push(&text[from..found.start()]);
        from = found.end();
    }
    blocks.push(&text[from..]);
    for block in blocks {
        let lines: Vec<&str> = if len16(block) > PASSAGE { block.split('\n').collect() } else { vec![block] };
        for line in lines {
            for paragraph in wrapped(line) {
                add(&paragraph);
            }
        }
    }
    if !current.is_empty() {
        pieces.push(current);
    }
    pieces
}

/// A line in pieces of at most a passage, cut at a space when one is in the second half.
/// A cut in the middle of a character of two units leaves U+FFFD for each half, where
/// JavaScript leaves the half.
fn wrapped(text: &str) -> Vec<String> {
    if len16(text) <= PASSAGE {
        return vec![text.to_owned()];
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let (mut pieces, mut from) = (Vec::new(), 0);
    while units.len() - from > PASSAGE {
        // `lastIndexOf(" ", PASSAGE)`: the last space at a place not after the limit.
        let cut = units[from..=from + PASSAGE].iter().rposition(|unit| *unit == 0x20);
        let at = cut.filter(|cut| *cut > PASSAGE / 2).unwrap_or(PASSAGE);
        pieces.push(String::from_utf16_lossy(&units[from..from + at]));
        from += at;
    }
    pieces.push(String::from_utf16_lossy(&units[from..]));
    pieces
}

/// The start of a passage in one line, cut at a space.
fn shortened(text: &str) -> String {
    let collapsed = WHITE.replace_all(text, |_| " ".to_owned());
    let line = trim(&collapsed);
    if len16(line) <= SNIPPET {
        return line.to_owned();
    }
    let units: Vec<u16> = line.encode_utf16().collect();
    // Without a space the TypeScript cuts at -1, which takes the last letter away and no more.
    let end = units[..=SNIPPET].iter().rposition(|unit| *unit == 0x20).unwrap_or(units.len() - 1);
    format!("{} …", String::from_utf16_lossy(&units[..end]))
}

/// A vector as long as one, or itself when it has no length.
fn unit(vector: &[f32]) -> Vec<f32> {
    let length = dot(vector, vector).sqrt();
    let length = if length == 0.0 || length.is_nan() { 1.0 } else { length };
    #[allow(clippy::cast_possible_truncation)]
    let unit = vector.iter().map(|one| (f64::from(*one) / length) as f32).collect();
    unit
}

/// How much two vectors point the same way, or -1 when they are not of the same model.
fn dot(a: &[f32], b: &[f32]) -> f64 {
    if a.len() != b.len() {
        return -1.0;
    }
    a.iter().zip(b).map(|(one, other)| f64::from(*one) * f64::from(*other)).sum()
}

/// The search by meaning of the installation, made once.
struct Installed(Option<Arc<Meaning>>);

impl Part for Installed {
    fn open(state: &AppState) -> Self {
        Self(state.config().embeddings.clone().map(|options| Arc::new(Meaning::new(state.db().clone(), options, fetch::of(state)))))
    }
}

/// The search by meaning, when the installation names a model with `EMBEDDINGS_URL` and
/// `EMBEDDINGS_MODEL`.
#[must_use]
pub fn of(state: &AppState) -> Option<Arc<Meaning>> {
    state.part::<Installed>().0.clone()
}

/// Bring the vectors up to date with what was published, beside the request that published:
/// `void meaning?.sync()` of `apps/server/src/main.ts`. Nothing without a model, and nothing
/// more while a reading already waits for its turn ([`Meaning::follow`]).
pub fn sync(state: &AppState) {
    if let Some(meaning) = of(state) {
        meaning.follow();
    }
}

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new().route("/api/close", get(close))
}

/// `GET /api/close?q=`: the documents close to a question by what they mean.
async fn close(State(state): State<AppState>, view: View, RawQuery(raw): RawQuery) -> Result<Response> {
    let Some(meaning) = of(&state) else { return Ok(reply::json(&json!([]))) };
    Ok(reply::json(&meaning.search(&query(raw.as_deref(), "q").unwrap_or_default(), 10, view.hidden()).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_a_passage_at_a_space() {
        assert_eq!(shortened("  One\n\n two\tthree "), "One two three");
        let long = "word ".repeat(60);
        assert_eq!(shortened(&long), format!("{} …", "word ".repeat(44).trim_end()));
        // What `shortened` of meaning.ts gives for a text without a space: all but its last letter.
        assert_eq!(shortened(&"x".repeat(300)), format!("{} …", "x".repeat(299)));
        assert_eq!(shortened(&"x".repeat(220)), "x".repeat(220));
    }

    #[test]
    fn measures_vectors_as_javascript_does() {
        assert!((dot(&[1.0, 2.0], &[3.0, 4.0]) - 11.0).abs() < f64::EPSILON);
        assert!((dot(&[1.0], &[1.0, 2.0]) + 1.0).abs() < f64::EPSILON);
        assert_eq!(unit(&[3.0, 4.0]), [0.6, 0.8]);
        assert_eq!(unit(&[0.0, 0.0]), [0.0, 0.0]);
        assert_eq!(unit(&[]), Vec::<f32>::new());
        assert!(unit(&[f32::INFINITY, 0.0])[0].is_nan());
    }
}
