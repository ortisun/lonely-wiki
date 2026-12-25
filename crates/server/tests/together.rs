//! Several people write one text at the same time: `apps/server/test/together.test.ts`, test
//! for test, with a real WebSocket to the application on a port of this machine, since what
//! matters is what crosses the connection. A [`Peer`] is one browser: a document of `yrs` of
//! its own, which the connection keeps the same as the others'.
//!
//! After the thirteen tests of the TypeScript come the ones that it does not have: each
//! refusal and each limit, the times of the sessions on a clock that the test moves, what was
//! found when `yrs` took the place of `yjs` (the offsets, the cursors, a save while updates
//! wait, a panic of the library), and the bytes of `fixtures/server/together.json`, which
//! `apps/server/test/fixtures.test.ts` writes with the `yjs` of the wiki.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures_util::{SinkExt as _, StreamExt as _};
use kit::{Answer, Kit};
use lonely_wiki_core::js::{encode_uri_component, number};
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::passwords;
use lonely_wiki_server::principals::{Kind, Role};
use lonely_wiki_server::together::awareness::{Awareness, entries};
use lonely_wiki_server::together::json::{parse, stringify};
use lonely_wiki_server::together::text::{apply, clocks, diff, doc, rewrite, seeded, settle, state, string, text, vector, waits};
use lonely_wiki_server::together::wire::{Reader, awareness_frame, put_buffer, put_uint, sync_frame};
use lonely_wiki_server::together::{self, CLOSED, COLORS, MOST_BYTES, MOST_PEOPLE, MOST_WAITING, Options, Session, Together};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
use tokio_tungstenite::tungstenite::{Error as Wire, Message};
use yrs::{Doc, Text as _, Transact as _};

const PAGE: &str = "# Clearing\n\nThe bank sends the files at night.\n\nThe shop is paid the next day.\n";
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

// ---------------------------------------------------------------------------------------------
// A wiki that answers on a port, and the people of the tests

struct World {
    kit: Kit,
    /// `127.0.0.1:<port>`, which is the header `Host` of a browser.
    host: String,
    tokens: HashMap<&'static str, String>,
}

/// The times of the tests of the TypeScript: a session ends at once with its last person, and
/// a save waits a tenth of a second.
const QUICK: Options = Options { grace: 0, wait: 100, recheck: 60_000 };

impl World {
    async fn new() -> Self {
        Self::with(QUICK).await
    }

    async fn with(options: Options) -> Self {
        let kit = Kit::new().await;
        let world = Self::serving(kit).await;
        world.sessions(options);
        world
    }

    /// The application of a kit on a port, with the people of `together.test.ts` and its page.
    async fn serving(kit: Kit) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let app = kit.app.clone();
        tokio::spawn(async move { axum::serve(listener, app).await });
        let mut tokens = HashMap::new();
        for (name, role) in
            [("Ana", Role::Owner), ("Eva", Role::Editor), ("Bia", Role::Editor), ("Caio", Role::Proposer), ("Rui", Role::Reader)]
        {
            tokens.insert(name, kit.create(name, Kind::Person, role, None).await.1);
        }
        tokens.insert("Bot", kit.create("Bot", Kind::Agent, Role::Proposer, None).await.1);
        let world = Self { kit, host, tokens };
        assert_eq!(world.publish("Ana", "Clearing.md", PAGE, None).await.status, 200);
        world
    }

    /// Sessions with these times, on the clock that the test moves: `new Together(wiki,
    /// principals, options)` of the TypeScript.
    fn sessions(&self, options: Options) {
        let now = Arc::clone(&self.kit.now);
        self.kit.state.put(Together::new(options, Arc::new(move || now.load(Ordering::SeqCst))));
    }

    fn together(&self) -> Arc<Together> {
        together::of(&self.kit.state)
    }

    /// Move the clock, and run what is due then.
    async fn later(&self, milliseconds: i64) {
        self.kit.later(milliseconds);
        self.together().tick(&self.kit.state).await;
    }

    fn token(&self, who: &str) -> &str {
        self.tokens.get(who).map_or("", String::as_str)
    }

    async fn ask(&self, who: &str, path: &str, body: Option<Value>) -> Answer {
        self.kit.bearer(self.token(who), path, body).await
    }

    /// The document as it is published: what `/api/document` answers Ana, as in the TypeScript.
    async fn read(&self, path: &str) -> Value {
        let answer = self.ask("Ana", &format!("/api/document?path={}", encode_uri_component(path)), None).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer.json()
    }

    async fn revision(&self, path: &str) -> i64 {
        self.read(path).await["revision"].as_i64().unwrap()
    }

    async fn content(&self, path: &str) -> String {
        self.read(path).await["content"].as_str().unwrap().to_owned()
    }

    async fn publish(&self, who: &str, path: &str, content: &str, base: Option<i64>) -> Answer {
        let edits = json!([{ "action": "write", "path": path, "content": content, "base_revision": base }]);
        self.ask(who, "/api/changes", Some(json!({ "message": "x", "publish": true, "edits": edits }))).await
    }

    async fn save(&self, who: &str, body: Value) -> Answer {
        self.ask(who, "/api/together/save", Some(body)).await
    }

    fn peer(&self, who: &str, path: &str) -> Peer {
        Peer::open(self, who, path, Opening::default())
    }

    async fn ready(&self, who: &str, path: &str) -> Peer {
        self.peer(who, path).ready().await
    }

    /// What the server answers to bytes written on a connection by hand, up to the end of the
    /// headers.
    async fn raw(&self, request: &str) -> String {
        let mut stream = TcpStream::connect(&self.host).await.unwrap();
        stream.write_all(request.replace("{host}", &self.host).as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        let mut piece = [0_u8; 4096];
        while !answer.windows(4).any(|window| window == b"\r\n\r\n") {
            match tokio::time::timeout(Duration::from_secs(3), stream.read(&mut piece)).await {
                Ok(Ok(read)) if read > 0 => answer.extend_from_slice(&piece[..read]),
                _ => break,
            }
        }
        String::from_utf8_lossy(&answer).into_owned()
    }
}

