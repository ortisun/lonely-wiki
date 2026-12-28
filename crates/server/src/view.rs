//! The wiki as one person or agent may see it. The screens and the tools for agents read only
//! through a view, so a folder that is closed to someone is closed in every answer: the pages,
//! the search, the graph, the history, the changes, the stories and the export. What is hidden
//! is answered as what does not exist.
//!
//! The addresses that need only a view, which this module owns:
//!
//! | Address | Who | What |
//! |---|---|---|
//! | `GET /api/documents` | anyone who reads | The live documents. |
//! | `GET /api/history?path=` | signed in | The versions of a document. |
//! | `GET /api/revisions/{id}` | signed in | One version, with its content. |
//! | `POST /api/revisions/{id}/restore` | who publishes there | Publishes again the content of a version. |
//! | `GET /api/search?q=` | anyone who reads | The documents that have some words. |
//! | `GET /api/graph` | anyone who reads | The documents and the links between them. |
//! | `GET /api/changes?status=` | signed in | The last 200 changes. |
//! | `POST /api/changes` | a proposer | Publishes or proposes a change. |
//! | `POST /api/check` | a proposer | Says what is wrong with some edits, and saves nothing. |
//! | `POST /api/move-preview` | a proposer | Plans moves and reference rewrites, and saves nothing. |
//! | `GET /api/changes/{id}` | signed in | A change with its edits. |
//! | `POST /api/changes/{id}/approve`, `POST /api/changes/{id}/reject` | an editor who is a person | Decides a proposal. |
//! | `GET /raw/{revision}` | anyone who reads | The bytes of an image or of a file. |
//!
//! A handler takes a [`View`] as it takes [`crate::auth::User`], and the view asks the
//! principals what is hidden from who asks.
//!
//! **What a view keeps.** What finds the documents that the links of a page name, among those
//! that a reader may see, is kept under the state of the documents and the list of what is
//! closed to the reader ([`Sight`]). Both are read from the database in the request that uses
//! it. Two people share one only when exactly the same folders and pages are closed to both,
//! and then they see the same documents.
//!
//! Its tests: `crates/server/tests/view.rs`, the closed folders of
//! `crates/server/tests/groups.rs`, and `crates/server/tests/kept.rs` for what is kept.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use axum::Router;
use axum::extract::{FromRequestParts, Path, RawQuery};
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use lonely_wiki_core::js::{encode_uri_component, trim};
use lonely_wiki_core::{
    Kind, ReferenceNotice, Resolver, RewriteInput, check_path, diagram_blocks, extension_of, extract, file_type, fold, image_type,
    rewrite_references,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::auth::{User, number, query};
use crate::db::{Kept, Queries as _, json_answer};
use crate::errors::{Error, Result};
use crate::files::content_of;
use crate::input::{Input, MOST_BYTES, Schema, array, boolean, int, object, one_of, string};
use crate::principals::{Principal, Role, covers, require_role};
use crate::state::{AppState, Part};
use crate::stories::StoryResult;
use crate::wiki::{
    self, Catalog, ChangeView, Content, EditInput, EditReport, Graph, Listing, LiveDocument, Neighbors, News, Saved, Stamp, Submit, Upkeep,
    Wiki, may_publish, protected_among, walk,
};

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/documents", get(documents))
        .route("/api/history", get(history))
        .route("/api/revisions/{id}", get(revision))
        .route("/api/revisions/{id}/restore", post(restore))
        .route("/api/search", get(search))
        .route("/api/graph", get(graph))
        .route("/api/changes", get(changes).post(submit))
        .route("/api/check", post(check))
        .route("/api/move-preview", post(move_preview))
        .route("/api/changes/{id}", get(change))
        .route("/api/changes/{id}/approve", post(approve))
        .route("/api/changes/{id}/reject", post(reject))
        .route("/raw/{revision}", get(raw))
}

const MOST_MOVES: usize = 8;

/// One move whose reference-preserving edits are to be planned.
#[derive(Debug, Clone, Deserialize)]
struct ProposedMove {
    path: String,
    new_path: String,
    base_revision: i64,
}

/// Both request shapes are read together so a request cannot silently send both of them.
#[derive(Debug, Deserialize)]
struct MovePreviewInput {
    path: Option<String>,
    new_path: Option<String>,
    base_revision: Option<i64>,
    moves: Option<Vec<ProposedMove>>,
}

#[derive(Debug, Clone, Serialize)]
struct PreviewEdit {
    action: wiki::Action,
    path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    new_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
    base_revision: i64,
    /// The exact current text, present whenever `content` is present. The client uses it for
    /// the confirmation diff and removes it before sending the ordinary change input.
    #[serde(skip_serializing_if = "Option::is_none")]
    before: Option<String>,
}

impl PreviewEdit {
    fn input(&self) -> EditInput {
        EditInput {
            action: self.action,
            path: self.path.clone(),
            new_path: self.new_path.clone(),
            content: self.content.clone(),
            base_revision: Some(self.base_revision),
        }
    }
}

#[derive(Debug, Serialize)]
struct MovePreview {
    edits: Vec<PreviewEdit>,
    reports: Vec<EditReport>,
    may_publish: bool,
    move_revision: i32,
}

