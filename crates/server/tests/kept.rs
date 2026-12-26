//! What the server keeps in memory between two requests, and what makes it read again.
//!
//! Each thing that is kept has three tests here. One changes, in turn, everything that the
//! thing depends on, and reads the new answer in the next request. One asks as two people with
//! different rights, each after the other, and finds in no answer what is closed to who asks.
//! One has two servers on one database: the first writes and the second, which had kept the
//! old answer, gives the new one at once. `docs/server-in-rust.md` has the list of what is kept.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt as _;
use kit::{Answer, Kit};
use lonely_wiki_core::js::encode_uri_component;
use lonely_wiki_server::app::app;
use lonely_wiki_server::db::{Db, Queries};
use lonely_wiki_server::engine::{Engine, Limits};
use lonely_wiki_server::markdown::{Still, Target, draw_page};
use lonely_wiki_server::principals::{Kind, NewPrincipal, Role};
use lonely_wiki_server::state::AppState;
use lonely_wiki_server::wiki;
use serde_json::{Value, json};
use tower::ServiceExt as _;

/// A wiki with the owner "Ana", the editor "Eva", the proposer "Caio", the reader "Rui" and the
/// agent "spy", who reads. `""` is nobody: a visitor when the wiki is public.
struct World {
    kit: Kit,
    token: HashMap<&'static str, String>,
    id: HashMap<&'static str, i32>,
}

/// Another server on the database of a world: its own pool, its own state, and so its own
/// memory. It knows of a change only what the database says.
struct Other {
    app: Router,
    state: AppState,
}

static FOLDERS: AtomicU32 = AtomicU32::new(0);

async fn world() -> World {
    // The page of the screens, so that the wiki answers a visitor without scripts.
    let web = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "kept-web-{}-{}",
        std::process::id(),
        FOLDERS.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&web).unwrap();
    std::fs::copy(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/web/index.html"), web.join("index.html")).unwrap();
    let kit = Kit::with(move |config| config.web = web).await;
    let (mut token, mut id) = (HashMap::new(), HashMap::new());
    for (name, kind, role) in [
        ("Ana", Kind::Person, Role::Owner),
        ("Eva", Kind::Person, Role::Editor),
        ("Caio", Kind::Person, Role::Proposer),
        ("Rui", Kind::Person, Role::Reader),
        ("spy", Kind::Agent, Role::Reader),
        ("aid", Kind::Agent, Role::Reader),
    ] {
        let made = kit
            .principals()
            .create(&NewPrincipal { name: name.to_owned(), kind, role, publish_under: Vec::new(), email: None })
            .await
            .unwrap();
        token.insert(name, made.token);
        id.insert(name, made.principal.id);
    }
    token.insert("", String::new());
    World { kit, token, id }
}

fn write(path: &str, content: &str) -> Value {
    json!({ "action": "write", "path": path, "content": content })
}

fn at(path: &str) -> String {
    format!("/api/document?path={}", encode_uri_component(path))
}

/// One request to an application, with a token: what `Kit::bearer` sends.
async fn send(app: &Router, token: &str, path: &str, body: Option<Value>, method: &str) -> Answer {
    let mut request = Request::builder().method(method).uri(path).header("host", "wiki.test");
    request = request.header("content-type", "application/json").header("accept", "application/json, text/event-stream");
    if !token.is_empty() {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let request = request.body(body.map_or_else(Body::empty, |body| Body::from(body.to_string()))).unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = body.collect().await.unwrap().to_bytes().to_vec();
    Answer { status: parts.status.as_u16(), headers: parts.headers, bytes }
}

impl World {
    async fn get(&self, who: &str, path: &str) -> Answer {
        send(&self.kit.app, &self.token[who], path, None, "GET").await
    }

    async fn post(&self, who: &str, path: &str, body: Value) -> Answer {
        let answer = send(&self.kit.app, &self.token[who], path, Some(body), "POST").await;
        assert_eq!(answer.status, 200, "{path}: {}", answer.text());
        answer
    }

    async fn publish(&self, who: &str, edits: Value) -> Answer {
        self.post(who, "/api/changes", json!({ "message": "x", "publish": true, "edits": edits })).await
    }

    async fn close(&self, folder: &str, readers: &[&str]) {
        let readers: Vec<i32> = readers.iter().map(|name| self.id[name]).collect();
        self.post("Ana", "/api/closed", json!({ "folder": folder, "readers": readers, "mode": "read" })).await;
    }

    /// Takes away the rule that closes a folder.
    async fn open(&self, folder: &str) {
        let rule: i32 =
            self.kit.db().one("select id from closed_folders where folder_key = $1", &[&format!("{folder}/")]).await.unwrap().get("id");
        let answer = send(&self.kit.app, &self.token["Ana"], &format!("/api/closed/{rule}"), None, "DELETE").await;
        assert_eq!(answer.status, 200, "{}", answer.text());
    }

    /// Takes away the rule that closes one document.
    async fn open_page(&self, path: &str) {
        let rule: i32 = self
            .kit
            .db()
            .one("select f.id from closed_folders f join documents d on d.id = f.document_id where d.path = $1", &[&path])
            .await
            .unwrap()
            .get("id");
        let answer = send(&self.kit.app, &self.token["Ana"], &format!("/api/closed/{rule}"), None, "DELETE").await;
        assert_eq!(answer.status, 200, "{}", answer.text());
    }

    /// The page of a document as someone reads it.
    async fn page(&self, who: &str, path: &str) -> Value {
        let answer = self.get(who, &at(path)).await;
        assert_eq!(answer.status, 200, "{who} {path}: {}", answer.text());
        answer.json()
    }

    /// The number of the version that a document is at.
    async fn revision(&self, path: &str) -> Value {
        self.page("Ana", path).await["revision"].clone()
    }

    /// A second server on the same database.
    async fn other(&self) -> Other {
        let name: String = self.kit.db().one("select current_database() as name", &[]).await.unwrap().get("name");
        let mut config: tokio_postgres::Config = std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
        config.dbname(&name);
        let state = AppState::new(self.kit.state.config().clone(), Db::of(config, 3, self.kit.state.config().statement_timeout).unwrap());
        Other { app: app(state.clone()).unwrap(), state }
    }

    /// A wiki with an open page that names three others: one in `staff/`, one open, and one
    /// that nobody wrote.
    async fn with_pages(self) -> Self {
        self.publish(
            "Ana",
            json!([
                write("Home.md", "# Home\n\nSee [[Pay]], [[Notes]] and [[Later]].\n"),
                write("Notes.md", "# Notes\n\nBack to [[Home]].\n"),
                write("staff/Pay.md", "# Pay\n\nSECRET words. Back to [[Home]].\n"),
            ]),
        )
        .await;
        self
    }
}

impl Other {
    async fn get(&self, token: &str, path: &str) -> Answer {
        send(&self.app, token, path, None, "GET").await
    }

    async fn post(&self, token: &str, path: &str, body: Value) -> Answer {
        let answer = send(&self.app, token, path, Some(body), "POST").await;
        assert_eq!(answer.status, 200, "{path}: {}", answer.text());
        answer
    }

    async fn page(&self, token: &str, path: &str) -> Value {
        let answer = self.get(token, &at(path)).await;
        assert_eq!(answer.status, 200, "{path}: {}", answer.text());
        answer.json()
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        // So that the database of the test can be dropped.
        self.state.db().close();
    }
}

/// What a tool answers an agent over `/mcp`: the text of its result.
async fn tool(app: &Router, token: &str, name: &str, arguments: Value) -> String {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": arguments } });
    let answer = send(app, token, "/mcp", Some(body), "POST").await;
    assert_eq!(answer.status, 200, "{name}: {}", answer.text());
    let result = &answer.json()["result"];
    assert_ne!(result["isError"], true, "{name}: {result}");
    result["content"][0]["text"].as_str().unwrap().to_owned()
}

/// The paths of the nodes of a graph, and its links as paths, each in the order of the answer.
fn graph_of(graph: &Value) -> (Vec<String>, Vec<(String, String)>) {
    let nodes = graph["nodes"].as_array().unwrap();
    let path = |id: &Value| {
        nodes
            .iter()
            .find(|node| node["id"] == *id)
            .map_or_else(|| format!("no node {id}"), |node| node["path"].as_str().unwrap().to_owned())
    };
    (
        nodes.iter().map(|node| node["path"].as_str().unwrap().to_owned()).collect(),
        graph["edges"].as_array().unwrap().iter().map(|edge| (path(&edge["from"]), path(&edge["to"]))).collect(),
    )
}

/// The link of a page to a target, as its list of links says it: the path, or nothing.
fn link<'v>(page: &'v Value, target: &str) -> &'v Value {
    page["links"].as_array().unwrap().iter().find(|one| one["target"] == target).map_or(&Value::Null, |one| &one["path"])
}

