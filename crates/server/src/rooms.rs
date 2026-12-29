//! Private, persistent working copies. Only explicit review creates a wiki change.
mod ai;
mod pointers;
use crate::{
    auth::{number, person, query},
    db::{Queries, json_answer},
    errors::{Error, Result},
    input::Input,
    principals::{Role, at_least, require_role},
    state::AppState,
    together::text,
    view::View,
};
use axum::{
    Router,
    extract::{Path, RawQuery, State},
    http::header,
    response::Response,
    routing::get,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/rooms", get(list).post(create))
        .route("/api/rooms/{id}", get(open).post(act))
        .route("/api/rooms/{id}/pointers", get(pointers::connect))
        .route("/api/rooms/{id}/frame", get(frame))
}
fn missing() -> Error {
    Error::wiki(404, "This room is unavailable.")
}
fn denied() -> Error {
    Error::wiki(403, "Your role does not allow that room action.")
}
fn stale() -> Error {
    Error::wiki(409, "The room changed. Compare the draft again.")
}
fn bad() -> Error {
    Error::wiki(400, "Check the room details and try again.")
}
fn answer(v: &Value) -> Response {
    let mut r = json_answer(v);
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("private, no-store"));
    r
}
fn field<'a>(data: &'a Value, key: &str, limit: usize) -> Result<&'a str> {
    data[key].as_str().map(str::trim).filter(|v| !v.is_empty() && v.len() <= limit && !v.contains('\0')).ok_or_else(bad)
}
fn integer(data: &Value, key: &str) -> Result<i32> {
    data[key].as_i64().and_then(|v| i32::try_from(v).ok()).filter(|n| *n > 0).ok_or_else(bad)
}
async fn create(State(state): State<AppState>, view: View, input: Input) -> Result<Response> {
    let user = person(view.user())?;
    require_role(user, Role::Proposer)?;
    let body = input.json()?;
    let title = field(&body, "title", 180)?;
    let doc = view.read(field(&body, "path", 2000)?).await?;
    if doc["deleted"] == true || !(doc["kind"] == "page" || doc["kind"] == "lonely-chart") {
        return Err(bad());
    }
    let base = integer(&doc, "revision")?;
    let content = doc["content"].as_str().ok_or_else(bad)?;
    let draft = text::seeded(u64::from(base.unsigned_abs()), content);
    let tx = state.db().begin().await?;
    let id: i32 = tx
        .one(
            "insert into author_rooms(document,original_path,base,creator,title,draft) values($1,$2,$3,$4,$5,$6) returning id",
            &[&integer(&doc, "id")?, &field(&doc, "path", 2000)?, &base, &user.id, &title, &draft],
        )
        .await?
        .try_get(0)?;
    tx.execute("insert into room_members values($1,$2,'author')", &[&id, &user.id]).await?;
    tx.commit().await?;
    Ok(answer(&json!({"id":id})))
}

const META: &str = "select r.id,r.title,r.creator=$1 as mine,r.version,r.base,r.updated_at,r.original_path,
   m.role,d.path,d.kind,d.current_revision_id as current,r.closed,r.proposal,c.status
   from author_rooms r join room_members m on m.room=r.id join documents d on d.id=r.document
   left join changes c on c.id=r.proposal where m.member=$1 and not d.deleted";