async fn until(label: &str, what: impl Fn() -> bool) {
    for _ in 0..500 {
        if what() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("it did not happen: {label}");
}

/// Give the server time to do what the test says it does not do.
async fn a_moment() {
    tokio::time::sleep(Duration::from_millis(150)).await;
}

// ---------------------------------------------------------------------------------------------
// One browser in a session

/// How a browser opens its connection.
#[derive(Default)]
struct Opening {
    /// A document that the browser already has, when it comes back.
    doc: Option<Doc>,
    /// The `seed` of the address, as it is written there.
    seed: Option<String>,
    /// Another origin than the wiki, or none at all when it is empty.
    origin: Option<String>,
    /// A cookie in the place of the token.
    cookie: Option<String>,
    /// A browser that only says what the test tells it to: no greeting, no answer.
    silent: bool,
}

enum Order {
    Send(Message),
    /// Drop the connection without a goodbye.
    Terminate,
}

#[derive(Default)]
struct Seen {
    /// What the wiki said in words: who is here, which version the text goes on from.
    told: Vec<Value>,
    /// The messages in bytes, as they came.
    frames: Vec<Vec<u8>>,
    /// The cursors that the wiki shows: the client, its clock and its state.
    cursors: BTreeMap<String, (String, String)>,
    opened: bool,
    synced: bool,
    refused: Option<u16>,
    ended: Option<u16>,
}

struct Peer {
    doc: Doc,
    seen: Arc<Mutex<Seen>>,
    out: UnboundedSender<Order>,
    /// How many times this browser said where its cursor is.
    clock: AtomicU32,
}

static PEERS: AtomicU32 = AtomicU32::new(0);

fn random() -> u32 {
    let mut bytes = [0_u8; 4];
    getrandom::fill(&mut bytes).unwrap();
    u32::from_le_bytes(bytes).max(100_000)
}

impl Peer {
    fn open(world: &World, who: &str, path: &str, opening: Opening) -> Self {
        let own = opening.doc.clone().unwrap_or_else(|| doc(u64::from(random())));
        let seen = Arc::new(Mutex::new(Seen::default()));
        let (out, mut orders) = unbounded_channel::<Order>();
        // What the person writes goes to the wiki, and what came from the wiki does not go back.
        let remote = Arc::new(AtomicBool::new(false));
        let (watching, sending, from_wiki) = (Arc::clone(&seen), out.clone(), Arc::clone(&remote));
        let silent = opening.silent;
        own.observe_update_v1(format!("peer-{}", PEERS.fetch_add(1, Ordering::SeqCst)), move |_, event| {
            let open = {
                let seen = watching.lock().unwrap();
                seen.opened && seen.ended.is_none()
            };
            if open && !silent && !from_wiki.load(Ordering::SeqCst) {
                let _ = sending.send(Order::Send(Message::Binary(sync_frame(2, &event.update).into())));
            }
        })
        .unwrap();
        let seed = opening.seed.as_ref().map_or_else(String::new, |seed| format!("&seed={seed}"));
        let mut request =
            format!("ws://{}/api/together?path={}{seed}", world.host, encode_uri_component(path)).into_client_request().unwrap();
        let origin = opening.origin.clone().unwrap_or_else(|| format!("http://{}", world.host));
        if !origin.is_empty() {
            request.headers_mut().insert("origin", origin.parse().unwrap());
        }
        if let Some(cookie) = &opening.cookie {
            request.headers_mut().insert("cookie", cookie.parse().unwrap());
        } else if !world.token(who).is_empty() {
            request.headers_mut().insert("authorization", format!("Bearer {}", world.token(who)).parse().unwrap());
        }
        let (host, theirs, document) = (world.host.clone(), Arc::clone(&seen), own.clone());
        tokio::spawn(async move {
            let stream = TcpStream::connect(&host).await.unwrap();
            let socket = match tokio_tungstenite::client_async(request, stream).await {
                Ok((socket, _)) => socket,
                Err(error) => {
                    theirs.lock().unwrap().refused = Some(if let Wire::Http(response) = error { response.status().as_u16() } else { 0 });
                    return;
                }
            };
            let (mut sink, mut stream) = socket.split();
            theirs.lock().unwrap().opened = true;
            if !silent {
                let _ = sink.send(Message::Binary(sync_frame(0, &vector(&document)).into())).await;
            }
            loop {
                tokio::select! {
                    order = orders.recv() => match order {
                        Some(Order::Send(message)) => {
                            let _ = sink.send(message).await;
                        }
                        Some(Order::Terminate) | None => break,
                    },
                    message = stream.next() => match message {
                        Some(Ok(Message::Text(words))) => theirs.lock().unwrap().told.push(serde_json::from_str(words.as_str()).unwrap()),
                        Some(Ok(Message::Binary(bytes))) => {
                            theirs.lock().unwrap().frames.push(bytes.to_vec());
                            if silent {
                                continue;
                            }
                            remote.store(true, Ordering::SeqCst);
                            let answer = Self::take(&document, &theirs, &bytes);
                            remote.store(false, Ordering::SeqCst);
                            if let Some(answer) = answer {
                                let _ = sink.send(Message::Binary(answer.into())).await;
                            }
                        }
                        Some(Ok(Message::Close(frame))) => {
                            theirs.lock().unwrap().ended.get_or_insert(frame.map_or(1005, |frame| u16::from(frame.code)));
                        }
                        Some(Ok(_)) => {}
                        Some(Err(_)) | None => break,
                    },
                }
            }
            theirs.lock().unwrap().ended.get_or_insert(1006);
        });
        Self { doc: own, seen, out, clock: AtomicU32::new(0) }
    }

    /// One message of the wiki, as the browser reads it with `y-protocols`. Answers what the
    /// browser sends back.
    fn take(document: &Doc, seen: &Mutex<Seen>, bytes: &[u8]) -> Option<Vec<u8>> {
        let mut reader = Reader::new(bytes);
        let kind = reader.uint().unwrap();
        if kind == 0.0 {
            let step = reader.uint().unwrap();
            let payload = reader.buffer().unwrap();
            if step == 0.0 {
                return Some(sync_frame(1, &diff(document, payload).unwrap()));
            }
            apply(document, payload).unwrap();
            if step == 1.0 {
                seen.lock().unwrap().synced = true;
            }
        } else if kind == 1.0 {
            let read = entries(reader.buffer().unwrap(), |_| Ok(true)).unwrap().unwrap();
            let mut seen = seen.lock().unwrap();
            for entry in read {
                let shown = stringify(&entry.state);
                if shown == "null" {
                    seen.cursors.remove(&number(entry.client));
                } else {
                    seen.cursors.insert(number(entry.client), (number(entry.clock), shown));
                }
            }
        }
        None
    }

    async fn ready(self) -> Self {
        until("the session opened", || self.seen.lock().unwrap().synced && self.said("hello").is_some()).await;
        self
    }

    fn string(&self) -> String {
        string(&self.doc)
    }

    fn len(&self) -> u32 {
        text(&self.doc).len(&self.doc.transact())
    }

    fn insert(&self, at: u32, words: &str) {
        text(&self.doc).insert(&mut self.doc.transact_mut(), at, words);
    }

    fn append(&self, words: &str) {
        self.insert(self.len(), words);
    }

    fn delete(&self, at: u32, length: u32) {
        text(&self.doc).remove_range(&mut self.doc.transact_mut(), at, length);
    }

    /// The words that this browser has, as a save says them.
    fn vector(&self) -> String {
        STANDARD.encode(vector(&self.doc))
    }

    fn client(&self) -> f64 {
        #[allow(clippy::cast_precision_loss, reason = "a client of a test is 32 bits")]
        let client = self.doc.client_id().get() as f64;
        client
    }

    fn said(&self, kind: &str) -> Option<Value> {
        self.seen.lock().unwrap().told.iter().rev().find(|one| one["type"] == kind).cloned()
    }

    fn told(&self) -> Vec<Value> {
        self.seen.lock().unwrap().told.clone()
    }

    fn people(&self) -> Vec<Value> {
        self.said("people").and_then(|said| said["people"].as_array().cloned()).unwrap_or_default()
    }

    fn names(&self) -> Vec<String> {
        self.people().iter().map(|one| one["name"].as_str().unwrap().to_owned()).collect()
    }

    fn ended(&self) -> Option<u16> {
        self.seen.lock().unwrap().ended
    }

    fn refused(&self) -> Option<u16> {
        self.seen.lock().unwrap().refused
    }

    fn synced(&self) -> bool {
        self.seen.lock().unwrap().synced
    }

    fn frames(&self) -> Vec<Vec<u8>> {
        self.seen.lock().unwrap().frames.clone()
    }

    /// The states of the cursors that the wiki shows this browser, by client.
    fn cursors(&self) -> BTreeMap<String, (String, String)> {
        self.seen.lock().unwrap().cursors.clone()
    }

    /// Whether the wiki shows this browser a cursor under a name.
    fn sees(&self, name: &str) -> bool {
        self.cursors().values().any(|(_, shown)| serde_json::from_str::<Value>(shown).is_ok_and(|shown| shown["user"]["name"] == name))
    }

    fn bytes(&self, bytes: Vec<u8>) {
        let _ = self.out.send(Order::Send(Message::Binary(bytes.into())));
    }

    fn words(&self, words: &str) {
        let _ = self.out.send(Order::Send(Message::Text(words.into())));
    }

    /// Say where the cursor of some clients is, each with a clock and a state as text.
    fn cursor(&self, cursors: &[(f64, f64, &str)]) {
        let mut update = Vec::new();
        #[allow(clippy::cast_precision_loss, reason = "a few cursors")]
        put_uint(&mut update, cursors.len() as f64);
        for (client, clock, shown) in cursors {
            put_uint(&mut update, *client);
            put_uint(&mut update, *clock);
            put_buffer(&mut update, shown.as_bytes());
        }
        self.bytes(awareness_frame(&update));
    }

    /// Say who writes here, as the screen does for the cursor of each person.
    fn introduce(&self, name: &str) {
        let clock = self.clock.fetch_add(1, Ordering::SeqCst) + 1;
        self.cursor(&[(self.client(), f64::from(clock), &json!({ "user": { "name": name } }).to_string())]);
    }

    fn leave(&self) {
        let _ = self.out.send(Order::Send(Message::Close(None)));
    }

    fn terminate(&self) {
        let _ = self.out.send(Order::Terminate);
    }

    async fn gone(&self) -> u16 {
        until("the connection ended", || self.ended().is_some()).await;
        self.ended().unwrap()
    }
}

fn save_of(peer: &Peer, publish: bool) -> Value {
    json!({ "path": "Clearing.md", "message": "", "publish": publish, "vector": peer.vector() })
}

// ---------------------------------------------------------------------------------------------
// a text that several people write

#[tokio::test]
async fn is_the_same_for_all_of_them_whoever_writes_where() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let bia = world.ready("Bia", "clearing").await;
    let revision = world.revision("Clearing.md").await;
    assert_eq!(eva.string(), PAGE);
    assert_eq!(bia.string(), PAGE);
    let hello = eva.said("hello").unwrap();
    assert_eq!(hello, json!({ "type": "hello", "seed": revision, "base": revision, "name": "Eva", "path": "Clearing.md", "color": 0 }));
    until("both are listed", || eva.people().len() == 2).await;
    assert_eq!(eva.names(), ["Eva", "Bia"]);
    assert_eq!(bia.people(), json!([{ "name": "Eva", "color": 0 }, { "name": "Bia", "color": 1 }]).as_array().unwrap().clone());

    let at = u32::try_from(PAGE.find("The bank").unwrap()).unwrap();
    eva.insert(at, "Every day, ");
    bia.append("\nThe fee is taken first.\n");
    let whole = format!("{}\nThe fee is taken first.\n", PAGE.replace("The bank", "Every day, The bank"));
    until("both have both", || eva.string() == whole && bia.string() == whole).await;

    // Who leaves is no longer listed, and who arrives later gets the text as it is now.
    bia.leave();
    until("who left is not listed", || eva.people().len() == 1).await;
    let caio = world.ready("Caio", "Clearing.md").await;
    assert_eq!(caio.string(), whole);
}

#[tokio::test]
async fn opens_only_for_a_person_who_may_write_the_document_from_the_screens_of_the_wiki() {
    let world = World::new().await;
    world.publish("Ana", "People/Salaries.md", "# Salaries\n", None).await;
    world.publish("Ana", "card.png", PNG, None).await;
    world.ask("Ana", "/api/closed", Some(json!({ "folder": "people", "readers": [] }))).await;
    let elsewhere = |origin: &str| Opening { origin: Some(origin.to_owned()), ..Opening::default() };
    let tries = [
        ("nobody", world.peer("nobody", "Clearing.md"), 401),
        ("a reader", world.peer("Rui", "Clearing.md"), 403),
        ("an agent", world.peer("Bot", "Clearing.md"), 403),
        ("another site", Peer::open(&world, "Eva", "Clearing.md", elsewhere("https://evil.example")), 403),
        ("no origin", Peer::open(&world, "Eva", "Clearing.md", elsewhere("")), 403),
        ("a closed folder", world.peer("Eva", "People/Salaries.md"), 404),
        ("a document that is not there", world.peer("Eva", "Nothing.md"), 404),
        ("an image", world.peer("Eva", "card.png"), 400),
    ];
    for (label, peer, status) in &tries {
        until(label, || peer.refused().is_some() || peer.synced()).await;
        assert_eq!((*label, peer.refused()), (*label, Some(*status)));
    }
    // The owner reads the closed folder, and writes there.
    assert_eq!(world.ready("Ana", "People/Salaries.md").await.string(), "# Salaries\n");
}

#[tokio::test]
async fn shows_each_cursor_under_the_name_of_who_signed_in_and_no_other() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let bia = world.ready("Bia", "Clearing.md").await;
    eva.introduce("Eva");
    until("the cursor of Eva is shown", || bia.sees("Eva")).await;
    bia.introduce("Ana");
    assert_eq!(bia.gone().await, 4403, "the one who lied is put out");
    assert_eq!(bia.said("ended"), Some(json!({ "type": "ended", "reason": "name" })));
    assert!(!eva.sees("Ana"));
}

#[tokio::test]
async fn ends_for_someone_who_may_no_longer_read_the_document() {
    let world = World::new().await;
    world.publish("Ana", "People/Salaries.md", "# Salaries\n", None).await;
    let eva = world.ready("Eva", "People/Salaries.md").await;
    let ana = world.ready("Ana", "People/Salaries.md").await;
    world.ask("Ana", "/api/closed", Some(json!({ "folder": "people", "readers": [] }))).await;
    world.together().recheck(&world.kit.state).await.unwrap();
    assert_eq!(eva.gone().await, 4403);
    assert_eq!(eva.said("ended"), Some(json!({ "type": "ended", "reason": "access" })));
    assert_eq!(ana.ended(), None);
}

