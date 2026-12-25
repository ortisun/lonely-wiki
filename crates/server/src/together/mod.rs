//! Several people write one text at the same time. A session is the text of one document as the
//! people in it see it now: a document of Yjs in the memory of the server, which every browser
//! in the session keeps a copy of and which the connections keep the same. Nothing of a session
//! is in the database. Saving is still a change of the wiki, made by a person, with a base.
//!
//! It is `apps/server/src/together.ts`, with `yrs` in the place of `yjs`. The addresses that
//! this module owns:
//!
//! *   `GET /api/together?path=...&seed=...`, which a browser opens as a WebSocket and speaks
//!     the protocol of Yjs on (`y-protocols`): the text in [`text`], the cursors in
//!     [`awareness`], the bytes in [`wire`].
//! *   `POST /api/together/save`, which makes the text of a session a change of the wiki.
//!
//! Four things are not as a first port would have them, each found by running the two
//! libraries on the same bytes:
//!
//! *   Every document counts in UTF-16 units, as the browser does ([`text::doc`]).
//! *   The cursors are kept by the rules of `y-protocols`, written here ([`awareness`]).
//! *   A save waits for the updates that the document holds waiting, and is refused when they
//!     do not go in ([`Together::save`]).
//! *   `yrs` panics on some bytes that a browser may send. The bytes of a browser are read
//!     inside [`text::guarded`], no lock is held across an `await`, and a panic closes the one
//!     connection that sent the bytes.
//!
//! The timers run on the clock of the part, so a test moves the time and calls
//! [`Together::tick`]: the minute that an empty session is kept, the minute between two checks
//! of who may still write, and the thirty seconds of a cursor that nobody renews.

pub mod awareness;
pub mod json;
pub mod text;
pub mod wire;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::ws::{CloseFrame, Message, Utf8Bytes, WebSocket, WebSocketUpgrade};
use axum::extract::{FromRequestParts as _, Request, State};
use axum::http::header::{AUTHORIZATION, CONNECTION, COOKIE, HOST, ORIGIN, UPGRADE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse as _, Response};
use axum::routing::{get, post};
use hyper::ext::ReasonPhrase;
use lonely_wiki_core::fold;
use lonely_wiki_core::js::{decode_uri_component, is_space, stringify, trim};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use yrs::Doc;

use self::awareness::{Awareness, CHECK_EVERY, same};
use self::json::Js;
use self::wire::{AWARENESS, Broken, Reader, STEP_1, STEP_2, SYNC, UPDATE, awareness_frame, sync_frame};
use crate::db::Queries as _;
use crate::errors::{Error, Result};
use crate::events::Change;
use crate::input::{Input, array, boolean, int, object, one_of, string};
use crate::passwords::{self, Clock};
use crate::principals::{Kind, Principal, Role, SESSION_COOKIE, at_least};
use crate::state::{AppState, Part};
use crate::view::{self, View};
use crate::wiki::{self, EditInput, Saved, Submit};
use crate::{fetch, reply, web};

/// How many connections one session takes.
pub const MOST_PEOPLE: usize = 20;
/// How many colors tell the cursors apart. The screens hold the colors.
pub const COLORS: usize = 6;
/// The largest message that a connection may send: a page of a megabyte and what surrounds it.
pub const MOST_BYTES: usize = 2 * 1024 * 1024;
/// How many bytes may wait for a browser that does not read them. Past it the connection is
/// dropped: the Node server keeps them without an end.
pub const MOST_WAITING: usize = 32 * MOST_BYTES;
/// The codes that close a connection, for the screens to say why.
pub const CLOSED: Closed = Closed { broken: 4400, refused: 4403, ended: 4409, full: 4429 };
/// The kinds that are written as text. A drawing is edited by one person at a time.
const WRITTEN: [&str; 3] = ["page", "mermaid", "lonely-chart"];
/// How long a connection that was told to close is kept for the browser to answer: the
/// `closeTimeout` of `ws`.
const CLOSING: Duration = Duration::from_secs(30);
/// How long a connection whose message was not read is kept after it was told why, so that
/// the browser reads the reason before the connection is reset.
const LINGER: Duration = Duration::from_secs(1);
/// The one thing a browser says in words: that the person leaves on purpose.
const BYE: &str = r#"{"type":"bye"}"#;

/// The codes of [`CLOSED`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Closed {
    /// A message that is not of the protocol.
    pub broken: u16,
    /// A cursor under the name of someone else, or access that was taken away.
    pub refused: u16,
    /// A text that started from another version than the session did.
    pub ended: u16,
    /// A session that already has [`MOST_PEOPLE`] connections.
    pub full: u16,
}

/// The times of the sessions, in milliseconds: `TogetherOptions` of the TypeScript.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// How long a session with nobody in it is kept, for someone whose connection dropped.
    pub grace: i64,
    /// How long a save waits for the last words of who saves.
    pub wait: i64,
    /// How often the wiki asks again whether each person may still write the document.
    pub recheck: i64,
}

impl Default for Options {
    fn default() -> Self {
        Self { grace: 60_000, wait: 3000, recheck: 60_000 }
    }
}

/// How many people write a document now: one entry of [`Together::sessions`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Session {
    /// The number of the document.
    pub document: i32,
    /// How many connections the session has.
    pub people: usize,
}

/// What a save sends: the body of `POST /api/together/save`.
#[derive(Debug, Clone, Deserialize)]
pub struct Save {
    /// The path of the document.
    pub path: String,
    /// Why the change is made. Empty, the change says `Edit <path>`.
    pub message: String,
    /// Whether it is published now.
    pub publish: bool,
    /// The state vector of the browser that saves, in base64: the words that it has.
    pub vector: String,
    /// The revision that the text already has, given by someone who read what changed outside.
    #[serde(default)]
    pub base: Option<i64>,
    /// The other edits of the change: the files of the page.
    #[serde(default)]
    pub edits: Vec<EditInput>,
}

