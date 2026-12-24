//! What is wrong with a Mermaid diagram, as `apps/server/src/mermaid.ts` says it.
//! `fixtures/engine/diagrams.json` holds what `mermaidProblem` of the Node server answers,
//! written by `node tools/fixtures/engine.mjs`, and `mermaid_problem` must answer the same.
//!
//! From `apps/server/test/http.test.ts`: "takes a Mermaid diagram of any kind, and says where
//! a wrong one is wrong" and the half of "draws a Mermaid diagram written in a page, and warns
//! when it is wrong" that asks `wiki.check`. They are asked of the module, and then of the
//! documents as the TypeScript asks them: the report of `wiki.check`, the 422 of a diagram
//! that is saved wrong, and the warning of a page.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use kit::Kit;
use lonely_wiki_server::engine::{Engine, Limits, Problem};
use lonely_wiki_server::mermaid::mermaid_problem;
use lonely_wiki_server::store::Files;
use lonely_wiki_server::stories::Stories;
use lonely_wiki_server::wiki::{self, EditInput, Wiki, everything};
use serde_json::{Value, json};

/// One engine for the tests that compare answers, so that Mermaid is loaded once.
static ENGINE: LazyLock<Engine> = LazyLock::new(Engine::new);

const UNKNOWN: &str = "Mermaid does not know this diagram. The first line names the kind of diagram, such as `flowchart LR`, `sequenceDiagram` or `stateDiagram-v2`.";
const TOO_LARGE: &str = "This diagram is too large to check. Divide it into smaller diagrams.";

#[tokio::test]
async fn says_of_every_diagram_what_mermaid_says_in_node() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/engine/diagrams.json");
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() > 1300, "{}", cases.len());
    let mut wrong = Vec::new();
    for case in cases {
        let answer = mermaid_problem(&ENGINE, case["text"].as_str().unwrap()).await;
        if answer.as_deref() != case["problem"].as_str() {
            wrong.push(format!("{}\n  node: {}\n  rust: {answer:?}", case["name"], case["problem"]));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} diagrams differ from Node. The first:\n{}",
        wrong.len(),
        cases.len(),
        wrong.iter().take(8).cloned().collect::<Vec<_>>().join("\n")
    );
}

#[tokio::test]
async fn takes_a_mermaid_diagram_of_any_kind_and_says_where_a_wrong_one_is_wrong() {
    let kinds = [
        "flowchart LR\n a --> b\n",
        "stateDiagram-v2\n [*] --> Authorized\n Authorized --> [*]\n",
        "classDiagram\n class Payment\n",
        "pie title Outcomes\n \"Approved\" : 92\n \"Declined\" : 8\n",
    ];
    for kind in kinds {
        assert_eq!(mermaid_problem(&ENGINE, kind).await, None, "{kind}");
    }
    let wrong = mermaid_problem(&ENGINE, "flowchart LR\n a --> \n").await.unwrap();
    assert!(wrong.contains("line 2, column 8: Expected a node id"), "{wrong}");
    // The words of Mermaid for a text of no kind name packages of JavaScript. The wiki says its own.
    assert_eq!(mermaid_problem(&ENGINE, "a drawing of something\n").await.as_deref(), Some(UNKNOWN));
    assert_eq!(ENGINE.diagram_problem("a drawing of something\n").await.unwrap().code.as_deref(), Some("UNSUPPORTED_DIAGRAM"));
    assert_eq!(mermaid_problem(&ENGINE, "").await.as_deref(), Some(UNKNOWN));
}

#[tokio::test]
async fn checks_the_diagrams_written_in_a_page() {
    // "draws a Mermaid diagram written in a page, and warns when it is wrong": the two diagrams
    // that `wiki.check` takes out of the pages `good.md` and `bad.md`.
    assert_eq!(mermaid_problem(&ENGINE, "sequenceDiagram\n  Shop->>Acquirer: authorize\n").await, None);
    let problem = mermaid_problem(&ENGINE, "flowchart LR\n a --> \n").await.unwrap();
    assert!(problem.contains("line 2, column 8"), "{problem}");
}

