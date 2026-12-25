//! The search by meaning: the three tests that the Node server had for it, and what the Node
//! server asked a model, kept in the database and answered for the documents of
//! `tests/node/meaning.json`.
//!
//! The documents are published through `wiki`, and the module is asked directly. The last two
//! tests ask what the installation joins: a change that is published through
//! `POST /api/changes` is read beside the request, and `GET /api/close` answers what the
//! person who asks may read.
//!
//! The model is a listener on this machine in the two first tests, and a sender that asks no
//! network in the others. No test reaches another machine.
//!
//! `tests/node/meaning.json` was made by the Node server that this server replaced: its
//! search by meaning and its wiki, on a database inside that process, with a `fetch` that
//! stood for the model. Nothing writes the file again; a change that is meant is made in the
//! file.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;
mod network;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::{Request as Asked, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse as _, Response};
use kit::Kit;
use lonely_wiki_core::js::{Pattern, len16, start16, stringify};
use lonely_wiki_server::config::Embeddings;
use lonely_wiki_server::db::{Db, Queries as _};
use lonely_wiki_server::errors::Error;
use lonely_wiki_server::fetch::{self, Answer, Failure, Fetch, Redirect, Request, Sender, sender_of};
use lonely_wiki_server::meaning::{self, Meaning, split};
use lonely_wiki_server::principals::{Kind, Principal, Role};
use lonely_wiki_server::store::Files;
use lonely_wiki_server::stories::Stories;
use lonely_wiki_server::wiki::{EditInput, Submit, Wiki, everything};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

fn fixture() -> Value {
    serde_json::from_str(include_str!("node/meaning.json")).unwrap()
}

fn sha(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What a model that knows three subjects answers for some texts: how many words of each
/// subject a text has. It answers as the services do, in any order.
fn vectors(input: &[Value]) -> Value {
    let subjects = [r"money|payment|refund|cash", r"cat|dog|animal|pet", r"rain|sun|weather"].map(|words| Pattern::new(words, "gi"));
    let mut data: Vec<Value> = input
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let text = text.as_str().unwrap();
            let mut embedding: Vec<Value> = subjects.iter().map(|one| json!(one.all(text).len())).collect();
            embedding.push(json!(0.1));
            json!({ "index": index, "embedding": embedding })
        })
        .collect();
    data.reverse();
    json!({ "data": data })
}

/// One question to the model: the model, the texts and the key.
type Question = (String, Vec<Value>, Option<String>);

/// A model on this machine, for the first two tests.
#[derive(Clone, Default)]
struct Model {
    asked: Arc<Mutex<Vec<Question>>>,
    broken: Arc<AtomicBool>,
}

impl Model {
    async fn open() -> (Self, String) {
        async fn answer(State(model): State<Model>, request: Asked) -> Response {
            let (parts, body) = request.into_parts();
            let key = parts.headers.get("authorization").and_then(|value| value.to_str().ok()).map(str::to_owned);
            let body: Value = serde_json::from_slice(&axum::body::to_bytes(body, usize::MAX).await.unwrap()).unwrap();
            let input = body["input"].as_array().unwrap().clone();
            model.asked.lock().unwrap().push((body["model"].as_str().unwrap().to_owned(), input.clone(), key));
            if model.broken.load(Ordering::SeqCst) {
                return (StatusCode::INTERNAL_SERVER_ERROR, "no memory").into_response();
            }
            ([("content-type", "application/json")], vectors(&input).to_string()).into_response()
        }
        let model = Self::default();
        let address = network::listen(Router::new().fallback(answer).with_state(model.clone())).await;
        (model, format!("{address}/v1/"))
    }

