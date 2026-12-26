//! The messages of the wiki, by email: the tests that the Node server had for its email, in
//! the notices, in the accounts and with the second factor, the cases of
//! `fixtures/server/mail.json`, the turns of the email in `fixtures/server/notices.json`, and a
//! message that really leaves, to a server of email that the test itself is.
//!
//! A test gives the wiki its own sender and reads what would be sent:
//! `kit.state.put(Outbox::with(send, ...))`.
//!
//! `mail.json` was made by the Node server that this server replaced: its `Mail` on rows put
//! together by chance: every kind of notice, a kind that the wiki never writes, titles, paths
//! and words that are missing, empty or full of what an address escapes, and both languages.
//! Nothing writes it again; a change that is meant is made in the file.
//!
//! `written/mod.rs` sends a change to `wiki` and a comment to `comments`, as in
//! `tests/notices.rs`. What `/api/sign-in` and `/api/me` say of the email is asked of them.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;
mod written;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kit::{Answer, GOOD, Kit};
use lonely_wiki_server::config;
use lonely_wiki_server::mail::{self, Mail, Message, Outbox};
use lonely_wiki_server::notices::{self, Notice, What};
use lonely_wiki_server::principals::{Entry, Kind, Principal, Role};
use lonely_wiki_server::second_factor::{from_base32, totp};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::TcpListener;
use written::{Asked, Lived, Written, page};

const ADDRESS: &str = "https://wiki.example.com";

struct People {
    ana: Principal,
    bia: Principal,
    caio: Principal,
}

/// The people that the tests of the notices start from.
async fn people(kit: &Kit) -> People {
    let people = People {
        ana: kit.create("Ana Lima", Kind::Person, Role::Owner, Some("ana@example.com")).await.0,
        bia: kit.create("Bia Reis", Kind::Person, Role::Editor, Some("bia@example.com")).await.0,
        caio: kit.create("Caio Sá", Kind::Person, Role::Proposer, Some("caio@example.com")).await.0,
    };
    kit.create("claude", Kind::Agent, Role::Proposer, None).await;
    people
}

/// What a test reads in the place of the server of email.
#[derive(Clone, Default)]
struct Sent(Arc<Mutex<Vec<Message>>>);

impl Sent {
    fn all(&self) -> Vec<Message> {
        self.0.lock().unwrap().clone()
    }

    fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }

    fn at(&self, place: usize) -> Message {
        self.all()[place].clone()
    }

    fn last(&self) -> Message {
        self.all().last().unwrap().clone()
    }

    fn push(&self, message: Message) {
        self.0.lock().unwrap().push(message);
    }
}

/// A wiki that sends its email into `sent`, with no wait.
fn mail_into(kit: &Kit, address: &str) -> (Arc<Mail>, Sent) {
    let sent = Sent::default();
    let kept = sent.clone();
    kit.state.put(Outbox::with(
        move |message: Message| {
            kept.push(message);
            async { Ok(()) }
        },
        address,
        0,
    ));
    (mail::of(&kit.state).unwrap(), sent)
}

fn folder(folder: &str) -> What {
    What::Folder(folder.to_owned())
}

/// The token of the address in a message: what `/sign-in#(lw_\S+)/` finds.
fn token_in(text: &str) -> String {
    let (_, after) = text.split_once("sign-in#").unwrap_or_else(|| panic!("the message has an address: {}", text.len()));
    let token: String = after.chars().take_while(|character| !character.is_whitespace()).collect();
    assert!(token.starts_with("lw_"), "the address holds a token");
    token
}

// ---------------------------------------------------------------------------------------------
// the email of the notices

#[tokio::test]
async fn sends_in_the_next_message_what_happened_while_one_was_going_out() {
    let kit = Kit::new().await;
    let People { ana, bia, .. } = people(&kit).await;
    let wiki = Written::new(&kit);
    notices::of(&kit.state).follow(&bia, &folder("")).await.unwrap();
    let (sent, during) = (Sent::default(), Arc::new(Mutex::new(None)));
    let (state, author, kept, asked) = (kit.state.clone(), ana.clone(), sent.clone(), Arc::clone(&during));
    kit.state.put(Outbox::with(
        move |message: Message| {
            let (state, author, kept, asked) = (state.clone(), author.clone(), kept.clone(), Arc::clone(&asked));
            async move {
                // While the first message leaves, someone publishes again and the wiki is asked to look.
                if kept.len() == 0 {
                    Written::of(state.clone()).write(&author, "Fees", true, &[page("Fees.md")]).await;
                    let looked = mail::of(&state).unwrap().sync().await;
                    *asked.lock().unwrap() = Some(looked);
                }
                kept.push(message);
                Ok(())
            }
        },
        ADDRESS,
        0,
    ));
    let mail = mail::of(&kit.state).unwrap();
    wiki.write(&ana, "Start", true, &[page("Home.md")]).await;
    assert_eq!(mail.sync().await, 2);
    assert_eq!(*during.lock().unwrap(), Some(0));
    let subjects: Vec<String> = sent.all().into_iter().map(|one| one.subject).collect();
    assert_eq!(subjects, ["Ana Lima changed Home", "Ana Lima changed Fees"]);
    // A comment goes with its words.
    wiki.comment(&ana, "Home.md", "Is this the right start?", None).await;
    assert_eq!(mail.sync().await, 1);
    assert_eq!(sent.last().subject, "Ana Lima commented on Home");
    assert!(sent.last().text.contains("Ana Lima commented on Home: Is this the right start?"));
    assert_eq!(mail.sync().await, 0);
}

