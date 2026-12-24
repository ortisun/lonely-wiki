//! The words that carry the subject of a text: the first group of
//! `apps/server/test/related.test.ts`, and the cases of `fixtures/server/related.json`.
//!
//! The file was made by running `keywords` of `apps/server/src/related.ts` in Node on the
//! pages of `examples/`, on the texts of the TypeScript test, and on 300 texts put together by
//! chance from prose in several scripts, code, addresses and the marks of Markdown.
//! `apps/server/test/fixtures.test.ts` writes it and says how. Then the second group, "the
//! documents close to what a person writes", which asks a view, and the half about the
//! documents of "gives the documents close to a text, and papers only where the installation
//! asks for them" of `http.test.ts`, through `POST /api/related`.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::path::PathBuf;
use std::sync::Arc;

use kit::Kit;
use lonely_wiki_server::principals::{Kind, Role};
use lonely_wiki_server::related::{MOST_KEYWORDS, keywords};
use lonely_wiki_server::store::Files;
use lonely_wiki_server::stories::Stories;
use lonely_wiki_server::view::View;
use lonely_wiki_server::wiki::{EditInput, Submit, Wiki, everything};
use serde::Deserialize;
use serde_json::{Value, json};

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

fn fixture() -> Fixture {
    let folder = std::env::var("SERVER_FIXTURES")
        .map_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/server"), PathBuf::from);
    serde_json::from_str(&std::fs::read_to_string(folder.join("related.json")).unwrap()).unwrap()
}

#[test]
fn are_the_ones_that_are_not_in_every_text_the_most_written_first() {
    assert_eq!(
        keywords("The settlement is when the banks pay. A settlement is final, and the bank knows it."),
        ["settlement", "banks", "pay", "final", "bank", "knows"]
    );
    assert_eq!(keywords("A liquidação é quando os bancos pagam; não é a compensação."), ["liquidação", "bancos", "pagam", "compensação"]);
}

#[test]
fn leave_out_code_addresses_and_the_marks_of_markdown_and_stop_at_twelve() {
    assert_eq!(keywords("See `settle()` at https://example.com/x and [[Clearing|the clearing]] of **cards**."), ["clearing", "cards"]);
    let thirty: Vec<String> = (0..30).map(|at| format!("word{at}")).collect();
    assert_eq!(keywords(&thirty.join(" ")).len(), 12);
    assert_eq!(MOST_KEYWORDS, 12);
    assert!(keywords("It is. So?").is_empty());
}

#[test]
fn finds_the_words_of_every_case_as_the_typescript_does() {
    let cases = fixture().cases;
    assert!(cases.len() >= 300, "the file holds the cases");
    for Case { name, call, args, expected } in &cases {
        assert_eq!(call, "keywords", "{name}");
        let text = args[0].as_str().unwrap();
        assert_eq!(&serde_json::json!(keywords(text)), expected, "{name}: {text:?}");
    }
    println!("{} texts give the same words as the TypeScript", cases.len());
}

// ---------------------------------------------------------------------------------------------
// the documents close to what a person writes
// ---------------------------------------------------------------------------------------------

/// `beforeEach` of the second group: a wiki with six pages, and the view of its owner.
async fn written() -> (Kit, Wiki, View) {
    let kit = Kit::new().await;
    let cache = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("related-{}", kit.state.config().data.display()).replace('/', "-"));
    let wiki = Wiki::new(kit.db().clone(), Arc::new(Stories::new(None, cache)), Arc::new(Files::new(None)));
    let (owner, _) = kit.create("Ana", Kind::Person, Role::Owner, None).await;
    let edits = [
        ("concepts/Settlement.md", "# Settlement\n\nThe banks pay each other the net amounts. After this the acquirer pays the shop.\n"),
        ("concepts/Clearing.md", "# Clearing\n\nThe card network adds up what each bank owes the others.\n"),
        ("concepts/Refund.md", "# Refund\n\nThe shop gives the money back to the buyer.\n"),
        ("people/Pay.md", "# Pay\n\nWhat each bank pays its people.\n"),
        ("templates/Concept.md", "# A concept\n\nThe bank and the shop.\n"),
        ("notes/Today.md", "# Today\n\nThe bank pays the shop.\n"),
    ];
    let edits = edits.iter().map(|(path, content)| EditInput::write(path, content, None)).collect();
    wiki.submit(&owner, Submit { message: "x".to_owned(), publish: true, edits }, &everything).await.unwrap();
    let view = View::new(wiki.clone(), owner, Vec::new());
    (kit, wiki, view)
}