// ---------------------------------------------------------------------------------------------
// saving what several people wrote

#[tokio::test]
async fn publishes_the_text_of_the_session_under_the_name_of_who_saved_and_everyone_goes_on_from_it() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let bia = world.ready("Bia", "Clearing.md").await;
    let first = world.revision("Clearing.md").await;
    eva.append("Eva adds this.\n");
    until("Bia has the words of Eva", || bia.string().ends_with("Eva adds this.\n")).await;
    bia.append("Bia adds that.\n");

    let saved = world.save("Bia", json!({ "path": "Clearing.md", "message": "Two of us", "publish": true, "vector": bia.vector() })).await;
    assert_eq!(saved.status, 200, "{}", saved.text());
    assert_eq!((saved.json()["status"].clone(), saved.json()["merged"].clone()), (json!("published"), json!([])));
    let now = world.read("Clearing.md").await;
    assert_eq!(
        (now["content"].as_str().unwrap(), now["author"].as_str().unwrap()),
        (format!("{PAGE}Eva adds this.\nBia adds that.\n").as_str(), "Bia")
    );
    assert_ne!(now["revision"], first);
    until("both are told the new base", || eva.said("base").is_some() && bia.said("base").is_some()).await;
    assert_eq!(eva.said("base"), Some(json!({ "type": "base", "revision": now["revision"], "by": "Bia" })));

    // Eva goes on, and saves over the version of Bia without anything to join.
    eva.append("And Eva goes on.\n");
    let again = world.save("Eva", save_of(&eva, true)).await;
    assert_eq!(again.status, 200, "{}", again.text());
    assert_eq!((again.json()["status"].clone(), again.json()["merged"].clone()), (json!("published"), json!([])));
    assert_eq!(world.content("Clearing.md").await, format!("{PAGE}Eva adds this.\nBia adds that.\nAnd Eva goes on.\n"));
    let history = world.ask("Ana", "/api/history?path=Clearing.md", None).await.json();
    let last: Vec<(&str, &str)> =
        history.as_array().unwrap().iter().take(2).map(|one| (one["author"].as_str().unwrap(), one["message"].as_str().unwrap())).collect();
    assert_eq!(last, [("Eva", "Edit Clearing.md"), ("Bia", "Two of us")]);
    // A save of the session is not a version from outside it, whenever the wiki tells of it.
    a_moment().await;
    assert_eq!((eva.said("outside"), bia.said("outside")), (None, None));
}

#[tokio::test]
async fn waits_for_the_last_words_of_who_saves_and_refuses_when_they_do_not_arrive() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    // Words that the wiki never got: the vector says one more than the connection carried.
    let ahead = doc(u64::from(random()));
    apply(&ahead, &state(&eva.doc)).unwrap();
    text(&ahead).insert(&mut ahead.transact_mut(), 0, "Never sent. ");
    let refused = world
        .save("Eva", json!({ "path": "Clearing.md", "message": "", "publish": true, "vector": STANDARD.encode(vector(&ahead)) }))
        .await;
    assert_eq!(refused.status, 409);
    assert_eq!(refused.error(), "The wiki did not get the last words you wrote. Wait a moment and save again.");
    assert_eq!(world.content("Clearing.md").await, PAGE);
    // Someone who is not in the session saves nothing through it.
    let other = world.save("Bia", save_of(&eva, true)).await;
    assert_eq!(other.status, 409);
    assert_eq!(other.error(), "You are not writing this document with others now. Open it to edit again, and save from there.");
}

#[tokio::test]
async fn joins_a_version_that_someone_published_outside_the_session_and_shows_it_to_everyone() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let bia = world.ready("Bia", "Clearing.md").await;
    let revision = world.revision("Clearing.md").await;
    eva.append("Written together.\n");
    // Caio, alone in another window, proposes a change of the first paragraph, and Ana approves it.
    let outside = PAGE.replace("at night", "at two in the morning");
    let edits = json!([{ "action": "write", "path": "Clearing.md", "content": outside, "base_revision": revision }]);
    let proposed = world.ask("Caio", "/api/changes", Some(json!({ "message": "The hour", "publish": false, "edits": edits }))).await;
    assert_eq!(world.ask("Ana", &format!("/api/changes/{}/approve", proposed.json()["id"]), Some(json!({ "note": "" }))).await.status, 200);
    until("the session is told of the version from outside", || bia.said("outside").is_some()).await;
    let published = world.revision("Clearing.md").await;
    assert_eq!(bia.said("outside"), Some(json!({ "type": "outside", "revision": published, "by": "Caio" })));
    assert_eq!(eva.said("base"), None);

    until("Bia has the words of Eva", || bia.string().ends_with("Written together.\n")).await;
    let saved = world.save("Bia", save_of(&bia, true)).await;
    assert_eq!(saved.status, 200, "{}", saved.text());
    assert_eq!(saved.json()["merged"], json!(["Clearing.md"]));
    let joined = format!("{outside}Written together.\n");
    assert_eq!(world.content("Clearing.md").await, joined);
    until("the text of the session has the other version too", || eva.string() == joined && bia.string() == joined).await;
    assert_eq!(eva.said("base").unwrap()["revision"], world.revision("Clearing.md").await);
}

#[tokio::test]
async fn refuses_when_the_two_versions_change_the_same_place_until_someone_says_that_the_text_has_both() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let revision = world.revision("Clearing.md").await;
    let at = u32::try_from(PAGE.find("at night").unwrap()).unwrap();
    eva.delete(at, 8);
    eva.insert(at, "at dawn");
    let other = PAGE.replace("at night", "at two in the morning");
    assert_eq!(world.publish("Caio", "Clearing.md", &other, Some(revision)).await.status, 403);
    assert_eq!(world.publish("Bia", "Clearing.md", &other, Some(revision)).await.status, 200);
    let refused = world.save("Eva", save_of(&eva, true)).await;
    assert_eq!(refused.status, 422);
    let now = world.revision("Clearing.md").await;
    assert_eq!(
        (refused.json()["details"][0]["path"].clone(), refused.json()["details"][0]["conflict"].clone()),
        (json!("Clearing.md"), json!(now))
    );
    let over =
        world.save("Eva", json!({ "path": "Clearing.md", "message": "", "publish": true, "vector": eva.vector(), "base": now })).await;
    assert_eq!(over.status, 200, "{}", over.text());
    assert_eq!(world.content("Clearing.md").await, PAGE.replace("at night", "at dawn"));
}

#[tokio::test]
async fn proposes_the_text_for_someone_who_does_not_publish_and_the_session_goes_on_from_the_same_version() {
    let world = World::new().await;
    let caio = world.ready("Caio", "Clearing.md").await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let revision = world.revision("Clearing.md").await;
    caio.append("Caio proposes this.\n");
    assert_eq!(world.save("Caio", save_of(&caio, true)).await.status, 403);
    let proposed = world.save("Caio", save_of(&caio, false)).await;
    assert_eq!(proposed.json()["status"], "proposed");
    assert_eq!(world.revision("Clearing.md").await, revision);
    until("the session is told of the proposal", || eva.said("proposed").is_some()).await;
    assert_eq!(eva.said("proposed"), Some(json!({ "type": "proposed", "by": "Caio", "change": proposed.json()["id"] })));
    assert_eq!(eva.said("base"), None);
}

#[tokio::test]
async fn carries_the_files_of_the_page_in_the_same_change() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    eva.append("\n![[card.png]]\n");
    let card = json!({ "action": "write", "path": "card.png", "content": PNG, "base_revision": null });
    let page = json!({ "action": "write", "path": "Clearing.md", "content": "not this", "base_revision": null });
    let saved = world
        .save("Eva", json!({ "path": "Clearing.md", "message": "", "publish": true, "vector": eva.vector(), "edits": [card, page] }))
        .await;
    assert_eq!(saved.status, 400, "{}", saved.text());
    assert_eq!(saved.error(), "The text of the session is what is saved. The other edits of the change are its files.");
    let again =
        world.save("Eva", json!({ "path": "Clearing.md", "message": "", "publish": true, "vector": eva.vector(), "edits": [card] })).await;
    assert_eq!(again.status, 200, "{}", again.text());
    assert_eq!(world.read("card.png").await["kind"], "image");
    assert_eq!(world.content("Clearing.md").await, format!("{PAGE}\n![[card.png]]\n"));
}

// ---------------------------------------------------------------------------------------------
// coming back to a session

#[tokio::test]
async fn joins_what_was_written_without_a_connection_and_never_writes_the_page_twice() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let revision = world.revision("Clearing.md").await;
    eva.leave();
    eva.gone().await;
    // The session ended with its last person. Eva goes on writing, and returns with her text.
    eva.append("Written on the train.\n");
    let coming = Opening { doc: Some(eva.doc.clone()), seed: Some(revision.to_string()), ..Opening::default() };
    let back = Peer::open(&world, "Eva", "Clearing.md", coming).ready().await;
    let bia = world.ready("Bia", "Clearing.md").await;
    assert_eq!(back.string(), format!("{PAGE}Written on the train.\n"));
    until("the others get what was written away", || bia.string() == format!("{PAGE}Written on the train.\n")).await;
}

#[tokio::test]
async fn keeps_the_text_a_moment_for_a_connection_that_dropped_and_ends_at_once_when_the_last_person_leaves_on_purpose() {
    let world = World::new().await;
    world.together().close();
    world.sessions(Options { grace: 60_000, ..Options::default() });
    let patient = world.together();
    let eva = world.ready("Eva", "Clearing.md").await;
    eva.append("Not saved yet.\n");
    until("the session is open", || patient.sessions().len() == 1).await;
    eva.terminate();
    eva.gone().await;
    until("the session has nobody", || patient.sessions().iter().all(|session| session.people == 0)).await;
    // The connection dropped: someone who opens the editor now finds the words.
    let bia = world.ready("Bia", "Clearing.md").await;
    assert_eq!(bia.string(), format!("{PAGE}Not saved yet.\n"));
    bia.words(r#"{"type":"bye"}"#);
    bia.leave();
    until("the session ended with who left", || patient.sessions().is_empty()).await;
    assert_eq!(world.ready("Caio", "Clearing.md").await.string(), PAGE);
}

#[tokio::test]
async fn says_so_when_the_others_saved_and_left_meanwhile_and_keeps_out_a_text_that_starts_elsewhere() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let bia = world.ready("Bia", "Clearing.md").await;
    let revision = world.revision("Clearing.md").await;
    eva.leave();
    eva.gone().await;
    bia.append("Bia saves this.\n");
    assert_eq!(world.save("Bia", save_of(&bia, true)).await.status, 200);
    bia.leave();
    bia.gone().await;
    until("the session ended", || world.together().sessions().is_empty()).await;
    // A new session starts from the version of Bia. The text of Eva starts from the one before.
    eva.insert(0, "Eva, away. ");
    let back = Peer::open(
        &world,
        "Eva",
        "Clearing.md",
        Opening { doc: Some(eva.doc.clone()), seed: Some(revision.to_string()), ..Opening::default() },
    );
    assert_eq!(back.gone().await, 4409);
    assert_eq!(back.said("ended"), Some(json!({ "type": "ended", "base": world.revision("Clearing.md").await })));
    let fresh = world.ready("Caio", "Clearing.md").await;
    assert_eq!(fresh.string(), format!("{PAGE}Bia saves this.\n"));
}

