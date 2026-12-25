//! The example: "ships an example without problems, with one page left to write" of
//! `apps/server/test/http.test.ts`, asked of the edits that `example.rs` gives, and what no
//! TypeScript test asks of `example.ts`: that the edits are the files of `examples/payments`,
//! and that `fill` leaves in a wiki the rows that the Node server leaves.
//!
//! `tests/node/example.json` holds what the Node code answers: the edits of `exampleEdits()`
//! and the rows of a wiki after `fill()`. `node crates/server/tests/node/example.mjs` writes
//! it. `tests/mirror.rs` reads the rest of the file: the commits of the same wiki.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kit::Kit;
use lonely_wiki_core::{is_bytes, kind_of};
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::example::{example_edits, fill};
use lonely_wiki_server::wiki::{self, everything};
use serde_json::{Value, json};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture() -> Value {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/node/example.json");
    serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}

/// What a wiki holds, by the queries of the fixture: the same text in both servers.
async fn rows(kit: &Kit, queries: &Value) -> Value {
    let mut found = serde_json::Map::new();
    for (name, sql) in queries.as_object().unwrap() {
        found.insert(name.clone(), Value::Array(kit.db().json(sql.as_str().unwrap(), &[]).await.unwrap()));
    }
    Value::Object(found)
}

#[test]
fn gives_the_files_of_the_example_in_the_order_of_the_typescript() {
    let edits: Vec<Value> = example_edits()
        .iter()
        .map(|edit| {
            assert_eq!((edit.new_path.as_ref(), edit.base_revision), (None, None), "{}", edit.path);
            json!({ "action": "write", "path": edit.path, "content": edit.content })
        })
        .collect();
    // What `exampleEdits()` gave when the fixture was written.
    assert_eq!(Value::Array(edits), fixture()["edits"]);

    // And what the folder holds now, read as `example.ts` reads it: every file of a known
    // kind, in the order in which JavaScript sorts the whole paths, an image and a file as
    // base64. A file that is added to the example and not to `example.rs` fails here.
    fn walk(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() { walk(&path, found) } else { found.push(path) }
        }
    }
    let folder = root().join("examples/payments").canonicalize().unwrap();
    let mut files = Vec::new();
    walk(&folder, &mut files);
    files.retain(|file| kind_of(file.file_name().unwrap().to_str().unwrap()).is_some());
    files.sort_by(|one, other| one.to_str().unwrap().encode_utf16().cmp(other.to_str().unwrap().encode_utf16()));
    let read: Vec<(String, String)> = files
        .iter()
        .map(|file| {
            let path = file.strip_prefix(&folder).unwrap().to_str().unwrap().to_owned();
            let bytes = std::fs::read(file).unwrap();
            let content = if is_bytes(kind_of(&path)) { STANDARD.encode(bytes) } else { String::from_utf8_lossy(&bytes).into_owned() };
            (path, content)
        })
        .collect();
    let given: Vec<(String, String)> = example_edits().into_iter().map(|edit| (edit.path, edit.content.unwrap())).collect();
    assert_eq!(given, read);
}

/// The test of `http.test.ts`. The Mermaid diagram of the example is not checked yet: `wiki`
/// asks `mermaid` through a seam that finds no diagram until that module is built.
#[tokio::test]
async fn ships_an_example_without_problems_with_one_page_left_to_write() {
    let kit = Kit::new().await;
    let reports = wiki::of(&kit.state).check(example_edits(), &everything).await.unwrap();
    assert!(reports.len() > 8);
    assert_eq!(reports.iter().flat_map(|one| one.problems.clone()).collect::<Vec<_>>(), Vec::<String>::new());
    let missing: Vec<&String> = reports.iter().flat_map(|one| &one.warnings).filter(|one| one.contains("[[")).collect();
    assert_eq!(missing, ["`[[Fraud score]]` names no document, or more than one."]);
}

#[tokio::test]
async fn fills_an_empty_wiki_with_the_example_as_the_node_server_does() {
    let fixture = fixture();
    let kit = Kit::new().await;
    // `main.ts` gives the owner a token first, which makes the owner.
    kit.owner_token().await;
    let wiki = wiki::of(&kit.state);
    fill(&wiki, kit.principals()).await.unwrap();
    let filled = rows(&kit, &fixture["queries"]).await;
    for (name, expected) in fixture["filled"].as_object().unwrap() {
        assert_eq!(&filled[name], expected, "{name}");
    }
    // Every document of the example is there, and one proposal of the agent waits.
    assert_eq!(wiki.list().await.unwrap().len(), 15);
    let waiting = wiki.changes(Some("proposed"), &everything).await.unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!((&waiting[0]["author"], &waiting[0]["author_kind"]), (&json!("example-agent"), &json!("agent")));
    let proposed = wiki.change(2, &everything).await.unwrap();
    assert_eq!(proposed.edits.len(), 1);
    let page = wiki.read("concepts/Authorization.md").await.unwrap();
    assert!(!page["content"].as_str().unwrap().contains("When the issuer does not answer"));

    // A wiki that has a change already is left as it is.
    fill(&wiki, kit.principals()).await.unwrap();
    assert_eq!(rows(&kit, &fixture["queries"]).await, filled);
}

#[tokio::test]
async fn needs_the_owner_and_makes_its_agent_first_as_the_node_server_does() {
    let kit = Kit::new().await;
    let wiki = wiki::of(&kit.state);
    // No owner: the TypeScript fails when it reads the owner, after it made the agent.
    let refused = fill(&wiki, kit.principals()).await.unwrap_err();
    assert_eq!(refused.to_string(), "The example needs the owner of the wiki, and the wiki has none.");
    let names = kit.db().json("select name, kind, role from principals order by id", &[]).await.unwrap();
    assert_eq!(names, [json!({ "name": "example-agent", "kind": "agent", "role": "proposer" })]);
    // The wiki is still empty, so the next start tries again, and the name of the agent is taken.
    kit.owner_token().await;
    let refused = fill(&wiki, kit.principals()).await.unwrap_err();
    assert_eq!(refused.status(), 409);
    assert_eq!(
        refused.to_string(),
        "The name example-agent is taken, or the email is. A name is never reused, because the history shows it."
    );
    assert!(wiki.changes(None, &everything).await.unwrap().is_empty());
}
