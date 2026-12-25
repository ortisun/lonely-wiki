//! Who follows what, and what each person is told: the tests of "following" in
//! `apps/server/test/notices.test.ts`, the following of `accounts.test.ts`, and the cases of
//! `fixtures/server/follows.json` and `fixtures/server/notices.json`.
//!
//! A test here sends a change to `wiki` and a comment to `comments` through `written/mod.rs`,
//! which then tells the notices as `wiki.onChange` and `comments.onAdded` of the TypeScript
//! tests do. For `notices.json` the TypeScript lived twelve stories through the real `wiki.ts` and
//! `comments.ts`, and the file keeps the rows they wrote, what `notices` was told and every
//! answer it gave, whole. `apps/server/test/fixtures.test.ts` writes it and says how. The last
//! test here puts the same rows in the database, tells the Rust the same, and compares each
//! answer, with its keys in their order.
//!
//! The test of the following over HTTP asks the addresses, as `accounts.test.ts` does: what
//! `/api/document` says of who follows, and the count of `/api/me`.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;
mod written;

use kit::Kit;
use lonely_wiki_server::notices::{self, Follows, Only, What, folder_of};
use lonely_wiki_server::principals::{Kind, Mode, Principal, Role};
use serde::Deserialize;
use serde_json::{Value, json};
use written::{Asked, Edit, Lived, Written, page, page_with};

struct People {
    ana: Principal,
    bia: Principal,
    caio: Principal,
    agent: Principal,
}

/// The people of `beforeEach` in `notices.test.ts`.
async fn people(kit: &Kit) -> People {
    People {
        ana: kit.create("Ana Lima", Kind::Person, Role::Owner, Some("ana@example.com")).await.0,
        bia: kit.create("Bia Reis", Kind::Person, Role::Editor, Some("bia@example.com")).await.0,
        caio: kit.create("Caio Sá", Kind::Person, Role::Proposer, Some("caio@example.com")).await.0,
        agent: kit.create("claude", Kind::Agent, Role::Proposer, None).await.0,
    }
}

/// `told` of `notices.test.ts`: each notice of a person in a few words.
async fn told(kit: &Kit, person: &Principal) -> Vec<String> {
    let hidden = kit.principals().hidden(person).await.unwrap();
    notices::of(&kit.state)
        .of(person, &hidden, Only::All)
        .await
        .unwrap()
        .iter()
        .map(|one| {
            let more = if one.more == 0 { String::new() } else { format!(" +{}", one.more) };
            format!("{} {}{more} by {}", one.kind, one.path.as_deref().unwrap_or("-"), one.by.as_deref().unwrap_or("null"))
        })
        .collect()
}

fn folder(folder: &str) -> What {
    What::Folder(folder.to_owned())
}

fn on(edit: Edit, _base_revision: i32) -> Edit {
    // The base revision is what `wiki` checks. The rows are the same with it or without.
    edit
}

// ---------------------------------------------------------------------------------------------
// following

#[tokio::test]
async fn tells_who_follows_a_document_its_folder_or_the_whole_wiki_and_never_the_author() {
    let kit = Kit::new().await;
    let People { ana, bia, caio, .. } = people(&kit).await;
    let (wiki, notices) = (Written::new(&kit), notices::of(&kit.state));
    wiki.write(&ana, "Start", true, &[page("concepts/Clearing.md"), page("Home.md")]).await;
    let clearing = wiki.read("concepts/Clearing.md").await;
    // Who creates a document follows it.
    assert_eq!(notices.follows(&ana, clearing.id, &clearing.path).await.unwrap(), Follows { document: true, folder: None });
    notices.follow(&bia, &folder("Concepts/")).await.unwrap();
    notices.follow(&caio, &folder("")).await.unwrap();
    assert_eq!(
        notices.follows(&bia, clearing.id, &clearing.path).await.unwrap(),
        Follows { document: false, folder: Some("Concepts/".to_owned()) }
    );
    wiki.write(&bia, "Say more", true, &[on(page_with("concepts/Clearing.md", "more"), clearing.revision)]).await;
    assert_eq!(told(&kit, &ana).await, ["change concepts/Clearing.md by Bia Reis"]);
    assert_eq!(told(&kit, &caio).await, ["change concepts/Clearing.md by Bia Reis"]);
    assert!(told(&kit, &bia).await.is_empty());
    notices.unfollow(&caio, &folder("")).await.unwrap();
    let home = wiki.read("Home.md").await;
    wiki.write(&bia, "Home too", true, &[on(page_with("Home.md", "more"), home.revision)]).await;
    assert_eq!(told(&kit, &caio).await.len(), 1);
    assert_eq!(told(&kit, &ana).await.len(), 2);
}

