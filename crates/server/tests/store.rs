//! The storage of files outside the database: the signature of S3 compared with what
//! `aws4fetch` signs in the Node server, and the five tests of
//! `apps/server/test/store.test.ts` at the level of the module.
//!
//! Each of the five is here twice. First at the level of the module, with the name of its
//! TypeScript test: what goes to the bucket, what the database is given to hold, and what
//! comes back. Then in full, through a wiki that keeps its files in the bucket, with
//! `_through_the_wiki` after the name: when the wiki keeps, where it reads, and `moveToStorage`.
//!
//! The bucket is a listener on this machine, in memory, that answers as S3 does and refuses a
//! request that is not signed. No test reaches another machine.
//!
//! The signatures of `tests/node/store.json` were made by `node crates/server/tests/node/fixtures.mjs`:
//! `s3()` of `apps/server/src/store.ts`, which signs with `aws4fetch` 1.0.20, wrote and read
//! one key in eight buckets with the clock stopped at `2026-12-24T12:34:56.789Z`, and the script
//! kept the method, the address and the headers of each request.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;
mod network;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Request as Asked, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kit::Kit;
use lonely_wiki_core::Kind;
use lonely_wiki_core::js::Pattern;
use lonely_wiki_server::config;
use lonely_wiki_server::errors::Error;
use lonely_wiki_server::fetch::{self, Answer, Request, Sender, sender_of};
use lonely_wiki_server::principals::{self, Principal, Role};
use lonely_wiki_server::store::{self, Files, Store, s3};
use lonely_wiki_server::stories::Stories;
use lonely_wiki_server::wiki::{EditInput, Submit, Wiki, everything};
use serde_json::{Value, json};

const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn pdf() -> String {
    STANDARD.encode("%PDF-1.7\n%%EOF\n")
}

fn fixture() -> Value {
    serde_json::from_str(include_str!("node/store.json")).unwrap()
}

