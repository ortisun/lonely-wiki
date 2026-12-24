//! What the tests of the server share: a database of its own for each test, and a way to ask
//! the application as a browser does.
//!
//! The tables are made once, in a template database, and each test gets a copy of it with
//! `create database ... template ...`, which takes a few milliseconds. The PostgreSQL to use is
//! the one of `TEST_DATABASE_URL`: `tools/test-db.sh` prints an address, and starts a container
//! when there is none.
//!
//! A test file says `mod kit;` and starts with `let kit = Kit::new().await;`.
#![allow(dead_code, clippy::missing_panics_doc, clippy::must_use_candidate)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request};
use http_body_util::BodyExt as _;
use lonely_wiki_server::app::app;
use lonely_wiki_server::config::Config;
use lonely_wiki_server::db::Db;
use lonely_wiki_server::migrations::MIGRATIONS;
use lonely_wiki_server::principals::{Kind, NewPrincipal, Principal, Principals, Role};
use lonely_wiki_server::state::AppState;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use tokio::sync::OnceCell;
use tokio_postgres::{Client, NoTls};
use tower::ServiceExt as _;

/// The address that the tests of the TypeScript give the wiki.
pub const BASE: &str = "http://wiki.test";
/// A password that the wiki takes.
pub const GOOD: &str = "correct horse battery";

static TEMPLATE: OnceCell<String> = OnceCell::const_new();
static MADE: AtomicU32 = AtomicU32::new(0);

fn server() -> String {
    std::env::var("TEST_DATABASE_URL")
        .ok()
        .filter(|url| !url.is_empty())
        .expect("TEST_DATABASE_URL is not set. Run the tests with: TEST_DATABASE_URL=\"$(tools/test-db.sh)\" cargo test --workspace")
}

/// A connection to the server of the tests, for the statements that make and drop databases.
async fn admin() -> Client {
    let (client, connection) = tokio_postgres::connect(&server(), NoTls).await.expect("the PostgreSQL of TEST_DATABASE_URL answers");
    tokio::spawn(connection);
    client
}

fn pool(database: &str, most: usize) -> Db {
    let mut config: tokio_postgres::Config = server().parse().expect("TEST_DATABASE_URL is the address of a PostgreSQL");
    config.dbname(database);
    Db::of(config, most).expect("a pool is built")
}

