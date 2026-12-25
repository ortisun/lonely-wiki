//! How many times each document was opened, day by day. The wiki keeps a number for a document
//! and a day, and never who opened it: nobody can ask the wiki what a colleague read.
//!
//! Ports `apps/server/src/reads.ts`, and its address of `apps/server/src/app.ts`:
//!
//! | Address | Who | What |
//! |---|---|---|
//! | `POST /api/read` | anyone who reads, a visitor of a public wiki among them | Says that the document at `path` was opened. It answers `{}`, and no number. |
//!
//! **What is kept, and what is not.** The table `reads` has a row for a document and a day,
//! with how many times it was opened that day, and nothing else: no person, no moment, no
//! address. So that a person who opens a page again within half an hour is not counted again,
//! the server remembers when each person opened each document last, in its memory only
//! ([`Reads`]): that is never written, it is forgotten when the server stops, and once a day
//! the server drops what is older than half an hour. A visitor is nobody, so every visitor is
//! counted. An agent is never counted. The counts are kept for 400 days.
//!
//! [`Reads::of`] and [`Reads::summary`] are what `GET /api/document` and `GET /api/upkeep`
//! say of the readings. Those two addresses join several modules and belong to `shell`.
//!
//! Its tests: `crates/server/tests/reads.rs`, which is `apps/server/test/reading.test.ts`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use axum::Router;
use axum::extract::State;
use axum::response::Response;
use axum::routing::post;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::db::json_answer;
use crate::db::{Day, Db, Moment, Queries};
use crate::errors::{Error, Result};
use crate::input::{Input, object, string};
use crate::passwords::{Clock, clock};
use crate::principals::Kind;
use crate::state::{AppState, Part};
use crate::view::View;

/// A person who opens a document again within this time is not counted again.
const AGAIN: i64 = 30 * 60_000;
/// The days that the counts are kept.
const KEPT: i64 = 400;
/// The days of what was opened most.
const RECENT: i64 = 30;
/// The days after which a document that nobody opened is listed.
const QUIET: i64 = 90;

/// The day of a moment, or of some days before it: `dayOf` of the TypeScript.
fn day_of(at: i64, back: i64) -> Day {
    Day::of(Moment(at - back * 86_400_000))
}

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new().route("/api/read", post(read))
}

/// The readings of this server: one for as long as it runs, since it remembers who opened
/// what in the last half hour.
#[must_use]
pub fn of(state: &AppState) -> Arc<Reads> {
    state.part::<Reads>()
}

#[derive(Deserialize)]
struct Opened {
    path: String,
}

/// The screen of a document says that it was opened. The answer of `/api/document` is also
/// asked by an editor and by each diagram of a page, which are not readings.
async fn read(State(state): State<AppState>, view: View, input: Input) -> Result<Response> {
    let Opened { path } = input.read(&object([("path", string())]))?;
    of(&state).opened(&view, &path).await?;
    Ok(json_answer(&json!({})))
}

/// A document that was opened, with how many times.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Most {
    /// Where the document is.
    pub path: String,
    /// Its title.
    pub title: String,
    /// How many times it was opened in the last thirty days.
    pub views: i32,
}

/// A document that nobody opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unopened {
    /// Where the document is.
    pub path: String,
    /// Its title.
    pub title: String,
}

/// What the upkeep says about reading: `Reading` of the TypeScript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reading {
    /// The day of the first count that the wiki holds, or nothing when it counted nothing yet.
    pub since: Option<String>,
    /// The documents opened most in the last thirty days.
    pub most: Vec<Most>,
    /// What nobody opened in ninety days. Nothing until the wiki counted for ninety days.
    pub unopened: Option<Vec<Unopened>>,
}

/// What the server remembers between two readings, and never writes.
#[derive(Debug, Default)]
struct Remembered {
    /// When each person opened each document last: the person and the document, and the moment.
    last: HashMap<(i32, i32), i64>,
    /// The day on which the old counts were last forgotten.
    pruned: String,
}

/// How many times each document was opened: `Reads` of the TypeScript.
pub struct Reads {
    db: Db,
    now: Clock,
    remembered: Mutex<Remembered>,
}

impl std::fmt::Debug for Reads {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Who opened what is not written anywhere, a log included.
        formatter.debug_struct("Reads").finish_non_exhaustive()
    }
}

impl Part for Reads {
    fn open(state: &AppState) -> Self {
        Self::new(state.db().clone(), clock())
    }
}