/// What goes to one browser.
enum Out {
    /// A message of the protocol of Yjs.
    Bytes(Bytes),
    /// A message in words, as JSON.
    Words(Utf8Bytes),
    /// The end, with its code. Nothing is sent after it.
    Close(u16),
}

impl Out {
    fn size(&self) -> usize {
        match self {
            Self::Bytes(bytes) => bytes.len(),
            Self::Words(words) => words.as_str().len(),
            Self::Close(_) => 0,
        }
    }
}

/// The way to one browser. Whoever holds the lock of a session puts a message here, and the
/// task of the connection sends it, so that no lock is held while a browser is slow to read.
#[derive(Clone)]
struct Mailbox {
    out: UnboundedSender<Out>,
    /// The bytes that wait to be sent.
    waiting: Arc<AtomicUsize>,
    /// Told when the connection is to be dropped at once, without a goodbye.
    cut: Arc<Notify>,
}

impl Mailbox {
    fn new() -> (Self, UnboundedReceiver<Out>) {
        let (out, outbox) = unbounded_channel();
        (Self { out, waiting: Arc::new(AtomicUsize::new(0)), cut: Arc::new(Notify::new()) }, outbox)
    }

    fn send(&self, out: Out) {
        let size = out.size();
        if self.waiting.fetch_add(size, Ordering::Relaxed) + size > MOST_WAITING {
            self.cut.notify_one();
        } else {
            let _ = self.out.send(out);
        }
    }

    fn words(&self, message: &Value) {
        self.send(Out::Words(stringify(message).into()));
    }

    fn drop_now(&self) {
        self.cut.notify_one();
    }
}

struct Member {
    /// What tells this connection from the others of the session.
    key: u64,
    user: Principal,
    /// What proved who this is, to ask again whether it still holds.
    token: String,
    /// The numbers under which this connection shows a cursor.
    clients: Vec<f64>,
    color: usize,
    /// Whether the person left on purpose, and not because a connection dropped.
    bye: bool,
    mailbox: Mailbox,
}

struct Room {
    /// The number of the document.
    id: i32,
    /// The revision whose text the session started from. A text that started elsewhere is not joined.
    seed: i32,
    /// The place of the session among the others, in the order in which they opened.
    opened: u64,
    inner: Mutex<Inner>,
}

struct Inner {
    /// The revision that the text of the session goes on from: the one a save names as its base.
    base: i32,
    doc: Doc,
    /// What the document emitted and nobody was sent yet.
    emitted: Arc<Mutex<Vec<Vec<u8>>>>,
    awareness: Awareness,
    members: Vec<Member>,
    /// How many saves of this session are being written now.
    saving: u32,
    /// The last changes that this session saved, which are not from outside it.
    saved: Vec<i32>,
    /// When the session ends, if nobody comes back.
    ending: Option<i64>,
    /// When the cursors are looked at next.
    check_at: i64,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Inner {
    fn tell(&self, message: &Value) {
        let words: Utf8Bytes = stringify(message).into();
        for member in &self.members {
            member.mailbox.send(Out::Words(words.clone()));
        }
    }

    fn people(&self) {
        let people: Vec<Value> = self.members.iter().map(|member| json!({ "name": member.user.name, "color": member.color })).collect();
        self.tell(&json!({ "type": "people", "people": people }));
    }

    /// Send what the document emitted to everyone but who wrote it: `doc.on("update")`.
    fn relay(&self, origin: Option<u64>) {
        let emitted = std::mem::take(&mut *locked(&self.emitted));
        for update in emitted {
            let message = Bytes::from(sync_frame(UPDATE, &update));
            for member in self.members.iter().filter(|member| Some(member.key) != origin) {
                member.mailbox.send(Out::Bytes(message.clone()));
            }
        }
    }

    /// Send the cursors of some clients to everyone: `awareness.on("update")`.
    fn aware(&self, clients: &[f64]) {
        if clients.is_empty() {
            return;
        }
        let message = Bytes::from(awareness_frame(&self.awareness.encode(clients)));
        for member in &self.members {
            member.mailbox.send(Out::Bytes(message.clone()));
        }
    }
}

struct Rooms {
    rooms: HashMap<i32, Arc<Room>>,
    /// How many sessions were opened, to keep them in that order.
    opened: u64,
    /// When the wiki asks again who may still write, while a session is open.
    recheck_at: Option<i64>,
    /// Whether the task that runs the timers is running.
    ticking: bool,
}

/// The sessions of a server: `Together` of the TypeScript.
pub struct Together {
    options: Options,
    now: Clock,
    rooms: Mutex<Rooms>,
    keys: AtomicU64,
    /// Told when a time that the timers wait for may have changed.
    wake: Notify,
}

impl std::fmt::Debug for Together {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Together").field("options", &self.options).field("sessions", &self.sessions()).finish_non_exhaustive()
    }
}

impl Part for Together {
    fn open(_: &AppState) -> Self {
        Self::new(Options::default(), passwords::clock())
    }
}

/// The sessions of a server.
#[must_use]
pub fn of(state: &AppState) -> Arc<Together> {
    state.part::<Together>()
}

/// Who asks, and for which document: what [`admit`] found.
struct Entry {
    user: Principal,
    token: String,
    /// The revision that the text of the browser started from, when it comes back.
    seed: Option<f64>,
    id: i32,
    path: String,
    revision: i32,
    content: String,
}

/// A number that no session of the same server draws twice in a row: 32 bits at random, as
/// the client number of a `Y.Doc`.
fn random() -> u32 {
    let mut bytes = [0_u8; 4];
    // A machine that gives no random bytes still gives a number, which nothing trusts.
    if getrandom::fill(&mut bytes).is_err() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.subsec_nanos());
        bytes = now.to_le_bytes();
    }
    u32::from_le_bytes(bytes)
}

