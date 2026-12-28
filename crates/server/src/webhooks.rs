//! Addresses that the wiki tells when something happens: a change published, a proposal that
//! waits or was refused, a comment. Another program, such as a chat or a build, listens there.
//! The owner names them. A message carries no content of a document and nothing of a closed
//! folder, and is signed so that the other side knows it came from this wiki.
//!
//! The addresses that this module owns:
//!
//! | Address | Who | What |
//! |---|---|---|
//! | `GET /api/webhooks` | the owner | The addresses, without their secrets, and the events that exist. |
//! | `POST /api/webhooks` | the owner | Names an address. The answer shows its secret, once. |
//! | `POST /api/webhooks/{id}/test` | the owner | Calls one address now, once, with the event `ping`. |
//! | `DELETE /api/webhooks/{id}` | the owner | Forgets an address. |
//!
//! A message is a `POST` of JSON with the headers `x-lonely-wiki-event`, `x-lonely-wiki-delivery`
//! and `x-lonely-wiki-signature`, which is `sha256=` and the HMAC-SHA-256 of the body with the
//! secret of the address. The wiki waits ten seconds for an answer, does not follow an answer
//! that sends it elsewhere, and reads nothing of the body. When the other side fails it tries
//! again after five seconds and after a minute, with the same message. At most eight messages
//! go to one address at once: in a burst of changes the others wait for one to end, so an
//! address that is slow holds eight connections of the server and not one for each change.
//!
//! The secret of an address is written to no log and to no error.
//!
//! Its tests: `crates/server/tests/webhooks.rs`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use axum::Router;
use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::{delete, get, post};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit as _, Mac as _};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::Sha256;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use wiki_pp_core::fold;
use wiki_pp_core::js::{encode_uri_component, len16, start16, stringify, trim};

use crate::auth::{User, number};
use crate::db::{Db, Moment, Queries as _};
use crate::errors::{Error, Result};
use crate::events::Change;
use crate::fetch::{self, Keep, Redirect, Request, Sender};
use crate::input::{Input, array, object, string};
use crate::passwords::{Clock, clock};
use crate::principals::{Role, covers, require_role};
use crate::reply;
use crate::state::{AppState, Part};

/// The events that an address may ask for, in the order that the wiki lists them.
pub const EVENTS: [&str; 4] = ["published", "proposed", "rejected", "comment"];

/// The most addresses that the wiki tells.
const MOST: i32 = 20;
const FIELDS: &str = "id, url, events, created_at, last_at, last_status, last_error";
/// How many messages go to one address at once. The others wait for one to end, so that an
/// address that answers slowly, or not at all, holds this many connections and not one for
/// each change of a burst.
const AT_ONCE: usize = 8;
/// How long the wiki waits for the other side, in milliseconds.
const PATIENCE: u64 = 10_000;

/// A new address, with the secret that is shown once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Created {
    /// The number of the address.
    pub id: i32,
    /// What the other side keeps to check each message.
    pub secret: String,
}

/// What a call to an address gave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Delivered {
    /// The status that the address answered, when it answered.
    pub status: Option<u16>,
    /// Why the call failed, when it did.
    pub error: Option<String>,
}

struct Target {
    id: i32,
    url: String,
    secret: String,
}

/// A document that a message names.
struct Touched {
    path: String,
    title: Option<String>,
    action: String,
}

/// The addresses that the wiki tells, and what tells them.
pub struct Webhooks {
    db: Db,
    address: String,
    send: Sender,
    waits: Vec<u64>,
    now: Clock,
    /// For each address, who may send to it now: [`AT_ONCE`] messages and no more.
    lines: Mutex<HashMap<i32, Arc<Semaphore>>>,
}

impl std::fmt::Debug for Webhooks {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Webhooks").field("address", &self.address).field("waits", &self.waits).finish_non_exhaustive()
    }
}

impl Part for Webhooks {
    fn open(state: &AppState) -> Self {
        Self::new(state.db().clone(), state.config().address.clone(), fetch::of(state))
    }
}

