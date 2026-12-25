//! Who follows what, and what each person is told. A person follows a document, a folder or the
//! whole wiki, and is told when someone else changes it or comments on it. The author of a
//! proposal is told what was decided. Nobody is told about a folder they do not read, and an
//! agent is never told: it reads the wiki when it is asked to.
//!
//! Ports `apps/server/src/notices.ts`. [`Notices`] is built whole: following, what a change
//! and a comment tell, and what a person was told. [`changed`] and [`commented`] are what
//! [`crate::events`] calls, so `wiki` and `comments` tell the notices when they are ported
//! without a line here.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `GET /api/notices`
//! *   `POST /api/notices/read`
//! *   `GET /api/following`
//! *   `POST /api/follow`, for a folder, or with a `path` for one document, which is found
//!     through the view of who asks: a document that the person may not read is not followed.
//!
//! Its tests: `apps/server/test/notices.test.ts`, and the following of `accounts.test.ts`.

use axum::Router;
use axum::extract::State;
use axum::response::Response;
use axum::routing::{get, post};
use lonely_wiki_core::fold;
use lonely_wiki_core::js::{len16, trim};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio_postgres::Row;

use crate::auth::{User, person};
use crate::db::json_answer;
use crate::db::{Db, Moment, Queries, ints};
use crate::errors::{Error, Result};
use crate::events::Change;
use crate::input::{Input, array, boolean, int, object, string};
use crate::mentions::mentioned;
use crate::principals::{Kind, Principal, covers};
use crate::state::AppState;

/// Tell whoever follows the documents of a change, and its author when someone else decided
/// it: `notices.changed` of the TypeScript, which [`crate::events::changed`] calls.
///
/// # Errors
/// When the database refuses.
pub async fn changed(state: &AppState, change: i32, what: Change) -> Result<()> {
    of(state).changed(change, what).await
}

/// Tell whoever follows the document of a comment, the person it answers and the people it
/// names: `notices.commented` of the TypeScript, which [`crate::events::commented`] calls.
///
/// # Errors
/// When the database refuses.
pub async fn commented(state: &AppState, comment: i32) -> Result<()> {
    of(state).commented(comment).await
}

/// The notices of this server.
#[must_use]
pub fn of(state: &AppState) -> Notices {
    Notices::new(state.db().clone())
}

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/notices", get(list))
        .route("/api/notices/read", post(mark))
        .route("/api/following", get(following))
        .route("/api/follow", post(set_follow))
}

async fn list(State(state): State<AppState>, User(user): User) -> Result<Response> {
    let hidden = state.principals().hidden(&user).await?;
    Ok(json_answer(&of(&state).of(&user, &hidden, Only::All).await?))
}

#[derive(Deserialize)]
struct Ids {
    ids: Option<Vec<i64>>,
}

async fn mark(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    let Ids { ids } = input.read(&object([("ids", array(int()).max(100).optional())]))?;
    let ids = ids.map(|ids| ints(&ids)).transpose()?;
    of(&state).read(&user, ids.as_deref()).await?;
    Ok(json_answer(&json!({})))
}

async fn following(State(state): State<AppState>, User(user): User) -> Result<Response> {
    let hidden = state.principals().hidden(&user).await?;
    Ok(json_answer(&of(&state).followed(&user, &hidden).await?))
}

#[derive(Deserialize)]
struct Follow {
    path: Option<String>,
    folder: Option<String>,
    on: bool,
}

/// A document by its path, or a folder: `concepts/`, and the empty text for the whole wiki.
async fn set_follow(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    let input: Follow =
        input.read(&object([("path", string().optional()), ("folder", string().max(400).optional()), ("on", boolean())]))?;
    let user = person(&user)?;
    let what = match &input.path {
        // The view knows what this person reads, the path a document had before, and a page
        // asked without its `.md`.
        Some(path) => {
            let document = crate::view::of(&state, user.clone()).await?.read(path).await?;
            let id = document.get("id").and_then(serde_json::Value::as_i64).ok_or_else(|| Error::internal("A document has no number."))?;
            What::Document(i32::try_from(id).map_err(Error::internal)?)
        }
        None => What::Folder(input.folder.unwrap_or_default()),
    };
    let notices = of(&state);
    if input.on {
        notices.follow(user, &what).await?
    } else {
        notices.unfollow(user, &what).await?
    }
    Ok(json_answer(&json!({})))
}

