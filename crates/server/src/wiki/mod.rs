//! The documents and their history. Every write is a change: one or more edits with an author
//! and a message, published at once or proposed for a review. Publishing adds revisions and
//! never alters one, so any version can be read, compared and restored.
//!
//! This is the only module that writes documents. This file holds what reads: the list, a
//! document, its links, its history, the search, the graph, the upkeep and the stories.
//! `changes.rs` holds what writes: a change that is checked, published, proposed, approved or
//! rejected, and a version that is restored. The rows that a change writes are the ones that
//! the Node server wrote, so a database of that time reads as one of today.
//!
//! [`Wiki::new`] makes a wiki that tells nobody of a change, which is what a test wants.
//! [`of`] is the wiki of a server, which calls [`crate::events::changed`] and
//! [`crate::events::published`] after a change.
//!
//! It has no address of its own: the addresses that read and write documents are in `view`,
//! which is how one person or agent sees this wiki.
//!
//! A Mermaid diagram is checked before it is saved, with `mermaid_of` of `markdown` and
//! `mermaid_problem` of `mermaid`, in one function of `changes.rs`, `mermaid_problems`. Mermaid
//! runs in the interpreter of the server (`engine`), or of the whole program for a wiki that
//! was made without a server.
//!
//! **What is kept between requests.** Finding what a link names needs the path and the title of
//! every live document and every path that one had. They are kept in memory ([`Catalog`]),
//! under the number of the last revision of the wiki ([`Stamp`]), which is read from the
//! database each time: a publication by this server or by another server on the same database
//! adds a revision, and the next request reads the documents again. The links of the graph are
//! kept the same way. `docs/server-in-rust.md` has the list of what the server keeps and what
//! each thing depends on.
//!
//! Its tests: `crates/server/tests/wiki.rs`, and `crates/server/tests/kept.rs` for what is
//! kept.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use axum::Router;
use serde::Serialize;
use serde_json::{Value, json};
use wiki_pp_core::js::{Pattern, trim};
use wiki_pp_core::{Former, Kind, Resolvable, Resolver, Sought, extension_of, files_of_story, fold, is_bytes, kind_of};

use crate::db::{Db, Moment, Queries, row_to_json};
use crate::errors::{Error, Result};
use crate::files::content_of;
use crate::related::keywords;
use crate::state::{AppState, Part};
use crate::store::{self, Files};
use crate::stories::{self, Stories, StoryResult};

mod changes;

pub use changes::{
    Action, ChangeView, Does, EditInput, EditReport, EditView, News, NewsDocument, Saved, Submit, key, key_in_sql, may_publish,
    protected_among,
};

/// Whether whoever asks may see a path.
pub type Sees<'a> = &'a (dyn Fn(&str) -> bool + Sync);

/// Who sees every path: what a function of the wiki takes when nobody is asking through a view.
#[must_use]
pub fn everything(_path: &str) -> bool {
    true
}

/// `tag:name` in what a person searches for, with the name in its group.
static TAG: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(?:^|\s)tag:(\S+)", "g"));

/// The SQL of a text without the drawings written in it: the blocks of a page named
/// `excalidraw`, `drawio` or `bpmn`. The passage that a search shows is read from the text of
/// the page, and the JSON or the XML of a drawing is not words that a reader wrote. The search
/// itself finds the page by the labels of the drawing, which the index holds.
///
/// The patterns follow the rule of `wiki_pp_core::diagram_blocks` for the three kinds: a
/// fence at the first column, the kind as its first word, and the block up to a closing fence
/// or the end of the text. They are patterns of PostgreSQL and not that rule, so what they
/// decide is only what a passage shows. `{1,1}?` makes a whole pattern take the shortest text.
///
/// A block ends at the first line of the same mark, three or more, and not at one as long as
/// the fence that opened it. Asking for the same length takes a reference back to the opening
/// fence, and PostgreSQL then tries the lines of a page again and again: a page of 100,000
/// characters, written by any author to be slow, kept a search for more than 40 seconds. So
/// each mark has a pattern of its own and none looks back, and a search reads such a page in
/// a tenth of a second. A drawing whose longer fence holds a line of three of its marks shows
/// its end in a passage, which is the whole cost.
fn without_drawings(text: &str) -> String {
    const NAMED: &str = r"[ \t]*(?:excalidraw|drawio|bpmn)(?:[ \t][^\n]*)?\n.*?";
    let block = |mark: &str| format!(r"(?:^{mark}{{3,}}{NAMED}(?:^{mark}{{3,}}[ \t]*$|\Z)){{1,1}}?");
    format!("regexp_replace(regexp_replace({text}, '{}', '', 'giw'), '{}', '', 'giw')", block("`"), block("~"))
}

/// The addresses of this module: none. The documents are read and written through `view`.
pub fn routes() -> Router<AppState> {
    Router::new()
}

/// The wiki of a server: its database, its stories and its files, and the modules that are
/// told of each change.
#[must_use]
pub fn of(state: &AppState) -> Wiki {
    Wiki { db: state.db().clone(), stories: stories::of(state), files: store::of(state), told: Some(state.clone()) }
}

/// The documents of a wiki and their history.
#[derive(Debug, Clone)]
pub struct Wiki {
    db: Db,
    stories: Arc<Stories>,
    files: Arc<Files>,
    /// The server whose modules are told of each change. A wiki without one tells nobody.
    told: Option<AppState>,
}

/// A live document as a link finds it, with its kind and its current version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveDocument {
    /// The number of the document.
    pub id: i32,
    /// Its path.
    pub path: String,
    /// Its title.
    pub title: String,
    /// Its kind, as the database writes it.
    pub kind: String,
    /// The number of its current revision.
    pub current_revision_id: i32,
}

/// What the documents of the wiki are now, as one value: it changes whenever a document is
/// written, moved, deleted or restored, and what is kept in memory is kept under it.
///
/// It is the number of the last revision. Every change to a document adds a revision, inside
/// a transaction that holds the lock of the publications
/// (`pg_advisory_xact_lock(727002)`), so revisions are committed in the order of their numbers
/// and the last number names one state of the documents and no other. With it comes the
/// number that PostgreSQL gives the table, which changes when a database is restored over
/// this one. A program that writes documents without that lock, or changes a row of
/// `documents` without adding a revision, is not seen: neither server does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Stamp {
    table: u32,
    last: i32,
}

impl Stamp {
    /// The last revision represented by this state, for optimistic confirmation of a plan.
    #[must_use]
    pub fn revision(self) -> i32 {
        self.last
    }
}

/// The live documents and the paths that they had: everything that finds what a link names.
/// It holds the documents of every folder, the closed ones too, so it never leaves the server:
/// a view takes from it what its reader may see ([`Catalog::resolver`]).
#[derive(Debug)]
pub struct Catalog {
    stamp: Stamp,
    documents: Vec<LiveDocument>,
    former: Vec<Former>,
    bytes: usize,
}

