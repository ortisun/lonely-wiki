//! Ephemeral pointer positions only. A slow browser skips movements instead of
//! holding up the others. Ordinary room synchronization is independent of this socket.
use super::{access, denied, missing};
use crate::{
    auth::{self, number, person},
    db::Queries,
    errors::Result,
    principals::{Role, SESSION_COOKIE, require_role},
    state::{AppState, Part},
    view::View,
};
use axum::{
    extract::{
        Path, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::HeaderMap,
    response::Response,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Point {
    surface: String,
    x: f64,
    y: f64,
    block: u32,
    version: i32,
    ping: bool,
    #[serde(default)]
    scene: String,
}
impl Point {
    fn valid(&self) -> bool {
        self.version > 0
            && match self.surface.as_str() {
                "page" => (0.0..=1.0).contains(&self.x) && (0.0..=1.0).contains(&self.y),
                "source" => self.x.abs() <= 20000.0 && self.y.abs() <= 20000.0,
                "chart" => self.x.abs() <= 1e8 && self.y.abs() <= 1e8 && self.block < 4096,
                _ => false,
            }
            && self.block <= 8 * 1024 * 1024
            && self.scene.len() <= 256
            && self.scene.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    }
}

// Published readers, unsaved edits and invitation-only drafts never mix.
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum Scope {
    Room(i32),
    Reading(i32),
    Editing(i32),
}
impl Scope {
    async fn check(self, db: &impl Queries, view: &View) -> Result<()> {
        match self {
            Self::Room(id) => {
                if access(db, view, id, false).await?["closed"] == true {
                    return Err(missing());
                }
            }
            Self::Reading(rev) | Self::Editing(rev) => {
                person(view.user())?;
                if matches!(self, Self::Editing(_)) {
                    require_role(view.user(), Role::Proposer)?;
                }
                let row = db
                    .first(
                        "select path from documents where current_revision_id=$1 and not deleted and kind in ('page','lonely-chart')",
                        &[&rev],
                    )
                    .await?
                    .ok_or_else(missing)?;
                let path: String = row.try_get(0)?;
                if !view.sees(&path) {
                    return Err(missing());
                }
            }
        }
        Ok(())
    }
    fn accepts(self, p: &Point) -> bool {
        match self {
            Self::Room(_) => true,
            Self::Reading(rev) => p.version == rev && p.surface != "source",
            Self::Editing(rev) => p.version == rev,
        }
    }
    fn announce(self, members: &[Peer]) {
        if matches!(self, Self::Room(_)) {
            return;
        }
        let people = members.iter().map(|m| &m.name).collect::<std::collections::BTreeSet<_>>();
        let packet = Message::text(json!({"people":people}).to_string());
        for m in members {
            let _ = m.sender.try_send(packet.clone());
        }
    }
}
struct Peer {
    name: String,
    sender: mpsc::Sender<Message>,
}
type Peers = HashMap<Scope, Vec<Peer>>;
pub(super) struct Hub(Mutex<Peers>);
impl Part for Hub {
    fn open(_: &AppState) -> Self {
        Self(Mutex::default())
    }
}
impl Hub {
    pub(super) fn reset(&self, id: i32) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).remove(&Scope::Room(id));
    }
}
struct Connection {
    hub: Arc<Hub>,
    id: Scope,
    name: String,
    sender: mpsc::WeakSender<Message>,
}
impl Connection {
    fn relay(&self, point: Option<Point>) {
        let Some(sender) = self.sender.upgrade() else { return };
        let packet = Message::text(json!({"name":self.name,"point":point}).to_string());
        let rooms = self.hub.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(peers) = rooms.get(&self.id)
            && peers.iter().any(|s| s.sender.same_channel(&sender))
        {
            for peer in peers.iter().filter(|s| !s.sender.same_channel(&sender)) {
                let _ = peer.sender.try_send(packet.clone());
            }
        }
    }
}
impl Drop for Connection {
    fn drop(&mut self) {
        self.relay(None);
        let Some(sender) = self.sender.upgrade() else { return };
        let mut rooms = self.hub.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(peers) = rooms.get_mut(&self.id) {
            peers.retain(|s| !s.sender.same_channel(&sender));
            self.id.announce(peers);
            if peers.is_empty() {
                rooms.remove(&self.id);
            }
        }
    }
}