fn html(page: &Value) -> &str {
    page["html"].as_str().unwrap()
}

fn names_the_secret(text: &str) -> bool {
    text.contains("SECRET") || text.contains("staff/") || text.contains("\"title\":\"Pay\"")
}

// The documents that links find: the catalog of the wiki and the sight of a reader.

#[tokio::test]
async fn the_state_of_the_documents_changes_with_every_change_to_one() {
    let world = world().await.with_pages().await;
    let wiki = wiki::of(&world.kit.state);
    let mut seen = vec![wiki.stamp().await.unwrap()];
    let mut changed = async |what: &str| {
        let now = wiki.stamp().await.unwrap();
        assert!(!seen.contains(&now), "{what} gives a state that was not seen before");
        seen.push(now);
    };
    world.publish("Ana", json!([write("New.md", "# New\n")])).await;
    changed("a new document").await;
    let base = world.revision("New.md").await;
    world.publish("Ana", json!([{ "action": "write", "path": "New.md", "content": "# Newer\n", "base_revision": base }])).await;
    changed("a new version").await;
    let base = world.revision("New.md").await;
    world.publish("Ana", json!([{ "action": "write", "path": "New.md", "new_path": "Moved.md", "base_revision": base }])).await;
    changed("a move").await;
    let base = world.revision("Moved.md").await;
    world.publish("Ana", json!([{ "action": "delete", "path": "Moved.md", "base_revision": base }])).await;
    changed("a deletion").await;
    // A proposal changes no document until it is approved.
    let before = wiki.stamp().await.unwrap();
    let proposed =
        world.post("Caio", "/api/changes", json!({ "message": "x", "publish": false, "edits": [write("Asked.md", "# Asked\n")] })).await;
    assert_eq!(wiki.stamp().await.unwrap(), before);
    world.post("Eva", &format!("/api/changes/{}/approve", proposed.json()["id"]), json!({})).await;
    changed("an approval").await;
    // Reading changes nothing.
    let before = wiki.stamp().await.unwrap();
    world.page("Rui", "Home.md").await;
    world.get("Rui", "/api/documents").await;
    assert_eq!(wiki.stamp().await.unwrap(), before);
}