#[tokio::test]
async fn sends_one_message_with_what_gathered_in_the_language_of_the_person_and_nothing_that_was_read() {
    let kit = Kit::new().await;
    let People { ana, bia, caio } = people(&kit).await;
    let (wiki, notices) = (Written::new(&kit), notices::of(&kit.state));
    let (mail, sent) = mail_into(&kit, ADDRESS);
    notices.follow(&caio, &folder("")).await.unwrap();
    notices.follow(&bia, &folder("")).await.unwrap();
    kit.principals().set_language(&caio, "pt").await.unwrap();
    wiki.write(&ana, "Start", true, &[page("Home.md"), page("concepts/Clearing.md")]).await;
    wiki.write(&ana, "Fees", true, &[page("Fees.md")]).await;
    notices.read(&bia, None).await.unwrap();
    assert_eq!(mail.sync().await, 1);
    assert_eq!(sent.len(), 1);
    assert_eq!((sent.at(0).to.as_str(), sent.at(0).subject.as_str()), ("caio@example.com", "2 avisos da wiki"));
    assert!(sent.at(0).text.contains("Ana Lima mudou Home e mais 1 documento: Start"));
    assert!(sent.at(0).text.contains("https://wiki.example.com/w/Fees.md"));
    assert!(sent.at(0).text.contains("https://wiki.example.com/notices"));
    assert_eq!(mail.sync().await, 0);
    kit.principals().set_mail(&caio, "off").await.unwrap();
    wiki.write(&ana, "More", true, &[page("More.md")]).await;
    // Caio turned the messages off. Bia follows the wiki too, and read only what came before.
    assert_eq!(mail.sync().await, 1);
    assert_eq!((sent.last().to.as_str(), sent.last().subject.as_str()), ("bia@example.com", "Ana Lima changed More"));
}

#[tokio::test]
async fn keeps_what_could_not_be_sent_says_why_and_sends_it_at_the_next_turn() {
    let kit = Kit::new().await;
    let People { ana, caio, .. } = people(&kit).await;
    notices::of(&kit.state).follow(&caio, &folder("")).await.unwrap();
    Written::new(&kit).write(&ana, "Start", true, &[page("Home.md")]).await;
    kit.state.put(Outbox::with(|_: Message| async { Err("The server refused the message.".to_owned()) }, ADDRESS, 0));
    let failing = mail::of(&kit.state).unwrap();
    assert_eq!(failing.sync().await, 0);
    assert_eq!(failing.problem(), "The email was not sent: The server refused the message.");
    let (mail, sent) = mail_into(&kit, ADDRESS);
    assert_eq!(mail.sync().await, 1);
    assert_eq!(sent.at(0).subject, "Ana Lima changed Home");
    assert_eq!(mail.problem(), "");
}

#[tokio::test]
async fn sends_an_address_that_signs_in_once_and_answers_the_same_for_an_email_nobody_has() {
    let kit = Kit::new().await;
    let People { caio, .. } = people(&kit).await;
    let (mail, sent) = mail_into(&kit, ADDRESS);
    let principals = kit.principals();
    principals.set_password(&caio, None, None, "a long password of caio").await.unwrap();
    mail.forgot("nobody@example.com").await.unwrap();
    mail.forgot("  CAIO@example.com ").await.unwrap();
    assert_eq!(sent.len(), 1);
    let token = token_in(&sent.at(0).text);
    // Asking for the address changes nothing: the password still opens the wiki.
    let Entry::Session(session) = principals.sign_in_with_password("caio@example.com", "a long password of caio").await.unwrap() else {
        panic!("the password gives a session")
    };
    assert!(session.starts_with("lw_"));
    let Some(Entry::Session(entry)) = principals.use_reset(&token).await.unwrap() else { panic!("the address gives a session") };
    assert_eq!(principals.by_token(&entry).await.unwrap().unwrap().name, "Caio Sá");
    assert_eq!(principals.use_reset(&token).await.unwrap(), None);
    let refused = principals.sign_in_with_password("caio@example.com", "a long password of caio").await.unwrap_err();
    assert!(refused.to_string().contains("wrong"), "{refused}");
    // No more than three in a quarter of an hour for one email.
    for _ in 0..5 {
        mail.forgot("caio@example.com").await.unwrap();
    }
    assert_eq!(sent.len(), 3);
}

#[tokio::test]
async fn sends_the_first_address_to_a_new_person() {
    let kit = Kit::new().await;
    let People { ana, .. } = people(&kit).await;
    let (mail, sent) = mail_into(&kit, ADDRESS);
    let (principal, token) = kit.create("Davi Luz", Kind::Person, Role::Reader, Some("davi@example.com")).await;
    mail.invite(principal.id, &token, &ana).await.unwrap();
    assert_eq!((sent.at(0).to.as_str(), sent.at(0).subject.as_str()), ("davi@example.com", "Ana Lima gave you access to the wiki"));
    assert!(sent.at(0).text.contains(&format!("https://wiki.example.com/sign-in#{token}")));
}

// ---------------------------------------------------------------------------------------------
// following and email, over HTTP

#[tokio::test]
async fn says_that_it_sends_no_email_when_the_installation_named_no_server() {
    let kit = Kit::new().await;
    let forgot = kit.ask("POST", "/api/forgot", "", Some(json!({ "email": "bia@x.test" }))).await;
    assert_eq!((forgot.status, forgot.error().as_str()), (404, "This wiki sends no email. Ask its owner for a new address to sign in."));
    assert_eq!(kit.ask("GET", "/api/sign-in", "", None).await.json()["mail"], json!(false));
    assert!(mail::of(&kit.state).is_none());
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let access = json!({ "name": "Bia Reis", "kind": "person", "role": "editor", "email": "bia@x.test", "send": true });
    assert_eq!(kit.ask("POST", "/api/access", &owner, Some(access)).await.status, 409);
}

