//! Private linked notes and their optional spaced review prompts. Only the
//! owner sees the note, and only while they can still read its source.
use std::collections::HashSet;

use axum::Router;
use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::json;

use crate::auth::{number, person};
use crate::db::{Moment, Queries, json_answer};
use crate::errors::{Error, Result};
use crate::input::{Input, array, int, object, one_of, string};
use crate::state::AppState;
use crate::view::View;

/// The private collection, its editor and the server-owned review schedule.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/study", get(list).post(save))
        .route("/api/study/{id}/review", post(review))
        .route("/api/study/{id}/delete", post(delete))
}

fn missing() -> Error {
    Error::wiki(404, "This study note or its source is unavailable.")
}

fn conflict() -> Error {
    Error::wiki(409, "This note changed or was already reviewed. Reload your notes.")
}

// Minutes. A miss restarts learning. A difficult recall backs up one step.
// Send the actual choices with the note so the buttons and the server agree.
const DAY: i32 = 1440;
const STEPS: [i32; 10] = [10, 360, DAY, 3 * DAY, 7 * DAY, 14 * DAY, 30 * DAY, 60 * DAY, 120 * DAY, 240 * DAY];
fn choices(stage: i32) -> [usize; 4] {
    let last = STEPS.len() - 1;
    let here = (stage as usize).clamp(1, last);
    [0, here.saturating_sub(1).max(1), (here + 1).min(last), (here + 2).min(last)]
}

async fn list(State(state): State<AppState>, view: View) -> Result<Response> {
    let user = person(view.user())?;
    let rows = state
        .db()
        .query(
            "select now() as server_now, n.*, d.path, d.title as source_title,
           array(select target from study_links where principal_id = n.principal_id and origin = n.id order by target) as links
         from study_notes n left join documents d on d.id = n.document_id
         where n.principal_id = $1 and (n.document_id is null or not d.deleted)
         order by n.updated_at desc, n.id desc",
            &[&user.id],
        )
        .await?;
    let now = rows.first().map(|r| r.try_get::<_, Moment>("server_now")).transpose()?.unwrap_or_else(Moment::now);
    let mut visible = HashSet::new();
    for row in &rows {
        if row.try_get::<_, Option<&str>>("path")?.is_none_or(|path| view.sees(path)) {
            visible.insert(row.try_get::<_, i32>("id")?);
        }
    }
    let mut notes = Vec::new();
    for row in rows {
        let id: i32 = row.try_get("id")?;
        if !visible.contains(&id) {
            continue;
        }
        let mut links: Vec<i32> = row.try_get("links")?;
        links.retain(|target| visible.contains(target));
        notes.push(json!({
            "id": id, "links": links, "version": row.try_get::<_,i32>("version")?,
            "document": row.try_get::<_,Option<i32>>("document_id")?,
            "path": row.try_get::<_,Option<&str>>("path")?, "source": row.try_get::<_,Option<&str>>("source_title")?,
            "title": row.try_get::<_,&str>("title")?, "body": row.try_get::<_,&str>("body")?,
            "kind": row.try_get::<_,&str>("kind")?, "question": row.try_get::<_,&str>("question")?,
            "reviews": row.try_get::<_,i32>("reviews")?, "due": row.try_get::<_,Option<Moment>>("due_at")?.map(|v| v.0),
            "minutes": choices(row.try_get("stage")?).map(|index| STEPS[index]),
        }));
    }
    Ok(json_answer(&json!({"now":now.0,"notes":notes})))
}

async fn visible_ids(db: &impl Queries, view: &View, ids: &[i32]) -> Result<Vec<i32>> {
    let mut found = Vec::new();
    for row in db
        .query(
            "select n.id,d.path from study_notes n left join documents d on d.id=n.document_id
        where n.principal_id=$1 and n.id=any($2) and (n.document_id is null or not d.deleted)",
            &[&view.user().id, &ids],
        )
        .await?
    {
        if row.try_get::<_, Option<&str>>("path")?.is_none_or(|path| view.sees(path)) {
            found.push(row.try_get("id")?);
        }
    }
    Ok(found)
}

#[derive(Deserialize)]
struct Draft {
    id: Option<i32>,
    version: Option<i32>,
    document: Option<i32>,
    kind: String,
    title: String,
    body: String,
    question: String,
    links: Vec<i32>,
}