impl Webhooks {
    /// The webhooks of a wiki at an address, which every message names. When the other side
    /// fails, a new try waits five seconds, and the next a minute.
    #[must_use]
    pub fn new(db: Db, address: impl Into<String>, send: Sender) -> Self {
        Self { db, address: address.into(), send, waits: vec![5_000, 60_000], now: clock(), lines: Mutex::default() }
    }

    /// How long before each new try, in milliseconds, when the other side fails. A test waits
    /// nothing.
    #[must_use]
    pub fn with_waits(mut self, waits: &[u64]) -> Self {
        self.waits = waits.to_vec();
        self
    }

    /// The clock that gives the moment of a message. A test gives its own.
    #[must_use]
    pub fn with_clock(mut self, now: Clock) -> Self {
        self.now = now;
        self
    }

    /// The addresses, in the order they were named, each with what it answered last. The
    /// secret is not among the columns.
    ///
    /// # Errors
    /// When the database refuses.
    pub async fn list(&self) -> Result<Vec<Value>> {
        self.db.json(&format!("select {FIELDS} from webhooks order by id"), &[]).await
    }

    /// Names an address. The secret is shown here and never again: the other side keeps it to
    /// check each message.
    ///
    /// # Errors
    /// 400 when the address is not one of the web or carries a name and a password, and when
    /// no event is one of [`EVENTS`]. 409 when the wiki tells twenty addresses already.
    pub async fn create(&self, url: &str, events: &[String]) -> Result<Created> {
        let url = address_of(url)?;
        let events: Vec<&str> = EVENTS.into_iter().filter(|event| events.iter().any(|one| one == event)).collect();
        if events.is_empty() {
            return Err(Error::wiki(400, format!("Choose at least one event: {}.", EVENTS.join(", "))));
        }
        // Keep the limit true when several administrators (or repeated requests) create an
        // address at once. The table lock also makes a concurrent removal part of the same
        // ordering, rather than letting count and insert observe different populations.
        let tx = self.db.begin().await?;
        tx.execute("lock table webhooks in share row exclusive mode", &[]).await?;
        let count: i32 = tx.one("select count(*)::int as count from webhooks", &[]).await?.try_get("count")?;
        if count >= MOST {
            return Err(Error::wiki(409, format!("The wiki tells at most {MOST} addresses. Remove one first.")));
        }
        let mut random = [0_u8; 24];
        getrandom::fill(&mut random).map_err(Error::internal)?;
        let secret = format!("lwh_{}", URL_SAFE_NO_PAD.encode(random));
        let row = tx.one("insert into webhooks (url, secret, events) values ($1, $2, $3) returning id", &[&url, &secret, &events]).await?;
        let id = row.try_get("id")?;
        tx.commit().await?;
        Ok(Created { id, secret })
    }

    /// Forgets an address. One that the wiki does not have changes nothing.
    ///
    /// # Errors
    /// When the database refuses.
    pub async fn remove(&self, id: i32) -> Result<()> {
        self.db.execute("delete from webhooks where id = $1", &[&id]).await?;
        self.lines.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
        Ok(())
    }

    /// The line of one address: a message takes a place in it for each try.
    fn line(&self, id: i32) -> Arc<Semaphore> {
        Arc::clone(self.lines.lock().unwrap_or_else(PoisonError::into_inner).entry(id).or_insert_with(|| Arc::new(Semaphore::new(AT_ONCE))))
    }

    /// Calls one address now, once, so that the owner sees whether it answers.
    ///
    /// # Errors
    /// 404 when the wiki has no such address.
    pub async fn test(&self, id: i32) -> Result<Delivered> {
        let Some(row) = self.db.first("select id, url, secret from webhooks where id = $1", &[&id]).await? else {
            return Err(Error::wiki(404, format!("There is no webhook {id}.")));
        };
        self.deliver(&target(&row)?, "ping", &Map::new(), &[]).await
    }

