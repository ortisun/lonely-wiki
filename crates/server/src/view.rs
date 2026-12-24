//! The wiki as one person or agent may see it. The screens and the tools for agents read only
//! through a view, so a folder that is closed to someone is closed in every answer: the pages,
//! the search, the graph, the history, the changes, the stories and the export. What is hidden
//! is answered as what does not exist.
//!
//! Ports `apps/server/src/view.ts`, and the addresses of `apps/server/src/app.ts` that need
//! only a view:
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
//! | `GET /api/changes/{id}` | signed in | A change with its edits. |
//! | `POST /api/changes/{id}/approve`, `POST /api/changes/{id}/reject` | an editor who is a person | Decides a proposal. |
//! | `GET /raw/{revision}` | anyone who reads | The bytes of an image or of a file. |
//!
//! A handler takes a [`View`] as it takes [`crate::auth::User`]: it is `c.get("view")` of the
//! TypeScript, and it asks the principals what is hidden from who asks.
//!
//! Its tests: `crates/server/tests/view.rs`, which is `apps/server/test/view.test.ts`, and the
//! closed folders of `crates/server/tests/groups.rs`.

use std::collections::{HashMap, HashSet};

use axum::Router;
use axum::extract::{FromRequestParts, Path, RawQuery};
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use lonely_wiki_core::js::{decode_uri_component, encode_uri_component, trim};
use lonely_wiki_core::{Resolver, extension_of, file_type, fold, image_type};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::auth::{User, number};
use crate::errors::{Error, Result};
use crate::files::content_of;
use crate::input::{Input, Schema, array, boolean, int, object, one_of, string};
use crate::principals::{Principal, Role, covers, require_role};
use crate::reply;
use crate::state::AppState;
use crate::stories::StoryResult;
use crate::wiki::{
    self, ChangeView, Content, EditInput, EditReport, Graph, LiveDocument, Neighbors, News, Saved, Submit, Upkeep, Wiki, protected_among,
    walk,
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
        .route("/api/changes/{id}", get(change))
        .route("/api/changes/{id}/approve", post(approve))
        .route("/api/changes/{id}/reject", post(reject))
        .route("/raw/{revision}", get(raw))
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

/// What finds the document that a link of a page names, among those that a reader may see.
#[derive(Debug)]
pub struct Finder {
    resolver: Resolver,
    by_id: HashMap<i32, LiveDocument>,
    path: String,
}

impl Finder {
    /// The document that a target names, as the page at the path of this finder writes it.
    #[must_use]
    pub fn find(&self, target: &str) -> Option<&LiveDocument> {
        self.by_id.get(&self.resolver.resolve(target, &self.path)?)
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
        let mut documents = self.wiki.list().await?;
        documents.retain(|document| self.sees_row(document));
        Ok(documents)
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
        let mut seen = self.wiki.history(id).await?;
        seen.retain(|one| self.sees_row(one));
        let first = seen.last();
        let of = |first_key: &str, document_key: &str| match first.map(|first| &first[first_key]) {
            Some(value) if !value.is_null() => value.clone(),
            _ => document[document_key].clone(),
        };
        Ok(json!({
            "created_at": of("created_at", "updated_at"),
            "created_by": of("author", "author"),
            "created_by_kind": first.map(|first| &first["author_kind"]).filter(|kind| !kind.is_null()).cloned().unwrap_or_else(|| json!("person")),
            "revisions": if self.visitor() { Value::Null } else { json!(seen.len()) },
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
        let Graph { mut nodes, mut edges } = self.wiki.graph().await?;
        nodes.retain(|node| self.sees(&node.path));
        let ids: HashSet<i32> = nodes.iter().map(|node| node.id).collect();
        edges.retain(|edge| ids.contains(&edge.from) && ids.contains(&edge.to));
        Ok(Graph { nodes, edges })
    }

    /// The documents within some steps of one, with the links between them.
    ///
    /// # Errors
    /// What [`View::read`] refuses.
    pub async fn neighbors(&self, path: &str, steps: u32) -> Result<Neighbors> {
        let (center, graph) = tokio::join!(self.read(path), self.graph());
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
        let (resolver, by_id) = self.wiki.resolver(&|path| self.sees(path)).await?;
        Ok(Finder { resolver, by_id, path: path.to_owned() })
    }

    /// The story as it is published, for whoever may not ask to build another text.
    ///
    /// # Errors
    /// What [`View::read`] refuses, and 404 when the document is not a story.
    pub async fn published(&self, path: &str) -> Result<StoryResult> {
        let document = self.read(path).await?;
        if document["kind"] != "lonely-chart" {
            return Err(Error::wiki(404, format!("`{path}` is not a story.")));
        }
        self.story(document["path"].as_str().unwrap_or_default(), document["content"].as_str().unwrap_or_default()).await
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
        self.require_open(&input.edits)?;
        self.wiki.submit(&self.user, input, &|path| self.sees(path)).await
    }

    /// Publish a proposal.
    ///
    /// # Errors
    /// 403 when the change also touches what this reader may not see, or a document that only
    /// some people change, and what [`Wiki::approve`] refuses.
    pub async fn approve(&self, id: i32, note: &str) -> Result<()> {
        self.require_whole(id).await?;
        self.wiki.approve(&self.user, id, note, &|path| self.sees(path)).await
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
        self.revision(id).await?;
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

/// What an escape of an address says, with a `+` as a space: `_decodeURI` of Hono. An escape
/// that is not one stays as it is written, and what is around it is still read.
fn unescaped(text: &str) -> String {
    let text = text.replace('+', " ");
    if !text.contains('%') {
        return text;
    }
    if let Some(whole) = decode_uri_component(&text) {
        return whole;
    }
    // Each run of escapes apart: `(?:%[0-9A-Fa-f]{2})+`.
    let bytes = text.as_bytes();
    let escape =
        |at: usize| bytes.get(at) == Some(&b'%') && bytes.get(at + 1..at + 3).is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit));
    let (mut out, mut at, mut last) = (String::with_capacity(text.len()), 0, 0);
    while at < bytes.len() {
        if !escape(at) {
            at += 1;
            continue;
        }
        let start = at;
        while escape(at) {
            at += 3;
        }
        out.push_str(&text[last..start]);
        let run = &text[start..at];
        out.push_str(&decode_uri_component(run).unwrap_or_else(|| run.to_owned()));
        last = at;
    }
    out.push_str(&text[last..]);
    out
}

/// A value of the question of an address, as `c.req.query(name)` of Hono reads it: the first
/// that has the name. Nothing when no value has it.
///
/// `sources.rs` reads the question of its address the same way, with a function of its own that
/// no other module can call. This one is for the addresses that read through a view.
///
/// ```
/// use lonely_wiki_server::view::query;
/// assert_eq!(query(Some("path=a+b.md&path=c.md"), "path").as_deref(), Some("a b.md"));
/// assert_eq!(query(Some("q=%C3%A7%ZZ"), "q").as_deref(), Some("ç%ZZ"));
/// assert_eq!(query(Some("status"), "status").as_deref(), Some(""));
/// assert_eq!(query(None, "q"), None);
/// ```
#[must_use]
pub fn query(raw: Option<&str>, name: &str) -> Option<String> {
    raw?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (!key.is_empty() && unescaped(key) == name).then(|| unescaped(value))
    })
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
    Ok(reply::json(&view.list().await?))
}

async fn history(view: View, RawQuery(raw): RawQuery) -> Result<Response> {
    Ok(reply::json(&view.history(&query(raw.as_deref(), "path").unwrap_or_default()).await?))
}

async fn revision(view: View, Path(id): Path<String>) -> Result<Response> {
    Ok(reply::json(&view.revision(number(&id)?).await?))
}

async fn restore(view: View, Path(id): Path<String>) -> Result<Response> {
    Ok(reply::json(&view.restore(number(&id)?).await?))
}

async fn search(view: View, RawQuery(raw): RawQuery) -> Result<Response> {
    Ok(reply::json(&view.search(&query(raw.as_deref(), "q").unwrap_or_default(), None).await?))
}

async fn graph(view: View) -> Result<Response> {
    Ok(reply::json(&view.graph().await?))
}

async fn changes(view: View, RawQuery(raw): RawQuery) -> Result<Response> {
    Ok(reply::json(&view.changes(query(raw.as_deref(), "status").as_deref()).await?))
}

async fn submit(view: View, input: Input) -> Result<Response> {
    let input: Submit = input.read(&object([("message", string()), ("edits", array(edit_schema())), ("publish", boolean())]))?;
    Ok(reply::json(&view.submit(input).await?))
}

#[derive(Deserialize)]
struct Edits {
    edits: Vec<EditInput>,
}

async fn check(view: View, input: Input) -> Result<Response> {
    require_role(view.user(), Role::Proposer)?;
    let Edits { edits } = input.read(&object([("edits", array(edit_schema()))]))?;
    Ok(reply::json(&view.check(edits).await?))
}

async fn change(view: View, Path(id): Path<String>) -> Result<Response> {
    Ok(reply::json(&view.change(number(&id)?).await?))
}

#[derive(Deserialize)]
struct Note {
    note: String,
}

fn note_of(input: &Input) -> Result<String> {
    Ok(input.read::<Note>(&object([("note", string().max(2000).default(json!("")))]))?.note)
}

async fn approve(view: View, Path(id): Path<String>, input: Input) -> Result<Response> {
    let note = note_of(&input)?;
    view.approve(number(&id)?, &note).await?;
    Ok(reply::json(&json!({})))
}

async fn reject(view: View, Path(id): Path<String>, input: Input) -> Result<Response> {
    let note = note_of(&input)?;
    view.reject(number(&id)?, &note).await?;
    Ok(reply::json(&json!({})))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_question_of_an_address_as_hono_does() {
        // What `getQueryParam(url, "q")` of Hono 4.13.27 gives for the same addresses.
        for (raw, read) in [
            ("q=a+b&q=c", Some("a b")),
            ("x=1&q=%C3%A7%ZZ", Some("ç%ZZ")),
            ("%71=by+its+escape", Some("by its escape")),
            ("Q=x", None),
            ("q", Some("")),
            ("", None),
            ("q=", Some("")),
            ("a=1&q", Some("")),
            ("q=%E0%A4%A&x", Some("%E0%A4%A")),
            ("qq=1&q=2", Some("2")),
            ("x=%&q=3", Some("3")),
            ("q=a%2Bb+c%26d", Some("a+b c&d")),
            ("=x&q=4", Some("4")),
            ("q=%F0%9F%98%80", Some("😀")),
            ("q=a&%71=b", Some("a")),
            ("x+y=1&q=5", Some("5")),
            ("q=%C3%28", Some("%C3%28")),
            ("q==x=y", Some("=x=y")),
            ("&&q=6&", Some("6")),
        ] {
            assert_eq!(query(Some(raw), "q").as_deref(), read, "{raw}");
        }
        assert_eq!(query(None, "q"), None);
    }
}
