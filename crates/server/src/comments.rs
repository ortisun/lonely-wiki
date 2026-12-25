//! What people and agents say about a document, beside it and outside its history. A comment
//! opens a conversation, replies join it, and it stays open until someone resolves it.
//!
//! Ports `apps/server/src/comments.ts`, and its four addresses of `apps/server/src/app.ts`:
//!
//! | Address | Who | What |
//! |---|---|---|
//! | `GET /api/comments?path=` | whoever reads the document | Its comments, each conversation from its first to its last word, each with its text drawn. |
//! | `POST /api/comments` | a person, or an agent that proposes | Comments on a document or on a passage of a page, or answers a comment. |
//! | `POST /api/comments/{id}/resolve` | the author, or a person who edits | Closes a conversation, or opens it again. |
//! | `DELETE /api/comments/{id}` | the author, or the owner | Removes a comment that has no answer. |
//!
//! **The text of a comment is drawn as the text of a page is**, by [`render_page`], so HTML
//! that someone writes in a comment is shown as the text it is, and a link is only a link of
//! the wiki or of the web. Each comment is drawn with a name of its own, `c` and its number, so
//! that the footnotes of two comments in one screen do not share an anchor. Then the people
//! that it names are marked ([`mark_mentions`]).
//!
//! A new comment is told to [`crate::events::commented`], which writes the notices and tells
//! the email and the webhooks. [`Comments::open`] is what the upkeep of the wiki lists: that
//! address belongs to `shell`.
//!
//! Its tests: `crates/server/tests/comments.rs`, which is `apps/server/test/comments.test.ts`,
//! and the comments of `crates/server/tests/highlights.rs`.

use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, RawQuery, State};
use axum::response::Response;
use axum::routing::{delete, get, post};
use lonely_wiki_core::Passage;
use lonely_wiki_core::js::{len16, trim};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::auth::number;
use crate::auth::query;
use crate::db::json_answer;
use crate::db::{self, Db, Moment, Queries};
use crate::engine::Engine;
use crate::errors::{Error, Result};
use crate::events;
use crate::highlights::{Chosen, english, id_of, page_text, passage_in, target_of};
use crate::input::{Input, boolean, int, object, string};
use crate::markdown::render_page;
use crate::mentions::mark_mentions;
use crate::principals::{Kind, Principal, Role, at_least};
use crate::state::AppState;
use crate::view::View;

/// The most UTF-16 units of the text of a comment.
pub const MOST_TEXT: usize = 10_000;

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/comments", get(list).post(add))
        .route("/api/comments/{id}/resolve", post(resolve))
        .route("/api/comments/{id}", delete(remove))
}

/// The comments of this server. A new comment is told to the notices, the email and the
/// webhooks.
#[must_use]
pub fn of(state: &AppState) -> Comments {
    Comments { db: state.db().clone(), engine: state.part::<Engine>(), told: Some(state.clone()) }
}

/// A comment as the screens get it: the comment, and its text drawn.
#[derive(Serialize)]
struct Drawn {
    #[serde(flatten)]
    comment: Comment,
    html: String,
}

async fn list(State(state): State<AppState>, view: View, RawQuery(raw): RawQuery) -> Result<Response> {
    let path = query(raw.as_deref(), "path").unwrap_or_default();
    let comments = of(&state);
    let list = comments.of(&view, &path).await?;
    let finder = view.finder(&path).await?;
    let names = state.principals().people().await?;
    let mut drawn = Vec::with_capacity(list.len());
    for comment in list {
        let page =
            render_page(&comments.engine, &comment.text, &|target| target_of(&finder, target), Some(&format!("c{}", comment.id)), None)
                .await;
        drawn.push(Drawn { html: mark_mentions(&page.html, &names), comment });
    }
    Ok(json_answer(&drawn))
}

async fn add(State(state): State<AppState>, view: View, input: Input) -> Result<Response> {
    let passage =
        object([("quote", string().max(20_000)), ("prefix", string().max(200).optional()), ("suffix", string().max(200).optional())]);
    let input: NewComment = input.read(&object([
        ("path", string()),
        ("text", string()),
        ("reply_to", int().nullable().optional()),
        ("passage", passage.nullable().optional()),
    ]))?;
    Ok(json_answer(&json!({ "id": of(&state).add(&view, &input).await? })))
}