// ---------------------------------------------------------------------------------------------
// who may open a session, in the words of a refusal

/// The head of a request that asks for a WebSocket, as a browser writes it.
fn handshake(path: &str, more: &str) -> String {
    format!(
        "GET {path} HTTP/1.1\r\nHost: {{host}}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n{more}\r\n"
    )
}

#[tokio::test]
async fn refuses_a_connection_with_a_status_and_no_words() {
    let world = World::new().await;
    world.publish("Ana", "Old.md", "# Old\n", None).await;
    let old = world.revision("Old.md").await;
    let deleted = json!([{ "action": "delete", "path": "Old.md", "base_revision": old }]);
    assert_eq!(world.ask("Ana", "/api/changes", Some(json!({ "message": "x", "publish": true, "edits": deleted }))).await.status, 200);
    world.publish("Ana", "card.png", PNG, None).await;
    let origin = format!("Origin: http://{}\r\n", world.host);
    let signed = |who: &str| format!("{origin}Authorization: Bearer {}\r\n", world.token(who));
    let tries = [
        (
            "another site",
            "/api/together?path=Clearing.md",
            format!("Origin: https://evil.example\r\nAuthorization: Bearer {}\r\n", world.token("Eva")),
            403,
        ),
        (
            "an origin that is not an address",
            "/api/together?path=Clearing.md",
            format!("Origin: null\r\nAuthorization: Bearer {}\r\n", world.token("Eva")),
            403,
        ),
        (
            "the same name in another case",
            "/api/together?path=Clearing.md",
            format!("Origin: HTTP://{}\r\nAuthorization: Bearer {}\r\n", world.host.replace("127.0.0.1", "LOCALHOST"), world.token("Eva")),
            403,
        ),
        ("an agent", "/api/together?path=Clearing.md", signed("Bot"), 403),
        ("a reader", "/api/together?path=Clearing.md", signed("Rui"), 403),
        ("no path", "/api/together", signed("Eva"), 404),
        ("a document that is not there", "/api/together?path=Nothing.md", signed("Eva"), 404),
        ("a document that was deleted", "/api/together?path=Old.md", signed("Eva"), 404),
        ("an image", "/api/together?path=card.png", signed("Eva"), 400),
    ];
    for (label, path, more, status) in tries {
        let answer = world.raw(&handshake(path, &more)).await;
        assert!(answer.starts_with(&format!("HTTP/1.1 {status} Refused\r\n")), "{label}: {answer}");
        let head = answer.to_lowercase();
        assert!(head.contains("\r\nconnection: close\r\n") && head.contains("\r\ncontent-length: 0\r\n"), "{label}: {answer}");
        assert!(answer.ends_with("\r\n\r\n"), "{label} has no words: {answer}");
    }
    // Nobody signed in. The Node server looks at the origin first and answers 403 here. The
    // guard of this server stands before every address under `/api/`, and answers as it does
    // elsewhere, until `auth::OPEN` names this address.
    let nobody = world.raw(&handshake("/api/together?path=Clearing.md", "Origin: https://evil.example\r\n")).await;
    assert!(nobody.starts_with("HTTP/1.1 401 ") || nobody.starts_with("HTTP/1.1 403 Refused\r\n"), "{nobody}");
    // A cookie that is not written as an address writes it makes `decodeURIComponent` throw
    // in the Node server, which answers 500. The guard reads it as no session.
    let cookie = world.raw(&handshake("/api/together?path=Clearing.md", &format!("{origin}Cookie: lonely_wiki=%E0%A4%A\r\n"))).await;
    assert!(cookie.starts_with("HTTP/1.1 401 ") || cookie.starts_with("HTTP/1.1 500 Refused\r\n"), "{cookie}");
    assert!(world.together().sessions().is_empty());
}

#[tokio::test]
async fn answers_a_request_that_asks_for_no_websocket_as_an_address_that_the_api_does_not_have() {
    let world = World::new().await;
    let plain = world.ask("Eva", "/api/together?path=Clearing.md", None).await;
    assert_eq!((plain.status, plain.error().as_str()), (404, "There is no such address in the API."));
    let nobody = world.ask("nobody", "/api/together?path=Clearing.md", None).await;
    assert_eq!((nobody.status, nobody.error().as_str()), (401, "Sign in first."));
    let written = world.ask("Eva", "/api/together", Some(json!({}))).await;
    assert_eq!((written.status, written.error().as_str()), (404, "There is no such address in the API."));
    // The same over the connection of a browser.
    let answer = world
        .raw(&format!(
            "GET /api/together?path=Clearing.md HTTP/1.1\r\nHost: {{host}}\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n",
            world.token("Eva")
        ))
        .await;
    assert!(answer.starts_with("HTTP/1.1 404 Not Found\r\n"), "{answer}");
}

#[tokio::test]
async fn opens_for_the_cookie_of_a_session_as_for_a_token() {
    let world = World::new().await;
    let cookie = |text: String| Opening { cookie: Some(text), ..Opening::default() };
    let alone = Peer::open(&world, "", "Clearing.md", cookie(format!("lonely_wiki={}", world.token("Eva")))).ready().await;
    assert_eq!(alone.said("hello").unwrap()["name"], "Eva");
    let among =
        Peer::open(&world, "", "Clearing.md", cookie(format!("theme=dark; lonely_wiki={}; other=1", world.token("Bia")))).ready().await;
    assert_eq!(among.said("hello").unwrap()["name"], "Bia");
    // A cookie whose name only ends as the one of the session is not it.
    let other = Peer::open(&world, "", "Clearing.md", cookie(format!("not_lonely_wiki={}", world.token("Eva"))));
    until("the connection is refused", || other.refused().is_some()).await;
    assert_eq!(other.refused(), Some(401));
}

#[tokio::test]
async fn reads_the_seed_of_the_address_as_javascript_reads_a_number() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let revision = world.revision("Clearing.md").await;
    let with = |seed: String| Peer::open(&world, "Bia", "Clearing.md", Opening { seed: Some(seed), ..Opening::default() });
    // `Number(" 7 ")`, `Number("0x7")`, `Number("7.0")` and `Number("7e0")` are all 7.
    for seed in [
        format!("{revision}"),
        format!("%20{revision}%20"),
        format!("0x{revision:x}"),
        format!("{revision}.0"),
        format!("{revision}e0"),
        format!("+{revision}").replace('+', "%2B"),
    ] {
        let peer = with(seed.clone()).ready().await;
        assert_eq!(peer.said("hello").unwrap()["seed"], revision, "{seed}");
        peer.leave();
        peer.gone().await;
    }
    // The empty text is 0, and what is no number is no revision.
    for seed in
        [String::new(), "abc".to_owned(), format!("{}", revision + 1), format!("{revision}px"), "NaN".to_owned(), "Infinity".to_owned()]
    {
        let peer = with(seed.clone());
        assert_eq!(peer.gone().await, CLOSED.ended, "{seed:?}");
        assert_eq!(peer.told(), [json!({ "type": "ended", "base": revision })], "{seed:?}");
    }
    assert_eq!(eva.ended(), None);
    assert_eq!(world.together().sessions(), [Session { document: 1, people: 1 }]);
}

// ---------------------------------------------------------------------------------------------
// the limits of a session

#[tokio::test]
async fn takes_twenty_connections_and_tells_the_next_that_the_session_is_full() {
    let world = World::new().await;
    let mut peers = Vec::new();
    for at in 0..MOST_PEOPLE {
        peers.push(world.ready(["Eva", "Bia", "Ana", "Caio"][at % 4], "Clearing.md").await);
    }
    // Six colors, each taken once, and then the number of people decides.
    let colors: Vec<u64> = peers.iter().map(|peer| peer.said("hello").unwrap()["color"].as_u64().unwrap()).collect();
    let expected: Vec<u64> = (0..MOST_PEOPLE).map(|at| (at % COLORS) as u64).collect();
    assert_eq!(colors, expected);
    until("everyone is listed", || peers[0].people().len() == MOST_PEOPLE).await;
    let late = world.peer("Bia", "Clearing.md");
    assert_eq!(late.gone().await, CLOSED.full);
    assert_eq!(late.told(), [json!({ "type": "full" })]);
    assert!(late.frames().is_empty());
    assert_eq!(world.together().sessions(), [Session { document: 1, people: MOST_PEOPLE }]);
    // Someone leaves, and there is room for one more. Every color is still taken, so the
    // number of people decides again.
    peers[2].leave();
    peers[2].gone().await;
    until("who left is not listed", || peers[0].people().len() == MOST_PEOPLE - 1).await;
    assert_eq!(world.ready("Bia", "Clearing.md").await.said("hello").unwrap()["color"], (MOST_PEOPLE - 1) % COLORS);
}

#[tokio::test]
async fn gives_the_first_color_that_nobody_in_the_session_has() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let bia = world.ready("Bia", "Clearing.md").await;
    let caio = world.ready("Caio", "Clearing.md").await;
    assert_eq!(
        caio.people(),
        json!([{ "name": "Eva", "color": 0 }, { "name": "Bia", "color": 1 }, { "name": "Caio", "color": 2 }]).as_array().unwrap().clone()
    );
    bia.leave();
    until("who left is not listed", || eva.names() == ["Eva", "Caio"]).await;
    let ana = world.ready("Ana", "Clearing.md").await;
    assert_eq!(
        ana.people(),
        json!([{ "name": "Eva", "color": 0 }, { "name": "Caio", "color": 2 }, { "name": "Ana", "color": 1 }]).as_array().unwrap().clone()
    );
    // The same person twice is two connections, each with its color.
    assert_eq!(world.ready("Eva", "Clearing.md").await.said("hello").unwrap()["color"], 3);
}

