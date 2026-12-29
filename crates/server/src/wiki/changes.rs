//! What writes documents: a change that is checked, published, proposed, approved or rejected,
//! a version that is restored, and the lists of the changes. `mod.rs` holds what reads.
//!
//! A change is examined against the wiki as it is now before anything is saved, and again in
//! the transaction that publishes it. One lock makes the publications wait for one another.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};

use futures_util::future::join_all;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};
use wiki_pp_core::js::{len16, slice16, trim};
use wiki_pp_core::{
    DiagramBlock, Extraction, KINDS, Kind, Link, Resolvable, Resolver, Sought, check_path, diagram_blocks, extract, files_of_story, fold,
    folder_of, is_bytes, kind_of,
};

use super::{Drawn, LiveDocument, Sees, Wiki, kind_named};
use crate::db::{Day, Moment, Queries, int};
use crate::engine::Engine;
use crate::errors::{Error, Result};
use crate::events::{self, Change as What};
use crate::markdown::mermaid_of;
use crate::merge::merge;
use crate::mermaid::mermaid_problem;
use crate::principals::{self, Principal, Role, at_least, covers, require_role};
use crate::state::AppState;
use crate::stories::StoryResult;

mod near;

use near::{Asked, Near};
pub use near::{key, key_in_sql};

/// The lock that one publication holds while it reads the wiki and writes to it.
const LOCK: i64 = 727_002;
const MOST_EDITS: usize = 100;
/// How many stories written in the text of one page a change builds. A story is built by a
/// program of its own, and a page holds as many blocks as its size allows, so without a limit
/// one request would start thousands of builds. The page is told that the others are not checked.
const MOST_STORIES: usize = 20;

/// What an edit does to a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    /// Writes its content, moves it, or both.
    Write,
    /// Deletes it.
    Delete,
}

impl Action {
    /// The word as the database and the API write it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Write => "write",
            Self::Delete => "delete",
        }
    }

    fn named(name: &str) -> Result<Self> {
        match name {
            "write" => Ok(Self::Write),
            "delete" => Ok(Self::Delete),
            other => Err(Error::internal(format!("`{other}` is not what an edit does."))),
        }
    }
}

/// An edit as an author sends it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct EditInput {
    /// Whether it writes or deletes.
    pub action: Action,
    /// The path of the document.
    pub path: String,
    /// Where the document moves to. A write with a new path and no content only moves.
    #[serde(default)]
    pub new_path: Option<String>,
    /// The content: text, or base64 for an image and a file.
    #[serde(default)]
    pub content: Option<String>,
    /// The revision the author read. Absent for a new document.
    #[serde(default)]
    pub base_revision: Option<i64>,
}

impl EditInput {
    /// An edit that writes a content at a path, over the revision that its author read.
    #[must_use]
    pub fn write(path: &str, content: &str, base_revision: Option<i32>) -> Self {
        Self {
            action: Action::Write,
            path: path.to_owned(),
            new_path: None,
            content: Some(content.to_owned()),
            base_revision: base_revision.map(i64::from),
        }
    }

    /// An edit that moves a document, and keeps its content.
    #[must_use]
    pub fn moves(path: &str, new_path: &str, base_revision: Option<i32>) -> Self {
        Self {
            action: Action::Write,
            path: path.to_owned(),
            new_path: Some(new_path.to_owned()),
            content: None,
            base_revision: base_revision.map(i64::from),
        }
    }

    /// An edit that deletes a document.
    #[must_use]
    pub fn delete(path: &str, base_revision: Option<i32>) -> Self {
        Self { action: Action::Delete, path: path.to_owned(), new_path: None, content: None, base_revision: base_revision.map(i64::from) }
    }
}

/// A change as an author sends it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Submit {
    /// Why the change is made, in 1 to 2,000 characters.
    pub message: String,
    /// From 1 to 100 edits, each of another document.
    pub edits: Vec<EditInput>,
    /// Whether it is published now. Otherwise it waits for a review.
    pub publish: bool,
}

/// An edit with its paths checked, as the table `edits` holds it.
#[derive(Debug, Clone)]
struct Edit {
    /// Its number, once it is saved.
    id: Option<i32>,
    action: Action,
    path: String,
    new_path: Option<String>,
    content: Option<String>,
    base_revision_id: Option<i32>,
}

/// What an edit does to the wiki as it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Does {
    /// Writes a document where there is none.
    Create,
    /// Writes another content.
    Edit,
    /// Moves the document, with or without another content.
    Move,
    /// Deletes the document.
    Delete,
    /// Nothing: the wiki has this content already. It is left out of a change.
    Nothing,
}

/// What the wiki says of one edit before it is saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EditReport {
    /// The path of the document after the edit.
    pub path: String,
    /// What stops the publication.
    pub problems: Vec<String>,
    /// What the author should know, such as a link to a document that does not exist.
    pub warnings: Vec<String>,
    /// What the edit does to the wiki as it is now.
    pub does: Does,
    /// The current revision, when it touches the same lines and the two cannot be joined.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conflict: Option<i32>,
    /// Whether it was joined with a version that the author had not read.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub merged: bool,
}

/// A change that was saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Saved {
    /// The number of the change.
    pub id: i32,
    /// `published` or `proposed`.
    pub status: &'static str,
    /// The paths whose edit was joined with a version that the author had not read.
    pub merged: Vec<String>,
}

/// A document of a published change, as it is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NewsDocument {
    /// Its path now.
    pub path: String,
    /// Its title now.
    pub title: String,
    /// Its kind.
    pub kind: String,
    /// Whether the change wrote its first version.
    pub created: bool,
}

/// A published change, for whoever reads only what is published now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct News {
    /// The number of the change.
    pub id: i32,
    /// Its message. Absent when the change also touches what the reader may not see.
    pub message: Option<String>,
    /// When it was published.
    #[serde(serialize_with = "iso")]
    pub at: Moment,
    /// The name of its author.
    pub author: String,
    /// The documents of it that the reader may see and that still exist.
    pub documents: Vec<NewsDocument>,
}

fn iso<S: Serializer>(moment: &Moment, serializer: S) -> std::result::Result<S::Ok, S::Error> {
    serializer.serialize_str(&moment.iso())
}

/// An edit of a change, as a reader sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EditView {
    /// The number of the edit.
    pub id: i32,
    /// Whether it writes or deletes.
    pub action: Action,
    /// The path of the document when the edit was written.
    pub path: String,
    /// Where the edit moves the document.
    pub new_path: Option<String>,
    /// The revision that the author read.
    pub base_revision_id: Option<i32>,
    /// The kind of the document after the edit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<Kind>,
    /// The content before the edit.
    pub before: Option<String>,
    /// The content after it. Nothing for a deletion.
    pub after: Option<String>,
    /// Whether it was joined, or would be, with a version that the author had not read.
    pub merged: bool,
    /// What stops the publication of a proposal.
    pub problems: Vec<String>,
    /// What the author of a proposal should know.
    pub warnings: Vec<String>,
}

/// A change with the edits that a reader may see.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChangeView {
    /// The number, the status, the message, the times, the note, the author and who decided.
    #[serde(flatten)]
    pub change: Map<String, Value>,
    /// How many of its edits the reader may not see.
    pub closed: usize,
    /// The edits that the reader may see.
    pub edits: Vec<EditView>,
}

/// How the content of an edit was joined with a version that its author had not read.
#[derive(Debug, Clone)]
enum Joined {
    /// The author changed no content: the current one stays.
    Current,
    /// The two were joined into this text.
    Text(String),
}

/// An edit looked at against the wiki as it is now.
#[derive(Debug)]
struct Examined {
    edit: Edit,
    /// The live document at the path of the edit.
    document: Option<LiveDocument>,
    extraction: Option<Extraction>,
    kind: Kind,
    joined: Option<Joined>,
    /// The content of the document now.
    current: Option<String>,
    report: EditReport,
}

impl Examined {
    /// The content that the edit leaves: what was joined, or what the edit wrote, or what the
    /// document has.
    fn content(&self) -> &str {
        match &self.joined {
            Some(Joined::Text(text)) => text,
            Some(Joined::Current) => self.current.as_deref().unwrap_or_default(),
            None => self.edit.content.as_deref().or(self.current.as_deref()).unwrap_or_default(),
        }
    }
}

/// What the examination says of an edit of a proposal, for whoever reads the change.
struct Looked {
    current: Option<String>,
    joined: Option<Joined>,
    report: EditReport,
}

/// What the row of an edit says beside the edit itself, for whoever reads the change.
struct Rest {
    before: Option<String>,
    merged: Option<bool>,
    read: Option<String>,
    open: bool,
}

/// A version that the author of an edit had read.
struct Base {
    document_id: i32,
    action: String,
    content: String,
}

/// A live document as the examination reads it.
struct Live {
    document: LiveDocument,
    path_key: String,
}

impl Wiki {
    // Writing

    /// Say what is wrong with some edits, without saving anything.
    ///
    /// # Errors
    /// 400 when the edits are none or more than 100, when a path is not one, when two edits
    /// are of one document, and when a write has neither content nor a new path.
    pub async fn check(&self, inputs: Vec<EditInput>, sees: Sees<'_>) -> Result<Vec<EditReport>> {
        Ok(self.examine(self.db(), normalize(inputs)?, sees).await?.1.into_iter().map(|result| result.report).collect())
    }

    /// Save a change: published now, or proposed for a review.
    ///
    /// # Errors
    /// 403 when the author is a reader, or publishes where they may only propose. 400 when the
    /// message or the edits are not what a change has. 409 when nothing changes. 422, with the
    /// report of each edit that has a problem, when the wiki refuses the content.
    pub async fn submit(&self, author: &Principal, input: Submit, sees: Sees<'_>) -> Result<Saved> {
        self.submit_at(author, input, sees, None).await
    }

