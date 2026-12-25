//! The papers that the wiki asks Crossref for: the five tests of
//! `apps/server/test/sources.test.ts`, the half about papers of "gives the documents close to a
//! text, and papers only where the installation asks for them" of `http.test.ts`, and what the
//! Node server answers for the works of `tests/node/sources.json`.
//!
//! No test asks Crossref: the module gets a sender that answers what the test says, as the
//! TypeScript gives `Sources` a `fetch` of its own.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kit::Kit;
use lonely_wiki_core::js::stringify;
use lonely_wiki_server::fetch::{Answer, Failure, Keep, Redirect, Request, Sender, sender_of};
use lonely_wiki_server::principals::{Kind, Role};
use lonely_wiki_server::sources::Sources;
use serde_json::{Value, json};

/// What `tests/node/fixtures.mjs` wrote: works as Crossref could send them, and what the Node
/// server made of them.
fn fixture() -> Value {
    serde_json::from_str(include_str!("node/sources.json")).unwrap()
}

fn answer(items: &Value) -> Answer {
    Answer::new(200, json!({ "status": "ok", "message": { "items": items } }).to_string())
}

/// A sender that keeps each request, and answers every one the same.
fn crossref(asked: &Arc<Mutex<Vec<Request>>>, status: u16, body: String) -> Sender {
    let asked = Arc::clone(asked);
    sender_of(move |request: Request| {
        asked.lock().unwrap().push(request);
        let body = body.clone();
        async move { Ok(Answer::new(status, body)) }
    })
}

fn always(answer: Answer) -> Sender {
    sender_of(move |_| {
        let answer = answer.clone();
        async move { Ok(answer) }
    })
}

fn paper() -> Value {
    json!({
        "DOI": "10.1000/Example.42", "type": "journal-article", "title": ["Card payments &amp; the <i>cost</i> of settlement"],
        "author": [{ "given": "Ana", "family": "Lima" }, { "family": "Reis", "given": "Bia C." }, { "name": "The Payments Group" }],
        "issued": { "date-parts": [[2021, 3, 9]] }, "container-title": ["Journal of Payments"],
    })
}

/// A paper with some keys changed, or taken away when the value is null: `{ ...paper, key: value }`.
fn paper_with(changes: &Value) -> Value {
    let mut paper = paper();
    for (key, value) in changes.as_object().unwrap() {
        if value.is_null() {
            paper.as_object_mut().unwrap().remove(key);
        } else {
            paper[key] = value.clone();
        }
    }
    paper
}

fn pairs(url: &str) -> BTreeMap<String, String> {
    url::Url::parse(url).unwrap().query_pairs().into_owned().collect()
}

#[tokio::test]
async fn asks_with_the_words_only_and_says_who_asks_without_naming_the_wiki_or_its_people() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let sources = Sources::new(crossref(&asked, 200, answer(&json!([paper()])).text()));
    sources.search("  card settlement   cost ", 5).await.unwrap();
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    let request = &asked[0];
    let url = url::Url::parse(&request.url).unwrap();
    assert_eq!(format!("{}{}", url.origin().ascii_serialization(), url.path()), "https://api.crossref.org/works");
    assert_eq!(
        pairs(&request.url),
        BTreeMap::from([
            ("query.bibliographic".to_owned(), "card settlement cost".to_owned()),
            ("rows".to_owned(), "5".to_owned()),
            ("select".to_owned(), "DOI,title,author,issued,container-title,type".to_owned()),
        ])
    );
    assert_eq!(request.header_of("user-agent"), Some("lonely-wiki"));
    let mut names: Vec<&str> = request.headers.iter().map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["accept", "user-agent"]);
    // What the wiki asks of the network: a GET with no body, eight seconds, and no other address.
    assert_eq!((request.method.as_str(), request.body.is_none()), ("GET", true));
    assert_eq!((request.wait, request.redirect), (Some(Duration::from_secs(8)), Redirect::Refuse));
    assert!(matches!(request.keep, Keep::AtMost(_)));
}