/// What a person was told. As JSON its keys are in the order of the row that the TypeScript
/// answers, which is the order of the statement and not of its `interface`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    /// The number of the notice.
    pub id: i32,
    /// `change`, `review`, `approved`, `rejected`, `comment`, `reply` or `mention`.
    pub kind: String,
    /// When it was told, as `toISOString` writes it.
    pub created_at: String,
    /// Whether the person read it.
    pub read: bool,
    /// How many other documents of the same change the person follows.
    pub more: i32,
    /// The change, for a notice about one.
    pub change_id: Option<i32>,
    /// The comment, for a notice about one.
    pub comment_id: Option<i32>,
    /// The document, or the first of several. A refused proposal of a new document has none.
    pub path: Option<String>,
    /// The title of that document.
    pub title: Option<String>,
    /// The message of the change.
    pub message: Option<String>,
    /// What the reviewer said when deciding it.
    pub note: Option<String>,
    /// The start of the comment, for a notice about one.
    pub text: Option<String>,
    /// Who did it: the author of the change or of the comment, or who decided the proposal.
    pub by: Option<String>,
}

impl Notice {
    fn of(row: &Row) -> Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            kind: row.try_get("kind")?,
            created_at: row.try_get::<_, Moment>("created_at")?.iso(),
            read: row.try_get("read")?,
            more: row.try_get("more")?,
            change_id: row.try_get("change_id")?,
            comment_id: row.try_get("comment_id")?,
            path: row.try_get("path")?,
            title: row.try_get("title")?,
            message: row.try_get("message")?,
            note: row.try_get("note")?,
            text: row.try_get("text")?,
            by: row.try_get("by")?,
        })
    }
}

/// A document that a person follows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowedDocument {
    /// The number of the document.
    pub id: i32,
    /// Where it is now.
    pub path: String,
    /// Its title.
    pub title: String,
}

/// Everything that a person follows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Followed {
    /// The documents, in the order of their paths.
    pub documents: Vec<FollowedDocument>,
    /// Each folder ends with `/`. The whole wiki is the empty folder.
    pub folders: Vec<String>,
}

/// How a person follows one document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Follows {
    /// Whether they follow the document itself.
    pub document: bool,
    /// The nearest folder that holds it, among the ones they follow.
    pub folder: Option<String>,
}

/// What a person follows, or stops following.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// A document, by its number.
    Document(i32),
    /// A folder as a person writes it: `concepts`, `concepts/`, and the empty text for the
    /// whole wiki.
    Folder(String),
}

/// Which notices of a person [`Notices::of`] answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Only {
    /// Every one, read or not.
    All,
    /// The ones that were neither read nor sent by email.
    ToMail,
}

/// A folder as the wiki keeps it: `concepts/`, and the empty text for the whole wiki.
///
/// ```
/// use lonely_wiki_server::notices::folder_of;
/// assert_eq!(folder_of(" /Concepts// ").unwrap(), "Concepts/");
/// assert_eq!(folder_of("/").unwrap(), "");
/// assert_eq!(folder_of("a\\b").unwrap_err().to_string(), "`a\\b` is not a folder of the wiki.");
/// ```
///
/// # Errors
/// 400 when it is longer than 400 characters, or has a `\` or a character of the code zero.
pub fn folder_of(input: &str) -> Result<String> {
    let clean = trim(input).trim_matches('/');
    if len16(clean) > 400 || clean.contains(['\\', '\0']) {
        return Err(Error::wiki(400, format!("`{input}` is not a folder of the wiki.")));
    }
    Ok(if clean.is_empty() { String::new() } else { format!("{clean}/") })
}

const ROWS: &str = "select n.id, n.kind, n.created_at, n.read_at is not null as read, n.more, n.change_id, n.comment_id,
    d.path, d.title, c.message, c.note, left(k.text, 300) as text,
    case when n.kind in ('approved', 'rejected') then decider.name when n.kind in ('comment', 'reply', 'mention') then commenter.name else author.name end as by
  from notices n
  left join documents d on d.id = n.document_id
  left join changes c on c.id = n.change_id
  left join principals author on author.id = c.author_id
  left join principals decider on decider.id = c.decided_by
  left join comments k on k.id = n.comment_id
  left join principals commenter on commenter.id = k.author_id";

/// A document that a change touches. One that a proposal would create has no number yet.
struct Touched {
    id: Option<i32>,
    path: String,
}