/// The wiki as one person or agent may see it.
#[derive(Debug, Clone)]
pub struct View {
    wiki: Wiki,
    user: Principal,
    hidden: Vec<String>,
}

/// A change as a reader sees it, with the document of it that only some people change, when
/// the reader is not one of them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SeenChange {
    /// The change, with the edits that the reader may see.
    #[serde(flatten)]
    pub change: ChangeView,
    /// The first path of it that only some people change, and the reader is not among them.
    pub protected: Option<String>,
}

/// The documents that a reader may see, as links find them: what [`Finder`] asks. It is made
/// from the catalog of the wiki with [`View::sees`], and holds no document that is closed to
/// the reader.
#[derive(Debug)]
struct Sight {
    catalog: Arc<Catalog>,
    resolver: Resolver,
    /// Where each document that the reader sees is in the catalog, by its number.
    places: HashMap<i32, usize>,
}

/// The sights that a server keeps, each under the state of the documents and what is closed
/// to its reader: at most 32 MiB of them, the ones used longest ago leaving first.
struct Sights(Kept<(Stamp, Vec<String>), Arc<Sight>>);

impl Part for Sights {
    fn open(_state: &AppState) -> Self {
        Self(Kept::new(32 * 1024 * 1024))
    }
}

/// What finds the document that a link of a page names, among those that a reader may see.
#[derive(Debug)]
pub struct Finder {
    sight: Arc<Sight>,
    path: String,
}

impl Finder {
    /// The path of the page whose links this finds.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The document that a target names, as the page at the path of this finder writes it.
    #[must_use]
    pub fn find(&self, target: &str) -> Option<&LiveDocument> {
        let place = self.sight.places.get(&self.sight.resolver.resolve(target, &self.path)?)?;
        self.sight.catalog.documents().get(*place)
    }
}

impl FromRequestParts<AppState> for View {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self> {
        let User(user) = User::from_request_parts(parts, state).await?;
        of(state, user).await
    }
}

/// The view of someone on the wiki of a server: `new View(wiki, user, await
/// principals.hidden(user))`.
///
/// # Errors
/// When the database does not answer.
pub async fn of(state: &AppState, user: Principal) -> Result<View> {
    let hidden = state.principals().hidden(&user).await?;
    Ok(View::new(wiki::of(state), user, hidden))
}

impl View {
    /// The view of someone on a wiki. `hidden` are the closed folders this user does not read,
    /// folded, each with its last slash, and the closed pages.
    #[must_use]
    pub fn new(wiki: Wiki, user: Principal, hidden: Vec<String>) -> Self {
        Self { wiki, user, hidden }
    }

    /// Who reads through this view.
    #[must_use]
    pub fn user(&self) -> &Principal {
        &self.user
    }

    /// The closed folders this user does not read, folded, each with its last slash.
    #[must_use]
    pub fn hidden(&self) -> &[String] {
        &self.hidden
    }

    /// A visitor reads what is published now: nothing deleted, and no version before it.
    fn visitor(&self) -> bool {
        self.user.is_visitor()
    }

    /// Whether this reader may see a path.
    #[must_use]
    pub fn sees(&self, path: &str) -> bool {
        // Nothing is closed to this reader, so no path has to be folded to know it.
        if self.hidden.is_empty() {
            return true;
        }
        let key = fold(path);
        !self.hidden.iter().any(|rule| covers(rule, &key))
    }

    /// Whether a row has a path, and this reader may see it.
    fn sees_row(&self, row: &Value) -> bool {
        row["path"].as_str().is_some_and(|path| self.sees(path))
    }