impl Together {
    /// The sessions with their times and a clock. A test gives a clock that it moves.
    #[must_use]
    pub fn new(options: Options, now: Clock) -> Self {
        Self {
            options,
            now,
            rooms: Mutex::new(Rooms { rooms: HashMap::new(), opened: 0, recheck_at: None, ticking: false }),
            keys: AtomicU64::new(1),
            wake: Notify::new(),
        }
    }

    fn all(&self) -> Vec<Arc<Room>> {
        let mut rooms: Vec<Arc<Room>> = locked(&self.rooms).rooms.values().cloned().collect();
        rooms.sort_by_key(|room| room.opened);
        rooms
    }

    /// How many people write each document now, for the tests and for the upkeep.
    #[must_use]
    pub fn sessions(&self) -> Vec<Session> {
        self.all().iter().map(|room| Session { document: room.id, people: locked(&room.inner).members.len() }).collect()
    }

    /// How many bytes the text of a session is, as the whole document that a new browser
    /// gets, and how many cursors it shows. Nothing for a document that nobody writes now.
    #[must_use]
    pub fn weight(&self, document: i32) -> Option<(usize, usize)> {
        let room = locked(&self.rooms).rooms.get(&document).cloned()?;
        let inner = locked(&room.inner);
        Some((text::state(&inner.doc).len(), inner.awareness.sizes().0))
    }

