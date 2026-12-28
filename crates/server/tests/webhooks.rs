//! The webhooks: the six tests that the Node server had for them, and its test of their
//! addresses.
//!
//! A change is written with `wiki.submit` and a comment with `comments.add`. The messages
//! that are compared whole are the ones that the Node server sent for the same changes on
//! 2026-12-24, printed by a script that gave its webhooks a `send` of its own.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;
mod network;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use hmac::{Hmac, KeyInit as _, Mac as _};
use kit::Kit;
use serde_json::{Value, json};
use sha2::Sha256;
use wiki_pp_server::comments::{Comments, NewComment};
use wiki_pp_server::events::Change;
use wiki_pp_server::fetch::{Answer, Failure, Keep, Redirect, Request, sender_of};
use wiki_pp_server::principals::{Kind, Mode, Principal, Role};
use wiki_pp_server::store::Files;
use wiki_pp_server::stories::Stories;
use wiki_pp_server::view::View;
use wiki_pp_server::webhooks::Webhooks;
use wiki_pp_server::wiki::{EditInput, Submit, Wiki, everything};

/// What the other side was sent.
struct Call {
    url: String,
    headers: HashMap<String, String>,
    body: String,
}

/// What the other side answers: a status, or no answer at all.
#[derive(Clone)]
enum Reply {
    Status(u16),
    Fails(&'static str),
}

/// The other side: it keeps what it was sent, and answers what the test says, in order. The
/// last answer repeats.
#[derive(Default)]
struct Other {
    calls: Mutex<Vec<Call>>,
    answers: Mutex<Vec<Reply>>,
}

impl Other {
    fn answers(&self, answers: &[Reply]) {
        *self.answers.lock().unwrap() = answers.to_vec();
    }

    fn calls(&self) -> usize {
        self.calls.lock().unwrap().len()
    }

    fn body(&self, call: usize) -> String {
        self.calls.lock().unwrap()[call].body.clone()
    }

    fn json(&self, call: usize) -> Value {
        serde_json::from_str(&self.body(call)).unwrap()
    }