impl Catalog {
    /// The state of the documents that this catalog was read at, or after.
    #[must_use]
    pub fn stamp(&self) -> Stamp {
        self.stamp
    }

    /// The live documents, in no order.
    #[must_use]
    pub fn documents(&self) -> &[LiveDocument] {
        &self.documents
    }

    /// About how many bytes the catalog holds.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// What finds the document that a link names, among the documents that `sees` allows, and
    /// where each of those is in [`Catalog::documents`], by its number.
    #[must_use]
    pub fn resolver(&self, sees: Sees<'_>) -> (Resolver, HashMap<i32, usize>) {
        let mut seen = Vec::new();
        let mut places = HashMap::new();
        for (place, document) in self.documents.iter().enumerate() {
            if sees(&document.path) {
                seen.push(Resolvable { id: document.id, path: document.path.clone(), title: document.title.clone() });
                places.insert(document.id, place);
            }
        }
        // The former paths of every document, as before: one that leads to a document that the
        // reader does not see finds nothing, and no other document takes its place.
        (Resolver::new(&seen, &self.former), places)
    }

    /// What finds links after a proposed set of moves, without changing this catalog. The old
    /// paths of the moved documents become former paths in that proposed state.
    #[must_use]
    pub fn resolver_after(&self, sees: Sees<'_>, moved: &HashMap<i32, String>) -> Resolver {
        let mut seen = Vec::new();
        let mut former = self.former.clone();
        for document in &self.documents {
            if sees(&document.path) {
                let path = moved.get(&document.id).cloned().unwrap_or_else(|| document.path.clone());
                seen.push(Resolvable { id: document.id, path, title: document.title.clone() });
            }
            if moved.contains_key(&document.id) {
                former.push(Former { path: document.path.clone(), id: document.id });
            }
        }
        Resolver::new(&seen, &former)
    }
}

/// The most that a catalog may hold and still be kept: about 200,000 documents. A larger wiki
/// reads its documents at each request that follows a link.
const MOST_CATALOG: usize = 32 * 1024 * 1024;

/// What a server keeps of the documents: the catalog and the graph of the last state it saw.
#[derive(Default)]
struct Shelf {
    catalog: Mutex<Option<Arc<Catalog>>>,
    /// Held by the one request that reads the documents again after a change: the others wait
    /// for what it read.
    reading: tokio::sync::Mutex<()>,
    /// The graph of the live documents, and the state of the documents that it was read at.
    graph: Mutex<Option<(Stamp, Arc<Graph>)>>,
    /// Held by the one request that reads the graph again after a change.
    drawing: tokio::sync::Mutex<()>,
    /// The list of the live documents, and the state of the documents that it was read at.
    list: Mutex<Option<(Stamp, Arc<ListRead>)>>,
    /// Held by the one request that reads the list again after a change.
    listing: tokio::sync::Mutex<()>,
}

impl Part for Shelf {
    fn open(_state: &AppState) -> Self {
        Self::default()
    }
}

impl Shelf {
    fn catalog(&self, stamp: Stamp) -> Option<Arc<Catalog>> {
        self.catalog.lock().unwrap_or_else(PoisonError::into_inner).clone().filter(|kept| kept.stamp == stamp)
    }

    fn list(&self, stamp: Stamp) -> Option<Arc<ListRead>> {
        self.list.lock().unwrap_or_else(PoisonError::into_inner).as_ref().filter(|(at, _)| *at == stamp).map(|(_, list)| Arc::clone(list))
    }

    fn graph(&self, stamp: Stamp) -> Option<Arc<Graph>> {
        self.graph
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .filter(|(at, _)| *at == stamp)
            .map(|(_, graph)| Arc::clone(graph))
    }
}

/// A live document as the list of the documents tells it, without the name of who wrote its
/// current version: the list keeps the number of that person, and the name is asked of the
/// database by each request that tells the list.
#[derive(Debug)]
pub struct ListedDocument {
    id: i32,
    path: String,
    kind: String,
    title: String,
    tags: Vec<Option<String>>,
    current_revision_id: Option<i32>,
    /// The moment of its current version, as an answer tells a moment.
    updated_at: String,
    author: i32,
}

/// The list as it was read: the live documents of every folder, in the order of their paths,
/// and the people who wrote their current versions.
#[derive(Debug)]
struct ListRead {
    documents: Vec<ListedDocument>,
    authors: Vec<i32>,
}

/// The list of the live documents as one request tells it: [`Wiki::listed`]. It is written as
/// the list of JSON that [`Wiki::list`] gives, straight from what is kept.
#[derive(Debug)]
pub struct Listing {
    read: Arc<ListRead>,
    /// The places of the documents that are told, when not all of them are.
    only: Option<Vec<usize>>,
    /// The name of each person who wrote a current version, read for this request.
    names: HashMap<i32, String>,
}

/// One document of a [`Listing`], with the name of who wrote its current version.
#[derive(Debug, Clone, Copy)]
pub struct Told<'l> {
    document: &'l ListedDocument,
    author: &'l str,
}

impl Listing {
    /// Leaves out the documents whose path `sees` does not allow.
    pub fn keep(&mut self, sees: Sees<'_>) {
        let documents = &self.read.documents;
        let kept = match self.only.take() {
            Some(only) => only.into_iter().filter(|place| documents.get(*place).is_some_and(|document| sees(&document.path))).collect(),
            None => documents.iter().enumerate().filter(|(_, document)| sees(&document.path)).map(|(place, _)| place).collect(),
        };
        self.only = Some(kept);
    }

    /// The documents that are told, in the order of their paths.
    pub fn iter(&self) -> impl Iterator<Item = Told<'_>> {
        let documents = &self.read.documents;
        let places: Box<dyn Iterator<Item = usize> + '_> = match &self.only {
            Some(only) => Box::new(only.iter().copied()),
            None => Box::new(0..documents.len()),
        };
        places.filter_map(move |place| {
            let document = documents.get(place)?;
            Some(Told { document, author: self.names.get(&document.author).map_or("", String::as_str) })
        })
    }

    /// How many documents are told.
    #[must_use]
    pub fn len(&self) -> usize {
        self.only.as_ref().map_or(self.read.documents.len(), Vec::len)
    }

    /// Whether no document is told.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The list as values of JSON: what [`Wiki::list`] gives.
    ///
    /// # Errors
    /// Never in practice: a document of the list is written as JSON.
    pub fn values(&self) -> Result<Vec<Value>> {
        self.iter().map(|told| Ok(serde_json::to_value(told)?)).collect()
    }
}

impl Serialize for Listing {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter())
    }
}

impl Told<'_> {
    /// The path of the document.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.document.path
    }

    /// The kind of the document, as the database names it.
    #[must_use]
    pub fn kind(&self) -> &str {
        &self.document.kind
    }

    /// The moment of its current version, as an answer tells a moment.
    #[must_use]
    pub fn updated_at(&self) -> &str {
        &self.document.updated_at
    }
}