    fn open(&self, rooms: &mut Rooms, entry: &Entry) -> Arc<Room> {
        let now = (self.now)();
        let doc = text::doc(u64::from(random()));
        // The text of the wiki, which `yrs` wrote itself.
        let _ = text::apply(&doc, &text::seeded(u64::from(entry.revision.unsigned_abs()), &entry.content));
        let emitted = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&emitted);
        // Nothing else holds the document yet, so the observer is taken.
        let _ =
            doc.observe_update_v1("session", move |txn, event| locked(&sink).push(text::in_order(event.update.clone(), txn.delete_set())));
        #[allow(clippy::cast_possible_truncation, reason = "the client of a new document is 32 bits")]
        let own = doc.client_id().get() as u32;
        rooms.opened += 1;
        let room = Arc::new(Room {
            id: entry.id,
            seed: entry.revision,
            opened: rooms.opened,
            inner: Mutex::new(Inner {
                base: entry.revision,
                doc,
                emitted,
                // The server is in no session: it shows no cursor.
                awareness: Awareness::new(own, now),
                members: Vec::new(),
                saving: 0,
                saved: Vec::new(),
                ending: None,
                check_at: now + CHECK_EVERY,
            }),
        });
        rooms.rooms.insert(room.id, Arc::clone(&room));
        room
    }

    /// A connection that passed [`admit`] comes in: `enter` of the TypeScript. Answers the
    /// session and the key of the connection in it, or nothing when it was told to leave.
    fn enter(self: &Arc<Self>, state: &AppState, entry: &Entry, mailbox: &Mailbox) -> Option<(Arc<Room>, u64)> {
        let mut rooms = locked(&self.rooms);
        let room = match rooms.rooms.get(&entry.id) {
            Some(room) => Arc::clone(room),
            None => self.open(&mut rooms, entry),
        };
        self.started(state, &mut rooms);
        let mut inner = locked(&room.inner);
        inner.ending = None;
        // A text that started from another revision would bring the page a second time.
        #[allow(clippy::float_cmp, reason = "a revision is a whole number, compared as JavaScript does")]
        if entry.seed.is_some_and(|seed| seed != f64::from(room.seed)) {
            mailbox.words(&json!({ "type": "ended", "base": inner.base }));
            mailbox.send(Out::Close(CLOSED.ended));
            self.emptied(&mut rooms, &room, &mut inner);
            return None;
        }
        if inner.members.len() >= MOST_PEOPLE {
            mailbox.words(&json!({ "type": "full" }));
            mailbox.send(Out::Close(CLOSED.full));
            return None;
        }
        let color =
            (0..COLORS).find(|color| inner.members.iter().all(|member| member.color != *color)).unwrap_or(inner.members.len() % COLORS);
        let key = self.keys.fetch_add(1, Ordering::Relaxed);
        inner.members.push(Member {
            key,
            user: entry.user.clone(),
            token: entry.token.clone(),
            clients: Vec::new(),
            color,
            bye: false,
            mailbox: mailbox.clone(),
        });
        mailbox.words(
            &json!({ "type": "hello", "seed": room.seed, "base": inner.base, "name": entry.user.name, "path": entry.path, "color": color }),
        );
        inner.people();
        mailbox.send(Out::Bytes(sync_frame(STEP_1, &text::vector(&inner.doc)).into()));
        let here = inner.awareness.here();
        if !here.is_empty() {
            mailbox.send(Out::Bytes(awareness_frame(&inner.awareness.encode(&here)).into()));
        }
        drop(inner);
        Some((room, key))
    }

    /// A connection ended: the `close` of its socket in the TypeScript.
    fn leave(&self, room: &Arc<Room>, key: u64) {
        let mut rooms = locked(&self.rooms);
        let mut inner = locked(&room.inner);
        let Some(place) = inner.members.iter().position(|member| member.key == key) else { return };
        let member = inner.members.remove(place);
        let removed = inner.awareness.remove(&member.clients, (self.now)());
        inner.aware(&removed);
        inner.people();
        // Whoever closes the editor takes the text along. A connection that dropped may come back for it.
        if member.bye {
            Self::end(&mut rooms, room, &inner);
        } else {
            self.emptied(&mut rooms, room, &mut inner);
        }
    }

    /// A session that its last person left is kept a moment, for a connection that dropped, and then ends.
    fn emptied(&self, rooms: &mut Rooms, room: &Arc<Room>, inner: &mut Inner) {
        if !inner.members.is_empty() {
            return;
        }
        if self.options.grace <= 0 {
            Self::end(rooms, room, inner);
        } else {
            inner.ending = Some((self.now)() + self.options.grace);
            self.wake.notify_one();
        }
    }

    fn end(rooms: &mut Rooms, room: &Arc<Room>, inner: &Inner) {
        if !inner.members.is_empty() {
            return;
        }
        if rooms.rooms.get(&room.id).is_some_and(|kept| Arc::ptr_eq(kept, room)) {
            rooms.rooms.remove(&room.id);
        }
    }

    /// One message of a browser, in bytes: `take` of the TypeScript.
    ///
    /// # Errors
    /// When the message is not of the protocol, for the connection to be closed as broken.
    fn take(room: &Room, key: u64, bytes: &[u8], now: i64) -> std::result::Result<(), Broken> {
        let mut inner = locked(&room.inner);
        let Some(place) = inner.members.iter().position(|member| member.key == key) else { return Ok(()) };
        let mut reader = Reader::new(bytes);
        let kind = reader.uint()?;
        #[allow(clippy::float_cmp, reason = "the kinds are whole numbers, compared as JavaScript does")]
        if kind == SYNC {
            // `readSyncMessage` of `y-protocols`.
            let step = reader.uint()?;
            if step == 0.0 {
                let asked = reader.buffer()?;
                // `yrs` reads the state of the document, which bytes of a browser may have left wrong.
                let answer = text::guarded(|| text::diff(&inner.doc, asked))??;
                inner.members[place].mailbox.send(Out::Bytes(sync_frame(STEP_2, &answer).into()));
            } else if step == 1.0 || step == 2.0 {
                // `readSyncStep2` catches what the update throws and writes it to the log: an
                // update that is not read is passed over, and the connection stays.
                let taken = match reader.buffer() {
                    Ok(update) => text::guarded(|| text::apply(&inner.doc, update)),
                    Err(broken) => Ok(Err(broken.to_string())),
                };
                // What went in before a failure is in the document, and the others get it.
                inner.relay(Some(key));
                if let Err(refused) = taken? {
                    eprintln!("A session got an update that it does not read: {refused}");
                }
            } else {
                return Err(Broken("Unknown message type"));
            }
        } else if kind == AWARENESS {
            let update = reader.buffer()?;
            let Some(entries) = honest(&mut inner, place, update)? else {
                let member = &inner.members[place];
                member.mailbox.words(&json!({ "type": "ended", "reason": "name" }));
                member.mailbox.send(Out::Close(CLOSED.refused));
                return Ok(());
            };
            let told = inner.awareness.apply(&entries, now);
            inner.aware(&told);
        }
        Ok(())
    }

    /// Run what is due on the clock: the cursors that nobody renewed, the sessions that
    /// nobody came back to, and the check of who may still write. The task that the first
    /// session starts calls it when a time comes, and a test calls it after it moved the clock.
    pub async fn tick(&self, state: &AppState) {
        let now = (self.now)();
        for room in self.all() {
            let mut inner = locked(&room.inner);
            if now >= inner.check_at {
                inner.check_at = now + CHECK_EVERY;
                for told in inner.awareness.check(now) {
                    inner.aware(&told);
                }
            }
        }
        let due = {
            let mut rooms = locked(&self.rooms);
            for room in rooms.rooms.values().cloned().collect::<Vec<_>>() {
                let inner = locked(&room.inner);
                if inner.ending.is_some_and(|ending| now >= ending) {
                    Self::end(&mut rooms, &room, &inner);
                }
            }
            let due = rooms.recheck_at.is_some_and(|at| now >= at);
            if due {
                rooms.recheck_at = Some(now + self.options.recheck);
            }
            due
        };
        if due && let Err(error) = self.recheck(state).await {
            eprintln!("The sessions were not checked: {error}");
        }
    }

    /// The task of the timers is started with the first session, and ends with the last.
    fn started(self: &Arc<Self>, state: &AppState, rooms: &mut Rooms) {
        if rooms.ticking {
            self.wake.notify_one();
            return;
        }
        rooms.ticking = true;
        rooms.recheck_at = Some((self.now)() + self.options.recheck);
        let (together, state) = (Arc::clone(self), state.clone());
        tokio::spawn(async move {
            while let Some(next) = together.next() {
                let wait = u64::try_from(next - (together.now)()).unwrap_or(0).clamp(1, 60_000);
                tokio::select! {
                    () = tokio::time::sleep(Duration::from_millis(wait)) => {}
                    () = together.wake.notified() => {}
                }
                together.tick(&state).await;
            }
        });
    }

    /// The next time that a timer waits for, or nothing when no session is open, which ends
    /// the task of the timers.
    fn next(&self) -> Option<i64> {
        let mut rooms = locked(&self.rooms);
        if rooms.rooms.is_empty() {
            rooms.ticking = false;
            rooms.recheck_at = None;
            return None;
        }
        let mut next = rooms.recheck_at.unwrap_or(i64::MAX);
        for room in rooms.rooms.values() {
            let inner = locked(&room.inner);
            next = next.min(inner.check_at).min(inner.ending.unwrap_or(i64::MAX));
        }
        Some(next)
    }

    /// Save the text of a session as a change of the wiki, under the name of who saves. The
    /// text is the one the server has, after it got the last words of that person (`vector`
    /// says which they are), so that what is published is what everyone in the session sees.
    /// `base` is given by someone who read what changed outside and says that the text has it.
    ///
    /// # Errors
    /// 404 when the person does not read the document, 409 when the person is not in a
    /// session of it, 400 when the vector is not one, 409 when the last words did not arrive
    /// or the document still holds updates that wait for others, 400 when another edit of
    /// the change touches the page itself, and what [`View::submit`] refuses.
    pub async fn save(&self, state: &AppState, view: &View, input: Save) -> Result<Saved> {
        let user = view.user();
        let document = view.read(&input.path).await?;
        let path = document["path"].as_str().unwrap_or_default();
        let id = document["id"].as_i64().and_then(|id| i32::try_from(id).ok()).unwrap_or_default();
        let room = locked(&self.rooms).rooms.get(&id).cloned();
        let Some(room) = room.filter(|room| locked(&room.inner).members.iter().any(|member| member.user.id == user.id)) else {
            return Err(Error::wiki(409, "You are not writing this document with others now. Open it to edit again, and save from there."));
        };
        let asked =
            text::clocks(&fetch::base64(&input.vector)).map_err(|_| Error::wiki(400, "The save does not say which words it has."))?;
        // The words of who saves are in the text, and the text holds nothing that waits: what
        // waits is in no text, and a browser may already show it.
        let arrived = || {
            let inner = locked(&room.inner);
            text::settle(&inner.doc);
            inner.relay(None);
            asked.iter().all(|(client, clock)| text::known(&inner.doc, *client) >= *clock) && !text::waits(&inner.doc)
        };
        let start = Instant::now();
        while !arrived() {
            if i64::try_from(start.elapsed().as_millis()).unwrap_or(i64::MAX) > self.options.wait {
                return Err(Error::wiki(409, "The wiki did not get the last words you wrote. Wait a moment and save again."));
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let own = fold(path);
        let touches = |edit: &EditInput| {
            [&edit.path, edit.new_path.as_ref().unwrap_or(&edit.path)].iter().any(|path| fold(trim(path).trim_start_matches('/')) == own)
        };
        if input.edits.iter().any(touches) {
            return Err(Error::wiki(400, "The text of the session is what is saved. The other edits of the change are its files."));
        }
        // The text as it is now. Whoever writes while the change is saved is ahead of it, and stays so.
        let (content, frozen, base) = {
            let mut inner = locked(&room.inner);
            inner.saving += 1;
            (text::string(&inner.doc), text::state(&inner.doc), inner.base)
        };
        let saving = Saving(&room);
        let message = match trim(&input.message) {
            "" => format!("Edit {path}"),
            message => message.to_owned(),
        };
        let mut edits =
            vec![EditInput { base_revision: Some(input.base.unwrap_or(i64::from(base))), ..EditInput::write(path, &content, None) }];
        edits.extend(input.edits);
        let saved = view.submit(Submit { message, edits, publish: input.publish }).await?;
        locked(&room.inner).saved.push(saved.id);
        if saved.status != "published" {
            locked(&room.inner).tell(&json!({ "type": "proposed", "by": user.name, "change": saved.id }));
            return Ok(saved);
        }
        let wiki = wiki::of(state);
        let written = wiki
            .db()
            .first(
                "select e.revision_id from edits e join revisions r on r.id = e.revision_id where e.change_id = $1 and r.document_id = $2",
                &[&saved.id, &id],
            )
            .await?;
        if let Some(written) = written {
            let written: i32 = written.try_get("revision_id")?;
            let revision = wiki.revision(written).await?;
            let published = revision["content"].as_str().unwrap_or_default();
            let mut inner = locked(&room.inner);
            // The wiki joined a version from outside the session. The same join is made in the
            // text of the session, as an edit over the text that was saved, so it lands in the
            // right place whatever was written since.
            if published != content {
                let joined = text::guarded(|| joined(&inner.doc, &frozen, &content, published));
                // What went in before a failure is in the document, and everyone gets it.
                inner.relay(None);
                joined.map_err(Error::internal)??;
            }
            inner.base = written;
            inner.tell(&json!({ "type": "base", "revision": written, "by": user.name }));
        }
        drop(saving);
        Ok(saved)
    }

    /// Tell a session that its document got a version from outside it. Saving joins the two.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn changed(&self, state: &AppState, change: i32, what: Change) -> Result<()> {
        if what != Change::Published || locked(&self.rooms).rooms.is_empty() {
            return Ok(());
        }
        let rows = state
            .db()
            .query(
                "select r.document_id, r.id as revision, p.name as by from edits e join revisions r on r.id = e.revision_id
       join changes c on c.id = e.change_id join principals p on p.id = c.author_id where e.change_id = $1",
                &[&change],
            )
            .await?;
        for row in rows {
            let (document, revision, by): (i32, i32, String) = (row.try_get("document_id")?, row.try_get("revision")?, row.try_get("by")?);
            let Some(room) = locked(&self.rooms).rooms.get(&document).cloned() else { continue };
            let inner = locked(&room.inner);
            // A save of the session itself is not from outside. The Node server knows it only
            // while the save is being written, and this one also after.
            if inner.saving == 0 && !inner.saved.contains(&change) {
                inner.tell(&json!({ "type": "outside", "revision": revision, "by": by }));
            }
        }
        Ok(())
    }

    /// Put out of every session whoever may no longer write its document: access revoked, a
    /// folder closed, a document deleted.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn recheck(&self, state: &AppState) -> Result<()> {
        for room in self.all() {
            let document = state.db().first("select path, deleted from documents where id = $1", &[&room.id]).await?;
            let document: Option<(String, bool)> = match document {
                Some(row) => Some((row.try_get("path")?, row.try_get("deleted")?)),
                None => None,
            };
            let members: Vec<(u64, String)> = locked(&room.inner).members.iter().map(|member| (member.key, member.token.clone())).collect();
            for (key, token) in members {
                let may = match (state.principals().by_token(&token).await?, &document) {
                    (Some(user), Some((path, false))) if at_least(&user, Role::Proposer) => view::of(state, user).await?.sees(path),
                    _ => false,
                };
                if may {
                    continue;
                }
                let inner = locked(&room.inner);
                if let Some(member) = inner.members.iter().find(|member| member.key == key) {
                    member.mailbox.words(&json!({ "type": "ended", "reason": "access" }));
                    member.mailbox.send(Out::Close(CLOSED.refused));
                }
            }
        }
        Ok(())
    }

    /// End every session, when the server stops.
    pub fn close(&self) {
        let mut rooms = locked(&self.rooms);
        for room in rooms.rooms.values().cloned().collect::<Vec<_>>() {
            let mut inner = locked(&room.inner);
            for member in inner.members.drain(..) {
                member.mailbox.drop_now();
            }
            inner.ending = None;
            Self::end(&mut rooms, &room, &inner);
        }
        self.wake.notify_one();
    }
}