#[tokio::test]
async fn a_link_finds_a_document_as_soon_as_it_is_written_moved_renamed_or_deleted() {
    let world = world().await.with_pages().await;
    // Read twice, so that the second answer is the one that was kept.
    for _ in 0..2 {
        let home = world.page("Eva", "Home.md").await;
        assert_eq!((link(&home, "Notes"), link(&home, "Later")), (&json!("Notes.md"), &Value::Null));
        assert!(html(&home).contains(r#"<a href="/w/Notes.md" data-kind="page">Notes</a>"#), "{}", html(&home));
        assert!(html(&home).contains(r#"<a class="missing" href="/new?path=Later""#), "{}", html(&home));
    }
    // A document that nobody had written.
    world.publish("Eva", json!([write("Later.md", "# Later\n")])).await;
    let home = world.page("Eva", "Home.md").await;
    assert_eq!(link(&home, "Later"), &json!("Later.md"));
    assert!(html(&home).contains(r#"<a href="/w/Later.md" data-kind="page">Later</a>"#), "{}", html(&home));
    // A document that moved: its former path and its name still find it, where it is now.
    let base = world.revision("Notes.md").await;
    world.publish("Eva", json!([{ "action": "write", "path": "Notes.md", "new_path": "kept/Notes.md", "base_revision": base }])).await;
    let home = world.page("Eva", "Home.md").await;
    assert_eq!(link(&home, "Notes"), &json!("kept/Notes.md"));
    assert!(html(&home).contains(r#"<a href="/w/kept/Notes.md" data-kind="page">Notes</a>"#), "{}", html(&home));
    // A second document with the same name: the name alone finds neither, the former path does.
    world.publish("Eva", json!([write("other/Later.md", "# Later\n")])).await;
    let home = world.page("Eva", "Home.md").await;
    assert_eq!(link(&home, "Later"), &json!("Later.md"), "the path at the root is asked before the name");
    // A document that was deleted.
    let base = world.revision("Later.md").await;
    world.publish("Eva", json!([{ "action": "delete", "path": "Later.md", "base_revision": base }])).await;
    let home = world.page("Eva", "Home.md").await;
    assert_eq!(link(&home, "Later"), &json!("other/Later.md"), "the name is of one document again");
    let base = world.revision("other/Later.md").await;
    world.publish("Eva", json!([{ "action": "delete", "path": "other/Later.md", "base_revision": base }])).await;
    let home = world.page("Eva", "Home.md").await;
    assert_eq!(link(&home, "Later"), &Value::Null);
    assert!(html(&home).contains(r#"<a class="missing" href="/new?path=Later""#), "{}", html(&home));
}

#[tokio::test]
async fn a_link_to_a_closed_folder_is_kept_apart_for_who_reads_it_and_who_does_not() {
    let world = world().await.with_pages().await;
    world.post("Ana", "/api/visitors", json!({ "on": true })).await;
    let reads = |page: &Value| {
        assert_eq!(link(page, "Pay"), &json!("staff/Pay.md"));
        assert!(html(page).contains(r#"<a href="/w/staff/Pay.md" data-kind="page">Pay</a>"#), "{}", html(page));
    };
    let does_not = |who: &str, page: &Value| {
        assert_eq!(link(page, "Pay"), &Value::Null, "{who}");
        assert!(html(page).contains(r#"<a class="missing" href="/new?path=Pay""#), "{who}: {}", html(page));
        assert!(!names_the_secret(&page.to_string()), "{who}: {page}");
    };
    // Nothing is closed yet: everyone finds the page, and all share what was kept.
    for who in ["Ana", "Rui", "spy", "", "Ana", "Rui"] {
        reads(&world.page(who, "Home.md").await);
    }
    // The folder closes. No document changed, and what was kept for all is no longer asked for.
    world.close("staff", &["Eva"]).await;
    for _ in 0..3 {
        // Each after the other, so that what one was given is there when the next one asks.
        for who in ["Ana", "Rui", "Eva", "spy", "", "Caio"] {
            let page = world.page(who, "Home.md").await;
            if matches!(who, "Ana" | "Eva") { reads(&page) } else { does_not(who, &page) }
        }
    }
    // One reader more, and one fewer.
    world.close("staff", &["Rui"]).await;
    for who in ["Eva", "Rui", "Ana", "spy", "Rui", "Eva"] {
        let page = world.page(who, "Home.md").await;
        if matches!(who, "Ana" | "Rui") { reads(&page) } else { does_not(who, &page) }
    }
    // A second closed folder, for other people: who reads one and not the other finds one link.
    world.publish("Ana", json!([write("board/Plan.md", "# Plan\n"), write("Both.md", "# Both\n\n[[Pay]] and [[Plan]].\n")])).await;
    world.close("board", &["Eva"]).await;
    for who in ["Rui", "Eva", "spy", "Ana", "Eva", "Rui"] {
        let both = world.page(who, "Both.md").await;
        let (pay, plan) = (link(&both, "Pay").is_string(), link(&both, "Plan").is_string());
        let expected = match who {
            "Ana" => (true, true),
            "Rui" => (true, false),
            "Eva" => (false, true),
            _ => (false, false),
        };
        assert_eq!((pay, plan), expected, "{who}: {both}");
        assert_eq!(html(&both).contains("/w/staff/Pay.md"), expected.0, "{who}");
        assert_eq!(html(&both).contains("/w/board/Plan.md"), expected.1, "{who}");
    }
    // The folder opens again.
    world.open("staff").await;
    for who in ["spy", "Rui", ""] {
        reads(&world.page(who, "Home.md").await);
    }
}

#[tokio::test]
async fn a_second_server_finds_at_once_what_the_first_one_wrote() {
    let world = world().await.with_pages().await;
    let other = world.other().await;
    let (eva, rui) = (world.token["Eva"].clone(), world.token["Rui"].clone());
    // Both servers have read the page, and each keeps what it found.
    for _ in 0..2 {
        assert_eq!(link(&other.page(&rui, "Home.md").await, "Later"), &Value::Null);
        assert_eq!(link(&world.page("Rui", "Home.md").await, "Later"), &Value::Null);
    }
    // The first server writes, and the second reads: no time passes and nothing is told.
    world.publish("Eva", json!([write("Later.md", "# Later\n")])).await;
    let home = other.page(&rui, "Home.md").await;
    assert_eq!(link(&home, "Later"), &json!("Later.md"));
    assert!(html(&home).contains(r#"<a href="/w/Later.md" data-kind="page">Later</a>"#), "{}", html(&home));
    // The second writes, and the first reads.
    let base = other.page(&eva, "Notes.md").await["revision"].clone();
    other
        .post(
            &eva,
            "/api/changes",
            json!({ "message": "x", "publish": true, "edits": [{ "action": "write", "path": "Notes.md", "new_path": "kept/Notes.md", "base_revision": base }] }),
        )
        .await;
    let home = world.page("Rui", "Home.md").await;
    assert_eq!(link(&home, "Notes"), &json!("kept/Notes.md"));
    assert!(html(&home).contains(r#"<a href="/w/kept/Notes.md" data-kind="page">Notes</a>"#), "{}", html(&home));
    // A folder that the first server closes is closed in the second at once.
    assert_eq!(link(&other.page(&rui, "Home.md").await, "Pay"), &json!("staff/Pay.md"));
    world.close("staff", &[]).await;
    let home = other.page(&rui, "Home.md").await;
    assert_eq!(link(&home, "Pay"), &Value::Null);
    assert!(!names_the_secret(&home.to_string()), "{home}");
    assert_eq!(other.get(&rui, &at("staff/Pay.md")).await.status, 404);
    // And a deletion by the first is seen by the second, many times over while both are asked.
    world.publish("Eva", json!([write("Index.md", "# Index\n\n[[Round 0]] [[Round 1]] [[Round 2]] [[Round 3]] [[Round 4]]\n")])).await;
    for round in 0..5 {
        let (path, name) = (format!("Round {round}.md"), format!("Round {round}"));
        world.publish("Eva", json!([write(&path, "# Round\n")])).await;
        let index = other.page(&rui, "Index.md").await;
        assert_eq!(link(&index, &name), &json!(path), "round {round}");
        assert!(html(&index).contains(&format!(r#"<a href="/w/Round%20{round}.md""#)), "round {round}: {}", html(&index));
        let base = other.page(&eva, &path).await["revision"].clone();
        other
            .post(
                &eva,
                "/api/changes",
                json!({ "message": "x", "publish": true, "edits": [{ "action": "delete", "path": path, "base_revision": base }] }),
            )
            .await;
        let index = world.page("Rui", "Index.md").await;
        assert_eq!(link(&index, &name), &Value::Null, "round {round}");
        assert!(
            html(&index).contains(&format!(r#"<a class="missing" href="/new?path=Round%20{round}""#)),
            "round {round}: {}",
            html(&index)
        );
    }
}

#[tokio::test]
async fn a_change_that_no_server_made_is_seen_when_it_adds_a_version() {
    // A mirror or a tool that publishes through a server is covered by the tests above. This
    // one writes the rows itself, as a restored copy of the database would bring them.
    let world = world().await.with_pages().await;
    let missing = r#"<a class="missing" href="/new?path=Later""#;
    assert!(html(&world.page("Rui", "Home.md").await).contains(missing));
    let db = world.kit.db();
    let change: i32 = db
        .one("insert into changes (status, author_id, message) values ('published', $1, 'by hand') returning id", &[&world.id["Ana"]])
        .await
        .unwrap()
        .get("id");
    let document: i32 = db
        .one("insert into documents (path, path_key, kind, title, deleted) values ('Later.md', 'later.md', 'page', 'Later', false) returning id", &[])
        .await
        .unwrap()
        .get("id");
    let revision: i32 = db
        .one(
            "insert into revisions (document_id, change_id, action, path, kind, title, content) values ($1, $2, 'write', 'Later.md', 'page', 'Later', '# Later') returning id",
            &[&document, &change],
        )
        .await
        .unwrap()
        .get("id");
    db.execute("update documents set current_revision_id = $2 where id = $1", &[&document, &revision]).await.unwrap();
    // The page is drawn with the document that the rows brought.
    let home = world.page("Rui", "Home.md").await;
    assert!(html(&home).contains(r#"<a href="/w/Later.md" data-kind="page">Later</a>"#), "{}", html(&home));
}

// The pages that were drawn.

/// A document that a link finds, for a drawing that a test asks for itself.
fn target(path: &str, title: &str, revision: i32) -> Option<Target> {
    Some(Target { path: path.to_owned(), kind: lonely_wiki_core::Kind::Page, title: title.to_owned(), revision })
}

#[tokio::test]
async fn a_drawing_is_given_again_only_while_every_link_finds_the_same_document() {
    let engine = Engine::shared();
    // A text of this test only: the store of the drawings is one for the whole program.
    let text = "# Kept drawing 7f3a\n\nSee [[Notes]] and [[Later]], and ![[Chart]].\n";
    let notes = |target_asked: &str| if target_asked == "Notes" { target("Notes.md", "Notes", 3) } else { None };
    let first = draw_page(&engine, text, &notes, None, None).await;
    assert!(first.page().html.contains(r#"<a href="/w/Notes.md" data-kind="page">Notes</a>"#), "{}", first.page().html);
    // The same answers, from another closure: the same drawing, not one that is equal to it.
    let again =
        draw_page(&engine, text, &|asked: &str| if asked == "Notes" { target("Notes.md", "Notes", 3) } else { None }, None, None).await;
    assert!(Arc::ptr_eq(&first, &again));
    assert_eq!(first.text(), "Kept drawing 7f3a See Notes and Later, and Chart.");
    // Each thing that a link finds, changed alone, is another drawing: where the document is,
    // its title, its version, its kind, and whether it is there at all.
    let moved =
        draw_page(&engine, text, &|asked: &str| if asked == "Notes" { target("kept/Notes.md", "Notes", 3) } else { None }, None, None)
            .await;
    assert!(!Arc::ptr_eq(&first, &moved) && moved.page().html.contains(r#"href="/w/kept/Notes.md""#));
    let renamed =
        draw_page(&engine, text, &|asked: &str| if asked == "Notes" { target("Notes.md", "Minutes", 3) } else { None }, None, None).await;
    assert!(renamed.page().html.contains(r#"data-kind="page">Minutes</a>"#) && renamed.text().contains("See Minutes and"));
    let embedded = |asked: &str| match asked {
        "Notes" => target("Notes.md", "Notes", 3),
        "Chart" => target("Chart.md", "Chart", 8),
        _ => None,
    };
    let with_chart = draw_page(&engine, text, &embedded, None, None).await;
    assert!(with_chart.page().html.contains(r#"data-revision="8""#), "{}", with_chart.page().html);
    let newer = |asked: &str| match asked {
        "Notes" => target("Notes.md", "Notes", 3),
        "Chart" => target("Chart.md", "Chart", 9),
        _ => None,
    };
    let with_newer = draw_page(&engine, text, &newer, None, None).await;
    assert!(with_newer.page().html.contains(r#"data-revision="9""#) && !Arc::ptr_eq(&with_chart, &with_newer));
    let image = |asked: &str| match asked {
        "Notes" => target("Notes.md", "Notes", 3),
        "Chart" => {
            Some(Target { path: "Chart.png".to_owned(), kind: lonely_wiki_core::Kind::Image, title: "Chart".to_owned(), revision: 9 })
        }
        _ => None,
    };
    assert!(draw_page(&engine, text, &image, None, None).await.page().html.contains(r#"data-kind="image""#));
    let nothing = draw_page(&engine, text, &|_: &str| None, None, None).await;
    assert!(!nothing.page().html.contains("/w/Notes.md") && nothing.page().html.contains(r#"href="/new?path=Notes""#));
    // Four drawings of one text are kept, so the first ones left, and the last ones are there.
    assert!(Arc::ptr_eq(&nothing, &draw_page(&engine, text, &|_: &str| None, None, None).await));
    assert!(Arc::ptr_eq(&with_newer, &draw_page(&engine, text, &newer, None, None).await));
    assert!(!Arc::ptr_eq(&first, &draw_page(&engine, text, &notes, None, None).await));

    // The text, its name on the screen and the words of a page without scripts are each
    // another drawing too.
    let other_text = draw_page(&engine, &format!("{text}\nMore.\n"), &notes, None, None).await;
    assert!(other_text.page().html.ends_with("<p>More.</p>\n"));
    let noted = "# Kept note 7f3a\n\nA note[^1].\n\n[^1]: Here.\n";
    let (plain, named) = (draw_page(&engine, noted, &notes, None, None).await, draw_page(&engine, noted, &notes, Some("c5"), None).await);
    assert!(plain.page().html.contains(r##"href="#fn1""##) && named.page().html.contains(r##"href="#fn-c5-1""##), "{}", named.page().html);
    assert!(draw_page(&engine, noted, &notes, Some("c6"), None).await.page().html.contains(r##"href="#fn-c6-1""##));
    let english = |_: lonely_wiki_core::Kind| "Diagram".to_owned();
    let portuguese = |_: lonely_wiki_core::Kind| "Diagrama".to_owned();
    let chart = |asked: &str| {
        (asked == "Chart").then(|| Target {
            path: "Chart.mmd".to_owned(),
            kind: lonely_wiki_core::Kind::Mermaid,
            title: "Chart".to_owned(),
            revision: 2,
        })
    };
    let still = "# Kept still 7f3a\n\n![[Chart]]\n";
    let one = draw_page(&engine, still, &chart, None, Some(Still { kind_name: &english, download: "Download" })).await;
    let two = draw_page(&engine, still, &chart, None, Some(Still { kind_name: &portuguese, download: "Download" })).await;
    let three = draw_page(&engine, still, &chart, None, Some(Still { kind_name: &english, download: "Baixar" })).await;
    let four = draw_page(&engine, still, &chart, None, None).await;
    assert!(one.page().html.contains("Diagram") && !one.page().html.contains("Diagrama"), "{}", one.page().html);
    assert!(two.page().html.contains("Diagrama"), "{}", two.page().html);
    assert!(!Arc::ptr_eq(&one, &three) && !Arc::ptr_eq(&one, &four) && four.page().html.contains(r#"data-path="Chart.mmd""#));
    assert!(Arc::ptr_eq(&one, &draw_page(&engine, still, &chart, None, Some(Still { kind_name: &english, download: "Download" })).await));
}

#[tokio::test]
async fn a_page_that_the_interpreter_did_not_finish_is_not_kept() {
    // An engine whose libraries do not even load in the memory they are given: every block of
    // code and every formula comes back as after a limit.
    let mut limits = Limits { again: Duration::from_secs(60), ..Limits::default() };
    limits.formulas.memory = 300 * 1024;
    limits.code.memory = 300 * 1024;
    let starved = Engine::with_limits(limits);
    let whole = Engine::shared();
    let none = |_: &str| None;
    let formula = "# Kept formula 7f3a\n\nThe area is $a^2$.\n\n$$\nb^2\n$$\n";
    let code = "# Kept code 7f3a\n\n```js\nlet a = 1;\n```\n";
    let plain = "# Kept plain 7f3a\n\nWords, and a block that names no language:\n\n```\nlet a = 1;\n```\n";

    let stopped = draw_page(&starved, formula, &none, None, None).await;
    assert!(stopped.page().html.contains(r#"title="This formula is too large to draw.""#), "{}", stopped.page().html);
    assert!(!Arc::ptr_eq(&stopped, &draw_page(&starved, formula, &none, None, None).await), "a formula that was not drawn is asked again");
    let drawn = draw_page(&whole, formula, &none, None, None).await;
    assert!(drawn.page().html.contains(r#"<span class="katex">"#) && !drawn.page().html.contains("too large"), "{}", drawn.page().html);
    assert!(Arc::ptr_eq(&drawn, &draw_page(&whole, formula, &none, None, None).await));

    let stopped = draw_page(&starved, code, &none, None, None).await;
    assert!(!stopped.page().html.contains("hljs-keyword"), "{}", stopped.page().html);
    assert!(
        !Arc::ptr_eq(&stopped, &draw_page(&starved, code, &none, None, None).await),
        "a block that came back without colors is asked again"
    );
    let drawn = draw_page(&whole, code, &none, None, None).await;
    assert!(drawn.page().html.contains("hljs-keyword"), "{}", drawn.page().html);
    assert!(Arc::ptr_eq(&drawn, &draw_page(&whole, code, &none, None, None).await));

    // A page that asks the interpreter nothing is kept whatever the engine.
    let kept = draw_page(&starved, plain, &none, None, None).await;
    assert!(Arc::ptr_eq(&kept, &draw_page(&whole, plain, &none, None, None).await));
}

#[tokio::test]
async fn the_same_text_in_two_folders_is_drawn_for_each() {
    let world = world().await;
    let index = "# Index\n\nSee [[Notes]].\n";
    world
        .publish(
            "Ana",
            json!([
                write("a/Index.md", index),
                write("b/Index.md", index),
                write("a/Notes.md", "# Notes of A\n"),
                write("b/Notes.md", "# Notes of B\n")
            ]),
        )
        .await;
    for _ in 0..3 {
        for folder in ["a", "b"] {
            let page = world.page("Rui", &format!("{folder}/Index.md")).await;
            let expected = format!(r#"<a href="/w/{folder}/Notes.md" data-kind="page">Notes of {}</a>"#, folder.to_uppercase());
            assert!(html(&page).contains(&expected), "{folder}: {}", html(&page));
        }
    }
    // The page that is named gets a new title: the page that names it did not change, and is drawn again.
    let base = world.revision("a/Notes.md").await;
    world.publish("Ana", json!([{ "action": "write", "path": "a/Notes.md", "content": "# Minutes of A\n", "base_revision": base }])).await;
    assert!(html(&world.page("Rui", "a/Index.md").await).contains(r#"data-kind="page">Minutes of A</a>"#));
    assert!(html(&world.page("Rui", "b/Index.md").await).contains(r#"data-kind="page">Notes of B</a>"#));
}

#[tokio::test]
async fn a_page_a_comment_and_a_text_drawn_for_one_reader_are_not_given_to_another() {
    let world = world().await;
    world
        .publish(
            "Ana",
            json!([
                write("Home.md", "# Home\n\nSee [[Pay]], [[Notes]] and [[Later]].\n"),
                write("Notes.md", "# Notes\n"),
                write("staff/Pay.md", "# Payroll SECRET\n\nBack to [[Home]].\n"),
            ]),
        )
        .await;
    world.close("staff", &["Eva"]).await;
    world.post("Ana", "/api/visitors", json!({ "on": true })).await;
    world.post("Eva", "/api/comments", json!({ "path": "Home.md", "text": "Compare with [[Pay]] and [[Notes]]." })).await;
    let comments = "/api/comments?path=Home.md";
    let secret = |text: &str| text.contains("SECRET") || text.contains("staff/");
    for round in 0..3 {
        // Who reads the folder first, then who does not, so that what was drawn for the first
        // is kept when the second asks. Then the other way around.
        let order: [&str; 6] =
            if round % 2 == 0 { ["Ana", "Rui", "Eva", "spy", "", "Caio"] } else { ["", "spy", "Ana", "Caio", "Eva", "Rui"] };
        for who in order {
            let reads = matches!(who, "Ana" | "Eva");
            let page = world.page(who, "Home.md").await;
            assert_eq!(secret(&page.to_string()), reads, "{who}: {page}");
            assert_eq!(html(&page).contains(r#"<a href="/w/staff/Pay.md" data-kind="page">Payroll SECRET</a>"#), reads, "{who}");
            assert_eq!(html(&page).contains(r#"<a class="missing" href="/new?path=Pay""#), !reads, "{who}");
            // The conversations are for who signed in.
            let list = world.get(who, comments).await;
            if who.is_empty() {
                assert_eq!(list.status, 401);
                continue;
            }
            assert_eq!(list.status, 200, "{who}");
            assert_eq!(secret(&list.text()), reads, "{who}: {}", list.text());
            assert!(list.text().contains(r#"data-kind=\"page\">Notes</a>"#), "{who}: {}", list.text());
        }
        // The page without scripts, which only a visitor is given.
        let still = world.get("", "/w/Home.md").await;
        assert_eq!(still.status, 200);
        assert!(!secret(&still.text()) && still.text().contains(r#"<a class="missing">Pay</a>"#), "{}", still.text());
        assert!(still.text().contains(r#"<a href="/w/Notes.md" data-kind="page">Notes</a>"#), "{}", still.text());
    }
    // The text of the page, where a highlight finds its words: each reader has their own, so
    // words that only one of them reads are found only for that one.
    let mark = |who: &'static str, quote: &'static str| {
        let world = &world;
        async move {
            send(&world.kit.app, &world.token[who], "/api/highlights", Some(json!({ "path": "Home.md", "quote": quote })), "POST").await
        }
    };
    for _ in 0..2 {
        let (hers, his) = (mark("Eva", "See Payroll SECRET, Notes").await, mark("Rui", "See Payroll SECRET, Notes").await);
        assert_eq!((hers.status, his.status), (200, 400), "{} {}", hers.text(), his.text());
        assert!(!secret(&his.text()), "{}", his.text());
        let (hers, his) = (mark("Eva", "See Pay, Notes").await, mark("Rui", "See Pay, Notes").await);
        assert_eq!((hers.status, his.status), (400, 200), "{} {}", hers.text(), his.text());
    }
    // The folder opens to the reader: the next answer is the one of who reads it.
    world.close("staff", &["Eva", "Rui"]).await;
    assert!(html(&world.page("Rui", "Home.md").await).contains("Payroll SECRET"));
    assert!(world.get("Rui", comments).await.text().contains("Payroll SECRET"));
    assert_eq!(mark("Rui", "Payroll SECRET, Notes and").await.status, 200);
    assert!(!secret(&world.page("spy", "Home.md").await.to_string()));
}

// The graph.

#[tokio::test]
async fn the_graph_is_the_one_of_the_database_for_each_reader_after_each_change() {
    let world = world().await.with_pages().await;
    let other = world.other().await;
    world.close("staff", &["Eva", "aid"]).await;
    // What the graph is without anything kept: the statements of the wiki, and what the view
    // took out of them before the graph was kept.
    let expected = async |who: &str| {
        let whole = serde_json::to_value(wiki::of(&world.kit.state).graph().await.unwrap()).unwrap();
        let reads = matches!(who, "Ana" | "Eva" | "aid");
        let seen = |path: &str| reads || !path.starts_with("staff/");
        let nodes: Vec<Value> =
            whole["nodes"].as_array().unwrap().iter().filter(|node| seen(node["path"].as_str().unwrap())).cloned().collect();
        let has = |id: &Value| nodes.iter().any(|node| node["id"] == *id);
        let edges: Vec<Value> =
            whole["edges"].as_array().unwrap().iter().filter(|edge| has(&edge["from"]) && has(&edge["to"])).cloned().collect();
        json!({ "nodes": nodes, "edges": edges })
    };
    let check = async |what: &str| {
        // Each reader after the other, on both servers, twice: the second time from what was kept.
        for _ in 0..2 {
            for who in ["Ana", "Rui", "Eva", "spy", "Caio"] {
                let wanted = expected(who).await;
                for (server, answer) in
                    [("first", world.get(who, "/api/graph").await), ("second", other.get(&world.token[who], "/api/graph").await)]
                {
                    assert_eq!(answer.status, 200);
                    assert_eq!(answer.json(), wanted, "{what}: {who} on the {server} server");
                    // The same bytes, so the links are in the order of the database.
                    assert_eq!(answer.text(), wanted.to_string(), "{what}: {who} on the {server} server");
                    assert_eq!(names_the_secret(&answer.text()), matches!(who, "Ana" | "Eva"), "{what}: {who}");
                }
            }
        }
    };
    check("at the start").await;
    let (nodes, edges) = graph_of(&world.get("Rui", "/api/graph").await.json());
    assert_eq!(nodes, ["Home.md", "Notes.md"]);
    assert_eq!(edges.len(), 2);
    assert!(
        edges.contains(&("Home.md".to_owned(), "Notes.md".to_owned())) && edges.contains(&("Notes.md".to_owned(), "Home.md".to_owned()))
    );
    assert_eq!(graph_of(&world.get("Ana", "/api/graph").await.json()).1.len(), 4);

    world.publish("Eva", json!([write("Later.md", "# Later\n\nAfter [[Notes]] and [[Pay]].\n")])).await;
    check("a new document with links").await;
    assert!(
        graph_of(&other.get(&world.token["Rui"], "/api/graph").await.json()).1.contains(&("Later.md".to_owned(), "Notes.md".to_owned()))
    );

    let base = other.page(&world.token["Eva"], "Notes.md").await["revision"].clone();
    other
        .post(
            &world.token["Eva"],
            "/api/changes",
            json!({ "message": "x", "publish": true, "edits": [{ "action": "write", "path": "Notes.md", "new_path": "kept/Minutes.md", "base_revision": base }] }),
        )
        .await;
    check("a move, written by the second server").await;
    assert!(graph_of(&world.get("Rui", "/api/graph").await.json()).0.contains(&"kept/Minutes.md".to_owned()));

    let base = world.revision("Home.md").await;
    world.publish("Eva", json!([{ "action": "delete", "path": "Home.md", "base_revision": base }])).await;
    check("a deletion").await;
    assert!(!graph_of(&other.get(&world.token["Ana"], "/api/graph").await.json()).0.contains(&"Home.md".to_owned()));

    // No document changes, and the graph of a reader does: the folder opens to one more.
    world.close("staff", &["Eva", "aid", "Rui"]).await;
    assert!(graph_of(&world.get("Rui", "/api/graph").await.json()).0.contains(&"staff/Pay.md".to_owned()));
    assert!(graph_of(&other.get(&world.token["Rui"], "/api/graph").await.json()).0.contains(&"staff/Pay.md".to_owned()));
    assert!(!names_the_secret(&world.get("spy", "/api/graph").await.text()));
}

#[tokio::test]
async fn the_neighbors_of_a_document_are_the_ones_that_each_agent_may_see() {
    let world = world().await.with_pages().await;
    let other = world.other().await;
    world.close("staff", &["Eva", "aid"]).await;
    let near = async |app: &Router, who: &str| tool(app, &world.token[who], "neighbors", json!({ "path": "Home.md", "steps": 2 })).await;
    for _ in 0..3 {
        // The agent that reads the folder, then the one that does not, on each server.
        for app in [&world.kit.app, &other.app] {
            let (aid, spy) = (near(app, "aid").await, near(app, "spy").await);
            assert!(aid.contains("staff/Pay.md") && aid.contains("Notes.md"), "{aid}");
            assert!(!names_the_secret(&spy) && spy.contains("Notes.md"), "{spy}");
        }
    }
    // A document that the first server writes is a neighbor on the second at once, and one
    // that it deletes is none.
    world.publish("Eva", json!([write("Later.md", "# Later\n\nAfter [[Home]].\n")])).await;
    assert!(near(&other.app, "spy").await.contains("Later.md"));
    assert!(near(&world.kit.app, "spy").await.contains("Later.md"));
    let base = world.revision("Later.md").await;
    world.publish("Eva", json!([{ "action": "delete", "path": "Later.md", "base_revision": base }])).await;
    assert!(!near(&other.app, "spy").await.contains("Later.md"));
    assert!(!near(&other.app, "aid").await.contains("Later.md"));
    // The folder closes to the agent that read it.
    world.close("staff", &["Eva"]).await;
    assert!(!names_the_secret(&near(&other.app, "aid").await));
    assert!(!names_the_secret(&near(&world.kit.app, "aid").await));
}

// The list of the documents.

#[tokio::test]
async fn the_list_and_the_count_of_the_documents_are_the_ones_of_each_reader_after_each_change() {
    let world = world().await.with_pages().await;
    let other = world.other().await;
    world.close("staff", &["Eva", "aid"]).await;
    // The count that `about` tells an agent comes from what the wiki keeps for its links, and
    // the list from the database: they agree for every reader, on both servers, after each change.
    let check = async |what: &str, all: usize| {
        for _ in 0..2 {
            for (who, reads) in [("aid", true), ("spy", false)] {
                for (server, app) in [("first", &world.kit.app), ("second", &other.app)] {
                    let about: Value = serde_json::from_str(&tool(app, &world.token[who], "about", json!({})).await).unwrap();
                    let list = send(app, &world.token[who], "/api/documents", None, "GET").await;
                    let listed: Vec<Value> =
                        serde_json::from_str(&tool(app, &world.token[who], "list_documents", json!({})).await).unwrap();
                    let expected = if reads { all } else { all - 1 };
                    assert_eq!(about["documents"], json!(expected), "{what}: {who} on the {server} server");
                    assert_eq!(list.json().as_array().unwrap().len(), expected, "{what}: {who} on the {server} server");
                    assert_eq!(listed.len(), expected, "{what}: {who} on the {server} server");
                    assert_eq!(names_the_secret(&list.text()), reads, "{what}: {who}: {}", list.text());
                    assert_eq!(listed.iter().any(|one| one["path"] == "staff/Pay.md"), reads, "{what}: {who}");
                }
            }
        }
    };
    check("at the start", 3).await;
    world.publish("Eva", json!([write("Later.md", "# Later\n"), write("templates/Page.md", "# A template\n")])).await;
    check("two new documents", 5).await;
    let base = other.page(&world.token["Eva"], "Later.md").await["revision"].clone();
    other
        .post(
            &world.token["Eva"],
            "/api/changes",
            json!({ "message": "x", "publish": true, "edits": [{ "action": "delete", "path": "Later.md", "base_revision": base }] }),
        )
        .await;
    check("a deletion by the second server", 4).await;
    // The folder of an agent, and the templates of a kind, from the same rows.
    let under: Vec<Value> =
        serde_json::from_str(&tool(&other.app, &world.token["aid"], "list_documents", json!({ "folder": "staff" })).await).unwrap();
    assert_eq!(under.iter().map(|one| one["path"].as_str().unwrap()).collect::<Vec<_>>(), ["staff/Pay.md"]);
    assert_eq!(tool(&other.app, &world.token["spy"], "list_documents", json!({ "folder": "staff" })).await, "[]");
    let guide: Value =
        serde_json::from_str(&tool(&world.kit.app, &world.token["Caio"], "writing_guide", json!({ "kind": "page" })).await).unwrap();
    assert_eq!(guide["templates"], json!([{ "path": "templates/Page.md", "title": "A template" }]));
    // The folder closes to the agent that read it: one document fewer, at once, on both.
    world.close("staff", &["Eva"]).await;
    for app in [&world.kit.app, &other.app] {
        let about: Value = serde_json::from_str(&tool(app, &world.token["aid"], "about", json!({})).await).unwrap();
        assert_eq!(about["documents"], 3);
        assert!(!names_the_secret(&send(app, &world.token["aid"], "/api/documents", None, "GET").await.text()));
    }
    // The name of who wrote a document is not kept with the list: no address renames a person
    // today, and a name that changes in the database, with no version written, is told at once.
    let authors = async |app: &Router| {
        let list = send(app, &world.token["Ana"], "/api/documents", None, "GET").await.json();
        list.as_array()
            .unwrap()
            .iter()
            .map(|one| (one["path"].as_str().unwrap().to_owned(), one["author"].as_str().unwrap().to_owned()))
            .collect::<Vec<_>>()
    };
    let before = authors(&world.kit.app).await;
    assert!(before.iter().any(|(_, author)| author == "Ana") && before.iter().any(|(_, author)| author == "Eva"), "{before:?}");
    assert_eq!(authors(&other.app).await, before);
    world.kit.db().execute("update principals set name = 'Ana Maria' where id = $1", &[&world.id["Ana"]]).await.unwrap();
    let renamed: Vec<_> =
        before.iter().map(|(path, author)| (path.clone(), if author == "Ana" { "Ana Maria".to_owned() } else { author.clone() })).collect();
    assert_eq!(authors(&world.kit.app).await, renamed);
    assert_eq!(authors(&other.app).await, renamed);
    // The sitemap and the list of a visitor, of the same kept documents.
    world.post("Ana", "/api/visitors", json!({ "on": true })).await;
    for app in [&world.kit.app, &other.app] {
        let sitemap = send(app, "", "/sitemap.xml", None, "GET").await.text();
        assert_eq!(sitemap.matches("<url>").count(), 3, "{sitemap}");
        assert!(!names_the_secret(&sitemap) && sitemap.contains("/w/templates/Page.md</loc>"), "{sitemap}");
        let list = send(app, "", "/api/documents", None, "GET").await;
        assert_eq!(list.json().as_array().unwrap().len(), 3);
        assert!(!names_the_secret(&list.text()));
    }
}

// The pages of a public wiki.

#[tokio::test]
async fn the_first_page_of_a_public_wiki_is_the_one_a_visitor_may_read_after_each_change() {
    // The first page is found in the documents that the wiki keeps for its links.
    let world = world().await.with_pages().await;
    let other = world.other().await;
    world.close("staff", &["Eva"]).await;
    world.post("Ana", "/api/visitors", json!({ "on": true })).await;
    let first = async |what: &str, title: Option<&str>| {
        for _ in 0..2 {
            for (server, app) in [("first", &world.kit.app), ("second", &other.app)] {
                let page = send(app, "", "/", None, "GET").await;
                assert_eq!(page.status, 200, "{what}");
                let text = page.text();
                let drawn = text.split("<h1>").nth(1).map(|rest| rest.split("</h1>").next().unwrap().to_owned());
                assert_eq!(drawn.as_deref(), title, "{what}, on the {server} server: {text}");
                assert!(!names_the_secret(&text), "{what}: {text}");
            }
        }
    };
    first("at the start", Some("Home")).await;
    // It is renamed by the second server, and read at once on the first.
    let base = world.revision("Home.md").await;
    other
        .post(&world.token["Eva"], "/api/changes", json!({ "message": "x", "publish": true, "edits": [{ "action": "write", "path": "Home.md", "content": "# Welcome\n\nSee [[Pay]].\n", "base_revision": base }] }))
        .await;
    first("another title", Some("Welcome")).await;
    // It moves away: no first page, and the screens are sent as they are.
    let base = world.revision("Home.md").await;
    world.publish("Eva", json!([{ "action": "write", "path": "Home.md", "new_path": "Old home.md", "base_revision": base }])).await;
    first("moved away", None).await;
    // Another document takes the place, with the name in other letters.
    world.publish("Eva", json!([write("HOME.md", "# Again\n")])).await;
    first("another document", Some("Again")).await;
    // The page closes to all but one person: a visitor has no first page.
    world.close("HOME.md", &["Eva"]).await;
    first("closed", None).await;
    assert_eq!(world.page("Eva", "HOME.md").await["title"], "Again");
    // The wiki closes to visitors.
    world.open_page("HOME.md").await;
    first("open again", Some("Again")).await;
    world.post("Ana", "/api/visitors", json!({ "on": false })).await;
    first("not public", None).await;
}