    /// The live documents that this reader may see.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn list(&self) -> Result<Vec<Value>> {
        self.listed().await?.values()
    }

    /// [`View::list`] as the wiki keeps it ([`Wiki::listed`]), without the documents that
    /// this reader may not see.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn listed(&self) -> Result<Listing> {
        let mut listing = self.wiki.listed().await?;
        if !self.hidden.is_empty() {
            listing.keep(&|path| self.sees(path));
        }
        Ok(listing)
    }

    /// What finds the documents that the links of a page name ([`View::finder`]), for the live
    /// document that this reader may see and that `is` says yes to: the document is found in
    /// what the wiki keeps for its links, without reading the list, and the state of the
    /// documents is asked once for both. When several documents are, which one is not said.
    /// The document is still to be read through the view.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn finder_where(&self, is: impl Fn(&str) -> bool) -> Result<Option<Finder>> {
        let sight = self.sight().await?;
        let documents = sight.catalog.documents();
        let path = sight
            .places
            .values()
            .filter_map(|place| documents.get(*place))
            .find(|document| is(&document.path))
            .map(|document| document.path.clone());
        Ok(path.map(|path| Finder { sight, path }))
    }

    /// How many live documents this reader may see: the length of [`View::list`], counted in
    /// the documents that the wiki keeps for its links, without reading the list.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn count(&self) -> Result<usize> {
        Ok(self.sight().await?.places.len())
    }

    /// A document, with its content.
    ///
    /// # Errors
    /// 404 when the wiki has no document there, when this reader may not see it, and for a
    /// visitor when it is deleted.
    pub async fn read(&self, path: &str) -> Result<Value> {
        let missing = || Error::wiki(404, format!("There is no document at `{path}`."));
        if !self.sees(path.trim_start_matches('/')) {
            return Err(missing());
        }
        let document = self.wiki.read(path).await?;
        if !self.sees_row(&document) || (self.visitor() && document["deleted"] == true) {
            return Err(missing());
        }
        Ok(document)
    }

    /// What a document names. A document that is hidden looks like one that nobody wrote.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn outgoing(&self, id: i32) -> Result<Vec<Value>> {
        let mut links = self.wiki.outgoing(id).await?;
        for link in &mut links {
            if link["path"].as_str().is_some_and(|path| !path.is_empty() && !self.sees(path)) {
                for key in ["path", "title", "kind", "revision"] {
                    link[key] = Value::Null;
                }
            }
        }
        Ok(links)
    }

    /// The documents that name a document, among those that this reader may see.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn backlinks(&self, id: i32) -> Result<Vec<Value>> {
        let mut links = self.wiki.backlinks(id).await?;
        links.retain(|link| self.sees_row(link));
        Ok(links)
    }

    /// Who wrote a document first and when, and how many versions of it this reader may see.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn origin(&self, document: &Value) -> Result<Value> {
        let id = document["id"].as_i64().and_then(|id| i32::try_from(id).ok()).unwrap_or_default();
        let (first, versions) = if self.hidden.is_empty() {
            // Nothing is closed to this reader, so every version counts: the database gives
            // the first one and their number.
            let first = self.wiki.first(id).await?;
            let versions = first.as_ref().and_then(|first| first["revisions"].as_u64()).unwrap_or(0);
            (first, versions)
        } else {
            // A version written in a folder that is closed to the reader is not theirs to count.
            let mut seen = self.wiki.written(id).await?;
            seen.retain(|one| self.sees_row(one));
            let versions = seen.len() as u64;
            (seen.pop(), versions)
        };
        let first = first.as_ref();
        let of = |first_key: &str, document_key: &str| match first.map(|first| &first[first_key]) {
            Some(value) if !value.is_null() => value.clone(),
            _ => document[document_key].clone(),
        };
        Ok(json!({
            "created_at": of("created_at", "updated_at"),
            "created_by": of("author", "author"),
            "created_by_kind": first.map(|first| &first["author_kind"]).filter(|kind| !kind.is_null()).cloned().unwrap_or_else(|| json!("person")),
            "revisions": if self.visitor() { Value::Null } else { json!(versions) },
        }))
    }

    /// The versions of a document. A version written while the document was in a closed folder
    /// stays closed after it moves out.
    ///
    /// # Errors
    /// What [`View::read`] refuses.
    pub async fn history(&self, path: &str) -> Result<Vec<Value>> {
        let document = self.read(path).await?;
        let id = document["id"].as_i64().and_then(|id| i32::try_from(id).ok()).unwrap_or_default();
        let mut history = self.wiki.history(id).await?;
        history.retain(|one| self.sees_row(one));
        Ok(history)
    }

    /// One version of a document, with its content.
    ///
    /// # Errors
    /// 404 when the wiki has no such revision, when it was written where this reader may not
    /// see, when its document is there now, and for a visitor when it is not the current one.
    pub async fn revision(&self, id: i32) -> Result<Value> {
        let revision = self.wiki.revision(id).await?;
        let sees = |key: &str| revision[key].as_str().is_some_and(|path| self.sees(path));
        if !sees("path") || !sees("document_path") || (self.visitor() && revision["current"] != true) {
            return Err(Error::wiki(404, format!("There is no revision {id}.")));
        }
        Ok(revision)
    }

    /// Whether [`View::revision`] gives this version to this reader, asked without reading
    /// its content: the same three questions about the same row. It does not say whether the
    /// storage of a file would give its bytes.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn reads_revision(&self, id: i32) -> Result<bool> {
        let Some((path, document_path, current)) = self.wiki.revision_place(id).await? else { return Ok(false) };
        Ok(self.sees(&path) && self.sees(&document_path) && (current || !self.visitor()))
    }

    /// Every live document that this reader may see, with its content, to leave as files.
    ///
    /// # Errors
    /// What [`Wiki::contents`] refuses.
    pub async fn contents(&self) -> Result<Vec<Content>> {
        let mut contents = self.wiki.contents().await?;
        contents.retain(|document| self.sees(&document.path));
        Ok(contents)
    }

    /// The documents that have some words, among those that this reader may see.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn search(&self, words: &str, limit: Option<i64>) -> Result<Vec<Value>> {
        self.wiki.search(words, limit, &self.hidden).await
    }

    /// The documents close to a text that this reader writes at `path`.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn related(&self, text: &str, path: &str, limit: Option<i64>) -> Result<Vec<Value>> {
        self.wiki.related(text, path, limit, &self.hidden).await
    }

    /// The documents that this reader may see, and the links between them.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn graph(&self) -> Result<Graph> {
        Ok(Graph::clone(&*self.seen_graph().await?))
    }

    /// [`View::graph`], shared: the graph that the wiki keeps when nothing is closed to this
    /// reader, and otherwise what the reader may see of it, made for this request.
    async fn seen_graph(&self) -> Result<Arc<Graph>> {
        let whole = self.wiki.live_graph().await?;
        if self.hidden.is_empty() {
            return Ok(whole);
        }
        let nodes: Vec<_> = whole.nodes.iter().filter(|node| self.sees(&node.path)).cloned().collect();
        let ids: HashSet<i32> = nodes.iter().map(|node| node.id).collect();
        let edges = whole.edges.iter().filter(|edge| ids.contains(&edge.from) && ids.contains(&edge.to)).cloned().collect();
        Ok(Arc::new(Graph { nodes, edges }))
    }

    /// The documents within some steps of one, with the links between them.
    ///
    /// # Errors
    /// What [`View::read`] refuses.
    pub async fn neighbors(&self, path: &str, steps: u32) -> Result<Neighbors> {
        let (center, graph) = tokio::join!(self.read(path), self.seen_graph());
        let (center, graph) = (center?, graph?);
        let id = center["id"].as_i64().and_then(|id| i32::try_from(id).ok()).unwrap_or_default();
        Ok(walk(&graph, id, steps))
    }

    /// What the wiki should have and does not, as this reader may know it.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn upkeep(&self) -> Result<Upkeep> {
        self.wiki.upkeep(&self.hidden).await
    }

    /// What finds the document that a link of the page at `path` names, among those that this
    /// reader may see.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn finder(&self, path: &str) -> Result<Finder> {
        Ok(Finder { sight: self.sight().await?, path: path.to_owned() })
    }

    /// The documents that this reader may see, as links find them: kept under the state of
    /// the documents and what is closed to the reader, both read in this request.
    async fn sight(&self) -> Result<Arc<Sight>> {
        let catalog = self.wiki.catalog().await?;
        let make = || {
            let (resolver, places) = catalog.resolver(&|path| self.sees(path));
            Arc::new(Sight { catalog: Arc::clone(&catalog), resolver, places })
        };
        let Some(state) = self.wiki.state() else { return Ok(make()) };
        // What is closed to the reader, in one order whatever order the database gave it in.
        let mut closed = self.hidden.clone();
        closed.sort_unstable();
        let key = (catalog.stamp(), closed);
        let sights = state.part::<Sights>();
        if let Some(sight) = sights.0.get(&key) {
            return Ok(sight);
        }
        let sight = make();
        // The names by which links find a document take about three times its path and title.
        let bytes = 4 * catalog.bytes() + key.1.iter().map(String::len).sum::<usize>();
        // The sights of a state of the documents that is gone are never asked for again.
        sights.0.keep_only(|(stamp, _)| *stamp == key.0);
        sights.0.put(key, Arc::clone(&sight), bytes);
        Ok(sight)
    }

    /// The story as it is published, for whoever may not ask to build another text: the story
    /// of a document, or the story written in a page, named by the number of its block among
    /// the diagrams of the page (`diagram_blocks` of the core, counted from zero). The text
    /// that is built is the one of the published page, never one that the reader sends.
    ///
    /// # Errors
    /// What [`View::read`] refuses, and 404 when the document, or the block of the page, is
    /// not a story.
    pub async fn published(&self, path: &str, block: Option<usize>) -> Result<StoryResult> {
        let document = self.read(path).await?;
        let (path, content) = (document["path"].as_str().unwrap_or_default(), document["content"].as_str().unwrap_or_default());
        let Some(block) = block else {
            if document["kind"] != "lonely-chart" {
                return Err(Error::wiki(404, format!("`{path}` is not a story.")));
            }
            return self.story(path, content).await;
        };
        let story = (document["kind"] == "page").then(|| diagram_blocks(content).into_iter().nth(block)).flatten();
        match story.filter(|story| story.kind == Kind::LonelyChart) {
            Some(story) => self.story(path, &story.content).await,
            None => Err(Error::wiki(404, format!("The diagram {block} of `{path}` is not a story."))),
        }
    }

    /// Build a story with the documents it names, among those that this reader may see.
    ///
    /// # Errors
    /// What [`Wiki::story`] refuses.
    pub async fn story(&self, path: &str, content: &str) -> Result<StoryResult> {
        self.wiki.story(path, content, &|path| self.sees(path)).await
    }

    /// Whether the compiler of lonely-chart is here to check a story. Without it a story is
    /// saved as it is written.
    #[must_use]
    pub fn stories_checked(&self) -> bool {
        self.wiki.stories().available()
    }

    /// The last published changes as this reader may be told them: the feed of a public wiki.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn news(&self, most: Option<usize>) -> Result<Vec<News>> {
        self.wiki.news(&|path| self.sees(path), most).await
    }

    /// The changes with a document that this reader may see.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn changes(&self, status: Option<&str>) -> Result<Vec<Value>> {
        self.wiki.changes(status, &|path| self.sees(path)).await
    }

    /// A change, with the document of it that only some people change, when the reader is not
    /// one of them.
    ///
    /// # Errors
    /// 404 when the wiki has no such change, or this reader may see none of its edits.
    pub async fn change(&self, id: i32) -> Result<SeenChange> {
        let change = self.wiki.change(id, &|path| self.sees(path)).await?;
        let paths = change.edits.iter().flat_map(|edit| [edit.path.as_str(), edit.new_path.as_deref().unwrap_or(&edit.path)]);
        let protected = protected_among(&self.user, paths).map(str::to_owned);
        Ok(SeenChange { change, protected })
    }

    /// Plan moves and the textual edits that preserve every reference the reader may change.
    /// The link index, rather than hidden content, is enough to refuse generically when a
    /// reference in a closed document would change. Nothing is written.
    async fn move_preview(&self, proposed: Vec<ProposedMove>) -> Result<MovePreview> {
        const MOST_REFERENCES: usize = 100_000;
        const MOST_SOURCE_BYTES: i64 = 8 * 1024 * 1024;

        if proposed.is_empty() || proposed.len() > MOST_MOVES {
            return Err(Error::wiki(400, format!("A move preview has 1 to {MOST_MOVES} moves.")));
        }

        let catalog = self.wiki.catalog().await?;
        let mut paths = HashMap::new();
        for document in catalog.documents() {
            paths.insert(fold(&document.path), document);
        }

        let mut moved = HashMap::new();
        let mut moves = Vec::with_capacity(proposed.len());
        let mut sources = HashSet::new();
        let mut destinations = HashSet::new();
        for one in proposed {
            let path = check_path(&one.path).map_err(|problem| Error::wiki(400, problem))?;
            let new_path = check_path(&one.new_path).map_err(|problem| Error::wiki(400, problem))?;
            let path_key = fold(&path);
            let new_key = fold(&new_path);
            if path_key == new_key {
                return Err(Error::wiki(400, format!("`{path}` already has that path.")));
            }
            if !sources.insert(path_key.clone()) {
                return Err(Error::wiki(400, format!("The preview moves `{path}` twice.")));
            }
            if !destinations.insert(new_key.clone()) {
                return Err(Error::wiki(400, format!("Two moves have the destination `{new_path}`.")));
            }
            // Closed folder names are not secret, and this is the same refusal as an ordinary
            // edit. Check both sides before looking up the source document.
            self.require_open(&[EditInput {
                action: wiki::Action::Write,
                path: path.clone(),
                new_path: Some(new_path.clone()),
                content: None,
                base_revision: Some(one.base_revision),
            }])?;
            let Some(document) = paths.get(&path_key).copied().filter(|document| self.sees(&document.path)) else {
                return Err(Error::wiki(404, format!("There is no document at `{path}`.")));
            };
            if i64::from(document.current_revision_id) != one.base_revision {
                return Err(Error::with_details(
                    409,
                    format!("`{path}` changed after the revision used for this preview."),
                    json!({"code": "stale", "path": path}),
                ));
            }
            moved.insert(document.id, new_path.clone());
            moves.push((document.clone(), path, new_path, one.base_revision));
        }

        // A destination occupied by another live document cannot be represented safely. A
        // destination that is itself one of the sources permits swaps and longer cycles.
        let moved_ids: HashSet<i32> = moved.keys().copied().collect();
        for (_, _, new_path, _) in &moves {
            if let Some(occupant) = paths.get(&fold(new_path))
                && !moved_ids.contains(&occupant.id)
            {
                return Err(Error::with_details(
                    409,
                    format!("A document already exists at `{new_path}`."),
                    json!({"code": "occupied", "path": new_path}),
                ));
            }
        }

        let (before_seen, _) = catalog.resolver(&|path| self.sees(path));
        let after_seen = catalog.resolver_after(&|path| self.sees(path), &moved);
        let (before_all, _) = catalog.resolver(&|_| true);
        let after_all = catalog.resolver_after(&|_| true, &moved);

        // Read only the reference index first. It has targets and source paths, but no document
        // content. This lets an ACL refusal happen before any text is loaded.
        let link_rows = self
            .wiki
            .db()
            .query(
                "select l.from_id, l.target, l.relation, s.path from links l join documents s on s.id = l.from_id where not s.deleted order by l.id limit $1",
                &[&i64::try_from(MOST_REFERENCES + 1).unwrap_or(i64::MAX)],
            )
            .await?;
        if link_rows.len() > MOST_REFERENCES {
            return Err(Error::wiki(409, "This wiki has too many references to guarantee a safe move preview."));
        }

        // Analyze every moved textual source even when its extraction produced no indexed
        // links. This catches malformed structured formats and outgoing references whose
        // relative meaning depends on the source path.
        let mut affected = moved_ids.clone();
        let mut expected = HashMap::<i32, HashSet<(String, i32)>>::new();
        for row in &link_rows {
            let source_id: i32 = row.try_get("from_id")?;
            let source_before: String = row.try_get("path")?;
            let target: String = row.try_get("target")?;
            let source_after = moved.get(&source_id).map_or(source_before.as_str(), String::as_str);
            let found_before = before_all.resolve(&target, &source_before);
            let found_after = after_all.resolve(&target, source_after);
            if let Some(id) = found_before.or(found_after) {
                expected.entry(source_id).or_default().insert((row.try_get("relation")?, id));
            }
            let changes =
                moved.contains_key(&source_id) || found_before != found_after || found_before.is_some_and(|id| moved.contains_key(&id));
            if !changes {
                continue;
            }
            // Removing hidden documents from a resolver can make the same spelling select a
            // different visible document. Never let the rewriting core mistake that document
            // for the hidden target, before or after the moves.
            if before_seen.resolve(&target, &source_before) != found_before || after_seen.resolve(&target, source_after) != found_after {
                return Err(Error::with_details(
                    409,
                    "The moves could retarget a reference whose destination is closed to you, so their integrity cannot be guaranteed.",
                    json!({"code":"closed"}),
                ));
            }
            if !self.sees(&source_before) {
                return Err(Error::with_details(
                    409,
                    "The moves could change a reference in content that is closed to you, so their integrity cannot be guaranteed.",
                    json!({"code":"closed"}),
                ));
            }
            affected.insert(source_id);
        }

        // Every moved document is one edit. Every other affected source can add one more.
        let most_edits = moved_ids.len() + affected.difference(&moved_ids).count();
        if most_edits > 100 {
            return Err(Error::wiki(409, "The moves would require more than 100 edits, which one change cannot hold."));
        }

        let affected_ids: Vec<i32> = affected.iter().copied().collect();
        if !affected_ids.is_empty() {
            let bytes: i64 = self
                .wiki
                .db()
                .one(
                    "select coalesce(sum(octet_length(r.content)), 0)::bigint as bytes from documents d join revisions r on r.id = d.current_revision_id where d.id = any($1) and d.kind not in ('image', 'file')",
                    &[&affected_ids],
                )
                .await?
                .try_get("bytes")?;
            if bytes > MOST_SOURCE_BYTES {
                return Err(Error::wiki(409, "The documents affected by these moves are too large for one safe preview."));
            }
        }
        let content_rows = self
            .wiki
            .db()
            .query(
                "select d.id, d.path, d.kind, d.current_revision_id, r.content from documents d join revisions r on r.id = d.current_revision_id where d.id = any($1) and not d.deleted and d.kind not in ('image', 'file') order by d.path_key",
                &[&affected_ids],
            )
            .await?;

        let mut rewrites = HashMap::new();
        let mut notices = Vec::new();
        for row in &content_rows {
            let id: i32 = row.try_get("id")?;
            let source_before: String = row.try_get("path")?;
            let source_after = moved.get(&id).map_or(source_before.as_str(), String::as_str);
            let kind_name: String = row.try_get("kind")?;
            let kind: Kind = kind_name.parse().map_err(Error::internal)?;
            let content: String = row.try_get("content")?;
            let rewritten = rewrite_references(RewriteInput {
                kind,
                content: &content,
                source_before: &source_before,
                source_after,
                before: &before_seen,
                after: &after_seen,
            })
            .map_err(|problem| Error::wiki(422, format!("`{source_before}` cannot be rewritten safely: {}", problem.message)))?;
            // A syntactically valid change can still silently break a relation, e.g. when
            // quoting in structured data changes its meaning. Re-read exactly what would be
            // saved with the ordinary indexer, comparing identities across the whole wiki.
            let checked = extract(kind, source_after, rewritten.content.as_deref().unwrap_or(&content));
            let resolved: HashSet<_> = checked
                .links
                .into_iter()
                .filter_map(|link| after_all.resolve(&link.target, source_after).map(|target| (link.relation, target)))
                .collect();
            if !checked.problems.is_empty() || resolved != expected.remove(&id).unwrap_or_default() {
                return Err(Error::with_details(
                    422,
                    format!("The move cannot preserve all references in `{source_before}`."),
                    json!({"code": "references", "path": source_before}),
                ));
            }
            for notice in rewritten.notices {
                let ReferenceNotice::BecameResolved { target, .. } = notice;
                notices.push((id, format!("The reference `{target}` would resolve after these moves.")));
            }
            if let Some(content_after) = rewritten.content {
                rewrites.insert(id, (source_before, content, content_after, i64::from(row.try_get::<_, i32>("current_revision_id")?)));
            }
        }

        let mut edits = Vec::with_capacity(most_edits);
        for (document, path, new_path, base_revision) in moves {
            let rewrite = rewrites.remove(&document.id);
            edits.push(PreviewEdit {
                action: wiki::Action::Write,
                path,
                new_path: Some(new_path),
                content: rewrite.as_ref().map(|(_, _, after, _)| after.clone()),
                base_revision,
                before: rewrite.map(|(_, before, _, _)| before),
            });
        }
        for (id, (path, before, content, base_revision)) in rewrites {
            debug_assert!(!moved_ids.contains(&id));
            edits.push(PreviewEdit {
                action: wiki::Action::Write,
                path,
                new_path: None,
                content: Some(content),
                base_revision,
                before: Some(before),
            });
        }
        edits.sort_by(|left, right| {
            // Keep requested moves first, in their request order; sort only the generated
            // backlink rewrites. A move always has `new_path`.
            match (left.new_path.is_some(), right.new_path.is_some()) {
                (true, false) => std::cmp::Ordering::Less,
                (false, true) => std::cmp::Ordering::Greater,
                (false, false) => fold(&left.path).cmp(&fold(&right.path)),
                (true, true) => std::cmp::Ordering::Equal,
            }
        });

        // A change between the catalog and the content read would make the two resolvers an
        // answer about another state. Ask the caller to preview again instead of guessing.
        if self.wiki.stamp().await? != catalog.stamp() {
            return Err(Error::wiki(409, "The wiki changed while the moves were being previewed. Preview them again."));
        }

        let inputs: Vec<EditInput> = edits.iter().map(PreviewEdit::input).collect();
        let mut reports = self.check(inputs).await?;
        for (id, warning) in notices {
            let path = catalog.documents().iter().find(|document| document.id == id).map(|document| document.path.as_str());
            let place = path.and_then(|path| edits.iter().position(|edit| edit.path == path)).unwrap_or(0);
            if let Some(report) = reports.get_mut(place) {
                report.warnings.push(warning);
            }
        }
        let paths: Vec<&str> = edits.iter().flat_map(|edit| [Some(edit.path.as_str()), edit.new_path.as_deref()]).flatten().collect();
        let preview =
            MovePreview { may_publish: may_publish(&self.user, &paths), move_revision: catalog.stamp().revision(), edits, reports };
        if serde_json::to_vec(&preview).map_err(Error::internal)?.len() > MOST_BYTES {
            return Err(Error::wiki(409, "The move preview is larger than the API can safely confirm as one change."));
        }
        Ok(preview)
    }

    /// Say what is wrong with some edits, without saving anything.
    ///
    /// # Errors
    /// 403 when an edit is in a folder that is closed to this reader, and what [`Wiki::check`]
    /// refuses.
    pub async fn check(&self, edits: Vec<EditInput>) -> Result<Vec<EditReport>> {
        self.require_open(&edits)?;
        self.wiki.check(edits, &|path| self.sees(path)).await
    }

    /// Save a change: published now, or proposed for a review.
    ///
    /// # Errors
    /// 403 when an edit is in a folder that is closed to this reader, and what
    /// [`Wiki::submit`] refuses.
    pub async fn submit(&self, input: Submit) -> Result<Saved> {
        self.submit_at(input, None).await
    }

    /// Save a change only if the wiki is still at the revision of its move preview.
    async fn submit_at(&self, input: Submit, move_revision: Option<i32>) -> Result<Saved> {
        self.require_open(&input.edits)?;
        self.wiki.submit_at(&self.user, input, &|path| self.sees(path), move_revision).await
    }

    /// Publish a proposal.
    ///
    /// # Errors
    /// 403 when the change also touches what this reader may not see, or a document that only
    /// some people change, and what [`Wiki::approve`] refuses.
    pub async fn approve(&self, id: i32, note: &str) -> Result<()> {
        self.approve_at(id, note, None).await
    }

    async fn approve_at(&self, id: i32, note: &str, move_revision: Option<i32>) -> Result<()> {
        self.require_whole(id).await?;
        self.wiki.approve_at(&self.user, id, note, &|path| self.sees(path), move_revision).await
    }

    /// Refuse a proposal.
    ///
    /// # Errors
    /// As [`View::approve`], with what [`Wiki::reject`] refuses.
    pub async fn reject(&self, id: i32, note: &str) -> Result<()> {
        self.require_whole(id).await?;
        self.wiki.reject(&self.user, id, note).await
    }

    /// Publish again the content of an older version.
    ///
    /// # Errors
    /// What [`View::revision`] and [`Wiki::restore`] refuse.
    pub async fn restore(&self, id: i32) -> Result<Saved> {
        // Whether this reader reads the version is asked without its content, which
        // `Wiki::restore` reads: the text, or the bytes of a file in its storage, came twice.
        if !self.reads_revision(id).await? {
            return Err(Error::wiki(404, format!("There is no revision {id}.")));
        }
        self.wiki.restore(&self.user, id, &|path| self.sees(path)).await
    }

    /// The name of a closed folder is no secret; what is in it is.
    fn require_open(&self, edits: &[EditInput]) -> Result<()> {
        for edit in edits {
            for path in [&edit.path, edit.new_path.as_ref().unwrap_or(&edit.path)] {
                if !self.sees(trim(path).trim_start_matches('/')) {
                    return Err(Error::wiki(403, format!("`{path}` is in a folder that is closed to {}.", self.user.name)));
                }
            }
        }
        Ok(())
    }

    /// Whoever decides a change reads all of it, and is one of those who change each of its
    /// documents.
    async fn require_whole(&self, id: i32) -> Result<()> {
        let change = self.change(id).await?;
        if change.change.closed > 0 {
            return Err(Error::wiki(403, "This change also touches a folder that is closed to you. Someone who reads all of it decides."));
        }
        if let Some(protected) = change.protected.filter(|path| !path.is_empty()) {
            return Err(Error::wiki(403, format!("Only some people change `{protected}`. One of them decides.")));
        }
        Ok(())
    }
}

