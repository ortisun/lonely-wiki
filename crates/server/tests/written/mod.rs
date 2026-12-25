//! The changes and the comments of the tests of `notices` and `mail`.
//!
//! A test of the TypeScript publishes a change with `wiki.submit` and comments with
//! `comments.add`, and those tell the notices. Here [`Written`] sends the change to `wiki` and
//! then tells the notices, as `wiki.onChange` of those tests does. A comment goes to
//! `Comments::add` with the view of its author, and then the notices are told, as
//! `comments.onAdded` of those tests does.
//!
//! `fixtures/server/notices.json` holds the rows that the real `wiki.ts` and `comments.ts`
//! wrote, and `tests/notices.rs` lives them again.
#![allow(dead_code, clippy::missing_panics_doc, clippy::must_use_candidate)]

use std::sync::Arc;

use lonely_wiki_core::fold;
use lonely_wiki_server::comments::{Comments, NewComment};
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::events::Change;
use lonely_wiki_server::notices;
use lonely_wiki_server::principals::Principal;
use lonely_wiki_server::state::AppState;
use lonely_wiki_server::store::Files;
use lonely_wiki_server::stories::Stories;
use lonely_wiki_server::view::View;
use lonely_wiki_server::wiki::{Action, EditInput, Submit, Wiki, everything};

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

/// The hand that writes through `wiki` and `comments`, and then tells the notices.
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

    /// The wiki of the tests of the TypeScript: it tells nobody by itself, and the test tells
    /// the notices, as `wiki.onChange` of those tests does.
    pub fn wiki(&self) -> Wiki {
        let stories = Stories::new(None, self.state.config().data.join("stories"));
        Wiki::new(self.state.db().clone(), Arc::new(stories), Arc::new(Files::new(None)))
    }

    /// `wiki.submit`: a change that is published at once, or that waits for a review. Answers
    /// its number. An edit goes over the revision that its document has now.
    pub async fn write(&self, author: &Principal, message: &str, publish: bool, edits: &[Edit]) -> i32 {
        let db = self.state.db();
        let mut inputs = Vec::new();
        for Edit { action, path, new_path, content } in edits {
            let base: Option<i32> = db
                .first("select current_revision_id from documents where path_key = $1 and not deleted", &[&fold(path)])
                .await
                .unwrap()
                .and_then(|row| row.get("current_revision_id"));
            inputs.push(EditInput {
                action: if *action == "delete" { Action::Delete } else { Action::Write },
                path: path.clone(),
                new_path: new_path.clone(),
                content: content.clone(),
                base_revision: base.map(i64::from),
            });
        }
        let change =
            self.wiki().submit(author, Submit { message: message.to_owned(), publish, edits: inputs }, &everything).await.unwrap().id;
        notices::changed(&self.state, change, if publish { Change::Published } else { Change::Proposed }).await.unwrap();
        change
    }

    /// `wiki.approve`: a person publishes a proposal.
    pub async fn approve(&self, person: &Principal, change: i32) {
        self.wiki().approve(person, change, "", &everything).await.unwrap();
        notices::changed(&self.state, change, Change::Published).await.unwrap();
    }

    /// `wiki.reject`: a person refuses a proposal, and says why.
    pub async fn reject(&self, person: &Principal, change: i32, note: &str) {
        self.wiki().reject(person, change, note).await.unwrap();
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

    /// The view of someone on the wiki of the tests: `new View(wiki, user, await
    /// principals.hidden(user))`.
    pub async fn view(&self, user: &Principal) -> View {
        View::new(self.wiki(), user.clone(), self.state.principals().hidden(user).await.unwrap())
    }

    /// `comments.add`: a comment on a document, or an answer to another. Answers its number.
    pub async fn comment(&self, author: &Principal, path: &str, text: &str, reply_to: Option<i32>) -> i32 {
        let input = NewComment { path: path.to_owned(), text: text.to_owned(), reply_to: reply_to.map(i64::from), passage: None };
        let id = Comments::new(self.state.db().clone()).add(&self.view(author).await, &input).await.unwrap();
        notices::commented(&self.state, id).await.unwrap();
        id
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
