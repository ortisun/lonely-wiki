//! Personal notes. Reading a public note respects the installation's sign-in policy.
//! Reading through an agent is never allowed. Content writes cannot widen the audience.
use crate::auth::{User, number, person, query};
use crate::db::{Moment, Queries, json_answer};
use crate::errors::{Error, Result};
use crate::input::{Input, array, boolean, int, object, one_of, string};
use crate::state::AppState;
use axum::{
    Router,
    extract::{Path, RawQuery, State},
    http::header,
    response::Response,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;

/// Addresses for a person's notes and their read-only shares.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/notes", get(list).post(save))
        .route("/api/notes/{id}", get(read))
        .route("/api/notes/{id}/access", post(access))
        .route("/api/notes/{id}/delete", post(delete))
}

fn missing() -> Error {
    Error::wiki(404, "This note is unavailable.")
}
fn conflict() -> Error {
    Error::wiki(409, "This note has changed. Reload it before saving again.")
}

async fn list(State(state): State<AppState>, user: User, RawQuery(raw): RawQuery) -> Result<Response> {
    visible(&state, user, None, query(raw.as_deref(), "q").unwrap_or_default().trim()).await
}

async fn read(State(state): State<AppState>, user: User, Path(id): Path<String>) -> Result<Response> {
    visible(&state, user, Some(number(&id)?), "").await
}

// The same predicate protects search, previews and direct URLs. Only the author
// receives sharing details. Fetch the full text only when opening an individual note.
async fn visible(state: &AppState, User(user): User, id: Option<i32>, term: &str) -> Result<Response> {
    if !user.is_visitor() {
        person(&user)?;
    }
    let rows = state
        .db()
        .query(
            "select n.id, n.author=$1 as mine, p.name, n.title, n.topic, n.audience, n.updated_at, n.version,
          n.author=$1 and n.pinned as pinned,
          case when $2::int is null then left(n.body,180) else n.body end as body,
          case when n.author=$1 and $2 is not null then
            array(select r.name from note_readers a join principals r on r.id=a.reader
              where a.note=n.id and r.revoked_at is null order by r.name)
          else '{}'::text[] end as readers
         from personal_notes n join principals p on p.id=n.author
         where ($2 is null or n.id=$2) and p.revoked_at is null
           and (n.author=$1 or n.audience='public' or
             (n.audience='shared' and exists(select 1 from note_readers a where a.note=n.id and a.reader=$1)))
           and ($3='' or strpos(lower(concat_ws(' ',n.title,n.topic,p.name,n.body)),lower($3))>0)
         order by pinned desc,n.updated_at desc,n.id desc",
            &[&user.id, &id, &term],
        )
        .await?;
    let mut notes = Vec::new();
    for row in rows {
        notes.push(json!({
          "id":row.try_get::<_,i32>("id")?,"mine":row.try_get::<_,bool>("mine")?,
          "author":row.try_get::<_,&str>("name")?,"title":row.try_get::<_,&str>("title")?,
          "body":row.try_get::<_,&str>("body")?,"topic":row.try_get::<_,&str>("topic")?,
          "pinned":row.try_get::<_,bool>("pinned")?,"audience":row.try_get::<_,&str>("audience")?,
          "version":row.try_get::<_,i32>("version")?,"updated":row.try_get::<_,Moment>("updated_at")?.0,
          "readers":row.try_get::<_,Vec<String>>("readers")?
        }));
    }
    let mut answer = if id.is_some() { json_answer(&notes.pop().ok_or_else(missing)?) } else { json_answer(&notes) };
    answer.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("private, no-store"));
    Ok(answer)
}

// Serialize text edits, revocation and deletion against the same version.
async fn check(db: &impl Queries, author: i32, id: i32, version: i32) -> Result<()> {
    let row =
        db.first("select version from personal_notes where id=$1 and author=$2 for update", &[&id, &author]).await?.ok_or_else(missing)?;
    if row.try_get::<_, i32>(0)? != version {
        return Err(conflict());
    }
    Ok(())
}

#[derive(Deserialize)]
struct Draft {
    id: Option<i32>,
    version: Option<i32>,
    title: String,
    topic: String,
    body: String,
    pinned: bool,
}

async fn save(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    let author = person(&user)?.id;
    let d: Draft = input.read(&object([
        ("id", int().optional()),
        ("version", int().optional()),
        ("title", string().max(180)),
        ("topic", string().max(80)),
        ("body", string().max(100_000)),
        ("pinned", boolean()),
    ]))?;
    let title = d.title.trim();
    let topic = d.topic.trim();
    if title.is_empty() || d.body.trim().is_empty() || d.id.is_some() != d.version.is_some() {
        return Err(Error::wiki(400, "Give the note a title and some text."));
    }
    let tx = state.db().begin().await?;
    let id: i32 = if let (Some(id), Some(version)) = (d.id, d.version) {
        check(&tx, author, id, version).await?;
        tx.execute(
            "update personal_notes set title=$3,topic=$4,body=$5,pinned=$6,updated_at=now(),version=version+1 where id=$1 and author=$2",
            &[&id, &author, &title, &topic, &d.body, &d.pinned],
        )
        .await?;
        id
    } else {
        tx.one(
            "insert into personal_notes(author,title,topic,body,pinned) values ($1,$2,$3,$4,$5) returning id",
            &[&author, &title, &topic, &d.body, &d.pinned],
        )
        .await?
        .try_get(0)?
    };
    tx.commit().await?;
    Ok(json_answer(&json!({"id":id})))
}

#[derive(Deserialize)]
struct Sharing {
    version: i32,
    audience: String,
    readers: Vec<String>,
}

async fn access(State(state): State<AppState>, User(user): User, Path(id): Path<String>, input: Input) -> Result<Response> {
    let author = person(&user)?.id;
    let id = number(&id)?;
    let s: Sharing = input.read(&object([
        ("version", int()),
        ("audience", one_of(["private", "shared", "public"])),
        ("readers", array(string().max(256)).max(100)),
    ]))?;
    let tx = state.db().begin().await?;
    check(&tx, author, id, s.version).await?;
    let invalid = || Error::wiki(400, "Choose active readers other than yourself.");
    if (s.audience == "shared") == s.readers.is_empty() {
        return Err(invalid());
    }
    tx.execute("delete from note_readers where note=$1", &[&id]).await?;
    if !s.readers.is_empty() {
        let count = tx
            .execute(
                "insert into note_readers(note,reader)
             select $1,id from principals where name=any($2) and id<>$3 and kind='person' and revoked_at is null",
                &[&id, &s.readers, &author],
            )
            .await?;
        if count as usize != s.readers.len() {
            return Err(invalid());
        }
    }
    tx.execute(
        "update personal_notes set audience=$3,version=version+1,updated_at=now() where id=$1 and author=$2",
        &[&id, &author, &s.audience],
    )
    .await?;
    tx.commit().await?;
    Ok(json_answer(&json!({"id":id})))
}

#[derive(Deserialize)]
struct Version {
    version: i32,
}
async fn delete(State(state): State<AppState>, User(user): User, Path(id): Path<String>, input: Input) -> Result<Response> {
    let author = person(&user)?.id;
    let id = number(&id)?;
    let s: Version = input.read(&object([("version", int())]))?;
    let tx = state.db().begin().await?;
    check(&tx, author, id, s.version).await?;
    tx.execute("delete from personal_notes where id=$1 and author=$2", &[&id, &author]).await?;
    tx.commit().await?;
    Ok(json_answer(&json!({"id":id})))
}