fn edit_schema() -> Schema {
    object([
        ("action", one_of(["write", "delete"])),
        ("path", string()),
        ("new_path", string().optional()),
        ("content", string().optional()),
        ("base_revision", int().nullable().optional()),
    ])
}

async fn documents(view: View) -> Result<Response> {
    Ok(json_answer(&view.listed().await?))
}

async fn history(view: View, RawQuery(raw): RawQuery) -> Result<Response> {
    Ok(json_answer(&view.history(&query(raw.as_deref(), "path").unwrap_or_default()).await?))
}

async fn revision(view: View, Path(id): Path<String>) -> Result<Response> {
    Ok(json_answer(&view.revision(number(&id)?).await?))
}

async fn restore(view: View, Path(id): Path<String>) -> Result<Response> {
    Ok(json_answer(&view.restore(number(&id)?).await?))
}

async fn search(view: View, RawQuery(raw): RawQuery) -> Result<Response> {
    Ok(json_answer(&view.search(&query(raw.as_deref(), "q").unwrap_or_default(), None).await?))
}

async fn graph(view: View) -> Result<Response> {
    Ok(json_answer(&*view.seen_graph().await?))
}

async fn changes(view: View, RawQuery(raw): RawQuery) -> Result<Response> {
    Ok(json_answer(&view.changes(query(raw.as_deref(), "status").as_deref()).await?))
}