#[tokio::test]
async fn sends_the_address_of_a_new_person_and_one_for_who_forgot_the_password() {
    let kit = Kit::new().await;
    let (sent, failing) = (Sent::default(), Arc::new(AtomicBool::new(false)));
    let (kept, fails) = (sent.clone(), Arc::clone(&failing));
    kit.state.put(Outbox::with(
        move |message: Message| {
            let refused = fails.load(Ordering::SeqCst);
            if !refused {
                kept.push(message);
            }
            async move { if refused { Err("The server of email refused the message.".to_owned()) } else { Ok(()) } }
        },
        kit::BASE,
        0,
    ));
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let access = json!({ "name": "Bia Reis", "kind": "person", "role": "editor", "email": "bia@x.test", "send": true });
    let made = kit.ask("POST", "/api/access", &owner, Some(access)).await.json();
    assert_eq!(made["sent"], json!(true));
    let first = token_in(&sent.at(0).text);
    assert_eq!(json!(first), made["token"]);
    let bia = kit.enter(json!({ "token": first })).await.cookie();
    assert_eq!(kit.ask("POST", "/api/account", &bia, Some(json!({ "password": GOOD }))).await.status, 200);
    assert_eq!(kit.enter(json!({ "token": first })).await.status, 401);

    for email in ["bia@x.test", "nobody@x.test"] {
        let answer = kit.ask("POST", "/api/forgot", "", Some(json!({ "email": email }))).await;
        assert_eq!((answer.status, answer.text().as_str()), (200, "{}"));
    }
    assert_eq!(sent.len(), 2);
    let again = token_in(&sent.at(1).text);
    let back = kit.enter(json!({ "token": again })).await;
    assert_eq!(back.json()["name"], json!("Bia Reis"));
    let me = kit.me(&back.cookie()).await;
    assert_eq!((&me["has_password"], &me["sends_mail"]), (&json!(false), &json!(true)));
    assert_eq!(kit.ask("GET", "/api/sign-in", "", None).await.json()["mail"], json!(true));
    assert_eq!(kit.enter(json!({ "token": again })).await.status, 401);
    assert_eq!(kit.enter(json!({ "email": "bia@x.test", "password": GOOD })).await.status, 401);

    // A message that fails leaves the address with the owner, who gives it another way.
    failing.store(true, Ordering::SeqCst);
    let renewed =
        kit.ask("POST", &format!("/api/access/{}/renew", made["principal"]["id"]), &owner, Some(json!({ "send": true }))).await.json();
    assert_eq!((&renewed["sent"], &renewed["mail_problem"]), (&json!(false), &json!("The server of email refused the message.")));
    assert_eq!(kit.enter(json!({ "token": renewed["token"] })).await.json()["name"], json!("Bia Reis"));
}

// ---------------------------------------------------------------------------------------------
// the address for a forgotten password, with the second factor on

const STEP: i64 = 30_000;

/// A person with a password and the second factor on.
struct WithFactor {
    cookie: String,
    secret: Vec<u8>,
    codes: Vec<String>,
}

async fn with_factor(kit: &Kit) -> WithFactor {
    let (_, token) = kit.create("Bia Reis", Kind::Person, Role::Editor, Some("bia@x.test")).await;
    let first = kit.enter(json!({ "token": token })).await.cookies();
    let cookie = kit.ask("POST", "/api/account", &first, Some(json!({ "password": GOOD }))).await.cookies();
    let started = kit.ask("POST", "/api/account/second-factor/start", &cookie, Some(json!({ "current": GOOD }))).await.json();
    let secret = from_base32(started["secret"].as_str().unwrap()).unwrap();
    let confirmed =
        kit.ask("POST", "/api/account/second-factor/confirm", &cookie, Some(json!({ "code": totp(&secret, kit.time()) }))).await;
    assert_eq!(confirmed.status, 200);
    let codes = confirmed.json()["recovery_codes"].as_array().unwrap().iter().map(|code| code.as_str().unwrap().to_owned()).collect();
    // The code that confirmed is spent, so the tests start at the step after it.
    kit.later(STEP);
    WithFactor { cookie, secret, codes }
}

async fn code(kit: &Kit, ticket: &str, value: &str) -> Answer {
    kit.ask("POST", "/api/session/code", ticket, Some(json!({ "code": value }))).await
}

/// Asks for the address, and reads its token in the message that would be sent.
async fn forgot(kit: &Kit, sent: &Sent) -> String {
    kit.ask("POST", "/api/forgot", "", Some(json!({ "email": "bia@x.test" }))).await;
    token_in(&sent.last().text)
}

