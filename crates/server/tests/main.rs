//! The program `lonely-wiki` as someone starts it: its flags, each line that it prints and in
//! which order, how it ends and with which code. The lines and their order are those that the
//! Node server printed: each test was written from its code and from a run of it.
//!
//! Each test starts the program that cargo built, with a database of its own, a port that was
//! free and an environment that holds nothing of the machine but `PATH`. What the program
//! prints goes to two files, which the test reads. The last test is of the flag
//! `--files-to-storage`.
//!
//! The signals are those of Unix, so the tests are too.

#![cfg(unix)]
#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;
mod network;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Request as Asked, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse as _, Response};
use kit::Kit;
use lonely_wiki_core::js::Pattern;
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::fetch::{self, Keep, Request};
use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;
use serde_json::{Value, json};

const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

const NO_STORIES: &str =
    "The command line of lonely-chart was not found: stories are saved but not checked or played. Set LONELY_CHART_BIN.";
const NO_DRAWIO: &str = "DRAWIO_URL is not set: draw.io diagrams show their words only.";
const NO_MAIL: &str = "SMTP_URL and MAIL_FROM are not set: the wiki sends no email.";

static MADE: AtomicU32 = AtomicU32::new(0);

/// A folder of the test, taken away with it.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let folder =
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("main-{}-{}", std::process::id(), MADE.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The address of the database of a kit, as an installation writes it in `DATABASE_URL`.
async fn database(kit: &Kit) -> String {
    let name: String = kit.db().one("select current_database()::text", &[]).await.unwrap().get(0);
    let mut url = url::Url::parse(&std::env::var("TEST_DATABASE_URL").unwrap()).unwrap();
    url.set_path(&name);
    url.to_string()
}

/// A port of this machine that nobody listens on now.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// The program, started once.
struct Program {
    child: Child,
    port: u16,
    out: PathBuf,
    err: PathBuf,
}

/// What the program printed, and how it ended.
struct Ended {
    code: Option<i32>,
    out: Vec<String>,
    err: String,
    took: Duration,
}

impl Program {
    /// Starts the program with these flags and this environment, and nothing else of the
    /// machine but `PATH`. A test that does not name a compiler of stories has none.
    fn start(scratch: &Scratch, flags: &[&str], variables: &[(&str, &str)]) -> Self {
        let run = MADE.fetch_add(1, Ordering::SeqCst);
        let (out, err) = (scratch.at(&format!("out-{run}")), scratch.at(&format!("err-{run}")));
        let port = variables.iter().find(|(name, _)| *name == "PORT").map_or_else(free_port, |(_, port)| port.parse().unwrap_or(0));
        let mut environment: BTreeMap<&str, String> = BTreeMap::from([
            ("PORT", port.to_string()),
            ("WIKI_DATA", scratch.at("data").display().to_string()),
            ("WIKI_WEB", "/nowhere".to_owned()),
            ("LONELY_CHART_BIN", "/nowhere/lonely-chart".to_owned()),
        ]);
        if let Ok(path) = std::env::var("PATH") {
            environment.insert("PATH", path);
        }
        for (name, value) in variables {
            environment.insert(name, (*value).to_owned());
        }
        let child = Command::new(env!("CARGO_BIN_EXE_lonely-wiki"))
            .args(flags)
            .env_clear()
            .envs(environment)
            .current_dir(&scratch.0)
            .stdin(Stdio::null())
            .stdout(std::fs::File::create(&out).unwrap())
            .stderr(std::fs::File::create(&err).unwrap())
            .spawn()
            .unwrap();
        Self { child, port, out, err }
    }

    fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn printed(&self) -> Vec<String> {
        std::fs::read_to_string(&self.out).unwrap().lines().map(str::to_owned).collect()
    }

    /// Waits until the program says that it answers. A program that ends first fails the test.
    async fn answers(&mut self) {
        let until = Instant::now() + Duration::from_secs(60);
        let first = format!("lonely-wiki is at {}", self.address());
        while !self.printed().contains(&first) {
            if let Some(status) = self.child.try_wait().unwrap() {
                panic!("the program ended with {status}: {}", std::fs::read_to_string(&self.err).unwrap());
            }
            assert!(Instant::now() < until, "the program did not start");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The token of the address that the program printed for the owner.
    fn token(&self) -> Option<String> {
        let start = format!("Sign in as the owner: {}/sign-in#", self.address());
        self.printed().iter().find_map(|line| line.strip_prefix(&start).map(str::to_owned))
    }

    /// One request to the program, with a token: the status, and the JSON that it answered.
    async fn ask(&self, token: &str, path: &str) -> (u16, Value) {
        let mut request = Request::get(format!("{}{path}", self.address())).keep(Keep::AtMost(8 << 20));
        if !token.is_empty() {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let answer = (fetch::sender())(request).await.unwrap();
        (answer.status, answer.json().unwrap_or(Value::Null))
    }

    fn signal(&self, signal: Signal) {
        kill(Pid::from_raw(i32::try_from(self.child.id()).unwrap()), signal).unwrap();
    }

    /// Waits for the program to end, and reads what it printed.
    async fn ended(mut self) -> Ended {
        let (started, until) = (Instant::now(), Instant::now() + Duration::from_secs(60));
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < until, "the program did not end");
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        Ended { code: status.code(), out: self.printed(), err: std::fs::read_to_string(&self.err).unwrap(), took: started.elapsed() }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn masked(lines: &[String]) -> Vec<String> {
    let token = Pattern::new("lw_[A-Za-z0-9_-]+", "g");
    lines.iter().map(|line| token.replace_all(line, |_| "lw_TOKEN".to_owned()).into_owned()).collect()
}

fn paths(documents: &Value) -> Vec<&str> {
    documents.as_array().unwrap().iter().map(|one| one["path"].as_str().unwrap()).collect()
}

// ---------------------------------------------------------------------------------------------
// What it prints when it starts, and how it stops.

#[tokio::test]
async fn prints_the_lines_of_the_node_server_in_their_order_and_the_first_address_of_the_owner_once() {
    let (kit, scratch) = (Kit::new().await, Scratch::new());
    let url = database(&kit).await;
    let mut first = Program::start(&scratch, &[], &[("DATABASE_URL", &url)]);
    first.answers().await;
    let token = first.token().unwrap();
    assert!(token.starts_with("lw_"));
    assert_eq!(first.ask(&token, "/api/me").await.1["role"], json!("owner"));
    assert_eq!(first.ask("", "/api/me").await.0, 401);
    first.signal(Signal::SIGTERM);
    let ended = first.ended().await;
    assert_eq!(ended.code, Some(0), "{}", ended.err);
    let address = ended.out[0].strip_prefix("lonely-wiki is at ").unwrap().to_owned();
    assert_eq!(
        masked(&ended.out),
        [
            format!("lonely-wiki is at {address}"),
            format!("Sign in as the owner: {address}/sign-in#lw_TOKEN"),
            NO_STORIES.to_owned(),
            NO_DRAWIO.to_owned(),
            NO_MAIL.to_owned()
        ]
    );
    // The token is printed, and is in no log.
    assert!(!ended.err.contains(&token), "the log holds the token");

    // The second start prints no address: the token of the owner was shown once. What the
    // installation names takes its line away, and an empty `DRAWIO_URL` names nothing.
    let mut second = Program::start(&scratch, &[], &[("DATABASE_URL", &url), ("DRAWIO_URL", "")]);
    second.answers().await;
    assert_eq!(second.ask(&token, "/api/me").await.0, 200);
    second.signal(Signal::SIGINT);
    let ended = second.ended().await;
    assert_eq!(ended.code, Some(0), "{}", ended.err);
    assert_eq!(ended.out[1..], [NO_STORIES.to_owned(), NO_DRAWIO.to_owned(), NO_MAIL.to_owned()]);

    let named = [("DATABASE_URL", url.as_str()), ("DRAWIO_URL", "https://draw.example.com"), ("WIKI_URL", "https://wiki.example.com/")];
    let mut third = Program::start(&scratch, &["--sign-in"], &named);
    let until = Instant::now() + Duration::from_secs(60);
    while third.printed().len() < 4 {
        assert!(Instant::now() < until && third.child.try_wait().unwrap().is_none(), "the program did not start");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // `--sign-in` gives the owner a new address, at the address of `WIKI_URL`, and ends the old one.
    assert_eq!(third.ask(&token, "/api/me").await.0, 401);
    third.signal(Signal::SIGTERM);
    let ended = third.ended().await;
    assert_eq!(
        masked(&ended.out),
        [
            "lonely-wiki is at https://wiki.example.com".to_owned(),
            "Sign in as the owner: https://wiki.example.com/sign-in#lw_TOKEN".to_owned(),
            NO_STORIES.to_owned(),
            NO_MAIL.to_owned()
        ]
    );
}

#[tokio::test]
async fn ends_with_0_two_seconds_after_a_signal_when_a_connection_stays_open() {
    use std::io::Write as _;
    let (kit, scratch) = (Kit::new().await, Scratch::new());
    let url = database(&kit).await;
    let mut program = Program::start(&scratch, &[], &[("DATABASE_URL", &url)]);
    program.answers().await;
    // A request that never ends, which would hold the close for ever.
    let mut open = std::net::TcpStream::connect(("127.0.0.1", program.port)).unwrap();
    open.write_all(b"GET /api/sign-in HTTP/1.1\r\nhost: wiki.test\r\n").unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    program.signal(Signal::SIGTERM);
    // Nobody new is answered while it closes.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(std::net::TcpStream::connect(("127.0.0.1", program.port)).is_err(), "the program still listens");
    let ended = program.ended().await;
    assert_eq!(ended.code, Some(0), "{}", ended.err);
    assert!(ended.took > Duration::from_millis(1200) && ended.took < Duration::from_secs(10), "{:?}", ended.took);
    drop(open);
}

#[tokio::test]
async fn ends_with_1_and_a_sentence_when_it_is_asked_to_stop_before_it_listens() {
    let scratch = Scratch::new();
    // A database that takes the connection and never answers, so the program waits for it.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("postgres://wiki:a-secret-of-the-test@127.0.0.1:{}/wiki", silent.local_addr().unwrap().port());
    for signal in [Signal::SIGTERM, Signal::SIGINT] {
        let program = Program::start(&scratch, &[], &[("DATABASE_URL", &url)]);
        let (connection, _) = silent.accept().unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        program.signal(signal);
        let ended = program.ended().await;
        // It ends itself, where a program that waited for no signal would be ended by it.
        assert_eq!((ended.code, ended.out.len()), (Some(1), 0), "{signal}: {}", ended.err);
        assert_eq!(ended.err.trim_end(), "The wiki was asked to stop before it listened.");
        assert!(ended.took < Duration::from_secs(2), "{:?}", ended.took);
        drop(connection);
    }
}

#[tokio::test]
async fn says_why_it_does_not_start_and_ends_with_1() {
    let (kit, scratch) = (Kit::new().await, Scratch::new());
    let url = database(&kit).await;

    // No database.
    let ended = Program::start(&scratch, &[], &[]).ended().await;
    assert_eq!((ended.code, ended.out.len()), (Some(1), 0));
    assert!(ended.err.starts_with("DATABASE_URL is not set."), "{}", ended.err);
    let ended = Program::start(&scratch, &[], &[("DATABASE_URL", "")]).ended().await;
    assert_eq!((ended.code, ended.out.len()), (Some(1), 0));

    // A database that does not answer, and an address that is not one: each has a password,
    // which is not printed. The PostgreSQL of the tests asks for no password, so one that
    // refuses a password is not asked here.
    let nowhere = format!("postgres://wiki:a-secret-of-the-test@127.0.0.1:{}/wiki", free_port());
    for address in [nowhere.as_str(), "not an address a-secret-of-the-test"] {
        let ended = Program::start(&scratch, &[], &[("DATABASE_URL", address)]).ended().await;
        assert_eq!((ended.code, ended.out.len()), (Some(1), 0), "{address}");
        assert!(!ended.err.is_empty() && !ended.err.contains("a-secret-of-the-test"), "{}", ended.err);
    }

    // A port that is not one. The program does not start, and says why.
    for port in ["abc", "70000", "47.5"] {
        let ended = Program::start(&scratch, &[], &[("DATABASE_URL", &url), ("PORT", port)]).ended().await;
        assert_eq!((ended.code, ended.out.len()), (Some(1), 0), "{port}");
        assert_eq!(
            ended.err.trim_end(),
            format!("PORT is `{port}`, which is not a port. Choose a number from 1 to 65535, such as PORT=4790."),
        );
    }

    // A port that another program uses.
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let ended = Program::start(&scratch, &[], &[("DATABASE_URL", &url), ("PORT", &port)]).ended().await;
    assert_eq!((ended.code, ended.out.len()), (Some(1), 0));
    assert_eq!(ended.err.trim_end(), format!("Another program uses the port {port}. Choose one with PORT, such as PORT=4790."));
}

#[tokio::test]
async fn makes_no_owner_and_forgets_nothing_when_the_port_is_taken_so_the_next_start_prints_the_address() {
    let (kit, scratch) = (Kit::new().await, Scratch::new());
    let url = database(&kit).await;
    let owners = || async {
        let count: i64 = kit.db().one("select count(*) from principals where role = 'owner'", &[]).await.unwrap().get(0);
        count
    };
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let refusal = format!("Another program uses the port {port}. Choose one with PORT, such as PORT=4790.");

    // The first start of a wiki, on a port that is taken: it says why, and makes no owner
    // whose address nobody would ever read.
    let ended = Program::start(&scratch, &[], &[("DATABASE_URL", &url), ("PORT", &port)]).ended().await;
    assert_eq!((ended.code, ended.out.len(), ended.err.trim_end()), (Some(1), 0, refusal.as_str()));
    assert_eq!(owners().await, 0);

    // The next start, on a free port, is still the first one: it prints the address, once.
    let mut first = Program::start(&scratch, &[], &[("DATABASE_URL", &url)]);
    first.answers().await;
    let token = first.token().expect("the first start that listens prints the address of the owner");
    assert_eq!(first.ask(&token, "/api/me").await.1["role"], json!("owner"));
    first.signal(Signal::SIGTERM);
    let ended = first.ended().await;
    assert_eq!(ended.code, Some(0), "{}", ended.err);
    assert_eq!(masked(&ended.out).iter().filter(|line| line.starts_with("Sign in as the owner: ")).count(), 1);
    assert!(!ended.err.contains(&token), "the log holds the token");
    assert_eq!(owners().await, 1);

    // `--sign-in` on a port that is taken forgets nothing: the address that the owner has still opens the wiki.
    let ended = Program::start(&scratch, &["--sign-in"], &[("DATABASE_URL", &url), ("PORT", &port)]).ended().await;
    assert_eq!((ended.code, ended.out.len(), ended.err.trim_end()), (Some(1), 0, refusal.as_str()));
    assert!(!ended.err.contains("lw_"), "the log holds a token");
    assert_eq!(kit.bearer(&token, "/api/me", None).await.status, 200);

    // `--example` on a port that is taken fills nothing.
    let (empty, apart) = (Kit::new().await, Scratch::new());
    let ended =
        Program::start(&apart, &["--example", "--sign-in"], &[("DATABASE_URL", &database(&empty).await), ("PORT", &port)]).ended().await;
    assert_eq!((ended.code, ended.out.len(), ended.err.trim_end()), (Some(1), 0, refusal.as_str()));
    let rows: i64 =
        empty.db().one("select (select count(*) from principals) + (select count(*) from documents)", &[]).await.unwrap().get(0);
    assert_eq!(rows, 0);
    drop(taken);
}

#[tokio::test]
async fn cuts_a_statement_at_the_limit_of_time_that_the_installation_names_and_goes_on() {
    let (kit, scratch) = (Kit::new().await, Scratch::new());
    let url = database(&kit).await;
    let mut program = Program::start(&scratch, &[], &[("DATABASE_URL", &url), ("STATEMENT_TIMEOUT_SECONDS", "0.4")]);
    program.answers().await;
    let token = program.token().unwrap();
    assert_eq!(program.ask(&token, "/api/webhooks").await.0, 200);
    // Another program holds the table of the webhooks, so the statement that reads it waits.
    let holding = kit.db().begin().await.unwrap();
    holding.run("lock table webhooks in access exclusive mode").await.unwrap();
    let started = Instant::now();
    let (status, answer) = program.ask(&token, "/api/webhooks").await;
    assert!(started.elapsed() >= Duration::from_millis(400) && started.elapsed() < Duration::from_secs(15), "{:?}", started.elapsed());
    assert_eq!((status, &answer["error"]), (500, &json!("The wiki failed to answer. The error is in its log.")));
    // Meanwhile, and afterward, the server answers.
    assert_eq!(program.ask(&token, "/api/documents").await.0, 200);
    holding.rollback().await.unwrap();
    assert_eq!(program.ask(&token, "/api/webhooks").await.0, 200);
    program.signal(Signal::SIGTERM);
    let ended = program.ended().await;
    assert_eq!(ended.code, Some(0), "{}", ended.err);
    // The log names the setting, and holds no token.
    assert!(ended.err.contains("STATEMENT_TIMEOUT_SECONDS") && ended.err.contains("statement timeout"), "{}", ended.err);
    assert!(!ended.err.contains(&token), "the log holds the token");
}

#[tokio::test]
async fn prints_only_a_new_address_for_the_owner_with_new_owner_address() {
    let (kit, scratch) = (Kit::new().await, Scratch::new());
    let url = database(&kit).await;
    let before = kit.owner_token().await;
    let named = [("DATABASE_URL", url.as_str()), ("WIKI_URL", "https://wiki.example.com")];
    // `--example` and `--files-to-storage` change nothing: this flag is read first.
    let program = Program::start(&scratch, &["--files-to-storage", "--example", "--new-owner-address"], &named);
    let port = program.port;
    let ended = program.ended().await;
    assert_eq!(ended.code, Some(0), "{}", ended.err);
    assert_eq!(masked(&ended.out), ["Sign in as the owner: https://wiki.example.com/sign-in#lw_TOKEN"]);
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
    let token = ended.out[0].split_once('#').unwrap().1;
    assert_eq!(kit.bearer(token, "/api/me", None).await.status, 200);
    assert_eq!(kit.bearer(&before, "/api/me", None).await.status, 401);
    assert_eq!(kit.bearer(token, "/api/documents", None).await.text(), "[]");
}

// ---------------------------------------------------------------------------------------------
// `--example`

#[tokio::test]
async fn fills_a_wiki_with_the_example_in_a_folder_apart_and_without_a_mirror() {
    let (kit, scratch) = (Kit::new().await, Scratch::new());
    let url = database(&kit).await;
    let mirror = scratch.at("mirror");
    let named = [("DATABASE_URL", url.as_str()), ("WIKI_MIRROR", mirror.to_str().unwrap())];
    let mut program = Program::start(&scratch, &["--example", "--sign-in"], &named);
    program.answers().await;
    // The example is there when the program says that it answers.
    let token = program.token().unwrap();
    let (status, documents) = program.ask(&token, "/api/documents").await;
    assert_eq!((status, documents.as_array().unwrap().len()), (200, 15));
    assert!(paths(&documents).contains(&"concepts/Authorization.md"));
    let (_, waiting) = program.ask(&token, "/api/changes?status=proposed").await;
    assert_eq!(waiting.as_array().unwrap().len(), 1);
    assert_eq!((&waiting[0]["author"], &waiting[0]["author_kind"]), (&json!("example-agent"), &json!("agent")));
    // No mirror, whatever `WIKI_MIRROR` says: the example is not what the installation copies.
    assert_eq!(program.ask(&token, "/api/upkeep").await.1["mirror"], json!(""));
    program.signal(Signal::SIGTERM);
    let ended = program.ended().await;
    assert_eq!(ended.code, Some(0), "{}", ended.err);
    assert_eq!(
        masked(&ended.out)[1],
        format!("Sign in as the owner: http://127.0.0.1:{}/sign-in#lw_TOKEN", ended.out[0].rsplit(':').next().unwrap())
    );
    assert_eq!(ended.out.len(), 5);
    assert!(!mirror.exists(), "the example was copied to the mirror");
    assert!(!ended.err.contains(&token));

    // A second start leaves the example as it is, and `--sign-in` prints a new address.
    let mut again = Program::start(&scratch, &["--example", "--sign-in"], &named);
    again.answers().await;
    let other = again.token().unwrap();
    assert_ne!(other, token);
    assert_eq!(again.ask(&token, "/api/me").await.0, 401);
    assert_eq!(again.ask(&other, "/api/documents").await.1.as_array().unwrap().len(), 15);
    assert_eq!(again.ask(&other, "/api/changes").await.1.as_array().unwrap().len(), 2);
    again.signal(Signal::SIGINT);
    assert_eq!(again.ended().await.code, Some(0));
}

/// What the database holds of the owner and of the wiki, to see that nothing changed.
async fn held(kit: &Kit) -> Value {
    kit.db()
        .one(
            "select json_build_object(
                'owners', (select json_agg(json_build_array(id, name, token_hash, password_hash) order by id) from principals where role = 'owner'),
                'principals', (select count(*) from principals),
                'sessions', (select count(*) from sessions),
                'changes', (select count(*) from changes),
                'documents', (select count(*) from documents),
                'settings', (select count(*) from settings))::text",
            &[],
        )
        .await
        .map(|row| serde_json::from_str(row.get::<_, &str>(0)).unwrap())
        .unwrap()
}

#[tokio::test]
async fn refuses_with_example_a_database_that_holds_another_wiki_and_changes_nothing_in_it() {
    let scratch = Scratch::new();
    // A wiki that is used: its owner signs in with a password, and a page is published.
    let used = Kit::new().await;
    let first = used.enter(json!({ "token": used.owner_token().await })).await;
    let account = json!({ "email": "ana@wiki.test", "password": "a long password of the test" });
    let chosen = used.ask("POST", "/api/account", &first.cookie(), Some(account)).await;
    assert_eq!(chosen.status, 200, "{}", chosen.text());
    let cookie = chosen.cookie();
    let page = json!({ "message": "A page of a real wiki", "publish": true, "edits": [{ "action": "write", "path": "Home.md", "content": "# Ours\n" }] });
    assert_eq!(used.ask("POST", "/api/changes", &cookie, Some(page)).await.status, 200);
    // A wiki that nobody wrote in yet: an owner, and no document. It would have been filled.
    let new = Kit::new().await;
    new.owner_token().await;

    for kit in [&used, &new] {
        let url = database(kit).await;
        let before = held(kit).await;
        let program = Program::start(&scratch, &["--example", "--sign-in"], &[("DATABASE_URL", &url)]);
        let port = program.port;
        let ended = program.ended().await;
        assert_eq!((ended.code, ended.out.len()), (Some(1), 0), "{}", ended.err);
        assert!(ended.err.starts_with("The database of DATABASE_URL holds a wiki that is not the example"), "{}", ended.err);
        assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
        // The owner, the password, the sessions and the documents are as they were.
        assert_eq!(held(kit).await, before);
        assert!(!scratch.at("data/example").exists(), "the refused example made its folder");
    }
    // The owner is still signed in, and still signs in with the password of before.
    assert_eq!(used.session(&cookie).await, 200);
    assert_eq!(used.enter(json!({ "email": "ana@wiki.test", "password": "a long password of the test" })).await.status, 200);
    assert_eq!(paths(&used.ask("GET", "/api/documents", &cookie, None).await.json()), ["Home.md"]);
}

#[tokio::test]
async fn knows_the_example_by_its_mark_and_an_example_of_before_the_mark_by_what_it_holds() {
    let (kit, scratch) = (Kit::new().await, Scratch::new());
    let url = database(&kit).await;
    let named = [("DATABASE_URL", url.as_str())];
    let marks = async || -> i64 {
        kit.db().one("select count(*) from settings where key = 'example' and value = 'yes'", &[]).await.unwrap().get(0)
    };
    // A database that nobody used is marked, and filled.
    assert_eq!(marks().await, 0);
    let mut program = Program::start(&scratch, &["--example"], &named);
    program.answers().await;
    program.signal(Signal::SIGTERM);
    assert_eq!(program.ended().await.code, Some(0));
    assert_eq!(marks().await, 1);
    // The change that the mark is found by, when it is absent, is the one that `fill` wrote.
    let first: String = kit.db().one("select message from changes order by id limit 1", &[]).await.unwrap().get(0);
    assert_eq!(first, "Add the example about card payments");

    // An example that the Node server filled, or an earlier build of this one, has no mark.
    // It is known by its first change and its agent, and marked.
    kit.db().execute("delete from settings where key = 'example'", &[]).await.unwrap();
    let mut program = Program::start(&scratch, &["--example", "--sign-in"], &named);
    program.answers().await;
    let token = program.token().unwrap();
    assert_eq!(program.ask(&token, "/api/documents").await.1.as_array().unwrap().len(), 15);
    program.signal(Signal::SIGTERM);
    assert_eq!(program.ended().await.code, Some(0));
    assert_eq!(marks().await, 1);

    // With the mark it stays the example whatever people did to it afterward.
    kit.db().execute("update principals set name = 'renamed' where name = 'example-agent'", &[]).await.unwrap();
    let mut program = Program::start(&scratch, &["--example"], &named);
    program.answers().await;
    program.signal(Signal::SIGTERM);
    assert_eq!(program.ended().await.code, Some(0));
    // No address shows the mark: the settings of the owner are the name, the logo and the menu.
    assert!(!kit.bearer(&token, "/api/settings", None).await.text().contains("example"));
}

// ---------------------------------------------------------------------------------------------
// `--health`

#[tokio::test]
async fn says_with_health_whether_the_server_of_this_machine_answers() {
    let (kit, scratch) = (Kit::new().await, Scratch::new());
    let url = database(&kit).await;
    let mut program = Program::start(&scratch, &[], &[("DATABASE_URL", &url)]);
    program.answers().await;
    let port = program.port.to_string();
    // It needs no database of its own, and reads no other flag: nothing is filled or reset.
    let before = held(&kit).await;
    for host in ["0.0.0.0", "127.0.0.1"] {
        let ended = Program::start(&scratch, &["--health", "--example", "--sign-in"], &[("PORT", &port), ("HOST", host)]).ended().await;
        assert_eq!((ended.code, ended.out.len(), ended.err.as_str()), (Some(0), 0, ""), "{host}");
    }
    assert_eq!(held(&kit).await, before);
    program.signal(Signal::SIGTERM);
    assert_eq!(program.ended().await.code, Some(0));

    // Nobody listens.
    let ended = Program::start(&scratch, &["--health"], &[("PORT", &port)]).ended().await;
    assert_eq!((ended.code, ended.out.len()), (Some(1), 0));
    assert!(ended.err.starts_with(&format!("The wiki at 127.0.0.1:{port} is not well: ")), "{}", ended.err);

    // A server whose database is gone answers 500, which is not well.
    let app = Router::new().route("/health", axum::routing::get(|| async { StatusCode::INTERNAL_SERVER_ERROR }));
    let address = network::listen(app).await;
    let port = address.rsplit(':').next().unwrap().to_owned();
    let ended = Program::start(&scratch, &["--health"], &[("PORT", &port)]).ended().await;
    assert_eq!(ended.code, Some(1));
    assert_eq!(
        ended.err.trim_end(),
        format!("The wiki at 127.0.0.1:{port} is not well: it answered `HTTP/1.1 500 Internal Server Error`.")
    );
}

/// The command line of lonely-chart, where the configuration of the server finds it.
fn compiler() -> Option<PathBuf> {
    let named = std::env::var("LONELY_CHART_BIN").ok().map(PathBuf::from);
    let beside = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../lonely-chart/target/release/lonely-chart");
    named.or(Some(beside)).filter(|file| file.exists())
}

#[tokio::test]
async fn keeps_the_stories_of_the_example_in_the_folder_example_of_the_data() {
    let Some(compiler) = compiler() else {
        eprintln!("skipped: the command line of lonely-chart was not found. Set LONELY_CHART_BIN.");
        return;
    };
    let (kit, scratch) = (Kit::new().await, Scratch::new());
    let url = database(&kit).await;
    let named = [("DATABASE_URL", url.as_str()), ("LONELY_CHART_BIN", compiler.to_str().unwrap())];
    let mut program = Program::start(&scratch, &["--example"], &named);
    program.answers().await;
    program.signal(Signal::SIGTERM);
    let ended = program.ended().await;
    assert_eq!(ended.code, Some(0), "{}", ended.err);
    // With a compiler the line about it is not printed, and what it built is in `data/example`.
    assert!(!ended.out.contains(&NO_STORIES.to_owned()));
    assert!(scratch.at("data/example/stories").is_dir(), "the stories are not in data/example");
    assert!(!scratch.at("data/stories").exists(), "the stories of the example are in the data of the wiki");
}

// ---------------------------------------------------------------------------------------------
// `--files-to-storage`

/// A bucket in memory that keeps what is put and gives it back, and counts what it is asked.
#[derive(Clone, Default)]
struct Bucket {
    held: Arc<Mutex<BTreeMap<String, Bytes>>>,
    unsigned: Arc<Mutex<u32>>,
}

impl Bucket {
    async fn open() -> (Self, String) {
        async fn answer(State(bucket): State<Bucket>, request: Asked) -> Response {
            let (parts, body) = request.into_parts();
            let signed = parts.headers.get("authorization").and_then(|value| value.to_str().ok()).unwrap_or_default();
            if !signed.starts_with("AWS4-HMAC-SHA256 Credential=key-of-the-wiki/") {
                *bucket.unsigned.lock().unwrap() += 1;
                return (StatusCode::FORBIDDEN, "<Error><Code>SignatureDoesNotMatch</Code></Error>").into_response();
            }
            let url = parts.uri.to_string();
            if parts.method == "PUT" {
                let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
                bucket.held.lock().unwrap().insert(url, bytes);
                return StatusCode::OK.into_response();
            }
            let found = bucket.held.lock().unwrap().get(&url).cloned();
            found.map_or_else(
                || (StatusCode::NOT_FOUND, "<Error><Code>NoSuchKey</Code></Error>").into_response(),
                |bytes| bytes.into_response(),
            )
        }
        let bucket = Self::default();
        let address = network::listen(Router::new().fallback(answer).with_state(bucket.clone())).await;
        (bucket, address)
    }
}

/// A test that the Node server had for its storage, "moves there what the database held
/// before, and says so when the storage is gone", asked of the flag.
#[tokio::test]
async fn moves_to_the_storage_what_the_database_held_before_and_ends() {
    let (kit, scratch) = (Kit::new().await, Scratch::new());
    let url = database(&kit).await;
    let owner = kit.owner_token().await;
    let image = json!({ "message": "Before", "publish": true, "edits": [{ "action": "write", "path": "old.png", "content": PIXEL }] });
    assert_eq!(kit.bearer(&owner, "/api/changes", Some(image)).await.status, 200);
    let kept = || async {
        let row = kit.db().one("select content from revisions where path = 'old.png'", &[]).await.unwrap();
        row.get::<_, String>(0)
    };
    assert_eq!(kept().await, PIXEL);

    // A wiki without a storage says so, moves nothing, and does not listen.
    let program = Program::start(&scratch, &["--files-to-storage"], &[("DATABASE_URL", &url)]);
    let ended = program.ended().await;
    assert_eq!((ended.code, ended.out.len()), (Some(1), 0));
    assert_eq!(ended.err.trim_end(), "The wiki has no storage of files. Set FILES_URL, FILES_KEY_ID and FILES_SECRET.");
    assert_eq!(kept().await, PIXEL);

    let (bucket, address) = Bucket::open().await;
    let files = format!("{address}/wiki/files/");
    let name = format!("{}/wiki/files", address.trim_start_matches("http://"));
    let named =
        [("DATABASE_URL", url.as_str()), ("FILES_URL", files.as_str()), ("FILES_KEY_ID", "key-of-the-wiki"), ("FILES_SECRET", "hush")];
    for moved in [1, 0] {
        let program = Program::start(&scratch, &["--files-to-storage"], &named);
        let port = program.port;
        let ended = program.ended().await;
        assert_eq!(ended.code, Some(0), "{}", ended.err);
        assert_eq!(ended.out, [format!("Moved {moved} versions of images and files to {name}.")]);
        assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
    }
    let reference = kept().await;
    assert!(reference.starts_with("blob:sha256:"), "{reference}");
    assert_eq!(bucket.held.lock().unwrap().len(), 1);
    assert_eq!(*bucket.unsigned.lock().unwrap(), 0);
    // The wiki without the storage does not have the bytes any more, and says where they are.
    let gone = kit.bearer(&owner, "/api/document?path=old.png", None).await;
    assert_eq!(
        (gone.status, gone.error().as_str()),
        (502, "This file is in a storage of files, and the wiki has none now. Set FILES_URL as it was.")
    );
    // A server with the storage reads them, and says at its start where they are kept.
    let mut program = Program::start(&scratch, &[], &named);
    program.answers().await;
    assert_eq!(program.ask(&owner, "/api/document?path=old.png").await.1["content"], json!(PIXEL));
    program.signal(Signal::SIGTERM);
    let ended = program.ended().await;
    assert_eq!(ended.out.last().unwrap(), &format!("Images and files are kept at {name}."));
    assert!(!ended.out.concat().contains("hush") && !ended.err.contains("hush"));

    // An address that is not one: nothing is moved and the program says why.
    let wrong =
        [("DATABASE_URL", url.as_str()), ("FILES_URL", "not an address"), ("FILES_KEY_ID", "key-of-the-wiki"), ("FILES_SECRET", "hush")];
    let ended = Program::start(&scratch, &["--files-to-storage"], &wrong).ended().await;
    assert_eq!((ended.code, ended.out.len()), (Some(1), 0));
    assert!(ended.err.starts_with("FILES_URL is not an address"), "{}", ended.err);
}

#[tokio::test]
async fn otlp_exports_correlated_redacted_signals_and_flushes_on_stop() {
    use opentelemetry_proto::tonic::collector::{
        logs::v1::ExportLogsServiceRequest, metrics::v1::ExportMetricsServiceRequest, trace::v1::ExportTraceServiceRequest,
    };
    use prost::Message as _;

    let packets = Arc::new(Mutex::new(Vec::new()));
    let received = packets.clone();
    let endpoint = network::listen(Router::new().fallback(move |uri: axum::http::Uri, body: Bytes| async move {
        received.lock().unwrap().push((uri.path().to_owned(), body));
        StatusCode::OK
    }))
    .await;
    let (kit, scratch) = (Kit::new().await, Scratch::new());
    let url = database(&kit).await;
    let mut wiki = Program::start(
        &scratch,
        &[],
        &[
            ("DATABASE_URL", &url),
            ("OTEL_EXPORTER_OTLP_ENDPOINT", &endpoint),
            ("OTEL_SERVICE_NAME", "wiki-test"),
            ("HODOR_ISSUER", &endpoint),
            ("HODOR_CLIENT_SECRET", "private-client-sentinel"),
        ],
    );
    wiki.answers().await;
    let token = wiki.token().unwrap();
    let request = Request::get(format!("{}/health?token=private-query-sentinel", wiki.address()))
        .header("traceparent", "00-11111111111111111111111111111111-2222222222222222-01")
        .header("cookie", "session=private-cookie-sentinel")
        .header("authorization", format!("Bearer {token}"));
    assert_eq!(fetch::sender()(request).await.unwrap().status, 200);
    wiki.ask("", "/w/private-path-sentinel").await;
    wiki.ask("", "/api/oidc/callback?code=private-code-sentinel").await;
    // A failed discovery gives the server span an outbound child.
    wiki.ask("", "/api/oidc/start").await;
    wiki.signal(Signal::SIGTERM);
    let stopped = wiki.ended().await;
    assert_eq!(stopped.code, Some(0), "{}", stopped.err);
    let mut spans = Vec::new();
    let mut logs = Vec::new();
    let mut metrics = Vec::new();
    for (path, body) in packets.lock().unwrap().drain(..) {
        if path == "/.well-known/openid-configuration" {
            continue;
        }
        let raw = String::from_utf8_lossy(&body);
        assert!(!raw.contains("sentinel") && !raw.contains(&token));
        assert!(raw.contains("wiki-test"));
        match path.as_str() {
            "/v1/logs" => logs.extend(
                ExportLogsServiceRequest::decode(body)
                    .unwrap()
                    .resource_logs
                    .into_iter()
                    .flat_map(|r| r.scope_logs)
                    .flat_map(|s| s.log_records),
            ),
            "/v1/traces" => spans.extend(
                ExportTraceServiceRequest::decode(body)
                    .unwrap()
                    .resource_spans
                    .into_iter()
                    .flat_map(|r| r.scope_spans)
                    .flat_map(|s| s.spans),
            ),
            "/v1/metrics" => metrics.extend(
                ExportMetricsServiceRequest::decode(body)
                    .unwrap()
                    .resource_metrics
                    .into_iter()
                    .flat_map(|r| r.scope_metrics)
                    .flat_map(|s| s.metrics)
                    .map(|m| m.name),
            ),
            _ => panic!("unexpected collector path"),
        }
    }
    let health = spans.iter().find(|s| s.name == "GET /health").expect("health span");
    assert_eq!(health.trace_id, [0x11; 16]);
    assert_eq!(health.parent_span_id, [0x22; 8]);
    assert!(logs.iter().any(|log| log.trace_id == health.trace_id && log.span_id == health.span_id));
    let start = spans.iter().find(|s| s.name == "GET /api/oidc/start").unwrap();
    assert!(spans.iter().any(|s| s.parent_span_id == start.span_id && s.trace_id == start.trace_id));
    let callback = spans.iter().find(|s| s.name == "GET /api/oidc/callback").unwrap();
    assert!(
        logs.iter().any(|log| log.event_name == "wiki.iam.sign_in" && log.trace_id == callback.trace_id && log.span_id == callback.span_id)
    );
    for name in ["wiki.http.server.requests", "http.server.request.duration", "http.client.request.duration", "wiki.iam.sign_ins"] {
        assert!(metrics.iter().any(|m| m == name), "{name} missing");
    }
}