    /// The body of a call, without the moment, which changes.
    fn said(&self, call: usize) -> String {
        let body = self.body(call);
        let at = self.json(call)["at"].as_str().unwrap().to_owned();
        assert_eq!(at.len(), "2026-12-24T12:00:00.000Z".len(), "{at}");
        body.replace(&at, "<time>")
    }
}

struct Hooked {
    kit: Kit,
    wiki: Wiki,
    other: Arc<Other>,
    hooks: Arc<Webhooks>,
    ana: Principal,
    agent: Principal,
}

async fn hooked() -> Hooked {
    let kit = Kit::new().await;
    let other = Arc::new(Other::default());
    other.answers(&[Reply::Status(200)]);
    let asked = Arc::clone(&other);
    let send = sender_of(move |request: Request| {
        let asked = Arc::clone(&asked);
        async move {
            // What the wiki asks of the network, beside what it sends.
            assert_eq!((request.method.as_str(), request.redirect, request.keep), ("POST", Redirect::Leave, Keep::Nothing));
            assert_eq!(request.wait, Some(std::time::Duration::from_secs(10)));
            asked.calls.lock().unwrap().push(Call {
                url: request.url.clone(),
                headers: request.headers.iter().cloned().collect(),
                body: String::from_utf8(request.body.unwrap_or_default().to_vec()).unwrap(),
            });
            let mut answers = asked.answers.lock().unwrap();
            let answer = if answers.len() > 1 { answers.remove(0) } else { answers[0].clone() };
            match answer {
                Reply::Status(status) => Ok(Answer::new(status, "")),
                Reply::Fails(reason) => Err(Failure::new(reason)),
            }
        }
    });
    kit.state.put(Webhooks::new(kit.db().clone(), "https://wiki.test", send).with_waits(&[0, 0]));
    let hooks = kit.state.part::<Webhooks>();
    let (ana, _) = kit.create("Ana Lima", Kind::Person, Role::Owner, None).await;
    let (agent, _) = kit.create("claude", Kind::Agent, Role::Proposer, None).await;
    let stories = Stories::new(None, kit.state.config().data.join("stories"));
    let wiki = Wiki::new(kit.db().clone(), Arc::new(stories), Arc::new(Files::new(None)));
    Hooked { kit, wiki, other, hooks, ana, agent }
}

/// A change of some edits, published or proposed. Gives its number.
async fn submit(wiki: &Wiki, author: &Principal, message: &str, publish: bool, edits: Vec<EditInput>) -> i32 {
    wiki.submit(author, Submit { message: message.to_owned(), publish, edits }, &everything).await.unwrap().id
}

/// `comments.add(new View(wiki, author, []), { path, text })`. Gives the number of the comment.
async fn comment(kit: &Kit, wiki: &Wiki, author: &Principal, path: &str, text: &str) -> i32 {
    let input = NewComment { path: path.to_owned(), text: text.to_owned(), reply_to: None, passage: None };
    Comments::new(kit.db().clone()).add(&View::new(wiki.clone(), author.clone(), Vec::new()), &input).await.unwrap()
}

fn page(path: &str, content: &str) -> EditInput {
    EditInput::write(path, content, None)
}

/// The number of the revision that a document has now: `(await wiki.read(path)).revision`.
async fn revision(wiki: &Wiki, path: &str) -> i32 {
    i32::try_from(wiki.read(path).await.unwrap()["revision"].as_i64().unwrap()).unwrap()
}

fn events(events: &[&str]) -> Vec<String> {
    events.iter().map(|event| (*event).to_owned()).collect()
}

fn signature(secret: &str, body: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(body.as_bytes());
    let hex: String = mac.finalize().into_bytes().iter().map(|byte| format!("{byte:02x}")).collect();
    format!("sha256={hex}")
}

#[tokio::test]
async fn tells_an_address_what_was_published_signed_with_the_secret_it_was_given_once() {
    let Hooked { kit: _kit, wiki, other, hooks, ana, .. } = hooked().await;
    let made = hooks.create("https://chat.test/hooks/wiki", &events(&["published"])).await.unwrap();
    let secret = made.secret.clone();
    assert!(secret.starts_with("lwh_") && secret.len() >= 34, "the secret has the mark and 30 characters or more");
    assert!(secret[4..].bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'));
    let listed = hooks.list().await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (&listed[0]["id"], &listed[0]["url"], &listed[0]["events"], &listed[0]["last_status"]),
        (&json!(made.id), &json!("https://chat.test/hooks/wiki"), &json!(["published"]), &Value::Null)
    );
    assert!(!json!(listed).to_string().contains(&secret));
    // The keys of a row, in the order in which the screens have always had them.
    assert_eq!(
        listed[0].as_object().unwrap().keys().collect::<Vec<_>>(),
        ["id", "url", "events", "created_at", "last_at", "last_status", "last_error"]
    );

    let change = submit(
        &wiki,
        &ana,
        "Start",
        true,
        vec![page("Home.md", "# Welcome"), page("concepts/Clearing.md", "text"), page("notes/A b & ção 😀.md", "x")],
    )
    .await;
    hooks.changed(change, Change::Published).await.unwrap();
    assert_eq!(other.calls(), 1);
    {
        let calls = other.calls.lock().unwrap();
        let call = &calls[0];
        assert_eq!(call.url, "https://chat.test/hooks/wiki");
        assert_eq!(call.headers["content-type"], "application/json");
        assert_eq!(call.headers["x-lonely-wiki-event"], "published");
        assert_eq!(call.headers["user-agent"], "wiki++");
        assert_eq!(call.headers["x-lonely-wiki-signature"], signature(&secret, &call.body));
        // The number of a delivery is one that `randomUUID` would give.
        let delivery = &call.headers["x-lonely-wiki-delivery"];
        let shape: String = delivery.chars().map(|one| if one.is_ascii_hexdigit() { 'x' } else { one }).collect();
        assert_eq!(shape, "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx", "{delivery}");
        assert_eq!(&delivery[14..15], "4");
        assert!(matches!(&delivery[19..20], "8" | "9" | "a" | "b"), "{delivery}");
    }
    // What the Node server sent for the same change.
    assert_eq!(
        other.said(0),
        r#"{"event":"published","at":"<time>","wiki":"https://wiki.test","change":{"id":1,"message":"Start","author":"Ana Lima","url":"https://wiki.test/changes/1"},"documents":[{"path":"Home.md","title":"Welcome","action":"write","url":"https://wiki.test/w/Home.md"},{"path":"concepts/Clearing.md","title":"Clearing","action":"write","url":"https://wiki.test/w/concepts/Clearing.md"},{"path":"notes/A b & ção 😀.md","title":"A b & ção 😀","action":"write","url":"https://wiki.test/w/notes/A%20b%20%26%20%C3%A7%C3%A3o%20%F0%9F%98%80.md"}]}"#
    );
    let listed = hooks.list().await.unwrap();
    assert_eq!((&listed[0]["last_status"], &listed[0]["last_error"]), (&json!(200), &Value::Null));
    assert!(listed[0]["last_at"].is_string());
}

#[tokio::test]
async fn sends_only_the_events_that_the_address_asked_for() {
    let Hooked { kit, wiki, other, hooks, ana, agent } = hooked().await;
    hooks.create("https://a.test/", &events(&["proposed", "rejected", "comment"])).await.unwrap();
    let published = submit(&wiki, &ana, "Start", true, vec![page("Home.md", "# Welcome")]).await;
    hooks.changed(published, Change::Published).await.unwrap();
    assert_eq!(other.calls(), 0);

    let proposed = submit(&wiki, &agent, "A new page", false, vec![page("New.md", "text")]).await;
    hooks.changed(proposed, Change::Proposed).await.unwrap();
    assert_eq!(
        other.said(0),
        r#"{"event":"proposed","at":"<time>","wiki":"https://wiki.test","change":{"id":2,"message":"A new page","author":"claude","url":"https://wiki.test/changes/2"},"documents":[{"path":"New.md","action":"write","url":"https://wiki.test/w/New.md"}]}"#
    );
    wiki.reject(&ana, proposed, "Not now").await.unwrap();
    hooks.changed(proposed, Change::Rejected).await.unwrap();
    assert_eq!(
        other.said(1),
        r#"{"event":"rejected","at":"<time>","wiki":"https://wiki.test","change":{"id":2,"message":"A new page","author":"claude","url":"https://wiki.test/changes/2","decided_by":"Ana Lima","note":"Not now"},"documents":[{"path":"New.md","action":"write","url":"https://wiki.test/w/New.md"}]}"#
    );

    let id = comment(&kit, &wiki, &ana, "Home.md", "Is this right?").await;
    hooks.commented(id).await.unwrap();
    assert_eq!(
        other.said(2),
        r#"{"event":"comment","at":"<time>","wiki":"https://wiki.test","comment":{"id":1,"author":"Ana Lima","text":"Is this right?"},"documents":[{"path":"Home.md","title":"Welcome","url":"https://wiki.test/w/Home.md"}]}"#
    );
    assert_eq!(other.calls.lock().unwrap()[2].headers["x-lonely-wiki-event"], "comment");
    // A change and a comment that the wiki does not have tell nobody.
    hooks.changed(999, Change::Proposed).await.unwrap();
    hooks.commented(999).await.unwrap();
    assert_eq!(other.calls(), 3);
}

#[tokio::test]
async fn says_nothing_of_a_closed_folder() {
    let Hooked { kit, wiki, other, hooks, ana, agent } = hooked().await;
    hooks.create("https://a.test/", &events(&["published", "comment"])).await.unwrap();
    kit.principals().close("board", &[ana.id], &[], Mode::Read).await.unwrap();
    let secret = submit(&wiki, &ana, "The plan of the board", true, vec![page("board/Plan.md", "text")]).await;
    hooks.changed(secret, Change::Published).await.unwrap();
    let id = comment(&kit, &wiki, &ana, "board/Plan.md", "Only for us").await;
    hooks.commented(id).await.unwrap();
    assert_eq!(other.calls(), 0);

    let mixed = submit(
        &wiki,
        &ana,
        "The plan and the home",
        true,
        vec![EditInput::write("board/Plan.md", "more", Some(revision(&wiki, "board/Plan.md").await)), page("Home2.md", "text")],
    )
    .await;
    hooks.changed(mixed, Change::Published).await.unwrap();
    assert_eq!(other.calls(), 1);
    let body = other.body(0).to_lowercase();
    assert!(!body.contains("board") && !body.contains("plan"), "{body}");
    assert_eq!(
        other.said(0),
        r#"{"event":"published","at":"<time>","wiki":"https://wiki.test","change":{"id":2,"message":null,"author":"Ana Lima","url":"https://wiki.test/changes/2"},"documents":[{"path":"Home2.md","title":"Home2","action":"write","url":"https://wiki.test/w/Home2.md"}]}"#
    );

    // What the tests of the Node server did not ask, and the Node server sent: a document
    // that is deleted, and a change that someone else approved.
    assert_eq!(revision(&wiki, "Home2.md").await, 3);
    let away = submit(&wiki, &ana, "Away", true, vec![EditInput::delete("Home2.md", Some(3))]).await;
    hooks.changed(away, Change::Published).await.unwrap();
    assert_eq!(
        other.said(1),
        r#"{"event":"published","at":"<time>","wiki":"https://wiki.test","change":{"id":3,"message":"Away","author":"Ana Lima","url":"https://wiki.test/changes/3"},"documents":[{"path":"Home2.md","title":"Home2","action":"delete","url":"https://wiki.test/w/Home2.md"}]}"#
    );
    let waiting = submit(&wiki, &agent, "By the agent", false, vec![page("Agent.md", "text")]).await;
    wiki.approve(&ana, waiting, "", &everything).await.unwrap();
    hooks.changed(waiting, Change::Published).await.unwrap();
    assert_eq!(
        other.said(2),
        r#"{"event":"published","at":"<time>","wiki":"https://wiki.test","change":{"id":4,"message":"By the agent","author":"claude","url":"https://wiki.test/changes/4","decided_by":"Ana Lima"},"documents":[{"path":"Agent.md","title":"Agent","action":"write","url":"https://wiki.test/w/Agent.md"}]}"#
    );
}

#[tokio::test]
async fn tries_again_when_the_other_side_fails_and_keeps_what_it_answered_last() {
    let Hooked { kit: _kit, wiki, other, hooks, ana, .. } = hooked().await;
    hooks.create("https://a.test/", &events(&["published"])).await.unwrap();
    let change = submit(&wiki, &ana, "Start", true, vec![page("Home.md", "text")]).await;
    other.answers(&[Reply::Fails("connect ECONNREFUSED"), Reply::Status(503), Reply::Status(200)]);
    hooks.changed(change, Change::Published).await.unwrap();
    assert_eq!(other.calls(), 3);
    {
        let calls = other.calls.lock().unwrap();
        let deliveries: std::collections::HashSet<&String> = calls.iter().map(|call| &call.headers["x-lonely-wiki-delivery"]).collect();
        assert_eq!(deliveries.len(), 1);
        // The same message in every try.
        assert!(calls.iter().all(|call| call.body == calls[0].body));
    }
    let last = |listed: &[Value]| (listed[0]["last_status"].clone(), listed[0]["last_error"].clone());
    assert_eq!(last(&hooks.list().await.unwrap()), (json!(200), Value::Null));

    other.answers(&[Reply::Status(500)]);
    hooks.changed(change, Change::Published).await.unwrap();
    assert_eq!(other.calls(), 6);
    assert_eq!(last(&hooks.list().await.unwrap()), (json!(500), json!("The address answered 500.")));
    other.answers(&[Reply::Fails("getaddrinfo ENOTFOUND a.test")]);
    hooks.changed(change, Change::Published).await.unwrap();
    assert_eq!(last(&hooks.list().await.unwrap()), (Value::Null, json!("getaddrinfo ENOTFOUND a.test")));
}

#[tokio::test]
async fn sends_at_most_eight_messages_at_once_to_an_address_that_is_slow() {
    let kit = Kit::new().await;
    // How many messages each address has in its hands now, and the most it had.
    let hands: Arc<Mutex<HashMap<String, (usize, usize)>>> = Arc::default();
    let seen = Arc::clone(&hands);
    let send = sender_of(move |request: Request| {
        let seen = Arc::clone(&seen);
        async move {
            {
                let mut seen = seen.lock().unwrap();
                let (now, most) = seen.entry(request.url.clone()).or_default();
                *now += 1;
                *most = (*most).max(*now);
            }
            // An address that takes its time with each message.
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            seen.lock().unwrap().entry(request.url.clone()).or_default().0 -= 1;
            Ok(Answer::new(200, ""))
        }
    });
    kit.state.put(Webhooks::new(kit.db().clone(), "https://wiki.test", send).with_waits(&[]));
    let hooks = kit.state.part::<Webhooks>();
    let (ana, _) = kit.create("Ana Lima", Kind::Person, Role::Owner, None).await;
    let stories = Stories::new(None, kit.state.config().data.join("stories"));
    let wiki = Wiki::new(kit.db().clone(), Arc::new(stories), Arc::new(Files::new(None)));
    hooks.create("https://a.test/", &events(&["published"])).await.unwrap();
    hooks.create("https://b.test/", &events(&["published"])).await.unwrap();
    let change = submit(&wiki, &ana, "Start", true, vec![page("Home.md", "text")]).await;
    // Forty changes at once, as a burst of publications tells them.
    let mut told = Vec::new();
    for _ in 0..40 {
        let hooks = Arc::clone(&hooks);
        told.push(tokio::spawn(async move { hooks.changed(change, Change::Published).await }));
    }
    for one in told {
        one.await.unwrap().unwrap();
    }
    // Each address had eight in its hands and no more, and one that is slow does not hold the other.
    let hands = hands.lock().unwrap().clone();
    assert_eq!(hands["https://a.test/"], (0, 8));
    assert_eq!(hands["https://b.test/"], (0, 8));
    let listed = hooks.list().await.unwrap();
    assert!(listed.iter().all(|one| one["last_status"] == json!(200)), "{listed:?}");
}

#[tokio::test]
async fn tests_an_address_when_asked_and_forgets_one_that_was_removed() {
    let Hooked { kit: _kit, other, hooks, .. } = hooked().await;
    let id = hooks.create("https://a.test/", &events(&["published"])).await.unwrap().id;
    assert_eq!(json!(hooks.test(id).await.unwrap()), json!({ "status": 200, "error": null }));
    assert_eq!(other.said(0), r#"{"event":"ping","at":"<time>","wiki":"https://wiki.test"}"#);
    assert_eq!(other.calls.lock().unwrap()[0].headers["x-lonely-wiki-event"], "ping");
    assert_eq!(other.calls(), 1);
    other.answers(&[Reply::Status(404)]);
    let tested = hooks.test(id).await.unwrap();
    assert_eq!(serde_json::to_string(&tested).unwrap(), r#"{"status":404,"error":"The address answered 404."}"#);
    assert_eq!(other.calls(), 2);
    // An answer that sends the wiki elsewhere is not followed, and is not a success.
    other.answers(&[Reply::Status(302)]);
    assert_eq!(json!(hooks.test(id).await.unwrap()), json!({ "status": 302, "error": "The address answered 302." }));
    hooks.remove(id).await.unwrap();
    assert_eq!(hooks.list().await.unwrap(), Vec::<Value>::new());
    let refused = hooks.test(id).await.unwrap_err();
    assert_eq!((refused.status(), refused.to_string()), (404, format!("There is no webhook {id}.")));
}

#[tokio::test]
async fn refuses_an_address_that_is_not_of_the_web_or_that_carries_a_password() {
    let Hooked { kit: _kit, hooks, .. } = hooked().await;
    let long = format!("https://a.test/{}", "x".repeat(2000));
    for url in
        ["ftp://a.test/", "file:///etc/passwd", "not an address", "https://user:secret@a.test/", long.as_str(), "", "https://user@a.test/"]
    {
        let refused = hooks.create(url, &events(&["published"])).await.unwrap_err();
        assert_eq!(
            (refused.status(), refused.to_string().as_str()),
            (
                400,
                "Give an address that starts with `https://` or `http://`, of at most 1000 letters, without a name and a password in it."
            ),
            "{url}"
        );
    }
    let refused = hooks.create("https://a.test/", &[]).await.unwrap_err();
    assert_eq!(
        (refused.status(), refused.to_string().as_str()),
        (400, "Choose at least one event: published, proposed, rejected, comment.")
    );
    assert_eq!(hooks.create("https://a.test/", &events(&["other"])).await.unwrap_err().status(), 400);
    // The address is kept as a browser writes it, and the events in the order of the wiki, each once.
    hooks.create("  HTTP://A.test:80/a b  ", &events(&["comment", "published", "comment", "other"])).await.unwrap();
    let listed = hooks.list().await.unwrap();
    assert_eq!((&listed[0]["url"], &listed[0]["events"]), (&json!("http://a.test/a%20b"), &json!(["published", "comment"])));
    for number in 1..20 {
        hooks.create(&format!("https://a.test/{number}"), &events(&["published"])).await.unwrap();
    }
    let refused = hooks.create("https://a.test/21", &events(&["published"])).await.unwrap_err();
    assert_eq!((refused.status(), refused.to_string().as_str()), (409, "The wiki tells at most 20 addresses. Remove one first."));
}

#[tokio::test]
async fn concurrent_creations_never_exceed_the_address_limit() {
    let Hooked { kit: _kit, hooks, .. } = hooked().await;
    let mut creations = Vec::new();
    for number in 0..30 {
        let hooks = Arc::clone(&hooks);
        creations.push(tokio::spawn(async move { hooks.create(&format!("https://a.test/{number}"), &events(&["published"])).await }));
    }
    let mut made = 0;
    let mut refused = 0;
    for creation in creations {
        match creation.await.unwrap() {
            Ok(_) => made += 1,
            Err(error) if error.status() == 409 => refused += 1,
            Err(error) => panic!("unexpected refusal: {error}"),
        }
    }
    assert_eq!((made, refused), (20, 10));
    assert_eq!(hooks.list().await.unwrap().len(), 20);
}

/// The webhooks over HTTP: a change that goes through the addresses of the server tells the
/// webhooks, beside the request.
#[tokio::test]
async fn tells_of_a_change_that_is_published_proposed_and_rejected_through_the_addresses() {
    let Hooked { kit, other, hooks, .. } = hooked().await;
    hooks.create("https://a.test/", &events(&["published", "proposed", "rejected"])).await.unwrap();
    let (_, eva) = kit.create("Eva", Kind::Person, Role::Editor, None).await;
    let (_, caio) = kit.create("Caio", Kind::Person, Role::Proposer, None).await;
    let told = async |calls: usize| {
        for _ in 0..300 {
            if other.calls() >= calls {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(other.calls(), calls);
        other.json(calls - 1)
    };
    let change = |publish: bool, path: &str| json!({ "message": "x", "publish": publish, "edits": [{ "action": "write", "path": path, "content": "text" }] });

    let published = kit.bearer(&eva, "/api/changes", Some(change(true, "Home.md"))).await.json();
    let said = told(1).await;
    assert_eq!(
        (&said["event"], &said["change"]["id"], &said["documents"][0]["path"]),
        (&json!("published"), &published["id"], &json!("Home.md"))
    );

    let proposed = kit.bearer(&caio, "/api/changes", Some(change(false, "New.md"))).await.json();
    let said = told(2).await;
    assert_eq!((&said["event"], &said["change"]["id"]), (&json!("proposed"), &proposed["id"]));
    let rejected = kit.bearer(&eva, &format!("/api/changes/{}/reject", proposed["id"]), Some(json!({ "note": "Not now" }))).await;
    assert_eq!(rejected.status, 200);
    let said = told(3).await;
    assert_eq!((&said["event"], &said["change"]["note"]), (&json!("rejected"), &json!("Not now")));

    let again = kit.bearer(&caio, "/api/changes", Some(change(false, "Other.md"))).await.json();
    told(4).await;
    assert_eq!(kit.bearer(&eva, &format!("/api/changes/{}/approve", again["id"]), Some(json!({ "note": "" }))).await.status, 200);
    let said = told(5).await;
    assert_eq!((&said["event"], &said["change"]["decided_by"]), (&json!("published"), &json!("Eva")));
    // A change that is refused tells nobody.
    let restored = kit.bearer(&eva, "/api/revisions/1/restore", Some(json!({}))).await;
    assert_eq!((restored.status, restored.error()), (409, "Nothing changes: the wiki already has this content.".to_owned()));
    assert_eq!(other.calls(), 5);
}

#[tokio::test]
async fn lets_only_the_owner_name_an_address_and_shows_its_secret_once() {
    let kit = Kit::new().await;
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let access = kit
        .ask("POST", "/api/access", &owner, Some(json!({ "name": "Bia Reis", "kind": "person", "role": "editor", "email": "bia@x.test" })))
        .await
        .json();
    let bia = kit.enter(json!({ "token": access["token"] })).await.cookie();
    assert_eq!(kit.ask("GET", "/api/webhooks", &bia, None).await.status, 403);
    assert_eq!(
        kit.ask("POST", "/api/webhooks", &bia, Some(json!({ "url": "https://a.test/", "events": ["published"] }))).await.status,
        403
    );
    let made =
        kit.ask("POST", "/api/webhooks", &owner, Some(json!({ "url": "https://a.test/hook", "events": ["published", "comment"] }))).await;
    assert_eq!(made.status, 200);
    let made = made.json();
    assert!(made["secret"].as_str().unwrap().starts_with("lwh_"));
    assert_eq!(made.as_object().unwrap().keys().collect::<Vec<_>>(), ["id", "secret"]);
    let listed = kit.ask("GET", "/api/webhooks", &owner, None).await;
    assert_eq!(listed.header("content-type"), "application/json");
    let said = listed.text();
    let listed = listed.json();
    assert_eq!(listed["webhooks"].as_array().unwrap().len(), 1);
    assert_eq!(
        (&listed["webhooks"][0]["id"], &listed["webhooks"][0]["url"], &listed["webhooks"][0]["events"]),
        (&made["id"], &json!("https://a.test/hook"), &json!(["published", "comment"]))
    );
    assert_eq!(listed["events"], json!(["published", "proposed", "rejected", "comment"]));
    assert!(!said.contains(made["secret"].as_str().unwrap()));
    assert_eq!(
        kit.ask("POST", "/api/webhooks", &owner, Some(json!({ "url": "ftp://a.test/", "events": ["published"] }))).await.status,
        400
    );
    let removed = kit.ask("DELETE", &format!("/api/webhooks/{}", made["id"]), &owner, None).await;
    assert_eq!((removed.status, removed.json()), (200, json!({})));
    assert_eq!(kit.ask("GET", "/api/webhooks", &owner, None).await.json()["webhooks"], json!([]));
    // The test of an address over HTTP, and the numbers that are not one.
    assert_eq!(kit.ask("POST", "/api/webhooks/1/test", &owner, None).await.error(), "There is no webhook 1.");
    assert_eq!(kit.ask("POST", "/api/webhooks/abc/test", &owner, None).await.error(), "`abc` is not a number of the wiki.");
    assert_eq!(kit.ask("POST", "/api/webhooks/1/test", &bia, None).await.status, 403);
    assert_eq!(kit.ask("DELETE", "/api/webhooks/1", &bia, None).await.status, 403);
}