#[tokio::test]
async fn takes_a_message_of_two_mebibytes_and_closes_for_one_byte_more() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let bia = world.ready("Bia", "Clearing.md").await;
    // A kind that is neither the text nor the cursors is passed over.
    let mut most = vec![0_u8; MOST_BYTES];
    most[0] = 7;
    eva.bytes(most);
    eva.append("Still here.\n");
    until("the connection goes on", || bia.string().ends_with("Still here.\n")).await;
    assert_eq!(eva.ended(), None);
    let mut more = vec![0_u8; MOST_BYTES + 1];
    more[0] = 7;
    eva.bytes(more);
    assert_eq!(eva.gone().await, 1009);
    until("who was cut is not listed", || bia.names() == ["Bia"]).await;
    // The same for words.
    bia.words(&"x".repeat(MOST_BYTES + 1));
    assert_eq!(bia.gone().await, 1009);
    until("the session ended", || world.together().sessions().is_empty()).await;
}

#[tokio::test]
async fn drops_a_connection_that_does_not_read_what_waits_for_it() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    // A connection that asks for the session, and then reads nothing of what it is sent.
    let mut deaf = TcpStream::connect(&world.host).await.unwrap();
    let asked = handshake(
        "/api/together?path=Clearing.md",
        &format!("Origin: http://{}\r\nAuthorization: Bearer {}\r\n", world.host, world.token("Bia")),
    );
    deaf.write_all(asked.replace("{host}", &world.host).as_bytes()).await.unwrap();
    until("the connection is in the session", || world.together().sessions() == [Session { document: 1, people: 2 }]).await;
    // Eva shows a cursor as large as a message may be, again and again. Each is sent to both.
    let shown = format!(r#"{{"user":{{"name":"Eva"}},"pad":"{}"}}"#, "x".repeat(MOST_BYTES - 64));
    // She reads each one back before she sends the next, as a browser reads while it writes.
    for clock in 1..=u32::try_from(MOST_WAITING / MOST_BYTES + 8).unwrap() {
        if world.together().sessions() == [Session { document: 1, people: 1 }] {
            break;
        }
        eva.cursor(&[(eva.client(), f64::from(clock), &shown)]);
        until("the cursor comes back to who shows it", || {
            eva.cursors().get(&number(eva.client())).is_some_and(|(at, _)| *at == clock.to_string())
        })
        .await;
    }
    assert_eq!(world.together().sessions(), [Session { document: 1, people: 1 }], "the connection that reads nothing is dropped");
    // Who reads is still served, and so is who arrives.
    assert_eq!(eva.ended(), None);
    until("the others are told who is here", || eva.names() == ["Eva"]).await;
    eva.append("Eva goes on.\n");
    let caio = world.ready("Caio", "Clearing.md").await;
    until("who arrives gets the text", || caio.string() == format!("{PAGE}Eva goes on.\n")).await;
    // The connection was dropped, not closed with words: what it never read ends.
    let mut rest = Vec::new();
    let ended = tokio::time::timeout(Duration::from_secs(20), deaf.read_to_end(&mut rest)).await;
    assert!(ended.is_ok(), "the connection ends");
    assert!(rest.len() < MOST_WAITING, "{} bytes were still sent", rest.len());
}