pub(super) async fn connect(
    State(state): State<AppState>,
    view: View,
    Path(id): Path<String>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    subscribe(state, view, Scope::Room(number(&id)?), headers, ws).await
}
pub(super) async fn page(
    State(state): State<AppState>,
    view: View,
    Path((mode, id)): Path<(String, String)>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    let revision = number(&id)?;
    let scope = match mode.as_str() {
        "read" => Scope::Reading(revision),
        "edit" => Scope::Editing(revision),
        _ => return Err(missing()),
    };
    subscribe(state, view, scope, headers, ws).await
}
async fn subscribe(state: AppState, view: View, id: Scope, headers: HeaderMap, ws: WebSocketUpgrade) -> Result<Response> {
    let user = person(view.user())?;
    let origin = auth::header(&headers, "origin").and_then(auth::host_of).ok_or_else(denied)?;
    if Some(origin.as_str()) != auth::header(&headers, "host")
        || auth::header(&headers, "sec-fetch-site").is_some_and(|s| s != "same-origin")
    {
        return Err(denied());
    }
    let token = auth::bearer(&headers).map(str::to_owned).or_else(|| auth::cookie(&headers, SESSION_COOKIE)).ok_or_else(denied)?;
    let tx = state.db().begin().await?;
    id.check(&tx, &view).await?;
    let hub = state.part::<Hub>();
    let (sender, mut inbox) = mpsc::channel(24);
    {
        let mut channels = hub.0.lock().unwrap_or_else(PoisonError::into_inner);
        let peers = channels.entry(id).or_default();
        peers.push(Peer { name: user.name.clone(), sender: sender.clone() });
        id.announce(peers);
    }
    let peer = Connection { hub, id, name: user.name.clone(), sender: sender.downgrade() };
    drop(sender);
    tx.commit().await?;
    Ok(ws.max_frame_size(1024).max_message_size(1024).on_upgrade(move |socket| async move {
        let _ = serve(socket, &state, &peer, &mut inbox, &token).await;
    }))
}
async fn serve(mut socket: WebSocket, state: &AppState, peer: &Connection, inbox: &mut mpsc::Receiver<Message>, token: &str) -> Result<()> {
    let mut check = tokio::time::interval(Duration::from_secs(3));
    let mut motion = None;
    let mut click = None;
    let mut showing = false;
    loop {
        tokio::select! {
            _ = check.tick() => {
                let user = state.principals().by_token(token).await?.ok_or_else(denied)?;
                if user.name != peer.name { break; }
                let view = crate::view::of(state, user).await?;
                peer.id.check(state.db(), &view).await?;
            }
            event = inbox.recv() => {
                let Some(message) = event else { break };
                if peer.sender.upgrade().is_none() { break; }
                if !matches!(tokio::time::timeout(Duration::from_secs(1), socket.send(message)).await, Ok(Ok(()))) { break; }
            }
            input = socket.recv() => {
                match input {
                    Some(Ok(Message::Text(data))) => {
                        let Ok(point) = serde_json::from_str::<Option<Point>>(&data) else { break };
                        if let Some(p) = &point {
                            if !p.valid() || !peer.id.accepts(p) { break; }
                            let (last, delay) = if p.ping { (&mut click, 100) } else { (&mut motion, 20) };
                            if last.is_some_and(|t: Instant| t.elapsed() < Duration::from_millis(delay)) { continue; }
                            *last = Some(Instant::now());
                        } else if !showing { continue; }
                        showing = point.is_some();
                        peer.relay(point);
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                    _ => break,
                }
            }
        }
    }
    Ok(())
}