    /// A move depends on the whole reference index, including documents omitted from the
    /// change. Refuse a stale preview even if each individual edit could be merged.
    pub(crate) async fn submit_at(&self, author: &Principal, input: Submit, sees: Sees<'_>, move_revision: Option<i32>) -> Result<Saved> {
        self.submit_guarded(author, input, sees, move_revision, None).await
    }

    pub(crate) async fn submit_guarded(
        &self,
        author: &Principal,
        input: Submit,
        sees: Sees<'_>,
        move_revision: Option<i32>,
        room: Option<crate::rooms::Confirmation>,
    ) -> Result<Saved> {
        require_role(author, Role::Proposer)?;
        let message = trim(&input.message);
        if message.is_empty() || len16(message) > 2000 {
            return Err(Error::wiki(400, "A change needs a message of 1 to 2,000 characters."));
        }
        // The wiki as it is before the examination: no publication after it means that the
        // examination is still right when this change has the lock.
        let (before, mut results) = self.examine(self.db(), normalize(input.edits)?, sees).await?;
        let edits: Vec<&Edit> = results.iter().filter(|result| result.report.does != Does::Nothing).map(|result| &result.edit).collect();
        if edits.is_empty() {
            return Err(Error::wiki(409, "Nothing changes: the wiki already has this content."));
        }
        if input.publish {
            require_publish(author, &edits)?;
        }
        refuse(results.iter().map(|result| &result.report))?;
        let merged = results.iter().filter(|result| result.report.merged).map(|result| result.report.path.clone()).collect();
        // An edit that does nothing is not of the change.
        results.retain(|result| result.report.does != Does::Nothing);
        let tx = self.db().begin().await?;
        tx.execute("select pg_advisory_xact_lock($1)", &[&LOCK]).await?;
        let (id, now) = save(&tx, author, message, &mut results, input.publish).await?;
        if let Some(snapshot) = room {
            snapshot.freeze(&tx, author.id, id).await?;
        }
        if move_revision.is_some_and(|revision| revision != now || revision != before) {
            // Dropping the transaction also discards the change and its edits.
            return Err(Error::wiki(409, "The wiki changed. Preview the move again before confirming."));
        }
        if input.publish {
            // Every publication writes a revision, under the lock that this one holds now. So
            // the same last revision as before the examination says that the wiki is as the
            // examination read it, and the edits are examined again only when it is not.
            if now != before {
                let edits = results.into_iter().map(|result| result.edit).collect();
                results = self.examine(&tx, edits, sees).await?.1;
            }
            self.apply(&tx, id, author, &results).await?;
        }
        tx.commit().await?;
        if input.publish {
            self.published();
        }
        self.tell(id, if input.publish { What::Published } else { What::Proposed }).await;
        Ok(Saved { id, status: if input.publish { "published" } else { "proposed" }, merged })
    }

    /// Publish a proposal. A person decides it, so an agent never approves an agent.
    ///
    /// # Errors
    /// 403 when who decides is not an editor, is an agent, or is not one of those who change a
    /// document of it. 409 when the change does not wait for a decision. 422 when the wiki
    /// refuses the content as it is now.
    pub async fn approve(&self, person: &Principal, id: i32, note: &str, sees: Sees<'_>) -> Result<()> {
        self.approve_at(person, id, note, sees, None).await
    }