impl Serialize for Told<'_> {
    /// The keys of a row of the list, in the order of its statement.
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap as _;
        let document = self.document;
        let mut object = serializer.serialize_map(Some(8))?;
        object.serialize_entry("id", &document.id)?;
        object.serialize_entry("path", &document.path)?;
        object.serialize_entry("kind", &document.kind)?;
        object.serialize_entry("title", &document.title)?;
        object.serialize_entry("tags", &document.tags)?;
        object.serialize_entry("current_revision_id", &document.current_revision_id)?;
        object.serialize_entry("updated_at", &document.updated_at)?;
        object.serialize_entry("author", self.author)?;
        object.end()
    }
}

/// The statement of the list of the documents, with the name of each author: what the Node
/// server asks, and what a program built for tests holds the kept list against.
const LIST: &str = "select d.id, d.path, d.kind, d.title, d.tags, d.current_revision_id, r.created_at as updated_at, p.name as author
       from documents d join revisions r on r.id = d.current_revision_id
       join changes c on c.id = r.change_id join principals p on p.id = c.author_id
       where not d.deleted order by d.path_key";

/// A graph without the links that start or end at a document that is not among its nodes.
fn live(mut graph: Graph) -> Graph {
    let ids: std::collections::HashSet<i32> = graph.nodes.iter().map(|node| node.id).collect();
    graph.edges.retain(|edge| ids.contains(&edge.from) && ids.contains(&edge.to));
    graph
}

/// A live document with its content, to leave as a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    /// The path of the document, which is the name of its file.
    pub path: String,
    /// What the document is.
    pub kind: Kind,
    /// Its content: text, or base64 for an image and a file.
    pub content: String,
    /// When its current version was written.
    pub updated_at: Moment,
}

/// A document of the graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Node {
    /// The number of the document.
    pub id: i32,
    /// Its path.
    pub path: String,
    /// Its title.
    pub title: String,
    /// Its kind.
    pub kind: String,
}

/// A link of the graph, from one document to another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Edge {
    /// The number of the document that links.
    pub from: i32,
    /// The number of the document that is linked.
    pub to: i32,
    /// `links`, `embeds`, `draws`, or the name of a typed relation.
    pub relation: String,
}

/// The live documents and the links between them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Graph {
    /// The documents.
    pub nodes: Vec<Node>,
    /// The links, each pair and relation once, in the order of the numbers of the two
    /// documents and then of the relation.
    pub edges: Vec<Edge>,
}

/// What the wiki should have and does not, and what may no longer be true.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Upkeep {
    /// The targets that links name and nobody wrote, the most wanted first.
    pub missing: Vec<Value>,
    /// The documents that no other document links.
    pub unlinked: Vec<Value>,
    /// The pages whose day of review passed, or comes within two weeks.
    pub review: Vec<Value>,
    /// What nobody changed in a year, and that no day of review covers.
    pub old: Vec<Value>,
}

/// A document within some steps of another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reached {
    /// Its path.
    pub path: String,
    /// Its title.
    pub title: String,
    /// Its kind.
    pub kind: String,
    /// How many links away it is.
    pub steps: u32,
}

/// A link between two documents that were reached, by their paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Linked {
    /// The path of the document that links.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The relation.
    pub relation: String,
    /// The path of the document that is linked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

/// The documents within some steps of one, with the links between them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Neighbors {
    /// The documents, the closest first.
    pub documents: Vec<Reached>,
    /// The links between them.
    pub links: Vec<Linked>,
}

/// A document that a story draws: one that the same change writes, or one that the wiki has.
#[derive(Debug, Clone, Copy)]
enum Drawn<'a> {
    /// Written by an edit of the change that is examined.
    Written { path: &'a str, content: &'a str },
    /// Kept by the wiki, at this revision.
    Kept { path: &'a str, revision: i32 },
}

impl Drawn<'_> {
    fn path(&self) -> &str {
        match self {
            Self::Written { path, .. } | Self::Kept { path, .. } => path,
        }
    }
}

/// The kind that a text of the database names.
fn kind_named(name: &str) -> Result<Kind> {
    name.parse().map_err(Error::internal)
}

impl Wiki {
    /// A wiki over a database, with the stories and the files that it uses: `new Wiki(db,
    /// stories, files)`. It tells no other module of a change. [`of`] gives the one of a
    /// server, which does.
    #[must_use]
    pub fn new(db: Db, stories: Arc<Stories>, files: Arc<Files>) -> Self {
        Self { db, stories, files, told: None }
    }

    /// The database of this wiki.
    #[must_use]
    pub fn db(&self) -> &Db {
        &self.db
    }

    /// The command line of chart++ and the pages that it built.
    #[must_use]
    pub fn stories(&self) -> &Stories {
        &self.stories
    }

    /// The bytes of images and files, here or in a storage outside.
    #[must_use]
    pub fn files(&self) -> &Files {
        &self.files
    }

    // Reading