#[tokio::test]
async fn gathers_a_change_of_many_documents_in_one_notice_and_counts_what_was_not_read() {
    let kit = Kit::new().await;
    let People { ana, caio, .. } = people(&kit).await;
    let (wiki, notices) = (Written::new(&kit), notices::of(&kit.state));
    notices.follow(&caio, &folder("")).await.unwrap();
    wiki.write(&ana, "Three pages", true, &[page("a.md"), page("b.md"), page("c.md")]).await;
    assert_eq!(told(&kit, &caio).await, ["change a.md +2 by Ana Lima"]);
    assert_eq!(notices.unread(&caio, &[]).await.unwrap(), 1);
    notices.read(&caio, None).await.unwrap();
    assert_eq!(notices.unread(&caio, &[]).await.unwrap(), 0);
}

#[tokio::test]
async fn says_nothing_about_a_folder_that_the_person_does_not_read() {
    let kit = Kit::new().await;
    let People { ana, bia, caio, .. } = people(&kit).await;
    let (wiki, notices) = (Written::new(&kit), notices::of(&kit.state));
    kit.principals().close("staff", &[bia.id], &[], Mode::Read).await.unwrap();
    notices.follow(&caio, &folder("")).await.unwrap();
    notices.follow(&bia, &folder("")).await.unwrap();
    wiki.write(&ana, "Pay", true, &[page("staff/Pay.md")]).await;
    assert!(told(&kit, &caio).await.is_empty());
    assert_eq!(told(&kit, &bia).await, ["change staff/Pay.md by Ana Lima"]);
    // A folder closed afterwards hides the notices that were already given.
    kit.principals().close("staff", &[], &[], Mode::Read).await.unwrap();
    assert!(told(&kit, &bia).await.is_empty());
}

#[tokio::test]
async fn tells_the_reviewers_who_follow_that_a_proposal_waits_and_its_author_what_was_decided() {
    let kit = Kit::new().await;
    let People { ana, bia, caio, agent } = people(&kit).await;
    let (wiki, notices) = (Written::new(&kit), notices::of(&kit.state));
    wiki.write(&ana, "Start", true, &[page("Home.md")]).await;
    notices.follow(&bia, &folder("")).await.unwrap();
    notices.follow(&caio, &folder("")).await.unwrap();
    let home = wiki.read("Home.md").await;
    let first = wiki.write(&agent, "A proposal", false, &[on(page_with("Home.md", "by the agent"), home.revision)]).await;
    // Ana follows the page she created and Bia follows the wiki: both review. Caio does not.
    assert_eq!(told(&kit, &ana).await, ["review Home.md by claude"]);
    assert_eq!(told(&kit, &bia).await, ["review Home.md by claude"]);
    assert!(told(&kit, &caio).await.is_empty());
    wiki.approve(&bia, first).await;
    assert_eq!(told(&kit, &caio).await, ["change Home.md by claude"]);
    assert_eq!(told(&kit, &bia).await.len(), 1);
    let second = wiki.write(&caio, "Another", false, &[page("New.md")]).await;
    wiki.reject(&ana, second, "Not now").await;
    assert_eq!(told(&kit, &caio).await[0], "rejected - by Ana Lima");
    let third = wiki.write(&caio, "A third", false, &[page("Third.md")]).await;
    wiki.approve(&ana, third).await;
    assert_eq!(told(&kit, &caio).await[0], "approved Third.md by Ana Lima");
    // An agent is never told: it reads the wiki when it is asked to.
    assert!(told(&kit, &agent).await.is_empty());
}

