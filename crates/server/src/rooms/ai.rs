//! Each request has a public outcome inside the room, even on failure or cancellation.
use super::{access, answer, bad, field, integer, merge, missing, stale, stored, validate, writing};
use crate::{
    assistant,
    auth::{bearer, cookie},
    db::Queries,
    errors::{Error, Result},
    principals::SESSION_COOKIE,
    state::{AppState, Part},
    together::text,
    view::{self, View},
};
use axum::{http::HeaderMap, response::Response};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
};
use tokio::sync::Mutex;
type Turn = Mutex<()>;
struct Lines(Mutex<HashMap<i32, Weak<Turn>>>);
impl Part for Lines {
    fn open(_: &AppState) -> Self {
        Self(Mutex::default())
    }
}
async fn line(state: &AppState, id: i32) -> Arc<Turn> {
    let lines = state.part::<Lines>();
    let mut map = lines.0.lock().await;
    map.retain(|_, v| v.strong_count() > 0);
    if let Some(existing) = map.get(&id).and_then(Weak::upgrade) {
        return existing;
    }
    let turn = Arc::new(Mutex::new(()));
    map.insert(id, Arc::downgrade(&turn));
    turn
}
pub(super) async fn ask(state: &AppState, viewer: &View, id: i32, body: &Value, headers: &HeaderMap) -> Result<Response> {
    let token = bearer(headers).map(str::to_owned).or_else(|| cookie(headers, SESSION_COOKIE)).ok_or_else(missing)?;
    let who = viewer.user().id;
    let version = integer(body, "version")?;
    let prompt = field(body, "text", 4000)?;
    let name = field(body, "provider", 32)?;
    let provider = assistant::room_model(state, name).await?;
    let tx = state.db().begin().await?;
    let room = access(&tx, viewer, id, true).await?;
    writing(&room)?;
    if room["version"] != version {
        return Err(stale());
    }
    let path = field(&room, "path", 2000)?;
    let (_, content) = merge(&stored(&tx, id).await?, &[])?;
    if content.len() > 32000 {
        return Err(Error::wiki(400, "Choose a draft of at most 32,000 bytes for the assistant."));
    }
    let pending:i64=tx.one("select count(*) from room_messages where room=$1 and outcome in ('queued','running') and created_at>now()-interval '45 minutes'",&[&id]).await?.try_get(0)?;
    if pending >= 8 {
        return Err(Error::wiki(429, "The room already has eight requests. Try again later."));
    }
    let message: i32 = tx
        .one(
            "insert into room_messages(room,author,version,body,outcome,provider) values($1,$2,$3,$4,'queued',$5) returning id",
            &[&id, &who, &version, &prompt, &name],
        )
        .await?
        .try_get(0)?;
    let turn = line(state, id).await;
    tx.commit().await?;
    let result = async {
        let _turn = turn.lock().await;
        let reload = || async {
            let user = state.principals().by_token(&token).await?.filter(|u| u.id == who).ok_or_else(missing)?;
            let fresh = view::of(state, user).await?;
            let room = access(state.db(), &fresh, id, false).await?;
            writing(&room)?;
            if room["path"] != path || assistant::room_model(state, name).await? != provider {
                return Err(stale());
            }
            Ok::<_, Error>(fresh)
        };
        reload().await?;
        if state.db().execute("update room_messages set outcome='running' where id=$1 and outcome='queued'", &[&message]).await? != 1 {
            return Err(stale());
        }
        let (reply, suggestion) = assistant::room_reply(state, &provider, path, &content, prompt).await?;
        let fresh = reload().await?;
        if let Some(source) = &suggestion {
            validate(state, &fresh, path, &room["kind"], source).await?;
        }
        let finish = state.db().begin().await?;
        writing(&access(&finish, &fresh, id, true).await?)?;
        if finish
            .execute(
                "update room_messages set answer=$2,suggestion=$3,outcome='ready' where id=$1 and outcome='running'",
                &[&message, &reply, &suggestion],
            )
            .await?
            != 1
        {
            return Err(stale());
        }
        finish.commit().await?;
        Ok(answer(&json!({"id":message})))
    }
    .await;
    if result.is_err() {
        state
            .db()
            .execute("update room_messages set outcome='failed' where id=$1 and outcome in ('running','queued')", &[&message])
            .await?;
    }
    result
}
pub(super) async fn decide(tx: &impl Queries, id: i32, who: i32, version: i32, body: &Value, action: &str) -> Result<()> {
    let message = integer(body, "message")?;
    if action == "cancel" {
        tx.execute(
            "update room_messages set outcome='cancelled' where room=$1 and id=$2 and author=$3 and outcome in ('running','queued')",
            &[&id, &message, &who],
        )
        .await?;
        return Ok(());
    }
    let undo = action == "undo";
    let previous = if undo { "applied" } else { "ready" };
    let row = tx
        .first(
            "select suggestion,version,prior_text from room_messages where room=$1 and id=$2 and outcome=$3 and suggestion is not null",
            &[&id, &message, &previous],
        )
        .await?
        .ok_or_else(stale)?;
    if action == "apply" || undo {
        if row.try_get::<_, i32>(1)? + i32::from(undo) != version {
            return Err(stale());
        }
        let source: &str = row.try_get::<_, Option<&str>>(if undo { 2 } else { 0 })?.ok_or_else(stale)?;
        let draft = stored(tx, id).await?;
        if !undo {
            let (_, old) = merge(&draft, &[])?;
            tx.execute("update room_messages set prior_text=$2,applied_by=$3 where id=$1", &[&message, &old, &who]).await?;
        }
        let mut bytes = [0; 4];
        getrandom::fill(&mut bytes).map_err(|_| bad())?;
        let revised = text::guarded(|| {
            let doc = text::doc(u64::from(u32::from_le_bytes(bytes)));
            text::apply(&doc, &draft).map_err(|_| bad())?;
            text::rewrite(&doc, &text::text(&doc), &text::string(&doc), source)?;
            Ok::<_, Error>(text::state(&doc))
        })
        .map_err(|_| bad())??;
        if revised.len() > 16 * 1024 * 1024 {
            return Err(bad());
        }
        tx.execute("update author_rooms set draft=$2,version=version+1 where id=$1", &[&id, &revised]).await?;
    }
    tx.execute(
        "update room_messages set outcome=$2 where id=$1",
        &[
            &message,
            &if undo {
                "undone"
            } else if action == "apply" {
                "applied"
            } else {
                "declined"
            },
        ],
    )
    .await?;
    tx.execute(
        "insert into room_messages(room,author,version,body) values($1,$2,$3,$4)",
        &[&id, &who, &version, &format!("{action} · #{message}")],
    )
    .await?;
    Ok(())
}