#[tokio::test]
async fn a_forgotten_password_still_asks_for_the_code_and_changes_nothing_until_it_is_right() {
    let kit = Kit::new().await;
    let (_, sent) = mail_into(&kit, kit::BASE);
    let bia = with_factor(&kit).await;
    let first = kit.enter(json!({ "token": forgot(&kit, &sent).await })).await;
    assert_eq!(first.status, 202);
    assert_eq!(first.json(), json!({ "second_factor": true }));
    assert!(first.cookies().starts_with("lonely_wiki_code=lwt_"));
    // Whoever only reads the email of the person ends nothing: the session and the password go on.
    assert_eq!(kit.session(&bia.cookie).await, 200);
    assert_eq!(code(&kit, &first.cookies(), "000000").await.status, 401);
    let password = kit.enter(json!({ "email": "bia@x.test", "password": GOOD })).await;
    assert_eq!(password.status, 202);
    assert_eq!(code(&kit, &password.cookies(), &totp(&bia.secret, kit.time())).await.status, 200);

    kit.later(STEP);
    let second = kit.enter(json!({ "token": forgot(&kit, &sent).await })).await;
    let inside = code(&kit, &second.cookies(), &totp(&bia.secret, kit.time())).await;
    assert_eq!(inside.status, 200);
    // Now it is the person: the password is forgotten and the other sessions end.
    let me = kit.me(&inside.cookies()).await;
    assert_eq!((&me["name"], &me["has_password"], &me["second_factor"]), (&json!("Bia Reis"), &json!(false), &json!(true)));
    assert_eq!(kit.session(&bia.cookie).await, 401);
    assert_eq!(kit.enter(json!({ "email": "bia@x.test", "password": GOOD })).await.status, 401);
    // The new password is chosen without the old one, and the factor stays on.
    let chosen = kit.ask("POST", "/api/account", &inside.cookies(), Some(json!({ "password": "another long password" }))).await;
    assert_eq!(chosen.status, 200);
    assert_eq!(kit.enter(json!({ "email": "bia@x.test", "password": "another long password" })).await.status, 202);
}

#[tokio::test]
async fn a_forgotten_password_works_once_and_takes_a_recovery_code() {
    let kit = Kit::new().await;
    let (_, sent) = mail_into(&kit, kit::BASE);
    let bia = with_factor(&kit).await;
    let token = forgot(&kit, &sent).await;
    let first = kit.enter(json!({ "token": token })).await;
    assert_eq!(kit.enter(json!({ "token": token })).await.status, 401);
    assert_eq!(code(&kit, &first.cookies(), &bia.codes[3]).await.status, 200);
}

// ---------------------------------------------------------------------------------------------
// what the Node server wrote

#[derive(Deserialize)]
struct Fixture {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    call: String,
    args: Vec<Value>,
    expected: Message,
}

#[test]
fn writes_every_message_as_the_typescript_does() {
    let Fixture { cases } = serde_json::from_str(&std::fs::read_to_string(written::fixtures().join("mail.json")).unwrap()).unwrap();
    assert!(cases.len() >= 300, "the file holds the cases");
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    for Case { name, call, args, expected } in &cases {
        let (subject, body) = match call.as_str() {
            "digest" => {
                let notices: Vec<Notice> = serde_json::from_value(args[0].clone()).unwrap();
                mail::digest(&notices, &text(&args[1]), &text(&args[2]))
            }
            "invitation" => mail::invitation(&text(&args[0]), &text(&args[1]), &text(&args[2]), &text(&args[3]), &text(&args[4])),
            "forgotten" => mail::forgotten(&text(&args[0]), &text(&args[1]), &text(&args[2]), &text(&args[3])),
            other => panic!("no call named {other}"),
        };
        assert_eq!((&subject, &body), (&expected.subject, &expected.text), "{call}: {name}");
    }
    println!("{} messages have the subject and the words of the TypeScript", cases.len());
}

#[tokio::test]
async fn sends_at_every_turn_of_a_telling_what_the_typescript_sends() {
    let (mut turns, mut messages) = (0, 0);
    for (name, steps) in &written::tellings() {
        if !steps.iter().any(|step| step.get("sync").is_some()) {
            continue;
        }
        let kit = Kit::new().await;
        let (mail, sent) = mail_into(&kit, ADDRESS);
        let mut lived = Lived::new(&kit);
        for (place, step) in steps.iter().enumerate() {
            if let Asked::Sync(expected) = lived.step(step).await {
                let before = sent.len();
                let count = mail.sync().await;
                let answered = json!({ "sent": count, "messages": sent.all()[before..], "problem": mail.problem() });
                assert_eq!(answered.to_string(), expected.to_string(), "{name}, step {place}");
                turns += 1;
                messages += count;
            }
        }
    }
    assert!(turns >= 8, "the file holds the turns");
    println!("{turns} turns of the email send the {messages} messages of the TypeScript");
}

// ---------------------------------------------------------------------------------------------
// a message that really leaves

/// A server of email for one test: it listens on this machine, speaks SMTP without TLS, and
/// keeps every line that it hears and every message that it takes.
#[derive(Clone, Default)]
struct Server {
    /// Says that it takes `AUTH PLAIN LOGIN`.
    auth: bool,
    /// Says that it takes `STARTTLS`, and then does not speak TLS.
    starttls: bool,
    /// The command that it refuses: `AUTH`, `MAIL`, `RCPT`, `DATA`, or `.` for the message itself.
    refuses: Option<&'static str>,
    /// Hangs up in the place of answering this command.
    hangs_up_at: Option<&'static str>,
    heard: Arc<Mutex<Vec<String>>>,
    taken: Arc<Mutex<Vec<String>>>,
}