/// A save that is being written, counted in its session until this is dropped.
struct Saving<'a>(&'a Room);

impl Drop for Saving<'_> {
    fn drop(&mut self) {
        let mut inner = locked(&self.0.inner);
        inner.saving = inner.saving.saturating_sub(1);
        // The last saves are enough to know a change of the session from one of outside.
        let extra = inner.saved.len().saturating_sub(32);
        inner.saved.drain(..extra);
    }
}

/// Bring into the text of a session what the wiki joined to the text that was saved: the
/// difference is written over a copy of the text as it was saved, under a client of its own,
/// and the session takes what the copy has that it lacks.
fn joined(room: &Doc, frozen: &[u8], content: &str, published: &str) -> Result<()> {
    let taken = text::clocks(&text::vector(room)).unwrap_or_default();
    let mut client = f64::from(random());
    // A client that already wrote in the session would write the same places twice.
    while taken.iter().any(|(one, _)| same(*one, client)) {
        client = f64::from(random());
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "32 bits, drawn above")]
    let copy = text::doc(client as u64);
    text::apply(&copy, frozen).map_err(Error::internal)?;
    text::rewrite(&copy, &text::text(&copy), content, published)?;
    let lacks = text::diff(&copy, &text::vector(room)).map_err(Error::internal)?;
    text::apply(room, &lacks).map_err(Error::internal)
}