    pub(crate) async fn approve_at(
        &self,
        person: &Principal,
        id: i32,
        note: &str,
        sees: Sees<'_>,
        move_revision: Option<i32>,
    ) -> Result<()> {
        require_reviewer(person)?;
        let tx = self.db().begin().await?;
        tx.execute("select pg_advisory_xact_lock($1)", &[&LOCK]).await?;
        decide(&tx, id, person, note).await?;
        let edits = tx
            .query("select * from edits where change_id = $1 order by id", &[&id])
            .await?
            .iter()
            .map(|row| {
                Ok(Edit {
                    id: Some(row.try_get("id")?),
                    action: Action::named(row.try_get("action")?)?,
                    path: row.try_get("path")?,
                    new_path: row.try_get("new_path")?,
                    content: row.try_get("content")?,
                    base_revision_id: row.try_get("base_revision_id")?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let (now, results) = self.examine(&tx, edits, sees).await?;
        if move_revision.is_some_and(|expected| expected != now) {
            return Err(Error::wiki(409, "The wiki changed. Check the references again before approving."));
        }
        self.apply(&tx, id, person, &results).await?;
        tx.commit().await?;
        self.published();
        self.tell(id, What::Published).await;
        Ok(())
    }

    /// Something was published: `onPublished`.
    fn published(&self) {
        if let Some(state) = &self.told {
            events::published(state);
        }
    }

    /// The change is saved already: a notice that fails must not look like a save that failed.
    async fn tell(&self, id: i32, what: What) {
        let Some(state) = &self.told else { return };
        if let Err(error) = events::changed(state, id, what).await {
            eprintln!("The notices of the change {id} were not written: {error}");
        }
    }

    /// Refuse a proposal.
    ///
    /// # Errors
    /// 403 when who decides is not an editor or is an agent. 409 when the change does not wait
    /// for a decision.
    pub async fn reject(&self, person: &Principal, id: i32, note: &str) -> Result<()> {
        require_reviewer(person)?;
        let rows = self
            .db()
            .query(
                "update changes set status = 'rejected', decided_by = $2, decided_at = now(), note = $3
       where id = $1 and status = 'proposed' returning id",
                &[&id, &person.id, &trim(note)],
            )
            .await?;
        if rows.is_empty() {
            return Err(Error::wiki(409, format!("The change {id} is not waiting for a decision.")));
        }
        self.tell(id, What::Rejected).await;
        Ok(())
    }

    /// Publish again the content of an older version.
    ///
    /// # Errors
    /// 404 when the wiki has no such revision. 400 when the revision is a deletion. What
    /// [`Wiki::submit`] refuses.
    pub async fn restore(&self, author: &Principal, revision_id: i32, sees: Sees<'_>) -> Result<Saved> {
        // The version and where its document is now, in one statement.
        let row = self
            .db()
            .first(
                "select r.action, r.kind, r.content, d.path, d.deleted, d.current_revision_id
       from revisions r join documents d on d.id = r.document_id where r.id = $1",
                &[&revision_id],
            )
            .await?;
        let Some(document) = row else { return Err(Error::wiki(404, format!("There is no revision {revision_id}."))) };
        // The bytes of an image or a file come back from the storage, as for whoever reads the version.
        let kind = document.try_get::<_, &str>("kind")?.parse::<Kind>().ok();
        let content: String = document.try_get("content")?;
        let content = if is_bytes(kind) { self.files().whole(kind, &content).await? } else { content };
        if document.try_get::<_, &str>("action")? == "delete" {
            return Err(Error::wiki(400, "This revision is a deletion. Restore the one before it."));
        }
        let base: Option<i32> = if document.try_get("deleted")? { None } else { document.try_get("current_revision_id")? };
        let edit = EditInput {
            action: Action::Write,
            path: document.try_get("path")?,
            new_path: None,
            content: Some(content),
            base_revision: base.map(i64::from),
        };
        self.submit(author, Submit { message: format!("Restore revision {revision_id}"), publish: true, edits: vec![edit] }, sees).await
    }

    /// The changes with a document that `sees` allows, each with the paths it allows.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn changes(&self, status: Option<&str>, sees: Sees<'_>) -> Result<Vec<Value>> {
        let mut changes = self
            .db()
            .json(
                "select c.id, c.status, c.message, c.created_at, c.decided_at, c.note, p.name as author, p.kind as author_kind, d.name as decided_by,
         (select jsonb_agg(jsonb_build_array(coalesce(e.new_path, e.path), e.path, coalesce(d.path, e.path)) order by e.id)
          from edits e left join revisions r on r.id = coalesce(e.revision_id, e.base_revision_id) left join documents d on d.id = r.document_id
          where e.change_id = c.id) as paths
       from changes c join principals p on p.id = c.author_id left join principals d on d.id = c.decided_by
       where $1::text is null or c.status = $1 order by c.id desc limit 200",
                &[&status],
            )
            .await?;
        changes.retain_mut(|change| {
            // The path after the edit, the path before it, and where the document is now.
            let paths: Vec<Value> = change["paths"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_array)
                .filter(|one| one.iter().all(|path| path.as_str().is_some_and(sees)))
                .filter_map(|one| one.first().cloned())
                .collect();
            let any = !paths.is_empty();
            change["paths"] = Value::Array(paths);
            any
        });
        Ok(changes)
    }

    /// The last published changes, for whoever reads only what is published now. Each one names
    /// the documents that `sees` allows and that still exist, under the title and the path they
    /// have now, since an older title is text that was removed. A change that also touches what
    /// `sees` hides comes without its message, which may speak of it. `most` is 50 when absent.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn news(&self, sees: Sees<'_>, most: Option<usize>) -> Result<Vec<News>> {
        let most = most.unwrap_or(50);
        let mut found: Vec<News> = Vec::new();
        // A change with no document to show is not news, and no more than `most` are.
        let keep = |found: &mut Vec<News>, one: Option<(News, bool)>| {
            if let Some((mut one, whole)) = one
                && !one.documents.is_empty()
                && found.len() < most
            {
                if !whole {
                    one.message = None;
                }
                found.push(one);
            }
        };
        let mut offset: i64 = 0;
        while found.len() < most {
            let rows = self
                .db()
                .query(
                    "select c.id, c.message, c.at, p.name as author, r.action, r.path as was_at, d.path, d.title, d.kind, d.deleted,
           not exists (select 1 from revisions b where b.document_id = r.document_id and b.id < r.id) as created
         from (select id, message, author_id, coalesce(decided_at, created_at) as at from changes where status = 'published'
           order by coalesce(decided_at, created_at) desc, id desc limit 200 offset $1) c
         join principals p on p.id = c.author_id join revisions r on r.change_id = c.id join documents d on d.id = r.document_id
         order by c.at desc, c.id desc, r.id",
                    &[&offset],
                )
                .await?;
            if rows.is_empty() {
                break;
            }
            // The rows of one change come together. The second value says whether the reader sees all of it.
            let mut change: Option<(News, bool)> = None;
            for row in &rows {
                let id: i32 = row.try_get("id")?;
                if change.as_ref().is_none_or(|(one, _)| one.id != id) {
                    keep(&mut found, change.take());
                }
                let (one, whole) = match &mut change {
                    Some(change) => change,
                    None => change.insert((
                        News {
                            id,
                            message: row.try_get("message")?,
                            at: row.try_get("at")?,
                            author: row.try_get("author")?,
                            documents: Vec::new(),
                        },
                        true,
                    )),
                };
                let (was_at, path): (&str, &str) = (row.try_get("was_at")?, row.try_get("path")?);
                // A version written in a closed folder stays closed after its document moves out.
                let open = sees(was_at) && sees(path);
                *whole &= open;
                if open && !row.try_get::<_, bool>("deleted")? && row.try_get::<_, &str>("action")? == "write" {
                    one.documents.push(NewsDocument {
                        path: path.to_owned(),
                        title: row.try_get("title")?,
                        kind: row.try_get("kind")?,
                        created: row.try_get("created")?,
                    });
                }
            }
            keep(&mut found, change);
            offset += 200;
        }
        Ok(found)
    }

    /// A change with the edits that `sees` allows. `closed` counts the others.
    ///
    /// # Errors
    /// 404 when the wiki has no such change, or `sees` allows none of its edits.
    pub async fn change(&self, id: i32, sees: Sees<'_>) -> Result<ChangeView> {
        let change = self
            .db()
            .json_first(
                "select c.id, c.status, c.message, c.created_at, c.decided_at, c.note, p.name as author, p.kind as author_kind, d.name as decided_by
       from changes c join principals p on p.id = c.author_id left join principals d on d.id = c.decided_by where c.id = $1",
                &[&id],
            )
            .await?;
        let Some(Value::Object(change)) = change else { return Err(Error::wiki(404, format!("There is no change {id}."))) };
        let rows = self
            .db()
            .query(
                "select e.id, e.action, e.path, e.new_path, e.base_revision_id, coalesce(e.content, n.content) as content,
         case when e.revision_id is null then b.content else o.content end as before, o.id <> e.base_revision_id as merged, b.content as read, d.path as now_at
       from edits e left join revisions b on b.id = e.base_revision_id left join revisions n on n.id = e.revision_id
       left join lateral (select id, content from revisions where e.base_revision_id is not null and document_id = n.document_id and id < n.id
         order by id desc limit 1) o on true
       left join documents d on d.id = coalesce(n.document_id, b.document_id)
       where e.change_id = $1 order by e.id",
                &[&id],
            )
            .await?;
        let mut all: Vec<Edit> = Vec::with_capacity(rows.len());
        let mut rest: Vec<Rest> = Vec::with_capacity(rows.len());
        for row in &rows {
            let (path, new_path, now_at): (String, Option<String>, Option<String>) =
                (row.try_get("path")?, row.try_get("new_path")?, row.try_get("now_at")?);
            let (mut content, mut before, mut read): (Option<String>, Option<String>, Option<String>) =
                (row.try_get("content")?, row.try_get("before")?, row.try_get("read")?);
            // The row has no kind: an image or a file is known by the path of the edit.
            let kind = kind_of(&path);
            if is_bytes(kind) {
                for field in [&mut content, &mut before, &mut read] {
                    if let Some(kept) = field.as_deref() {
                        *field = Some(self.files().whole(kind, kept).await?);
                    }
                }
            }
            // A document that moved into a closed folder takes its older versions with it.
            let open = sees(&path) && sees(new_path.as_deref().unwrap_or(&path)) && sees(now_at.as_deref().unwrap_or(&path));
            rest.push(Rest { before, merged: row.try_get("merged")?, read, open });
            all.push(Edit {
                id: Some(row.try_get("id")?),
                action: Action::named(row.try_get("action")?)?,
                path,
                new_path,
                content,
                base_revision_id: row.try_get("base_revision_id")?,
            });
        }
        let seen = rest.iter().filter(|one| one.open).count();
        if seen == 0 {
            return Err(Error::wiki(404, format!("There is no change {id}.")));
        }
        let closed = all.len() - seen;
        let proposed = change.get("status").and_then(Value::as_str) == Some("proposed");
        // A proposal is looked at against the wiki as it is now, with all of its edits.
        let looked: Vec<(Edit, Option<Looked>)> = if proposed {
            let (_, results) = self.examine(self.db(), all, sees).await?;
            results
                .into_iter()
                .map(|result| (result.edit, Some(Looked { current: result.current, joined: result.joined, report: result.report })))
                .collect()
        } else {
            all.into_iter().map(|edit| (edit, None)).collect()
        };
        let mut views = Vec::with_capacity(seen);
        for ((edit, looked), one) in looked.into_iter().zip(rest) {
            if !one.open {
                continue;
            }
            // A proposal that was joined shows what its publication would do to the page as it is now.
            let joined = looked.as_ref().is_some_and(|looked| looked.report.merged);
            let (before, after, problems, warnings) = match looked {
                Some(Looked { current, joined: text, report }) if joined => {
                    let after = match text {
                        Some(Joined::Text(text)) => Some(text),
                        _ => current.clone(),
                    };
                    (current, after, report.problems, report.warnings)
                }
                Some(Looked { report, .. }) => (one.before, edit.content.or(one.read), report.problems, report.warnings),
                None => (one.before, edit.content.or(one.read), Vec::new(), Vec::new()),
            };
            views.push(EditView {
                id: edit.id.unwrap_or_default(),
                action: edit.action,
                kind: kind_of(edit.new_path.as_deref().unwrap_or(&edit.path)),
                path: edit.path,
                new_path: edit.new_path,
                base_revision_id: edit.base_revision_id,
                before,
                after: if edit.action == Action::Delete { None } else { after },
                merged: joined || one.merged.unwrap_or(false),
                problems,
                warnings,
            });
        }
        Ok(ChangeView { change, closed, edits: views })
    }

    /// Look at each edit against the wiki as it is now, with the other edits of the change
    /// applied. The first value is the last revision of the wiki as the examination read it.
    ///
    /// The Node server read every live document and every former path. What an edit is
    /// compared with is less: the documents at the paths of the edits, and the documents that
    /// the links and the files of the stories of the change can find. Those are read, as
    /// `near` says, and the edits are looked at as before.
    async fn examine(&self, db: &impl Queries, edits: Vec<Edit>, sees: Sees<'_>) -> Result<(i32, Vec<Examined>)> {
        // The documents at the paths that the edits name and at the paths that they write to.
        let named: HashSet<String> = edits.iter().map(|edit| fold(&edit.path)).collect();
        let places: Vec<String> = named
            .iter()
            .cloned()
            .chain(edits.iter().filter_map(|edit| edit.new_path.as_deref().map(fold)))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let rows = db
            .query(
                "select s.last, d.id, d.path, d.path_key, d.title, d.kind, d.current_revision_id, r.kind as kept_as, r.content
       from (select coalesce(max(id), 0) as last from revisions) s
       left join (documents d join revisions r on r.id = d.current_revision_id) on not d.deleted and d.path_key = any($1)",
                &[&places],
            )
            .await?;
        let stamp: i32 = rows.first().map(|row| row.try_get("last")).transpose()?.unwrap_or_default();
        let mut live: Vec<Live> = Vec::with_capacity(rows.len());
        let mut contents: HashMap<i32, String> = HashMap::with_capacity(edits.len());
        for row in rows {
            let Some(id) = row.try_get::<_, Option<i32>>("id")? else { continue };
            let one = Live {
                document: LiveDocument {
                    id,
                    path: row.try_get("path")?,
                    title: row.try_get("title")?,
                    kind: row.try_get("kind")?,
                    current_revision_id: row.try_get("current_revision_id")?,
                },
                path_key: row.try_get("path_key")?,
            };
            // The content is read of the documents that the edits name. One at a path that an edit moves to is only counted.
            if named.contains(&one.path_key) {
                contents.insert(one.document.current_revision_id, self.whole(row.try_get("kept_as")?, row.try_get("content")?).await?);
            }
            live.push(one);
        }
        let by_key: HashMap<&str, &LiveDocument> = live.iter().map(|one| (one.path_key.as_str(), &one.document)).collect();
        // The version that an author read is compared with the document only when it is not the current one.
        let read: Vec<i32> = edits
            .iter()
            .filter_map(|edit| {
                let current = by_key.get(fold(&edit.path).as_str()).map(|document| document.current_revision_id);
                edit.base_revision_id.filter(|base| current != Some(*base))
            })
            .collect();
        let bases = if read.is_empty() { HashMap::new() } else { self.bases(db, &read).await? };
        // What the change does to the documents: the ones it deletes, and the ones it writes, as they will be.
        let mut gone: HashSet<i32> = HashSet::new();
        let mut set: Vec<Resolvable> = Vec::with_capacity(edits.len());
        let mut results: Vec<Examined> = Vec::with_capacity(edits.len());
        for (index, edit) in edits.into_iter().enumerate() {
            let path = edit.new_path.as_deref().unwrap_or(&edit.path).to_owned();
            let document = by_key.get(fold(&edit.path).as_str()).copied();
            let does = match (edit.action, document, &edit.new_path) {
                (Action::Delete, ..) => Does::Delete,
                (_, None, _) => Does::Create,
                (_, _, Some(_)) => Does::Move,
                _ => Does::Edit,
            };
            let kind = kind_of(&path).ok_or_else(|| Error::internal(format!("The path `{path}` has no kind.")))?;
            // Two edits of a change are never of one document, so the content is read once.
            let current = document.map(|document| contents.remove(&document.current_revision_id).unwrap_or_default());
            let mut result = Examined {
                report: EditReport { path, problems: Vec::new(), warnings: Vec::new(), does, conflict: None, merged: false },
                document: document.cloned(),
                extraction: None,
                kind,
                joined: None,
                current,
                edit,
            };
            let (edit, report) = (&result.edit, &mut result.report);
            if let Some(document) = document {
                match edit.base_revision_id {
                    None if edit.content.as_deref() != result.current.as_deref() => {
                        report.problems.push(format!(
                            "`{}` exists. Read it, and send its revision {} as the base.",
                            edit.path, document.current_revision_id
                        ));
                    }
                    Some(base) if base != document.current_revision_id => {
                        let before = bases
                            .get(&base)
                            .filter(|before| edit.action == Action::Write && before.document_id == document.id && before.action == "write");
                        let joined = before.and_then(|before| {
                            join(kind, &before.content, result.current.as_deref().unwrap_or_default(), edit.content.as_deref())
                        });
                        if joined.is_some() {
                            report.merged = true;
                            result.joined = joined;
                        } else {
                            report.conflict = Some(document.current_revision_id);
                            report.problems.push(format!(
                                "`{}` changed since the revision {base}; it is now at {}, and the two versions change the same place. Read it again and redo the edit.",
                                edit.path, document.current_revision_id
                            ));
                        }
                    }
                    _ => {}
                }
            }
            if let Some(document) = document
                && result.edit.new_path.is_none()
                && result.edit.action == Action::Write
                && Some(result.content()) == result.current.as_deref()
                && result.edit.path == document.path
            {
                result.report.does = Does::Nothing;
                results.push(result);
                continue;
            }
            let edit = &result.edit;
            if document.is_none() && (edit.base_revision_id.is_some() || edit.action == Action::Delete || edit.content.is_none()) {
                result.report.problems.push(format!("There is no document at `{}`.", edit.path));
            }
            if edit.action == Action::Delete {
                if let Some(document) = document {
                    gone.insert(document.id);
                }
                results.push(result);
                continue;
            }
            let mut extraction = extract(kind, &result.report.path, result.content());
            // The search reads the start of the text of a document. The rest of a long one is not held until the change is written.
            if let Cow::Owned(start) = searchable(&extraction.text) {
                extraction.text = start;
            }
            result.report.problems.extend(extraction.problems.iter().cloned());
            // A new document has no id yet; a negative one stands for it while the links are read.
            let id = document.map_or(new_id(index), |document| document.id);
            set.push(Resolvable { id, path: result.report.path.clone(), title: extraction.title.clone() });
            result.extraction = Some(extraction);
            results.push(result);
        }
        // How many documents are at each path that the change writes to: the ones it writes, and the ones that stay there.
        let written: HashSet<i32> = set.iter().map(|document| document.id).collect();
        let stays = |id: i32| !gone.contains(&id) && !written.contains(&id);
        let mut paths: HashMap<String, usize> = HashMap::new();
        for key in set
            .iter()
            .map(|document| fold(&document.path))
            .chain(live.iter().filter(|one| stays(one.document.id)).map(|one| fold(&one.document.path)))
        {
            *paths.entry(key).or_default() += 1;
        }
        // A drawing that changes or goes away can stop a story that shows it, in another document.
        let drawn: Vec<i32> = results
            .iter()
            .filter(|result| result.kind != Kind::Page && result.report.does != Does::Nothing)
            .filter_map(|result| result.document.as_ref().map(|document| document.id))
            .collect();
        let shown = if drawn.is_empty() {
            Vec::new()
        } else {
            db.query(
                "select distinct s.id, s.path, r.content, l.to_id as drawn from links l join documents s on s.id = l.from_id
       join revisions r on r.id = s.current_revision_id where l.relation = 'draws' and l.to_id = any($1)",
                &[&drawn],
            )
            .await?
        };
        // What the links of the edits and the files of the stories can find, as the wiki is now.
        let mut asked = Asked::default();
        for result in &results {
            let (Action::Write, Some(extraction)) = (result.edit.action, &result.extraction) else { continue };
            for link in &extraction.links {
                asked.link(&link.target, &result.report.path);
            }
            if result.kind == Kind::LonelyChart && extraction.problems.is_empty() {
                for name in files_of_story(result.content()) {
                    asked.link(&name, &result.report.path);
                }
            }
        }
        // A story is a document, or a block of a page: a page that draws has one story for
        // each block of the kind.
        let mut told: Vec<Told<'_>> = Vec::new();
        for story in &shown {
            let (id, path, content, drawn): (i32, &str, &str, i32) =
                (story.try_get("id")?, story.try_get("path")?, story.try_get("content")?, story.try_get("drawn")?);
            if kind_of(path) == Some(Kind::Page) {
                let stories = diagram_blocks(content).into_iter().filter(|block| block.kind == Kind::LonelyChart).take(MOST_STORIES);
                told.extend(stories.map(|block| Told { id, path, drawn, content: Cow::Owned(block.content), of_page: true }));
            } else {
                told.push(Told { id, path, drawn, content: Cow::Borrowed(content), of_page: false });
            }
        }
        for story in &told {
            for name in files_of_story(&story.content) {
                asked.link(&name, story.path);
            }
        }
        let near = Near::read(db, &asked).await?;
        // The documents as they will be after the change: the ones that stay, in the order of
        // their numbers, and then the ones that the change writes, in the order of its edits.
        let seen: Vec<Resolvable> = near
            .documents
            .iter()
            .filter(|document| stays(document.id))
            .map(|document| Resolvable { id: document.id, path: document.path.clone(), title: document.title.clone() })
            .chain(set)
            .filter(|document| sees(&document.path))
            .collect();
        let resolver = Resolver::new(&seen, &near.former);
        drop(seen);
        // A document is kept when the change does not delete it: what a link finds is live, or written by the change.
        let kept = |id: i32| !gone.contains(&id);
        let live_by_id: HashMap<i32, &LiveDocument> = near
            .moved
            .iter()
            .chain(&near.documents)
            .chain(live.iter().map(|one| &one.document))
            .map(|document| (document.id, document))
            .collect();
        let edited: HashMap<i32, &Examined> = results
            .iter()
            .enumerate()
            .filter(|(_, result)| result.edit.action == Action::Write)
            .map(|(index, result)| (result.document.as_ref().map_or(new_id(index), |document| document.id), result))
            .collect();
        let find = |id: i32| {
            if !kept(id) {
                return None;
            }
            match edited.get(&id) {
                Some(result) => Some(Drawn::Written { path: &result.report.path, content: result.content() }),
                None => live_by_id.get(&id).map(|document| Drawn::Kept { path: &document.path, revision: document.current_revision_id }),
            }
        };
        let stopped = join_all(told.iter().map(async |story| -> Result<Option<(i32, String)>> {
            let Told { id, path, drawn, ref content, of_page } = *story;
            if edited.contains_key(&id) || !kept(id) || !sees(path) {
                return Ok(None);
            }
            // A page may hold stories that draw other files: only the ones that this change can stop are built.
            let names = |name: String| resolver.resolve(&name, path).is_none_or(|found| found == drawn || !kept(found));
            if of_page && !files_of_story(content).into_iter().any(names) {
                return Ok(None);
            }
            let StoryResult::Refused { diagnostics } = self.play(db, path, content, &resolver, &find).await? else { return Ok(None) };
            let story = if of_page { format!("A story of the page `{path}`") } else { format!("The story `{path}`") };
            Ok(Some((drawn, format!("{story} shows this and would stop playing. {diagnostics}"))))
        }))
        .await
        .into_iter()
        .collect::<Result<Vec<_>>>()?;
        // Where the change deletes a document that is in the wiki: the place of that edit, by the path of the document.
        let deleted_at: HashMap<String, usize> = results
            .iter()
            .enumerate()
            .filter(|(_, result)| result.edit.action == Action::Delete && result.document.is_some())
            .map(|(place, result)| (fold(&result.edit.path), place))
            .collect();
        // What each edit learns from the other documents: what stops it, and what its author should know.
        let found = join_all(results.iter().enumerate().map(async |(place, result)| -> Result<(Vec<String>, Vec<String>)> {
            let (mut problems, mut warnings) = (Vec::new(), Vec::new());
            let (Action::Write, Some(extraction)) = (result.edit.action, &result.extraction) else { return Ok((problems, warnings)) };
            let report = &result.report;
            if paths.get(&fold(&report.path)).copied().unwrap_or(0) > 1 {
                problems.push(format!("Another document is at `{}`.", report.path));
            }
            // The edits of a change are written in their order, so a document that is deleted
            // later is still at its path when this one arrives there.
            if report.does != Does::Nothing && deleted_at.get(&fold(&report.path)).is_some_and(|later| *later > place) {
                problems.push(format!("The change deletes the document at `{}` after this edit. Put the deletion before it.", report.path));
            }
            for link in &extraction.links {
                if resolver.resolve(&link.target, &report.path).is_none_or(|id| !kept(id)) {
                    warnings.push(format!("`[[{}]]` names no document, or more than one.", link.target));
                }
            }
            if result.kind == Kind::LonelyChart && extraction.problems.is_empty() {
                match self.play(db, &report.path, result.content(), &resolver, &find).await? {
                    StoryResult::Refused { diagnostics } => problems.push(diagnostics),
                    StoryResult::Ready { diagnostics, .. } | StoryResult::Unchecked { diagnostics } => {
                        if !diagnostics.is_empty() {
                            warnings.push(diagnostics);
                        }
                    }
                }
            }
            let diagrams = self.mermaid_problems(result.kind, result.content()).await;
            if result.kind == Kind::Mermaid {
                problems.extend(diagrams);
            } else {
                // A page stays a page with a diagram that does not draw, so its author is only told.
                warnings.extend(diagrams.into_iter().map(|problem| format!("A Mermaid diagram of this page cannot be drawn. {problem}")));
            }
            // A diagram of another kind written in the page is told what its document is told.
            let mut stories = 0;
            for block in drawn_in(result.kind, result.content()) {
                if block.kind == Kind::LonelyChart {
                    stories += 1;
                    if stories > MOST_STORIES {
                        continue;
                    }
                }
                let label = KINDS.iter().find(|info| info.kind == block.kind).map_or(block.kind.as_str(), |info| info.label);
                let line = block.line + 1;
                let wrong = extract(block.kind, &report.path, &block.content).problems;
                if !wrong.is_empty() {
                    let done = if block.kind == Kind::LonelyChart { "played" } else { "drawn" };
                    warnings.push(format!("The {label} at line {line} of this page cannot be {done}. {}", wrong.join(" ")));
                } else if block.kind == Kind::LonelyChart {
                    match self.play(db, &report.path, &block.content, &resolver, &find).await? {
                        StoryResult::Refused { diagnostics } => {
                            warnings.push(format!("The {label} at line {line} of this page cannot be played. {diagnostics}"));
                        }
                        StoryResult::Unchecked { diagnostics } => {
                            warnings.push(format!("The {label} at line {line} of this page is not checked. {diagnostics}"));
                        }
                        StoryResult::Ready { diagnostics, .. } => {
                            if !diagnostics.is_empty() {
                                warnings
                                    .push(format!("The {label} at line {line} of this page plays, and its compiler says: {diagnostics}"));
                            }
                        }
                    }
                }
            }
            if stories > MOST_STORIES {
                warnings.push(format!(
                    "This page has {stories} chart++ stories, and a change checks the first {MOST_STORIES}. The others are not checked."
                ));
            }
            Ok((problems, warnings))
        }))
        .await
        .into_iter()
        .collect::<Result<Vec<_>>>()?;
        drop(edited);
        for (drawn, warning) in stopped.into_iter().flatten() {
            if let Some(result) = results.iter_mut().find(|result| result.document.as_ref().is_some_and(|document| document.id == drawn)) {
                result.report.warnings.push(warning);
            }
        }
        for (result, (problems, warnings)) in results.iter_mut().zip(found) {
            result.report.problems.extend(problems);
            result.report.warnings.extend(warnings);
        }
        Ok((stamp, results))
    }

    /// What `mermaidProblem` of `mermaid` says of each diagram of a document: of the document
    /// itself for a `.mmd`, and of each diagram that `mermaidOf` of `markdown` finds in a page,
    /// in the order of the page. Nothing for a diagram that draws, and for another kind of
    /// document. Mermaid is asked in the interpreter of the server that this wiki tells, and in
    /// the one of the whole program when it tells none.
    async fn mermaid_problems(&self, kind: Kind, content: &str) -> Vec<String> {
        let diagrams = match kind {
            Kind::Mermaid => vec![content.to_owned()],
            // A page is read as Markdown to find its diagrams, and only when it can have one.
            Kind::Page if may_draw(content) => mermaid_of(content),
            _ => return Vec::new(),
        };
        let engine = self.told.as_ref().map_or_else(Engine::shared, AppState::part::<Engine>);
        let mut problems = Vec::new();
        for diagram in &diagrams {
            problems.extend(mermaid_problem(&engine, diagram).await);
        }
        problems
    }

    /// The base64 of what a revision holds, for an image or a file, and the text of any other.
    async fn whole(&self, kind: &str, content: String) -> Result<String> {
        let kind = kind_named(kind)?;
        if is_bytes(Some(kind)) { self.files().whole(Some(kind), &content).await } else { Ok(content) }
    }

    /// The versions that the authors of some edits had read.
    async fn bases(&self, db: &impl Queries, ids: &[i32]) -> Result<HashMap<i32, Base>> {
        let mut bases = HashMap::with_capacity(ids.len());
        for row in db.query("select id, document_id, action, kind, content from revisions where id = any($1)", &[&ids]).await? {
            let content = self.whole(row.try_get("kind")?, row.try_get("content")?).await?;
            bases.insert(row.try_get("id")?, Base { document_id: row.try_get("document_id")?, action: row.try_get("action")?, content });
        }
        Ok(bases)
    }

    /// Write what the edits of a change do, as they were examined in the transaction that holds
    /// the lock, or before it when the wiki did not change since.
    ///
    /// The Node server wrote one edit after the other: a document, a revision, the edit, the
    /// links. Here the rows of each table go together, in the order of the edits, so the
    /// numbers that PostgreSQL gives are the same. One kind of change is still written one
    /// edit after the other, because there the order decides what is written: see
    /// [`entangled`].
    async fn apply(&self, tx: &impl Queries, id: i32, decider: &Principal, results: &[Examined]) -> Result<()> {
        // Whoever publishes or approves is one of those who change every document of it, where it is now too.
        let touched = results.iter().flat_map(|result| {
            let edit = &result.edit;
            [
                edit.path.as_str(),
                edit.new_path.as_deref().unwrap_or(&edit.path),
                result.document.as_ref().map_or(edit.path.as_str(), |document| &document.path),
            ]
        });
        if let Some(kept) = protected_among(decider, touched) {
            return Err(Error::wiki(403, format!("Only some people change `{kept}`. One of them decides.")));
        }
        refuse(results.iter().map(|result| &result.report))?;
        // Free the paths first, so that two documents can exchange theirs in one change.
        let moving: Vec<i32> = results
            .iter()
            .filter(|result| result.edit.new_path.is_some())
            .filter_map(|result| result.document.as_ref().map(|document| document.id))
            .collect();
        if !moving.is_empty() {
            tx.execute("update documents set path_key = chr(1) || id where id = any($1)", &[&moving]).await?;
        }
        let written =
            if entangled(results) { self.write_in_turn(tx, id, results).await? } else { self.write_together(tx, id, results).await? };
        link(tx, results, &written).await
    }

    /// The documents, the revisions and the edits of a change, each table in one statement or
    /// a few. The answer has the document that each edit wrote, or nothing for an edit that
    /// does nothing.
    async fn write_together(&self, tx: &impl Queries, id: i32, results: &[Examined]) -> Result<Vec<Option<i32>>> {
        let mut written: Vec<Option<i32>> = results
            .iter()
            .map(|result| result.document.as_ref().filter(|_| result.report.does != Does::Nothing).map(|document| document.id))
            .collect();
        // A path that was deleted continues its history, and any other new path is a new document.
        let new: Vec<usize> =
            (0..results.len()).filter(|index| results[*index].document.is_none() && results[*index].report.does != Does::Nothing).collect();
        if !new.is_empty() {
            let keys: Vec<String> = new.iter().map(|index| fold(&results[*index].report.path)).collect();
            let mut gone: HashMap<String, i32> = HashMap::new();
            for row in tx
                .query("select distinct on (path_key) path_key, id from documents where deleted and path_key = any($1) order by path_key, id desc", &[&keys])
                .await?
            {
                gone.insert(row.try_get("path_key")?, row.try_get("id")?);
            }
            let fresh: Vec<usize> = new.iter().zip(&keys).filter(|(_, key)| !gone.contains_key(*key)).map(|(index, _)| *index).collect();
            for (index, key) in new.iter().zip(&keys) {
                written[*index] = gone.get(key).copied();
            }
            if !fresh.is_empty() {
                let paths: Vec<&str> = fresh.iter().map(|index| results[*index].report.path.as_str()).collect();
                let keys: Vec<String> = paths.iter().map(|path| fold(path)).collect();
                let kinds: Vec<&str> = fresh.iter().map(|index| results[*index].kind.as_str()).collect();
                let rows = tx
                    .query(
                        "insert into documents (path, path_key, kind, title, deleted)
           select v.path, v.path_key, v.kind, v.path, true from unnest($1::text[], $2::text[], $3::text[]) with ordinality as v (path, path_key, kind, place)
           order by v.place returning id",
                        &[&paths, &keys, &kinds],
                    )
                    .await?;
                if rows.len() != fresh.len() {
                    return Err(Error::internal("The database did not answer one document for each new path."));
                }
                for (index, row) in fresh.iter().zip(&rows) {
                    written[*index] = Some(row.try_get("id")?);
                }
            }
        }
        // The revision that each edit leaves: the one it writes, or the current one when it does nothing.
        let mut revisions: Vec<Option<i32>> = results
            .iter()
            .map(|result| {
                result.document.as_ref().filter(|_| result.report.does == Does::Nothing).map(|document| document.current_revision_id)
            })
            .collect();
        // What each edit writes, in runs: a statement carries the contents of a run, and a large content goes alone.
        let mut run: Vec<Writing<'_>> = Vec::new();
        let mut carried = 0;
        for (index, result) in results.iter().enumerate() {
            let Some(document) = written[index] else { continue };
            let one = Writing::of(self, index, document, result).await?;
            if !run.is_empty() && carried + one.size() > MOST_TOGETHER {
                write_run(tx, id, &run, &mut revisions).await?;
                run.clear();
                carried = 0;
            }
            carried += one.size();
            run.push(one);
        }
        if !run.is_empty() {
            write_run(tx, id, &run, &mut revisions).await?;
        }
        drop(run);
        // The revision now holds the content; the edit keeps only where it went.
        let (edits, revisions): (Vec<i32>, Vec<Option<i32>>) =
            results.iter().zip(revisions).filter_map(|(result, revision)| result.edit.id.map(|edit| (edit, revision))).unzip();
        tx.execute(
            "update edits set content = null, revision_id = v.revision from unnest($1::int[], $2::int[]) as v (id, revision) where edits.id = v.id",
            &[&edits, &revisions],
        )
        .await?;
        Ok(written)
    }

    /// The documents, the revisions and the edits of a change, one edit after the other, with
    /// the statements that the Node server ran. The answer is the one of
    /// [`Wiki::write_together`].
    async fn write_in_turn(&self, tx: &impl Queries, id: i32, results: &[Examined]) -> Result<Vec<Option<i32>>> {
        let mut written: Vec<Option<i32>> = Vec::with_capacity(results.len());
        for result in results {
            let Examined { edit, document, kind, report, .. } = result;
            let (path, kind) = (report.path.as_str(), kind.as_str());
            if report.does == Does::Nothing {
                tx.execute(
                    "update edits set content = null, revision_id = $1 where id = $2",
                    &[&document.as_ref().map(|document| document.current_revision_id), &edit.id],
                )
                .await?;
                written.push(None);
                continue;
            }
            let document_id = match document {
                Some(document) => document.id,
                None => {
                    // A path that was deleted continues its history.
                    let gone = tx
                        .first("select id from documents where path_key = $1 and deleted order by id desc limit 1", &[&fold(path)])
                        .await?;
                    match gone {
                        Some(gone) => gone.try_get("id")?,
                        None => tx
                            .one(
                                "insert into documents (path, path_key, kind, title, deleted) values ($1, $2, $3, $1, true) returning id",
                                &[&path, &fold(path), &kind],
                            )
                            .await?
                            .try_get("id")?,
                    }
                }
            };
            written.push(Some(document_id));
            let one = Writing::of(self, 0, document_id, result).await?;
            let revision: i32 = tx
                .one(
                    "insert into revisions (document_id, change_id, action, path, kind, title, content)
         values ($1, $2, $3, $4, $5, $6, $7) returning id",
                    &[&document_id, &id, &edit.action.as_str(), &path, &kind, &one.title, &one.stored.as_ref()],
                )
                .await?
                .try_get("id")?;
            // The revision now holds the content; the edit keeps only where it went.
            tx.execute("update edits set content = null, revision_id = $1 where id = $2", &[&revision, &edit.id]).await?;
            tx.execute(
                "update documents set path = $2, path_key = $3, kind = $4, title = $5, tags = $6, deleted = $7, current_revision_id = $8, review_on = $12::date,
           search = setweight(to_tsvector('simple', $9), 'A') || setweight(to_tsvector('portuguese', $5), 'A')
             || to_tsvector('portuguese', $10) || to_tsvector('english', $10) || to_tsvector('simple', $11)
         where id = $1",
                &[
                    &document_id,
                    &path,
                    &fold(path),
                    &kind,
                    &one.title,
                    &one.tags,
                    &(edit.action == Action::Delete),
                    &revision,
                    &one.names,
                    &one.words.as_ref(),
                    &one.folded,
                    &one.review,
                ],
            )
            .await?;
        }
        Ok(written)
    }
}

/// The most bytes of contents and of words that one statement carries to the database. A
/// change of many small edits goes in one statement for each table, and a content larger
/// than this goes alone, so the server never holds a second copy of a whole large change.
const MOST_TOGETHER: usize = 1 << 20;

/// Whether the order of the edits decides what is written, so that they are written one
/// after the other, as the Node server wrote them: a change that deletes a document and
/// writes another at its path. When the deletion is first, a new page there continues the
/// document that was just deleted. When it is last, the examination of the change refuses the
/// edit that writes there, so such a change does not arrive here.
fn entangled(results: &[Examined]) -> bool {
    let deleted: HashSet<String> = results
        .iter()
        .filter(|result| result.edit.action == Action::Delete && result.document.is_some())
        .map(|result| fold(&result.edit.path))
        .collect();
    !deleted.is_empty()
        && results.iter().any(|result| {
            result.edit.action == Action::Write && result.report.does != Does::Nothing && deleted.contains(&fold(&result.report.path))
        })
}

/// What an edit writes in `revisions` and in `documents`.
struct Writing<'r> {
    /// The place of the edit in its change.
    index: usize,
    document: i32,
    action: Action,
    path: &'r str,
    kind: &'r str,
    title: &'r str,
    /// The content as the revision keeps it: the name of the file in the storage, for an
    /// image or a file of a wiki that has one.
    stored: Cow<'r, str>,
    tags: &'r [String],
    /// The title and the tags, folded, for the search.
    names: String,
    /// The words that the search reads, and the same words folded.
    words: Cow<'r, str>,
    folded: String,
    review: Option<Day>,
}

impl<'r> Writing<'r> {
    async fn of(wiki: &Wiki, index: usize, document: i32, result: &'r Examined) -> Result<Self> {
        let Examined { edit, extraction, report, .. } = result;
        let title: &str = match (extraction, &result.document) {
            (Some(found), _) => &found.title,
            (None, Some(document)) => &document.title,
            (None, None) => &report.path,
        };
        // An image or a file goes to the storage, when the wiki has one. Any other content is saved as it is.
        let stored = if is_bytes(Some(result.kind)) {
            Cow::Owned(wiki.files().keep(Some(result.kind), result.content()).await?)
        } else {
            Cow::Borrowed(result.content())
        };
        let tags: &[String] = extraction.as_ref().map_or(&[][..], |found| found.tags.as_slice());
        let words = searchable(extraction.as_ref().map_or("", |found| &found.text));
        Ok(Self {
            index,
            document,
            action: edit.action,
            path: &report.path,
            kind: result.kind.as_str(),
            title,
            stored,
            tags,
            names: fold(&format!("{title} {}", tags.join(" "))),
            folded: fold(&words),
            words,
            review: extraction.as_ref().and_then(|found| found.review.clone()).map(Day),
        })
    }