/// A flowchart of many nodes, just under the 50,000 characters that Mermaid reads.
fn long_flowchart(nodes: usize, number: usize) -> String {
    let mut text = format!("flowchart TD\n%% the diagram {number}\n");
    for node in 0..nodes {
        text.push_str(&format!("n{node}-->n{}\n", (node + 1) % nodes));
    }
    text
}

#[tokio::test]
async fn says_that_a_diagram_is_too_large_to_check_when_the_check_takes_too_long() {
    let mut limits = Limits { again: Duration::ZERO, ..Limits::default() };
    limits.diagrams.time = Duration::from_millis(15);
    let engine = Engine::with_limits(limits);
    // Mermaid is loaded and has read a flowchart before the long one is asked.
    let mut read = false;
    for attempt in 0..8 {
        read = read || engine.diagram_problem(&format!("flowchart LR\n a{attempt} --> b\n")).await.is_none();
    }
    assert!(read, "a short diagram was not read within the limit");
    let long = long_flowchart(3400, 0);
    assert!(long.len() < 50_000, "{}", long.len());
    assert_eq!(ENGINE.diagram_problem(&long).await, None, "the long diagram is right when there is time to read it");
    assert_eq!(engine.diagram_problem(&long).await, Some(Problem { code: None, message: TOO_LARGE.to_owned() }));
    assert_eq!(mermaid_problem(&engine, &long_flowchart(3400, 1)).await.as_deref(), Some(TOO_LARGE));
    // The interpreter reads a short diagram again, right or wrong, as a new one does. A machine
    // that is busy with other tests may stop a short call too, so it is asked a few times.
    let (mut right, mut wrong) = (false, false);
    for attempt in 0..8 {
        right = right || engine.diagram_problem(&format!("sequenceDiagram\n  A{attempt}->>B: hello\n")).await.is_none();
        let text = format!("flowchart LR\n c{attempt} --> \n");
        wrong = wrong || mermaid_problem(&engine, &text).await == mermaid_problem(&ENGINE, &text).await;
    }
    assert!(right && wrong, "the interpreter did not read a short diagram after a long one was stopped");
}

#[tokio::test]
async fn says_that_a_diagram_is_too_large_to_check_when_mermaid_does_not_fit() {
    // Mermaid needs about 19 MiB to load. With 8 it does not start, and the check says so.
    let mut limits = Limits { again: Duration::ZERO, ..Limits::default() };
    limits.diagrams.memory = 8 * 1024 * 1024;
    let engine = Engine::with_limits(limits);
    assert_eq!(mermaid_problem(&engine, "flowchart LR\n a --> b\n").await.as_deref(), Some(TOO_LARGE));
    assert_eq!(mermaid_problem(&engine, "flowchart LR\n a --> \n").await.as_deref(), Some(TOO_LARGE));
}

// ---------------------------------------------------------------------------------------------
// Through the documents, as `http.test.ts` asks

const KINDS: [&str; 4] = [
    "flowchart LR\n a --> b\n",
    "stateDiagram-v2\n [*] --> Authorized\n Authorized --> [*]\n",
    "classDiagram\n class Payment\n",
    "pie title Outcomes\n \"Approved\" : 92\n \"Declined\" : 8\n",
];

fn publish(edits: &Value) -> Value {
    json!({ "message": "x", "publish": true, "edits": edits })
}

