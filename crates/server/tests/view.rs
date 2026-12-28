//! The wiki as one person may see it: the tests that the Node server had for it, one for
//! one, and then what those tests left out of the module and of its addresses.
//!
//! Everything goes through the addresses that a browser calls: a closed folder has to be
//! closed in each of them, not in a function that one of them could forget.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::path::PathBuf;

use kit::{Answer, Kit};
use lonely_wiki_core::js::encode_uri_component;
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::principals::{Kind, Principal, Role};
use lonely_wiki_server::view::{self, View};
use serde_json::{Value, json};

/// The command line of lonely-chart, where the configuration of the server finds it.
fn compiler() -> Option<PathBuf> {
    if let Ok(named) = std::env::var("LONELY_CHART_BIN") {
        return Some(PathBuf::from(named));
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = std::env::var("WIKI_DATA").map_or_else(|_| root.join("data"), PathBuf::from);
    [data.join("bin/lonely-chart"), root.join("../lonely-chart/target/release/lonely-chart")].into_iter().find(|file| file.exists())
}

/// What every test starts from: the owner "Ana" and the editor "Eva".
struct World {
    kit: Kit,
    owner: String,
    eva: String,
    eva_id: i32,
}

async fn world() -> World {
    let kit = Kit::with(|config| config.lonely_chart = compiler()).await;
    let (_, owner) = kit.create("Ana", Kind::Person, Role::Owner, None).await;
    let (second, eva) = kit.create("Eva", Kind::Person, Role::Editor, None).await;
    World { kit, owner, eva, eva_id: second.id }
}

fn write(path: &str, content: &str, base: Option<i64>) -> Value {
    json!({ "action": "write", "path": path, "content": content, "base_revision": base })
}

fn moves(path: &str, new_path: &str, base: i64) -> Value {
    json!({ "action": "write", "path": path, "new_path": new_path, "base_revision": base })
}

impl World {
    /// A request with a token: with a body it is a POST, without one a GET.
    async fn ask(&self, token: &str, path: &str, body: Option<Value>) -> Answer {
        self.kit.bearer(token, path, body).await
    }

    async fn publish(&self, token: &str, edits: Value) -> Answer {
        self.ask(token, "/api/changes", Some(json!({ "message": "x", "publish": true, "edits": edits }))).await
    }

    async fn close(&self, folder: &str, readers: &[i32]) -> Answer {
        self.ask(&self.owner, "/api/closed", Some(json!({ "folder": folder, "readers": readers }))).await
    }

    /// The view that the server gives the bearer of a token.
    async fn view(&self, token: &str) -> View {
        let user = self.kit.principals().by_token(token).await.unwrap().unwrap();
        view::of(&self.kit.state, user).await.unwrap()
    }

    /// What `/api/document` answers someone, and a visitor for the empty token: the document,
    /// or the refusal.
    async fn document(&self, token: &str, path: &str) -> lonely_wiki_server::errors::Result<Value> {
        let answer = self.ask(token, &format!("/api/document?path={}", encode_uri_component(path)), None).await;
        if answer.status == 200 { Ok(answer.json()) } else { Err(lonely_wiki_server::errors::Error::wiki(answer.status, answer.error())) }
    }

    /// What `/api/upkeep` answers someone.
    async fn upkeep(&self, token: &str) -> Value {
        let answer = self.ask(token, "/api/upkeep", None).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer.json()
    }

    async fn revision(&self, path: &str) -> i64 {
        self.document(&self.owner, path).await.unwrap()["revision"].as_i64().unwrap()
    }

    /// What the tests of "a closed folder" start from.
    async fn closed(self) -> Self {
        let edits = json!([
            write("open.md", "# Open\n\nSee [[Salaries]] and [[Nothing]].", None),
            write("People/Salaries.md", "# Salaries\n\nSECRET words. [[open]]\n", None)
        ]);
        assert_eq!(self.publish(&self.owner, edits).await.status, 200);
        assert_eq!(self.close("people", &[]).await.status, 200);
        self
    }
}

fn status(result: &lonely_wiki_server::errors::Result<Value>) -> u16 {
    result.as_ref().map_or_else(lonely_wiki_server::errors::Error::status, |_| 200)
}

fn names_the_secret(text: &str) -> bool {
    text.contains("SECRET") || text.contains("People/") || text.contains("\"title\":\"Salaries\"")
}

// ---------------------------------------------------------------------------------------------
// move previews
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn previews_a_move_and_reference_rewrites_without_saving_them() {
    let world = world().await;
    let edits = json!([
        write("Folder/Source.md", "# Source\n\nSee [[Sibling]].", None),
        write("Folder/Sibling.md", "# Sibling", None),
        write("Elsewhere/Sibling.md", "# Other sibling", None),
        write("Home.md", "# Home\n\nSee [[Folder/Source]].", None),
    ]);
    assert_eq!(world.publish(&world.owner, edits).await.status, 200);
    let revision = world.revision("Folder/Source.md").await;

    let answer = world
        .ask(
            &world.eva,
            "/api/move-preview",
            Some(json!({ "path": "Folder/Source.md", "new_path": "Elsewhere/Source.md", "base_revision": revision })),
        )
        .await;
    assert_eq!(answer.status, 200, "{}", answer.text());
    let preview = answer.json();
    assert_eq!(preview["may_publish"], true);
    assert!(preview["move_revision"].as_i64().is_some());
    let edits = preview["edits"].as_array().unwrap();
    let reports = preview["reports"].as_array().unwrap();
    assert_eq!(edits.len(), reports.len());

    let moved = edits.iter().find(|edit| edit["path"] == "Folder/Source.md").unwrap();
    assert_eq!(moved["new_path"], "Elsewhere/Source.md");
    assert_eq!(moved["before"], "# Source\n\nSee [[Sibling]].");
    assert!(moved["content"].as_str().unwrap().contains("Folder/Sibling"));
    let home = edits.iter().find(|edit| edit["path"] == "Home.md").unwrap();
    assert_eq!(home["before"], "# Home\n\nSee [[Folder/Source]].");
    assert!(home["content"].as_str().unwrap().contains("Elsewhere/Source"));

    // A preview is a plan only: neither the move nor a rewrite was persisted.
    assert_eq!(world.document(&world.owner, "Folder/Source.md").await.unwrap()["content"], "# Source\n\nSee [[Sibling]].");
    assert_eq!(status(&world.document(&world.owner, "Elsewhere/Source.md").await), 404);
    assert_eq!(world.document(&world.owner, "Home.md").await.unwrap()["content"], "# Home\n\nSee [[Folder/Source]].");
}

#[tokio::test]
async fn refuses_to_confirm_a_move_preview_after_any_publication() {
    let world = world().await;
    assert_eq!(world.publish(&world.owner, json!([write("One.md", "# One", None)])).await.status, 200);
    let preview = world
        .ask(
            &world.owner,
            "/api/move-preview",
            Some(json!({
                "path": "One.md",
                "new_path": "Moved/One.md",
                "base_revision": world.revision("One.md").await
            })),
        )
        .await
        .json();
    assert_eq!(world.publish(&world.owner, json!([write("Else.md", "# Else", None)])).await.status, 200);

    let mut edits = preview["edits"].clone();
    for edit in edits.as_array_mut().unwrap() {
        edit.as_object_mut().unwrap().remove("before");
    }
    let answer = world
        .ask(
            &world.owner,
            "/api/changes",
            Some(json!({
                "message": "Move One",
                "publish": true,
                "move_revision": preview["move_revision"],
                "edits": edits
            })),
        )
        .await;
    assert_eq!(answer.status, 409, "{}", answer.text());
    assert_eq!(status(&world.document(&world.owner, "One.md").await), 200);
    assert_eq!(status(&world.document(&world.owner, "Moved/One.md").await), 404);
}

#[tokio::test]
async fn approval_checks_the_reviewed_move_revision_under_the_publication_lock() {
    let world = world().await;
    assert_eq!(world.publish(&world.owner, json!([write("One.md", "# One", None)])).await.status, 200);
    let revision = world.revision("One.md").await;
    let proposal = world
        .ask(
            &world.eva,
            "/api/changes",
            Some(json!({
                "message": "Move One", "publish": false, "move_revision": revision,
                "edits": [moves("One.md", "Moved/One.md", revision)]
            })),
        )
        .await;
    assert_eq!(proposal.status, 200, "{}", proposal.text());
    let url = format!("/api/changes/{}/approve", proposal.json()["id"]);
    assert_eq!(world.publish(&world.owner, json!([write("Other.md", "# Other", None)])).await.status, 200);
    let stale = world.ask(&world.owner, &url, Some(json!({"move_revision": revision}))).await;
    assert_eq!(stale.status, 409, "{}", stale.text());
    assert_eq!(world.revision("One.md").await, revision);
    let current = world.revision("Other.md").await;
    let confirmed = world.ask(&world.owner, &url, Some(json!({"move_revision": current}))).await;
    assert_eq!(confirmed.status, 200, "{}", confirmed.text());
    assert_eq!(world.document(&world.owner, "Moved/One.md").await.unwrap()["content"], "# One");
}

#[tokio::test]
async fn previews_a_batch_and_requires_a_proposer() {
    let world = world().await;
    let (_, reader) = world.kit.create("Rui", Kind::Person, Role::Reader, None).await;
    assert_eq!(world.publish(&world.owner, json!([write("One.md", "# One", None), write("Two.md", "# Two", None)]),).await.status, 200);
    let moves = json!({ "moves": [
        { "path": "One.md", "new_path": "Moved/One.md", "base_revision": world.revision("One.md").await },
        { "path": "Two.md", "new_path": "Moved/Two.md", "base_revision": world.revision("Two.md").await }
    ] });
    assert_eq!(world.ask(&reader, "/api/move-preview", Some(moves.clone())).await.status, 403);
    let answer = world.ask(&world.eva, "/api/move-preview", Some(moves)).await;
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json()["edits"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn refuses_generically_when_a_hidden_reference_would_change() {
    let world = world().await.closed().await;
    let revision = world.revision("open.md").await;
    let answer = world
        .ask(&world.eva, "/api/move-preview", Some(json!({ "path": "open.md", "new_path": "Moved/open.md", "base_revision": revision })))
        .await;
    assert_eq!(answer.status, 409, "{}", answer.text());
    assert!(!names_the_secret(&answer.text()));
}

#[tokio::test]
async fn does_not_retarget_a_visible_link_away_from_a_hidden_document() {
    let world = world().await;
    assert_eq!(
        world
            .publish(
                &world.owner,
                json!([
                    write("Hidden/Salaries.md", "# Salaries\n\nHIDDEN WORDS", None),
                    write("Visible/Salaries.md", "# Visible salaries", None),
                    write("open.md", "# Open\n\n[[Salaries]]", None)
                ]),
            )
            .await
            .status,
        200
    );
    assert_eq!(world.close("Hidden", &[]).await.status, 200);
    let answer = world
        .ask(
            &world.eva,
            "/api/move-preview",
            Some(json!({
                "path": "open.md",
                "new_path": "Moved/open.md",
                "base_revision": world.revision("open.md").await
            })),
        )
        .await;
    assert_eq!(answer.status, 409, "{}", answer.text());
    assert!(!answer.text().contains("Hidden/") && !answer.text().contains("HIDDEN WORDS"));
}

// ---------------------------------------------------------------------------------------------
// a closed folder
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn is_in_no_answer_to_whoever_may_not_read_it() {
    let world = world().await.closed().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    let id = world.revision("People/Salaries.md").await;
    for path in ["/api/documents", "/api/search?q=secret", "/api/graph", "/api/changes", "/api/changes/1", "/api/history?path=open.md"] {
        let answer = world.ask(eva, path, None).await;
        assert_eq!(answer.status, 200, "{path}");
        assert!(!names_the_secret(&answer.text()), "{path}");
    }
    // The export is an archive: the names of its files are in it as they are.
    let export = world.ask(eva, "/api/export", None).await;
    assert_eq!(export.status, 200);
    let archive = String::from_utf8_lossy(&export.bytes).into_owned();
    assert!(archive.contains("open.md") && !names_the_secret(&archive));
    assert!(String::from_utf8_lossy(&world.ask(owner, "/api/export", None).await.bytes).contains("People/Salaries.md"));
    // `/api/document?path=open.md`, with what it says of the links of the page.
    let view = world.view(eva).await;
    let open = world.document(eva, "open.md").await.unwrap();
    assert!(!names_the_secret(&open.to_string()));
    assert_eq!(
        open["links"][0],
        json!({ "target": "Salaries", "relation": "links", "path": null, "title": null, "kind": null, "revision": null })
    );
    assert_eq!(open["backlinks"], json!([]));

    assert_eq!(status(&world.document(eva, "people/salaries").await), 404);
    for path in ["/api/history?path=People/Salaries.md".to_owned(), format!("/api/revisions/{id}"), format!("/raw/{id}")] {
        assert_eq!(world.ask(eva, &path, None).await.status, 404, "{path}");
    }
    assert_eq!(world.ask(eva, &format!("/api/revisions/{id}/restore"), Some(json!({}))).await.status, 404);
    let change = world.ask(eva, "/api/changes/1", None).await.json();
    assert_eq!(
        (&change["closed"], change["edits"].as_array().unwrap().len(), &change["edits"][0]["path"]),
        (&json!(1), 1, &json!("open.md"))
    );
    let upkeep = world.upkeep(eva).await;
    let mut missing: Vec<&str> = upkeep["missing"].as_array().unwrap().iter().map(|one| one["target"].as_str().unwrap()).collect();
    missing.sort_unstable();
    assert_eq!(missing, ["Nothing", "Salaries"]);
    assert_eq!(upkeep["unlinked"].as_array().unwrap().len(), 1);
    assert_eq!(upkeep["unlinked"][0]["path"], "open.md");
    assert_eq!(world.ask(owner, "/api/search?q=secret", None).await.json().as_array().unwrap().len(), 1);
    // `/api/preview` draws the link as one to a page that nobody wrote: the finder finds nothing.
    let seen = world.ask(eva, "/api/preview", Some(json!({ "path": "x.md", "content": "[[Salaries]]" }))).await.json();
    assert!(seen["html"].as_str().unwrap().contains("missing"), "{seen}");
    assert!(view.finder("x.md").await.unwrap().find("Salaries").is_none());
    assert_eq!(
        world.view(owner).await.finder("x.md").await.unwrap().find("Salaries").map(|found| found.path.as_str()),
        Some("People/Salaries.md")
    );
}

#[tokio::test]
async fn opens_to_a_reader_that_the_owner_names_and_to_everyone() {
    let world = world().await.closed().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    world.close("People/", &[world.eva_id]).await;
    assert_eq!(status(&world.document(eva, "People/Salaries.md").await), 200);
    let closed = world.ask(owner, "/api/access", None).await.json()["closed"][0].clone();
    assert_eq!(
        (&closed["path"], &closed["page"], &closed["mode"], &closed["readers"], &closed["groups"]),
        (&json!("people/"), &json!(false), &json!("read"), &json!([world.eva_id]), &json!([]))
    );
    world.close("people", &[]).await;
    assert_eq!(status(&world.document(eva, "People/Salaries.md").await), 404);
    let address = format!("/api/closed/{}", closed["id"]);
    assert_eq!(world.kit.bearer_as("DELETE", eva, &address, Some(json!({}))).await.status, 403);
    assert_eq!(world.kit.bearer_as("DELETE", owner, &address, Some(json!({}))).await.status, 200);
    assert_eq!(status(&world.document(eva, "People/Salaries.md").await), 200);
}

#[tokio::test]
async fn closes_a_folder_inside_another_one_to_who_reads_only_the_outer() {
    let world = world().await.closed().await;
    world.close("people", &[world.eva_id]).await;
    world.publish(&world.owner, json!([write("people/board/x.md", "DEEP", None)])).await;
    world.close("people/board", &[]).await;
    let documents = world.ask(&world.eva, "/api/documents", None).await.json();
    let paths: Vec<&str> = documents.as_array().unwrap().iter().map(|one| one["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["open.md", "People/Salaries.md"]);
}

#[tokio::test]
async fn takes_no_edit_says_no_more_than_that_and_keeps_old_versions_closed_after_a_move() {
    let world = world().await.closed().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    let mut moved = write("open.md", "x", Some(1));
    moved["new_path"] = json!("people/x.md");
    for edit in [write("people/new.md", "x", None), write("People/Salaries.md", "x", None), moved] {
        let refused = world.ask(eva, "/api/check", Some(json!({ "edits": [edit] }))).await;
        assert_eq!(refused.status, 403);
        assert!(refused.text().contains("is in a folder that is closed to Eva"), "{}", refused.text());
    }
    let warned = world.ask(eva, "/api/check", Some(json!({ "edits": [write("new.md", "[[Salaries]]", None)] }))).await.json();
    assert!(warned[0]["warnings"][0].as_str().unwrap().contains("names no document"));
    let revision = world.revision("People/Salaries.md").await;
    let mut out = write("People/Salaries.md", "# Clean", Some(revision));
    out["new_path"] = json!("public.md");
    assert_eq!(world.publish(owner, json!([out])).await.status, 200);
    let history = world.ask(eva, "/api/history?path=public.md", None).await.json();
    assert_eq!(history.as_array().unwrap().len(), 1);
    assert_eq!(world.ask(eva, &format!("/api/revisions/{revision}"), None).await.status, 404);
    assert_eq!(world.ask(eva, &format!("/api/changes/{}", history[0]["change"]), None).await.status, 404);
}

#[tokio::test]
async fn takes_the_older_versions_of_a_page_that_moves_in() {
    let world = world().await.closed().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    let revision = world.revision("open.md").await;
    assert_eq!(world.publish(owner, json!([moves("open.md", "people/open.md", revision)])).await.status, 200);
    assert_eq!(world.ask(eva, &format!("/api/revisions/{revision}"), None).await.status, 404);
    assert_eq!(world.ask(eva, "/api/changes", None).await.json(), json!([]));
    // The path that it had answers as a path that nothing has.
    let asked = world.document(eva, "open.md").await.unwrap_err();
    assert_eq!((asked.status(), asked.to_string()), (404, "There is no document at `open.md`.".to_owned()));
    assert_eq!(world.ask(eva, "/api/history?path=open.md", None).await.text(), r#"{"error":"There is no document at `open.md`."}"#);
}

#[tokio::test]
async fn lets_only_who_reads_a_whole_proposal_decide_it() {
    let world = world().await.closed().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    let proposal = json!({ "message": "x", "publish": false, "edits": [write("a.md", "a", None), write("people/b.md", "b", None)] });
    let id = world.ask(owner, "/api/changes", Some(proposal)).await.json()["id"].clone();
    for decision in ["approve", "reject"] {
        let refused = world.ask(eva, &format!("/api/changes/{id}/{decision}"), Some(json!({ "note": "" }))).await;
        assert_eq!(refused.status, 403);
        assert_eq!(refused.error(), "This change also touches a folder that is closed to you. Someone who reads all of it decides.");
    }
    let approved = world.ask(owner, &format!("/api/changes/{id}/approve"), Some(json!({ "note": "" }))).await;
    assert_eq!((approved.status, approved.text().as_str()), (200, "{}"));
}

#[tokio::test]
async fn lends_no_drawing_to_a_story_of_whoever_may_not_read_it() {
    if compiler().is_none() {
        println!(
            "skipped: lends_no_drawing_to_a_story_of_whoever_may_not_read_it needs the command line of lonely-chart. Set LONELY_CHART_BIN."
        );
        return;
    }
    let world = world().await.closed().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    assert_eq!(world.publish(owner, json!([write("people/org.mmd", "flowchart LR\n boss --> ana\n", None)])).await.status, 200);
    let story = "lcl: 1.0\ndocument: {id: t, title: T, language: en}\nmodel: {entities: [{id: a, title: A}]}\nviews: [{id: v, kind: mermaid, source: org.mmd, appearances: [{entity: a, node: boss}]}]\nstories: [{id: main, scenes: [{id: s, view: v}]}]\n";
    let body = json!({ "path": "s.lcl", "content": story });
    assert_eq!(world.ask(owner, "/api/story", Some(body.clone())).await.json()["state"], "ready");
    let refused = world.ask(eva, "/api/story", Some(body)).await.json();
    assert_eq!(refused["state"], "refused");
    assert!(refused["diagnostics"].as_str().unwrap().contains("no file"), "{refused}");
    assert_eq!(world.publish(eva, json!([write("s.lcl", story, None)])).await.status, 422);
}

// ---------------------------------------------------------------------------------------------
// who made a document
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn is_its_first_author_beside_who_changed_it_last_and_how_many_times_it_changed() {
    let world = world().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    world.publish(owner, json!([write("a.md", "# A\n", None)])).await;
    let first = world.document(owner, "a.md").await.unwrap();
    assert_eq!((&first["created_by"], &first["author"], &first["revisions"]), (&json!("Ana"), &json!("Ana"), &json!(1)));
    world.publish(eva, json!([write("a.md", "# A\n\nMore.\n", first["revision"].as_i64())])).await;
    let now = world.document(eva, "a.md").await.unwrap();
    assert_eq!(
        (&now["created_by"], &now["created_by_kind"], &now["created_at"], &now["author"], &now["revisions"]),
        (&json!("Ana"), &json!("person"), &first["updated_at"], &json!("Eva"), &json!(2))
    );
}

#[tokio::test]
async fn is_told_to_a_visitor_without_the_number_of_revisions() {
    let world = world().await;
    world.publish(&world.owner, json!([write("a.md", "# A\n", None)])).await;
    world.ask(&world.owner, "/api/visitors", Some(json!({ "on": true }))).await;
    let document = world.document("", "a.md").await.unwrap();
    assert_eq!((&document["created_by"], &document["revisions"]), (&json!("Ana"), &Value::Null));
}

#[tokio::test]
async fn counts_only_the_versions_that_the_reader_may_see() {
    let world = world().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    world.publish(owner, json!([write("people/a.md", "# A\n", None)])).await;
    world.close("people", &[]).await;
    let revision = world.revision("people/a.md").await;
    world.publish(eva, json!([write("b.md", "# B\n", None)])).await;
    world.publish(owner, json!([moves("people/a.md", "a.md", revision)])).await;
    assert_eq!(world.document(owner, "a.md").await.unwrap()["revisions"], 2);
    let seen = world.document(eva, "a.md").await.unwrap();
    assert_eq!((&seen["created_by"], &seen["revisions"]), (&json!("Ana"), &json!(1)));
}

#[tokio::test]
async fn names_the_first_version_that_the_reader_may_see_as_the_one_that_made_it() {
    let world = world().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    // Ana writes it in a folder that is then closed, Eva changes it twice after it moves out.
    world.publish(owner, json!([write("people/a.md", "# A\n", None)])).await;
    world.close("people", &[]).await;
    world.publish(owner, json!([moves("people/a.md", "a.md", world.revision("people/a.md").await)])).await;
    for more in ["one", "two"] {
        let base = world.revision("a.md").await;
        world.publish(eva, json!([write("a.md", &format!("# A\n\n{more}\n"), Some(base))])).await;
    }
    // Who reads everything is told of the four versions, and that Ana made it. The database
    // counts them for this reader, and the server counts them for the other: the same number.
    let all = world.document(owner, "a.md").await.unwrap();
    assert_eq!((&all["created_by"], &all["revisions"], &all["author"]), (&json!("Ana"), &json!(4), &json!("Eva")));
    let history = world.ask(owner, "/api/history?path=a.md", None).await.json();
    assert_eq!(history.as_array().unwrap().len(), 4);
    assert_eq!(all["created_at"], history[3]["created_at"]);
    // Who does not read the folder is told of the three that were written outside it.
    let seen = world.document(eva, "a.md").await.unwrap();
    let history = world.ask(eva, "/api/history?path=a.md", None).await.json();
    assert_eq!((&seen["created_by"], &seen["revisions"]), (&json!("Ana"), &json!(3)));
    assert_eq!((history.as_array().unwrap().len(), &seen["created_at"]), (3, &history[2]["created_at"]));
    assert_ne!(seen["created_at"], all["created_at"]);
    // A document with no version at all that the reader may see: the folder closes after it.
    world.publish(owner, json!([write("b.md", "# B\n", None)])).await;
    world.publish(owner, json!([moves("b.md", "people/b.md", world.revision("b.md").await)])).await;
    assert_eq!(world.document(owner, "people/b.md").await.unwrap()["revisions"], 2);
    assert!(world.document(eva, "people/b.md").await.is_err());
}

// ---------------------------------------------------------------------------------------------
// What the tests of the Node server left out.
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn answers_each_address_as_the_node_server_does() {
    let world = world().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    let saved = world.publish(owner, json!([write("a.md", "# A\n\nSee [[b]].\n", None), write("b.md", "# B\n", None)])).await;
    assert_eq!((saved.status, saved.text().as_str()), (200, r#"{"id":1,"status":"published","merged":[]}"#));
    let graph = world.ask(eva, "/api/graph", None).await;
    assert_eq!(
        graph.text(),
        r#"{"nodes":[{"id":1,"path":"a.md","title":"A","kind":"page"},{"id":2,"path":"b.md","title":"B","kind":"page"}],"edges":[{"from":1,"to":2,"relation":"links"}]}"#
    );
    let found = world.ask(eva, "/api/search?q=see", None).await.json();
    assert_eq!(found, json!([{ "path": "a.md", "title": "A", "kind": "page", "tags": [], "revision": 1, "snippet": "\u{1}See\u{2}" }]));
    assert_eq!(world.ask(eva, "/api/search", None).await.text(), "[]");

    // A body that is not a change.
    for (body, problem) in [
        (json!({}), "The request is not valid: Invalid input: expected string, received undefined"),
        (
            json!({ "message": "x", "edits": [], "publish": "yes" }),
            "The request is not valid: Invalid input: expected boolean, received string",
        ),
        (
            json!({ "message": "x", "edits": [{ "action": "erase", "path": "a.md" }], "publish": true }),
            "The request is not valid: Invalid option: expected one of \"write\"|\"delete\"",
        ),
        (
            json!({ "message": "x", "edits": [{ "action": "write", "path": "a.md", "base_revision": 1.5 }], "publish": true }),
            "The request is not valid: Invalid input: expected int, received number",
        ),
        (json!({ "message": "x", "edits": [], "publish": true }), "A change has 1 to 100 edits."),
    ] {
        let refused = world.ask(eva, "/api/changes", Some(body.clone())).await;
        assert_eq!((refused.status, refused.error().as_str()), (400, problem), "{body}");
    }
    // The role is asked before the body is read.
    let (_, reader) = world.kit.create("Rui", Kind::Person, Role::Reader, None).await;
    let refused = world.ask(&reader, "/api/check", Some(json!({}))).await;
    assert_eq!((refused.status, refused.error().as_str()), (403, "This needs the role proposer; Rui has the role reader."));
    let refused = world.ask(&reader, "/api/changes", Some(json!({}))).await;
    assert_eq!(refused.status, 400, "the body of a change is read before the role is asked");
    let refused = world.ask(eva, "/api/check", Some(json!({ "edits": "none" }))).await;
    assert_eq!(
        (refused.status, refused.error().as_str()),
        (400, "The request is not valid: Invalid input: expected array, received string")
    );

    // A number in the address.
    for path in ["/api/revisions/x", "/api/changes/1.5", "/raw/0"] {
        assert_eq!(world.ask(eva, path, None).await.status, 400, "{path}");
    }
    assert_eq!(world.ask(eva, "/api/revisions/99", None).await.error(), "There is no revision 99.");
    assert_eq!(world.ask(eva, "/api/changes/99", None).await.error(), "There is no change 99.");
    assert_eq!(world.ask(eva, "/raw/1", None).await.error(), "This revision is not an image or a file.");
    // A note is read before the number, and a decision of what is decided is refused.
    let long = json!({ "note": "n".repeat(2001) });
    assert_eq!(
        world.ask(eva, "/api/changes/x/approve", Some(long)).await.error(),
        "The request is not valid: Too big: expected string to have <=2000 characters"
    );
    assert_eq!(world.ask(eva, "/api/changes/1/reject", Some(json!({}))).await.error(), "The change 1 is not waiting for a decision.");
    assert_eq!(world.ask(eva, "/api/changes/99/approve", Some(json!({}))).await.error(), "There is no change 99.");
    assert_eq!(world.kit.bearer_as("GET", eva, "/api/changes/1/approve", None).await.error(), "There is no such address in the API.");

    // The changes by their status, and a version that is restored.
    assert_eq!(world.ask(eva, "/api/changes?status=proposed", None).await.text(), "[]");
    assert_eq!(world.ask(eva, "/api/changes?status=published", None).await.json().as_array().unwrap().len(), 1);
    assert_eq!(world.publish(eva, json!([write("a.md", "# A\n\nNothing.\n", Some(1))])).await.status, 200);
    let restored = world.ask(eva, "/api/revisions/1/restore", Some(json!({}))).await;
    assert_eq!((restored.status, restored.text().as_str()), (200, r#"{"id":3,"status":"published","merged":[]}"#));
    assert_eq!(world.ask(eva, "/api/changes/3", None).await.json()["message"], "Restore revision 1");
    assert_eq!(world.ask(eva, "/api/history?path=a", None).await.json().as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn gives_an_image_to_show_and_a_file_to_save() {
    let world = world().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let edits =
        json!([write("img/dot.png", png, None), write("data/Relatório 2026.csv", "ZGF5LHNhbGVzCg==", None), write("a.md", "a", None)]);
    assert_eq!(world.publish(owner, edits).await.status, 200);

    let image = world.ask(eva, "/raw/1", None).await;
    assert_eq!(image.status, 200);
    assert_eq!(&image.bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(image.header("content-type"), "image/png");
    assert_eq!(image.header("cache-control"), "private, max-age=31536000, immutable");
    assert_eq!(image.header("content-security-policy"), "default-src 'none'; sandbox");
    assert_eq!(image.header("x-content-type-options"), "nosniff");
    assert_eq!(image.header("content-disposition"), "");

    let file = world.ask(eva, "/raw/2", None).await;
    assert_eq!((file.status, file.bytes.as_slice()), (200, b"day,sales\n".as_slice()));
    assert_eq!(file.header("content-type"), "text/csv");
    assert_eq!(file.header("content-disposition"), "attachment; filename*=UTF-8''Relat%C3%B3rio%202026.csv");
    assert_eq!(file.header("content-security-policy"), "default-src 'none'; sandbox");
    assert_eq!(world.ask(eva, "/raw/3", None).await.status, 404);
}

#[tokio::test]
async fn shows_a_visitor_only_what_is_published_now() {
    let world = world().await;
    let owner = world.owner.as_str();
    world.publish(owner, json!([write("a.md", "one", None), write("gone.md", "x", None)])).await;
    world
        .publish(owner, json!([write("a.md", "two", Some(1)), json!({ "action": "delete", "path": "gone.md", "base_revision": 2 })]))
        .await;
    world.ask(owner, "/api/visitors", Some(json!({ "on": true }))).await;
    let visitor = view::of(&world.kit.state, Principal::visitor()).await.unwrap();
    assert_eq!(visitor.user().name, "Visitor");
    assert_eq!(visitor.hidden(), Vec::<String>::new());
    // The current version is read, and no version before it.
    assert_eq!(visitor.revision(3).await.unwrap()["content"], "two");
    let older = visitor.revision(1).await.unwrap_err();
    assert_eq!((older.status(), older.to_string()), (404, "There is no revision 1.".to_owned()));
    // What was deleted is there for a person, and not for a visitor.
    assert_eq!(world.document(owner, "gone.md").await.unwrap()["deleted"], true);
    assert_eq!(status(&world.document("", "gone.md").await), 404);
    assert_eq!(visitor.revision(4).await.unwrap_err().status(), 404);
    // Through the addresses: a visitor reads, and neither writes nor sees the changes.
    let nobody = |path: &'static str| world.kit.send("GET", path, &[], None);
    assert_eq!(nobody("/api/documents").await.json().as_array().unwrap().len(), 1);
    assert_eq!(nobody("/raw/1").await.status, 404);
    assert_eq!(nobody("/api/changes").await.status, 401);
    assert_eq!(nobody("/api/history?path=a.md").await.status, 401);
    assert_eq!(visitor.news(None).await.unwrap().len(), 2);
    assert!(!visitor.stories_checked() || compiler().is_some());
    assert_eq!(visitor.contents().await.unwrap().len(), 1);
    assert_eq!(visitor.related("two words", "x.md", None).await.unwrap().len(), 1);
    assert_eq!(visitor.related("two words", "a.md", None).await.unwrap().len(), 0);
    let refused =
        visitor.submit(lonely_wiki_server::wiki::Submit { message: "x".to_owned(), publish: true, edits: Vec::new() }).await.unwrap_err();
    assert_eq!(refused.to_string(), "This needs the role proposer; Visitor has the role reader.");
}

#[tokio::test]
async fn says_which_document_only_some_people_change() {
    let world = world().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    world.publish(owner, json!([write("rules/pay.md", "one", None)])).await;
    let rule = json!({ "folder": "rules", "readers": [], "mode": "write" });
    assert_eq!(world.ask(owner, "/api/closed", Some(rule)).await.status, 200);
    // Eva reads the folder, and a change of hers there is a proposal.
    let refused = world.publish(eva, json!([write("rules/pay.md", "two", Some(1))])).await;
    assert_eq!((refused.status, refused.error().as_str()), (403, "Only some people change `rules/pay.md`. Propose the change instead."));
    let proposal = json!({ "message": "x", "publish": false, "edits": [write("rules/pay.md", "two", Some(1))] });
    let id = world.ask(eva, "/api/changes", Some(proposal)).await.json()["id"].clone();
    let change = world.ask(eva, &format!("/api/changes/{id}"), None).await.json();
    assert_eq!(change["protected"], "rules/pay.md");
    assert_eq!(change.as_object().unwrap().keys().next_back().map(String::as_str), Some("protected"));
    assert_eq!(world.ask(owner, &format!("/api/changes/{id}"), None).await.json()["protected"], Value::Null);
    for decision in ["approve", "reject"] {
        let refused = world.ask(eva, &format!("/api/changes/{id}/{decision}"), Some(json!({}))).await;
        assert_eq!((refused.status, refused.error().as_str()), (403, "Only some people change `rules/pay.md`. One of them decides."));
    }
    let refused = world.ask(owner, &format!("/api/changes/{id}/reject"), Some(json!({ "note": "No" }))).await;
    assert_eq!((refused.status, refused.text().as_str()), (200, "{}"));
}

/// A test that the Node server had with the settings, and that needs only the documents.
#[tokio::test]
async fn a_template_is_an_ordinary_document_that_upkeep_does_not_ask_anyone_to_link() {
    let world = world().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    let edits = json!([
        write("Home.md", "# Home", None),
        write("Alone.md", "# Alone", None),
        write("Templates/Decision.md", "**{{title}}.** By {{author}} on {{date}}.", None),
        write("notes/templates/Old.md", "old", None),
    ]);
    assert_eq!(world.publish(owner, edits).await.status, 200);
    let paths = |answer: Value| answer.as_array().unwrap().iter().map(|one| one["path"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    assert!(paths(world.ask(eva, "/api/documents", None).await.json()).contains(&"Templates/Decision.md".to_owned()));
    assert_eq!(paths(world.ask(eva, "/api/search?q=author", None).await.json()), ["Templates/Decision.md"]);
    assert_eq!(paths(world.upkeep(eva).await["unlinked"].clone()), ["Alone.md", "Home.md", "notes/templates/Old.md"]);
}

#[tokio::test]
async fn restores_a_version_for_whoever_reads_it_and_for_nobody_else() {
    // The restore asks whether its reader reads the version without reading its content. It
    // refuses exactly the versions that `/api/revisions/{id}` refuses, with the same words.
    let world = world().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    let publish = async |edits: Value| assert_eq!(world.publish(owner, edits).await.status, 200);
    // Versions 1 and 2: a page that stays open. 3 and 4: one written in a folder that closes.
    // 5 and 6: one written in the open that moves into the closed folder. 7: a deletion.
    publish(json!([write("open.md", "# Open one", None)])).await;
    publish(json!([write("open.md", "# Open two", Some(world.revision("open.md").await))])).await;
    publish(json!([write("People/Pay.md", "# Pay SECRET one", None)])).await;
    publish(json!([write("People/Pay.md", "# Pay SECRET two", Some(world.revision("People/Pay.md").await))])).await;
    publish(json!([write("Plan.md", "# Plan SECRET one", None)])).await;
    publish(json!([moves("Plan.md", "People/Plan.md", world.revision("Plan.md").await)])).await;
    publish(json!([write("gone.md", "# Gone", None)])).await;
    publish(json!([{ "action": "delete", "path": "gone.md", "base_revision": world.revision("gone.md").await }])).await;
    assert_eq!(world.close("people", &[]).await.status, 200);
    let last: i32 = world.kit.db().one("select max(id) as last from revisions", &[]).await.unwrap().get("last");
    let mut refused = 0;
    for id in 1..=last + 1 {
        for (who, token) in [("Ana", owner), ("Eva", eva)] {
            let read = world.ask(token, &format!("/api/revisions/{id}"), None).await;
            let restored = world.ask(token, &format!("/api/revisions/{id}/restore"), Some(json!({}))).await;
            if read.status == 200 {
                // Published again, or nothing to change, or a deletion: never "there is none".
                assert!(matches!(restored.status, 200 | 400 | 409), "{who} restores {id}: {} {}", restored.status, restored.text());
            } else {
                assert_eq!((restored.status, restored.text()), (read.status, read.text()), "{who} restores {id}");
                assert_eq!(read.status, 404);
                refused += 1;
            }
            assert!(who == "Ana" || !names_the_secret(&restored.text()), "{who} restores {id}: {}", restored.text());
        }
    }
    // Eva was refused the two versions written in the closed folder and the two of the page
    // that moved into it. A version that the wiki does not have is refused to both.
    assert_eq!(refused, 4);
    for token in [owner, eva] {
        let none = world.ask(token, "/api/revisions/99999/restore", Some(json!({}))).await;
        assert_eq!((none.status, none.error().as_str()), (404, "There is no revision 99999."));
    }
    // Nothing of the closed folder was published again by who does not read it.
    let written: i64 = world
        .kit
        .db()
        .one(
            "select count(*) as written from revisions r join changes c on c.id = r.change_id where c.author_id = $1 and r.content like '%SECRET%'",
            &[&world.eva_id],
        )
        .await
        .unwrap()
        .get("written");
    assert_eq!(written, 0);
}