impl Server {
    /// Starts to listen, and answers the port.
    async fn listen(&self) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = self.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let server = server.clone();
                tokio::spawn(async move {
                    let _ = server.talk(stream).await;
                });
            }
        });
        port
    }

    async fn talk(&self, stream: tokio::net::TcpStream) -> std::io::Result<()> {
        let mut stream = BufReader::new(stream);
        stream.write_all(b"220 sink.test ESMTP\r\n").await?;
        loop {
            let mut bytes = Vec::new();
            if stream.read_until(b'\n', &mut bytes).await? == 0 {
                return Ok(());
            }
            let line = String::from_utf8_lossy(&bytes).trim_end().to_owned();
            self.heard.lock().unwrap().push(line.clone());
            let command = line.split([' ', ':']).next().unwrap_or("").to_uppercase();
            if self.hangs_up_at == Some(command.as_str()) {
                return Ok(());
            }
            let refused = self.refuses == Some(command.as_str());
            let answer: String = match command.as_str() {
                "EHLO" => {
                    let mut lines = vec!["250-sink.test"];
                    if self.auth {
                        lines.push("250-AUTH PLAIN LOGIN");
                    }
                    if self.starttls {
                        lines.push("250-STARTTLS");
                    }
                    lines.push("250 SIZE 1000000");
                    lines.join("\r\n")
                }
                "AUTH" if refused => "535 5.7.8 Error: authentication failed".to_owned(),
                "AUTH" => "235 2.7.0 Authentication successful".to_owned(),
                "STARTTLS" => {
                    stream.write_all(b"220 2.0.0 Ready to start TLS\r\n").await?;
                    // The hello of the client, answered with what is not TLS.
                    let mut hello = [0_u8; 512];
                    let _ = stream.read(&mut hello).await?;
                    stream.write_all(b"this server does not speak TLS\r\n").await?;
                    return Ok(());
                }
                "MAIL" if refused => "550 5.1.0 The sender is refused".to_owned(),
                "RCPT" if refused => "550 5.1.1 Nobody has this address".to_owned(),
                "DATA" if refused => "554 5.5.1 No message now".to_owned(),
                "MAIL" | "RCPT" | "RSET" | "NOOP" => "250 2.0.0 OK".to_owned(),
                "DATA" => {
                    stream.write_all(b"354 End data with <CR><LF>.<CR><LF>\r\n").await?;
                    let mut message = String::new();
                    loop {
                        let mut bytes = Vec::new();
                        if stream.read_until(b'\n', &mut bytes).await? == 0 {
                            return Ok(());
                        }
                        let line = String::from_utf8(bytes).expect("a message is sent as ASCII");
                        if line == ".\r\n" {
                            break;
                        }
                        // A line that starts with a dot comes with one more.
                        message.push_str(line.strip_prefix('.').unwrap_or(&line));
                    }
                    if self.refuses == Some(".") {
                        "554 5.6.0 The message is refused".to_owned()
                    } else {
                        self.taken.lock().unwrap().push(message);
                        "250 2.0.0 OK: queued".to_owned()
                    }
                }
                "QUIT" => {
                    stream.write_all(b"221 2.0.0 Bye\r\n").await?;
                    return Ok(());
                }
                _ => "502 5.5.2 Command not known".to_owned(),
            };
            stream.write_all(format!("{answer}\r\n").as_bytes()).await?;
        }
    }

    fn heard(&self) -> Vec<String> {
        self.heard.lock().unwrap().clone()
    }

    fn taken(&self) -> Vec<String> {
        self.taken.lock().unwrap().clone()
    }
}

/// A wiki that sends its email through `url`, as an installation with `SMTP_URL` and
/// `MAIL_FROM` does.
async fn kit_with(url: &str, from: &str) -> Kit {
    let mail = config::Mail { url: url.to_owned(), from: from.to_owned(), wait: 0 };
    Kit::with(|config| {
        config.mail = Some(mail);
        ADDRESS.clone_into(&mut config.address);
    })
    .await
}

/// A message as it arrived: its headers, each on one line, and its text.
struct Arrived {
    headers: Vec<(String, String)>,
    text: String,
}

impl Arrived {
    fn of(raw: &str) -> Self {
        assert!(raw.is_ascii(), "a message is sent as ASCII");
        let (head, body) = raw.split_once("\r\n\r\n").expect("the headers end with an empty line");
        let mut headers: Vec<(String, String)> = Vec::new();
        for line in head.split("\r\n") {
            if line.starts_with([' ', '\t']) {
                let (_, value) = headers.last_mut().expect("a header starts before it goes on");
                value.push_str(line);
            } else {
                let (name, value) = line.split_once(':').expect("a header has a name");
                headers.push((name.to_owned(), value.trim_start().to_owned()));
            }
        }
        let encoding = headers.iter().find(|(name, _)| name == "Content-Transfer-Encoding").map_or("7bit", |(_, value)| value.as_str());
        let bytes = match encoding {
            "base64" => STANDARD.decode(body.replace("\r\n", "")).unwrap(),
            "quoted-printable" => quoted_printable(body),
            "7bit" => body.as_bytes().to_vec(),
            other => panic!("the text is not sent as {other}"),
        };
        Self { headers, text: String::from_utf8(bytes).unwrap().replace("\r\n", "\n") }
    }

    /// A header, with the words that RFC 2047 encodes read back.
    fn header(&self, name: &str) -> String {
        let found: Vec<&str> = self.headers.iter().filter(|(one, _)| one == name).map(|(_, value)| value.as_str()).collect();
        assert_eq!(found.len(), 1, "the message has one {name}");
        encoded_words(found[0])
    }

    fn names(&self) -> Vec<&str> {
        self.headers.iter().map(|(name, _)| name.as_str()).collect()
    }
}