#[tokio::test]
async fn gives_each_paper_as_plain_words_no_markup_of_the_answer_reaches_a_page() {
    let sources = Sources::new(always(answer(&json!([paper()]))));
    assert_eq!(
        json!(sources.search("card settlement", 5).await.unwrap()),
        json!([{
            "title": "Card payments & the cost of settlement", "authors": ["Ana Lima", "Bia C. Reis", "The Payments Group"], "year": 2021,
            "where": "Journal of Payments", "doi": "10.1000/Example.42", "url": "https://doi.org/10.1000/Example.42", "kind": "journal-article",
        }])
    );
}

#[tokio::test]
async fn leaves_out_what_has_no_title_or_no_identifier_and_what_is_not_shaped_as_a_paper() {
    let items = json!([
        paper_with(&json!({ "title": [] })),
        paper_with(&json!({ "DOI": "javascript:alert(1)" })),
        paper_with(&json!({ "DOI": null })),
        "words",
        null,
        { "DOI": "10.1000/b", "title": ["Only a title [and](http://evil.test) a ]] mark"] },
    ]);
    let sources = Sources::new(always(answer(&items)));
    assert_eq!(
        json!(sources.search("x y", 5).await.unwrap()),
        json!([{ "title": "Only a title and(http://evil.test) a mark", "authors": [], "year": null, "where": "", "doi": "10.1000/b", "url": "https://doi.org/10.1000/b", "kind": "" }])
    );
}

#[tokio::test]
async fn asks_nothing_for_no_words_and_cuts_a_long_question() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let sources = Sources::new(crossref(&asked, 200, answer(&json!([])).text()));
    assert_eq!(json!(sources.search("   ", 5).await.unwrap()), json!([]));
    assert_eq!(asked.lock().unwrap().len(), 0);
    sources.search(&"word ".repeat(200), 5).await.unwrap();
    let last = pairs(&asked.lock().unwrap()[0].url)["query.bibliographic"].clone();
    assert!(last.len() <= 300, "{}", last.len());
    assert_eq!(last, "word ".repeat(60).trim_end());
}

#[tokio::test]
async fn says_so_when_crossref_does_not_answer_or_answers_something_else() {
    let refused = Sources::new(always(Answer::new(503, answer(&json!([])).text()))).search("x y", 5).await.unwrap_err();
    assert_eq!((refused.status(), refused.to_string().as_str()), (502, "Crossref did not answer (503). Try again in a while."));
    let fails: Sender = sender_of(|_| async { Err(Failure::new("getaddrinfo ENOTFOUND")) });
    let refused = Sources::new(fails).search("x y", 5).await.unwrap_err();
    assert_eq!((refused.status(), refused.to_string().as_str()), (502, "Crossref could not be reached. Try again in a while."));
    let refused = Sources::new(always(Answer::new(200, "<html>"))).search("x y", 5).await.unwrap_err();
    assert_eq!((refused.status(), refused.to_string().as_str()), (502, "Crossref answered something that is not a list of works."));
}

