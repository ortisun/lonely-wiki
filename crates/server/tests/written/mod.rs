//! The rows that `wiki.ts` and `comments.ts` write, for the tests of `notices` and `mail`
//! while `wiki` and `comments` are not ported.
//!
//! A test of the TypeScript publishes a change with `wiki.submit` and comments with
//! `comments.add`, and those tell the notices. Here [`Written`] puts in the database the rows
//! that they would have put, the columns that `notices` reads and no more, and then tells the
//! notices, as `wiki.onChange` and `comments.onAdded` of those tests do. It checks nothing of
//! what `wiki` checks: a test names only changes that the wiki takes.
//!
//! `fixtures/server/notices.json` holds the rows that the real `wiki.ts` wrote, and
//! `tests/notices.rs` lives them again, so what this file writes by hand is not the only proof.
#![allow(dead_code, clippy::missing_panics_doc, clippy::must_use_candidate)]

use lonely_wiki_core::{extract, fold, kind_of, name_of};
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::events::Change;
use lonely_wiki_server::notices;
use lonely_wiki_server::principals::Principal;
use lonely_wiki_server::state::AppState;

use crate::kit::Kit;

/// One edit of a change: `EditInput` of `wiki.ts`.
#[derive(Debug, Clone)]
pub struct Edit {
    /// `write` or `delete`.
    pub action: &'static str,
    /// The document.
    pub path: String,
    /// Where it goes, when it moves.
    pub new_path: Option<String>,
    /// What it holds. A move alone has none.
    pub content: Option<String>,
}

/// A page with the content `text`: `page(path)` of the tests of the TypeScript.
pub fn page(path: &str) -> Edit {
    page_with(path, "text")
}

/// A page with a content: `page(path, content)` of the tests of the TypeScript.
pub fn page_with(path: &str, content: &str) -> Edit {
    Edit { action: "write", path: path.to_owned(), new_path: None, content: Some(content.to_owned()) }
}

/// A document as `wiki.read` answers it, as far as these tests read it.
#[derive(Debug, Clone)]
pub struct Document {
    /// Its number.
    pub id: i32,
    /// Where it is.
    pub path: String,
    /// Its current revision.
    pub revision: i32,
}

/// The hand that writes what `wiki` and `comments` would write.
#[derive(Clone)]
pub struct Written {
    state: AppState,
}

impl Written {
    /// For the wiki of a test.
    pub fn new(kit: &Kit) -> Self {
        Self::of(kit.state.clone())
    }

    /// For a state, as a sender of email that a test wrote holds it.
    pub fn of(state: AppState) -> Self {
        Self { state }
    }

    /// `wiki.submit`: a change that is published at once, or that waits for a review. Answers
    /// its number.
    pub async fn write(&self, author: &Principal, message: &str, publish: bool, edits: &[Edit]) -> i32 {
        let db = self.state.db();
        let change: i32 = db
            .one("insert into changes (status, author_id, message) values ('proposed', $1, $2) returning id", &[&author.id, &message])
            .await
            .unwrap()
            .get("id");
        for Edit { action, path, new_path, content } in edits {
            let base: Option<i32> = db
                .first("select current_revision_id from documents where path_key = $1 and not deleted", &[&fold(path)])
                .await
                .unwrap()
                .and_then(|row| row.get("current_revision_id"));
            db.execute(
                "insert into edits (change_id, action, path, new_path, content, base_revision_id) values ($1, $2, $3, $4, $5, $6)",
                &[&change, action, path, new_path, content, &base],
            )
            .await
            .unwrap();
        }
        if publish {
            self.apply(change, author, "").await;
        }
        notices::changed(&self.state, change, if publish { Change::Published } else { Change::Proposed }).await.unwrap();
        change
    }

    /// `wiki.approve`: a person publishes a proposal.
    pub async fn approve(&self, person: &Principal, change: i32) {
        self.apply(change, person, "").await;
        notices::changed(&self.state, change, Change::Published).await.unwrap();
    }

    /// `wiki.reject`: a person refuses a proposal, and says why.
    pub async fn reject(&self, person: &Principal, change: i32, note: &str) {
        let rows = self
            .state
            .db()
            .execute(
                "update changes set status = 'rejected', decided_by = $2, decided_at = now(), note = $3 where id = $1 and status = 'proposed'",
                &[&change, &person.id, &note.trim()],
            )
            .await
            .unwrap();
        assert_eq!(rows, 1, "the change {change} waits for a decision");
        notices::changed(&self.state, change, Change::Rejected).await.unwrap();
    }