/// A bucket in memory that answers as S3 does, and refuses a request that is not signed.
#[derive(Clone, Default)]
struct Bucket {
    held: Arc<Mutex<BTreeMap<String, Bytes>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Bucket {
    async fn open() -> (Self, String) {
        async fn answer(State(bucket): State<Bucket>, request: Asked) -> Response {
            let (parts, body) = request.into_parts();
            let header = |name: &str| parts.headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default().to_owned();
            let signed = Pattern::new(
                r"^AWS4-HMAC-SHA256 Credential=key-of-the-wiki\/\d{8}\/auto\/s3\/aws4_request, SignedHeaders=[\w;-]+, Signature=[0-9a-f]{64}$",
                "",
            )
            .test(&header("authorization"));
            let url = parts.uri.to_string();
            bucket.asked.lock().unwrap().push(format!("{} {url}", parts.method));
            if !signed || header("x-amz-content-sha256").is_empty() {
                return (StatusCode::FORBIDDEN, "<Error><Code>SignatureDoesNotMatch</Code></Error>").into_response();
            }
            if parts.method == "PUT" {
                let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
                bucket.held.lock().unwrap().insert(url, bytes);
                return StatusCode::OK.into_response();
            }
            let found = bucket.held.lock().unwrap().get(&url).cloned();
            match found {
                Some(bytes) => bytes.into_response(),
                None => (StatusCode::NOT_FOUND, "<Error><Code>NoSuchKey</Code></Error>").into_response(),
            }
        }
        let bucket = Self::default();
        let address = network::listen(Router::new().fallback(answer).with_state(bucket.clone())).await;
        (bucket, address)
    }

    fn size(&self) -> usize {
        self.held.lock().unwrap().len()
    }

    fn asked(&self) -> usize {
        self.asked.lock().unwrap().len()
    }

    fn clear(&self) {
        self.held.lock().unwrap().clear();
    }
}

fn options(url: String, key_id: &str, secret: &str) -> config::Files {
    config::Files { url, region: "auto".to_owned(), key_id: key_id.to_owned(), secret: secret.to_owned() }
}

/// The storage of the tests: the bucket of this machine, under a folder, with the key that it takes.
fn storage(address: &str) -> Store {
    s3(&options(format!("{address}/wiki/files"), "key-of-the-wiki", "hush"), fetch::sender())
}

fn reference() -> Pattern {
    Pattern::new(r"^blob:sha256:[0-9a-f]{64}$", "")
}

/// What an error that the wiki does not explain to the person says in the log.
fn reason(error: &Error) -> String {
    match error {
        Error::Internal(reason) => reason.clone(),
        other => panic!("the storage failed in a way that the wiki explains: {other}"),
    }
}

#[tokio::test]
async fn holds_the_bytes_of_an_image_and_of_a_file_and_the_database_only_their_name() {
    let (bucket, address) = Bucket::open().await;
    let files = Files::new(Some(storage(&address)));
    let image = files.keep(Some(Kind::Image), PIXEL).await.unwrap();
    let file = files.keep(Some(Kind::File), &pdf()).await.unwrap();
    assert!(reference().test(&image) && reference().test(&file), "{image} {file}");
    assert_ne!(image, file);
    let held = bucket.held.lock().unwrap().clone();
    let key = Pattern::new(r"^\/wiki\/files\/sha256\/[0-9a-f]{2}\/[0-9a-f]{64}$", "");
    assert!(held.keys().all(|one| key.test(one)), "{:?}", held.keys());
    let mut values: Vec<String> = held.values().map(|bytes| STANDARD.encode(bytes)).collect();
    values.sort();
    let mut expected = vec![pdf(), PIXEL.to_owned()];
    expected.sort();
    assert_eq!(values, expected);
    // The name of a file is the fingerprint of its bytes, under its two first letters.
    let hash = image.strip_prefix("blob:sha256:").unwrap();
    assert!(held.contains_key(&format!("/wiki/files/sha256/{}/{hash}", &hash[..2])));
    // A page is text, whatever it says, and stays in the database.
    let page = format!("blob:sha256:{}", "0".repeat(64));
    let before = bucket.asked();
    assert_eq!(files.keep(Some(Kind::Page), &page).await.unwrap(), page);
    assert_eq!(files.whole(Some(Kind::Page), &page).await.unwrap(), page);
    assert_eq!(files.keep(None, PIXEL).await.unwrap(), PIXEL);
    assert_eq!(bucket.asked(), before);
}

#[tokio::test]
async fn gives_the_bytes_back_wherever_the_wiki_reads_them() {
    let (bucket, address) = Bucket::open().await;
    let files = Files::new(Some(storage(&address)));
    let image = files.keep(Some(Kind::Image), PIXEL).await.unwrap();
    let file = files.keep(Some(Kind::File), &pdf()).await.unwrap();
    // Another process of the wiki, which kept nothing in memory, reads from the bucket.
    let other = Files::new(Some(storage(&address)));
    assert_eq!(other.whole(Some(Kind::Image), &image).await.unwrap(), PIXEL);
    // Rows as the database gives them: the kind when the row has one, or else what the path says.
    let mut rows = vec![
        json!({ "path": "a.png", "kind": "image", "content": image, "before": null, "read": image }),
        json!({ "path": "rules/Fees.pdf", "content": file }),
        json!({ "path": "Home.md", "kind": "page", "content": image }),
        json!({ "path": "a.png", "kind": "page", "content": image }),
        json!({ "kind": "file", "content": PIXEL, "other": file }),
        json!({ "content": image }),
    ];
    other.rows(&mut rows, &["content", "before", "read", "absent"]).await.unwrap();
    assert_eq!(
        json!(rows),
        json!([
            { "path": "a.png", "kind": "image", "content": PIXEL, "before": null, "read": PIXEL },
            { "path": "rules/Fees.pdf", "content": pdf() },
            { "path": "Home.md", "kind": "page", "content": image },
            { "path": "a.png", "kind": "page", "content": image },
            { "kind": "file", "content": PIXEL, "other": file },
            { "content": image },
        ])
    );
    let before = bucket.asked();
    assert_eq!(other.whole(Some(Kind::Image), &image).await.unwrap(), PIXEL);
    assert_eq!(other.whole(Some(Kind::File), &file).await.unwrap(), pdf());
    assert_eq!(bucket.asked(), before);
}

#[tokio::test]
async fn keeps_the_same_bytes_once_and_a_proposal_in_the_database_until_it_is_published() {
    let (bucket, address) = Bucket::open().await;
    let files = Files::new(Some(storage(&address)));
    let one = files.keep(Some(Kind::Image), PIXEL).await.unwrap();
    // The same picture elsewhere.
    assert_eq!(files.keep(Some(Kind::Image), PIXEL).await.unwrap(), one);
    assert_eq!(bucket.size(), 1);
    assert_eq!(bucket.asked.lock().unwrap().iter().filter(|asked| asked.starts_with("PUT ")).count(), 1);
    // Another process asks the bucket whether it has the bytes, and writes nothing.
    let other = Files::new(Some(storage(&address)));
    assert_eq!(other.keep(Some(Kind::Image), PIXEL).await.unwrap(), one);
    assert_eq!(bucket.asked.lock().unwrap().iter().filter(|asked| asked.starts_with("PUT ")).count(), 1);
    // What the database already holds as a name stays a name, and asks nothing.
    let before = bucket.asked();
    assert_eq!(other.keep(Some(Kind::Image), &one).await.unwrap(), one);
    assert_eq!(bucket.asked(), before);
    assert_eq!(files.keep(Some(Kind::File), &pdf()).await.unwrap().len(), one.len());
    assert_eq!(bucket.size(), 2);
}

#[tokio::test]
async fn moves_there_what_the_database_held_before_and_says_so_when_the_storage_is_gone() {
    let (bucket, address) = Bucket::open().await;
    // A wiki without a storage holds the base64 itself.
    let plain = Files::new(None);
    assert!(plain.store().is_none());
    assert_eq!(plain.keep(Some(Kind::Image), PIXEL).await.unwrap(), PIXEL);
    assert_eq!(plain.whole(Some(Kind::Image), PIXEL).await.unwrap(), PIXEL);
    let files = Files::new(Some(storage(&address)));
    assert_eq!(files.store().map(Store::name), Some(format!("{}/wiki/files", address.trim_start_matches("http://")).as_str()));
    let name = files.keep(Some(Kind::Image), PIXEL).await.unwrap();
    assert!(name.starts_with("blob:sha256:"));
    assert_eq!(files.whole(Some(Kind::Image), &name).await.unwrap(), PIXEL);
    let refused = plain.whole(Some(Kind::Image), &name).await.unwrap_err();
    assert_eq!(
        (refused.status(), refused.to_string().as_str()),
        (502, "This file is in a storage of files, and the wiki has none now. Set FILES_URL as it was.")
    );
    bucket.clear();
    let refused = Files::new(Some(storage(&address))).whole(Some(Kind::Image), &name).await.unwrap_err();
    assert_eq!(
        (refused.status(), refused.to_string()),
        (502, format!("The storage of files at {}/wiki/files does not have this file any more.", address.trim_start_matches("http://")))
    );
    // A bucket that gives other bytes under the name is not believed.
    let key = format!("/wiki/files/sha256/{}/{}", &name[12..14], &name[12..]);
    bucket.held.lock().unwrap().insert(key, Bytes::from_static(b"other bytes"));
    let refused = Files::new(Some(storage(&address))).whole(Some(Kind::Image), &name).await.unwrap_err();
    assert_eq!(
        (refused.status(), refused.to_string()),
        (502, format!("The storage of files at {}/wiki/files gave other bytes for this file.", address.trim_start_matches("http://")))
    );
}

#[tokio::test]
async fn says_what_the_storage_answered_when_it_refuses_the_key() {
    let (bucket, address) = Bucket::open().await;
    let wrong = Files::new(Some(s3(&options(format!("{address}/wiki"), "another", "x"), fetch::sender())));
    let refused = wrong.keep(Some(Kind::Image), PIXEL).await.unwrap_err();
    // The person reads that the wiki failed, and the log has what the storage answered.
    assert_eq!(refused.status(), 500);
    assert_eq!(reason(&refused), "The storage of files answered 403 to a reading. <Error><Code>SignatureDoesNotMatch</Code></Error>");
    let store = s3(&options(format!("{address}/wiki"), "another", "x"), fetch::sender());
    let refused = store.put("sha256/ab/abc", Bytes::from_static(b"x")).await.unwrap_err();
    assert_eq!(reason(&refused), "The storage of files answered 403 to a write. <Error><Code>SignatureDoesNotMatch</Code></Error>");
    assert_eq!(bucket.size(), 0);
}

// ---------------------------------------------------------------------------------------------
// The five tests in full, through a wiki that keeps its files in the bucket
// ---------------------------------------------------------------------------------------------

/// `beforeEach` of `store.test.ts`: the bucket, a wiki that keeps its files there, its owner
/// and an agent that proposes.
struct Kept {
    kit: Kit,
    bucket: Bucket,
    address: String,
    wiki: Wiki,
    owner: Principal,
    agent: Principal,
}

impl Kept {
    async fn new() -> Self {
        let (bucket, address) = Bucket::open().await;
        let kit = Kit::new().await;
        let (owner, _) = kit.create("Ana Lima", principals::Kind::Person, Role::Owner, None).await;
        let (agent, _) = kit.create("claude", principals::Kind::Agent, Role::Proposer, None).await;
        let wiki = Self::wiki_of(&kit, Files::new(Some(storage(&address))));
        Self { kit, bucket, address, wiki, owner, agent }
    }