/// Whether a connection speaks only for itself: the cursors it shows carry the name of who
/// signed in, and none of them is the cursor of another connection. `honest` of the
/// TypeScript, which looks at each cursor before it reads the next.
///
/// Answers the cursors when it does, and nothing when it does not.
///
/// # Errors
/// What `lib0` and `JSON.parse` throw for the update, and a client or a clock that is
/// `Infinity`, which the Node server never finishes writing ([`wire::finite`]).
fn honest(inner: &mut Inner, place: usize, update: &[u8]) -> std::result::Result<Option<Vec<awareness::Entry>>, Broken> {
    let name: Vec<u16> = inner.members[place].user.name.encode_utf16().collect();
    let others: Vec<f64> = inner
        .members
        .iter()
        .enumerate()
        .filter(|(other, _)| *other != place)
        .flat_map(|(_, member)| member.clients.iter().copied())
        .collect();
    let mut clients = inner.members[place].clients.clone();
    let read = awareness::entries(update, |entry| {
        if others.iter().any(|client| same(*client, entry.client)) {
            return Ok(false);
        }
        // `state?.user !== undefined && state.user.name !== member.user.name`.
        match entry.state.get("user") {
            None => {}
            Some(Js::Null) => return Err(Broken("Cannot read properties of null (reading 'name')")),
            Some(user) if user.get("name") == Some(&Js::Text(name.clone())) => {}
            Some(_) => return Ok(false),
        }
        if !clients.iter().any(|client| same(*client, entry.client)) {
            clients.push(entry.client);
        }
        if clients.len() > 4 {
            return Ok(false);
        }
        wire::finite(entry.client)?;
        wire::finite(entry.clock)?;
        Ok(true)
    });
    // The clients that were seen stay with the connection, as they do when the reading throws.
    inner.members[place].clients = clients;
    read
}

/// The value of a key of the query of an address, as `URLSearchParams.get` reads it: the
/// first one, a `+` as a space, and an escape that is not UTF-8 as U+FFFD.
fn search(query: Option<&str>, name: &str) -> Option<String> {
    let decode = |text: &str| {
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut at = 0;
        while at < bytes.len() {
            let escaped = (bytes[at] == b'%').then(|| text.get(at + 1..at + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok())).flatten();
            match (bytes[at], escaped) {
                (_, Some(byte)) => {
                    out.push(byte);
                    at += 2;
                }
                (b'+', _) => out.push(b' '),
                (byte, _) => out.push(byte),
            }
            at += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    };
    query?.split('&').filter(|pair| !pair.is_empty()).find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (decode(key) == name).then(|| decode(value))
    })
}

/// A header as Node gives it to the TypeScript: each byte a character.
fn latin1(headers: &HeaderMap, name: impl axum::http::header::AsHeaderName) -> Option<String> {
    headers.get(name).map(|value| value.as_bytes().iter().map(|byte| char::from(*byte)).collect())
}