    /// The bytes that the statements of this edit carry.
    fn size(&self) -> usize {
        self.stored.len() + self.words.len() + self.folded.len()
    }
}

/// Write the revisions of some edits and what their documents become, in the order of the
/// edits, and keep the number of each revision at the place of its edit.
async fn write_run(tx: &impl Queries, change: i32, run: &[Writing<'_>], revisions: &mut [Option<i32>]) -> Result<()> {
    let documents: Vec<i32> = run.iter().map(|one| one.document).collect();
    let actions: Vec<&str> = run.iter().map(|one| one.action.as_str()).collect();
    let paths: Vec<&str> = run.iter().map(|one| one.path).collect();
    let kinds: Vec<&str> = run.iter().map(|one| one.kind).collect();
    let titles: Vec<&str> = run.iter().map(|one| one.title).collect();
    let contents: Vec<&str> = run.iter().map(|one| one.stored.as_ref()).collect();
    let rows = tx
        .query(
            "insert into revisions (document_id, change_id, action, path, kind, title, content)
       select v.document_id, $1, v.action, v.path, v.kind, v.title, v.content
       from unnest($2::int[], $3::text[], $4::text[], $5::text[], $6::text[], $7::text[]) with ordinality
         as v (document_id, action, path, kind, title, content, place)
       order by v.place returning id",
            &[&change, &documents, &actions, &paths, &kinds, &titles, &contents],
        )
        .await?;
    if rows.len() != run.len() {
        return Err(Error::internal("The database did not answer one revision for each edit."));
    }
    let mut written: Vec<i32> = Vec::with_capacity(run.len());
    for (one, row) in run.iter().zip(&rows) {
        let revision: i32 = row.try_get("id")?;
        revisions[one.index] = Some(revision);
        written.push(revision);
    }
    drop(contents);
    let keys: Vec<String> = run.iter().map(|one| fold(one.path)).collect();
    let deleted: Vec<bool> = run.iter().map(|one| one.action == Action::Delete).collect();
    let reviews: Vec<Option<&Day>> = run.iter().map(|one| one.review.as_ref()).collect();
    let names: Vec<&str> = run.iter().map(|one| one.names.as_str()).collect();
    let words: Vec<&str> = run.iter().map(|one| one.words.as_ref()).collect();
    let folded: Vec<&str> = run.iter().map(|one| one.folded.as_str()).collect();
    // The tags of all the documents in one list, each with the place of its document in the run.
    let (tags, of): (Vec<&str>, Vec<i32>) =
        run.iter().zip(1..).flat_map(|(one, place)| one.tags.iter().map(move |tag| (tag.as_str(), place))).unzip();
    tx.execute(
        "update documents d set path = v.path, path_key = v.path_key, kind = v.kind, title = v.title,
         tags = coalesce((select array_agg(t.tag order by t.place) from unnest($12::text[], $13::int[]) with ordinality as t (tag, of, place)
           where t.of = v.place), '{}'),
         deleted = v.deleted, current_revision_id = v.revision, review_on = v.review,
         search = setweight(to_tsvector('simple', v.names), 'A') || setweight(to_tsvector('portuguese', v.title), 'A')
           || to_tsvector('portuguese', v.words) || to_tsvector('english', v.words) || to_tsvector('simple', v.folded)
       from unnest($1::int[], $2::text[], $3::text[], $4::text[], $5::text[], $6::boolean[], $7::int[], $8::date[], $9::text[], $10::text[], $11::text[])
         with ordinality as v (id, path, path_key, kind, title, deleted, revision, review, names, words, folded, place)
       where d.id = v.id",
        &[&documents, &paths, &keys, &kinds, &titles, &deleted, &written, &reviews, &names, &words, &folded, &tags, &of],
    )
    .await?;
    Ok(())
}

/// Write the links of the documents of a change, and find again what the links of other
/// documents name where this change can move it. A link finds a document by a path, by a
/// path it had, or by a name that only one document has. So the other links are the ones
/// whose target is a path that a document of the change took or left, a path that one of
/// them ever had when it moved, was deleted or came back, or a name or a title that one of
/// them took or left.
///
/// The Node server wrote each link with nothing found, and then found every link of the wiki
/// again. Here a link of the change is written with what it finds, and a link that is not
/// read would find the same document, since nothing that it can name changed: the rows are
/// the same, with the same numbers.
async fn link(tx: &impl Queries, results: &[Examined], written: &[Option<i32>]) -> Result<()> {
    let mut own: Vec<i32> = Vec::new();
    // The folded paths whose document changed, the names that a document took or left, and
    // the documents whose former paths answer or stop answering.
    let (mut paths, mut wanted): (BTreeSet<String>, BTreeSet<String>) = (BTreeSet::new(), BTreeSet::new());
    let mut histories: Vec<i32> = Vec::new();
    // The links that the change writes: the document, the path it has now, and the link.
    let mut new: Vec<(i32, &str, &Link)> = Vec::new();
    let mut asked = Asked::default();
    for (result, id) in results.iter().zip(written) {
        let Some(id) = *id else { continue };
        own.push(id);
        let before = result.document.as_ref().map(|document| Resolvable { id, path: document.path.clone(), title: document.title.clone() });
        let after = result.extraction.as_ref().filter(|_| result.edit.action == Action::Write).map(|found| Resolvable {
            id,
            path: result.report.path.clone(),
            title: found.title.clone(),
        });
        let (was_at, is_at) = (before.as_ref().map(|document| fold(&document.path)), after.as_ref().map(|document| fold(&document.path)));
        if was_at != is_at {
            paths.extend(was_at);
            paths.extend(is_at);
        }
        let (had, has) =
            (before.as_ref().map(Resolvable::names).unwrap_or_default(), after.as_ref().map(Resolvable::names).unwrap_or_default());
        wanted.extend(had.iter().filter(|name| !has.contains(name)).cloned());
        wanted.extend(has.iter().filter(|name| !had.contains(name)).cloned());
        // The paths that a document had answer for it while it is live and at another path.
        if before.as_ref().map(|document| &document.path) != after.as_ref().map(|document| &document.path) {
            histories.push(id);
        }
        for link in result.extraction.iter().flat_map(|found| &found.links) {
            asked.link(&link.target, &result.report.path);
            new.push((id, &result.report.path, link));
        }
    }
    tx.execute("delete from links where from_id = any($1)", &[&own]).await?;
    if !histories.is_empty() {
        for row in tx.query("select distinct path from revisions where document_id = any($1)", &[&histories]).await? {
            paths.insert(fold(row.try_get("path")?));
        }
    }
    for path in &paths {
        near::ends_of(path, &mut wanted);
    }
    // The links of the other documents whose target is one of those. What is asked by its
    // key brings more than what is asked: the target is compared here.
    let links = if wanted.is_empty() {
        Vec::new()
    } else {
        let keys: Vec<String> = wanted.iter().map(|name| key(name)).collect::<BTreeSet<_>>().into_iter().collect();
        tx.query(
            concat!(
                "select l.id, l.target, l.to_id, d.path, d.deleted from links l join documents d on d.id = l.from_id where ",
                near::key_of!("l.target"),
                " = any($1)"
            ),
            &[&keys],
        )
        .await?
    };
    let mut moved: Vec<(i32, &str, &str, Option<i32>)> = Vec::with_capacity(links.len());
    for link in &links {
        let target: &str = link.try_get("target")?;
        if Sought::of(target, "").is_none_or(|sought| !wanted.contains(&sought.wanted)) {
            continue;
        }
        let source: &str = if link.try_get("deleted")? { "" } else { link.try_get("path")? };
        asked.link(target, source);
        moved.push((link.try_get("id")?, target, source, link.try_get("to_id")?));
    }
    let resolver = Near::read(tx, &asked).await?.resolver();
    if !new.is_empty() {
        let from: Vec<i32> = new.iter().map(|(id, ..)| *id).collect();
        let targets: Vec<&str> = new.iter().map(|(.., link)| link.target.as_str()).collect();
        let relations: Vec<&str> = new.iter().map(|(.., link)| link.relation.as_str()).collect();
        let found: Vec<Option<i32>> = new.iter().map(|(_, path, link)| resolver.resolve(&link.target, path)).collect();
        tx.execute(
            "insert into links (from_id, target, relation, to_id)
       select v.from_id, v.target, v.relation, v.to_id from unnest($1::int[], $2::text[], $3::text[], $4::int[]) with ordinality
         as v (from_id, target, relation, to_id, place)
       order by v.place",
            &[&from, &targets, &relations, &found],
        )
        .await?;
    }
    let (mut ids, mut targets): (Vec<i32>, Vec<Option<i32>>) = (Vec::new(), Vec::new());
    for (id, target, source, was) in moved {
        let to = resolver.resolve(target, source);
        if to != was {
            ids.push(id);
            targets.push(to);
        }
    }
    if !ids.is_empty() {
        tx.execute(
            "update links set to_id = v.to_id from unnest($1::int[], $2::int[]) as v (id, to_id) where links.id = v.id",
            &[&ids, &targets],
        )
        .await?;
    }
    Ok(())
}

/// Keep a change and its edits, and give each edit its number. The answer is the number of
/// the change and the last revision that the wiki has, which a publication always moves.
///
/// The Node server kept a change as a proposal, each edit with its content, and then, to
/// publish it, said that it was published and took the content out of each edit. A change
/// that is published at once is kept here as it ends: published by its author at the moment
/// of the transaction, its edits without content, which goes to the revisions alone. The
/// rows are the same, and a large content goes to the database once and not twice.
async fn save(tx: &impl Queries, author: &Principal, message: &str, results: &mut [Examined], publish: bool) -> Result<(i32, i32)> {
    let (mut change, mut last): (Option<i32>, i32) = (None, 0);
    let mut start = 0;
    while start < results.len() {
        // A statement carries the edits of a run: a proposal with large contents takes more than one.
        let size = |result: &Examined| if publish { 0 } else { result.edit.content.as_ref().map_or(0, String::len) };
        let (mut end, mut carried) = (start + 1, size(&results[start]));
        while end < results.len() && carried + size(&results[end]) <= MOST_TOGETHER {
            carried += size(&results[end]);
            end += 1;
        }
        let run = &mut results[start..end];
        let actions: Vec<&str> = run.iter().map(|result| result.edit.action.as_str()).collect();
        let paths: Vec<&str> = run.iter().map(|result| result.edit.path.as_str()).collect();
        let moved: Vec<Option<&str>> = run.iter().map(|result| result.edit.new_path.as_deref()).collect();
        let contents: Vec<Option<&str>> = run.iter().map(|result| result.edit.content.as_deref().filter(|_| !publish)).collect();
        let bases: Vec<Option<i32>> = run.iter().map(|result| result.edit.base_revision_id).collect();
        let rows = match change {
            None => {
                tx.query(
                    "with change as (
             insert into changes (status, author_id, message, decided_by, decided_at)
             values (case when $1::boolean then 'published' else 'proposed' end, $2::int, $3::text, case when $1::boolean then $2::int end,
               case when $1::boolean then now() end)
             returning id)
           insert into edits (change_id, action, path, new_path, content, base_revision_id)
           select change.id, v.action, v.path, v.new_path, v.content, v.base
           from change, unnest($4::text[], $5::text[], $6::text[], $7::text[], $8::int[]) with ordinality
             as v (action, path, new_path, content, base, place)
           order by v.place
           returning id, change_id, (select coalesce(max(id), 0) from revisions) as last",
                    &[&publish, &author.id, &message, &actions, &paths, &moved, &contents, &bases],
                )
                .await?
            }
            Some(change) => {
                tx.query(
                    "insert into edits (change_id, action, path, new_path, content, base_revision_id)
           select $1, v.action, v.path, v.new_path, v.content, v.base
           from unnest($2::text[], $3::text[], $4::text[], $5::text[], $6::int[]) with ordinality
             as v (action, path, new_path, content, base, place)
           order by v.place
           returning id, change_id, 0 as last",
                    &[&change, &actions, &paths, &moved, &contents, &bases],
                )
                .await?
            }
        };
        if rows.len() != run.len() {
            return Err(Error::internal("The database did not answer one row for each edit."));
        }
        drop((actions, paths, moved, contents));
        if let (None, Some(first)) = (change, rows.first()) {
            (change, last) = (Some(first.try_get("change_id")?), first.try_get("last")?);
        }
        for (result, row) in run.iter_mut().zip(&rows) {
            result.edit.id = Some(row.try_get("id")?);
        }
        start = end;
    }
    let change = change.ok_or_else(|| Error::internal("A change has an edit."))?;
    Ok((change, last))
}

/// Say that a proposal is published, by whom and with which note.
async fn decide(tx: &impl Queries, id: i32, decider: &Principal, note: &str) -> Result<()> {
    let change = tx
        .first(
            "update changes set status = 'published', decided_by = $2, decided_at = now(), note = $3
       where id = $1 and status = 'proposed' returning id",
            &[&id, &decider.id, &trim(note)],
        )
        .await?;
    if change.is_none() {
        return Err(Error::wiki(409, format!("The change {id} is not waiting for a decision.")));
    }
    Ok(())
}

/// The number that stands for a new document while the links of a change are read.
fn new_id(index: usize) -> i32 {
    -1 - i32::try_from(index).unwrap_or(i32::MAX - 1)
}

/// A story that shows a drawing that a change writes or deletes: a document, or one block of
/// a page.
struct Told<'a> {
    /// The document that holds the story.
    id: i32,
    path: &'a str,
    /// The drawing that the change touches.
    drawn: i32,
    content: Cow<'a, str>,
    of_page: bool,
}