/// A notice to write.
struct Given {
    principal: i32,
    kind: &'static str,
    document: Option<i32>,
    more: i32,
}

/// What is closed, with whom it names, by themselves or by a group.
struct Closed {
    folder_key: String,
    readers: Vec<i32>,
}

/// A row of what someone follows, with their role.
struct Following {
    role: String,
    document_id: Option<i32>,
    folder_key: Option<String>,
}

/// The people who follow some documents of a change, each with the first one and how many.
struct Follower {
    principal: i32,
    document: Option<i32>,
    count: usize,
}

fn sees(closed: &[Closed], principal: i32, role: &str, key: &str) -> bool {
    role == "owner" || !closed.iter().any(|folder| covers(&folder.folder_key, key) && !folder.readers.contains(&principal))
}

/// Whether a path is outside what someone does not read.
fn shown(hidden: &[String], path: &str) -> bool {
    let key = fold(path);
    !hidden.iter().any(|rule| covers(rule, &key))
}

/// How many others, beside the first, as the database counts.
fn others(count: usize) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX) - 1
}

/// Who follows what, and what each person is told: `Notices` of the TypeScript.
#[derive(Debug, Clone)]
pub struct Notices {
    db: Db,
}

impl Notices {
    /// The notices of a database.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    // Following

    /// Starts following a document or a folder. A document that the wiki does not have is
    /// followed by nobody, and following twice is following once.
    ///
    /// # Errors
    /// 403 for an agent and for a visitor, and 400 for what is not a folder.
    pub async fn follow(&self, user: &Principal, what: &What) -> Result<()> {
        if user.kind != Kind::Person || user.id == 0 {
            return Err(Error::wiki(403, "Only a person who signed in follows a document."));
        }
        match what {
            What::Document(document) => {
                self.db
                    .execute(
                        "insert into follows (principal_id, document_id) select $1, id from documents where id = $2 on conflict do nothing",
                        &[&user.id, document],
                    )
                    .await?;
            }
            What::Folder(folder) => {
                let folder = folder_of(folder)?;
                self.db
                    .execute(
                        "insert into follows (principal_id, folder, folder_key) values ($1, $2, $3) on conflict do nothing",
                        &[&user.id, &folder, &fold(&folder)],
                    )
                    .await?;
            }
        }
        Ok(())
    }

    /// Stops following a document or a folder.
    ///
    /// # Errors
    /// 400 for what is not a folder.
    pub async fn unfollow(&self, user: &Principal, what: &What) -> Result<()> {
        match what {
            What::Document(document) => {
                self.db.execute("delete from follows where principal_id = $1 and document_id = $2", &[&user.id, document]).await?;
            }
            What::Folder(folder) => {
                let key = fold(&folder_of(folder)?);
                self.db.execute("delete from follows where principal_id = $1 and folder_key = $2", &[&user.id, &key]).await?;
            }
        }
        Ok(())
    }