    fn asked(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

/// A wiki with an owner, who publishes.
struct Filled {
    kit: Kit,
    wiki: Wiki,
    owner: Principal,
}

impl Filled {
    async fn open() -> Self {
        let kit = Kit::new().await;
        let owner = kit.create("Ana", Kind::Person, Role::Owner, None).await.0;
        let stories = Stories::new(None, kit.state.config().data.join("stories"));
        let wiki = Wiki::new(kit.db().clone(), Arc::new(stories), Arc::new(Files::new(None)));
        Self { kit, wiki, owner }
    }

    fn db(&self) -> &Db {
        self.kit.db()
    }

    /// The revision that a document has now: `(await wiki.read(path)).revision`.
    async fn revision(&self, path: &str) -> Option<i32> {
        let read = self.wiki.read(path).await.ok()?;
        i32::try_from(read["revision"].as_i64()?).ok()
    }

    async fn submit(&self, edit: EditInput) {
        self.wiki.submit(&self.owner, Submit { message: "x".to_owned(), publish: true, edits: vec![edit] }, &everything).await.unwrap();
    }

    /// Publishes a document, over the revision that it has when it exists.
    async fn publish(&self, path: &str, content: &str) {
        self.submit(EditInput::write(path, content, self.revision(path).await)).await;
    }

    async fn delete(&self, path: &str) {
        self.submit(EditInput::delete(path, self.revision(path).await)).await;
    }

    fn meaning(&self, url: &str, model: &str, key: Option<&str>, send: Sender) -> Meaning {
        Meaning::new(self.db().clone(), Embeddings { url: url.to_owned(), model: model.to_owned(), key: key.map(str::to_owned) }, send)
    }
}

async fn paths(meaning: &Meaning, question: &str) -> Vec<String> {
    meaning.search(question, 10, &[]).await.unwrap().into_iter().map(|one| one.path).collect()
}

#[tokio::test]
async fn finds_a_document_without_its_words_and_reads_only_what_is_new() {
    let (model, url) = Model::open().await;
    let wiki = Filled::open().await;
    wiki.publish("a.md", "# Refunds\n\nThe cash goes back.").await;
    wiki.publish("b.md", "# Dogs\n\nA pet.").await;
    let meaning = wiki.meaning(&url, "m", Some("k"), fetch::sender());
    meaning.sync().await;
    assert_eq!(meaning.problem(), "");
    assert_eq!(paths(&meaning, "payment").await[0], "a.md");
    assert_eq!(paths(&meaning, "animal").await[0], "b.md");
    let hidden = meaning.search("payment", 1, &["a.md".to_owned()]).await.unwrap();
    assert_eq!(hidden.iter().map(|one| one.path.as_str()).collect::<Vec<_>>(), ["b.md"]);
    {
        let asked = model.asked.lock().unwrap();
        assert_eq!((asked[0].0.as_str(), asked[0].2.as_deref()), ("m", Some("Bearer k")));
    }
    let before = model.asked();
    meaning.sync().await;
    assert_eq!(model.asked(), before);
    wiki.publish("b.md", "# Sun\n\nThe weather.").await;
    meaning.sync().await;
    assert_eq!(model.asked(), before + 1);
    assert_eq!(paths(&meaning, "rain").await[0], "b.md");
    wiki.delete("b.md").await;
    meaning.sync().await;
    assert_eq!(paths(&meaning, "rain").await, ["a.md"]);
}

#[tokio::test]
async fn starts_one_reading_for_a_burst_of_publications() {
    let (model, url) = Model::open().await;
    let wiki = Filled::open().await;
    let meaning = Arc::new(wiki.meaning(&url, "m", None, fetch::sender()));
    for at in 0..5 {
        wiki.publish("a.md", &format!("# Refunds\n\nThe cash goes back, {at}.")).await;
        wiki.publish(&format!("b{at}.md"), "# Dogs\n\nA pet.").await;
    }
    for _ in 0..10 {
        meaning.follow();
    }
    // One task holds the search beside this test: the nine other calls started nothing.
    assert_eq!(Arc::strong_count(&meaning), 2);
    // The reading that was asked takes its turn, and this call waits for it.
    tokio::task::yield_now().await;
    meaning.sync().await;
    assert_eq!(meaning.problem(), "");
    // The page that changed five times is sent to the model once, as it is now.
    assert_eq!(model.asked(), 6);
    assert_eq!(paths(&meaning, "payment").await[0], "a.md");
    // A publication after the reading took its turn asks for another.
    let before = model.asked();
    wiki.publish("a.md", "# Sun\n\nThe weather.").await;
    meaning.follow();
    tokio::task::yield_now().await;
    meaning.sync().await;
    assert_eq!(model.asked(), before + 1);
    assert_eq!(paths(&meaning, "rain").await[0], "a.md");
}

#[tokio::test]
async fn reads_everything_again_for_another_model_and_after_the_model_was_off() {
    let (model, url) = Model::open().await;
    let wiki = Filled::open().await;
    wiki.publish("a.md", "# Refunds").await;
    model.broken.store(true, Ordering::SeqCst);
    let first = wiki.meaning(&url, "one", None, fetch::sender());
    first.sync().await;
    assert!(first.problem().contains("500: no memory"), "{}", first.problem());
    let refused = first.search("payment", 5, &[]).await.unwrap_err();
    assert!(refused.to_string().contains("does not work"), "{refused}");
    model.broken.store(false, Ordering::SeqCst);
    first.sync().await;
    assert_eq!(first.problem(), "");
    let second = wiki.meaning(&url, "nomic-embed-text", None, fetch::sender());
    second.sync().await;
    let last = || model.asked.lock().unwrap().last().unwrap().1[0].as_str().unwrap().to_owned();
    assert!(last().starts_with("search_document: Refunds"), "{}", last());
    assert_eq!(paths(&second, "payment").await, ["a.md"]);
    assert_eq!(last(), "search_query: payment");
    // A model without a key is asked without one.
    assert_eq!(model.asked.lock().unwrap().last().unwrap().2, None);
}

#[test]
fn splits_at_paragraphs_and_never_loses_a_word() {
    let words: Vec<String> = (0..900).map(|index| format!("w{index}")).collect();
    let text = format!("{}\n\n{}\n\n{}", words[..100].join(" "), words[100..200].join(" "), words[200..].join(" "));
    let passages = split(&text);
    assert!(passages.iter().map(|one| len16(one)).max().unwrap() <= 1202);
    assert_eq!(passages.join(" ").split_whitespace().collect::<Vec<_>>(), words);
    assert_eq!(split("  \n\n "), Vec::<String>::new());
}

/// A text of the fixture, which is written in parts: some letters, or some letters and how
/// many times they repeat.
fn expand(parts: &Value) -> String {
    parts
        .as_array()
        .unwrap()
        .iter()
        .map(|part| match part {
            Value::String(text) => text.clone(),
            repeated => repeated[0].as_str().unwrap().repeat(usize::try_from(repeated[1].as_u64().unwrap()).unwrap()),
        })
        .collect()
}

#[test]
fn cuts_the_passages_that_the_node_server_cuts() {
    for case in fixture()["passages"].as_array().unwrap() {
        let text = expand(&case["parts"]);
        let cut: Vec<Value> =
            split(&text).iter().map(|one| json!({ "length": len16(one), "sha": sha(one)[..16], "start": start16(one, 40) })).collect();
        assert_eq!(json!(cut), case["passages"], "{}", start16(&text, 60));
    }
}

/// The model of the fixture: a sender that keeps each request and answers as [`vectors`].
fn model_of(asked: &Arc<Mutex<Vec<Request>>>) -> Sender {
    let asked = Arc::clone(asked);
    sender_of(move |request: Request| {
        let body: Value = serde_json::from_slice(request.body.as_deref().unwrap()).unwrap();
        asked.lock().unwrap().push(request);
        async move { Ok(Answer::new(200, vectors(body["input"].as_array().unwrap()).to_string())) }
    })
}

/// A request as the fixture keeps it.
fn kept_request(request: &Request) -> Value {
    let body = String::from_utf8(request.body.as_deref().unwrap().to_vec()).unwrap();
    let parsed: Value = serde_json::from_str(&body).unwrap();
    let headers: serde_json::Map<String, Value> = request.headers.iter().map(|(name, value)| (name.clone(), json!(value))).collect();
    let redirect = match request.redirect {
        Redirect::Refuse => "error",
        Redirect::Follow => "follow",
        Redirect::Leave => "manual",
    };
    json!({
        "url": request.url, "method": request.method.as_str(), "redirect": redirect, "headers": headers,
        "model": parsed["model"], "texts": parsed["input"].as_array().unwrap().len(), "first": start16(parsed["input"][0].as_str().unwrap(), 80),
        "body": sha(&body), "length": len16(&body),
    })
}

/// Each passage that the database holds, in one line, as the fixture keeps it.
async fn kept(db: &Db) -> Vec<String> {
    db.query(
        "select d.path, p.revision_id as revision, p.model, p.text, p.vector from passages p join documents d on d.id = p.document_id order by p.id",
        &[],
    )
    .await
    .unwrap()
    .iter()
    .map(|row| {
        let (path, revision, model, text, vector): (String, i32, String, String, Vec<u8>) =
            (row.get("path"), row.get("revision"), row.get("model"), row.get("text"), row.get("vector"));
        let hex: String = vector.iter().map(|byte| format!("{byte:02x}")).collect();
        format!("{path}|{revision}|{model}|{}|{}|{hex}", len16(&text), &sha(&text)[..16])
    })
    .collect()
}

fn texts(value: &Value) -> Vec<String> {
    value.as_array().unwrap().iter().map(|one| one.as_str().unwrap().to_owned()).collect()
}

/// What a search answers or refuses, as the fixture keeps it.
fn said(result: Result<Vec<meaning::Close>, Error>) -> Value {
    match result {
        Ok(found) => json!({ "found": found }),
        Err(Error::Internal(reason)) => json!({ "status": null, "message": reason }),
        Err(refused) => json!({ "status": refused.status(), "message": refused.to_string() }),
    }
}

#[tokio::test]
async fn reads_keeps_and_finds_what_the_node_server_does() {
    let fixture = fixture();
    let wiki = Filled::open().await;
    for document in fixture["documents"].as_array().unwrap() {
        let content = document["content"].as_str().map_or_else(
            || {
                let (paragraph, count) = (document["paragraph"].as_str().unwrap(), document["count"].as_u64().unwrap());
                (0..count).map(|n| paragraph.replace("{n}", &n.to_string())).collect::<Vec<_>>().join("\n\n")
            },
            str::to_owned,
        );
        wiki.publish(document["path"].as_str().unwrap(), &content).await;
    }
    let asked = Arc::new(Mutex::new(Vec::new()));
    let meaning = wiki.meaning("http://model.test/v1//", "m", Some("k-of-the-model"), model_of(&asked));
    let steps = fixture["steps"].as_array().unwrap();
    for (at, step) in steps.iter().enumerate() {
        let name = step["name"].as_str().unwrap();
        if at == 2 {
            wiki.publish("pets/Dogs.md", "# Dogs\n\nNow about the sun and the weather.").await;
            wiki.delete("Empty.md").await;
        }
        asked.lock().unwrap().clear();
        meaning.sync().await;
        assert_eq!(meaning.problem(), step["problem"].as_str().unwrap(), "{name}");
        let requests: Vec<Value> = asked.lock().unwrap().iter().map(kept_request).collect();
        let expected = step["asked"].as_array().unwrap();
        assert_eq!(requests.len(), expected.len(), "{name}");
        for (request, expected) in requests.iter().zip(expected) {
            assert_eq!(stringify(request), stringify(expected), "{name}");
        }
        assert_eq!(kept(wiki.db()).await, texts(&step["kept"]), "{name}");
    }
    for case in fixture["found"].as_array().unwrap() {
        let question = case["question"].as_str().unwrap();
        asked.lock().unwrap().clear();
        let limit = usize::try_from(case["limit"].as_u64().unwrap()).unwrap();
        let found = meaning.search(question, limit, &texts(&case["hidden"])).await.unwrap();
        // As text, so that the order of the keys is compared too.
        assert_eq!(stringify(&json!(found)), stringify(&case["found"]), "{question}");
        let requests: Vec<Value> = asked.lock().unwrap().iter().map(kept_request).collect();
        assert_eq!(stringify(&json!(requests)), stringify(&case["asked"]), "{question}");
        assert!(asked.lock().unwrap().iter().all(|request| request.wait == Some(Duration::from_secs(10))));
    }

    // What the wiki says of a model that answers something else.
    for case in fixture["refused"].as_array().unwrap() {
        let (status, body) = (u16::try_from(case["status"].as_u64().unwrap()).unwrap(), case["body"].as_str().unwrap().to_owned());
        let shown = body.clone();
        let answers: Sender = sender_of(move |_| {
            let body = body.clone();
            async move { Ok(Answer::new(status, body)) }
        });
        let other = wiki.meaning("http://model.test/v1", "m", None, answers);
        let mut result = said(other.search("payment", 5, &[]).await);
        let mut expected = case["result"].clone();
        expected.as_object_mut().unwrap().remove("name");
        // The reader of JSON of this server says in its own words what is wrong in a text that
        // is not JSON. Only a text that ends too soon has the words of Node.
        if expected["message"].as_str().is_some_and(|message| message.ends_with("is not valid JSON")) {
            let start = "The model for the search by meaning, m, does not work: ";
            assert!(result["message"].as_str().unwrap().starts_with(start), "{result}");
            result["message"] = json!(start);
            expected["message"] = json!(start);
        }
        assert_eq!(stringify(&result), stringify(&expected), "{status} {shown}");
    }
    for case in fixture["failures"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap().to_owned();
        let fails: Sender = sender_of(move |_| {
            let failure = match name.as_str() {
                "refused" => Failure::failed("connect ECONNREFUSED 127.0.0.1:1"),
                "redirect" => Failure::failed("unexpected redirect"),
                "timeout" => Failure::timeout(),
                _ => Failure::new("fetch failed"),
            };
            async move { Err(failure) }
        });
        let other = wiki.meaning("http://model.test/v1", "m", None, fails);
        assert_eq!(said(other.search("payment", 5, &[]).await), case["result"], "{}", case["name"]);
    }

    // A model that fails: the reading stops after three documents one after the other.
    let asked = Arc::new(Mutex::new(0_usize));
    let counted = Arc::clone(&asked);
    let off: Sender = sender_of(move |_| {
        *counted.lock().unwrap() += 1;
        async { Ok(Answer::new(500, "no memory")) }
    });
    let other = wiki.meaning("http://model.test/v1", "another", None, off);
    other.sync().await;
    let broken = &fixture["broken"];
    assert_eq!(other.problem(), broken["problem"].as_str().unwrap());
    assert_eq!(json!(*asked.lock().unwrap()), broken["asked"]);
    assert_eq!(json!(kept(wiki.db()).await.len()), broken["kept"]);
}

#[tokio::test]
async fn puts_before_each_text_the_word_that_its_model_wants() {
    let wiki = Filled::open().await;
    wiki.publish("a.md", "# Refunds\n\nThe cash.").await;
    for case in fixture()["prefixes"].as_array().unwrap() {
        let model = case["model"].as_str().unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let meaning = wiki.meaning("http://model.test/v1", model, None, model_of(&asked));
        meaning.sync().await;
        assert_eq!(meaning.problem(), "", "{model}");
        meaning.search("payment", 1, &[]).await.unwrap();
        let asked = asked.lock().unwrap();
        let first =
            |request: &Request| -> Value { serde_json::from_slice::<Value>(request.body.as_deref().unwrap()).unwrap()["input"][0].clone() };
        assert_eq!((first(&asked[0]), first(asked.last().unwrap())), (case["passage"].clone(), case["question"].clone()), "{model}");
        assert_eq!(json!(asked[0].header_of("authorization")), case["key"], "{model}");
        // What the wiki waits for a reading, and for a question: 120 and 10 seconds.
        assert_eq!((asked[0].wait, asked.last().unwrap().wait), (Some(Duration::from_secs(120)), Some(Duration::from_secs(10))));
    }
}

#[tokio::test]
async fn reads_what_was_published_when_the_installation_names_a_model() {
    // Without a model the search by meaning is off, and nothing is asked.
    let kit = Kit::new().await;
    assert!(meaning::of(&kit.state).is_none());
    meaning::sync(&kit.state);
    let (_, owner) = kit.create("Ana", Kind::Person, Role::Owner, None).await;
    let off = kit.bearer(&owner, "/api/close?q=payment", None).await;
    assert_eq!((off.status, off.text().as_str()), (200, "[]"));

    let asked = Arc::new(Mutex::new(Vec::new()));
    let kit = Kit::with(|config| {
        config.embeddings =
            Some(Embeddings { url: "http://model.test/v1".to_owned(), model: "m".to_owned(), key: Some("hush-of-the-model".to_owned()) });
    })
    .await;
    kit.state.put(Fetch::new(model_of(&asked)));
    let (_, owner) = kit.create("Ana", Kind::Person, Role::Owner, None).await;
    let (_, reader) = kit.create("Rui", Kind::Person, Role::Reader, None).await;
    let edits = json!([
        { "action": "write", "path": "a.md", "content": "# Refunds\n\nThe cash goes back." },
        { "action": "write", "path": "staff/Pay.md", "content": "# Pay\n\nThe money of each person." },
    ]);
    let change = json!({ "message": "x", "publish": true, "edits": edits });
    // The change tells `events::published`, and the reading runs beside the request.
    assert_eq!(kit.bearer(&owner, "/api/changes", Some(change)).await.status, 200);
    let meaning = meaning::of(&kit.state).unwrap();
    for _ in 0..200 {
        if !kept(kit.db()).await.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(!kept(kit.db()).await.is_empty(), "the change that was published started the reading");
    // The readings wait for each other: the second found nothing left to read.
    meaning.sync().await;
    assert_eq!(kept(kit.db()).await.len(), 2);
    assert_eq!(asked.lock().unwrap().len(), 2);
    assert_eq!(meaning.problem(), "");
    assert_eq!(paths(&meaning, "payment").await, ["staff/Pay.md", "a.md"]);

    // `GET /api/close`: the ten documents closest to a question, of what who asks may read.
    let close = kit.bearer(&reader, "/api/close?q=payment", None).await;
    assert_eq!((close.status, close.header("content-type")), (200, "application/json"));
    assert_eq!(
        close.text(),
        r##"[{"path":"staff/Pay.md","title":"Pay","kind":"page","tags":[],"revision":2,"snippet":"# Pay The money of each person."},{"path":"a.md","title":"Refunds","kind":"page","tags":[],"revision":1,"snippet":"# Refunds The cash goes back."}]"##
    );
    kit.bearer(&owner, "/api/closed", Some(json!({ "folder": "staff", "readers": [] }))).await;
    let close = kit.bearer(&reader, "/api/close?q=payment", None).await.json();
    assert_eq!(close.as_array().unwrap().iter().map(|one| one["path"].as_str().unwrap()).collect::<Vec<_>>(), ["a.md"]);
    assert_eq!(kit.bearer(&owner, "/api/close?q=payment", None).await.json().as_array().unwrap().len(), 2);
    // No question is the question "", which the model is asked as any other.
    assert_eq!(kit.bearer(&reader, "/api/close", None).await.status, 200);
    assert_eq!(kit.bearer("", "/api/close?q=payment", None).await.status, 401);
    // The key of the model is in no text that describes the module.
    assert!(!format!("{meaning:?}").contains("hush"));
}