#[derive(Deserialize)]
struct SubmitAt {
    #[serde(flatten)]
    input: Submit,
    move_revision: Option<i32>,
}

async fn submit(view: View, input: Input) -> Result<Response> {
    let input: SubmitAt = input.read(&object([
        ("message", string()),
        ("edits", array(edit_schema())),
        ("publish", boolean()),
        ("move_revision", int().optional()),
    ]))?;
    Ok(json_answer(&view.submit_at(input.input, input.move_revision).await?))
}

async fn move_preview(view: View, input: Input) -> Result<Response> {
    require_role(view.user(), Role::Proposer)?;
    let move_schema = object([("path", string()), ("new_path", string()), ("base_revision", int())]);
    let input: MovePreviewInput = input.read(&object([
        ("path", string().optional()),
        ("new_path", string().optional()),
        ("base_revision", int().optional()),
        ("moves", array(move_schema).min(1).max(MOST_MOVES).optional()),
    ]))?;
    let proposed = match (input.path, input.new_path, input.base_revision, input.moves) {
        (Some(path), Some(new_path), Some(base_revision), None) => vec![ProposedMove { path, new_path, base_revision }],
        (None, None, None, Some(moves)) => moves,
        _ => {
            return Err(Error::wiki(
                400,
                "Send either one move as `path`, `new_path` and `base_revision`, or a `moves` list, but not both.",
            ));
        }
    };
    Ok(json_answer(&view.move_preview(proposed).await?))
}