/// The papers of `http.test.ts`: only who writes asks, and only where the installation turned
/// it on, and `/api/me` says whether the screens show the button.
#[tokio::test]
async fn gives_papers_only_where_the_installation_asks_for_them() {
    let kit = Kit::new().await;
    let cookie = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let (_, reader) = kit.create("Eva", Kind::Person, Role::Reader, None).await;
    assert_eq!(kit.me(&cookie).await["sources"], json!(false));
    let off = kit.ask("GET", "/api/sources?q=banks", &cookie, None).await;
    assert_eq!(
        (off.status, off.error().as_str()),
        (404, "This wiki does not ask for papers. Its installation turns it on with SOURCES=crossref.")
    );
    // A reader writes nothing, so the wiki says that first, on or off.
    assert_eq!(kit.bearer(&reader, "/api/sources?q=banks", None).await.status, 403);

    let asked = Arc::new(Mutex::new(Vec::new()));
    kit.state.put(Sources::new(crossref(
        &asked,
        200,
        json!({ "message": { "items": [{ "DOI": "10.1000/a", "title": ["Netting"] }] } }).to_string(),
    )));
    assert_eq!(kit.me(&cookie).await["sources"], json!(true));
    // A reader writes nothing, so the screens of one show no button, on or off.
    assert_eq!(kit.bearer(&reader, "/api/me", None).await.json()["sources"], json!(false));
    let papers = kit.ask("GET", "/api/sources?q=net%20settlement", &cookie, None).await;
    assert_eq!((papers.status, papers.header("content-type")), (200, "application/json"));
    assert_eq!(
        papers.text(),
        r#"[{"title":"Netting","authors":[],"year":null,"where":"","doi":"10.1000/a","url":"https://doi.org/10.1000/a","kind":""}]"#
    );
    let questions =
        || -> Vec<String> { asked.lock().unwrap().iter().map(|request| pairs(&request.url)["query.bibliographic"].clone()).collect() };
    assert_eq!(questions(), ["net settlement"]);
    assert_eq!(kit.bearer(&reader, "/api/sources?q=banks", None).await.status, 403);
    assert_eq!(questions().len(), 1);
    // The question as Hono reads it from the address: the first `q`, a `+` as a space, and an
    // escape that is not one left as it is written.
    for (query, question) in [
        ("q=a+b&q=c", Some("a b")),
        ("x=1&q=%C3%A7%ZZ", Some("ç%ZZ")),
        ("%71=by+its+escape", Some("by its escape")),
        ("Q=x", None),
        ("q", None),
        ("", None),
    ] {
        let before = questions().len();
        assert_eq!(kit.ask("GET", &format!("/api/sources?{query}"), &cookie, None).await.status, 200, "{query}");
        assert_eq!(questions().get(before).map(String::as_str), question, "{query}");
    }
}

/// What the Node server reads in works that Crossref could send, asked the same way.
#[tokio::test]
async fn reads_each_work_as_the_node_server_does() {
    let fixture = fixture();
    let found = Sources::new(always(answer(&fixture["items"]))).search("x y", 5).await.unwrap();
    let (found, expected) = (json!(found), &fixture["found"]);
    assert_eq!(found.as_array().unwrap().len(), expected.as_array().unwrap().len());
    for (one, other) in found.as_array().unwrap().iter().zip(expected.as_array().unwrap()) {
        // As text, so that the order of the keys is compared too.
        assert_eq!(stringify(one), stringify(other));
    }
}

#[tokio::test]
async fn asks_the_address_that_the_node_server_asks() {
    for case in fixture()["asked"].as_array().unwrap() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let sources = Sources::new(crossref(&asked, 200, answer(&json!([])).text()));
        let words = case["words"].as_str().unwrap();
        // Without a number the TypeScript asks for five.
        let most = case["most"].as_u64().map_or(5, |most| usize::try_from(most).unwrap());
        sources.search(words, most).await.unwrap();
        let url = asked.lock().unwrap().first().map(|request| request.url.clone());
        assert_eq!(url.as_deref(), case["url"].as_str(), "{words}");
    }
}

#[tokio::test]
async fn says_of_an_answer_what_the_node_server_says() {
    for case in fixture()["refused"].as_array().unwrap() {
        let status = u16::try_from(case["status"].as_u64().unwrap()).unwrap();
        let body = case["body"].as_str().unwrap();
        let result = Sources::new(always(Answer::new(status, body.to_owned()))).search("x y", 5).await;
        let said = match result {
            Ok(works) => json!({ "works": works }),
            Err(refused) => json!({ "status": refused.status(), "message": refused.to_string() }),
        };
        assert_eq!(said, case["result"], "{status} {body}");
    }
}