#[derive(Deserialize)]
struct Resolved {
    resolved: bool,
}

async fn resolve(State(state): State<AppState>, view: View, Path(id): Path<String>, input: Input) -> Result<Response> {
    let Resolved { resolved } = input.read(&object([("resolved", boolean())]))?;
    of(&state).resolve(&view, number(&id)?, resolved).await?;
    Ok(json_answer(&json!({})))
}

async fn remove(State(state): State<AppState>, view: View, Path(id): Path<String>) -> Result<Response> {
    of(&state).remove(&view, number(&id)?).await?;
    Ok(json_answer(&json!({})))
}

/// A comment of a document, for whoever asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Comment {
    /// The number of the comment.
    pub id: i32,
    /// The first comment of its conversation, for an answer.
    pub parent: Option<i32>,
    /// The name of who wrote it.
    pub author: String,
    /// `person` or `agent`.
    pub author_kind: String,
    /// What it says, as it was written.
    pub text: String,
    /// When it was written, as `toISOString` writes it.
    pub created_at: String,
    /// The name of who resolved its conversation.
    pub resolved_by: Option<String>,
    /// When the conversation was resolved.
    pub resolved_at: Option<String>,
    /// The words of the page that the conversation is about, on its first comment.
    pub passage: Option<Passage>,
    /// Whether whoever asks may resolve it.
    pub may_resolve: bool,
    /// Whether whoever asks may remove it.
    pub may_remove: bool,
}

/// A conversation that waits, for the upkeep of the wiki.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Open {
    /// The number of its first comment.
    pub id: i32,
    /// The path of the document.
    pub path: String,
    /// The title of the document.
    pub title: String,
    /// The name of who opened it.
    pub author: String,
    /// The first 300 characters of what it says.
    pub text: String,
    /// When it was opened, as `toISOString` writes it.
    pub created_at: String,
    /// How many answers it has.
    pub replies: i32,
}

/// A comment to make.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct NewComment {
    /// The document.
    pub path: String,
    /// What it says.
    pub text: String,
    /// The comment that it answers.
    pub reply_to: Option<i64>,
    /// The words of the page that it is about, and the words around them.
    pub passage: Option<Chosen>,
}

/// Whether someone comments: a person, and an agent that proposes at least.
///
/// ```
/// use lonely_wiki_server::comments::may_comment;
/// use lonely_wiki_server::principals::Principal;
/// assert!(may_comment(&Principal::visitor()));
/// ```
#[must_use]
pub fn may_comment(user: &Principal) -> bool {
    user.kind == Kind::Person || at_least(user, Role::Proposer)
}

fn may_resolve(user: &Principal, author: i32) -> bool {
    user.id == author || (user.kind == Kind::Person && at_least(user, Role::Editor))
}

fn may_remove(user: &Principal, author: i32) -> bool {
    user.id == author || at_least(user, Role::Owner)
}

/// The comment that an action names, when whoever asks reads its document.
struct Found {
    parent: Option<i32>,
    author: i32,
}

/// The comments of a wiki: `Comments` of the TypeScript.
#[derive(Clone)]
pub struct Comments {
    db: Db,
    engine: Arc<Engine>,
    /// The server that is told of a new comment: `onAdded`. Nobody, for a test of the module.
    told: Option<AppState>,
}

impl std::fmt::Debug for Comments {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Comments").field("told", &self.told.is_some()).finish_non_exhaustive()
    }
}