/// The diagrams written in the text of a page that are not Mermaid's, which has a check of its
/// own. Nothing for another kind of document, and for a page with no fence of a block.
fn drawn_in(kind: Kind, content: &str) -> Vec<DiagramBlock> {
    if kind != Kind::Page || !(content.contains("```") || content.contains("~~~")) {
        return Vec::new();
    }
    diagram_blocks(content).into_iter().filter(|block| block.kind != Kind::Mermaid).collect()
}

/// Whether a page can have a Mermaid diagram: it has a line of three backticks or tildes, which
/// starts a block of code, and the word `mermaid`, which names the block. Without both,
/// `mermaid_of` finds no diagram, and the page is not read as Markdown to learn it.
fn may_draw(content: &str) -> bool {
    (content.contains("```") || content.contains("~~~")) && content.as_bytes().windows(7).any(|word| word.eq_ignore_ascii_case(b"mermaid"))
}

/// Two edits of one document that started from the same version. A move goes with any content.
/// Only a text is joined: a drawing is one structure, and half of each would be neither.
fn join(kind: Kind, base: &str, current: &str, proposed: Option<&str>) -> Option<Joined> {
    match proposed {
        None => Some(Joined::Current),
        Some(proposed) if proposed == base => Some(Joined::Current),
        Some(proposed) if matches!(kind, Kind::Page | Kind::LonelyChart | Kind::Mermaid) => merge(base, current, proposed)
            .filter(|joined| kind != Kind::Page || whole_drawings(joined, current, proposed))
            .map(Joined::Text),
        Some(_) => None,
    }
}