/// `new URL(origin).host`: the name of the machine, and the port when it is not the one of
/// the scheme.
fn host_of(origin: &str) -> String {
    url::Url::parse(origin)
        .ok()
        .and_then(|url| url.host_str().map(|host| url.port().map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"))))
        .unwrap_or_default()
}

/// The token of the cookie of the session: `(?:^|;\s*)lonely_wiki=([^;]+)` of the TypeScript.
fn kept(cookie: &str) -> Option<&str> {
    let starts = std::iter::once(0).chain(cookie.match_indices(';').map(|(at, _)| at + 1));
    starts.into_iter().find_map(|at| {
        let value = cookie[at..].trim_start_matches(is_space).strip_prefix(SESSION_COOKIE)?.strip_prefix('=')?;
        let value = value.split(';').next().unwrap_or_default();
        (!value.is_empty()).then_some(value)
    })
}

/// Who asks, and for which document. A connection is not a request of the API, so it is
/// checked here by the same rules: a session of a person, from the screens of this wiki and
/// no other site, for a document that the person reads and may write. `admit` of the
/// TypeScript.
async fn admit(state: &AppState, headers: &HeaderMap, query: Option<&str>) -> Result<Entry> {
    let host = latin1(headers, HOST).unwrap_or_default();
    let from = host_of(&latin1(headers, ORIGIN).unwrap_or_default());
    if host.is_empty() || from != host {
        return Err(Error::wiki(403, "A session opens from the screens of the wiki."));
    }
    // `/^Bearer (.+)$/i`.
    let authorization = latin1(headers, AUTHORIZATION).unwrap_or_default();
    let bearer = authorization
        .get(..7)
        .filter(|word| word.eq_ignore_ascii_case("bearer "))
        .and_then(|_| authorization.get(7..))
        .filter(|token| !token.is_empty());
    let token = match bearer {
        Some(token) => token.to_owned(),
        None => match kept(&latin1(headers, COOKIE).unwrap_or_default()) {
            Some(kept) => decode_uri_component(kept)
                .ok_or_else(|| Error::internal("The cookie of the session is not written as an address writes it."))?,
            None => String::new(),
        },
    };
    let user = if token.is_empty() { None } else { state.principals().by_token(&token).await? };
    let Some(user) = user else { return Err(Error::wiki(401, "Sign in first.")) };
    if user.kind != Kind::Person {
        return Err(Error::wiki(403, "A person writes with others. An agent proposes a change."));
    }
    if !at_least(&user, Role::Proposer) {
        return Err(Error::wiki(403, format!("{} reads the wiki and does not write it.", user.name)));
    }
    let document = view::of(state, user.clone()).await?.read(&search(query, "path").unwrap_or_default()).await?;
    let path = document["path"].as_str().unwrap_or_default().to_owned();
    if document["deleted"] == true {
        return Err(Error::wiki(404, format!("There is no document {path}.")));
    }
    if !document["kind"].as_str().is_some_and(|kind| WRITTEN.contains(&kind)) {
        return Err(Error::wiki(400, "A page, a Mermaid diagram and a story are written by several people at once. A drawing is not."));
    }
    let whole = |key: &str| {
        document[key]
            .as_i64()
            .and_then(|number| i32::try_from(number).ok())
            .ok_or_else(|| Error::internal(format!("A document has no {key}.")))
    };
    Ok(Entry {
        // `seed === null ? undefined : Number(seed)`.
        seed: search(query, "seed").map(|seed| fetch::number(Some(&Value::String(seed)))),
        id: whole("id")?,
        revision: whole("revision")?,
        content: document["content"].as_str().unwrap_or_default().to_owned(),
        user,
        token,
        path,
    })
}

/// The answer to a connection that is not let in: the status, and no words. The Node server
/// writes `HTTP/1.1 <status> Refused`.
fn refused(error: &Error) -> Response {
    if error.status() >= 500 {
        eprintln!("A session of writing together did not open: {error}");
    }
    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::from_u16(error.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    response.headers_mut().insert(CONNECTION, HeaderValue::from_static("close"));
    response.extensions_mut().insert(ReasonPhrase::from_static(b"Refused"));
    response
}

/// `GET /api/together`: the connection of a browser to the session of a document. A request
/// that does not ask for another protocol is one more address that the API does not have.
async fn connect(State(state): State<AppState>, request: Request) -> Response {
    let (mut parts, _) = request.into_parts();
    // Node gives the request to `together.ts` when it asks to change protocol.
    let asks = parts
        .headers
        .get(CONNECTION)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.split(',').any(|word| word.trim().eq_ignore_ascii_case("upgrade")))
        && parts.headers.contains_key(UPGRADE);
    if !asks {
        // The guard let the request in, or it is not signed in, and then nothing is said of the address.
        if !parts.extensions.get::<Principal>().is_some_and(|user| !user.is_visitor()) {
            return Error::wiki(401, "Sign in first.").into_response();
        }
        return web::fallback(State(state), parts.method, parts.uri, parts.headers).await;
    }
    let entry = match admit(&state, &parts.headers, parts.uri.query()).await {
        Ok(entry) => entry,
        Err(error) => return refused(&error),
    };
    match WebSocketUpgrade::from_request_parts(&mut parts, &state).await {
        Ok(upgrade) => {
            upgrade.max_message_size(MOST_BYTES).max_frame_size(MOST_BYTES).on_upgrade(move |socket| serve(state, socket, entry))
        }
        Err(rejection) => rejection.into_response(),
    }
}

/// The code that `ws` closes a connection with when it does not read what came, or nothing
/// when the connection is simply gone.
fn fault(error: axum::Error) -> Option<u16> {
    use tungstenite::error::Error as Wire;
    match error.into_inner().downcast_ref::<Wire>()? {
        Wire::Capacity(_) => Some(1009),
        Wire::Utf8(_) => Some(1007),
        // A connection that is cut says nothing wrong: there is nobody to tell.
        Wire::Protocol(tungstenite::error::ProtocolError::ResetWithoutClosingHandshake) => None,
        Wire::Protocol(_) => Some(1002),
        _ => None,
    }
}

async fn write(socket: &mut WebSocket, message: Message, cut: &Notify) -> bool {
    tokio::select! {
        biased;
        () = cut.notified() => false,
        sent = socket.send(message) => sent.is_ok(),
    }
}

/// The next message of a browser, or nothing when the connection is gone. A connection that
/// was told to close is given [`CLOSING`] to answer.
async fn read(socket: &mut WebSocket, closing: Option<Instant>) -> Option<std::result::Result<Message, axum::Error>> {
    match closing {
        None => socket.recv().await,
        Some(since) => tokio::time::timeout(CLOSING.saturating_sub(since.elapsed()), socket.recv()).await.ok().flatten(),
    }
}

/// One connection, from the moment the browser is let in until it is gone.
async fn serve(state: AppState, mut socket: WebSocket, entry: Entry) {
    let together = of(&state);
    let (mailbox, mut outbox) = Mailbox::new();
    let joined = together.enter(&state, &entry, &mailbox);
    // After a close frame went out, nothing more does, and what the browser sends is not read
    // as a message: the connection waits for the browser to answer, and is dropped if it does not.
    let mut closing: Option<Instant> = None;
    let mut lingers = false;
    loop {
        tokio::select! {
            biased;
            () = mailbox.cut.notified() => break,
            going = outbox.recv(), if closing.is_none() => {
                let Some(going) = going else { break };
                mailbox.waiting.fetch_sub(going.size(), Ordering::Relaxed);
                let message = match going {
                    Out::Bytes(bytes) => Message::Binary(bytes),
                    Out::Words(words) => Message::Text(words),
                    Out::Close(code) => {
                        closing = Some(Instant::now());
                        Message::Close(Some(CloseFrame { code, reason: Utf8Bytes::default() }))
                    }
                };
                if !write(&mut socket, message, &mailbox.cut).await {
                    break;
                }
            }
            coming = read(&mut socket, closing) => match coming {
                Some(Ok(Message::Binary(bytes))) => {
                    if let (None, Some((room, key))) = (closing, &joined) {
                        // What cannot be read closes the connection.
                        let now = (together.now)();
                        if text::guarded(|| Together::take(room, *key, &bytes, now)).and_then(|taken| taken).is_err() {
                            mailbox.send(Out::Close(CLOSED.broken));
                        }
                    }
                }
                Some(Ok(Message::Text(words))) => {
                    if let Some((room, key)) = &joined
                        && let Some(member) = locked(&room.inner).members.iter_mut().find(|member| member.key == *key)
                    {
                        member.bye = words.as_str() == BYE;
                    }
                }
                // The browser closes. The answer to its close frame is written by the next read.
                Some(Ok(Message::Close(_))) => closing = closing.or_else(|| Some(Instant::now())),
                Some(Ok(_)) => {}
                Some(Err(error)) => {
                    // What `ws` does: it says why with a close frame, and ends the connection.
                    if let (None, Some(code)) = (closing, fault(error)) {
                        lingers = write(&mut socket, Message::Close(Some(CloseFrame { code, reason: Utf8Bytes::default() })), &mailbox.cut).await;
                    }
                    break;
                }
                None => break,
            },
        }
    }
    if let Some((room, key)) = joined {
        together.leave(&room, key);
    }
    // The rest of a message that was not read is still on its way. A connection that is
    // dropped now is reset, and the browser may never read why it was closed: it is given a
    // moment to read it. Nothing more is read from it.
    if lingers {
        tokio::select! {
            () = mailbox.cut.notified() => {}
            () = tokio::time::sleep(LINGER) => {}
        }
    }
    drop(socket);
}

fn edit_schema() -> crate::input::Schema {
    object([
        ("action", one_of(["write", "delete"])),
        ("path", string()),
        ("new_path", string().optional()),
        ("content", string().optional()),
        ("base_revision", int().nullable().optional()),
    ])
}

/// `POST /api/together/save`: the text that several people write, as the server has it, saved
/// under the name of who saves.
async fn save(State(state): State<AppState>, view: View, input: Input) -> Result<Response> {
    let input: Save = input.read(&object([
        ("path", string()),
        ("message", string().max(2000)),
        ("publish", boolean()),
        ("vector", string().max(200_000)),
        ("base", int().optional()),
        ("edits", array(edit_schema()).max(50).default(json!([]))),
    ]))?;
    Ok(reply::json(&of(&state).save(&state, &view, input).await?))
}

/// Tell the open sessions that a document changed outside them: `together.changed` of the
/// TypeScript, which the wiki calls after each change.
///
/// # Errors
/// When the database does not answer.
pub async fn changed(state: &AppState, change: i32, what: Change) -> Result<()> {
    of(state).changed(state, change, what).await
}

/// End every session, when the server stops: `together.close` of the TypeScript.
pub fn close(state: &AppState) {
    of(state).close();
}

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new().route("/api/together", get(connect)).route("/api/together/save", post(save))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_query_of_an_address_as_the_browser_writes_it() {
        assert_eq!(search(Some("path=a+b.md&path=c.md&seed=7"), "path").as_deref(), Some("a b.md"));
        assert_eq!(search(Some("path=guides%2Fa%C3%A7%C3%A3o.md&seed=%2041"), "seed").as_deref(), Some(" 41"));
        assert_eq!(search(Some("seed"), "seed").as_deref(), Some(""));
        assert_eq!(search(Some("p%61th=x%ZZ%FF"), "path").as_deref(), Some("x%ZZ\u{fffd}"));
        assert_eq!(search(Some("a=1&&b=2"), "seed"), None);
        assert_eq!(search(None, "seed"), None);
    }

    #[test]
    fn finds_the_cookie_of_the_session_as_the_typescript_does() {
        assert_eq!(kept("lonely_wiki=abc"), Some("abc"));
        assert_eq!(kept("other=1; lonely_wiki=abc; more=2"), Some("abc"));
        assert_eq!(kept("other=1;\t lonely_wiki=a%20b"), Some("a%20b"));
        // A cookie whose name only ends so is not it, and an empty one is passed over.
        assert_eq!(kept("not_lonely_wiki=abc"), None);
        assert_eq!(kept("lonely_wiki=; lonely_wiki=later"), Some("later"));
        assert_eq!(kept("lonely_wiki =abc"), None);
        assert_eq!(kept(""), None);
    }

    #[test]
    fn reads_the_host_of_an_origin_as_the_browser_does() {
        assert_eq!(host_of("http://Wiki.Test"), "wiki.test");
        assert_eq!(host_of("http://wiki.test:80"), "wiki.test");
        assert_eq!(host_of("https://wiki.test:8443/x"), "wiki.test:8443");
        assert_eq!(host_of("http://[::1]:4780"), "[::1]:4780");
        assert_eq!(host_of("null"), "");
        assert_eq!(host_of(""), "");
    }

    #[test]
    fn closes_one_connection_when_the_document_panics() {
        // What `serve` does with a message: a panic inside it is an error of that message.
        let outcome = text::guarded(|| -> std::result::Result<(), Broken> { panic!("the document did not hold") }).and_then(|taken| taken);
        assert_eq!(outcome, Err(Broken("The document did not take the bytes")));
        // The lock of a session that a panic went through is still taken.
        let kept = Arc::new(Mutex::new(7));
        let held = Arc::clone(&kept);
        let _ = std::thread::spawn(move || {
            let _guard = held.lock();
            panic!("inside the lock");
        })
        .join();
        assert!(kept.is_poisoned());
        assert_eq!(*locked(&kept), 7);
    }
}