impl Comments {
    /// The comments of a database, which tell nobody of a new one.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db, engine: Engine::shared(), told: None }
    }

    /// The comments of a document, each conversation from its first to its last word.
    ///
    /// # Errors
    /// 404 when the reader does not read the document.
    pub async fn of(&self, view: &View, path: &str) -> Result<Vec<Comment>> {
        let document = id_of(&view.read(path).await?)?;
        self.of_document(view, document).await
    }

    /// [`Comments::of`] for a document that was read already. **The number is the one of a
    /// document that [`View::read`] gave to this view**: nothing here asks again whether the
    /// reader may read it.
    pub(crate) async fn of_document(&self, view: &View, document: i32) -> Result<Vec<Comment>> {
        let rows = self
            .db
            .query(
                "select c.id, c.parent_id as parent, p.name as author, p.kind as author_kind, c.author_id, c.text, c.quote, c.prefix, c.suffix, c.created_at, r.name as resolved_by, c.resolved_at,
         exists (select 1 from comments a where a.parent_id = c.id) as answered
       from comments c join principals p on p.id = c.author_id left join principals r on r.id = c.resolved_by
       where c.document_id = $1 order by coalesce(c.parent_id, c.id), c.id",
                &[&document],
            )
            .await?;
        let user = view.user();
        rows.iter()
            .map(|row| {
                let (parent, author, answered): (Option<i32>, i32, bool) =
                    (row.try_get("parent")?, row.try_get("author_id")?, row.try_get("answered")?);
                let quote: Option<String> = row.try_get("quote")?;
                let around = |name: &str| Ok::<_, Error>(row.try_get::<_, Option<String>>(name)?.unwrap_or_default());
                Ok(Comment {
                    id: row.try_get("id")?,
                    parent,
                    author: row.try_get("author")?,
                    author_kind: row.try_get("author_kind")?,
                    text: row.try_get("text")?,
                    created_at: row.try_get::<_, Moment>("created_at")?.iso(),
                    resolved_by: row.try_get("resolved_by")?,
                    resolved_at: row.try_get::<_, Option<Moment>>("resolved_at")?.map(Moment::iso),
                    passage: match quote {
                        Some(quote) => Some(Passage { quote, prefix: around("prefix")?, suffix: around("suffix")? }),
                        None => None,
                    },
                    may_resolve: parent.is_none() && may_resolve(user, author),
                    may_remove: !answered && may_remove(user, author),
                })
            })
            .collect()
    }

    /// The conversations that wait, in the documents that the user reads.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn open(&self, view: &View) -> Result<Vec<Open>> {
        let rows = self
            .db
            .query(
                "select c.id, d.path, d.title, p.name as author, left(c.text, 300) as text, c.created_at,
         (select count(*)::int from comments a where a.parent_id = c.id) as replies
       from comments c join documents d on d.id = c.document_id join principals p on p.id = c.author_id
       where c.parent_id is null and c.resolved_at is null and not d.deleted order by c.id desc limit 200",
                &[],
            )
            .await?;
        let mut open = Vec::new();
        for row in &rows {
            let path: String = row.try_get("path")?;
            if view.sees(&path) {
                open.push(Open {
                    id: row.try_get("id")?,
                    path,
                    title: row.try_get("title")?,
                    author: row.try_get("author")?,
                    text: row.try_get("text")?,
                    created_at: row.try_get::<_, Moment>("created_at")?.iso(),
                    replies: row.try_get("replies")?,
                });
            }
        }
        Ok(open)
    }

    /// Comment on a document, answer a comment, or comment on a passage of a page: its words,
    /// and the words around them when the same words are in the page more than once. Answers
    /// the number of the comment.
    ///
    /// # Errors
    /// 403 for an agent that only reads, 400 when the text is empty or too long and when the
    /// passage is not in the page, 404 when the reader does not read the document and when
    /// the comment that is answered is not on it, and 409 when the document was deleted.
    pub async fn add(&self, view: &View, input: &NewComment) -> Result<i32> {
        let user = view.user();
        if !may_comment(user) {
            return Err(Error::wiki(403, format!("{} reads, and does not comment.", user.name)));
        }
        let text = trim(&input.text);
        if text.is_empty() || len16(text) > MOST_TEXT {
            return Err(Error::wiki(400, format!("A comment needs 1 to {} characters.", english(MOST_TEXT))));
        }
        let document = view.read(&input.path).await?;
        let path = document["path"].as_str().unwrap_or_default();
        if document["deleted"] == true {
            return Err(Error::wiki(409, format!("`{path}` was deleted.")));
        }
        let id = id_of(&document)?;
        let mut parent: Option<i32> = None;
        if let Some(reply_to) = input.reply_to.filter(|reply_to| *reply_to != 0) {
            let row =
                self.db.first("select id, parent_id from comments where id = $1 and document_id = $2", &[&db::int(reply_to)?, &id]).await?;
            let Some(row) = row else {
                return Err(Error::wiki(404, format!("There is no comment {reply_to} on `{path}`.")));
            };
            parent = Some(match row.try_get::<_, Option<i32>>("parent_id")? {
                Some(first) => first,
                None => row.try_get("id")?,
            });
        }
        // An answer is about what its conversation is about.
        let passage = match &input.passage {
            Some(chosen) if parent.is_none() => Some(passage_in(&page_text(&self.engine, view, path).await?.1, path, chosen)?.passage),
            _ => None,
        };
        let (quote, prefix, suffix) = match &passage {
            Some(Passage { quote, prefix, suffix }) => (Some(quote), Some(prefix), Some(suffix)),
            None => (None, None, None),
        };
        let tx = self.db.begin().await?;
        let saved: i32 = tx
            .one(
                "insert into comments (document_id, parent_id, author_id, text, quote, prefix, suffix) values ($1, $2, $3, $4, $5, $6, $7) returning id",
                &[&id, &parent, &user.id, &text, &quote, &prefix, &suffix],
            )
            .await?
            .try_get("id")?;
        // An answer to a conversation that was closed opens it again, or nobody would see it.
        if let Some(parent) = parent {
            tx.execute("update comments set resolved_at = null, resolved_by = null where id = $1", &[&parent]).await?;
        }
        tx.commit().await?;
        if let Some(state) = &self.told
            && let Err(error) = events::commented(state, saved).await
        {
            eprintln!("The notices of the comment {saved} were not written: {error:?}");
        }
        Ok(saved)
    }

    /// Close a conversation, or open it again.
    ///
    /// # Errors
    /// 404 when the reader does not read the document of the comment, 400 when the comment is
    /// an answer, and 403 when the reader is neither its author nor a person who edits.
    pub async fn resolve(&self, view: &View, id: i32, resolved: bool) -> Result<()> {
        let comment = self.find(view, id).await?;
        if comment.parent.is_some() {
            return Err(Error::wiki(400, "Resolve the first comment of the conversation."));
        }
        if !may_resolve(view.user(), comment.author) {
            return Err(Error::wiki(403, "The author of the comment or an editor resolves it."));
        }
        self.db
            .execute(
                "update comments set resolved_at = case when $2 then now() end, resolved_by = case when $2 then $3::int end where id = $1",
                &[&id, &resolved, &view.user().id],
            )
            .await?;
        Ok(())
    }

    /// Remove a comment that has no answer.
    ///
    /// # Errors
    /// 404 when the reader does not read the document of the comment, 403 when the reader is
    /// neither its author nor the owner, and 409 when it has answers.
    pub async fn remove(&self, view: &View, id: i32) -> Result<()> {
        let comment = self.find(view, id).await?;
        if !may_remove(view.user(), comment.author) {
            return Err(Error::wiki(403, "The author of the comment or the owner removes it."));
        }
        let rows = self
            .db
            .query(
                "delete from comments c where id = $1 and not exists (select 1 from comments a where a.parent_id = c.id) returning id",
                &[&id],
            )
            .await?;
        if rows.is_empty() {
            return Err(Error::wiki(409, "The comment has answers. Resolve the conversation instead."));
        }
        Ok(())
    }

    async fn find(&self, view: &View, id: i32) -> Result<Found> {
        let row = self
            .db
            .first(
                "select c.id, c.parent_id, c.author_id, d.path from comments c join documents d on d.id = c.document_id where c.id = $1",
                &[&id],
            )
            .await?;
        match row {
            Some(row) if view.sees(row.try_get("path")?) => {
                Ok(Found { parent: row.try_get("parent_id")?, author: row.try_get("author_id")? })
            }
            _ => Err(Error::wiki(404, format!("There is no comment {id}."))),
        }
    }
}
