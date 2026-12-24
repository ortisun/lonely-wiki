//! What the tests of the modules that speak to other servers share: a server on this machine
//! that stands for the other one, and the row that `comments` writes when someone comments.
//!
//! `comments` is not ported yet, so a test of `webhooks` writes the row itself, with the
//! statement of `apps/server/src/comments.ts`. When `comments` is ported, the test calls it and
//! that half of the file goes away.
#![allow(dead_code, clippy::missing_panics_doc, clippy::must_use_candidate)]

use axum::Router;
use lonely_wiki_core::fold;
use lonely_wiki_server::db::{Db, Queries as _};

/// Starts a server on this machine, on a port that is free, and gives its address without a
/// `/` at the end. No test asks another machine.
pub async fn listen(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port of this machine is free");
    let address = format!("http://{}", listener.local_addr().expect("the listener has an address"));
    tokio::spawn(async move { axum::serve(listener, router).await });
    address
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