#[tokio::test]
async fn tells_about_a_comment_and_about_an_answer_to_ones_own_comment() {
    let kit = Kit::new().await;
    let People { ana, bia, caio, .. } = people(&kit).await;
    let wiki = Written::new(&kit);
    wiki.write(&ana, "Start", true, &[page("Home.md")]).await;
    let id = wiki.comment(&caio, "Home.md", "Why?", None).await;
    assert_eq!(told(&kit, &ana).await, ["comment Home.md by Caio Sá"]);
    wiki.comment(&bia, "Home.md", "Because.", Some(id)).await;
    assert_eq!(told(&kit, &caio).await, ["reply Home.md by Bia Reis"]);
    assert_eq!(told(&kit, &ana).await.len(), 2);
}

#[tokio::test]
async fn refuses_a_visitor_an_agent_and_a_document_that_the_person_does_not_read() {
    let kit = Kit::new().await;
    let People { ana, caio, agent, .. } = people(&kit).await;
    let (wiki, notices) = (Written::new(&kit), notices::of(&kit.state));
    kit.principals().close("staff", &[], &[], Mode::Read).await.unwrap();
    wiki.write(&ana, "Pay", true, &[page("staff/Pay.md")]).await;
    let refused = notices.follow(&agent, &folder("")).await.unwrap_err();
    assert_eq!(refused.to_string(), "Only a person who signed in follows a document.");
    // The visitor of the name of the test is refused with the same words.
    assert_eq!(notices.follow(&Principal::visitor(), &folder("")).await.unwrap_err().to_string(), refused.to_string());
    let pay = wiki.read("staff/Pay.md").await;
    notices.follow(&caio, &What::Document(pay.id)).await.unwrap();
    notices.follow(&caio, &What::Document(pay.id)).await.unwrap();
    let hidden = kit.principals().hidden(&caio).await.unwrap();
    assert!(notices.followed(&caio, &hidden).await.unwrap().documents.is_empty());
    let paths: Vec<String> = notices.followed(&caio, &[]).await.unwrap().documents.into_iter().map(|one| one.path).collect();
    assert_eq!(paths, ["staff/Pay.md"]);
}

// ---------------------------------------------------------------------------------------------
// following, over HTTP