#[derive(Deserialize)]
struct Edits {
    edits: Vec<EditInput>,
}

async fn check(view: View, input: Input) -> Result<Response> {
    require_role(view.user(), Role::Proposer)?;
    let Edits { edits } = input.read(&object([("edits", array(edit_schema()))]))?;
    Ok(json_answer(&view.check(edits).await?))
}

async fn change(view: View, Path(id): Path<String>) -> Result<Response> {
    Ok(json_answer(&view.change(number(&id)?).await?))
}

#[derive(Deserialize)]
struct Note {
    note: String,
    move_revision: Option<i32>,
}

fn note_of(input: &Input) -> Result<String> {
    Ok(input.read::<Note>(&object([("note", string().max(2000).default(json!("")))]))?.note)
}

async fn approve(view: View, Path(id): Path<String>, input: Input) -> Result<Response> {
    let note: Note = input.read(&object([("note", string().max(2000).default(json!(""))), ("move_revision", int().optional())]))?;
    view.approve_at(number(&id)?, &note.note, note.move_revision).await?;
    Ok(json_answer(&json!({})))
}

async fn reject(view: View, Path(id): Path<String>, input: Input) -> Result<Response> {
    let note = note_of(&input)?;
    view.reject(number(&id)?, &note).await?;
    Ok(json_answer(&json!({})))
}

async fn raw(view: View, Path(revision): Path<String>) -> Result<Response> {
    let revision = view.revision(number(&revision)?).await?;
    let path = revision["path"].as_str().unwrap_or_default();
    let extension = extension_of(path);
    let kind = revision["kind"].as_str().unwrap_or_default();
    let kept = match kind {
        "image" => image_type(&extension),
        "file" => file_type(&extension),
        _ => None,
    };
    let Some(kept) = kept else { return Err(Error::wiki(404, "This revision is not an image or a file.")) };
    // An image is shown inside a page. A file is only ever saved: the browser does not open it
    // as a page of the wiki, whatever is inside it.
    let name = path.rsplit('/').next().unwrap_or(path);
    let bytes = content_of(kind.parse().ok(), revision["content"].as_str().unwrap_or_default());
    let mut response = (StatusCode::OK, bytes).into_response();
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(kept));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("private, max-age=31536000, immutable"));
    headers.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; sandbox"));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    if kind == "file" {
        let saved = format!("attachment; filename*=UTF-8''{}", encode_uri_component(name));
        headers.insert(CONTENT_DISPOSITION, HeaderValue::from_str(&saved).map_err(Error::internal)?);
    }
    Ok(response)
}