fn quoted_printable(body: &str) -> Vec<u8> {
    let (mut bytes, mut rest) = (Vec::new(), body.replace("=\r\n", ""));
    while let Some(at) = rest.find('=') {
        bytes.extend(rest[..at].bytes());
        bytes.push(u8::from_str_radix(&rest[at + 1..at + 3], 16).unwrap());
        rest = rest[at + 3..].to_owned();
    }
    bytes.extend(rest.bytes());
    bytes
}

/// `=?utf-8?b?...?=` and `=?utf-8?q?...?=` read back. Two of them with only spaces between
/// are one text.
fn encoded_words(value: &str) -> String {
    let (mut text, mut rest, mut after_word) = (String::new(), value, false);
    while let Some(at) = rest.find("=?") {
        let between = &rest[..at];
        let parts: Vec<&str> = rest[at + 2..].splitn(3, '?').collect();
        let Some(end) = parts.get(2).and_then(|last| last.find("?=")) else { break };
        if !(after_word && between.trim().is_empty()) {
            text.push_str(between);
        }
        let word = &parts[2][..end];
        let bytes =
            if parts[1].eq_ignore_ascii_case("b") { STANDARD.decode(word).unwrap() } else { quoted_printable(&word.replace('_', " ")) };
        text.push_str(&String::from_utf8(bytes).unwrap());
        rest = &parts[2][end + 2..];
        after_word = true;
    }
    text.push_str(rest);
    text
}

#[tokio::test]
async fn a_message_leaves_through_the_server_of_the_installation_as_it_was_written() {
    let server = Server::default();
    let port = server.listen().await;
    let kit = kit_with(&format!("smtp://127.0.0.1:{port}"), "The wiki of Ação <wiki@example.com>").await;
    let People { ana, bia, caio } = people(&kit).await;
    let mail = mail::of(&kit.state).expect("the installation named a server of email");
    // The address of a new person, in plain words.
    let (davi, token) = kit.create("Davi Luz", Kind::Person, Role::Reader, Some("davi@example.com")).await;
    mail.invite(davi.id, &token, &ana).await.unwrap();
    let invitation = Arrived::of(&server.taken()[0]);
    assert_eq!(
        invitation.names(),
        ["From", "To", "Subject", "Message-ID", "Content-Transfer-Encoding", "Date", "MIME-Version", "Content-Type"]
    );
    assert_eq!(invitation.header("From"), "The wiki of Ação <wiki@example.com>");
    assert_eq!(invitation.header("To"), "davi@example.com");
    assert_eq!(invitation.header("Subject"), "Ana Lima gave you access to the wiki");
    assert_eq!(invitation.header("MIME-Version"), "1.0");
    assert_eq!(invitation.header("Content-Type"), "text/plain; charset=utf-8");
    let id = invitation.header("Message-ID");
    assert!(id.starts_with('<') && id.ends_with("@example.com>") && id.len() == "<@example.com>".len() + 36, "{id}");
    assert!(invitation.header("Date").ends_with(" +0000"), "{}", invitation.header("Date"));
    let (_, text) = mail::invitation("Davi Luz", "en", "Ana Lima", ADDRESS, &token);
    // A text that does not end its last line arrives with the line ended, as every message does.
    assert_eq!(invitation.text, format!("{text}\n"));

    // What gathered, in Portuguese, with a title that is not ASCII and a line that is long.
    let (wiki, notices) = (Written::new(&kit), notices::of(&kit.state));
    notices.follow(&caio, &folder("")).await.unwrap();
    kit.principals().set_language(&caio, "pt").await.unwrap();
    wiki.write(
        &bia,
        &format!("Corrige a liquidação. {}", "Uma frase longa. ".repeat(80)),
        true,
        &[page("regras/Compensação e liquidação.md")],
    )
    .await;
    wiki.comment(&bia, "regras/Compensação e liquidação.md", ".\n.um ponto no começo de uma linha\n\nFim 😀", None).await;
    assert_eq!(mail.sync().await, 1);
    assert_eq!(mail.problem(), "");
    let digest = Arrived::of(&server.taken()[1]);
    let told = notices.of(&caio, &[], notices::Only::All).await.unwrap().into_iter().rev().collect::<Vec<_>>();
    let (subject, text) = mail::digest(&told, "pt", ADDRESS);
    assert_eq!(subject, "2 avisos da wiki");
    assert!(text.contains("Bia Reis mudou Compensação e liquidação: Corrige a liquidação."));
    assert!(text.contains("\n.um ponto no começo de uma linha\n\nFim 😀\nhttps://wiki.example.com/w/regras/Compensa%C3%A7%C3%A3o%20e%20liquida%C3%A7%C3%A3o.md\n"));
    assert_eq!((digest.header("To"), digest.header("Subject"), &digest.text), ("caio@example.com".to_owned(), subject, &text));
    // One line of the message is never longer than SMTP takes.
    assert!(server.taken()[1].split("\r\n").all(|line| line.len() <= 998));

    // A subject that is not ASCII, for someone who forgot the password.
    kit.principals().set_language(&bia, "pt").await.unwrap();
    mail.forgot("bia@example.com").await.unwrap();
    assert_eq!(mail.problem(), "");
    let forgotten = Arrived::of(&server.taken()[2]);
    assert_eq!(forgotten.header("Subject"), "Um endereço para entrar na wiki");
    assert!(forgotten.text.starts_with("Bia Reis, alguém pediu um jeito de entrar na wiki em https://wiki.example.com com o seu e-mail."));

    // What the server heard: a connection for each message, the sender and the person, and
    // no sign-in, since the address names no user.
    let heard = server.heard();
    assert_eq!(heard.iter().filter(|line| line.starts_with("EHLO ")).count(), 3);
    assert_eq!(heard.iter().filter(|line| line.starts_with("MAIL FROM:<wiki@example.com>")).count(), 3);
    assert!(heard.contains(&"RCPT TO:<davi@example.com>".to_owned()) && heard.contains(&"RCPT TO:<caio@example.com>".to_owned()));
    assert!(!heard.iter().any(|line| line.starts_with("AUTH") || line.starts_with("STARTTLS")), "{heard:?}");
}

