//! The documents that a person marked as favorites, for the list at the top of their sidebar. A
//! favorite is a mark of one person on one document. Visitors and agents have none.
//!
//! Ports `apps/server/src/favorites.ts`, and its two addresses of `apps/server/src/app.ts`:
//!
//! | Address | Who | What |
//! |---|---|---|
//! | `GET /api/favorites` | a person who signed in | The numbers of the documents that the person marked, without what was deleted and what is closed to them now. |
//! | `POST /api/favorite` | a person who signed in | Marks the document at `path` when `on` is true, and takes the mark away when it is false. |
//!
//! The document is found through the view of who asks, so a document in a folder that is
//! closed to the person is answered as one that does not exist, and is never marked.
//!
//! Its tests: `crates/server/tests/favorites.rs`, which holds the favorites of
//! `apps/server/test/own.test.ts`.

use axum::Router;
use axum::extract::State;
use axum::response::Response;
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::{User, person};
use crate::db::json_answer;
use crate::db::{Db, Queries};
use crate::errors::{Error, Result};
use crate::input::{Input, boolean, object, string};
use crate::principals::Principal;
use crate::state::AppState;
use crate::view::{self, View};

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new().route("/api/favorites", get(list)).route("/api/favorite", post(set))
}

/// The favorites of this server.
#[must_use]
pub fn of(state: &AppState) -> Favorites {
    Favorites::new(state.db().clone())
}

async fn list(State(state): State<AppState>, User(user): User) -> Result<Response> {
    let user = person(&user)?;
    let view = view::of(&state, user.clone()).await?;
    Ok(json_answer(&of(&state).of(user, &view).await?))
}

#[derive(Deserialize)]
struct Mark {
    path: String,
    on: bool,
}

async fn set(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    // The body is read before the person is looked at, as `app.ts` does.
    let Mark { path, on } = input.read(&object([("path", string()), ("on", boolean())]))?;
    let user = person(&user)?;
    let document = view::of(&state, user.clone()).await?.read(&path).await?;
    of(&state).set(user, &document, on).await?;
    Ok(json_answer(&json!({})))
}

/// The favorites of every person: `Favorites` of the TypeScript.
#[derive(Debug, Clone)]
pub struct Favorites {
    db: Db,
}

impl Favorites {
    /// The favorites of a database.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// The numbers of the favorite documents of a person, in their order. One that was
    /// deleted, or that is now in a folder closed to the person, is left out, and comes back
    /// if it does.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn of(&self, user: &Principal, view: &View) -> Result<Vec<i32>> {
        let rows = self
            .db
            .query(
                "select d.id, d.path from favorites f join documents d on d.id = f.document_id
       where f.principal_id = $1 and not d.deleted order by d.id",
                &[&user.id],
            )
            .await?;
        let mut ids = Vec::with_capacity(rows.len());
        for row in &rows {
            if view.sees(row.try_get("path")?) {
                ids.push(row.try_get("id")?);
            }
        }
        Ok(ids)
    }

    /// Mark a document that the person reads, or take the mark away. `document` is what
    /// [`View::read`] answers, so it is a document that the person reads.
    ///
    /// # Errors
    /// 409 when the document was deleted and the mark is put. A mark is taken away from a
    /// deleted document without a word.
    pub async fn set(&self, user: &Principal, document: &Value, on: bool) -> Result<()> {
        let id =
            document["id"].as_i64().and_then(|id| i32::try_from(id).ok()).ok_or_else(|| Error::internal("A document has no number."))?;
        if !on {
            self.db.execute("delete from favorites where principal_id = $1 and document_id = $2", &[&user.id, &id]).await?;
            return Ok(());
        }
        if document["deleted"] == true {
            let path = document["path"].as_str().unwrap_or_default();
            return Err(Error::wiki(409, format!("`{path}` was deleted. Restore it from its history first.")));
        }
        self.db
            .execute("insert into favorites (principal_id, document_id) values ($1, $2) on conflict do nothing", &[&user.id, &id])
            .await?;
        Ok(())
    }
}