    /// `wiki.read`: a document that is in the wiki now.
    pub async fn read(&self, path: &str) -> Document {
        let row = self
            .state
            .db()
            .first("select id, path, current_revision_id from documents where path_key = $1 and not deleted", &[&fold(path)])
            .await
            .unwrap()
            .unwrap_or_else(|| panic!("the wiki has the document {path}"));
        Document { id: row.get("id"), path: row.get("path"), revision: row.get("current_revision_id") }
    }

    /// `comments.add`: a comment on a document, or an answer to another. Answers its number.
    pub async fn comment(&self, author: &Principal, path: &str, text: &str, reply_to: Option<i32>) -> i32 {
        let document = self.read(path).await.id;
        let id: i32 = self
            .state
            .db()
            .one(
                "insert into comments (document_id, parent_id, author_id, text) values ($1, $2, $3, $4) returning id",
                &[&document, &reply_to, &author.id, &text],
            )
            .await
            .unwrap()
            .get("id");
        notices::commented(&self.state, id).await.unwrap();
        id
    }

    /// What `apply` of `wiki.ts` writes: the decision, a revision for each edit, and the
    /// document as it is after it.
    async fn apply(&self, change: i32, decider: &Principal, note: &str) {
        let db = self.state.db();
        let rows = db
            .execute(
                "update changes set status = 'published', decided_by = $2, decided_at = now(), note = $3 where id = $1 and status = 'proposed'",
                &[&change, &decider.id, &note],
            )
            .await
            .unwrap();
        assert_eq!(rows, 1, "the change {change} waits for a decision");
        let edits =
            db.query("select id, action, path, new_path, content from edits where change_id = $1 order by id", &[&change]).await.unwrap();
        for edit in &edits {
            let (id, action, from, new_path, content): (i32, String, String, Option<String>, Option<String>) =
                (edit.get("id"), edit.get("action"), edit.get("path"), edit.get("new_path"), edit.get("content"));
            let path = new_path.unwrap_or_else(|| from.clone());
            let live = db
                .first(
                    "select d.id, d.title, r.content from documents d join revisions r on r.id = d.current_revision_id where d.path_key = $1 and not d.deleted",
                    &[&fold(&from)],
                )
                .await
                .unwrap();
            let (document, title, kept): (i32, Option<String>, Option<String>) = match live {
                Some(row) => (row.get("id"), Some(row.get("title")), Some(row.get("content"))),
                None => {
                    // A path that was deleted continues its history.
                    let gone = db
                        .first("select id from documents where path_key = $1 and deleted order by id desc limit 1", &[&fold(&path)])
                        .await
                        .unwrap();
                    let id = match gone {
                        Some(row) => row.get("id"),
                        None => db
                            .one(
                                "insert into documents (path, path_key, kind, title, deleted) values ($1, $2, 'page', $1, true) returning id",
                                &[&path, &fold(&path)],
                            )
                            .await
                            .unwrap()
                            .get("id"),
                    };
                    (id, None, None)
                }
            };
            let kind = kind_of(&path).unwrap_or_else(|| panic!("{path} is a document of a kind"));
            let content = content.or(kept).unwrap_or_default();
            let title = if action == "delete" { title.unwrap_or_else(|| name_of(&path)) } else { extract(kind, &path, &content).title };
            let revision: i32 = db
                .one(
                    "insert into revisions (document_id, change_id, action, path, kind, title, content) values ($1, $2, $3, $4, 'page', $5, $6) returning id",
                    &[&document, &change, &action, &path, &title, &content],
                )
                .await
                .unwrap()
                .get("id");
            db.execute("update edits set content = null, revision_id = $1 where id = $2", &[&revision, &id]).await.unwrap();
            db.execute(
                "update documents set path = $2, path_key = $3, title = $4, deleted = $5, current_revision_id = $6 where id = $1",
                &[&document, &path, &fold(&path), &title, &(action == "delete"), &revision],
            )
            .await
            .unwrap();
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The tellings of `fixtures/server/notices.json`

/// The tables that a telling keeps, in the order in which their rows go in, each with the
/// columns that the file has: `TABLES` of `apps/server/test/fixtures.notices.ts`.
const TABLES: [(&str, &[&str]); 5] = [
    ("changes", &["id", "status", "author_id", "message", "created_at", "decided_by", "decided_at", "note"]),
    ("documents", &["id", "path", "path_key", "kind", "title", "tags", "deleted", "current_revision_id"]),
    ("revisions", &["id", "document_id", "change_id", "action", "path", "kind", "title", "content", "created_at"]),
    ("edits", &["id", "change_id", "action", "path", "new_path", "content", "base_revision_id", "revision_id"]),
    (
        "comments",
        &["id", "document_id", "parent_id", "author_id", "text", "created_at", "resolved_at", "resolved_by", "quote", "prefix", "suffix"],
    ),
];

/// The moment that the file writes in the place of every moment.
pub const AT: &str = "2026-01-01T00:00:00.000Z";

/// The tellings of the file, each with its name and its steps.
pub fn tellings() -> Vec<(String, Vec<serde_json::Value>)> {
    #[derive(serde::Deserialize)]
    struct File {
        tellings: Vec<Telling>,
    }
    #[derive(serde::Deserialize)]
    struct Telling {
        name: String,
        steps: Vec<serde_json::Value>,
    }
    let file: File = serde_json::from_str(&std::fs::read_to_string(fixtures().join("notices.json")).unwrap()).unwrap();
    file.tellings.into_iter().map(|telling| (telling.name, telling.steps)).collect()
}

/// The folder of the files that the TypeScript wrote.
pub fn fixtures() -> std::path::PathBuf {
    std::env::var("SERVER_FIXTURES")
        .map_or_else(|_| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/server"), std::path::PathBuf::from)
}

/// What a step of a telling asks of the test that lives it.
pub enum Asked<'s> {
    /// The step was lived here, and there is nothing to compare.
    Nothing,
    /// A question to `notices`: what the Rust answered, and what the TypeScript answered.
    Answer(serde_json::Value, &'s serde_json::Value),
    /// A turn of the email, with what the TypeScript sent. The test of `mail` runs it.
    Sync(&'s serde_json::Value),
}

/// A wiki that lives a telling of the file again: the people are given access, the rows that
/// `wiki.ts` and `comments.ts` wrote go in the database as they are, and `notices` is told and
/// asked what the TypeScript was told and asked.
pub struct Lived<'a> {
    kit: &'a Kit,
    people: Vec<Principal>,
}

impl<'a> Lived<'a> {
    /// For the wiki of a test, with nobody in it.
    pub fn new(kit: &'a Kit) -> Self {
        Self { kit, people: vec![Principal::visitor()] }
    }

    fn who(&self, step: &serde_json::Value) -> Principal {
        let id = step["who"].as_i64().unwrap();
        self.people.iter().find(|one| i64::from(one.id) == id).cloned().unwrap_or_else(|| panic!("the telling gave access to {id}"))
    }

    async fn hidden(&self, who: &Principal, step: &serde_json::Value) -> Vec<String> {
        if step["hidden"] == "own" { self.kit.principals().hidden(who).await.unwrap() } else { Vec::new() }
    }

    /// Lives one step.
    pub async fn step<'s>(&mut self, step: &'s serde_json::Value) -> Asked<'s> {
        use lonely_wiki_server::notices::{Only, What};
        use lonely_wiki_server::principals::{Kind, Mode, Role};
        let (kit, notices) = (self.kit, notices::of(&self.kit.state));
        let numbers = |list: &serde_json::Value| {
            list.as_array().unwrap().iter().map(|one| i32::try_from(one.as_i64().unwrap()).unwrap()).collect::<Vec<i32>>()
        };
        let number = |one: &serde_json::Value| i32::try_from(one.as_i64().unwrap()).unwrap();
        if let Some(access) = step.get("access") {
            let kind = if access["kind"] == "agent" { Kind::Agent } else { Kind::Person };
            let role: Role = access["role"].as_str().unwrap().parse().unwrap();
            let (principal, _) = kit.create(access["name"].as_str().unwrap(), kind, role, access["email"].as_str()).await;
            assert_eq!(principal.id, number(&step["id"]), "the access has the number that the TypeScript gave it");
            self.people.push(principal);
        } else if let Some(rows) = step.get("rows") {
            for (table, columns) in TABLES {
                let Some(rows) = rows.get(table) else { continue };
                let (list, set) = (
                    columns.join(", "),
                    columns.iter().skip(1).map(|column| format!("{column} = excluded.{column}")).collect::<Vec<_>>().join(", "),
                );
                let sql = format!(
                    "insert into {table} ({list}) overriding system value select {list} from json_populate_recordset(null::{table}, $1::json)
                     on conflict (id) do update set {set}"
                );
                kit.db().execute(&sql, &[rows]).await.unwrap();
            }
            if let Some(changed) = step.get("changed") {
                let what = match changed[1].as_str().unwrap() {
                    "published" => Change::Published,
                    "proposed" => Change::Proposed,
                    _ => Change::Rejected,
                };
                notices::changed(&kit.state, number(&changed[0]), what).await.unwrap();
            } else {
                notices::commented(&kit.state, number(&step["commented"])).await.unwrap();
            }
        } else if let Some(follow) = step.get("follow") {
            let who = self.who(follow);
            let what = match follow.get("document") {
                Some(document) => What::Document(number(document)),
                None => What::Folder(follow["folder"].as_str().unwrap().to_owned()),
            };
            let done = if follow["on"] == true { notices.follow(&who, &what).await } else { notices.unfollow(&who, &what).await };
            let refused = match done {
                Ok(()) => serde_json::Value::Null,
                Err(lonely_wiki_server::errors::Error::Wiki { status, message, .. }) => serde_json::json!([status.as_u16(), message]),
                Err(other) => panic!("the follow failed: {other}"),
            };
            return Asked::Answer(refused, &step["refused"]);
        } else if let Some(read) = step.get("read") {
            let ids = (!read["ids"].is_null()).then(|| numbers(&read["ids"]));
            notices.read(&self.who(read), ids.as_deref()).await.unwrap();
        } else if let Some(close) = step.get("close") {
            kit.principals()
                .close(close["folder"].as_str().unwrap(), &numbers(&close["readers"]), &numbers(&close["groups"]), Mode::Read)
                .await
                .unwrap();
        } else if let Some(group) = step.get("group") {
            let id = kit.principals().keep_group(None, group["name"].as_str().unwrap(), &numbers(&group["members"])).await.unwrap();
            assert_eq!(id, number(&step["id"]), "the group has the number that the TypeScript gave it");
        } else if let Some(revoked) = step.get("revoke") {
            kit.principals().revoke(number(revoked)).await.unwrap();
        } else if let Some(language) = step.get("language") {
            kit.principals().set_language(&self.who(language), language["language"].as_str().unwrap()).await.unwrap();
        } else if let Some(mail) = step.get("mail") {
            kit.principals().set_mail(&self.who(mail), mail["mail"].as_str().unwrap()).await.unwrap();
        } else if let Some(told) = step.get("told") {
            let who = self.who(told);
            let mut answered = notices.of(&who, &self.hidden(&who, told).await, Only::All).await.unwrap();
            for one in &mut answered {
                AT.clone_into(&mut one.created_at);
            }
            return Asked::Answer(serde_json::json!(answered), &step["expected"]);
        } else if let Some(unread) = step.get("unread") {
            let who = self.who(unread);
            return Asked::Answer(
                serde_json::json!(notices.unread(&who, &self.hidden(&who, unread).await).await.unwrap()),
                &step["expected"],
            );
        } else if let Some(follows) = step.get("follows") {
            let answered = notices.follows(&self.who(follows), number(&follows["id"]), follows["path"].as_str().unwrap()).await.unwrap();
            return Asked::Answer(serde_json::json!(answered), &step["expected"]);
        } else if let Some(followed) = step.get("followed") {
            let who = self.who(followed);
            return Asked::Answer(
                serde_json::json!(notices.followed(&who, &self.hidden(&who, followed).await).await.unwrap()),
                &step["expected"],
            );
        } else if step.get("sync").is_some() {
            return Asked::Sync(&step["expected"]);
        } else {
            panic!("a step that this test does not know: {step}");
        }
        Asked::Nothing
    }
}