#[tokio::test]
async fn follows_lists_the_notices_and_counts_them_for_the_sidebar() {
    // "follows, lists the notices, and counts them for the sidebar" of `accounts.test.ts`,
    // through the addresses, as the TypeScript asks it.
    let kit = Kit::new().await;
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let made = kit
        .ask("POST", "/api/access", &owner, Some(json!({ "name": "Bia Reis", "kind": "person", "role": "editor", "email": "bia@x.test" })))
        .await
        .json();
    let bia = kit.enter(json!({ "token": made["token"] })).await.cookie();
    let change = |message: &str, content: &str, base: Value| {
        let edits = json!([{ "action": "write", "path": "concepts/Clearing.md", "content": content, "base_revision": base }]);
        kit.ask("POST", "/api/changes", &owner, Some(json!({ "message": message, "publish": true, "edits": edits })))
    };
    assert_eq!(change("Start", "a", Value::Null).await.status, 200);
    let followed = kit.ask("POST", "/api/follow", &bia, Some(json!({ "folder": "concepts", "on": true }))).await;
    assert_eq!((followed.status, followed.text().as_str()), (200, "{}"));
    let read = async |cookie: &str| kit.ask("GET", "/api/document?path=concepts/Clearing.md", cookie, None).await.json();
    assert_eq!(read(&bia).await["follows"], json!({ "document": false, "folder": "concepts/" }));
    assert_eq!(read(&owner).await["follows"], json!({ "document": true, "folder": null }));
    assert_eq!(change("More", "b", read(&owner).await["revision"].clone()).await.status, 200);
    let me = kit.me(&bia).await;
    assert_eq!((&me["notices"], &me["sends_mail"], &me["mail"], &me["language"]), (&json!(1), &json!(false), &json!("each"), &json!("en")));
    let list = kit.ask("GET", "/api/notices", &bia, None).await.json();
    let notice = &list[0];
    assert_eq!(
        (&notice["kind"], &notice["path"], &notice["by"], &notice["message"], &notice["read"]),
        (&json!("change"), &json!("concepts/Clearing.md"), &json!("owner"), &json!("More"), &json!(false))
    );
    let keys: Vec<&String> = notice.as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        ["id", "kind", "created_at", "read", "more", "change_id", "comment_id", "path", "title", "message", "note", "text", "by"]
    );
    let marked = kit.ask("POST", "/api/notices/read", &bia, Some(json!({ "ids": [notice["id"]] }))).await;
    assert_eq!((marked.status, marked.text().as_str()), (200, "{}"));
    assert_eq!(kit.me(&bia).await["notices"], json!(0));
    assert_eq!(kit.ask("GET", "/api/following", &bia, None).await.text(), r#"{"documents":[],"folders":["concepts/"]}"#);
    let followed = kit.ask("POST", "/api/follow", &bia, Some(json!({ "path": "concepts/Clearing.md", "on": true }))).await;
    assert_eq!((followed.status, followed.text().as_str()), (200, "{}"));
    // A page is found without its `.md`, and where there is no document nothing is followed.
    assert_eq!(kit.ask("POST", "/api/follow", &bia, Some(json!({ "path": "concepts/Clearing", "on": true }))).await.status, 200);
    assert_eq!(kit.ask("POST", "/api/follow", &bia, Some(json!({ "path": "concepts/Nothing.md", "on": true }))).await.status, 404);
    kit.ask("POST", "/api/follow", &bia, Some(json!({ "folder": "concepts", "on": false }))).await;
    assert_eq!(read(&bia).await["follows"], json!({ "document": true, "folder": null }));
    assert_eq!(
        kit.ask("GET", "/api/following", &bia, None).await.text(),
        r#"{"documents":[{"id":1,"path":"concepts/Clearing.md","title":"Clearing"}],"folders":[]}"#
    );
    kit.ask("POST", "/api/account/language", &bia, Some(json!({ "language": "pt" }))).await;
    kit.ask("POST", "/api/account/mail", &bia, Some(json!({ "mail": "off" }))).await;
    let me = kit.me(&bia).await;
    assert_eq!((&me["mail"], &me["language"]), (&json!("off"), &json!("pt")));
    // A visitor has no account, so it follows nothing.
    kit.ask("POST", "/api/visitors", &owner, Some(json!({ "on": true }))).await;
    assert_eq!(kit.ask("POST", "/api/follow", "", Some(json!({ "folder": "", "on": true }))).await.status, 401);
}