/// A user and a password with what an address escapes, and how `SMTP_URL` writes them.
const USER: &str = "wiki@example.com";
const PASSWORD: &str = "s3cret p@ss/word+of:the wiki";
const ESCAPED: &str = "wiki%40example.com:s3cret%20p%40ss%2Fword%2Bof%3Athe%20wiki";

/// Every way in which the password of these tests could be written.
fn secrets() -> Vec<String> {
    vec![
        PASSWORD.to_owned(),
        ESCAPED.to_owned(),
        ESCAPED.split_once(':').unwrap().1.to_owned(),
        STANDARD.encode(format!("\0{USER}\0{PASSWORD}")),
        STANDARD.encode(PASSWORD),
        "s3cret".to_owned(),
    ]
}

fn says_no_secret(text: &str, more: &[&str]) {
    for secret in secrets().iter().map(String::as_str).chain(more.iter().copied()) {
        assert!(!text.contains(secret), "the words name what must stay secret: {} letters of them", text.len());
    }
}

#[tokio::test]
async fn signs_in_to_the_server_with_the_user_and_the_password_of_the_address() {
    let server = Server { auth: true, ..Server::default() };
    let port = server.listen().await;
    let kit = kit_with(&format!("smtp://{ESCAPED}@127.0.0.1:{port}"), "wiki@example.com").await;
    let People { ana, .. } = people(&kit).await;
    let (davi, token) = kit.create("Davi Luz", Kind::Person, Role::Reader, Some("davi@example.com")).await;
    mail::of(&kit.state).unwrap().invite(davi.id, &token, &ana).await.unwrap();
    let heard = server.heard();
    assert_eq!(
        heard.iter().filter(|line| line.starts_with("AUTH")).collect::<Vec<_>>(),
        [&format!("AUTH PLAIN {}", STANDARD.encode(format!("\0{USER}\0{PASSWORD}")))]
    );
    // The sign-in comes before the sender and the message.
    let place = |start: &str| heard.iter().position(|line| line.starts_with(start)).unwrap();
    assert!(place("EHLO") < place("AUTH") && place("AUTH") < place("MAIL FROM") && place("MAIL FROM") < place("DATA"));
    assert_eq!(Arrived::of(&server.taken()[0]).header("From"), "wiki@example.com");

    // A server that takes no sign-in gets the message without one, as nodemailer sends it.
    let open = Server::default();
    let port = open.listen().await;
    let kit = kit_with(&format!("smtp://{ESCAPED}@127.0.0.1:{port}"), "wiki@example.com").await;
    let (davi, token) = kit.create("Davi Luz", Kind::Person, Role::Reader, Some("davi@example.com")).await;
    mail::of(&kit.state).unwrap().invite(davi.id, &token, &Principal::visitor()).await.unwrap();
    assert_eq!(open.taken().len(), 1);
    assert!(!open.heard().iter().any(|line| line.starts_with("AUTH")));
}

#[tokio::test]
async fn tells_the_owner_alone_why_a_message_was_not_sent() {
    let closed = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port();
    let kit = kit_with(&format!("smtp://{ESCAPED}@127.0.0.1:{closed}"), "wiki@example.com").await;
    let (_, owner) = kit.create("Ana Lima", Kind::Person, Role::Owner, Some("ana@example.com")).await;
    let (_, reader) = kit.create("Rui", Kind::Person, Role::Reader, Some("rui@example.com")).await;
    let (_, agent) = kit.create("claude", Kind::Agent, Role::Proposer, None).await;
    // While every message leaves, nobody is told anything.
    for token in [&owner, &reader, &agent] {
        assert_eq!(kit.bearer(token, "/api/upkeep", None).await.json()["mail"], "");
    }
    let mail = mail::of(&kit.state).expect("the installation named a server of email");
    mail.forgot("rui@example.com").await.unwrap();
    let problem = mail.problem();
    assert!(problem.starts_with("The email was not sent: The server of email could not be reached: "), "{problem}");
    // The words of the failure are what the server of email of the installation said: they are for the owner.
    assert_eq!(kit.bearer(&owner, "/api/upkeep", None).await.json()["mail"], json!(problem));
    for token in [&reader, &agent] {
        let seen = kit.bearer(token, "/api/upkeep", None).await;
        assert_eq!(seen.json()["mail"], "The owner of the wiki sees why.");
        assert!(!seen.text().contains("could not be reached") && !seen.text().contains("refused"), "{}", seen.text());
    }
}