impl Reads {
    /// The readings of a database, by a clock: `new Reads(db, now)`. A test gives its own
    /// clock, and puts the readings in the state with `state.put(...)` when it asks the address.
    #[must_use]
    pub fn new(db: Db, now: Clock) -> Self {
        Self { db, now, remembered: Mutex::new(Remembered::default()) }
    }

    /// Count that the reader of a view opened a document. A person counts once in half an hour,
    /// every visitor counts, and an agent never does. A deleted document is not counted.
    ///
    /// # Errors
    /// 404 when the reader does not read the document.
    pub async fn opened(&self, view: &View, path: &str) -> Result<()> {
        let document = view.read(path).await?;
        if document["deleted"] == true || view.user().kind != Kind::Person {
            return Ok(());
        }
        let id =
            document["id"].as_i64().and_then(|id| i32::try_from(id).ok()).ok_or_else(|| Error::internal("A document has no number."))?;
        let at = (self.now)();
        if !view.user().is_visitor() {
            // Looked at and written in one step, so two requests of one person at the same
            // moment count once, as in Node, where nothing runs between the two lines.
            let mut remembered = self.remembered.lock().unwrap_or_else(PoisonError::into_inner);
            let key = (view.user().id, id);
            if remembered.last.get(&key).is_some_and(|last| at - last < AGAIN) {
                return Ok(());
            }
            remembered.last.insert(key, at);
        }
        let day = day_of(at, 0);
        self.db
            .execute(
                "insert into reads (document_id, day, views) values ($1, $2, 1) on conflict (document_id, day) do update set views = reads.views + 1",
                &[&id, &day],
            )
            .await?;
        {
            let mut remembered = self.remembered.lock().unwrap_or_else(PoisonError::into_inner);
            if day.0 == remembered.pruned {
                return Ok(());
            }
            remembered.pruned.clone_from(&day.0);
        }
        // Once a day: forget the counts that are too old, and the people of yesterday.
        self.db.execute("delete from reads where day < $1", &[&day_of(at, KEPT)]).await?;
        self.remembered.lock().unwrap_or_else(PoisonError::into_inner).last.retain(|_, time| at - *time < AGAIN);
        Ok(())
    }

    /// How many times a document was opened in the last thirty days.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn of(&self, document: i32) -> Result<i32> {
        let row = self
            .db
            .first(
                "select coalesce(sum(views), 0)::int as views from reads where document_id = $1 and day > $2",
                &[&document, &day_of((self.now)(), RECENT)],
            )
            .await?;
        Ok(row.map(|row| row.try_get("views")).transpose()?.unwrap_or(0))
    }

    /// What the upkeep says about reading, of the documents that the reader of a view reads.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn summary(&self, view: &View) -> Result<Reading> {
        let at = (self.now)();
        let first = self.db.first("select min(day)::text as since from reads", &[]).await?;
        let rows = self
            .db
            .query(
                "select d.path, d.title, sum(r.views)::int as views from reads r join documents d on d.id = r.document_id
       where r.day > $1 and not d.deleted group by d.id order by 3 desc, d.path_key limit 60",
                &[&day_of(at, RECENT)],
            )
            .await?;
        let mut most = Vec::new();
        for row in &rows {
            let one = Most { path: row.try_get("path")?, title: row.try_get("title")?, views: row.try_get("views")? };
            if most.len() < 10 && view.sees(&one.path) {
                most.push(one);
            }
        }
        let since: Option<String> = first.map(|row| row.try_get("since")).transpose()?.flatten();
        let quiet = day_of(at, QUIET);
        // Two days written as `2026-12-24` compare as their texts do, as in the TypeScript.
        let counted = since.as_ref().is_some_and(|since| *since <= quiet.0);
        let unopened = if counted {
            let rows = self
                .db
                .query(
                    "select d.path, d.title from documents d join revisions v on v.id = d.current_revision_id
       where not d.deleted and d.kind not in ('image', 'file') and v.created_at < $2::date and not starts_with(d.path_key, 'templates/')
       and not exists (select 1 from reads r where r.document_id = d.id and r.day > $1) order by d.path_key limit 200",
                    &[&quiet, &quiet],
                )
                .await?;
            let mut unopened = Vec::new();
            for row in &rows {
                let one = Unopened { path: row.try_get("path")?, title: row.try_get("title")? };
                if unopened.len() < 50 && view.sees(&one.path) {
                    unopened.push(one);
                }
            }
            Some(unopened)
        } else {
            None
        };
        Ok(Reading { since, most, unopened })
    }
}