async fn save(State(state): State<AppState>, view: View, input: Input) -> Result<Response> {
    let user = person(view.user())?;
    let draft: Draft = input.read(&object([
        ("id", int().optional()),
        ("version", int().optional()),
        ("document", int().nullable()),
        ("kind", one_of(["fleeting", "literature", "permanent"])),
        ("title", string().max(180)),
        ("body", string().max(20_000)),
        ("question", string().max(1000)),
        ("links", array(int()).max(100)),
    ]))?;
    let (title, body, question) = (draft.title.trim(), draft.body.trim(), draft.question.trim());
    if title.is_empty() || body.is_empty() || draft.id.is_some() != draft.version.is_some() {
        return Err(Error::wiki(400, "Give the note a title and an idea."));
    }
    let tx = state.db().begin().await?;
    if let Some(doc) = draft.document {
        let source = tx.first("select path from documents where id=$1 and not deleted", &[&doc]).await?.ok_or_else(missing)?;
        if !view.sees(source.try_get("path")?) {
            return Err(missing());
        }
    }
    let mut ids = draft.links.clone();
    ids.extend(draft.id);
    if !ids.is_empty() && visible_ids(&tx, &view, &ids).await?.len() != ids.len() {
        return Err(missing());
    }
    let id: i32 = if let Some(id) = draft.id {
        let updated = tx
            .execute(
                "update study_notes set document_id=$3, kind=$4, title=$5, body=$6, question=$7,
            stage=case when question=$7 and body=$6 then stage else 0 end,
            reviews=case when question=$7 and body=$6 then reviews else 0 end,
            due_at=case when $7='' then null when question=$7 and body=$6 then due_at else now() end,
            updated_at=now(), version=version+1 where principal_id=$1 and id=$2 and version=$8",
                &[&user.id, &id, &draft.document, &draft.kind, &title, &body, &question, &draft.version],
            )
            .await?;
        if updated != 1 {
            return Err(conflict());
        }
        // Keep connections to temporarily hidden sources out of the editor and intact.
        let old = tx
            .query("select target from study_links where principal_id=$1 and origin=$2", &[&user.id, &id])
            .await?
            .iter()
            .map(|r| r.try_get::<_, i32>(0))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let shown = visible_ids(&tx, &view, &old).await?;
        tx.execute("delete from study_links where principal_id=$1 and origin=$2 and target=any($3)", &[&user.id, &id, &shown]).await?;
        id
    } else {
        tx.one(
            "insert into study_notes (principal_id, document_id, kind, title, body, question, due_at)
            values ($1,$2,$3,$4,$5,$6,case when $6='' then null else now() end) returning id",
            &[&user.id, &draft.document, &draft.kind, &title, &body, &question],
        )
        .await?
        .try_get(0)?
    };
    if !draft.links.is_empty() {
        tx.execute("insert into study_links (principal_id,origin,target) select $1,$2,unnest($3::int[])", &[&user.id, &id, &draft.links])
            .await?;
    }
    tx.commit().await?;
    Ok(json_answer(&json!({"id":id})))
}

#[derive(Deserialize)]
struct Review {
    version: i32,
    grade: i32,
}

async fn review(State(state): State<AppState>, view: View, Path(id): Path<String>, input: Input) -> Result<Response> {
    let user = person(view.user())?;
    let id = number(&id)?;
    let answer: Review = input.read(&object([("version", int()), ("grade", int())]))?;
    if !(0..=3).contains(&answer.grade) {
        return Err(Error::wiki(400, "Choose a review grade."));
    }
    let db = state.db();
    if visible_ids(db, &view, &[id]).await?.is_empty() {
        return Err(missing());
    }
    let row = db
        .first("select stage from study_notes where principal_id=$1 and id=$2 and version=$3", &[&user.id, &id, &answer.version])
        .await?
        .ok_or_else(conflict)?;
    let stage = choices(row.try_get(0)?)[answer.grade as usize];
    let updated = db
        .first(
            "update study_notes set reviews=reviews+1, stage=$4, version=version+1,
        due_at=now()+make_interval(mins=>$5) where principal_id=$1 and id=$2 and version=$3 and due_at<=now() returning due_at",
            &[&user.id, &id, &answer.version, &(stage as i32), &STEPS[stage]],
        )
        .await?
        .ok_or_else(conflict)?;
    Ok(json_answer(&json!({"due":updated.try_get::<_,Moment>(0)?.0})))
}

#[derive(Deserialize)]
struct Delete {
    version: i32,
}

async fn delete(State(state): State<AppState>, view: View, Path(id): Path<String>, input: Input) -> Result<Response> {
    let user = person(view.user())?;
    let id = number(&id)?;
    let Delete { version } = input.read(&object([("version", int())]))?;
    if visible_ids(state.db(), &view, &[id]).await?.is_empty() {
        return Err(missing());
    }
    if state.db().execute("delete from study_notes where principal_id=$1 and id=$2 and version=$3", &[&user.id, &id, &version]).await? != 1
    {
        return Err(conflict());
    }
    Ok(json_answer(&json!({})))
}