#[tokio::test]
async fn the_addresses_refuse_what_the_typescript_refuses() {
    // No test of the TypeScript asks these. `tools/compare/requests/notices.mjs` asks both
    // servers the same, and here they stay asked when nobody runs the comparison.
    let kit = Kit::new().await;
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let (_, bot) = kit.create("claude", Kind::Agent, Role::Proposer, None).await;
    for path in ["/api/notices", "/api/following"] {
        assert_eq!(kit.ask("GET", path, "", None).await.status, 401, "{path}");
    }
    assert_eq!(kit.ask("GET", "/api/notices", &owner, None).await.text(), "[]");
    assert_eq!(kit.ask("GET", "/api/following", &owner, None).await.text(), r#"{"documents":[],"folders":[]}"#);
    assert_eq!(kit.bearer_as("GET", &bot, "/api/notices", None).await.text(), "[]");
    let agent = kit.bearer(&bot, "/api/follow", Some(json!({ "folder": "", "on": true }))).await;
    assert_eq!((agent.status, agent.error().as_str()), (403, "Only a person who signed in does this."));
    let folder = kit.ask("POST", "/api/follow", &owner, Some(json!({ "folder": "a\\b", "on": true }))).await;
    assert_eq!((folder.status, folder.error().as_str()), (400, "`a\\b` is not a folder of the wiki."));
    assert_eq!(kit.ask("POST", "/api/follow", &owner, Some(json!({ "folder": "x".repeat(401), "on": true }))).await.status, 400);
    assert_eq!(kit.ask("POST", "/api/follow", &owner, Some(json!({ "folder": "concepts" }))).await.status, 400);
    // No folder is the whole wiki, and stopping what was never followed is fine.
    assert_eq!(kit.ask("POST", "/api/follow", &owner, Some(json!({ "on": true }))).await.status, 200);
    assert_eq!(kit.ask("GET", "/api/following", &owner, None).await.text(), r#"{"documents":[],"folders":[""]}"#);
    assert_eq!(kit.ask("POST", "/api/follow", &owner, Some(json!({ "folder": "nothing", "on": false }))).await.status, 200);
    for body in [json!({ "ids": "all" }), json!({ "ids": [1.5] }), json!({ "ids": (0..101).collect::<Vec<i32>>() })] {
        assert_eq!(kit.ask("POST", "/api/notices/read", &owner, Some(body.clone())).await.status, 400, "{body}");
    }
    assert_eq!(kit.ask("POST", "/api/notices/read", &owner, Some(json!({ "ids": [] }))).await.status, 200);
    // Following one document by its path asks the view of who asks for the document, and
    // this wiki has none there.
    let absent = kit.ask("POST", "/api/follow", &owner, Some(json!({ "path": "Home.md", "on": true }))).await;
    assert_eq!(absent.status, 404);
}

// ---------------------------------------------------------------------------------------------
// what the TypeScript answered

#[derive(Deserialize)]
struct Fixture {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    args: (String,),
    expected: Value,
}

#[test]
fn keeps_every_folder_as_the_typescript_does() {
    let Fixture { cases } = serde_json::from_str(&std::fs::read_to_string(written::fixtures().join("follows.json")).unwrap()).unwrap();
    assert!(cases.len() >= 200, "the file holds the cases");
    for Case { name, args: (input,), expected } in &cases {
        let answered = match folder_of(input) {
            Ok(folder) => json!({ "folder": folder, "key": lonely_wiki_core::fold(&folder) }),
            Err(error) => json!({ "refused": [400, error.to_string()] }),
        };
        assert_eq!(&answered, expected, "{name}");
    }
    println!("{} folders are kept or refused as the TypeScript does", cases.len());
}

#[tokio::test]
async fn tells_and_answers_every_telling_as_the_typescript_does() {
    let tellings = written::tellings();
    assert!(tellings.len() >= 12, "the file holds the tellings");
    let mut answers = 0;
    for (name, steps) in &tellings {
        let kit = Kit::new().await;
        let mut lived = Lived::new(&kit);
        for (place, step) in steps.iter().enumerate() {
            if let Asked::Answer(answered, expected) = lived.step(step).await {
                // As text, so that the keys are compared in their order too.
                assert_eq!(answered.to_string(), expected.to_string(), "{name}, step {place}: {step}");
                answers += 1;
            }
        }
    }
    println!("{} tellings of the TypeScript, and {answers} answers of notices that are the same", tellings.len());
}
