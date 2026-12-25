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

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt as _;
use kit::{Answer, Kit};
use lonely_wiki_core::js::encode_uri_component;
use lonely_wiki_server::app::app;
use lonely_wiki_server::db::{Db, Queries};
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

async fn world() -> World {
    let kit = Kit::new().await;
    let (mut token, mut id) = (HashMap::new(), HashMap::new());
    for (name, kind, role) in [
        ("Ana", Kind::Person, Role::Owner),
        ("Eva", Kind::Person, Role::Editor),
        ("Caio", Kind::Person, Role::Proposer),
        ("Rui", Kind::Person, Role::Reader),
        ("spy", Kind::Agent, Role::Reader),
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
    request = request.header("content-type", "application/json");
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
        let state = AppState::new(self.kit.state.config().clone(), Db::of(config, 3).unwrap());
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
