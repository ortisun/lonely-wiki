//! The guides of each kind of document: what `apps/server/test/http.test.ts` asks of
//! `guides.ts` in "gives a valid example of every kind" and in the test of the picture before
//! it, as far as the rules of `crates/core` answer.
//!
//! That the texts are the bytes of the TypeScript is not tested here: `guides/texts.rs` is
//! written from `guides.ts` by `node tools/guides.mjs`, and `apps/server/test/fixtures.test.ts`
//! fails when the file is not what the script would write. The same examples go through
//! `wiki.check`, which also asks the type of a file and the compiler of lonely-chart, in
//! `tests/wiki.rs`. Through the tool `writing_guide` they wait for `mcp`:
//! `docs/server-in-rust.md` lists them. `tests/stories.rs` builds the example of a story with
//! the compiler.

use lonely_wiki_core::{KINDS, Kind, extract, kind_of};
use lonely_wiki_server::files::content_of;
use lonely_wiki_server::guides::{guide, guides};
use serde_json::json;

/// The paths of the TypeScript test, one for each kind.
const PATHS: [(Kind, &str); 8] = [
    (Kind::Page, "g.md"),
    (Kind::LonelyChart, "g.lcl"),
    (Kind::Excalidraw, "g.excalidraw"),
    (Kind::Drawio, "g.drawio"),
    (Kind::Bpmn, "g.bpmn"),
    (Kind::Mermaid, "g.mmd"),
    (Kind::Image, "g.png"),
    (Kind::File, "g.csv"),
];

#[test]
fn gives_a_valid_example_of_every_kind() {
    let all: Vec<Kind> = guides().map(|(kind, _)| kind).collect();
    assert_eq!(all.len(), KINDS.len());
    for info in &KINDS {
        assert!(all.contains(&info.kind), "{} has a guide", info.kind);
    }
    for (kind, path) in PATHS {
        assert_eq!(kind_of(path), Some(kind));
        let found = extract(kind, path, guide(kind).example);
        assert_eq!(found.problems, Vec::<String>::new(), "the example of {kind}");
        assert!(!guide(kind).how.is_empty());
    }
}

#[test]
fn gives_a_picture_and_a_file_in_base64() {
    for kind in [Kind::Image, Kind::File] {
        assert!(guide(kind).how.contains("base64"));
    }
    // One transparent pixel, and a table of two lines.
    assert!(content_of(Some(Kind::Image), guide(Kind::Image).example).starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(content_of(Some(Kind::File), guide(Kind::File).example), b"day,sales\n2026-01-05,12\n");
}

#[test]
fn links_the_page_that_each_example_names() {
    // Every example but the picture and the file links `[[Authorization]]` or a page of its own.
    for (kind, path) in PATHS {
        let targets: Vec<String> = extract(kind, path, guide(kind).example).links.into_iter().map(|link| link.target).collect();
        match kind {
            Kind::Image | Kind::File => assert!(targets.is_empty()),
            Kind::Page => assert_eq!(targets, ["Settlement", "payment-cycle.bpmn", "Payment cycle"]),
            _ => assert_eq!(targets, ["Authorization"], "the example of {kind}"),
        }
    }
}

#[test]
fn is_written_as_json_with_the_keys_of_the_typescript() {
    let written = serde_json::to_string(&guide(Kind::File)).unwrap();
    assert!(written.starts_with("{\"how\":\"The bytes of a file"), "{written}");
    assert!(written.ends_with(",\"example\":\"ZGF5LHNhbGVzCjIwMjYtMDEtMDUsMTIK\"}"), "{written}");
    assert_eq!(
        json!(guide(Kind::Mermaid))["example"],
        "flowchart LR\n  %% [[Authorization]]\n  shop[Shop] -->|asks| acquirer[Acquirer]\n  acquirer --> issuer{Approved?}\n"
    );
}