#[tokio::test]
async fn never_says_the_password_or_the_address_that_signs_in_when_a_message_fails() {
    // Each server fails in its own way. The words of the failure go to the owner, and to
    // whoever reads the upkeep: they say what failed, and never the password of `SMTP_URL`
    // nor the token that the message carried.
    let closed = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap().port()
    };
    let servers: Vec<(&str, Server, &str)> = vec![
        ("the sign-in is refused", Server { auth: true, refuses: Some("AUTH"), ..Server::default() }, ""),
        ("the sender is refused", Server { auth: true, refuses: Some("MAIL"), ..Server::default() }, ""),
        ("the person is refused", Server { auth: true, refuses: Some("RCPT"), ..Server::default() }, ""),
        ("the message is not wanted", Server { auth: true, refuses: Some("DATA"), ..Server::default() }, ""),
        ("the message is refused", Server { auth: true, refuses: Some("."), ..Server::default() }, ""),
        ("the server hangs up at the sign-in", Server { auth: true, hangs_up_at: Some("AUTH"), ..Server::default() }, ""),
        ("the server hangs up at the hello", Server { hangs_up_at: Some("EHLO"), ..Server::default() }, ""),
        ("the server does not speak the TLS that it offers", Server { auth: true, starttls: true, ..Server::default() }, ""),
        ("the installation asks for TLS that the server has not", Server { auth: true, ..Server::default() }, "?requireTLS=true"),
    ];
    let mut failures = Vec::new();
    for (name, server, options) in servers {
        let port = server.listen().await;
        let url = format!("smtp://{ESCAPED}@127.0.0.1:{port}{options}");
        failures.push((name, url, Some(server)));
    }
    failures.push(("nothing listens", format!("smtp://{ESCAPED}@127.0.0.1:{closed}"), None));
    failures.push((
        "the server is TLS from the start and this one is not",
        String::new(),
        Some(Server { auth: true, ..Server::default() }),
    ));
    failures.push(("the address is of another kind", format!("http://{ESCAPED}@127.0.0.1:{closed}"), None));
    failures.push(("the address is not one", format!("{ESCAPED}@mail.example.com"), None));
    failures.push(("the address names no server that exists", format!("smtps://{ESCAPED}@nowhere.invalid"), None));
    failures.push((
        "the address has an option that the wiki does not take",
        format!("smtp://{ESCAPED}@127.0.0.1:{closed}?sendmail=true"),
        None,
    ));
    failures.push(("the port is not one", format!("smtp://{ESCAPED}@127.0.0.1:99999"), None));
    for (name, url, server) in failures {
        let url = match (&server, url.is_empty()) {
            (Some(server), true) => format!("smtps://{ESCAPED}@127.0.0.1:{}", server.listen().await),
            _ => url,
        };
        let kit = kit_with(&url, "wiki@example.com").await;
        let People { ana, caio, .. } = people(&kit).await;
        let mail = mail::of(&kit.state).expect("the installation named a server of email");
        let (davi, token) = kit.create("Davi Luz", Kind::Person, Role::Reader, Some("davi@example.com")).await;
        // The address of a new person: the failure is answered to the owner.
        let failed = mail.invite(davi.id, &token, &ana).await.expect_err(name).to_string();
        assert!(!failed.is_empty(), "{name}");
        says_no_secret(&failed, &[&token, &url]);
        // An address for who forgot the password, and what gathered: the failure is kept for the upkeep.
        mail.forgot("davi@example.com").await.unwrap();
        let problem = mail.problem();
        assert!(problem.starts_with("The email was not sent: "), "{name}: {problem}");
        says_no_secret(&problem, &[&url]);
        notices::of(&kit.state).follow(&caio, &folder("")).await.unwrap();
        Written::new(&kit).write(&ana, "Start", true, &[page("Home.md")]).await;
        assert_eq!(mail.sync().await, 0, "{name}");
        says_no_secret(&mail.problem(), &[&url]);
        // And what the program shows of itself, to a log or to a debugger.
        says_no_secret(&format!("{mail:?} {:?}", kit.state), &[&url]);
        if let Some(server) = server {
            assert!(server.taken().is_empty(), "{name}: no message is taken");
            let heard = server.heard();
            if name.contains("TLS") {
                // The password never crosses a connection that should have been TLS and is not.
                assert!(!heard.iter().any(|line| line.starts_with("AUTH")), "{name}");
            }
            // The server never hears the token unless the message itself was sent.
            assert!(name == "the message is refused" || !heard.iter().any(|line| line.contains(&token)), "{name}");
        }
        println!("{name}: {failed}");
    }
}

#[tokio::test]
async fn the_address_refuses_what_the_typescript_refuses() {
    // No test of the Node server asked these. The two servers were asked the same while
    // both existed, and the answers of that comparison are the ones expected here.
    let kit = Kit::new().await;
    let (_, sent) = mail_into(&kit, kit::BASE);
    for (body, error) in [
        (json!({}), "The request is not valid: Invalid input: expected string, received undefined"),
        (json!({ "email": 5 }), "The request is not valid: Invalid input: expected string, received number"),
        (json!({ "email": "a".repeat(255) }), "The request is not valid: Too big: expected string to have <=254 characters"),
    ] {
        let refused = kit.ask("POST", "/api/forgot", "", Some(body)).await;
        assert_eq!((refused.status, refused.error().as_str()), (400, error));
    }
    assert_eq!(kit.send("POST", "/api/forgot", &[("content-type", "application/json")], Some("{not json".to_owned())).await.status, 400);
    assert_eq!(kit.ask("GET", "/api/forgot", "", None).await.status, 401);
    // An email that nobody has, and an agent, which has none.
    kit.create("claude", Kind::Agent, Role::Proposer, None).await;
    for email in ["", "claude", "nobody@x.test", "not an email"] {
        let answer = kit.ask("POST", "/api/forgot", "", Some(json!({ "email": email }))).await;
        assert_eq!((answer.status, answer.text().as_str()), (200, "{}"), "{email}");
    }
    assert_eq!(sent.len(), 0);
}
