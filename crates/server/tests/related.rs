//! The words that carry the subject of a text: the first group of
//! `apps/server/test/related.test.ts`, and the cases of `fixtures/server/related.json`.
//!
//! The file was made by running `keywords` of `apps/server/src/related.ts` in Node on the
//! pages of `examples/`, on the texts of the TypeScript test, and on 300 texts put together by
//! chance from prose in several scripts, code, addresses and the marks of Markdown.
//! `apps/server/test/fixtures.test.ts` writes it and says how. The second group, "the
//! documents close to what a person writes", asks a view: it waits for `wiki` and `view`, as
//! `docs/server-in-rust.md` lists.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

use std::path::PathBuf;

use lonely_wiki_server::related::{MOST_KEYWORDS, keywords};
use serde::Deserialize;
use serde_json::Value;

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
