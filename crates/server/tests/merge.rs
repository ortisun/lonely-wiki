//! Two edits of one text, joined: the merges of `apps/server/test/wiki.test.ts`, and the cases
//! of `fixtures/server/merge.json`.
//!
//! The file was made by running `merge` of `apps/server/src/merge.ts` in Node on a thousand
//! bases with two edits each: pages of `examples/`, whole and in parts, and texts of a few
//! lines that repeat, with edits far apart, side by side and at the same lines, bases that are
//! empty, that end without a new line, and that have the line ends of Windows.
//! `apps/server/test/fixtures.test.ts` writes it and says how. The test that publishes a
//! proposal over what a person changed waits for `wiki`: see `docs/server-in-rust.md`.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

use std::path::PathBuf;

use lonely_wiki_server::merge::merge;
use serde::Deserialize;

#[derive(Deserialize)]
struct Fixture {
    lines: Vec<String>,
    cases: Vec<Case>,
}

/// The base, ours, theirs, the merge or nothing, and two lists that the tests of `merge.rs` read.
type Case = (Vec<usize>, Vec<usize>, Vec<usize>, Option<Vec<usize>>, serde_json::Value, serde_json::Value);

fn fixture() -> Fixture {
    let folder = std::env::var("SERVER_FIXTURES")
        .map_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/server"), PathBuf::from);
    serde_json::from_str(&std::fs::read_to_string(folder.join("merge.json")).unwrap()).unwrap()
}

#[test]
fn joins_different_lines_and_refuses_the_same_ones() {
    let base = "one\ntwo\nthree\nfour\nfive\n";
    assert_eq!(merge(base, &base.replace("one", "ONE"), &base.replace("five", "FIVE")).as_deref(), Some("ONE\ntwo\nthree\nfour\nFIVE\n"));
    assert_eq!(merge(base, &format!("zero\n{base}"), &format!("{base}six")), Some(format!("zero\n{base}six")));
    assert_eq!(merge(base, &base.replace("two\n", ""), &base.replace("four", "4")).as_deref(), Some("one\nthree\n4\nfive\n"));
    assert_eq!(merge(base, &base.replace("two", "2"), &base.replace("two", "II")), None);
    assert_eq!(merge(base, &base.replace("two", "2"), &base.replace("three", "3")), None);
    assert_eq!(merge(base, &format!("{base}a\n"), &format!("{base}b\n")), None);
    let both = base.replace("two", "2");
    assert_eq!(merge(base, &both, &both.replace("five", "5")).as_deref(), Some("one\n2\nthree\nfour\n5\n"));
    assert_eq!(merge("a", "a\nb", "a").as_deref(), Some("a\nb"));
}

#[test]
fn joins_every_case_as_the_typescript_does() {
    let Fixture { lines, cases } = fixture();
    assert!(cases.len() >= 500, "the file holds at least 500 cases");
    let text = |numbers: &[usize]| numbers.iter().map(|number| lines[*number].as_str()).collect::<String>();
    let (mut joined, mut refused) = (0, 0);
    for (at, (base, ours, theirs, merged, ..)) in cases.iter().enumerate() {
        let (base, ours, theirs) = (text(base), text(ours), text(theirs));
        let expected = merged.as_deref().map(text);
        assert_eq!(merge(&base, &ours, &theirs), expected, "case {at}:\nbase {base:?}\nours {ours:?}\ntheirs {theirs:?}");
        if expected.is_some() {
            joined += 1;
        } else {
            refused += 1;
        }
    }
    println!("{} merges agree byte for byte with the TypeScript: {joined} joined, {refused} refused", cases.len());
}