    /// Every live document, in the order of the paths, with who changed it last and when.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn list(&self) -> Result<Vec<Value>> {
        self.listed().await?.values()
    }

    /// [`Wiki::list`] as it is kept: the wiki of a server keeps the documents of the list for
    /// as long as no document changes, as it keeps the [`Catalog`], and asks the database in
    /// each request for the state of the documents and for the names of the people who wrote
    /// their current versions. A list of more than 32 MiB is not kept. It holds the documents
    /// of every folder: a view takes out what its reader may not see ([`Listing::keep`]).
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn listed(&self) -> Result<Listing> {
        // With a list at hand, the state of the documents and the names of its authors are
        // asked together, and the list is told when the state is still the one it was read at.
        let at_hand = self.state().and_then(|state| state.part::<Shelf>().list.lock().unwrap_or_else(PoisonError::into_inner).clone());
        let told = match at_hand {
            Some((at, read)) => {
                let (stamp, names) = tokio::try_join!(self.stamp(), self.names_of(&read.authors))?;
                (stamp == at).then_some((read, names, stamp))
            }
            None => None,
        };
        let (read, names, stamp) = match told {
            Some(told) => told,
            None => {
                let (read, stamp) = self.list_read().await?;
                let names = self.names_of(&read.authors).await?;
                (read, names, stamp)
            }
        };
        if let Some(nameless) = read.authors.iter().find(|author| !names.contains_key(*author)) {
            return Err(Error::internal(format!("The person {nameless} wrote a document and has no name.")));
        }
        let listing = Listing { read, only: None, names };
        if cfg!(debug_assertions) {
            // A program built for tests also asks the database for the list, and stops when
            // what is kept is not it. A change that lands meanwhile is no difference.
            let asked: Vec<Value> = self.db.query(LIST, &[]).await?.iter().map(row_to_json).collect::<Result<_>>()?;
            if self.stamp().await? == stamp {
                assert_eq!(listing.values()?, asked, "the list that is kept is not the one of the database");
            }
        }
        Ok(listing)
    }

    /// The names of some people, by their numbers.
    async fn names_of(&self, people: &[i32]) -> Result<HashMap<i32, String>> {
        let rows = self.db.query("select id, name from principals where id = any($1)", &[&people]).await?;
        let mut names = HashMap::with_capacity(rows.len());
        for row in &rows {
            names.insert(row.try_get("id")?, row.try_get("name")?);
        }
        Ok(names)
    }

    /// The documents of the list, and the state of the documents that they were read at.
    async fn list_read(&self) -> Result<(Arc<ListRead>, Stamp)> {
        let Some(state) = self.state() else {
            let stamp = self.stamp().await?;
            return Ok((Arc::new(self.read_list().await?), stamp));
        };
        let shelf = state.part::<Shelf>();
        let stamp = self.stamp().await?;
        if let Some(kept) = shelf.list(stamp) {
            return Ok((kept, stamp));
        }
        let _one = shelf.listing.lock().await;
        // The stamp before the list, as for the catalog.
        let stamp = self.stamp().await?;
        if let Some(kept) = shelf.list(stamp) {
            return Ok((kept, stamp));
        }
        let read = Arc::new(self.read_list().await?);
        let bytes: usize = read
            .documents
            .iter()
            .map(|one| {
                one.path.len() + one.title.len() + one.kind.len() + one.tags.iter().flatten().map(|tag| tag.len() + 24).sum::<usize>() + 160
            })
            .sum();
        *shelf.list.lock().unwrap_or_else(PoisonError::into_inner) = (bytes <= MOST_CATALOG).then(|| (stamp, Arc::clone(&read)));
        Ok((read, stamp))
    }

    /// Reads the documents of the list from the database.
    async fn read_list(&self) -> Result<ListRead> {
        let rows = self
            .db
            .query(
                "select d.id, d.path, d.kind, d.title, d.tags, d.current_revision_id, r.created_at as updated_at, c.author_id
       from documents d join revisions r on r.id = d.current_revision_id
       join changes c on c.id = r.change_id join principals p on p.id = c.author_id
       where not d.deleted order by d.path_key",
                &[],
            )
            .await?;
        let mut documents = Vec::with_capacity(rows.len());
        for row in &rows {
            documents.push(ListedDocument {
                id: row.try_get("id")?,
                path: row.try_get("path")?,
                kind: row.try_get("kind")?,
                title: row.try_get("title")?,
                tags: row.try_get("tags")?,
                current_revision_id: row.try_get("current_revision_id")?,
                updated_at: row.try_get::<_, Moment>("updated_at")?.iso(),
                author: row.try_get("author_id")?,
            });
        }
        let mut authors: Vec<i32> = documents.iter().map(|one| one.author).collect();
        authors.sort_unstable();
        authors.dedup();
        Ok(ListRead { documents, authors })
    }

    /// A document at a path, with its content. A path without `.md` finds the page, a path
    /// that a document had before it moved finds the document, and a deleted document is
    /// found when no live one is there.
    ///
    /// # Errors
    /// 404 when the wiki has no document there. A path with the character U+0000 is such a
    /// path: PostgreSQL holds no text with it, so the database is not asked.
    pub async fn read(&self, path: &str) -> Result<Value> {
        if path.contains('\0') {
            return Err(Error::wiki(404, format!("There is no document at `{path}`.")));
        }
        let mut path = Cow::Borrowed(path);
        loop {
            // The path as it was asked comes before the same path with `.md`, when the wiki has both.
            let keys = vec![fold(&path), fold(&format!("{path}.md"))];
            let found = self
                .db
                .json_first(
                    "select d.id, d.path, d.kind, d.title, d.tags, d.deleted, d.current_revision_id as revision, d.review_on::text as review_on, r.content,
         r.created_at as updated_at, p.name as author, c.message
       from documents d join revisions r on r.id = d.current_revision_id
       join changes c on c.id = r.change_id join principals p on p.id = c.author_id
       where d.path_key = any($1) order by d.deleted, d.path_key <> $2, d.id desc limit 1",
                    &[&keys, &keys[0]],
                )
                .await?;
            if let Some(mut document) = found {
                self.files.rows(std::slice::from_mut(&mut document), &["content"]).await?;
                return Ok(document);
            }
            // A document that moved answers at the path it had.
            let moved = self
                .db
                .first(
                    "select d.path from revisions r join documents d on d.id = r.document_id
       where r.path = $1 and not d.deleted order by r.id desc limit 1",
                    &[&path.as_ref()],
                )
                .await?;
            match moved.map(|row| row.try_get::<_, String>("path")).transpose()? {
                Some(now) if now != path.as_ref() => path = Cow::Owned(now),
                _ => return Err(Error::wiki(404, format!("There is no document at `{path}`."))),
            }
        }
    }

    /// What a document names: each link with the document that it finds, when it finds one.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn outgoing(&self, id: i32) -> Result<Vec<Value>> {
        self.db
            .json(
                "select l.target, l.relation, t.path, t.title, t.kind, t.current_revision_id as revision
       from links l left join documents t on t.id = l.to_id where l.from_id = $1 order by l.id",
                &[&id],
            )
            .await
    }

    /// The documents that name a document, each with the relations by which it does.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn backlinks(&self, id: i32) -> Result<Vec<Value>> {
        self.db
            .json(
                "select s.path, s.title, s.kind, array_agg(distinct l.relation) as relations
       from links l join documents s on s.id = l.from_id
       where l.to_id = $1 and l.from_id <> $1 group by s.id order by s.title",
                &[&id],
            )
            .await
    }

    /// The versions of a document, the newest first, each with its change, its author and who
    /// approved it when that was someone else.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn history(&self, id: i32) -> Result<Vec<Value>> {
        self.db
            .json(
                "select r.id, r.action, r.path, r.title, r.created_at, c.id as change, c.message, p.name as author, p.kind as author_kind,
         d.name as approved_by
       from revisions r join changes c on c.id = r.change_id join principals p on p.id = c.author_id
       left join principals d on d.id = c.decided_by and d.id <> c.author_id
       where r.document_id = $1 order by r.id desc",
                &[&id],
            )
            .await
    }

    /// The first version of a document, with how many versions it has: who made it and when,
    /// without reading the versions between.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn first(&self, id: i32) -> Result<Option<Value>> {
        self.db
            .json_first(
                "select r.created_at, p.name as author, p.kind as author_kind,
         (select count(*)::int from revisions n where n.document_id = $1) as revisions
       from revisions r join changes c on c.id = r.change_id join principals p on p.id = c.author_id
       where r.document_id = $1 order by r.id limit 1",
                &[&id],
            )
            .await
    }

    /// Where and when each version of a document was written and by whom, the newest first:
    /// what [`Wiki::history`] says of them, without what only the history shows.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn written(&self, id: i32) -> Result<Vec<Value>> {
        self.db
            .json(
                "select r.path, r.created_at, p.name as author, p.kind as author_kind
       from revisions r join changes c on c.id = r.change_id join principals p on p.id = c.author_id
       where r.document_id = $1 order by r.id desc",
                &[&id],
            )
            .await
    }

    /// Every live document with its content, to leave as files.
    ///
    /// # Errors
    /// When the database does not answer, and 502 when a file is in a storage that does not
    /// give it.
    pub async fn contents(&self) -> Result<Vec<Content>> {
        let rows = self
            .db
            .query(
                "select d.path, d.kind, r.content, r.created_at as updated_at from documents d join revisions r on r.id = d.current_revision_id
       where not d.deleted order by d.path_key",
                &[],
            )
            .await?;
        let mut contents = Vec::with_capacity(rows.len());
        for row in &rows {
            let kind = kind_named(row.try_get("kind")?)?;
            let mut content: String = row.try_get("content")?;
            if is_bytes(Some(kind)) {
                content = self.files.whole(Some(kind), &content).await?;
            }
            contents.push(Content { path: row.try_get("path")?, kind, content, updated_at: row.try_get("updated_at")? });
        }
        Ok(contents)
    }

    /// Move to the storage the images and files that are still in the database, from before the
    /// installation named one. The number of versions moved.
    ///
    /// # Errors
    /// 409 when the wiki has no storage, and when the storage refuses a file.
    pub async fn move_to_storage(&self) -> Result<usize> {
        if self.files.store().is_none() {
            return Err(Error::wiki(409, "The wiki has no storage of files. Set FILES_URL, FILES_KEY_ID and FILES_SECRET."));
        }
        let rows = self
            .db
            .query(
                "select id, kind, content from revisions where kind in ('image', 'file') and content <> '' and content not like 'blob:sha256:%' order by id",
                &[],
            )
            .await?;
        for row in &rows {
            let (id, kind, content): (i32, &str, &str) = (row.try_get("id")?, row.try_get("kind")?, row.try_get("content")?);
            let kept = self.files.keep(kind.parse().ok(), content).await?;
            self.db.execute("update revisions set content = $2 where id = $1", &[&id, &kept]).await?;
        }
        Ok(rows.len())
    }

    /// What was published after a revision, in order, each with the path its document had before.
    ///
    /// # Errors
    /// When the database does not answer, and 502 when a file is in a storage that does not
    /// give it.
    pub async fn revisions_after(&self, id: i32) -> Result<Vec<Value>> {
        let mut rows = self
            .db
            .json(
                "select r.id, r.action, r.path, r.kind, r.content, r.created_at, r.change_id as change, c.message, p.name as author,
         d.name as approved_by,
         (select b.path from revisions b where b.document_id = r.document_id and b.id < r.id and b.action = 'write' order by b.id desc limit 1) as before
       from revisions r join changes c on c.id = r.change_id join principals p on p.id = c.author_id
       left join principals d on d.id = c.decided_by and d.id <> c.author_id
       where r.id > $1 order by r.id",
                &[&id],
            )
            .await?;
        self.files.rows(&mut rows, &["content"]).await?;
        Ok(rows)
    }

    /// One version of a document, with its content, and whether it is the current one.
    ///
    /// # Errors
    /// 404 when the wiki has no such revision.
    pub async fn revision(&self, id: i32) -> Result<Value> {
        let row = self
            .db
            .json_first(
                "select r.id, r.document_id, d.path as document_path, r.action, r.path, r.kind, r.title, r.content, r.created_at, c.message, p.name as author,
         (r.id = d.current_revision_id and not d.deleted) as current
       from revisions r join documents d on d.id = r.document_id join changes c on c.id = r.change_id
       join principals p on p.id = c.author_id where r.id = $1",
                &[&id],
            )
            .await?;
        let Some(mut row) = row else { return Err(Error::wiki(404, format!("There is no revision {id}."))) };
        self.files.rows(std::slice::from_mut(&mut row), &["content"]).await?;
        Ok(row)
    }

    /// Where a version is, without its content: its path, the path of its document now, and
    /// whether it is the current one, which are what [`Wiki::revision`] says of them. Nothing
    /// when the wiki has no such revision.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn revision_place(&self, id: i32) -> Result<Option<(String, String, bool)>> {
        let row = self
            .db
            .first(
                "select r.path, d.path as document_path, coalesce(r.id = d.current_revision_id and not d.deleted, false) as current
       from revisions r join documents d on d.id = r.document_id join changes c on c.id = r.change_id
       join principals p on p.id = c.author_id where r.id = $1",
                &[&id],
            )
            .await?;
        let Some(row) = row else { return Ok(None) };
        Ok(Some((row.try_get("path")?, row.try_get("document_path")?, row.try_get("current")?)))
    }

    /// The documents that have some words, the closest first, each with the passage that has
    /// them. `tag:name` asks for a tag. `limit` is 20 when absent, and from 1 to 50. `hidden`
    /// are the folders and the documents, folded, that who asks may not read.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn search(&self, input: &str, limit: Option<i64>, hidden: &[String]) -> Result<Vec<Value>> {
        let tags: Vec<&str> = TAG.all(input).iter().map(|found| found.group(1)).collect();
        let without_tags = TAG.replace_all(input, |_| " ".to_owned());
        let words = trim(&without_tags);
        if words.is_empty() && tags.is_empty() {
            return Ok(Vec::new());
        }
        // Whether there are words is known here, so the statement says it: while it asked
        // `$1 = '' or d.search @@ q.query`, no plan could read the index of the search.
        //
        // The last condition of the words is true of every document. It is there for the
        // planner of PostgreSQL, which counts the cost of `@@` as that of comparing two
        // numbers, while the words of a document are kept apart from its row and are fetched
        // for each one: it read the words of every document of the wiki to find the few that
        // have a word, and left the index unused. `to_tsvector` is counted a hundred times
        // dearer, and a condition is counted for each row that a plan reads, so the plan that
        // reads only the rows of the index wins. The condition is then computed last, for the
        // documents that have the words, on a text of four or five letters. If a version of
        // PostgreSQL counts otherwise, the plan is the one of before, and the answer the same.
        let matches = if words.is_empty() { "" } else { "and d.search @@ q.query and to_tsvector('simple', d.kind) is not null" };
        // The last word may still be in progress. Add :* only to PostgreSQL's own quoted
        // lexemes, never to user syntax. Keep earlier words and the complete queries in both
        // languages. A single letter alone would read too much of the index at each first key.
        let folded = fold(words);
        let partial = folded
            .split_whitespace()
            .next_back()
            .is_some_and(|last| last.chars().nth(1).is_some() && last.chars().all(char::is_alphanumeric));
        // Three readings of the words: as Portuguese, as English, and as written without accents.
        // The passage is read from the text without its drawings. The pattern holds braces
        // of its own, so it is given to the statement and not written in it.
        let statement = format!(
            r#"with terms as (select plainto_tsquery('simple', $2) as plain),
       full_words as (select plain, plainto_tsquery('portuguese', $1) || plainto_tsquery('english', $1) || plain as exact from terms),
       q as (select exact, case when $6 and numnode(plain) > 0 then exact || (plain::text || ':*')::tsquery else exact end as query from full_words)
       select d.path, d.title, d.kind, d.tags, d.current_revision_id as revision,
         case when $1 = '' or d.kind in ('image', 'file') then '' else ts_headline('portuguese', {passage},
           case when d.search @@ q.exact then q.exact else q.query end,
           'StartSel=' || chr(1) || ', StopSel=' || chr(2) || ', MaxFragments=2, MaxWords=24, MinWords=8, FragmentDelimiter=" … "') end as snippet
       from documents d cross join q join revisions r on r.id = d.current_revision_id
       where not d.deleted and d.tags @> $3::text[] {matches}
         and not exists (select 1 from unnest($5::text[]) h where starts_with(d.path_key, h))
       order by lower(d.title) = lower($1) desc, starts_with(lower(d.title), lower($1)) desc,
         case when $6 then d.search @@ q.exact end desc,
         case when $1 = '' then 0 when d.search @@ q.exact then ts_rank(d.search, q.exact) else ts_rank(d.search, q.query) end desc,
         d.title limit $4"#,
            passage = without_drawings("left(r.content, 100000)"),
        );
        self.db.json(&statement, &[&words, &folded, &tags, &limit.unwrap_or(20).clamp(1, 50), &hidden, &partial]).await
    }

    /// The documents close to a text that is being written: those that have any of the words
    /// that carry its subject, the ones with more of them first. Not the document itself, whose
    /// path is `except`, and not a template, which is copied and not read. A page comes with the
    /// passage that has the words, without its properties; the source of a drawing is not a
    /// passage. `limit` is 6 when absent, and from 1 to 20.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn related(&self, text: &str, except: &str, limit: Option<i64>, hidden: &[String]) -> Result<Vec<Value>> {
        let words = keywords(text);
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let plain: Vec<String> = words.iter().map(|word| fold(word)).collect();
        // A document with four of the words is closer than one whose title is one of them.
        self.db
            .json(
                &[
                    "with q as (select to_tsquery('portuguese', $1) || to_tsquery('english', $1) || to_tsquery('simple', $2) as query)
       select d.path, d.title, d.kind, d.tags, d.current_revision_id as revision,
         case when d.kind <> 'page' then '' else ts_headline('portuguese',
           left(",
                    &without_drawings(
                        "regexp_replace(left(r.content, 200000), '^---' || chr(10) || '.*?' || chr(10) || '---' || chr(10), '')",
                    ),
                    ", 100000), q.query,
           'StartSel=' || chr(1) || ', StopSel=' || chr(2) || ', MaxFragments=1, MaxWords=24, MinWords=8') end as snippet
       from documents d cross join q join revisions r on r.id = d.current_revision_id
       where not d.deleted and d.search @@ q.query and d.path_key <> $3 and not starts_with(d.path_key, 'templates/')
         and not exists (select 1 from unnest($5::text[]) h where starts_with(d.path_key, h))
       order by (select count(*) from unnest($6::text[], $7::text[]) as w(word, plain)
           where d.search @@ (to_tsquery('portuguese', w.word) || to_tsquery('english', w.word) || to_tsquery('simple', w.plain))) desc,
         ts_rank(d.search, q.query) desc, d.title limit $4",
                ]
                .concat(),
                &[&words.join(" | "), &plain.join(" | "), &fold(except), &limit.unwrap_or(6).clamp(1, 20), &hidden, &words, &plain],
            )
            .await
    }

    /// The live documents, in the order of their numbers, and the links between them, each
    /// pair and relation once: in the order of the number of the document that links, then
    /// of the one that is linked, then of the bytes of the relation, so `Uses` is before
    /// `links`. The order is the same in every database, whatever the order of its language.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn graph(&self) -> Result<Graph> {
        let nodes = self.db.query("select id, path, title, kind from documents where not deleted order by id", &[]).await?;
        let edges = self
            .db
            .query(
                // Each pair and relation once, in one order whatever the database: by the
                // numbers of the two documents, then by the bytes of the relation.
                r#"select l.from_id as "from", l.to_id as "to", l.relation from links l where l.to_id is not null and l.to_id <> l.from_id
       group by l.from_id, l.to_id, l.relation order by l.from_id, l.to_id, l.relation collate "C""#,
                &[],
            )
            .await?;
        Ok(Graph {
            nodes: nodes
                .iter()
                .map(|row| {
                    Ok(Node {
                        id: row.try_get("id")?,
                        path: row.try_get("path")?,
                        title: row.try_get("title")?,
                        kind: row.try_get("kind")?,
                    })
                })
                .collect::<Result<_>>()?,
            edges: edges
                .iter()
                .map(|row| Ok(Edge { from: row.try_get("from")?, to: row.try_get("to")?, relation: row.try_get("relation")? }))
                .collect::<Result<_>>()?,
        })
    }

    /// The live documents and the links from one of them to another: [`Wiki::graph`] without
    /// the links that lead to a deleted document, which no reader is shown. The wiki of a
    /// server keeps it for as long as no document changes, as it keeps the [`Catalog`]: the
    /// nodes in the order of their numbers and the links in the order of [`Wiki::graph`]. A
    /// graph of more than 32 MiB is not kept.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn live_graph(&self) -> Result<Arc<Graph>> {
        let Some(state) = self.state() else { return Ok(Arc::new(live(self.graph().await?))) };
        let shelf = state.part::<Shelf>();
        if let Some(kept) = shelf.graph(self.stamp().await?) {
            return Ok(kept);
        }
        let _one = shelf.drawing.lock().await;
        // The stamp before the graph, as for the catalog.
        let stamp = self.stamp().await?;
        if let Some(kept) = shelf.graph(stamp) {
            return Ok(kept);
        }
        let graph = Arc::new(live(self.graph().await?));
        let bytes = graph.nodes.iter().map(|node| node.path.len() + node.title.len() + node.kind.len() + 80).sum::<usize>()
            + graph.edges.iter().map(|edge| edge.relation.len() + 32).sum::<usize>();
        *shelf.graph.lock().unwrap_or_else(PoisonError::into_inner) = (bytes <= MOST_CATALOG).then(|| (stamp, Arc::clone(&graph)));
        Ok(graph)
    }

    /// What the wiki should have and does not: targets nobody wrote, pages nobody links.
    ///
    /// `hidden` is what a reader does not read ([`crate::principals::Principals::hidden`]).
    /// Nothing of it is counted or named. A link to a document that is hidden is a link to
    /// nothing, as the page of that reader draws it. A link whose target is a path inside a
    /// hidden folder is left out, whether a document is there or not ([`names_a_hidden_folder`]).
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn upkeep(&self, hidden: &[String]) -> Result<Upkeep> {
        // One row for a target and a document that names it, by the target and then by the
        // path, in the order of the database.
        let links = self
            .db
            .query(
                "select l.target, s.path, count(distinct l.from_id)::int as documents
       from links l join documents s on s.id = l.from_id left join documents t on t.id = l.to_id
       where not exists (select 1 from unnest($1::text[]) h where starts_with(s.path_key, h))
       and (l.to_id is null or exists (select 1 from unnest($1::text[]) h where starts_with(t.path_key, h)))
       group by l.target, s.path order by 1, 2",
                &[&hidden],
            )
            .await?;
        let mut wanted: Vec<(String, i32, Vec<String>)> = Vec::new();
        for link in &links {
            let (target, source, documents): (String, String, i32) =
                (link.try_get("target")?, link.try_get("path")?, link.try_get("documents")?);
            if names_a_hidden_folder(&target, &source, hidden) {
                continue;
            }
            match wanted.last_mut() {
                Some((last, count, sources)) if *last == target => {
                    *count += documents;
                    sources.push(source);
                }
                _ => wanted.push((target, documents, vec![source])),
            }
        }
        // The most wanted first, and then by the target: the sort keeps the order of the database.
        wanted.sort_by_key(|(_, count, _)| std::cmp::Reverse(*count));
        let missing = wanted
            .into_iter()
            .map(|(target, count, sources)| json!({ "target": target, "wanted_by": count, "sources": sources }))
            .collect();
        // A template is copied, not read, so nobody is asked to link it.
        let unlinked = self
            .db
            .json(
                "select d.path, d.title, d.kind from documents d where not d.deleted and not starts_with(d.path_key, 'templates/')
       and not exists (select 1 from unnest($1::text[]) h where starts_with(d.path_key, h))
       and not exists (select 1 from links l join documents s on s.id = l.from_id where l.to_id = d.id and l.from_id <> d.id
         and not exists (select 1 from unnest($1::text[]) h where starts_with(s.path_key, h))) order by d.path_key",
                &[&hidden],
            )
            .await?;
        // A page says in its front matter by which day someone reads it again. The ones whose day
        // passed, or comes within two weeks, wait here, the latest first.
        let review = self
            .db
            .json(
                "select d.path, d.title, d.review_on::text as review_on, (d.review_on - current_date)::int as days from documents d
       where not d.deleted and d.review_on <= current_date + 14
       and not exists (select 1 from unnest($1::text[]) h where starts_with(d.path_key, h)) order by d.review_on, d.path_key limit 200",
                &[&hidden],
            )
            .await?;
        // What nobody changed in a year, and that no day of review covers, may no longer be true.
        // A template is not read as a page, and is right for as long as it is used.
        let old = self
            .db
            .json(
                "select d.path, d.title, d.kind, (current_date - r.created_at::date)::int as days from documents d join revisions r on r.id = d.current_revision_id
       where not d.deleted and d.review_on is null and d.kind not in ('image', 'file') and r.created_at < now() - interval '365 days'
       and not starts_with(d.path_key, 'templates/')
       and not exists (select 1 from unnest($1::text[]) h where starts_with(d.path_key, h)) order by r.created_at, d.path_key limit 50",
                &[&hidden],
            )
            .await?;
        Ok(Upkeep { missing, unlinked, review, old })
    }

    /// The server whose modules are told of each change, which is also where this wiki keeps
    /// what it read. A wiki that was made without one keeps nothing.
    pub(crate) fn state(&self) -> Option<&AppState> {
        self.told.as_ref()
    }

    /// What the documents are now, as one value. It is one short statement, and what is kept
    /// under it is always read after it: so what is found under a stamp is never older than
    /// the moment at which the stamp was read.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn stamp(&self) -> Result<Stamp> {
        let row = self.db.one("select coalesce(max(id), 0) as last, 'revisions'::regclass::oid as home from revisions", &[]).await?;
        Ok(Stamp { table: row.try_get("home")?, last: row.try_get("last")? })
    }

    /// The live documents and their former paths. The wiki of a server keeps them for as long
    /// as no document changes: a request then asks the database for the stamp only.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn catalog(&self) -> Result<Arc<Catalog>> {
        let Some(state) = self.state() else { return Ok(Arc::new(self.read_catalog(self.stamp().await?).await?)) };
        let shelf = state.part::<Shelf>();
        if let Some(kept) = shelf.catalog(self.stamp().await?) {
            return Ok(kept);
        }
        let _one = shelf.reading.lock().await;
        // Another request may have read them while this one waited. The stamp is read before
        // the documents, never after: a change between the two is then seen by the next request.
        let stamp = self.stamp().await?;
        if let Some(kept) = shelf.catalog(stamp) {
            return Ok(kept);
        }
        let catalog = Arc::new(self.read_catalog(stamp).await?);
        let keep = (catalog.bytes <= MOST_CATALOG).then(|| Arc::clone(&catalog));
        *shelf.catalog.lock().unwrap_or_else(PoisonError::into_inner) = keep;
        Ok(catalog)
    }

    /// Reads the catalog from the database: the live documents and the paths that documents had.
    async fn read_catalog(&self, stamp: Stamp) -> Result<Catalog> {
        let (rows, former) = tokio::try_join!(
            self.db.query("select id, path, title, kind, current_revision_id from documents where not deleted", &[]),
            former_paths(&self.db)
        )?;
        let mut documents = Vec::with_capacity(rows.len());
        for row in &rows {
            documents.push(LiveDocument {
                id: row.try_get("id")?,
                path: row.try_get("path")?,
                title: row.try_get("title")?,
                kind: row.try_get("kind")?,
                current_revision_id: row.try_get("current_revision_id")?,
            });
        }
        let bytes = documents.iter().map(|one| one.path.len() + one.title.len() + one.kind.len() + 96).sum::<usize>()
            + former.iter().map(|one| one.path.len() + 32).sum::<usize>();
        Ok(Catalog { stamp, documents, former, bytes })
    }

    /// What finds the document that a link names, among the documents that `sees` allows, and
    /// those documents by their number.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn resolver(&self, sees: Sees<'_>) -> Result<(Resolver, HashMap<i32, LiveDocument>)> {
        let catalog = self.catalog().await?;
        let (resolver, places) = catalog.resolver(sees);
        Ok((resolver, places.into_iter().map(|(id, place)| (id, catalog.documents[place].clone())).collect()))
    }

    /// Build a story with the documents it names, among those that `sees` allows.
    ///
    /// # Errors
    /// When the database does not answer, or the story cannot be written for the compiler. A
    /// story that the compiler refuses is not an error.
    pub async fn story(&self, path: &str, content: &str, sees: Sees<'_>) -> Result<StoryResult> {
        let (resolver, by_id) = self.resolver(sees).await?;
        let find = |id: i32| by_id.get(&id).map(|document| Drawn::Kept { path: &document.path, revision: document.current_revision_id });
        self.play(&self.db, path, content, &resolver, &find).await
    }

    /// A story names a file by a path beside it, and a link names a document the same way, so a
    /// file that moved is still found. The compiler gets each one under the name the story wrote.
    async fn play<'d>(
        &self,
        db: &impl Queries,
        path: &str,
        content: &str,
        resolver: &Resolver,
        find: &(dyn Fn(i32) -> Option<Drawn<'d>> + Sync),
    ) -> Result<StoryResult> {
        let files = self.story_files(db, path, content, resolver, find).await?;
        self.stories.build(content, &files).await
    }

    pub(crate) async fn rehearse(&self, path: &str, content: &str, sees: Sees<'_>) -> Result<String> {
        let (resolver, by_id) = self.resolver(sees).await?;
        let find = |id: i32| by_id.get(&id).map(|d| Drawn::Kept { path: &d.path, revision: d.current_revision_id });
        let files = self.story_files(&self.db, path, content, &resolver, &find).await?;
        self.stories.rehearse(content, &files).await
    }

    async fn story_files<'d>(
        &self,
        db: &impl Queries,
        path: &str,
        content: &str,
        resolver: &Resolver,
        find: &(dyn Fn(i32) -> Option<Drawn<'d>> + Sync),
    ) -> Result<HashMap<String, Vec<u8>>> {
        // The documents that the story names, and then their contents, the kept ones in one statement.
        let mut named: Vec<(String, Drawn<'d>)> = Vec::new();
        for name in files_of_story(content) {
            let Some(document) = resolver.resolve(&name, path).and_then(find) else { continue };
            if extension_of(document.path()) == extension_of(&name) {
                named.push((name, document));
            }
        }
        let kept: Vec<i32> = named
            .iter()
            .filter_map(|(_, document)| match document {
                Drawn::Kept { revision, .. } => Some(*revision),
                Drawn::Written { .. } => None,
            })
            .collect();
        let mut contents: HashMap<i32, String> = HashMap::with_capacity(kept.len());
        if !kept.is_empty() {
            for row in db.query("select id, content from revisions where id = any($1)", &[&kept]).await? {
                contents.insert(row.try_get("id")?, row.try_get("content")?);
            }
        }
        let mut files: HashMap<String, Vec<u8>> = HashMap::with_capacity(named.len());
        for (name, document) in named {
            let text: Cow<'_, str> = match document {
                Drawn::Written { content, .. } => Cow::Borrowed(content),
                Drawn::Kept { revision, .. } => match contents.get(&revision) {
                    Some(content) => Cow::Borrowed(content.as_str()),
                    None => continue,
                },
            };
            let kind = kind_of(&name);
            let text = if is_bytes(kind) { Cow::Owned(self.files.whole(kind, &text).await?) } else { text };
            files.insert(name, content_of(kind, &text));
        }
        Ok(files)
    }
}