fn visible(view: &View, row: &Value) -> bool {
    ["path", "original_path"].iter().all(|key| row[key].as_str().is_some_and(|p| view.sees(p)))
}
async fn list(State(state): State<AppState>, view: View) -> Result<Response> {
    let user = person(view.user())?;
    let mut rows = state.db().json(&format!("{META} order by r.updated_at desc,r.id desc"), &[&user.id]).await?;
    rows.retain(|r| visible(&view, r));
    Ok(answer(&json!(rows)))
}
// Every operation, including an update sent after reconnect, checks both kinds of access.
async fn access(db: &impl Queries, view: &View, id: i32, lock: bool) -> Result<Value> {
    let user = person(view.user())?;
    // Lock before reading roles. An invitation revoked during the wait must take
    // effect even when a request was already waiting for the previous writer.
    let suffix = if lock { "for update" } else { "for share" };
    db.first(&format!("select id from author_rooms where id=$1 {suffix}"), &[&id]).await?.ok_or_else(missing)?;
    let mut r = db.json_first(&format!("{META} and r.id=$2"), &[&user.id, &id]).await?.filter(|r| visible(view, r)).ok_or_else(missing)?;
    if r["role"] == "author" && !at_least(user, Role::Proposer) {
        r["role"] = json!("reviewer")
    }
    Ok(r)
}
fn writing(room: &Value) -> Result<()> {
    if room["role"] != "author" {
        return Err(denied());
    }
    if room["closed"] == true || room["status"] == "published" || room["status"] == "proposed" {
        return Err(stale());
    }
    Ok(())
}
async fn open(State(state): State<AppState>, view: View, Path(id): Path<String>, RawQuery(raw): RawQuery) -> Result<Response> {
    let id = number(&id)?;
    snapshot(&state, &view, id, query(raw.as_deref(), "version").and_then(|v| v.parse().ok()), None).await
}
async fn snapshot(state: &AppState, view: &View, id: i32, version: Option<i32>, presence: Option<&Value>) -> Result<Response> {
    let tx = state.db().begin().await?;
    let mut room = access(&tx, view, id, false).await?;
    if version != Some(integer(&room, "version")?) {
        let data: Vec<u8> = tx.one("select draft from author_rooms where id=$1", &[&id]).await?.try_get(0)?;
        room["draft"] = json!(STANDARD.encode(data));
    }
    room["members"] = json!(
        tx.json("select p.name,m.role from room_members m join principals p on p.id=m.member where room=$1 order by p.name", &[&id])
            .await?
    );
    room["messages"] = json!(
        tx.json(
            "select m.id,p.name,m.version,m.body as text,m.target,m.resolved,m.answer,m.suggestion,m.outcome,m.created_at,m.provider, (select name from principals where id=m.applied_by) as applied_by
 from room_messages m join principals p on p.id=m.author where room=$1 order by m.id desc limit 100",
            &[&id]
        )
        .await?
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
    );
    if let Some(body) = presence {
        room["online"] = state.part::<Presence>().update(id, view, body, &room)?;
    }
    tx.commit().await?;
    Ok(answer(&room))
}

async fn act(
    State(state): State<AppState>,
    view: View,
    Path(id): Path<String>,
    headers: axum::http::HeaderMap,
    input: Input,
) -> Result<Response> {
    let id = number(&id)?;
    let user = person(view.user())?;
    let body = input.json()?;
    let action = field(&body, "action", 32)?;
    if action == "sync" {
        return snapshot(&state, &view, id, integer(&body, "version").ok(), Some(&body)).await;
    }
    if action == "ask" {
        return ai::ask(&state, &view, id, &body, &headers).await;
    }
    if action == "propose" {
        return propose(&state, &view, id, &body).await;
    }
    let tx = state.db().begin().await?;
    let room = access(&tx, &view, id, true).await?;
    if room["closed"] == true && action != "delete" && !(action == "member" && body["role"] == "remove") {
        return Err(stale());
    }
    let version = integer(&room, "version")?;
    match action {
        "member" | "close" | "delete" => {
            if room["mine"] != true {
                return Err(denied());
            }
            if action == "member" {
                let name = field(&body, "name", 256)?;
                let role = field(&body, "role", 12)?;
                let who: i32 = tx
                    .first(
                        "select id from principals where name=$1 and kind='person' and revoked_at is null and id<>$2",
                        &[&name, &user.id],
                    )
                    .await?
                    .ok_or_else(bad)?
                    .try_get(0)?;
                match role {
                    "remove" => {
                        tx.execute("delete from room_members where room=$1 and member=$2", &[&id, &who]).await?;
                    }
                    "author" | "reviewer" | "observer" => {
                        tx.execute(
                            "insert into room_members values($1,$2,$3) on conflict(room,member) do update set role=$3",
                            &[&id, &who, &role],
                        )
                        .await?;
                    }
                    _ => return Err(bad()),
                }
            } else if action == "close" && room["status"] != "proposed" {
                tx.execute("update author_rooms set closed=true where id=$1", &[&id]).await?;
            } else if action == "delete" && room["closed"] == true {
                tx.execute("delete from author_rooms where id=$1", &[&id]).await?;
            } else {
                return Err(stale());
            }
        }
        "cancel" | "apply" | "decline" | "undo" => {
            writing(&room)?;
            ai::decide(&tx, id, user.id, version, &body, action).await?;
        }
        "update" => {
            writing(&room)?;
            let update = STANDARD.decode(field(&body, "update", 3 * 1024 * 1024)?).map_err(|_| bad())?;
            let old = stored(&tx, id).await?;
            let (next, _) = merge(&old, &update)?;
            if next != old {
                tx.execute("update author_rooms set draft=$2,version=version+1 where id=$1", &[&id, &next]).await?;
            }
        }
        "say" => {
            if room["role"] == "observer" {
                return Err(denied());
            }
            let target = if body["target"].is_null() { "" } else { field(&body, "target", 1000)? };
            tx.execute(
                "insert into room_messages(room,author,version,body,target) values($1,$2,$3,$4,$5)",
                &[&id, &user.id, &version, &field(&body, "text", 4000)?, &target],
            )
            .await?;
        }
        "resolve" => {
            if room["role"] != "author" {
                return Err(denied());
            }
            tx.execute(
                "update room_messages set resolved=$3 where room=$1 and id=$2",
                &[&id, &integer(&body, "message")?, &body["resolved"].as_bool().ok_or_else(bad)?],
            )
            .await?;
        }
        _ => return Err(bad()),
    }
    tx.execute("update author_rooms set updated_at=now() where id=$1", &[&id]).await?;
    if matches!(action, "member" | "close" | "delete") {
        // Drop subscriptions under the room lock. Reconnects check the new access.
        state.part::<pointers::Hub>().reset(id);
    }
    tx.commit().await?;
    Ok(answer(&json!({"ok":true})))
}