fn paths(found: &[Value]) -> Vec<&str> {
    found.iter().map(|one| one["path"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn are_found_by_any_of_its_words_the_closest_first_without_the_page_itself_and_the_templates() {
    let (_kit, wiki, view) = written().await;
    let found = view.related("When the bank pays the shop, the acquirer keeps its fee.", "notes/Today.md", None).await.unwrap();
    assert_eq!(paths(&found), ["concepts/Settlement.md", "people/Pay.md", "concepts/Clearing.md", "concepts/Refund.md"]);
    assert_eq!((&found[0]["title"], &found[0]["kind"]), (&json!("Settlement"), &json!("page")));
    assert!(found[0]["snippet"].as_str().unwrap().contains('\u{1}'));
    // The passage is of the text: the properties of a page and the source of a drawing are not shown.
    let edits = vec![
        EditInput::write("concepts/Acquirer.md", "---\ntitle: Acquirer\ntags: [bank]\n---\nThe bank of the shop.\n", None),
        EditInput::write("flow.mmd", "flowchart LR\n  bank --> shop\n", None),
    ];
    wiki.submit(view.user(), Submit { message: "x".to_owned(), publish: true, edits }, &everything).await.unwrap();
    let again = view.related("the bank and the shop", "notes/Today.md", Some(20)).await.unwrap();
    let passage = again.iter().find(|one| one["path"] == "concepts/Acquirer.md").unwrap()["snippet"].as_str().unwrap();
    assert!(passage.contains("\u{1}bank\u{2} of the \u{1}shop\u{2}"), "{passage}");
    assert!(!passage.contains("title") && !passage.contains("tags"), "{passage}");
    assert_eq!(again.iter().find(|one| one["path"] == "flow.mmd").unwrap()["snippet"], "");
}

#[tokio::test]
async fn are_none_for_a_text_that_says_nothing_yet() {
    let (_kit, _, view) = written().await;
    assert_eq!(view.related("It is.", "notes/Today.md", None).await.unwrap(), Vec::<Value>::new());
    assert_eq!(view.related("", "notes/Today.md", None).await.unwrap(), Vec::<Value>::new());
}

#[tokio::test]
async fn leave_out_what_the_reader_may_not_read() {
    let (_kit, wiki, view) = written().await;
    let closed = View::new(wiki, view.user().clone(), vec!["people/".to_owned()]);
    assert!(!paths(&closed.related("What the bank pays", "notes/Today.md", None).await.unwrap()).contains(&"people/Pay.md"));
    assert!(paths(&view.related("What the bank pays", "notes/Today.md", None).await.unwrap()).contains(&"people/Pay.md"));
}

/// The half about the documents of "gives the documents close to a text, and papers only
/// where the installation asks for them" of `http.test.ts`. The papers are in `tests/sources.rs`.
#[tokio::test]
async fn gives_the_documents_close_to_a_text() {
    let kit = Kit::new().await;
    let cookie = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let edits = json!([
        { "action": "write", "path": "Settlement.md", "content": "# Settlement\n\nThe banks pay each other the net amounts.\n" },
        { "action": "write", "path": "Today.md", "content": "# Today\n" },
    ]);
    assert_eq!(
        kit.ask("POST", "/api/changes", &cookie, Some(json!({ "message": "x", "publish": true, "edits": edits }))).await.status,
        200
    );
    let related = kit.ask("POST", "/api/related", &cookie, Some(json!({ "path": "Today.md", "text": "When do the banks pay?" }))).await;
    assert_eq!(
        related.text(),
        "[{\"path\":\"Settlement.md\",\"title\":\"Settlement\",\"kind\":\"page\",\"tags\":[],\"revision\":1,\"snippet\":\"Settlement\\n\\nThe \\u0001banks\\u0002 \\u0001pay\\u0002 each other the net amounts\"}]"
    );
    // A reader writes nothing, so the wiki searches nothing for them.
    let (_, token) = kit.create("Eva", Kind::Person, Role::Reader, None).await;
    let refused = kit.bearer(&token, "/api/related", Some(json!({ "path": "Today.md", "text": "banks" }))).await;
    assert_eq!((refused.status, refused.error().as_str()), (403, "This needs the role proposer; Eva has the role reader."));
    // The role is asked before the body, and the body has its limits.
    assert_eq!(kit.bearer(&token, "/api/related", Some(json!({}))).await.status, 403);
    let long = kit.ask("POST", "/api/related", &cookie, Some(json!({ "path": "Today.md", "text": "x".repeat(20_001) }))).await;
    assert_eq!(
        (long.status, long.error().as_str()),
        (400, "The request is not valid: Too big: expected string to have <=20000 characters")
    );
    let long = kit.ask("POST", "/api/related", &cookie, Some(json!({ "path": "p".repeat(1001), "text": "x" }))).await;
    assert_eq!((long.status, long.error().as_str()), (400, "The request is not valid: Too big: expected string to have <=1000 characters"));
}
