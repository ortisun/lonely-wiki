//! A diagram written in the text of a page (decision record 14): what the documents say of a
//! block that is wrong, what the page links to and is found by, how two edits of one page are
//! joined around a drawing, and the story of a block, built for whoever reads the page.
//!
//! The place that the server draws for a block is asked in `tests/markdown.rs`, and the rule
//! that finds the blocks in `crates/core/tests`. Everything here goes through the addresses
//! of the server and `wiki.check`, with a database of its own.
//!
//! A program of this file stands for the command line of lonely-chart, so that the tests of
//! the stories run on every machine: it refuses a story with the word `refuse`, and one that
//! names a file that is not beside it or that starts with the word `wrong`.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use kit::Kit;
use lonely_wiki_core::{Kind, diagram_block};
use lonely_wiki_server::guides::guide;
use lonely_wiki_server::stories::Stories;
use lonely_wiki_server::wiki::{self, EditInput, everything};
use serde_json::{Value, json};

const COMPILER: &str = r#"#!/bin/sh
while IFS= read -r line; do
  case "$line" in
    *refuse*) echo "error[LCL-P016]: the story is refused" >&2; exit 1 ;;
    *"source: "*)
      name="${line#*source: }"; name="${name%%[,\}]*}"
      [ -f "${4%/*}/$name" ] || { echo "error[LCL-F001]: $name is not found" >&2; exit 1; }
      IFS= read -r first < "${4%/*}/$name"
      case "$first" in wrong*) echo "error[LCL-V004]: $name is wrong" >&2; exit 1 ;; esac ;;
  esac
done < "$4"
printf '<!doctype html><title>built</title>' > "${4%/*}/story.html"
"#;

static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
static MADE: AtomicU32 = AtomicU32::new(0);