/// The name of the database that holds the tables of this list of migrations. A change of the
/// list makes another template, so an old one is never used.
async fn template() -> String {
    let mut hash = Sha256::new();
    for statements in MIGRATIONS {
        for statement in *statements {
            hash.update(statement.as_bytes());
            hash.update([0]);
        }
    }
    let hash: String = hash.finalize().iter().take(6).map(|byte| format!("{byte:02x}")).collect();
    let name = format!("lw_template_{hash}");
    let admin = admin().await;
    // Two test programs that start at once wait for one another here.
    admin.execute("select pg_advisory_lock(727002)", &[]).await.expect("the lock of the template is taken");
    let exists = !admin.query("select 1 from pg_database where datname = $1", &[&name]).await.expect("the databases are listed").is_empty();
    if !exists {
        let building = format!("{name}_new");
        // Each statement apart: a database is not made or dropped inside a transaction.
        admin
            .batch_execute(&format!("drop database if exists \"{building}\" with (force)"))
            .await
            .expect("what an earlier run left is dropped");
        admin.batch_execute(&format!("create database \"{building}\"")).await.expect("the template is created");
        let db = pool(&building, 1);
        db.migrate().await.expect("the migrations run");
        db.close();
        // The name is given once the tables are whole and nobody is connected.
        let mut renamed = Ok(());
        for _ in 0..50 {
            renamed = admin.batch_execute(&format!("alter database \"{building}\" rename to \"{name}\"")).await;
            if renamed.is_ok() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        renamed.expect("the template gets its name");
    }
    admin.execute("select pg_advisory_unlock(727002)", &[]).await.expect("the lock of the template is given back");
    name
}

/// A wiki for one test: a database of its own, the state and the application.
pub struct Kit {
    /// The state of the server.
    pub state: AppState,
    /// The application, asked without a network.
    pub app: Router,
    /// The clock that the principals read, which a test moves.
    pub now: Arc<AtomicI64>,
    database: String,
}

/// A moment in the middle of a step of the second factor, so that a test decides when the step
/// changes: `START` of `second-factor.test.ts`.
pub const START: i64 = 1_800_000_015_000;

impl Kit {
    /// A wiki with nothing in it, and no owner yet.
    pub async fn new() -> Self {
        Self::with(|_| {}).await
    }

    /// A wiki whose configuration a test changes before the application is built.
    pub async fn with(change: impl FnOnce(&mut Config)) -> Self {
        let template = TEMPLATE.get_or_init(template).await;
        let database = format!("lw_test_{}_{}", std::process::id(), MADE.fetch_add(1, Ordering::SeqCst));
        let admin = admin().await;
        admin
            .batch_execute(&format!("drop database if exists \"{database}\" with (force)"))
            .await
            .expect("what an earlier run left is dropped");
        admin
            .batch_execute(&format!("create database \"{database}\" template \"{template}\""))
            .await
            .expect("the database of the test is made");
        let db = pool(&database, 4);
        let mut config = Config::read(|_| None);
        config.web = PathBuf::from("/nowhere");
        config.address = BASE.to_owned();
        // A wiki that publishes keeps the pages of its stories in its data. Each test has a
        // folder of its own for them, and no compiler of stories unless it names one: what a
        // test answers does not depend on what the machine has beside the checkout.
        config.data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(&database);
        config.lonely_chart = None;
        change(&mut config);
        let now = Arc::new(AtomicI64::new(START));
        let read = Arc::clone(&now);
        let principals = Principals::with_clock(db.clone(), Arc::new(move || read.load(Ordering::SeqCst)));
        let state = AppState::with_principals(config, db, principals);
        let app = app(state.clone()).expect("the application is built");
        Self { state, app, now, database }
    }

    /// The people and the agents of this wiki.
    pub fn principals(&self) -> &Principals {
        self.state.principals()
    }

    /// The database of this wiki.
    pub fn db(&self) -> &Db {
        self.state.db()
    }

    /// Moves the clock of the principals forward.
    pub fn later(&self, milliseconds: i64) {
        self.now.fetch_add(milliseconds, Ordering::SeqCst);
    }

    /// The moment of the clock of the principals.
    pub fn time(&self) -> i64 {
        self.now.load(Ordering::SeqCst)
    }

    /// The token of the owner that the first run makes.
    pub async fn owner_token(&self) -> String {
        self.principals().owner_token(false).await.expect("the owner is made").expect("the first run gives a token")
    }

    /// A new access, with its token.
    pub async fn create(&self, name: &str, kind: Kind, role: Role, email: Option<&str>) -> (Principal, String) {
        let made = self
            .principals()
            .create(&NewPrincipal { name: name.to_owned(), kind, role, publish_under: Vec::new(), email: email.map(str::to_owned) })
            .await
            .expect("the access is made");
        (made.principal, made.token)
    }

    /// One request, with these headers and this body, and the whole answer.
    pub async fn send(&self, method: &str, path: &str, headers: &[(&str, &str)], body: Option<String>) -> Answer {
        let mut request = Request::builder().method(method).uri(path).header("host", "wiki.test");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request.body(body.map_or_else(Body::empty, Body::from)).expect("the request is one");
        let response = self.app.clone().oneshot(request).await.expect("the application answers");
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.expect("the answer has a body").to_bytes().to_vec();
        Answer { status: parts.status.as_u16(), headers: parts.headers, bytes }
    }

    /// A request as the screens send it, with a cookie: `ask` of `accounts.test.ts`. What is
    /// not a GET sends JSON, `{}` when the test gives no body.
    pub async fn ask(&self, method: &str, path: &str, cookie: &str, body: Option<Value>) -> Answer {
        self.ask_with(method, path, cookie, body, &[]).await
    }

    /// The same, with more headers.
    pub async fn ask_with(&self, method: &str, path: &str, cookie: &str, body: Option<Value>, more: &[(&str, &str)]) -> Answer {
        let mut headers: Vec<(&str, &str)> = more.to_vec();
        if !cookie.is_empty() {
            headers.push(("cookie", cookie));
        }
        if method == "GET" {
            return self.send(method, path, &headers, None).await;
        }
        headers.push(("content-type", "application/json"));
        self.send(method, path, &headers, Some(body.unwrap_or_else(|| json!({})).to_string())).await
    }

    /// A request with a token, as an agent and the tests of `groups.test.ts` send it. With a
    /// body it is a POST, without one a GET.
    pub async fn bearer(&self, token: &str, path: &str, body: Option<Value>) -> Answer {
        let method = if body.is_some() { "POST" } else { "GET" };
        self.bearer_as(method, token, path, body).await
    }

    /// The same, with the method that the test names.
    pub async fn bearer_as(&self, method: &str, token: &str, path: &str, body: Option<Value>) -> Answer {
        let authorization = format!("Bearer {token}");
        let mut headers = vec![("content-type", "application/json")];
        if !token.is_empty() {
            headers.push(("authorization", authorization.as_str()));
        }
        self.send(method, path, &headers, body.map(|body| body.to_string())).await
    }

    /// Signs in: `enter` of the tests of the TypeScript.
    pub async fn enter(&self, body: Value) -> Answer {
        self.ask("POST", "/api/session", "", Some(body)).await
    }

    /// Whether a cookie holds a session of a person: the status of an address that only a
    /// person who signed in reads. The tests of the TypeScript ask `/api/me` for this, which
    /// is not built yet.
    pub async fn session(&self, cookie: &str) -> u16 {
        self.ask("GET", "/api/people", cookie, None).await.status
    }

    /// Who a cookie signs in and their account, as `/api/me` of the TypeScript answers them:
    /// the principal, then the account. The address is not built yet, so this asks the
    /// principals what the address asks them.
    pub async fn me(&self, cookie: &str) -> Value {
        let token = cookie.split_once('=').map_or("", |(_, token)| token);
        let user = self.principals().by_token(token).await.expect("the database answers").expect("the cookie holds a session");
        let account = self.principals().account(user.id).await.expect("the database answers");
        let (Value::Object(mut me), Value::Object(account)) = (json!(user), json!(account)) else {
            panic!("a principal and an account are objects")
        };
        me.extend(account);
        Value::Object(me)
    }
}

impl Drop for Kit {
    fn drop(&mut self) {
        self.state.db().close();
        let database = std::mem::take(&mut self.database);
        // The data that the kit gave this wiki. A folder that a test named is the test's.
        let _ = std::fs::remove_dir_all(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(&database));
        // The test has its own runtime, which may be ending, so the database is dropped from another.
        let dropped = std::thread::spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
            runtime.block_on(async {
                if let Ok((client, connection)) = tokio_postgres::connect(&server(), NoTls).await {
                    tokio::spawn(connection);
                    let _ = client.batch_execute(&format!("drop database if exists \"{database}\" with (force)")).await;
                }
            });
        });
        let _ = dropped.join();
    }
}