async fn stored(db: &impl Queries, id: i32) -> Result<Vec<u8>> {
    Ok(db.one("select draft from author_rooms where id=$1", &[&id]).await?.try_get(0)?)
}
// Apply untrusted updates to a temporary copy. A broken or incomplete update cannot poison the checkpoint.
fn merge(old: &[u8], update: &[u8]) -> Result<(Vec<u8>, String)> {
    text::guarded(|| {
        let doc = text::doc(0);
        text::apply(&doc, old).map_err(|_| bad())?;
        if !update.is_empty() {
            text::apply(&doc, update).map_err(|_| bad())?;
        }
        text::settle(&doc);
        if text::waits(&doc) {
            return Err(stale());
        }
        let words = text::string(&doc);
        let state = text::state(&doc);
        if state.len() > 16 * 1024 * 1024 || words.len() > 8 * 1024 * 1024 || words.contains('\0') {
            return Err(bad());
        }
        Ok((state, words))
    })
    .map_err(|_| bad())?
}

// Checked inside the same transaction that inserts the proposal. A failure rolls back both.
pub(crate) struct Confirmation {
    id: i32,
    version: i32,
    current: i32,
}
impl Confirmation {
    pub(crate) async fn freeze(&self, tx: &impl Queries, author: i32, proposal: i32) -> Result<()> {
        tx.first("select id from author_rooms where id=$1 for update", &[&self.id]).await?.ok_or_else(stale)?;
        let count = tx
            .execute(
                "update author_rooms r set proposal=$4,updated_at=now() from documents d,room_members m
 where r.id=$1 and r.version=$2 and d.id=r.document and d.current_revision_id=$3 and not d.deleted
 and not r.closed and m.room=r.id and m.member=$5 and m.role='author'
 and (r.proposal is null or exists(select 1 from changes c where c.id=r.proposal and c.status='rejected'))",
                &[&self.id, &self.version, &self.current, &proposal, &author],
            )
            .await?;
        if count != 1 {
            return Err(stale());
        }
        Ok(())
    }
}
async fn validate(state: &AppState, view: &View, path: &str, kind: &Value, content: &str) -> Result<()> {
    let sources = if kind == "lonely-chart" {
        vec![content.to_owned()]
    } else {
        wiki_pp_core::diagram_blocks(content).into_iter().filter(|b| b.kind == wiki_pp_core::Kind::LonelyChart).map(|b| b.content).collect()
    };
    if sources.len() > 8 {
        return Err(Error::wiki(422, "Review at most eight stories in a room."));
    }
    for story in sources {
        crate::wiki::of(state).rehearse(path, &story, &|p| view.sees(p)).await?;
    }
    Ok(())
}
async fn propose(state: &AppState, view: &View, id: i32, body: &Value) -> Result<Response> {
    use crate::wiki::{EditInput, Submit};
    let version = integer(body, "version")?;
    let current = integer(body, "current")?;
    let tx = state.db().begin().await?;
    let room = access(&tx, view, id, true).await?;
    if room["role"] != "author" {
        return Err(denied());
    }
    if room["version"] != version {
        return Err(stale());
    }
    if room["status"] == "proposed" || room["status"] == "published" {
        return Ok(answer(&json!({"id":room["proposal"]})));
    }
    writing(&room)?;
    if room["current"] != current {
        return Err(stale());
    }
    let draft = stored(&tx, id).await?;
    tx.commit().await?;
    let (_, content) = merge(&draft, &[])?;
    let path = field(&room, "path", 2000)?;
    validate(state, view, path, &room["kind"], &content).await?;
    let input = Submit {
        message: field(body, "text", 2000)?.to_owned(),
        edits: vec![EditInput::write(path, &content, Some(current))],
        publish: false,
    };
    let result = crate::wiki::of(state)
        .submit_guarded(view.user(), input, &|p| view.sees(p), None, Some(Confirmation { id, version, current }))
        .await?;
    Ok(answer(&json!({"id":result.id})))
}

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};
type Visitors = HashMap<(i32, i32), (Instant, Value)>;
struct Presence(Mutex<Visitors>);
impl crate::state::Part for Presence {
    fn open(_: &AppState) -> Self {
        Self(Mutex::default())
    }
}
impl Presence {
    fn update(&self, id: i32, view: &View, body: &Value, room: &Value) -> Result<Value> {
        let mut live = self.0.lock().map_err(|_| bad())?;
        live.retain(|_, (seen, _)| seen.elapsed() < Duration::from_secs(8));
        let client = body["client"].as_u64().filter(|n| u32::try_from(*n).is_ok()).ok_or_else(bad)?;
        let scene = body["scene"].as_str().filter(|s| s.len() <= 256).unwrap_or("");
        let cursor = &body["cursor"];
        if !cursor.is_null() && !(cursor["anchor"].is_object() && cursor["head"].is_object()) {
            return Err(bad());
        }
        if cursor.to_string().len() > 1024 {
            return Err(bad());
        }
        let user = view.user();
        let tab = match body["tab"].as_str() {
            Some("source") => "source",
            Some("preview") => "preview",
            _ => "",
        };
        let value = json!({"tab":tab,"typing":room["role"]!="observer" && body["typing"]==true,"name":user.name,"client":client,"scene":scene,"cursor":if room["role"]=="author"{cursor}else{&Value::Null},"version":body["version"].as_i64()});
        live.insert((id, user.id), (Instant::now(), value));
        Ok(json!(
            live.iter()
                .filter(|((r, _), (_, v))| *r == id && room["members"].as_array().is_some_and(|m| m.iter().any(|p| p["name"] == v["name"])))
                .map(|(_, (_, v))| v)
                .collect::<Vec<_>>()
        ))
    }
}
async fn frame(State(state): State<AppState>, view: View, Path(id): Path<String>, RawQuery(raw): RawQuery) -> Result<Response> {
    use axum::response::IntoResponse;
    let id = number(&id)?;
    let tx = state.db().begin().await?;
    let room = access(&tx, &view, id, false).await?;
    let param = |key| query(raw.as_deref(), key).unwrap_or_default();
    if param("version").parse::<i32>().ok() != Some(integer(&room, "version")?) {
        return Err(stale());
    }
    let draft = stored(&tx, id).await?;
    tx.commit().await?;
    let (_, content) = merge(&draft, &[])?;
    let source = if room["kind"] == "page" {
        let block = param("block").parse::<usize>().map_err(|_| bad())?;
        wiki_pp_core::diagram_blocks(&content)
            .into_iter()
            .filter(|b| b.kind == wiki_pp_core::Kind::LonelyChart)
            .nth(block)
            .ok_or_else(bad)?
            .content
    } else {
        content
    };
    let scene = param("scene");
    if scene.len() > 256 || !scene.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) {
        return Err(bad());
    }
    let html = crate::wiki::of(&state).rehearse(field(&room, "path", 2000)?, &source, &|p| view.sees(p)).await?;
    access(state.db(), &view, id, false).await?;
    let mut page = html.replacen(r#"<div id="app">"#, &format!(r#"<div id="app" data-start-scene="{scene}">"#), 1);
    // The offline player has its own script allowlist. Add only the fixed
    // bridge, never executable text from the room or its query parameters.
    use sha2::{Digest as _, Sha256};
    const BRIDGE: &str = include_str!("rooms/stage.js");
    let digest = STANDARD.encode(Sha256::digest(BRIDGE.as_bytes()));
    page = page.replacen("script-src ", &format!("script-src 'sha256-{digest}' "), 1);
    page.push_str("<script>");
    page.push_str(BRIDGE);
    page.push_str("</script>");
    Ok((
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "private, no-store"),
            (header::CONTENT_SECURITY_POLICY, "sandbox allow-scripts; frame-ancestors 'self'"),
        ],
        page,
    )
        .into_response())
}