/// The program that stands for the command line, written once and before any test starts it.
fn program() -> PathBuf {
    PROGRAM
        .get_or_init(|| {
            let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("blocks-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            let file = folder.join("lonely-chart");
            std::fs::write(&file, COMPILER).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
            file
        })
        .clone()
}

/// A wiki whose stories the program of this file builds, and the cookie of its owner.
async fn kit_with_stories() -> (Kit, String) {
    let kit = Kit::new().await;
    let cache = program().with_file_name(format!("cache-{}", MADE.fetch_add(1, Ordering::SeqCst)));
    kit.state.put(Stories::new(Some(program()), cache));
    let cookie = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    (kit, cookie)
}

async fn save(kit: &Kit, cookie: &str, edits: Value) -> kit::Answer {
    kit.ask("POST", "/api/changes", cookie, Some(json!({ "message": "x", "publish": true, "edits": edits }))).await
}

async fn read(kit: &Kit, cookie: &str, path: &str) -> Value {
    let answer = kit.ask("GET", &format!("/api/document?path={path}"), cookie, None).await;
    assert_eq!(answer.status, 200, "{path}: {}", answer.text());
    answer.json()
}

fn paths(list: &Value) -> Vec<&str> {
    list.as_array().unwrap().iter().map(|one| one["path"].as_str().unwrap_or("")).collect()
}

/// A story as the program of this file reads it: one view, drawn from a file when one is named.
fn told(source: &str) -> String {
    format!("lcl: 1.0\ndocument: {{id: t, title: Told}}\nviews:\n  - {{id: v, kind: mermaid, source: {source}}}\n")
}

/// A page with one diagram of each kind, written by the rule of the blocks.
fn page_of_every_kind() -> String {
    let mut page = "# Flows\n\nBefore.\n".to_owned();
    for kind in [Kind::Mermaid, Kind::Excalidraw, Kind::Drawio, Kind::Bpmn, Kind::LonelyChart] {
        page.push_str(&format!("\n{}\n", diagram_block(kind, guide(kind).example)));
    }
    page
}

#[tokio::test]
async fn warns_of_each_diagram_of_a_page_that_is_wrong_and_keeps_the_page() {
    let (kit, cookie) = kit_with_stories().await;
    let wiki = wiki::of(&kit.state);
    // A page with a right diagram of every kind says nothing, but of the link that finds no page.
    let good = wiki.check(vec![EditInput::write("Flows.md", &page_of_every_kind(), None)], &everything).await.unwrap();
    assert_eq!(good[0].problems, Vec::<String>::new());
    assert_eq!(good[0].warnings, ["`[[Authorization]]` names no document, or more than one."], "{:?}", good[0].warnings);

    let bad = [
        "Text.",                                         // line 1
        "",                                              //
        "```excalidraw",                                 // line 3
        "{ not json",                                    //
        "```",                                           //
        "",                                              //
        "```drawio",                                     // line 7
        "<mxfile><diagram>",                             //
        "```",                                           //
        "",                                              //
        "```bpmn",                                       // line 11
        "<definitions>",                                 //
        "```",                                           //
        "",                                              //
        "```lonely-chart",                               // line 15
        "lcl: 1.0\ndocument: {id: t, title: T}\nrefuse", //
        "```",                                           //
        "",                                              //
        "```lonely-chart",                               // line 21
        "<lcl><document>",                               //
        "```",                                           //
        "",
    ]
    .join("\n");
    let reports = wiki.check(vec![EditInput::write("Bad.md", &bad, None)], &everything).await.unwrap();
    assert_eq!(reports[0].problems, Vec::<String>::new());
    let warnings = &reports[0].warnings;
    assert_eq!(warnings.len(), 5, "{warnings:?}");
    for (warning, starts) in warnings.iter().zip([
        "The Excalidraw drawing at line 3 of this page cannot be drawn. The drawing is not JSON.",
        "The draw.io diagram at line 7 of this page cannot be drawn. ",
        "The BPMN process at line 11 of this page cannot be drawn. ",
        "The lonely-chart story at line 15 of this page cannot be played. error[LCL-P016]: the story is refused",
        "The lonely-chart story at line 21 of this page cannot be played. ",
    ]) {
        assert!(warning.starts_with(starts) && warning.len() > starts.len() - 1, "{warning}");
    }
    // What a document of the kind is told, the block is told.
    for (kind, at) in [(Kind::Drawio, 1), (Kind::Bpmn, 2)] {
        let content = bad.split("```").nth(at * 2 + 1).unwrap().split_once('\n').unwrap().1;
        let path = format!("x.{}", if kind == Kind::Drawio { "drawio" } else { "bpmn" });
        let alone = wiki.check(vec![EditInput::write(&path, content, None)], &everything).await.unwrap();
        assert!(!alone[0].problems.is_empty(), "{path}");
        assert!(warnings[at].ends_with(&alone[0].problems.join(" ")), "{} and {:?}", warnings[at], alone[0].problems);
    }
    // The page stays a page with diagrams that do not draw: it is saved.
    let saved = save(&kit, &cookie, json!([{ "action": "write", "path": "Bad.md", "content": bad }])).await;
    assert_eq!((saved.status, &saved.json()["status"]), (200, &json!("published")), "{}", saved.text());
    // A block that the rule does not find is code, and nothing is said of it.
    let code = "- item\n\n  ```excalidraw\n  { not json\n  ```\n\n```lcl\nrefuse\n```\n";
    let reports = wiki.check(vec![EditInput::write("Code.md", code, None)], &everything).await.unwrap();
    assert_eq!((&reports[0].problems, &reports[0].warnings), (&vec![], &vec![]));
}

// One request must not make the wiki build stories without an end: a page of many stories
// has its first twenty checked, and the page is told that the others were not.
#[tokio::test]
async fn checks_the_first_twenty_stories_of_a_page_and_says_so() {
    let (kit, _) = kit_with_stories().await;
    let wiki = wiki::of(&kit.state);
    let story = |number: usize, words: &str| {
        diagram_block(Kind::LonelyChart, &format!("lcl: 1.0\ndocument: {{id: s{number}, title: T}}\n{words}\n"))
    };
    let page = |refused: usize, count: usize| {
        (0..count)
            .map(|number| format!("{}\n", story(number, if number == refused { "refuse" } else { "views: []" })))
            .collect::<Vec<_>>()
            .join("\n")
    };
    // Twenty stories are all checked: the last one is refused, and nothing else is said.
    let twenty = wiki.check(vec![EditInput::write("Twenty.md", &page(19, 20), None)], &everything).await.unwrap();
    assert_eq!(twenty[0].warnings.len(), 1, "{:?}", twenty[0].warnings);
    assert!(
        twenty[0].warnings[0].starts_with("The lonely-chart story at line 115 of this page cannot be played."),
        "{:?}",
        twenty[0].warnings
    );
    // With one more, the twenty-first is not built, and the page is told.
    let more = wiki.check(vec![EditInput::write("More.md", &page(20, 22), None)], &everything).await.unwrap();
    assert_eq!(more[0].problems, Vec::<String>::new());
    assert_eq!(more[0].warnings, ["This page has 22 lonely-chart stories, and a change checks the first 20. The others are not checked."]);
}

#[tokio::test]
async fn says_that_nothing_checks_a_story_of_a_page_where_no_compiler_is() {
    let kit = Kit::new().await;
    let page = format!("{}\n", diagram_block(Kind::LonelyChart, "lcl: 1.0\ndocument: {id: t, title: T}\n"));
    let reports = wiki::of(&kit.state).check(vec![EditInput::write("a.md", &page, None)], &everything).await.unwrap();
    assert_eq!(reports[0].problems, Vec::<String>::new());
    assert_eq!(
        reports[0].warnings,
        [
            "The lonely-chart story at line 1 of this page is not checked. The command line of lonely-chart was not found. Set LONELY_CHART_BIN to its path."
        ]
    );
}

#[tokio::test]
async fn a_page_links_to_what_its_diagrams_link_to_and_is_found_by_their_words() {
    let (kit, cookie) = kit_with_stories().await;
    let edits = json!([
        { "action": "write", "path": "flows/Flows.md", "content": page_of_every_kind() },
        { "action": "write", "path": "Authorization.md", "content": "# Authorization\n\nThe issuer decides.\n" },
        { "action": "write", "path": "Other.md", "content": "Nothing of a diagram here.\n" },
    ]);
    let saved = save(&kit, &cookie, edits).await;
    assert_eq!(saved.status, 200, "{}", saved.text());

    // The page is found by a word of each diagram, and not by a word of their JSON or XML.
    // The passage under the result is words of the page, and never the JSON or the XML of a drawing.
    let source = ["\"type\"", "\"elements\"", "mxCell", "mxGraphModel", "bpmn:", "<definitions", "fontFamily"];
    let passage_of = |found: &Value| -> String {
        let all = found.as_array().unwrap();
        all.iter().find(|one| one["path"] == "flows/Flows.md").unwrap()["snippet"].as_str().unwrap().to_owned()
    };
    for words in ["Authorize", "Acquirer", "Card read", "Issuer", "asks"] {
        let found = kit.ask("GET", &format!("/api/search?q={}", words.replace(' ', "%20")), &cookie, None).await.json();
        assert!(paths(&found).contains(&"flows/Flows.md"), "{words}: {found}");
        let passage = passage_of(&found);
        assert!(!source.iter().any(|part| passage.contains(part)), "{words}: {passage}");
    }
    // A word of the prose is still shown where it is written, and so is a word of a Mermaid diagram.
    let found = kit.ask("GET", "/api/search?q=Before", &cookie, None).await.json();
    assert!(passage_of(&found).contains("\u{1}Before\u{2}"), "{found}");
    let close = json!({ "path": "Other.md", "text": "The acquirer asks the issuer, and the issuer approves the card that was read." });
    let related = kit.ask("POST", "/api/related", &cookie, Some(close)).await.json();
    let passage = passage_of(&related);
    assert!(!passage.is_empty() && !source.iter().any(|part| passage.contains(part)), "{passage}");
    for words in ["mxGeometry", "fontFamily", "bpmndi", "sequenceFlow", "appearances"] {
        let found = kit.ask("GET", &format!("/api/search?q={words}"), &cookie, None).await.json();
        assert_eq!(found, json!([]), "{words}");
    }

    // The links of the diagrams are links of the page: one link to the page they all name.
    let page = read(&kit, &cookie, "flows/Flows.md").await;
    assert_eq!(paths(&page["links"]), ["Authorization.md"], "{}", page["links"]);
    let named = read(&kit, &cookie, "Authorization.md").await;
    assert_eq!(paths(&named["backlinks"]), ["flows/Flows.md"]);
    // The page that is named moves, and the page with the diagrams still links to it.
    let moves =
        json!([{ "action": "write", "path": "Authorization.md", "new_path": "rules/Approval.md", "base_revision": named["revision"] }]);
    assert_eq!(save(&kit, &cookie, moves).await.status, 200);
    assert_eq!(paths(&read(&kit, &cookie, "rules/Approval.md").await["backlinks"]), ["flows/Flows.md"]);
    assert_eq!(paths(&read(&kit, &cookie, "flows/Flows.md").await["links"]), ["rules/Approval.md"]);
    let graph = kit.ask("GET", "/api/graph", &cookie, None).await.text();
    assert!(graph.contains("flows/Flows.md") && graph.contains("rules/Approval.md"), "{graph}");

    // The server draws a place for each diagram, numbered as the rule of the blocks counts them.
    let html = page["html"].as_str().unwrap();
    assert!(html.contains("<div class=\"mermaid-block\" data-source=\"flowchart LR\n"), "{html}");
    for (kind, block) in [("excalidraw", 1), ("drawio", 2), ("bpmn", 3), ("lonely-chart", 4)] {
        let place = format!("<div class=\"diagram-block\" data-kind=\"{kind}\" data-block=\"{block}\" data-source=\"");
        assert!(html.contains(&place), "{place} in {html}");
    }
    assert!(!html.contains("<pre>"), "{html}");
}

/// Any author writes the text of a page, and a search reads that text to show a passage. A
/// page made to be slow to read, a block that nothing closes over thousands of lines that
/// almost close it, costs a search what any other page costs.
#[tokio::test]
async fn a_page_written_to_be_slow_does_not_slow_a_search() {
    let kit = Kit::new().await;
    let cookie = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let never_closed = format!("# Tildes\n\nA needle here.\n\n{}", "~~~bpmn\n```\n".repeat(8000));
    let almost_closed = format!("# Fences\n\nA needle here.\n\n{}", format!("````````bpmn\n{}", "```````\n".repeat(20)).repeat(500));
    let edits = json!([
        { "action": "write", "path": "slow/Tildes.md", "content": never_closed },
        { "action": "write", "path": "slow/Fences.md", "content": almost_closed },
        { "action": "write", "path": "slow/Other.md", "content": "Nothing here.\n" },
    ]);
    let saved = save(&kit, &cookie, edits).await;
    assert_eq!(saved.status, 200, "{}", saved.text());

    let asked = async {
        let found = kit.ask("GET", "/api/search?q=needle", &cookie, None).await.json();
        let close = json!({ "path": "slow/Other.md", "text": "A needle is here, and a needle is there." });
        (found, kit.ask("POST", "/api/related", &cookie, Some(close)).await.json())
    };
    let (found, related) = tokio::time::timeout(std::time::Duration::from_secs(10), asked).await.expect("the search took more than 10 s");
    let mut both = paths(&found);
    both.sort_unstable();
    assert_eq!(both, ["slow/Fences.md", "slow/Tildes.md"], "{found}");
    assert_eq!(paths(&related).len(), 2, "{related}");
    for one in found.as_array().unwrap().iter().chain(related.as_array().unwrap()) {
        assert!(one["snippet"].as_str().unwrap().contains("\u{1}needle\u{2}"), "{one}");
    }
}

#[tokio::test]
async fn joins_two_edits_of_a_page_and_never_two_halves_of_one_drawing() {
    let (kit, cookie) = kit_with_stories().await;
    let drawing = |one: &str, two: &str| {
        format!(
            "{{\n  \"type\": \"excalidraw\",\n  \"elements\": [\n    {{\"type\": \"text\", \"text\": \"{one}\"}},\n    {{\"type\": \"rectangle\"}},\n    {{\"type\": \"ellipse\"}},\n    {{\"type\": \"text\", \"text\": \"{two}\"}}\n  ]\n}}\n"
        )
    };
    let page = |start: &str, one: &str, two: &str, graph: &str, end: &str| {
        format!(
            "{start}\n\nmiddle\n\n{}\n\nmore\n\n{}\n\n{end}\n",
            diagram_block(Kind::Excalidraw, &drawing(one, two)),
            diagram_block(Kind::Mermaid, &format!("flowchart LR\n  a --> b\n  b --> c\n  c --> d\n  d --> {graph}\n"))
        )
    };
    let base = page("Start.", "one", "two", "e", "End.");
    assert_eq!(save(&kit, &cookie, json!([{ "action": "write", "path": "a.md", "content": base }])).await.status, 200);
    let first = read(&kit, &cookie, "a.md").await["revision"].clone();
    let write = |content: String, base: &Value| json!([{ "action": "write", "path": "a.md", "content": content, "base_revision": base }]);

    // One person changes the drawing while another writes at the end of the page: both are kept.
    assert_eq!(save(&kit, &cookie, write(page("Start.", "one", "two", "e", "The end."), &first)).await.status, 200);
    let joined = save(&kit, &cookie, write(page("Start.", "ONE", "two", "e", "End."), &first)).await;
    assert_eq!(joined.status, 200, "{}", joined.text());
    let now = read(&kit, &cookie, "a.md").await;
    assert_eq!(now["content"], page("Start.", "ONE", "two", "e", "The end."));

    // Two people change different lines of the same drawing: half of each would be neither.
    let second = now["revision"].clone();
    assert_eq!(save(&kit, &cookie, write(page("Start.", "ONE", "TWO", "e", "The end."), &second)).await.status, 200);
    let refused = save(&kit, &cookie, write(page("Start.", "UNO", "two", "e", "The end."), &second)).await;
    assert_eq!(refused.status, 422, "{}", refused.text());
    assert!(refused.text().contains("the two versions change the same place"), "{}", refused.text());
    assert_eq!(read(&kit, &cookie, "a.md").await["content"], page("Start.", "ONE", "TWO", "e", "The end."));

    // A Mermaid diagram is text, as its document is: two edits of different lines are joined.
    let third = read(&kit, &cookie, "a.md").await["revision"].clone();
    let far = |content: String| content.replace("  a --> b\n", "  a --> z\n");
    assert_eq!(save(&kit, &cookie, write(far(page("Start.", "ONE", "TWO", "e", "The end.")), &third)).await.status, 200);
    let both = save(&kit, &cookie, write(page("Start.", "ONE", "TWO", "f", "The end."), &third)).await;
    assert_eq!(both.status, 200, "{}", both.text());
    assert_eq!(read(&kit, &cookie, "a.md").await["content"], far(page("Start.", "ONE", "TWO", "f", "The end.")));
}

#[tokio::test]
async fn builds_the_story_of_a_page_with_the_files_beside_the_page() {
    let (kit, cookie) = kit_with_stories().await;
    let page = format!("# Told\n\n```mermaid\ngraph TD\n```\n\n{}\n\n{}\n", diagram_block(Kind::LonelyChart, &told("flow.mmd")), "After.");
    // The story names a file that no document is: the page is saved, and its author is told.
    let alone = json!({ "action": "write", "path": "d/Told.md", "content": page });
    let wiki = wiki::of(&kit.state);
    let reports = wiki.check(vec![EditInput::write("d/Told.md", &page, None)], &everything).await.unwrap();
    assert_eq!(reports[0].problems, Vec::<String>::new());
    assert!(
        reports[0]
            .warnings
            .iter()
            .any(|warning| warning
                == "The lonely-chart story at line 7 of this page cannot be played. error[LCL-F001]: flow.mmd is not found"),
        "{:?}",
        reports[0].warnings
    );
    let drawing = json!({ "action": "write", "path": "d/flow.mmd", "content": "flowchart LR\n a --> b\n" });
    let both = vec![EditInput::write("d/Told.md", &page, None), EditInput::write("d/flow.mmd", "flowchart LR\n a --> b\n", None)];
    let reports = wiki.check(both, &everything).await.unwrap();
    assert_eq!((&reports[0].problems, &reports[0].warnings), (&vec![], &vec![]));
    assert_eq!(save(&kit, &cookie, json!([alone, drawing])).await.status, 200);

    // Whoever signed in sends the text of the block with the path of the page.
    let story = json!({ "path": "d/Told.md", "content": told("flow.mmd") });
    let built = kit.ask("POST", "/api/story", &cookie, Some(story)).await.json();
    assert_eq!(built["state"], "ready", "{built}");

    // The page draws the file: the link is kept, and it follows the file when it moves.
    let read_page = read(&kit, &cookie, "d/Told.md").await;
    let draws: Vec<(&str, &str)> = read_page["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| (link["path"].as_str().unwrap(), link["relation"].as_str().unwrap()))
        .collect();
    assert_eq!(draws, [("d/flow.mmd", "draws")]);

    // A change of the drawing that stops the story of the page says so, and names the page.
    let revision = i32::try_from(read(&kit, &cookie, "d/flow.mmd").await["revision"].as_i64().unwrap()).unwrap();
    let wrong = wiki.check(vec![EditInput::write("d/flow.mmd", "wrong LR\n a --> b\n", Some(revision))], &everything).await.unwrap();
    assert!(
        wrong[0]
            .warnings
            .join(",")
            .contains("A story of the page `d/Told.md` shows this and would stop playing. error[LCL-V004]: flow.mmd is wrong"),
        "{:?}",
        wrong[0].warnings
    );
    let gone = wiki.check(vec![EditInput::delete("d/flow.mmd", Some(revision))], &everything).await.unwrap();
    assert!(
        gone[0].warnings.join(",").contains("A story of the page `d/Told.md` shows this and would stop playing."),
        "{:?}",
        gone[0].warnings
    );
    let fine = wiki.check(vec![EditInput::write("d/flow.mmd", "flowchart LR\n a --> c\n", Some(revision))], &everything).await.unwrap();
    assert_eq!(fine[0].warnings, Vec::<String>::new());

    // The drawing moves, and the story of the page still plays.
    let moves = json!([{ "action": "write", "path": "d/flow.mmd", "new_path": "elsewhere/way.mmd", "base_revision": revision }]);
    assert_eq!(save(&kit, &cookie, moves).await.status, 200);
    let story = json!({ "path": "d/Told.md", "content": told("flow.mmd") });
    assert_eq!(kit.ask("POST", "/api/story", &cookie, Some(story)).await.json()["state"], "ready");
}

#[tokio::test]
async fn builds_the_story_of_a_published_page_for_a_visitor_by_the_number_of_its_block() {
    let (kit, cookie) = kit_with_stories().await;
    let story = "lcl: 1.0\ndocument: {id: t, title: Told}\n";
    let page = format!("```mermaid\ngraph TD\n```\n\n{}\n\n```lonely-chart\nrefuse\n```\n", diagram_block(Kind::LonelyChart, story));
    let edits = json!([
        { "action": "write", "path": "Home.md", "content": page },
        { "action": "write", "path": "staff/Pay.md", "content": page },
        { "action": "write", "path": "told.lcl", "content": story },
    ]);
    assert_eq!(save(&kit, &cookie, edits).await.status, 200);
    kit.ask("POST", "/api/closed", &cookie, Some(json!({ "folder": "staff", "readers": [] }))).await;

    // Nobody reads a story of a wiki that is not public without a sign-in.
    assert_eq!(kit.ask("GET", "/api/story?path=Home.md&block=1", "", None).await.status, 401);
    kit.ask("POST", "/api/visitors", &cookie, Some(json!({ "on": true }))).await;

    // The visitor names the block, and the server takes its text from the published page.
    let built = kit.ask("GET", "/api/story?path=Home.md&block=1", "", None).await;
    assert_eq!((built.status, &built.json()["state"]), (200, &json!("ready")), "{}", built.text());
    let hash = built.json()["hash"].as_str().unwrap().to_owned();
    assert_eq!(kit.ask("GET", &format!("/render/{hash}"), "", None).await.status, 200);
    // It is the story that whoever signed in builds from the same text.
    let sent = kit.ask("POST", "/api/story", &cookie, Some(json!({ "path": "Home.md", "content": story }))).await.json();
    assert_eq!(sent["hash"], hash);
    // A story that does not play says why, as the story of a document does.
    let refused = kit.ask("GET", "/api/story?path=Home.md&block=2", "", None).await.json();
    assert_eq!(refused["state"], "refused", "{refused}");

    // A block that is not a story, one that the page does not have, and what is not a number.
    for (block, status, error) in [
        ("0", 404, "The diagram 0 of `Home.md` is not a story."),
        ("3", 404, "The diagram 3 of `Home.md` is not a story."),
        ("-1", 400, "`block` is the number of a diagram of the page, counted from zero."),
        ("one", 400, "`block` is the number of a diagram of the page, counted from zero."),
        ("", 400, "`block` is the number of a diagram of the page, counted from zero."),
        ("99999999999999999999999", 400, "`block` is the number of a diagram of the page, counted from zero."),
    ] {
        let answer = kit.ask("GET", &format!("/api/story?path=Home.md&block={block}"), "", None).await;
        assert_eq!((answer.status, answer.error().as_str()), (status, error), "{block}");
    }
    // A page without the number is not a story, as before, and a story has no blocks.
    let page = kit.ask("GET", "/api/story?path=Home.md", "", None).await;
    assert_eq!((page.status, page.error().as_str()), (404, "`Home.md` is not a story."));
    let document = kit.ask("GET", "/api/story?path=told.lcl&block=0", "", None).await;
    assert_eq!((document.status, document.error().as_str()), (404, "The diagram 0 of `told.lcl` is not a story."));
    assert_eq!(kit.ask("GET", "/api/story?path=told.lcl", "", None).await.json()["state"], "ready");

    // The rights are the ones of the page: a visitor reads no story of a closed folder.
    let closed = kit.ask("GET", "/api/story?path=staff/Pay.md&block=1", "", None).await;
    let missing = kit.ask("GET", "/api/story?path=staff/Nothing.md&block=1", "", None).await;
    assert_eq!((closed.status, closed.error().replace("Pay", "Nothing")), (missing.status, missing.error()));
    assert_eq!(closed.status, 404);
    assert_eq!(kit.ask("GET", "/api/story?path=staff/Pay.md&block=1", &cookie, None).await.json()["state"], "ready");

    // The visitor never sends a text to build.
    let sent = kit.ask("POST", "/api/story", "", Some(json!({ "path": "Home.md", "content": story }))).await;
    assert_eq!(sent.status, 401, "{}", sent.text());
}