    /// Tells the addresses that asked for it about a change. It ends when every try ended.
    ///
    /// # Errors
    /// When the database refuses.
    pub async fn changed(&self, id: i32, what: Change) -> Result<()> {
        let targets = self.targets(what.as_str()).await?;
        if targets.is_empty() {
            return Ok(());
        }
        let Some(change) = self
            .db
            .first(
                "select c.message, c.note, p.name as author, d.name as decided_by from changes c join principals p on p.id = c.author_id
       left join principals d on d.id = c.decided_by where c.id = $1",
                &[&id],
            )
            .await?
        else {
            return Ok(());
        };
        let rows = if what == Change::Published {
            self.db.query("select r.path, r.title, r.action from revisions r where r.change_id = $1 order by r.id", &[&id]).await?
        } else {
            self.db
                .query(
                    "select coalesce(e.new_path, e.path) as path, null as title, e.action from edits e where e.change_id = $1 order by e.id",
                    &[&id],
                )
                .await?
        };
        let mut touched = Vec::with_capacity(rows.len());
        for row in &rows {
            touched.push(Touched { path: row.try_get("path")?, title: row.try_get("title")?, action: row.try_get("action")? });
        }
        let count = touched.len();
        let open = self.open(touched).await?;
        if open.is_empty() {
            return Ok(());
        }
        // The message of a change that also touches a closed folder may speak of it.
        let whole = open.len() == count;
        let (message, note, author, decided_by): (String, Option<String>, String, Option<String>) =
            (change.try_get("message")?, change.try_get("note")?, change.try_get("author")?, change.try_get("decided_by")?);
        let mut said = Map::new();
        said.insert("id".to_owned(), json!(id));
        said.insert("message".to_owned(), if whole { json!(message) } else { Value::Null });
        said.insert("author".to_owned(), json!(author));
        said.insert("url".to_owned(), json!(format!("{}/changes/{id}", self.address)));
        if let Some(decided_by) = decided_by.filter(|name| !name.is_empty() && *name != author) {
            said.insert("decided_by".to_owned(), json!(decided_by));
        }
        if let Some(note) = note.filter(|note| what == Change::Rejected && whole && !note.is_empty()) {
            said.insert("note".to_owned(), json!(note));
        }
        let documents: Vec<Value> = open
            .iter()
            .map(|one| {
                let mut document = Map::new();
                document.insert("path".to_owned(), json!(one.path));
                if let Some(title) = one.title.as_deref().filter(|title| !title.is_empty()) {
                    document.insert("title".to_owned(), json!(title));
                }
                document.insert("action".to_owned(), json!(one.action));
                document.insert("url".to_owned(), json!(self.url_of(&one.path)));
                Value::Object(document)
            })
            .collect();
        let mut about = Map::new();
        about.insert("change".to_owned(), Value::Object(said));
        about.insert("documents".to_owned(), Value::Array(documents));
        self.tell(targets, what.as_str(), about).await
    }

    /// Tells the addresses that asked for it about a comment.
    ///
    /// # Errors
    /// When the database refuses.
    pub async fn commented(&self, id: i32) -> Result<()> {
        let targets = self.targets("comment").await?;
        if targets.is_empty() {
            return Ok(());
        }
        let Some(comment) = self
            .db
            .first(
                "select k.text, p.name as author, d.path, d.title from comments k join principals p on p.id = k.author_id
       join documents d on d.id = k.document_id where k.id = $1",
                &[&id],
            )
            .await?
        else {
            return Ok(());
        };
        let (text, author, path, title): (String, String, String, String) =
            (comment.try_get("text")?, comment.try_get("author")?, comment.try_get("path")?, comment.try_get("title")?);
        let open = self.open(vec![Touched { path, title: Some(title), action: String::new() }]).await?;
        let Some(document) = open.first() else { return Ok(()) };
        let mut about = Map::new();
        about.insert("comment".to_owned(), json!({ "id": id, "author": author, "text": text }));
        about.insert(
            "documents".to_owned(),
            json!([{ "path": document.path, "title": document.title, "url": self.url_of(&document.path) }]),
        );
        self.tell(targets, "comment", about).await
    }

    // Inside

    async fn targets(&self, event: &str) -> Result<Vec<Target>> {
        let rows = self.db.query("select id, url, secret from webhooks where $1 = any(events) order by id", &[&event]).await?;
        rows.iter().map(target).collect()
    }