/// Whether a link written in the document at `source` names a path inside a folder that is
/// hidden from a reader: one of the paths that the link tries ([`Sought`]) is under a rule
/// of `hidden` that is a folder, which ends in `/`.
///
/// It reads the text of the link and never asks whether a document is there. So a reader's
/// list of what is linked and not written leaves out `[[staff/Pay]]` and `[[staff/Nothing]]`
/// alike when `staff/` is closed: no path of the folder is in the answer, and the list does
/// not say which of the two exists. A link by a name alone, such as `[[Pay]]`, names no
/// folder, and neither does a rule about one page.
///
/// ```
/// use wiki_pp_server::wiki::names_a_hidden_folder;
/// let hidden = ["staff/".to_owned(), "desk/private/".to_owned(), "board/plan.md".to_owned()];
/// assert!(names_a_hidden_folder("staff/Pay", "Home.md", &hidden));
/// assert!(names_a_hidden_folder(" /STAFF/Páy ", "notes/Index.md", &hidden));
/// assert!(names_a_hidden_folder("private/Plan", "desk/Index.md", &hidden));
/// assert!(!names_a_hidden_folder("private/Plan", "Home.md", &hidden));
/// assert!(!names_a_hidden_folder("Pay", "Home.md", &hidden));
/// assert!(!names_a_hidden_folder("staff", "Home.md", &hidden));
/// assert!(!names_a_hidden_folder("board/Plan", "Home.md", &hidden));
/// ```
#[must_use]
pub fn names_a_hidden_folder(target: &str, source: &str, hidden: &[String]) -> bool {
    let folders = || hidden.iter().filter(|rule| rule.ends_with('/'));
    folders().next().is_some()
        && Sought::of(target, source)
            .is_some_and(|sought| sought.candidates.iter().any(|path| folders().any(|folder| path.starts_with(folder.as_str()))))
}