/// Whether each drawing written in a joined page is whole: the drawing of one of the two
/// versions, and not lines of both. A drawing in a block of a page is one structure, as its
/// document is, while a Mermaid diagram and a story are text and are joined as text.
fn whole_drawings(joined: &str, current: &str, proposed: &str) -> bool {
    let drawings = |text: &str| -> Vec<DiagramBlock> {
        drawn_in(Kind::Page, text).into_iter().filter(|block| block.kind != Kind::LonelyChart).collect()
    };
    let joined = drawings(joined);
    if joined.is_empty() {
        return true;
    }
    let (current, proposed) = (drawings(current), drawings(proposed));
    // A set, since a page holds as many drawings as its size allows.
    let known: HashSet<(Kind, &str)> = current.iter().chain(&proposed).map(|one| (one.kind, one.content.as_str())).collect();
    joined.iter().all(|block| known.contains(&(block.kind, block.content.as_str())))
}

/// The index of PostgreSQL holds at most 1 MB of words for a document.
fn searchable(text: &str) -> Cow<'_, str> {
    if len16(text) <= 200_000 { Cow::Borrowed(text) } else { Cow::Owned(slice16(text, 0, 200_000)) }
}

fn normalize(inputs: Vec<EditInput>) -> Result<Vec<Edit>> {
    if inputs.is_empty() || inputs.len() > MOST_EDITS {
        return Err(Error::wiki(400, format!("A change has 1 to {MOST_EDITS} edits.")));
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut edits = Vec::with_capacity(inputs.len());
    let mut bases = Vec::with_capacity(inputs.len());
    for input in inputs {
        let path = valid_path(&input.path)?;
        let moved = input.new_path.as_deref().map(valid_path).transpose()?;
        if !seen.insert(fold(&path)) {
            return Err(Error::wiki(400, format!("The change edits `{path}` twice.")));
        }
        if input.action == Action::Write && input.content.is_none() && moved.is_none() {
            return Err(Error::wiki(400, format!("The edit of `{path}` has neither content nor a new path.")));
        }
        let delete = input.action == Action::Delete;
        edits.push(Edit {
            id: None,
            action: input.action,
            new_path: moved.filter(|moved| !delete && *moved != path),
            path,
            content: input.content.filter(|_| !delete),
            base_revision_id: None,
        });
        bases.push(input.base_revision);
    }
    // A number that the database does not hold was refused by the database in the Node
    // server, after every path was read.
    for (edit, base) in edits.iter_mut().zip(bases) {
        edit.base_revision_id = base.map(int).transpose()?;
    }
    Ok(edits)
}

fn valid_path(input: &str) -> Result<String> {
    check_path(input).map_err(|problem| Error::wiki(400, problem))
}

fn refuse<'r>(reports: impl Iterator<Item = &'r EditReport>) -> Result<()> {
    let refused: Vec<&EditReport> = reports.filter(|report| !report.problems.is_empty()).collect();
    if refused.is_empty() {
        return Ok(());
    }
    let message = refused.iter().map(|report| format!("{}: {}", report.path, report.problems.join(" "))).collect::<Vec<_>>().join("\n");
    Err(Error::with_details(422, message, serde_json::to_value(&refused).map_err(Error::internal)?))
}