/// What the application answered.
pub struct Answer {
    /// The status.
    pub status: u16,
    /// The headers.
    pub headers: HeaderMap,
    /// The body.
    pub bytes: Vec<u8>,
}

impl Answer {
    /// The body as text.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }

    /// The body as JSON.
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.bytes).unwrap_or_else(|_| panic!("the answer is JSON: {}", self.text()))
    }

    /// The message of a refusal.
    pub fn error(&self) -> String {
        self.json()["error"].as_str().unwrap_or_default().to_owned()
    }

    /// A header of the answer, or the empty text.
    pub fn header(&self, name: &str) -> &str {
        self.headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or("")
    }

    /// Every cookie that the answer sets, whole.
    pub fn set_cookies(&self) -> Vec<String> {
        self.headers.get_all("set-cookie").iter().filter_map(|value| value.to_str().ok()).map(str::to_owned).collect()
    }

    /// The first cookie that the answer sets, as a browser sends it back: `cookieOf` of
    /// `accounts.test.ts`.
    pub fn cookie(&self) -> String {
        self.set_cookies().first().and_then(|cookie| cookie.split(';').next()).unwrap_or("").to_owned()
    }

    /// The cookies that the answer sets, as a browser would send them back. One that is
    /// deleted is left out: `cookiesOf` of `second-factor.test.ts`.
    pub fn cookies(&self) -> String {
        let kept: Vec<String> = self
            .set_cookies()
            .iter()
            .filter_map(|cookie| cookie.split(';').next().map(str::to_owned))
            .filter(|cookie| !cookie.ends_with('='))
            .collect();
        kept.join("; ")
    }
}