/// The paths that live documents had before they moved, the oldest first.
async fn former_paths(db: &impl Queries) -> Result<Vec<Former>> {
    let rows = db
        .query(
            "select r.path, r.document_id as id from revisions r join documents d on d.id = r.document_id
     where not d.deleted and r.path <> d.path order by r.id",
            &[],
        )
        .await?;
    rows.iter().map(|row| Ok(Former { path: row.try_get("path")?, id: row.try_get("id")? })).collect()
}

/// The documents within some steps of one, with the links between them, in both directions.
///
/// ```
/// use wiki_pp_server::wiki::{Edge, Graph, Node, walk};
/// let node = |id: i32, path: &str| Node { id, path: path.to_owned(), title: path.to_owned(), kind: "page".to_owned() };
/// let edge = |from: i32, to: i32| Edge { from, to, relation: "links".to_owned() };
/// let graph = Graph { nodes: vec![node(1, "a.md"), node(2, "b.md"), node(3, "c.md")], edges: vec![edge(1, 2), edge(2, 3)] };
/// let near = walk(&graph, 3, 1);
/// assert_eq!(near.documents.iter().map(|one| one.path.as_str()).collect::<Vec<_>>(), ["c.md", "b.md"]);
/// assert_eq!(walk(&graph, 3, 2).links.len(), 2);
/// ```
#[must_use]
pub fn walk(graph: &Graph, center: i32, depth: u32) -> Neighbors {
    let mut reached: HashMap<i32, u32> = HashMap::from([(center, 0)]);
    for step in 1..=depth {
        for Edge { from, to, .. } in &graph.edges {
            for (here, there) in [(from, to), (to, from)] {
                if reached.get(here) == Some(&(step - 1)) && !reached.contains_key(there) {
                    reached.insert(*there, step);
                }
            }
        }
    }
    let by_id: HashMap<i32, &Node> = graph.nodes.iter().map(|node| (node.id, node)).collect();
    let mut documents: Vec<Reached> = graph
        .nodes
        .iter()
        .filter_map(|node| {
            reached.get(&node.id).map(|steps| Reached {
                path: node.path.clone(),
                title: node.title.clone(),
                kind: node.kind.clone(),
                steps: *steps,
            })
        })
        .collect();
    // The order of the documents stays between two that are as far.
    documents.sort_by_key(|document| document.steps);
    let path_of = |id: &i32| by_id.get(id).map(|node| node.path.clone());
    let links = graph
        .edges
        .iter()
        .filter(|edge| reached.contains_key(&edge.from) && reached.contains_key(&edge.to))
        .map(|edge| Linked { from: path_of(&edge.from), relation: edge.relation.clone(), to: path_of(&edge.to) })
        .collect();
    Neighbors { documents, links }
}