fn require_reviewer(person: &Principal) -> Result<()> {
    require_role(person, Role::Editor)?;
    if person.kind != principals::Kind::Person {
        return Err(Error::wiki(403, "A person decides a proposal, not an agent."));
    }
    Ok(())
}

/// The first of some paths that only some people change, and this one is not among them.
///
/// ```
/// use wiki_pp_server::principals::Principal;
/// use wiki_pp_server::wiki::protected_among;
/// let mut person = Principal::visitor();
/// person.protected = vec!["rules/".to_owned()];
/// assert_eq!(protected_among(&person, ["Home.md", "Rules/Pay.md"]), Some("Rules/Pay.md"));
/// assert_eq!(protected_among(&person, ["Home.md"]), None);
/// ```
pub fn protected_among<'p>(person: &Principal, paths: impl IntoIterator<Item = &'p str>) -> Option<&'p str> {
    paths.into_iter().find(|path| {
        let key = fold(path);
        person.protected.iter().any(|rule| covers(rule, &key))
    })
}

/// Whether someone publishes a change of some paths without a review: an editor does, and a
/// proposer does under the folders that the owner named, except where only some people change
/// a document and this one is not among them.
#[must_use]
pub fn may_publish(author: &Principal, paths: &[&str]) -> bool {
    if protected_among(author, paths.iter().copied()).is_some() {
        return false;
    }
    if at_least(author, Role::Editor) {
        return true;
    }
    at_least(author, Role::Proposer)
        && !paths.is_empty()
        && paths.iter().all(|path| {
            let folder = fold(&format!("{}/", folder_of(path)));
            author.publish_under.iter().any(|under| folder.starts_with(&fold(under)))
        })
}