#[tokio::test]
async fn closes_a_connection_that_sends_what_is_not_of_the_protocol() {
    let world = World::new().await;
    let watcher = world.ready("Ana", "Clearing.md").await;
    let cursor = |shown: &str| {
        let mut update = vec![1, 111, 1];
        put_buffer(&mut update, shown.as_bytes());
        awareness_frame(&update)
    };
    // A number that `lib0` reads as `Infinity`, which it never finishes writing back.
    let mut endless = vec![1];
    endless.extend(std::iter::repeat_n(0x80, 147));
    endless.extend([1, 1, 2, b'{', b'}']);
    let broken: Vec<(&str, Vec<u8>)> = vec![
        ("no byte at all", vec![]),
        ("a kind that is cut", vec![0x80]),
        ("the text, and no step", vec![0]),
        ("a step that is not one", vec![0, 3]),
        ("a state vector that is cut", vec![0, 0, 2, 5, 1]),
        ("a state vector shorter than it says", vec![0, 0, 5, 1]),
        ("cursors that are cut", vec![1, 2, 1, 5]),
        ("a cursor that is not JSON", cursor("{not json")),
        ("a cursor nested deeper than any is", cursor(&format!("{}{}", "[".repeat(5000), "]".repeat(5000)))),
        ("a cursor whose user is null", cursor(r#"{"user":null}"#)),
        ("a cursor under a client that is never written", awareness_frame(&endless)),
    ];
    for (label, bytes) in broken {
        let peer = world.ready("Eva", "Clearing.md").await;
        peer.bytes(bytes);
        assert_eq!(peer.gone().await, CLOSED.broken, "{label}");
        assert!(peer.said("ended").is_none(), "{label}");
    }
    // What `y-protocols` catches, and what is no message of it, leaves the connection open.
    let passed: Vec<(&str, Vec<u8>)> = vec![
        ("an update that is not one", vec![0, 2, 3, 9, 9, 9]),
        ("an update shorter than it says", vec![0, 2, 9, 1]),
        ("a second step that is not an update", vec![0, 1, 2, 255, 255]),
        ("another kind", vec![7, 1, 2]),
        ("cursors of nobody", vec![1, 1, 0]),
    ];
    let peer = world.ready("Eva", "Clearing.md").await;
    for (label, bytes) in passed {
        peer.bytes(bytes);
        peer.append("+");
        let expected = peer.string();
        until(label, || watcher.string() == expected).await;
        assert_eq!(peer.ended(), None, "{label}");
    }
    assert_eq!(watcher.ended(), None);
    assert_eq!(world.together().sessions(), [Session { document: 1, people: 2 }]);
}

// ---------------------------------------------------------------------------------------------
// what a connection may show as a cursor

#[tokio::test]
async fn lets_a_connection_show_only_its_own_cursors_and_four_at_most() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let named = r#"{"user":{"name":"Bia"}}"#;
    eva.introduce("Eva");
    until("Eva sees her own cursor, as everyone does", || eva.sees("Eva")).await;

    // The cursor of another connection, under any name.
    let thief = world.ready("Bia", "Clearing.md").await;
    thief.cursor(&[(eva.client(), 9.0, named)]);
    assert_eq!(thief.gone().await, CLOSED.refused);
    assert_eq!(thief.told().last(), Some(&json!({ "type": "ended", "reason": "name" })));
    assert!(!eva.sees("Bia"));

    // Four clients, as a browser that came back a few times has, and not a fifth.
    let many = world.ready("Bia", "Clearing.md").await;
    many.cursor(&[(1001.0, 1.0, named), (1002.0, 1.0, named)]);
    many.cursor(&[(1003.0, 1.0, named), (1004.0, 1.0, named), (1001.0, 2.0, named)]);
    until("the four cursors are shown", || eva.cursors().len() == 5).await;
    many.cursor(&[(1005.0, 1.0, named)]);
    assert_eq!(many.gone().await, CLOSED.refused);
    // Its cursors go with the connection.
    until("the cursors of who was put out are gone", || eva.cursors().len() == 1).await;

    // A state says who it is under the name of who signed in, or does not say.
    for (shown, stays) in [
        (r#"{"cursor":{"anchor":3}}"#, true),
        ("7", true),
        (r#"[{"user":{"name":"Ana"}}]"#, true),
        (r#"{"user":{"name":"Bia","color":4}}"#, true),
        (r#"{"user":{}}"#, false),
        (r#"{"user":"Bia"}"#, false),
        (r#"{"user":{"name":"bia"}}"#, false),
        (r#"{"user":{"name":["Bia"]}}"#, false),
        (r#"{"user":{"name":"Eva"},"user":{"name":"Bia"}}"#, true),
        (r#"{"user":{"name":"Bia"},"user":{"name":"Eva"}}"#, false),
    ] {
        let peer = world.ready("Bia", "Clearing.md").await;
        peer.cursor(&[(peer.client(), 1.0, shown)]);
        if stays {
            until(shown, || peer.cursors().contains_key(&number(peer.client())) || shown == "7").await;
            a_moment().await;
            assert_eq!(peer.ended(), None, "{shown}");
            peer.leave();
        } else {
            assert_eq!(peer.gone().await, CLOSED.refused, "{shown}");
        }
        peer.gone().await;
    }
    assert_eq!(eva.ended(), None);
}

#[tokio::test]
async fn sends_a_cursor_on_as_javascript_writes_it_again() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let bia = world.ready("Bia", "Clearing.md").await;
    // Spaces and an escape, a number too large for a double, and half a pair as an escape.
    eva.cursor(&[(
        eva.client(),
        1.0,
        r#"{ "user" : { "name" : "Eva" }, "s" : "\u00e9\/", "n" : 1e999, "h" : "\ud83d", "10" : 1, "2" : 2 }"#,
    )]);
    let written = r#"{"2":2,"10":1,"user":{"name":"Eva"},"s":"é/","n":null,"h":"\ud83d"}"#;
    let mut update = vec![1];
    put_uint(&mut update, eva.client());
    put_uint(&mut update, 1.0);
    put_buffer(&mut update, written.as_bytes());
    let expected = awareness_frame(&update);
    until("the cursor reaches the other", || bia.frames().contains(&expected)).await;
    assert!(eva.frames().contains(&expected), "who shows a cursor is sent it too");
    // A browser that arrives later is sent the same.
    let caio = world.ready("Caio", "Clearing.md").await;
    until("the cursor reaches who arrives", || caio.frames().contains(&expected)).await;
}

// ---------------------------------------------------------------------------------------------
// what a save refuses

#[tokio::test]
async fn refuses_a_save_that_is_not_one_in_the_words_of_the_typescript() {
    let world = World::new().await;
    world.publish("Ana", "Other.md", "# Other\n", None).await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let bia = world.ready("Bia", "Other.md").await;
    let body = |change: &dyn Fn(&mut Value)| {
        let mut body = save_of(&eva, true);
        change(&mut body);
        body
    };
    let file = |path: &str, new_path: Option<&str>| {
        let mut file = json!({ "action": "write", "path": path, "content": PNG, "base_revision": null });
        if let Some(new_path) = new_path {
            file["new_path"] = json!(new_path);
        }
        file
    };
    let tries: Vec<(&str, &str, Value, u16, &str)> = vec![
        (
            "no vector",
            "Eva",
            body(&|body| {
                body.as_object_mut().unwrap().remove("vector");
            }),
            400,
            "The request is not valid: Invalid input: expected string, received undefined",
        ),
        (
            "a message too long",
            "Eva",
            body(&|body| body["message"] = json!("x".repeat(2001))),
            400,
            "The request is not valid: Too big: expected string to have <=2000 characters",
        ),
        (
            "a base that is no whole number",
            "Eva",
            body(&|body| body["base"] = json!(1.5)),
            400,
            "The request is not valid: Invalid input: expected int, received number",
        ),
        (
            "too many files",
            "Eva",
            body(&|body| body["edits"] = json!(vec![file("a.png", None); 51])),
            400,
            "The request is not valid: Too big: expected array to have <=50 items",
        ),
        (
            "a document that is not there",
            "Eva",
            body(&|body| body["path"] = json!("Nothing.md")),
            404,
            "There is no document at `Nothing.md`.",
        ),
        (
            "someone who is in no session",
            "Rui",
            body(&|_| {}),
            409,
            "You are not writing this document with others now. Open it to edit again, and save from there.",
        ),
        (
            "an agent",
            "Bot",
            body(&|_| {}),
            409,
            "You are not writing this document with others now. Open it to edit again, and save from there.",
        ),
        (
            "someone in the session of another document",
            "Bia",
            body(&|_| {}),
            409,
            "You are not writing this document with others now. Open it to edit again, and save from there.",
        ),
        ("a document with no session", "Eva", body(&|body| body["path"] = json!("card.png")), 404, "There is no document at `card.png`."),
        ("a vector that is cut", "Eva", body(&|body| body["vector"] = json!("gA==")), 400, "The save does not say which words it has."),
        (
            "a vector that names more than it holds",
            "Eva",
            body(&|body| body["vector"] = json!("BQE=")),
            400,
            "The save does not say which words it has.",
        ),
        (
            "the page among the files, in another case",
            "Eva",
            body(&|body| body["edits"] = json!([file(" /CLEARING.md ", None)])),
            400,
            "The text of the session is what is saved. The other edits of the change are its files.",
        ),
        (
            "a file that moves onto the page",
            "Eva",
            body(&|body| body["edits"] = json!([file("card.png", Some("clearing.md"))])),
            400,
            "The text of the session is what is saved. The other edits of the change are its files.",
        ),
    ];
    for (label, who, body, status, words) in tries {
        let answer = world.save(who, body).await;
        assert_eq!((answer.status, answer.error().as_str()), (status, words), "{label}");
    }
    assert_eq!(world.content("Clearing.md").await, PAGE);
    // A vector that says nothing asks for nothing, and base64 is read as Node reads it: the
    // save goes to the wiki, which has this text already.
    let empty = world.save("Eva", body(&|body| body["vector"] = json!("  A A = = trailing"))).await;
    assert_eq!((empty.status, empty.error().as_str()), (409, "Nothing changes: the wiki already has this content."));
    assert_eq!(bia.ended(), None);
}

// ---------------------------------------------------------------------------------------------
// the times of a session, on a clock that the test moves

#[tokio::test]
async fn keeps_an_empty_session_for_a_minute_and_no_longer() {
    let world = World::with(Options::default()).await;
    let together = world.together();
    let eva = world.ready("Eva", "Clearing.md").await;
    eva.append("Not saved yet.\n");
    until("the wiki has the words", || together.weight(1).is_some_and(|(bytes, _)| bytes > PAGE.len() + 20)).await;
    eva.terminate();
    until("the session has nobody", || together.sessions() == [Session { document: 1, people: 0 }]).await;
    world.later(59_999).await;
    assert_eq!(together.sessions(), [Session { document: 1, people: 0 }]);
    // Someone comes back in time, and the session no longer ends by itself.
    let bia = world.ready("Bia", "Clearing.md").await;
    assert_eq!(bia.string(), format!("{PAGE}Not saved yet.\n"));
    world.later(120_000).await;
    assert_eq!(together.sessions(), [Session { document: 1, people: 1 }]);
    // The connection drops again, and this time nobody comes back.
    bia.terminate();
    until("the session has nobody", || together.sessions() == [Session { document: 1, people: 0 }]).await;
    world.later(59_999).await;
    assert_eq!(together.sessions().len(), 1);
    world.later(1).await;
    assert!(together.sessions().is_empty());
    assert_eq!(world.ready("Caio", "Clearing.md").await.string(), PAGE);
}

#[tokio::test]
async fn asks_every_minute_whether_each_person_may_still_write() {
    let world = World::with(Options::default()).await;
    world.publish("Ana", "People/Salaries.md", "# Salaries\n", None).await;
    let eva = world.ready("Eva", "People/Salaries.md").await;
    let ana = world.ready("Ana", "People/Salaries.md").await;
    let caio = world.ready("Caio", "Clearing.md").await;
    world.ask("Ana", "/api/closed", Some(json!({ "folder": "people", "readers": [] }))).await;
    world.later(59_999).await;
    a_moment().await;
    assert_eq!(eva.ended(), None);
    world.later(1).await;
    assert_eq!(eva.gone().await, CLOSED.refused);
    assert_eq!(eva.told().last(), Some(&json!({ "type": "ended", "reason": "access" })));
    // Access that is taken away, and a document that is deleted, a minute later.
    let caio_id = world.kit.principals().by_token(world.token("Caio")).await.unwrap().unwrap().id;
    world.kit.db().execute("update principals set role = 'reader' where id = $1", &[&caio_id]).await.unwrap();
    world.later(60_000).await;
    assert_eq!(caio.gone().await, CLOSED.refused);
    assert_eq!(ana.ended(), None);
    let salaries = world.revision("People/Salaries.md").await;
    let deleted = json!([{ "action": "delete", "path": "People/Salaries.md", "base_revision": salaries }]);
    assert_eq!(world.ask("Ana", "/api/changes", Some(json!({ "message": "x", "publish": true, "edits": deleted }))).await.status, 200);
    world.later(60_000).await;
    assert_eq!(ana.gone().await, CLOSED.refused);
}

#[tokio::test]
async fn removes_a_cursor_that_nobody_renewed_for_thirty_seconds() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let bia = world.ready("Bia", "Clearing.md").await;
    eva.introduce("Eva");
    bia.introduce("Bia");
    until("both cursors are shown", || bia.sees("Eva") && eva.sees("Bia")).await;
    // Bia says where she is every fifteen seconds, as a browser does, and Eva does not.
    world.later(15_000).await;
    bia.introduce("Bia");
    until("the cursor of Bia is renewed", || eva.cursors().get(&number(bia.client())).is_some_and(|(clock, _)| clock == "2")).await;
    world.later(14_999).await;
    a_moment().await;
    assert!(bia.sees("Eva"), "a millisecond before the thirty seconds");
    // The cursors are looked at every three seconds, as `y-protocols` does.
    world.later(1).await;
    a_moment().await;
    assert!(bia.sees("Eva"), "the cursors were looked at a millisecond ago");
    world.later(2_999).await;
    until("the cursor of Eva is gone", || !bia.sees("Eva")).await;
    assert!(eva.sees("Bia") && bia.sees("Bia"));
    let mut gone = vec![1];
    put_uint(&mut gone, eva.client());
    gone.extend([1, 4, b'n', b'u', b'l', b'l']);
    assert!(bia.frames().contains(&awareness_frame(&gone)) && eva.frames().contains(&awareness_frame(&gone)));
    // The connection of Eva is still there, and her next word shows the cursor again.
    assert_eq!(eva.ended(), None);
    eva.introduce("Eva");
    until("the cursor of Eva is back", || bia.sees("Eva")).await;
}

#[tokio::test]
async fn runs_its_timers_by_itself_on_the_clock_of_the_wall() {
    let world = World::serving(Kit::new().await).await;
    world.kit.state.put(Together::new(Options { grace: 300, wait: 100, recheck: 400 }, passwords::clock()));
    let together = world.together();
    let eva = world.ready("Eva", "Clearing.md").await;
    let caio = world.ready("Caio", "Clearing.md").await;
    let caio_id = world.kit.principals().by_token(world.token("Caio")).await.unwrap().unwrap().id;
    world.kit.db().execute("update principals set role = 'reader' where id = $1", &[&caio_id]).await.unwrap();
    assert_eq!(caio.gone().await, CLOSED.refused, "nobody asked for the check");
    eva.terminate();
    until("the session has nobody", || together.sessions() == [Session { document: 1, people: 0 }]).await;
    until("the session ended by itself", || together.sessions().is_empty()).await;
    // The timers started again with the next session.
    let bia = world.ready("Bia", "Clearing.md").await;
    bia.terminate();
    until("the next session ended by itself", || together.sessions().is_empty()).await;
}

#[tokio::test]
async fn ends_every_session_when_the_server_stops() {
    let world = World::with(Options::default()).await;
    world.publish("Ana", "Other.md", "# Other\n", None).await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let bia = world.ready("Bia", "Other.md").await;
    assert_eq!(world.together().sessions().len(), 2);
    together::close(&world.kit.state);
    assert!(world.together().sessions().is_empty());
    // The connections are dropped without a goodbye, as `terminate` of `ws` does.
    assert_eq!((eva.gone().await, bia.gone().await), (1006, 1006));
}

// ---------------------------------------------------------------------------------------------
// what was found when `yrs` took the place of `yjs`

#[tokio::test]
async fn counts_the_places_of_a_text_as_the_browser_does() {
    let world = World::new().await;
    let start = "a😀b ação\n\nsecond 𝒜 line 🧑‍🤝‍🧑\n\nlast 😀 line\n";
    assert_eq!(world.publish("Ana", "Wide.md", start, None).await.status, 200);
    let revision = world.revision("Wide.md").await;
    let eva = world.ready("Eva", "Wide.md").await;
    let bia = world.ready("Bia", "Wide.md").await;
    let units = |words: &str| u32::try_from(words.encode_utf16().count()).unwrap();
    assert_eq!(eva.len(), units(start));
    // Each writes after characters of two units, at the place that a browser counts.
    eva.insert(3, "é😁");
    bia.insert(units(&start[..start.find("last").unwrap()]), "𝔅 ");
    bia.append("🚀\n");
    let written = "a😀é😁b ação\n\nsecond 𝒜 line 🧑‍🤝‍🧑\n\n𝔅 last 😀 line\n🚀\n";
    until("both have both", || eva.string() == written && bia.string() == written).await;
    // Someone changes one letter for another outside, and the wiki joins it to the text of
    // the session: the two letters start with the same unit, so the difference starts inside
    // a character, and is made of the whole character.
    let outside = start.replace("𝒜", "𝔅");
    assert_eq!(world.publish("Ana", "Wide.md", &outside, Some(revision)).await.status, 200);
    let saved = world.save("Eva", json!({ "path": "Wide.md", "message": "", "publish": true, "vector": eva.vector() })).await;
    assert_eq!(saved.status, 200, "{}", saved.text());
    assert_eq!(saved.json()["merged"], json!(["Wide.md"]));
    let joined = written.replace("𝒜", "𝔅");
    assert_eq!(world.content("Wide.md").await, joined);
    until("the session has the version from outside", || eva.string() == joined && bia.string() == joined).await;
    assert_eq!(world.ready("Caio", "Wide.md").await.string(), joined);
}

#[tokio::test]
async fn shows_again_a_cursor_that_comes_back_with_the_clock_after_the_one_it_had() {
    let world = World::new().await;
    let bia = world.ready("Bia", "Clearing.md").await;
    let eva = world.ready("Eva", "Clearing.md").await;
    eva.introduce("Eva");
    eva.introduce("Eva");
    until("the cursor of Eva is shown", || bia.cursors().get(&number(eva.client())).is_some_and(|(clock, _)| clock == "2")).await;
    eva.terminate();
    until("the cursor went with the connection", || !bia.sees("Eva")).await;
    // What tells everyone that it went keeps the clock: `yrs::sync::Awareness` raises it,
    // and then the browser that comes back with its next clock is not shown.
    let mut gone = vec![1];
    put_uint(&mut gone, eva.client());
    gone.extend([2, 4, b'n', b'u', b'l', b'l']);
    assert!(bia.frames().contains(&awareness_frame(&gone)));
    // The same browser comes back: its document has the same client, and its clock goes on.
    let back = Peer::open(&world, "Eva", "Clearing.md", Opening { doc: Some(eva.doc.clone()), ..Opening::default() }).ready().await;
    back.cursor(&[(back.client(), 2.0, r#"{"user":{"name":"Eva"}}"#)]);
    a_moment().await;
    assert!(!bia.sees("Eva"), "the clock that it had says nothing new");
    back.cursor(&[(back.client(), 3.0, r#"{"user":{"name":"Eva"}}"#)]);
    until("the cursor of Eva is shown again", || bia.sees("Eva")).await;
}

#[tokio::test]
async fn does_not_save_a_text_while_updates_wait_for_others() {
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    let bia = world.ready("Bia", "Clearing.md").await;
    // A browser writes twice, and only the second update reaches the wiki: it names words
    // that the wiki does not have, so it waits there and is in no text.
    let away = doc(u64::from(random()));
    apply(&away, &state(&eva.doc)).unwrap();
    text(&away).insert(&mut away.transact_mut(), 0, "First. ");
    let first = diff(&away, &vector(&eva.doc)).unwrap();
    let before = vector(&away);
    text(&away).insert(&mut away.transact_mut(), 7, "Second. ");
    let second = diff(&away, &before).unwrap();
    eva.bytes(sync_frame(2, &second));
    eva.append("Eva goes on.\n");
    until("the wiki has the words of Eva", || bia.string().ends_with("Eva goes on.\n")).await;
    assert_eq!(bia.string(), format!("{PAGE}Eva goes on.\n"));
    let refused = world.save("Eva", save_of(&eva, true)).await;
    assert_eq!(
        (refused.status, refused.error().as_str()),
        (409, "The wiki did not get the last words you wrote. Wait a moment and save again.")
    );
    assert_eq!(world.content("Clearing.md").await, PAGE);
    // Someone who arrives meanwhile gets the text, and not what waits.
    assert_eq!(world.ready("Caio", "Clearing.md").await.string(), format!("{PAGE}Eva goes on.\n"));
    // The first update arrives: both go in, everyone gets both, and the save is made.
    eva.bytes(sync_frame(2, &first));
    let whole = format!("First. Second. {PAGE}Eva goes on.\n");
    until("the others get what waited", || bia.string() == whole).await;
    let saved = world.save("Bia", save_of(&bia, true)).await;
    assert_eq!(saved.status, 200, "{}", saved.text());
    assert_eq!(world.content("Clearing.md").await, whole);
}

/// Updates that make `yrs` 0.28.2 panic while it applies them, found by changing bytes of
/// real updates at random: the third of each list is the one that panics, in a document that
/// took the first two.
fn panics() -> [(&'static str, [Vec<u8>; 3]); 2] {
    let seed = seeded(41, "# Clearing\n\nThe bank sends the files at night. ação 😀\n");
    [
        (
            "block_store.rs:317, `Option::unwrap()` on a `None` value",
            [
                seed.clone(),
                vec![1, 1, 128, 208, 172, 243, 14, 0, 68, 41, 0, 2, 195, 169, 0],
                vec![1, 1, 128, 208, 172, 243, 14, 196, 208, 172, 243, 14, 0, 41, 0, 2, 195, 169, 0, 157],
            ],
        ),
        (
            "block_store.rs:62, index out of bounds",
            [
                seed,
                vec![0, 2, 41, 1, 0, 2, 128, 208, 172, 243, 14, 1, 1, 2],
                vec![1, 1, 128, 208, 172, 243, 14, 129, 196, 128, 208, 172, 243, 14, 0, 41, 0, 2, 67],
            ],
        ),
    ]
}

#[tokio::test]
async fn closes_the_one_connection_whose_bytes_make_the_document_panic() {
    for (place, updates) in panics() {
        // The bytes do make `yrs` panic: without that, this test would prove nothing.
        let alone = doc(1);
        let outcomes: Vec<bool> =
            updates.iter().map(|update| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| apply(&alone, update))).is_ok()).collect();
        assert_eq!(outcomes, [true, true, false], "{place}");

        let world = World::new().await;
        let eva = world.ready("Eva", "Clearing.md").await;
        let bia = world.ready("Bia", "Clearing.md").await;
        let caio = world.ready("Caio", "Clearing.md").await;
        for update in &updates {
            caio.bytes(sync_frame(2, update));
        }
        assert_eq!(caio.gone().await, CLOSED.broken, "{place}");
        until("who was closed is not listed", || eva.names() == ["Eva", "Bia"]).await;
        // The session goes on for the others: they write, a new browser is answered, the
        // text is saved, and the server answers every other address.
        eva.append("Eva goes on.\n");
        until("the others still get what is written", || bia.string().ends_with("Eva goes on.\n")).await;
        bia.append("So does Bia.\n");
        until("both ways", || eva.string().ends_with("So does Bia.\n")).await;
        assert_eq!((eva.ended(), bia.ended()), (None, None), "{place}");
        let ana = world.ready("Ana", "Clearing.md").await;
        assert_eq!(ana.string(), eva.string(), "{place}");
        let saved = world.save("Eva", save_of(&eva, true)).await;
        assert_eq!(saved.status, 200, "{place}: {}", saved.text());
        assert_eq!(world.content("Clearing.md").await, eva.string(), "{place}");
        assert_eq!(world.ask("Ana", "/api/history?path=Clearing.md", None).await.status, 200);
        // And who was closed comes back to the same session.
        let back = world.ready("Caio", "Clearing.md").await;
        assert_eq!(back.string(), eva.string(), "{place}");
        assert_eq!(world.together().sessions(), [Session { document: 1, people: 4 }]);
    }
}

#[tokio::test]
async fn answers_a_new_browser_after_bytes_that_wait_and_are_not_written_back() {
    // Three bytes after which `encode_state_as_update_v1` of `yrs` panics for ever: an update
    // that says nothing, and one byte more. The answer to a new browser does not call it.
    let world = World::new().await;
    let eva = world.ready("Eva", "Clearing.md").await;
    for bytes in [vec![0, 0, 41], vec![0, 0, 128, 247], vec![0, 1, 68, 1, 8, 3], vec![0, 0, 137, 6, 3]] {
        eva.bytes(sync_frame(2, &bytes));
    }
    eva.append("Eva goes on.\n");
    let bia = world.ready("Bia", "Clearing.md").await;
    until("who arrives gets the text", || bia.string() == format!("{PAGE}Eva goes on.\n")).await;
    assert_eq!((eva.ended(), bia.ended()), (None, None));
}

// ---------------------------------------------------------------------------------------------
// the bytes: fixtures/server/together.json, written by `yjs`, `lib0` and `y-protocols`

#[derive(Deserialize)]
struct Fixture {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    call: String,
    args: Vec<Value>,
    expected: Value,
}

fn cases(call: &str) -> Vec<Case> {
    let folder = std::env::var("SERVER_FIXTURES")
        .map_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/server"), PathBuf::from);
    let fixture: Fixture = serde_json::from_str(&std::fs::read_to_string(folder.join("together.json")).unwrap()).unwrap();
    let cases: Vec<Case> = fixture.cases.into_iter().filter(|case| case.call == call).collect();
    assert!(!cases.is_empty(), "the file has no case of {call}");
    cases
}

fn bytes_of(value: &Value) -> Vec<u8> {
    STANDARD.decode(value.as_str().unwrap()).unwrap()
}

#[test]
fn writes_the_seed_of_a_revision_byte_for_byte_as_yjs_does() {
    let cases = cases("seeded");
    assert!(cases.iter().any(|case| case.args[0].as_u64().unwrap() > u64::from(u32::MAX)), "a revision above 32 bits is among the cases");
    for case in cases {
        let seed = seeded(case.args[0].as_u64().unwrap(), case.args[1].as_str().unwrap());
        assert_eq!(seed, bytes_of(&case.expected), "{}", case.name);
        // And `yrs` reads it back as the text.
        let read = doc(7);
        apply(&read, &seed).unwrap();
        assert_eq!(string(&read), case.args[1].as_str().unwrap(), "{}", case.name);
    }
}

#[test]
fn writes_the_difference_of_a_rewrite_byte_for_byte_as_yjs_does() {
    for case in cases("rewritten") {
        let (client, revision) = (case.args[0].as_u64().unwrap(), case.args[1].as_u64().unwrap());
        let (from, to) = (case.args[2].as_str().unwrap(), case.args[3].as_str().unwrap());
        let copy = doc(client);
        apply(&copy, &seeded(revision, from)).unwrap();
        let before = vector(&copy);
        rewrite(&copy, &text(&copy), from, to).unwrap();
        assert_eq!(string(&copy), case.expected["text"].as_str().unwrap(), "{}", case.name);
        assert_eq!(string(&copy), to, "{}", case.name);
        assert_eq!(diff(&copy, &before).unwrap(), bytes_of(&case.expected["update"]), "{}", case.name);
        assert_eq!(vector(&copy), bytes_of(&case.expected["vector"]), "{}", case.name);
    }
}

#[test]
fn has_the_text_and_the_bytes_of_yjs_after_the_updates_of_yjs_in_any_order() {
    let mut waited = 0;
    for case in cases("written") {
        let updates: Vec<Vec<u8>> = case.expected["updates"].as_array().unwrap().iter().map(bytes_of).collect();
        let written = case.expected["text"].as_str().unwrap();
        // As a connection gives them: in the order in which they were made.
        let room = doc(1);
        for update in &updates {
            apply(&room, update).unwrap();
            assert!(!waits(&room), "{}", case.name);
        }
        assert_eq!(string(&room), written, "{}", case.name);
        // The state vector and the whole document are the bytes of `yjs`, and `yrs` reads
        // them back as the same text.
        assert_eq!(vector(&room), bytes_of(&case.expected["vector"]), "{}", case.name);
        assert_eq!(state(&room), bytes_of(&case.expected["state"]), "{}", case.name);
        let reader = doc(2);
        apply(&reader, &state(&room)).unwrap();
        assert_eq!((string(&reader).as_str(), vector(&reader)), (written, bytes_of(&case.expected["vector"])), "{}", case.name);
        // In an order that no connection gives: some updates wait for others, and when all
        // came the text is whole, once the document was given what it held waiting.
        for order in case.expected["orders"].as_array().unwrap() {
            let room = doc(3);
            for at in order.as_array().unwrap() {
                apply(&room, &updates[usize::try_from(at.as_u64().unwrap()).unwrap()]).unwrap();
            }
            if waits(&room) {
                // `yrs` holds updates waiting for words that it has by now, and its text lacks them.
                waited += 1;
                assert_ne!(string(&room), written, "{} in the order {order}", case.name);
            }
            settle(&room);
            assert!(!waits(&room), "{} in the order {order}", case.name);
            assert_eq!(string(&room), written, "{} in the order {order}", case.name);
            assert_eq!(vector(&room), bytes_of(&case.expected["vector"]), "{} in the order {order}", case.name);
        }
    }
    assert!(waited >= 3, "the cases hold orders that leave `yrs` waiting");
}

#[test]
fn reads_and_writes_a_number_of_the_wire_as_lib0_does() {
    for case in cases("varuint") {
        let given = bytes_of(&case.args[0]);
        match Reader::new(&given).uint() {
            Ok(read) => {
                assert_eq!(number(read), case.expected["number"].as_str().unwrap_or("refused"), "{}", case.name);
                if let Some(written) = case.expected.get("written") {
                    let mut out = Vec::new();
                    put_uint(&mut out, read);
                    assert_eq!(out, bytes_of(written), "{}", case.name);
                }
            }
            Err(broken) => assert_eq!(broken.to_string(), case.expected["refused"].as_str().unwrap_or("a number"), "{}", case.name),
        }
    }
}

#[test]
fn reads_a_state_vector_as_yjs_does() {
    for case in cases("vectorOf") {
        match clocks(&bytes_of(&case.args[0])) {
            Ok(read) => {
                let read: Vec<Value> = read.iter().map(|(client, clock)| json!([number(*client), number(*clock)])).collect();
                assert_eq!(Value::Array(read), case.expected, "{}", case.name);
            }
            Err(_) => assert_eq!(case.expected["refused"], true, "{}", case.name),
        }
    }
}

#[test]
fn gives_someone_what_they_lack_byte_for_byte_as_yjs_does() {
    for case in cases("lacking") {
        let room = doc(1);
        for update in case.expected["updates"].as_array().unwrap() {
            apply(&room, &bytes_of(update)).unwrap();
        }
        let given = bytes_of(&case.args[1]);
        match diff(&room, &given) {
            Ok(lacks) => {
                assert_eq!(lacks, bytes_of(&case.expected["update"]), "{}", case.name);
                // And a document that takes it has the words that it says.
                let reader = doc(2);
                apply(&reader, &lacks).unwrap();
                if given == [0] {
                    assert_eq!(string(&reader), string(&room), "{}", case.name);
                }
            }
            Err(_) => assert_eq!(case.expected["refused"], true, "{}", case.name),
        }
    }
}

#[test]
fn reads_json_and_writes_it_again_as_javascript_does() {
    for case in cases("json") {
        let given = case.args[0].as_str().unwrap();
        match parse(given) {
            Ok(read) => assert_eq!(Some(stringify(&read).as_str()), case.expected["written"].as_str(), "{}", case.name),
            Err(_) => assert_eq!(case.expected["refused"], true, "{}", case.name),
        }
    }
}

#[test]
fn keeps_the_cursors_byte_for_byte_as_y_protocols_does() {
    for case in cases("aware") {
        let own = u32::try_from(case.args[0].as_u64().unwrap()).unwrap();
        let mut awareness = Awareness::new(own, 0);
        for (step, expected) in case.args[1].as_array().unwrap().iter().zip(case.expected["told"].as_array().unwrap()) {
            let told = if let Some(update) = step.get("apply") {
                let read = entries(&bytes_of(update), |_| Ok(true)).unwrap().unwrap();
                awareness.apply(&read, 0)
            } else {
                let clients: Vec<f64> = step["remove"].as_array().unwrap().iter().map(|client| client.as_f64().unwrap()).collect();
                awareness.remove(&clients, 0)
            };
            let sent: Vec<Vec<u8>> = if told.is_empty() { Vec::new() } else { vec![awareness.encode(&told)] };
            let expected: Vec<Vec<u8>> = expected.as_array().unwrap().iter().map(bytes_of).collect();
            assert_eq!(sent, expected, "{} at {step}", case.name);
        }
        let here = awareness.here();
        assert_eq!(json!(here.iter().map(|client| number(*client)).collect::<Vec<_>>()), case.expected["here"], "{}", case.name);
        let end = (!here.is_empty()).then(|| awareness.encode(&here));
        assert_eq!(end, case.expected["end"].as_str().map(|_| bytes_of(&case.expected["end"])), "{}", case.name);
    }
}

// ---------------------------------------------------------------------------------------------
// what it costs

/// The figures of docs/server-in-rust.md, "Writing together": run it with
/// `cargo test --release -p lonely-wiki-server --test together measures -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, which asserts nothing about time"]
fn measures_what_an_update_and_a_new_browser_cost() {
    use std::time::Instant;
    const WORDS: [&str; 16] = [
        "the bank ",
        "sends the files ",
        "at night. ",
        "ação ",
        "coração ",
        "não ",
        "São Paulo ",
        "\n\n",
        "## Title\n",
        "- item\n",
        "😀 ",
        "[[Link]] ",
        "**bold** ",
        "a ",
        "of ",
        "x",
    ];
    let mut seed = 7_u32;
    let mut random = move || {
        seed = seed.wrapping_add(0x6d2b_79f5);
        let mut t = (seed ^ (seed >> 15)).wrapping_mul(1 | seed);
        t = (t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t))) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a place in a text of fifty thousand units")]
    let below = |random: &mut dyn FnMut() -> f64, most: u32| (random() * f64::from(most)) as u32;
    // A browser writes 5,000 times, as the load of the spike does: words anywhere, some deletions.
    let browser = doc(1_000_000);
    apply(&browser, &seeded(1, "# Page\n\n")).unwrap();
    let words = text(&browser);
    // What a browser sends: the update of each change, as the document emits it.
    let sent = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&sent);
    browser.observe_update_v1("measure", move |_, event| sink.lock().unwrap().push(event.update.clone())).unwrap();
    for _ in 0..5000 {
        let length = words.len(&browser.transact());
        let at = below(&mut random, length + 1);
        if length > 51_000 || (length > 200 && random() < 0.1) {
            let from = at.min(length - 1);
            words.remove_range(&mut browser.transact_mut(), from, (1 + below(&mut random, 8)).min(length - from));
        } else {
            let mut piece = String::new();
            for _ in 0..=below(&mut random, 3) {
                piece.push_str(WORDS[below(&mut random, 16) as usize]);
            }
            words.insert(&mut browser.transact_mut(), at, &piece);
        }
    }
    let updates: Vec<Vec<u8>> = std::mem::take(&mut *sent.lock().unwrap());
    assert_eq!(updates.len(), 5000);
    let figures = |name: &str, mut times: Vec<f64>, bytes: usize| {
        times.sort_by(f64::total_cmp);
        println!(
            "{name}: median {:.1} µs, p99 {:.1} µs, most {:.1} µs, n {}, {bytes} bytes",
            times[times.len() / 2],
            times[times.len() * 99 / 100],
            times[times.len() - 1],
            times.len()
        );
    };
    let micros = |from: Instant| from.elapsed().as_secs_f64() * 1e6;
    // The session takes each update as it takes it from a connection.
    let room = doc(7);
    apply(&room, &seeded(1, "# Page\n\n")).unwrap();
    let applied: Vec<f64> = updates
        .iter()
        .map(|update| {
            let from = Instant::now();
            apply(&room, update).unwrap();
            micros(from)
        })
        .collect();
    assert_eq!(string(&room), string(&browser));
    figures("apply one update", applied, updates.iter().map(Vec::len).sum::<usize>() / updates.len());
    println!("the text: {} units, the whole document: {} bytes", text(&room).len(&room.transact()), state(&room).len());
    // What a new browser is answered, what one that comes back is, and one that has all.
    let nothing = vector(&doc(2));
    let half = {
        let other = doc(3);
        apply(&other, &seeded(1, "# Page\n\n")).unwrap();
        for update in &updates[..2500] {
            apply(&other, update).unwrap();
        }
        vector(&other)
    };
    for (name, held) in
        [("answer a new browser", &nothing), ("answer one that comes back with half", &half), ("answer one that has all", &vector(&room))]
    {
        let mut bytes = 0;
        let times: Vec<f64> = (0..300)
            .map(|_| {
                let from = Instant::now();
                bytes = diff(&room, held).unwrap().len();
                micros(from)
            })
            .collect();
        figures(name, times, bytes);
    }
    let times: Vec<f64> = (0..300)
        .map(|_| {
            let from = Instant::now();
            let _ = string(&room);
            micros(from)
        })
        .collect();
    figures("read the text", times, string(&room).len());
}