    /// A wiki over the same database with other files: another process, which kept nothing in memory.
    fn wiki_of(kit: &Kit, files: Files) -> Wiki {
        Wiki::new(kit.db().clone(), Arc::new(Stories::new(None, kit.state.config().data.join("stories"))), Arc::new(files))
    }

    fn other(&self, files: Files) -> Wiki {
        Self::wiki_of(&self.kit, files)
    }

    async fn publish(&self, message: &str, edits: Vec<EditInput>) -> Result<i32, Error> {
        Ok(self.wiki.submit(&self.owner, Submit { message: message.to_owned(), publish: true, edits }, &everything).await?.id)
    }

    async fn in_database(&self, path: &str) -> Vec<String> {
        use lonely_wiki_server::db::Queries as _;
        let rows = self.kit.db().query("select r.content from revisions r where r.path = $1 order by r.id", &[&path]).await.unwrap();
        rows.iter().map(|row| row.get("content")).collect()
    }
}

fn content(value: &Value) -> &str {
    value["content"].as_str().unwrap()
}

fn number(value: &Value) -> i32 {
    i32::try_from(value.as_i64().unwrap()).unwrap()
}

#[tokio::test]
async fn holds_the_bytes_of_an_image_and_of_a_file_and_the_database_only_their_name_through_the_wiki() {
    let kept = Kept::new().await;
    let page = format!("blob:sha256:{}", "0".repeat(64));
    let fill = vec![
        EditInput::write("a.png", PIXEL, None),
        EditInput::write("rules/Fees.pdf", &pdf(), None),
        EditInput::write("Home.md", &page, None),
    ];
    kept.publish("Fill", fill).await.unwrap();
    let held = kept.in_database("a.png").await;
    assert!(held.len() == 1 && reference().test(&held[0]), "{held:?}");
    let bucket = kept.bucket.held.lock().unwrap().clone();
    let key = Pattern::new(r"^\/wiki\/files\/sha256\/[0-9a-f]{2}\/[0-9a-f]{64}$", "");
    assert!(bucket.keys().all(|one| key.test(one)), "{:?}", bucket.keys());
    let mut values: Vec<String> = bucket.values().map(|bytes| STANDARD.encode(bytes)).collect();
    values.sort();
    let mut expected = vec![pdf(), PIXEL.to_owned()];
    expected.sort();
    assert_eq!(values, expected);
    // A page is text, whatever it says, and stays in the database.
    assert_eq!(content(&kept.wiki.read("Home.md").await.unwrap()), page);
    assert_eq!(kept.in_database("Home.md").await, [page]);
}

#[tokio::test]
async fn gives_the_bytes_back_wherever_the_wiki_reads_them_through_the_wiki() {
    let kept = Kept::new().await;
    kept.publish("Fill", vec![EditInput::write("a.png", PIXEL, None), EditInput::write("rules/Fees.pdf", &pdf(), None)]).await.unwrap();
    // Another process of the wiki, which kept nothing in memory, reads from the bucket.
    let other = kept.other(Files::new(Some(storage(&kept.address))));
    let image = other.read("a.png").await.unwrap();
    assert_eq!(content(&image), PIXEL);
    assert_eq!(content(&other.revision(number(&image["revision"])).await.unwrap()), PIXEL);
    let contents = other.contents().await.unwrap();
    assert_eq!(contents.iter().find(|one| one.path == "rules/Fees.pdf").unwrap().content, pdf());
    let after = other.revisions_after(0).await.unwrap();
    let mut read: Vec<&str> = after.iter().map(content).collect();
    read.sort_unstable();
    let mut expected = [pdf(), PIXEL.to_owned()];
    expected.sort();
    assert_eq!(read, expected);
    let before = kept.bucket.asked();
    other.read("a.png").await.unwrap();
    assert_eq!(kept.bucket.asked(), before);
}

#[tokio::test]
async fn keeps_the_same_bytes_once_and_a_proposal_in_the_database_until_it_is_published_through_the_wiki() {
    let kept = Kept::new().await;
    kept.publish("One", vec![EditInput::write("a.png", PIXEL, None)]).await.unwrap();
    kept.publish("The same picture elsewhere", vec![EditInput::write("b.png", PIXEL, None)]).await.unwrap();
    assert_eq!(kept.bucket.size(), 1);
    let revision = number(&kept.wiki.read("a.png").await.unwrap()["revision"]);
    let again = kept.publish("Again", vec![EditInput::write("a.png", PIXEL, Some(revision))]).await.unwrap_err();
    assert!(again.to_string().contains("Nothing changes"), "{again}");
    let proposal = Submit { message: "A file".to_owned(), publish: false, edits: vec![EditInput::write("c.pdf", &pdf(), None)] };
    let proposed = kept.wiki.submit(&kept.agent, proposal, &everything).await.unwrap();
    assert_eq!(kept.bucket.size(), 1);
    assert_eq!(kept.wiki.change(proposed.id, &everything).await.unwrap().edits[0].after.as_deref(), Some(pdf().as_str()));
    kept.wiki.approve(&kept.owner, proposed.id, "", &everything).await.unwrap();
    assert_eq!(kept.bucket.size(), 2);
    assert_eq!(kept.wiki.change(proposed.id, &everything).await.unwrap().edits[0].after.as_deref(), Some(pdf().as_str()));
    assert_eq!(content(&kept.wiki.read("c.pdf").await.unwrap()), pdf());
}

#[tokio::test]
async fn moves_there_what_the_database_held_before_and_says_so_when_the_storage_is_gone_through_the_wiki() {
    let kept = Kept::new().await;
    let plain = kept.other(Files::new(None));
    let before = Submit { message: "Before".to_owned(), publish: true, edits: vec![EditInput::write("old.png", PIXEL, None)] };
    plain.submit(&kept.owner, before, &everything).await.unwrap();
    assert_eq!(kept.in_database("old.png").await, [PIXEL]);
    let none = plain.move_to_storage().await.unwrap_err();
    assert!(none.to_string().contains("no storage of files"), "{none}");
    assert_eq!(kept.wiki.move_to_storage().await.unwrap(), 1);
    assert_eq!(kept.wiki.move_to_storage().await.unwrap(), 0);
    assert!(kept.in_database("old.png").await[0].starts_with("blob:sha256:"));
    assert_eq!(content(&kept.wiki.read("old.png").await.unwrap()), PIXEL);
    let gone = plain.read("old.png").await.unwrap_err();
    assert!(gone.to_string().contains("has none now"), "{gone}");
    kept.bucket.clear();
    let lost = kept.other(Files::new(Some(storage(&kept.address)))).read("old.png").await.unwrap_err();
    assert!(lost.to_string().contains("does not have this file any more"), "{lost}");
}

#[tokio::test]
async fn says_what_the_storage_answered_when_it_refuses_the_key_through_the_wiki() {
    let kept = Kept::new().await;
    let wrong = kept.other(Files::new(Some(s3(&options(format!("{}/wiki", kept.address), "another", "x"), fetch::sender()))));
    let change = Submit { message: "x".to_owned(), publish: true, edits: vec![EditInput::write("a.png", PIXEL, None)] };
    let refused = wrong.submit(&kept.owner, change, &everything).await.unwrap_err();
    let said = Pattern::new("answered 403 .*SignatureDoesNotMatch", "");
    assert!(said.test(&reason(&refused)), "{}", reason(&refused));
    assert_eq!(kept.in_database("a.png").await, Vec::<String>::new());
}

/// A sender that keeps each request and answers each one with the next of some answers, and
/// with the last of them from then on.
fn recorded(asked: &Arc<Mutex<Vec<Request>>>, answers: Vec<Answer>) -> Sender {
    let (asked, count) = (Arc::clone(asked), Arc::new(AtomicUsize::new(0)));
    sender_of(move |request: Request| {
        asked.lock().unwrap().push(request);
        let at = count.fetch_add(1, Ordering::SeqCst).min(answers.len() - 1);
        let answer = answers[at].clone();
        async move { Ok(answer) }
    })
}

#[tokio::test]
async fn signs_a_request_as_aws4fetch_does() {
    let fixture = fixture();
    let moment = fixture["moment"].as_str().unwrap();
    assert_eq!(moment, "2026-12-24T12:34:56.789Z");
    // The milliseconds of that moment: `Date.parse` of Node.
    let now = 1_798_115_696_789_i64;
    let key = fixture["key"].as_str().unwrap();
    for bucket in fixture["signed"].as_array().unwrap() {
        let given = &bucket["options"];
        let text = |name: &str| given[name].as_str().unwrap().to_owned();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let store = s3(
            &config::Files { url: text("url"), region: text("region"), key_id: text("keyId"), secret: text("secret") },
            recorded(&asked, vec![Answer::new(200, "x")]),
        )
        .with_clock(Arc::new(move || now));
        assert_eq!(store.name(), bucket["name"].as_str().unwrap());
        store.put(key, Bytes::from_static(b"x")).await.unwrap();
        assert_eq!(store.get(key).await.unwrap().as_deref(), Some(b"x".as_slice()));
        let asked = asked.lock().unwrap();
        let calls = bucket["calls"].as_array().unwrap();
        assert_eq!(asked.len(), calls.len());
        for (request, call) in asked.iter().zip(calls) {
            let url = text("url");
            assert_eq!(request.method.as_str(), call["method"].as_str().unwrap(), "{url}");
            assert_eq!(request.url, call["url"].as_str().unwrap(), "{url}");
            let mut headers: Vec<(String, String)> = request.headers.clone();
            headers.sort();
            let expected: Vec<(String, String)> = call["headers"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(name, value)| (name.clone(), value.as_str().unwrap().to_owned()))
                .collect();
            assert_eq!(headers, expected, "{url}");
        }
        assert_eq!(asked[0].body.as_deref(), Some(b"x".as_slice()));
        assert!(asked[1].body.is_none());
    }
}

#[tokio::test]
async fn asks_again_when_the_storage_is_busy_as_aws4fetch_does() {
    // 500 and more, and 429, are asked again, each time with a signature of its moment.
    let asked = Arc::new(Mutex::new(Vec::new()));
    let moments = Arc::new(AtomicUsize::new(0));
    let clock = {
        let moments = Arc::clone(&moments);
        Arc::new(move || 1_798_115_696_789_i64 + 1000 * i64::try_from(moments.fetch_add(1, Ordering::SeqCst)).unwrap())
    };
    let busy = vec![Answer::new(503, "busy"), Answer::new(429, "slow down"), Answer::new(500, ""), Answer::new(200, "bytes")];
    let store = s3(&options("http://bucket.test/wiki".to_owned(), "k", "s"), recorded(&asked, busy)).with_clock(clock).with_retry_wait(0.0);
    assert_eq!(store.get("a").await.unwrap().as_deref(), Some(b"bytes".as_slice()));
    let dates: Vec<String> = asked.lock().unwrap().iter().map(|request| request.header_of("x-amz-date").unwrap().to_owned()).collect();
    assert_eq!(dates, ["20261224T123456Z", "20261224T123457Z", "20261224T123458Z", "20261224T123459Z"]);
    let signatures: std::collections::BTreeSet<String> =
        asked.lock().unwrap().iter().map(|request| request.header_of("authorization").unwrap().to_owned()).collect();
    assert_eq!(signatures.len(), 4);

    // What is not a success and not busy is answered at once: nothing under the key, or a refusal.
    let asked = Arc::new(Mutex::new(Vec::new()));
    let store =
        s3(&options("http://bucket.test/wiki".to_owned(), "k", "s"), recorded(&asked, vec![Answer::new(404, "")])).with_retry_wait(0.0);
    assert_eq!(store.get("a").await.unwrap(), None);
    assert_eq!(asked.lock().unwrap().len(), 1);

    // After ten more tries the wiki says what the storage answered, in one line of at most 200 letters.
    let asked = Arc::new(Mutex::new(Vec::new()));
    let long = format!("<Error>\n  <Code>SlowDown</Code>\n\t<Message>{}</Message></Error>", "m".repeat(300));
    let store =
        s3(&options("http://bucket.test/wiki".to_owned(), "k", "s"), recorded(&asked, vec![Answer::new(503, long)])).with_retry_wait(0.0);
    let refused = store.put("a", Bytes::from_static(b"x")).await.unwrap_err();
    assert_eq!(asked.lock().unwrap().len(), 11);
    assert_eq!(
        reason(&refused),
        format!(
            "The storage of files answered 503 to a write. <Error> <Code>SlowDown</Code> <Message>{}",
            "m".repeat(200 - "<Error> <Code>SlowDown</Code> <Message>".len())
        )
    );
    // An answer with no words leaves no space at the end.
    let store = s3(&options("http://bucket.test/wiki".to_owned(), "k", "s"), recorded(&asked, vec![Answer::new(403, " \n")]));
    assert_eq!(reason(&store.get("a").await.unwrap_err()), "The storage of files answered 403 to a reading.");
    // The network that fails is not asked again.
    let fails: Sender = sender_of(|_| async { Err(fetch::Failure::failed("connect ECONNREFUSED 127.0.0.1:9")) });
    let store = s3(&options("http://bucket.test/wiki".to_owned(), "k", "s"), fails);
    assert_eq!(reason(&store.get("a").await.unwrap_err()), "fetch failed: connect ECONNREFUSED 127.0.0.1:9");
}

#[tokio::test]
async fn reads_base64_as_node_does_and_keeps_in_memory_no_more_than_it_says() {
    // The bytes that `Buffer.from(text, "base64")` of Node reads in each text.
    let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    for case in fixture()["base64"].as_array().unwrap() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let files = Files::new(Some(s3(
            &options("http://bucket.test".to_owned(), "k", "s"),
            recorded(&asked, vec![Answer::new(404, ""), Answer::new(200, "")]),
        )));
        let text = case["text"].as_str().unwrap();
        let name = files.keep(Some(Kind::File), text).await.unwrap();
        let written = asked.lock().unwrap()[1].body.clone().unwrap();
        assert_eq!(hex(&written), case["hex"].as_str().unwrap(), "{text}");
        // The content comes back as it was given, and not as the bytes would be written again.
        assert_eq!(files.whole(Some(Kind::File), &name).await.unwrap(), text);
    }