fn require_publish(author: &Principal, edits: &[&Edit]) -> Result<()> {
    let paths: Vec<&str> = edits
        .iter()
        .flat_map(|edit| [Some(edit.path.as_str()), edit.new_path.as_deref().filter(|moved| !moved.is_empty())])
        .flatten()
        .collect();
    if may_publish(author, &paths) {
        return Ok(());
    }
    if let Some(kept) = protected_among(author, paths.iter().copied()) {
        return Err(Error::wiki(403, format!("Only some people change `{kept}`. Propose the change instead.")));
    }
    let place = if author.publish_under.is_empty() {
        "nowhere without a review".to_owned()
    } else {
        format!("only under {}", author.publish_under.join(", "))
    };
    Err(Error::wiki(403, format!("{} may publish {place}. Propose the change instead.", author.name)))
}

#[cfg(test)]
mod tests {
    use super::may_draw;
    use crate::markdown::mermaid_of;

    #[test]
    fn a_page_that_cannot_have_a_diagram_has_none() {
        let pages = [
            "Text\n\n```mermaid\nflowchart LR\n  a --> b\n```\n",
            "~~~Mermaid\nflowchart LR\n~~~\n",
            "~~~~  MERMAID  \nflowchart LR\n",
            "- a list\n\n  ```mermaid\n  graph TD\n  ```\n",
            "> quoted\n> ```mermaid\n> graph TD\n> ```\n",
            "   ```mermaid extra words\ngraph TD\n```\n",
            "```mermaid\n",
            "---\ntitle: A page\n---\n```mermaid\ngraph TD\n```\n",
            // What is not a diagram, with and without the two signs.
            "```mermaidx\ngraph TD\n```\n",
            "```&#109;ermaid\ngraph TD\n```\n",
            "``` js\nmermaid\n```\n",
            "    ```mermaid\n    graph TD\n",
            "``mermaid``\n",
            "The word mermaid and no block of code.\n",
            "```js\nlet a = 1;\n```\n",
            "~~struck~~ and `code`\n",
            "",
        ];
        let mut with = 0;
        for page in pages {
            let diagrams = mermaid_of(page);
            assert!(diagrams.is_empty() || may_draw(page), "{page:?} has a diagram that the quick look does not expect");
            with += usize::from(!diagrams.is_empty());
        }
        assert_eq!(with, 8);
        assert!(!may_draw("The word mermaid and no block of code.\n"));
        assert!(!may_draw("```js\nlet a = 1;\n```\n"));
        assert!(may_draw("~~~\nMERMAID\n~~~\n"));
    }
}