    /// How a person follows a document: by itself, and by the nearest folder that holds it.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn follows(&self, user: &Principal, id: i32, path: &str) -> Result<Follows> {
        // A visitor is nobody in the database and follows nothing: the database is not asked.
        if user.is_visitor() {
            return Ok(Follows { document: false, folder: None });
        }
        let rows = self
            .db
            .query(
                "select document_id, folder, folder_key from follows where principal_id = $1 and (document_id = $2 or folder_key is not null)",
                &[&user.id, &id],
            )
            .await?;
        let key = fold(path);
        let mut document = false;
        // The longest key that the path starts with. Of two as long, the first of the rows.
        let mut nearest: Option<(usize, Option<String>)> = None;
        for row in &rows {
            document = document || row.try_get::<_, Option<i32>>("document_id")? == Some(id);
            let Some(folder_key) = row.try_get::<_, Option<String>>("folder_key")? else { continue };
            let length = len16(&folder_key);
            if key.starts_with(&folder_key) && nearest.as_ref().is_none_or(|(longest, _)| length > *longest) {
                nearest = Some((length, row.try_get("folder")?));
            }
        }
        Ok(Follows { document, folder: nearest.and_then(|(_, folder)| folder) })
    }

    /// Everything a person follows, without what they do not read now.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn followed(&self, user: &Principal, hidden: &[String]) -> Result<Followed> {
        let rows = self
            .db
            .query(
                "select d.id, d.path, d.title from follows f join documents d on d.id = f.document_id where f.principal_id = $1 and not d.deleted order by d.path_key",
                &[&user.id],
            )
            .await?;
        let mut documents = Vec::new();
        for row in &rows {
            let document = FollowedDocument { id: row.try_get("id")?, path: row.try_get("path")?, title: row.try_get("title")? };
            if shown(hidden, &document.path) {
                documents.push(document);
            }
        }
        let rows = self
            .db
            .query("select folder from follows where principal_id = $1 and folder_key is not null order by folder_key", &[&user.id])
            .await?;
        let mut folders = Vec::new();
        for row in &rows {
            let folder: String = row.try_get("folder")?;
            if folder.is_empty() || shown(hidden, &folder) {
                folders.push(folder);
            }
        }
        Ok(Followed { documents, folders })
    }

    // What happened

    /// Tell whoever follows the documents of a change, and its author when someone else
    /// decided it.
    ///
    /// # Errors
    /// When the database refuses.
    pub async fn changed(&self, id: i32, what: Change) -> Result<()> {
        let change = self
            .db
            .first(
                "select c.author_id, c.decided_by, p.kind = 'person' and p.revoked_at is null as author_is_person from changes c join principals p on p.id = c.author_id where c.id = $1",
                &[&id],
            )
            .await?;
        let Some(change) = change else { return Ok(()) };
        let (author, decided_by, author_is_person): (i32, Option<i32>, bool) =
            (change.try_get("author_id")?, change.try_get("decided_by")?, change.try_get("author_is_person")?);
        let decided_by_other = decided_by.is_some_and(|decider| decider != author);
        if what == Change::Rejected {
            if decided_by_other && author_is_person {
                self.give(&[Given { principal: author, kind: "rejected", document: None, more: 0 }], Some(id), None).await?;
            }
            return Ok(());
        }
        let touched = if what == Change::Published {
            let rows = self
                .db
                .query(
                    "select distinct on (d.id) d.id, d.path from revisions r join documents d on d.id = r.document_id where r.change_id = $1 order by d.id",
                    &[&id],
                )
                .await?;
            rows.iter().map(|row| Ok(Touched { id: Some(row.try_get("id")?), path: row.try_get("path")? })).collect::<Result<Vec<_>>>()?
        } else {
            self.proposed(id).await?
        };
        let mut given = Vec::new();
        if what == Change::Published {
            // Who creates a document follows it. An import of many documents is not a wish to follow each one.
            let rows = self
                .db
                .query(
                    "select r.document_id from revisions r where r.change_id = $1 and r.action = 'write'
         and not exists (select 1 from revisions o where o.document_id = r.document_id and o.id < r.id)",
                    &[&id],
                )
                .await?;
            if author_is_person && rows.len() <= 20 {
                let created = rows.iter().map(|row| Ok(row.try_get("document_id")?)).collect::<Result<Vec<i32>>>()?;
                self.db
                    .execute(
                        "insert into follows (principal_id, document_id) select $1, unnest($2::int[]) on conflict do nothing",
                        &[&author, &created],
                    )
                    .await?;
            }
            if decided_by_other && author_is_person {
                let first = touched.first().and_then(|first| first.id);
                given.push(Given { principal: author, kind: "approved", document: first, more: others(touched.len()) });
            }
        }
        let except: Vec<i32> = std::iter::once(author).chain(decided_by).collect();
        for Follower { principal, document, count } in self.followers(&touched, &except, what == Change::Proposed).await? {
            let kind = if what == Change::Published { "change" } else { "review" };
            given.push(Given { principal, kind, document, more: others(count) });
        }
        self.give(&given, Some(id), None).await
    }

    /// Tell whoever follows the document of a comment, and the person it answers.
    ///
    /// # Errors
    /// When the database refuses.
    pub async fn commented(&self, id: i32) -> Result<()> {
        let comment = self
            .db
            .first(
                "select k.author_id, k.document_id, d.path, k.text,
        (select p.id from comments first join principals p on p.id = first.author_id
         where first.id = k.parent_id and p.kind = 'person' and p.revoked_at is null) as answers
       from comments k join documents d on d.id = k.document_id where k.id = $1",
                &[&id],
            )
            .await?;
        let Some(comment) = comment else { return Ok(()) };
        let (author, document, path, text, answers): (i32, i32, String, String, Option<i32>) = (
            comment.try_get("author_id")?,
            comment.try_get("document_id")?,
            comment.try_get("path")?,
            comment.try_get("text")?,
            comment.try_get("answers")?,
        );
        // Each person is told once, of the last of these that is true, in the place of the first.
        let mut given: Vec<Given> = Vec::new();
        let mut tell = |principal: i32, kind: &'static str| {
            let notice = Given { principal, kind, document: Some(document), more: 0 };
            match given.iter_mut().find(|one| one.principal == principal) {
                Some(told) => *told = notice,
                None => given.push(notice),
            }
        };
        for follower in self.followers(&[Touched { id: Some(document), path: path.clone() }], &[author], false).await? {
            tell(follower.principal, "comment");
        }
        if let Some(answers) = answers
            && answers != author
            && self.reads(answers, &path).await?
        {
            tell(answers, "reply");
        }
        // A person named in the comment is told, following the document or not, and told once.
        let rows = self.db.query("select id, name from principals where kind = 'person' and revoked_at is null", &[]).await?;
        let people = rows.iter().map(|row| Ok((row.try_get("id")?, row.try_get("name")?))).collect::<Result<Vec<(i32, String)>>>()?;
        for (principal, _) in mentioned(&text, &people, |(_, name)| name.as_str()) {
            if *principal != author && self.reads(*principal, &path).await? {
                tell(*principal, "mention");
            }
        }
        self.give(&given, None, Some(id)).await
    }

    // What a person was told

    /// The last hundred notices of a person, the newest first, without the ones about what
    /// they do not read now.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn of(&self, user: &Principal, hidden: &[String], only: Only) -> Result<Vec<Notice>> {
        let to_mail = if only == Only::ToMail { "and n.read_at is null and n.mailed_at is null" } else { "" };
        let sql = format!("{ROWS} where n.principal_id = $1 {to_mail} order by n.id desc limit 100");
        let mut notices = Vec::new();
        for row in &self.db.query(&sql, &[&user.id]).await? {
            let notice = Notice::of(row)?;
            if notice.path.as_deref().is_none_or(|path| shown(hidden, path)) {
                notices.push(notice);
            }
        }
        Ok(notices)
    }

    /// How many of those notices the person did not read.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn unread(&self, user: &Principal, hidden: &[String]) -> Result<usize> {
        // The last hundred notices, as [`Notices::of`] reads them, and only what counts them.
        if hidden.is_empty() {
            // Nothing is closed to the person, so every one of them is shown: the database counts.
            let row = self
                .db
                .one(
                    "select count(*)::int as unread from (select read_at from notices where principal_id = $1 order by id desc limit 100) n
       where n.read_at is null",
                    &[&user.id],
                )
                .await?;
            return Ok(usize::try_from(row.try_get::<_, i32>("unread")?).unwrap_or_default());
        }
        let rows = self
            .db
            .query(
                "select n.read_at is not null as read, d.path from notices n left join documents d on d.id = n.document_id
       where n.principal_id = $1 order by n.id desc limit 100",
                &[&user.id],
            )
            .await?;
        let mut unread = 0;
        for row in &rows {
            let (read, path): (bool, Option<String>) = (row.try_get("read")?, row.try_get("path")?);
            if !read && path.as_deref().is_none_or(|path| shown(hidden, path)) {
                unread += 1;
            }
        }
        Ok(unread)
    }

    /// Mark as read some notices of a person, or all of them.
    ///
    /// # Errors
    /// When the database refuses.
    pub async fn read(&self, user: &Principal, ids: Option<&[i32]>) -> Result<()> {
        self.db
            .execute(
                "update notices set read_at = now() where principal_id = $1 and read_at is null and ($2::int[] is null or id = any($2))",
                &[&user.id, &ids],
            )
            .await?;
        Ok(())
    }

    // Inside

    /// Write the notices of one change or one comment, in one statement and in their order, so
    /// that the numbers that PostgreSQL gives them are the ones of one statement for each.
    async fn give(&self, given: &[Given], change: Option<i32>, comment: Option<i32>) -> Result<()> {
        if given.is_empty() {
            return Ok(());
        }
        let principals: Vec<i32> = given.iter().map(|one| one.principal).collect();
        let kinds: Vec<&str> = given.iter().map(|one| one.kind).collect();
        let documents: Vec<Option<i32>> = given.iter().map(|one| one.document).collect();
        let more: Vec<i32> = given.iter().map(|one| one.more.max(0)).collect();
        self.db
            .execute(
                "insert into notices (principal_id, kind, document_id, more, change_id, comment_id)
         select v.principal, v.kind, v.document, v.more, $5, $6
         from unnest($1::int[], $2::text[], $3::int[], $4::int[]) with ordinality as v (principal, kind, document, more, place)
         order by v.place",
                &[&principals, &kinds, &documents, &more, &change, &comment],
            )
            .await?;
        Ok(())
    }

    /// The people who follow some of these documents and read them, with the first one and how
    /// many, in the order in which the database names them. `reviewers` keeps only who decides
    /// a proposal.
    async fn followers(&self, touched: &[Touched], except: &[i32], reviewers: bool) -> Result<Vec<Follower>> {
        let only = if reviewers { "and p.role in ('owner', 'editor')" } else { "" };
        let sql = format!(
            "select f.principal_id, p.role, f.document_id, f.folder_key from follows f join principals p on p.id = f.principal_id
       where p.kind = 'person' and p.revoked_at is null and p.id <> all($1::int[]) {only}"
        );
        let rows = self.db.query(&sql, &[&except]).await?;
        let closed = self.closed().await?;
        let mut people: Vec<(i32, Vec<Following>)> = Vec::new();
        for row in &rows {
            let principal: i32 = row.try_get("principal_id")?;
            let follow =
                Following { role: row.try_get("role")?, document_id: row.try_get("document_id")?, folder_key: row.try_get("folder_key")? };
            match people.iter_mut().find(|(one, _)| *one == principal) {
                Some((_, follows)) => follows.push(follow),
                None => people.push((principal, vec![follow])),
            }
        }
        let mut found = Vec::new();
        for (principal, follows) in &people {
            let role = follows.first().map_or("", |first| first.role.as_str());
            let matched: Vec<&Touched> = touched
                .iter()
                .filter(|document| {
                    let key = fold(&document.path);
                    let followed = follows.iter().any(|one| match one.document_id {
                        Some(followed) => Some(followed) == document.id,
                        None => key.starts_with(one.folder_key.as_deref().unwrap_or("")),
                    });
                    followed && sees(&closed, *principal, role, &key)
                })
                .collect();
            if let Some(first) = matched.first() {
                found.push(Follower { principal: *principal, document: first.id, count: matched.len() });
            }
        }
        Ok(found)
    }

    /// The documents that a proposal would change. One that it would create is not a document yet.
    async fn proposed(&self, id: i32) -> Result<Vec<Touched>> {
        let rows = self.db.query("select path, new_path from edits where change_id = $1 order by id", &[&id]).await?;
        let edits = rows
            .iter()
            .map(|row| Ok((row.try_get("path")?, row.try_get("new_path")?)))
            .collect::<Result<Vec<(String, Option<String>)>>>()?;
        let keys: Vec<String> = edits.iter().map(|(path, _)| fold(path)).collect();
        let rows = self.db.query("select id, path_key from documents where not deleted and path_key = any($1)", &[&keys]).await?;
        let live = rows.iter().map(|row| Ok((row.try_get("id")?, row.try_get("path_key")?))).collect::<Result<Vec<(i32, String)>>>()?;
        Ok(edits
            .into_iter()
            .zip(keys)
            .map(|((path, new_path), key)| Touched {
                id: live.iter().find(|(_, path_key)| *path_key == key).map(|(id, _)| *id),
                path: new_path.unwrap_or(path),
            })
            .collect())
    }

    async fn reads(&self, principal: i32, path: &str) -> Result<bool> {
        let row = self.db.first("select role from principals where id = $1", &[&principal]).await?;
        let role: String = row.map(|row| row.try_get("role")).transpose()?.unwrap_or_default();
        Ok(sees(&self.closed().await?, principal, &role, &fold(path)))
    }

    /// What is closed, each with whom it names, by themselves or by a group. A page is where it is now.
    async fn closed(&self) -> Result<Vec<Closed>> {
        let rows = self
            .db
            .query(
                "select coalesce(d.path_key, f.folder_key) as folder_key, array(select r.principal_id from folder_readers r where r.folder_id = f.id
         union select m.principal_id from folder_groups g join group_members m on m.group_id = g.group_id where g.folder_id = f.id) as readers
       from closed_folders f left join documents d on d.id = f.document_id where f.mode = 'read'",
                &[],
            )
            .await?;
        rows.iter().map(|row| Ok(Closed { folder_key: row.try_get("folder_key")?, readers: row.try_get("readers")? })).collect()
    }
}
