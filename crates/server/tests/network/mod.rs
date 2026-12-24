//! What the tests of the modules that speak to other servers share: a server on this machine
//! that stands for the other one, and the rows that `wiki` writes when a change is published,
//! proposed or rejected and when someone comments.
//!
//! `wiki` and `comments` are not ported yet, so a test of `webhooks` or `meaning` writes the
//! rows itself, with the statements of `apps/server/src/wiki.ts` and `comments.ts`. The rows are
//! the ones that the Node server leaves for the same edits: `store` is not asked, so the content
//! of an image stays as it is given. When `wiki` is ported, these tests call it and this half of
//! the file goes away.
#![allow(dead_code, clippy::missing_panics_doc, clippy::must_use_candidate)]

use axum::Router;
use lonely_wiki_core::{extract, fold, kind_of};
use lonely_wiki_server::db::{Db, Queries as _};

/// Starts a server on this machine, on a port that is free, and gives its address without a
/// `/` at the end. No test asks another machine.
pub async fn listen(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port of this machine is free");
    let address = format!("http://{}", listener.local_addr().expect("the listener has an address"));
    tokio::spawn(async move { axum::serve(listener, router).await });
    address
}

/// One edit of a change: `write` with the content, or `delete`.
pub struct Edit<'a> {
    /// `write` or `delete`.
    pub action: &'a str,
    /// The path of the document.
    pub path: &'a str,
    /// The content of a `write`.
    pub content: &'a str,
}

/// An edit that writes a document.
pub fn page<'a>(path: &'a str, content: &'a str) -> Edit<'a> {
    Edit { action: "write", path, content }
}

/// An edit that deletes a document.
pub fn gone(path: &str) -> Edit<'_> {
    Edit { action: "delete", path, content: "" }
}

/// The rows of a change as `wiki.submit` leaves them: a proposal with its edits, or what was
/// published with its revisions and its documents. Gives the number of the change.
pub async fn submit(db: &Db, author: i32, message: &str, publish: bool, edits: &[Edit<'_>]) -> i32 {
    let tx = db.begin().await.expect("a transaction starts");
    let change: i32 = tx
        .one("insert into changes (status, author_id, message) values ('proposed', $1, $2) returning id", &[&author, &message])
        .await
        .expect("the change is written")
        .get("id");
    for edit in edits {
        let content = (edit.action == "write").then_some(edit.content);
        tx.execute(
            "insert into edits (change_id, action, path, content) values ($1, $2, $3, $4)",
            &[&change, &edit.action, &edit.path, &content],
        )
        .await
        .expect("the edit is written");
    }
    tx.commit().await.expect("the change is kept");
    if publish {
        approve(db, change, author).await;
    }
    change
}

/// The rows that `wiki.approve` leaves for a change that waited: `apply` of `wiki.ts`, for
/// edits that write or delete a document at its own path.
pub async fn approve(db: &Db, change: i32, decider: i32) {
    let tx = db.begin().await.expect("a transaction starts");
    tx.execute(
        "update changes set status = 'published', decided_by = $2, decided_at = now(), note = '' where id = $1",
        &[&change, &decider],
    )
    .await
    .expect("the change is published");
    let edits =
        tx.query("select id, action, path, content from edits where change_id = $1 order by id", &[&change]).await.expect("the edits");
    for edit in edits {
        let (id, action, path): (i32, String, String) = (edit.get("id"), edit.get("action"), edit.get("path"));
        let kind = kind_of(&path).expect("the path has a kind of the wiki");
        let key = fold(&path);
        let found = tx
            .first(
                "select d.id, d.title, r.content from documents d left join revisions r on r.id = d.current_revision_id
                 where d.path_key = $1 and not d.deleted",
                &[&key],
            )
            .await
            .expect("the document is looked for");
        let (document, title, tags, content): (i32, String, Vec<String>, String) = if action == "write" {
            let content: String = edit.get("content");
            let read = extract(kind, &path, &content);
            let document = match found {
                Some(found) => found.get("id"),
                None => tx
                    .one(
                        "insert into documents (path, path_key, kind, title, deleted) values ($1, $2, $3, $1, true) returning id",
                        &[&path, &key, &kind.as_str()],
                    )
                    .await
                    .expect("the document is made")
                    .get("id"),
            };
            (document, read.title, read.tags, content)
        } else {
            // A deletion keeps the title and the content that the document had.
            let found = found.expect("a document that is deleted exists");
            (found.get("id"), found.get("title"), Vec::new(), found.get("content"))
        };
        let revision: i32 = tx
            .one(
                "insert into revisions (document_id, change_id, action, path, kind, title, content) values ($1, $2, $3, $4, $5, $6, $7) returning id",
                &[&document, &change, &action, &path, &kind.as_str(), &title, &content],
            )
            .await
            .expect("the revision is written")
            .get("id");
        tx.execute("update edits set content = null, revision_id = $1 where id = $2", &[&revision, &id])
            .await
            .expect("the edit is emptied");
        tx.execute(
            "update documents set path = $2, path_key = $3, kind = $4, title = $5, tags = $6, deleted = $7, current_revision_id = $8 where id = $1",
            &[&document, &path, &key, &kind.as_str(), &title, &tags, &(action == "delete"), &revision],
        )
        .await
        .expect("the document is updated");
    }
    tx.commit().await.expect("the publication is kept");
}

/// The row that `wiki.reject` leaves for a change that waited.
pub async fn reject(db: &Db, change: i32, decider: i32, note: &str) {
    let rejected = db
        .execute(
            "update changes set status = 'rejected', decided_by = $2, decided_at = now(), note = $3 where id = $1 and status = 'proposed'",
            &[&change, &decider, &note],
        )
        .await
        .expect("the change is rejected");
    assert_eq!(rejected, 1, "the change {change} waited for a decision");
}

/// The row that `comments.add` leaves for a comment on a document. Gives its number.
pub async fn comment(db: &Db, path: &str, author: i32, text: &str) -> i32 {
    db.one(
        "insert into comments (document_id, author_id, text) select id, $2, $3 from documents where path_key = $1 and not deleted returning id",
        &[&fold(path), &author, &text],
    )
    .await
    .expect("the comment is written")
    .get("id")
}

/// The number of the revision that a document has now: `(await wiki.read(path)).revision`.
pub async fn revision(db: &Db, path: &str) -> i32 {
    db.one("select current_revision_id as revision from documents where path_key = $1 and not deleted", &[&fold(path)])
        .await
        .expect("the document exists")
        .get("revision")
}