    /// The documents that are in no closed folder. An address outside is nobody's reader.
    async fn open(&self, documents: Vec<Touched>) -> Result<Vec<Touched>> {
        let rows = self
            .db
            .query(
                "select coalesce(d.path_key, f.folder_key) as key from closed_folders f left join documents d on d.id = f.document_id where f.mode = 'read'",
                &[],
            )
            .await?;
        let closed = rows.iter().map(|row| Ok(row.try_get("key")?)).collect::<Result<Vec<String>>>()?;
        Ok(documents
            .into_iter()
            .filter(|document| {
                let key = fold(&document.path);
                !closed.iter().any(|rule| covers(rule, &key))
            })
            .collect())
    }

    fn url_of(&self, path: &str) -> String {
        let escaped: Vec<String> = path.split('/').map(encode_uri_component).collect();
        format!("{}/w/{}", self.address, escaped.join("/"))
    }

    /// Every address at once, each with its own tries and its own line.
    async fn tell(&self, targets: Vec<Target>, event: &str, about: Map<String, Value>) -> Result<()> {
        let mut told = JoinSet::new();
        for target in targets {
            let message = self.message(&target, event, &about)?;
            let (db, send, waits, line) = (self.db.clone(), Arc::clone(&self.send), self.waits.clone(), self.line(target.id));
            told.spawn(async move { call(&db, &send, &line, &target, message, &waits).await });
        }
        let mut first = Ok(());
        while let Some(ended) = told.join_next().await {
            let ended = ended.map_err(Error::from).and_then(|delivered| delivered.map(|_| ()));
            if first.is_ok() {
                first = ended;
            }
        }
        first
    }

    /// One message now, for the owner who tests an address: it does not wait in the line.
    async fn deliver(&self, target: &Target, event: &str, about: &Map<String, Value>, waits: &[u64]) -> Result<Delivered> {
        call(&self.db, &self.send, &Semaphore::new(1), target, self.message(target, event, about)?, waits).await
    }

    /// The message for one address: its body, signed with the secret of the address.
    fn message(&self, target: &Target, event: &str, about: &Map<String, Value>) -> Result<Request> {
        let mut body = Map::new();
        body.insert("event".to_owned(), json!(event));
        body.insert("at".to_owned(), json!(Moment((self.now)()).iso()));
        body.insert("wiki".to_owned(), json!(self.address));
        body.extend(about.clone());
        let body = stringify(&Value::Object(body));
        let mut mac = Hmac::<Sha256>::new_from_slice(target.secret.as_bytes()).map_err(Error::internal)?;
        mac.update(body.as_bytes());
        let signature: String = mac.finalize().into_bytes().iter().map(|byte| format!("{byte:02x}")).collect();
        // An answer that sends the wiki elsewhere is not followed: the owner named this address.
        Ok(Request::post(target.url.clone(), body)
            .header("content-type", "application/json")
            .header("user-agent", "wiki++")
            .header("x-lonely-wiki-event", event)
            // The same in every try, so that the other side does twice nothing.
            .header("x-lonely-wiki-delivery", uuid()?)
            .header("x-lonely-wiki-signature", format!("sha256={signature}"))
            .redirect(Redirect::Leave)
            .wait(PATIENCE)
            .keep(Keep::Nothing))
    }
}

fn target(row: &tokio_postgres::Row) -> Result<Target> {
    Ok(Target { id: row.try_get("id")?, url: row.try_get("url")?, secret: row.try_get("secret")? })
}

/// Sends one message, again after each wait while the other side fails, and keeps what it
/// answered last. Each try takes a place in the line of the address, and leaves it before
/// the wait for the next try.
async fn call(db: &Db, send: &Sender, line: &Semaphore, target: &Target, message: Request, waits: &[u64]) -> Result<Delivered> {
    let mut attempt = 0;
    let result = loop {
        let answered = {
            // The line is never closed: a place is always given, sooner or later.
            let _place = line.acquire().await;
            send(message.clone()).await
        };
        let result = match answered {
            Ok(answer) => {
                Delivered { status: Some(answer.status), error: (!answer.ok()).then(|| format!("The address answered {}.", answer.status)) }
            }
            Err(failure) => Delivered { status: None, error: Some(start16(&failure.message, 300)) },
        };
        let wait = waits.get(attempt).copied();
        match (result.error.is_some(), wait) {
            (true, Some(wait)) => tokio::time::sleep(std::time::Duration::from_millis(wait)).await,
            _ => break result,
        }
        attempt += 1;
    };
    db.execute(
        "update webhooks set last_at = now(), last_status = $2, last_error = $3 where id = $1",
        &[&target.id, &result.status.map(i32::from), &result.error],
    )
    .await?;
    Ok(result)
}