/// "takes a Mermaid diagram of any kind, and says where a wrong one is wrong".
#[tokio::test]
async fn the_documents_take_a_diagram_of_any_kind_and_say_where_a_wrong_one_is_wrong() {
    let kit = Kit::new().await;
    let owner = kit.owner_token().await;
    // The wiki of the server, and one that was made without a server: both ask Mermaid.
    let alone =
        Wiki::new(kit.db().clone(), Arc::new(Stories::new(None, kit.state.config().data.join("stories"))), Arc::new(Files::new(None)));
    for wiki in [wiki::of(&kit.state), alone] {
        let kinds =
            KINDS.iter().enumerate().map(|(index, content)| EditInput::write(&format!("kinds/{index}.mmd"), content, None)).collect();
        let reports = wiki.check(kinds, &everything).await.unwrap();
        assert_eq!(reports.len(), KINDS.len());
        assert_eq!(reports.iter().flat_map(|one| one.problems.clone()).collect::<Vec<_>>(), Vec::<String>::new());
        let edits = vec![
            EditInput::write("bad.mmd", "flowchart LR\n a --> \n", None),
            EditInput::write("what.mmd", "a drawing of something\n", None),
            EditInput::write("empty.mmd", "", None),
        ];
        let reports = wiki.check(edits, &everything).await.unwrap();
        assert_eq!(reports[0].problems.len(), 1, "{:?}", reports[0].problems);
        assert!(reports[0].problems[0].contains("line 2, column 8: Expected a node id"), "{:?}", reports[0].problems);
        assert_eq!(reports[1].problems, [UNKNOWN]);
        // Both are said of an empty diagram, as the Node server says them: the rules of the kind first.
        assert_eq!(reports[2].problems, ["The diagram is empty.", UNKNOWN]);
        assert!(reports.iter().all(|one| one.warnings.is_empty()), "{reports:?}");
    }

    let wrong = json!([{ "action": "write", "path": "bad.mmd", "content": "flowchart LR\n a --> \n" }]);
    let refused = kit.bearer(&owner, "/api/changes", Some(publish(&wrong))).await;
    assert_eq!(refused.status, 422, "{}", refused.text());
    assert!(refused.text().contains("line 2, column 8: Expected a node id"), "{}", refused.text());
    assert_eq!(kit.bearer(&owner, "/api/history?path=bad.mmd", None).await.status, 404, "nothing was saved");
    let right = json!([{ "action": "write", "path": "good.mmd", "content": KINDS[0] }]);
    let saved = kit.bearer(&owner, "/api/changes", Some(publish(&right))).await;
    assert_eq!((saved.status, &saved.json()["status"]), (200, &json!("published")), "{}", saved.text());
}

/// The half of "draws a Mermaid diagram written in a page, and warns when it is wrong" that
/// asks the documents. The HTML of the page is in `tests/markdown.rs`.
#[tokio::test]
async fn the_documents_warn_of_a_diagram_of_a_page_that_is_wrong_and_keep_the_page() {
    let kit = Kit::new().await;
    let owner = kit.owner_token().await;
    let good = "```mermaid\nsequenceDiagram\n  Shop->>Acquirer: authorize\n```\n";
    let bad = "Text\n\n```mermaid\nflowchart LR\n a --> \n```\n";
    // Two wrong diagrams and a right one between them: each wrong one is told, in the order of the page.
    let two = "```mermaid\nflowchart LR\n a --> \n```\n\n```mermaid\nflowchart LR\n a --> b\n```\n\n~~~mermaid\nnothing known\n~~~\n";
    let edits = vec![EditInput::write("good.md", good, None), EditInput::write("bad.md", bad, None), EditInput::write("two.md", two, None)];
    let reports = wiki::of(&kit.state).check(edits, &everything).await.unwrap();
    assert_eq!((&reports[0].problems, &reports[0].warnings), (&vec![], &vec![]));
    assert_eq!(reports[1].problems, Vec::<String>::new());
    assert_eq!(reports[1].warnings.len(), 1, "{:?}", reports[1].warnings);
    let warning = &reports[1].warnings[0];
    assert!(warning.starts_with("A Mermaid diagram of this page cannot be drawn. ") && warning.contains("line 2, column 8"), "{warning}");
    assert_eq!(reports[2].problems, Vec::<String>::new());
    assert_eq!(reports[2].warnings.len(), 2, "{:?}", reports[2].warnings);
    assert!(reports[2].warnings[0].contains("line 2, column 8"), "{:?}", reports[2].warnings);
    assert_eq!(reports[2].warnings[1], format!("A Mermaid diagram of this page cannot be drawn. {UNKNOWN}"));

    // A page stays a page with a diagram that does not draw: it is saved.
    let edits = json!([{ "action": "write", "path": "bad.md", "content": bad }]);
    let saved = kit.bearer(&owner, "/api/changes", Some(publish(&edits))).await;
    assert_eq!((saved.status, &saved.json()["status"]), (200, &json!("published")), "{}", saved.text());
}