    // The memory lets go of the oldest when it holds more than it may.
    let (bucket, address) = Bucket::open().await;
    let files = Files::new(Some(storage(&address))).with_most_kept(PIXEL.len() + 8);
    let first = files.keep(Some(Kind::Image), PIXEL).await.unwrap();
    let second = files.keep(Some(Kind::File), "aGVsbG8=").await.unwrap();
    let before = bucket.asked();
    assert_eq!(files.whole(Some(Kind::Image), &first).await.unwrap(), PIXEL);
    assert_eq!(bucket.asked(), before);
    files.keep(Some(Kind::File), "aGVsbG8h").await.unwrap();
    // The image was the oldest: it is read from the bucket again, and the small ones are not.
    assert_eq!(files.whole(Some(Kind::File), &second).await.unwrap(), "aGVsbG8=");
    assert_eq!(bucket.asked(), before + 2);
    assert_eq!(files.whole(Some(Kind::Image), &first).await.unwrap(), PIXEL);
    assert_eq!(bucket.asked(), before + 3);
}

#[tokio::test]
async fn says_where_the_files_are_kept_when_the_server_starts() {
    let kit = Kit::new().await;
    assert_eq!(store::note(&kit.state), None);
    assert!(store::of(&kit.state).store().is_none());
    let kit =
        Kit::with(|config| config.files = Some(options("https://account.r2.cloudflarestorage.com/wiki/".to_owned(), "k", "hush"))).await;
    assert_eq!(store::note(&kit.state).as_deref(), Some("Images and files are kept at account.r2.cloudflarestorage.com/wiki."));
    let kit = Kit::with(|config| config.files = Some(options("not an address".to_owned(), "k", "hush"))).await;
    let note = store::note(&kit.state).unwrap();
    assert!(note.starts_with("FILES_URL is not an address"), "{note}");
    let refused = store::of(&kit.state).keep(Some(Kind::Image), PIXEL).await.unwrap_err();
    assert_eq!(refused.status(), 500);
    assert!(!format!("{refused:?} {:?}", store::of(&kit.state)).contains("hush"));
}