/// A number that no other message has, written as `randomUUID` of Node writes one.
fn uuid() -> Result<String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(Error::internal)?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]))
}

/// An address of the web, without a password in it: the list shows it to every owner.
fn address_of(input: &str) -> Result<String> {
    let refused = || {
        Error::wiki(
            400,
            "Give an address that starts with `https://` or `http://`, of at most 1000 letters, without a name and a password in it.",
        )
    };
    let url = url::Url::parse(trim(input)).map_err(|_| refused())?;
    if !matches!(url.scheme(), "https" | "http") || !url.username().is_empty() || url.password().is_some() || len16(url.as_str()) > 1000 {
        return Err(refused());
    }
    Ok(url.into())
}

/// Tells the addresses that listen that a change was published, proposed or rejected, for
/// [`crate::events::changed`].
///
/// # Errors
/// When the database refuses.
pub async fn changed(state: &AppState, change: i32, what: Change) -> Result<()> {
    state.part::<Webhooks>().changed(change, what).await
}

/// Tells the addresses that listen that someone commented, for [`crate::events::commented`].
///
/// # Errors
/// When the database refuses.
pub async fn commented(state: &AppState, comment: i32) -> Result<()> {
    state.part::<Webhooks>().commented(comment).await
}

/// The addresses of this module. Only the owner names the addresses that the wiki tells.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/webhooks", get(list).post(create))
        .route("/api/webhooks/{id}/test", post(test))
        .route("/api/webhooks/{id}", delete(remove))
}

async fn list(State(state): State<AppState>, User(user): User) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    Ok(reply::json(&json!({ "webhooks": state.part::<Webhooks>().list().await?, "events": EVENTS })))
}

#[derive(Deserialize)]
struct New {
    url: String,
    events: Vec<String>,
}

async fn create(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    let New { url, events } = input.read(&object([("url", string()), ("events", array(string()).max(10))]))?;
    Ok(reply::json(&state.part::<Webhooks>().create(&url, &events).await?))
}

async fn test(State(state): State<AppState>, User(user): User, Path(id): Path<String>) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    Ok(reply::json(&state.part::<Webhooks>().test(number(&id)?).await?))
}

async fn remove(State(state): State<AppState>, User(user): User, Path(id): Path<String>) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    state.part::<Webhooks>().remove(number(&id)?).await?;
    Ok(reply::json(&json!({})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_an_address_as_a_browser_writes_it() {
        // What `new URL(input.trim()).href` gives in Node for the same texts.
        for (given, kept) in [
            ("https://a.test", "https://a.test/"),
            (" https://A.test:443/x?y=1#z\n", "https://a.test/x?y=1#z"),
            ("http://a.test:8080/a b", "http://a.test:8080/a%20b"),
            ("HTTP://127.0.0.1/", "http://127.0.0.1/"),
            ("https://ação.test/é", "https://xn--ao-siap.test/%C3%A9"),
        ] {
            assert_eq!(address_of(given).ok().as_deref(), Some(kept), "{given}");
        }
        for refused in ["", "a.test", "//a.test/", "ws://a.test/", "https://u@a.test/", "https://:p@a.test/", "https://"] {
            assert_eq!(address_of(refused).map_err(|error| error.status()), Err(400), "{refused}");
        }
        let long = format!("https://a.test/{}", "x".repeat(985));
        assert_eq!(long.len(), 1000);
        assert!(address_of(&long).is_ok());
        assert!(address_of(&format!("{long}x")).is_err());
    }

    #[test]
    fn numbers_a_delivery_as_node_does() {
        let (one, other) = (uuid().unwrap_or_default(), uuid().unwrap_or_default());
        assert_ne!(one, other);
        assert_eq!(one.len(), 36);
        assert_eq!(one.split('-').map(str::len).collect::<Vec<_>>(), [8, 4, 4, 4, 12]);
        assert_eq!(&one[14..15], "4");
    }
}
