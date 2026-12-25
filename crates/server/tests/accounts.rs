//! The account of a person and what a visitor reads: the tests of
//! `apps/server/test/accounts.test.ts` that the built modules answer. The two tests of
//! `passwords` are beside the code, in `src/passwords.rs`. The webhooks of that file are in
//! `tests/webhooks.rs`, its following in `tests/notices.rs` and its email in `tests/mail.rs`.
//!
//! Everything is asked through the addresses that a browser calls, as in the TypeScript:
//! `/api/me` for who a session signs in, `/api/sign-in` for what the sign-in page is told, and
//! `/api/document` for a document and its revision. One line of the TypeScript waits: the last
//! test of a visitor also asks `POST /mcp`, which belongs to `mcp`.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::path::PathBuf;

use kit::{Answer, GOOD, Kit};
use lonely_wiki_core::Kind as DocumentKind;
use lonely_wiki_core::js::encode_uri_component;
use lonely_wiki_server::guides::guide;
use lonely_wiki_server::principals::{Kind, Role};
use serde_json::{Value, json};

#[tokio::test]
async fn sending_email_is_refused_when_the_installation_named_no_server() {
    // "says that it sends no email when the installation named no server".
    let kit = Kit::new().await;
    assert_eq!(kit.ask("POST", "/api/forgot", "", Some(json!({ "email": "bia@x.test" }))).await.status, 404);
    assert_eq!(kit.ask("GET", "/api/sign-in", "", None).await.json()["mail"], json!(false));
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let refused = kit
        .ask(
            "POST",
            "/api/access",
            &owner,
            Some(json!({ "name": "Bia Reis", "kind": "person", "role": "editor", "email": "bia@x.test", "send": true })),
        )
        .await;
    assert_eq!((refused.status, refused.error().as_str()), (409, "This wiki sends no email. Give the address to the person yourself."));
    let renewed = kit.ask("POST", "/api/access/1/renew", &owner, Some(json!({ "send": true }))).await;
    assert_eq!(renewed.status, 409);
}

#[tokio::test]
async fn an_account_starts_from_the_address_in_the_log_which_then_opens_nothing() {
    let kit = Kit::new().await;
    let owner_token = kit.owner_token().await;
    let first = kit.enter(json!({ "token": owner_token })).await;
    assert_eq!(kit.ask("POST", "/api/account", &first.cookie(), Some(json!({ "password": GOOD }))).await.status, 409);
    let chosen = kit.ask("POST", "/api/account", &first.cookie(), Some(json!({ "email": "Ana@X.test", "password": GOOD }))).await;
    assert_eq!(chosen.status, 200);
    assert_eq!(chosen.json(), json!({}));
    assert_eq!(kit.session(&chosen.cookie()).await, 200);
    assert_eq!(kit.session(&first.cookie()).await, 401);
    assert_eq!(kit.enter(json!({ "token": owner_token })).await.status, 401);

    let again = kit.enter(json!({ "email": " ana@x.test", "password": GOOD })).await;
    assert_eq!(again.status, 200);
    let me = kit.me(&again.cookie()).await;
    assert_eq!(
        (&me["role"], &me["email"], &me["has_password"], &me["visitor"]),
        (&json!("owner"), &json!("ana@x.test"), &json!(true), &json!(false))
    );
    assert_eq!(kit.ask("POST", "/api/account", &again.cookie(), Some(json!({ "password": "another long password" }))).await.status, 403);
    assert_eq!(
        kit.ask("POST", "/api/account", &again.cookie(), Some(json!({ "current": GOOD, "password": "another long password" })))
            .await
            .status,
        200
    );
    assert_eq!(kit.enter(json!({ "email": "ana@x.test", "password": GOOD })).await.status, 401);
}

#[tokio::test]
async fn an_account_starts_again_from_the_server_when_the_owner_loses_the_password() {
    let kit = Kit::new().await;
    let owner_token = kit.owner_token().await;
    let owner = kit.principals().by_token(&owner_token).await.unwrap().unwrap();
    let session = kit.principals().set_password(&owner, Some("ana@x.test"), None, GOOD).await.unwrap();
    assert_eq!(kit.principals().owner_token(false).await.unwrap(), None);
    let fresh = kit.principals().owner_token(true).await.unwrap().unwrap();
    assert_eq!(kit.principals().by_token(&session).await.unwrap(), None);
    assert_eq!(kit.enter(json!({ "email": "ana@x.test", "password": GOOD })).await.status, 401);
    let cookie = kit.enter(json!({ "token": fresh })).await.cookie();
    assert_eq!(kit.ask("POST", "/api/account", &cookie, Some(json!({ "password": "another long password" }))).await.status, 200);
}

#[tokio::test]
async fn an_account_says_the_same_for_a_wrong_password_and_for_an_unknown_email() {
    let kit = Kit::new().await;
    let owner = kit.principals().by_token(&kit.owner_token().await).await.unwrap().unwrap();
    kit.principals().set_password(&owner, Some("ana@x.test"), None, GOOD).await.unwrap();
    let wrong = kit.enter(json!({ "email": "ana@x.test", "password": "x" })).await;
    let unknown = kit.enter(json!({ "email": "who@x.test", "password": "x" })).await;
    assert_eq!((wrong.status, unknown.status), (401, 401));
    assert_eq!(wrong.json(), unknown.json());
    assert_eq!(wrong.json(), json!({ "error": "The email or the password is wrong." }));
    for _ in 0..9 {
        kit.enter(json!({ "email": "ana@x.test", "password": "x" })).await;
    }
    let stopped = kit.enter(json!({ "email": "ana@x.test", "password": GOOD })).await;
    assert_eq!((stopped.status, stopped.error().as_str()), (429, "Too many wrong passwords for this email. Try again in 15 minutes."));
}

#[tokio::test]
async fn an_account_lets_a_person_choose_a_password_but_not_an_email_and_the_owner_start_it_again() {
    let kit = Kit::new().await;
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let (principal, token) = kit.create("Leo", Kind::Person, Role::Reader, Some("leo@x.test")).await;
    let leo = kit.enter(json!({ "token": token })).await.cookie();
    kit.ask("POST", "/api/account", &leo, Some(json!({ "email": "boss@x.test", "password": GOOD }))).await;
    let inside = kit.enter(json!({ "email": "leo@x.test", "password": GOOD })).await;
    assert_eq!(inside.status, 200);
    let address = format!("/api/access/{}/renew", principal.id);
    let refused = kit.ask("POST", &address, &inside.cookie(), None).await;
    assert_eq!((refused.status, refused.error().as_str()), (403, "This needs the role owner; Leo has the role reader."));
    let renewed = kit.ask("POST", &address, &owner, None).await.json();
    assert_eq!(kit.session(&inside.cookie()).await, 401);
    assert_eq!(kit.enter(json!({ "email": "leo@x.test", "password": GOOD })).await.status, 401);
    assert_eq!(kit.enter(json!({ "token": renewed["token"] })).await.status, 200);
}

#[tokio::test]
async fn an_account_is_never_an_agents_and_ends_when_it_is_revoked() {
    let kit = Kit::new().await;
    let (bot, _) = kit.create("bot", Kind::Agent, Role::Proposer, None).await;
    let refused = kit.principals().set_password(&bot, Some("bot@x.test"), None, GOOD).await.unwrap_err();
    assert_eq!((refused.status(), refused.to_string().as_str()), (403, "Only a person has a password."));
    let (principal, _) = kit.create("Leo", Kind::Person, Role::Reader, Some("leo@x.test")).await;
    kit.principals().set_password(&principal, None, None, GOOD).await.unwrap();
    kit.principals().revoke(principal.id).await.unwrap();
    assert_eq!(kit.enter(json!({ "email": "leo@x.test", "password": GOOD })).await.status, 401);
}

#[tokio::test]
async fn a_visitor_reads_nothing_until_the_owner_opens_the_wiki_and_nothing_after_it_closes() {
    let kit = Kit::new().await;
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    assert_eq!(kit.ask("GET", "/api/documents", "", None).await.status, 401);
    assert_eq!(kit.ask("POST", "/api/visitors", "", Some(json!({ "on": true }))).await.status, 401);
    assert_eq!(kit.ask("POST", "/api/visitors", &owner, Some(json!({ "on": true }))).await.status, 200);
    let me = kit.me("").await;
    assert_eq!((&me["visitor"], &me["role"], &me["email"]), (&json!(true), &json!("reader"), &Value::Null));
    assert_eq!(me["can"], json!({ "propose": false, "publish": false, "manage": false, "comment": false }));
    let passed = kit.ask("GET", "/api/documents", "", None).await;
    assert_eq!((passed.status, passed.text().as_str()), (200, "[]"));
    // A visitor only reads: what is not in the list for visitors still asks for a sign-in.
    assert_eq!(kit.ask("GET", "/api/people", "", None).await.status, 401);
    assert_eq!(kit.ask("GET", "/api/access", "", None).await.status, 401);
    assert_eq!(kit.ask("POST", "/api/visitors", "", Some(json!({ "on": false }))).await.status, 401);
    assert_eq!(kit.ask("GET", "/api/access", &owner, None).await.json()["visitors"], json!(true));
    kit.ask("POST", "/api/visitors", &owner, Some(json!({ "on": false }))).await;
    assert_eq!(kit.ask("GET", "/api/documents", "", None).await.status, 401);
    assert_eq!(kit.session("").await, 401);
}

/// `write` of "a visitor": the owner publishes some edits.
async fn write(kit: &Kit, cookie: &str, edits: Value) -> Answer {
    kit.ask("POST", "/api/changes", cookie, Some(json!({ "message": "x", "publish": true, "edits": edits }))).await
}

/// `read` of "a visitor": a document as `/api/document` answers it to someone.
async fn read(kit: &Kit, cookie: &str, path: &str) -> Answer {
    kit.ask("GET", &format!("/api/document?path={}", encode_uri_component(path)), cookie, None).await
}

/// The number of the current revision of a document, as `/api/document` says it.
async fn revision(kit: &Kit, cookie: &str, path: &str) -> i64 {
    read(kit, cookie, path).await.json()["revision"].as_i64().unwrap()
}

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

#[tokio::test]
async fn a_visitor_gives_a_file_as_a_download_never_as_a_page_of_the_wiki() {
    let kit = Kit::new().await;
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    // `%PDF-1.7\n%%EOF\n` in base64.
    let pdf = "JVBERi0xLjcKJSVFT0YK";
    assert_eq!(write(&kit, &owner, json!([{ "action": "write", "path": "rules/Fees 2026.pdf", "content": pdf }])).await.status, 200);
    let file = revision(&kit, &owner, "rules/Fees 2026.pdf").await;
    let raw = kit.ask("GET", &format!("/raw/{file}"), &owner, None).await;
    assert_eq!(raw.status, 200);
    assert_eq!(raw.header("content-type"), "application/pdf");
    assert_eq!(raw.header("content-disposition"), "attachment; filename*=UTF-8''Fees%202026.pdf");
    assert_eq!(raw.header("x-content-type-options"), "nosniff");
    assert_eq!(raw.header("content-security-policy"), "default-src 'none'; sandbox");
    assert_eq!(raw.bytes, b"%PDF-1.7\n%%EOF\n");
    assert_eq!(kit.ask("GET", &format!("/raw/{file}"), "", None).await.status, 401);
}

#[tokio::test]
async fn a_visitor_reads_what_is_published_now_outside_the_closed_folders_and_only_that() {
    // `POST /mcp`, which the TypeScript asks at the end, waits for `mcp`.
    let kit = Kit::new().await;
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let first = json!([
        { "action": "write", "path": "Home.md", "content": "old secret" },
        { "action": "write", "path": "staff/Pay.md", "content": "salary" },
        { "action": "write", "path": "Gone.md", "content": "gone" },
        { "action": "write", "path": "a.png", "content": PNG },
    ]);
    assert_eq!(write(&kit, &owner, first).await.status, 200);
    let (home, gone, image) =
        (revision(&kit, &owner, "Home.md").await, revision(&kit, &owner, "Gone.md").await, revision(&kit, &owner, "a.png").await);
    let second = json!([
        { "action": "write", "path": "Home.md", "content": "open, see [[staff/Pay]]", "base_revision": home },
        { "action": "delete", "path": "Gone.md", "base_revision": gone },
    ]);
    assert_eq!(write(&kit, &owner, second).await.status, 200);
    kit.ask("POST", "/api/closed", &owner, Some(json!({ "folder": "staff", "readers": [] }))).await;
    kit.ask("POST", "/api/visitors", &owner, Some(json!({ "on": true }))).await;

    let shown = read(&kit, "", "Home.md").await.json();
    assert!(shown["content"].as_str().unwrap().contains("open"));
    assert_eq!(shown["links"][0]["path"], Value::Null);
    let documents = kit.ask("GET", "/api/documents", "", None).await.json();
    assert_eq!(documents.as_array().unwrap().iter().map(|one| one["path"].as_str().unwrap()).collect::<Vec<_>>(), ["a.png", "Home.md"]);
    for path in ["staff/Pay.md", "Gone.md"] {
        assert_eq!(read(&kit, "", path).await.status, 404, "{path}");
    }
    assert_eq!(kit.ask("GET", "/api/search?q=salary", "", None).await.json(), json!([]));
    assert_eq!(kit.ask("GET", &format!("/raw/{image}"), "", None).await.status, 200);
    let before = revision(&kit, &owner, "a.png").await;
    assert_eq!(write(&kit, &owner, json!([{ "action": "delete", "path": "a.png", "base_revision": before }])).await.status, 200);
    assert_eq!(kit.ask("GET", &format!("/raw/{image}"), "", None).await.status, 404);

    for path in [
        "history?path=Home.md".to_owned(),
        format!("revisions/{home}"),
        "changes".to_owned(),
        "comments?path=Home.md".to_owned(),
        "upkeep".to_owned(),
        "export".to_owned(),
        "access".to_owned(),
        "close?q=x".to_owned(),
    ] {
        assert_eq!(kit.ask("GET", &format!("/api/{path}"), "", None).await.status, 401, "{path}");
    }
    for (path, body) in [
        ("changes", json!({})),
        ("story", json!({ "path": "a.lcl", "content": "x" })),
        ("preview", json!({})),
        ("comments", json!({})),
        ("account", json!({ "password": GOOD })),
    ] {
        assert_eq!(kit.ask("POST", &format!("/api/{path}"), "", Some(body)).await.status, 401, "{path}");
    }
}

#[tokio::test]
async fn a_visitor_gets_the_published_story_without_sending_one() {
    let kit = Kit::with(|config| config.lonely_chart = compiler()).await;
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let edits = json!([
        { "action": "write", "path": "told.lcl", "content": guide(DocumentKind::LonelyChart).example },
        { "action": "write", "path": "Home.md", "content": "x" },
    ]);
    assert_eq!(write(&kit, &owner, edits).await.status, 200);
    kit.ask("POST", "/api/visitors", &owner, Some(json!({ "on": true }))).await;
    let response = kit.ask("GET", "/api/story?path=told.lcl", "", None).await;
    assert_eq!(response.status, 200);
    let story = response.json();
    if compiler().is_some() {
        assert_eq!(story["state"], "ready", "{story}");
        assert_eq!(kit.ask("GET", &format!("/render/{}", story["hash"].as_str().unwrap()), "", None).await.status, 200);
    } else {
        assert_eq!(story["state"], "unchecked");
    }
    let page = kit.ask("GET", "/api/story?path=Home.md", "", None).await;
    assert_eq!((page.status, page.error().as_str()), (404, "`Home.md` is not a story."));
    // A Mermaid diagram is drawn by the browser from its text, so the server builds nothing for it.
    let flow = json!([{ "action": "write", "path": "flow.mmd", "content": "flowchart LR\n  a[One] --> b[Two]\n" }]);
    assert_eq!(write(&kit, &owner, flow).await.status, 200);
    assert_eq!(kit.ask("GET", "/api/story?path=flow.mmd", "", None).await.status, 404);
}

/// The command line of lonely-chart, as `config.lonelyChart` of the TypeScript finds it.
fn compiler() -> Option<PathBuf> {
    if let Ok(named) = std::env::var("LONELY_CHART_BIN") {
        return Some(PathBuf::from(named));
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = std::env::var("WIKI_DATA").map_or_else(|_| root.join("data"), PathBuf::from);
    [data.join("bin/lonely-chart"), root.join("../lonely-chart/target/release/lonely-chart")].into_iter().find(|file| file.exists())
}

#[tokio::test]
async fn the_owner_gives_access_and_reads_who_has_it() {
    // Not in the TypeScript tests as one test: the shape of what `/api/access` answers and
    // takes, which the screens of Access read.
    let kit = Kit::new().await;
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let made = kit
        .ask(
            "POST",
            "/api/access",
            &owner,
            Some(json!({ "name": " Bia Reis ", "kind": "person", "role": "editor", "email": "Bia@x.test" })),
        )
        .await;
    assert_eq!(made.status, 200);
    let made = made.json();
    assert_eq!(
        made["principal"],
        json!({ "id": 2, "name": "Bia Reis", "kind": "person", "role": "editor", "publish_under": [], "protected": [] })
    );
    assert!(made["token"].as_str().is_some_and(|token| token.starts_with("lw_") && token.len() == 46));
    assert_eq!(made.as_object().unwrap().keys().collect::<Vec<_>>(), ["principal", "token"]);
    let bot = kit
        .ask(
            "POST",
            "/api/access",
            &owner,
            Some(json!({ "name": "bot", "kind": "agent", "role": "proposer", "publish_under": ["Drafts//", "notes"] })),
        )
        .await
        .json();
    assert_eq!(bot["principal"]["publish_under"], json!(["Drafts/", "notes/"]));

    for (body, status, error) in [
        (
            json!({ "name": "x", "kind": "person", "role": "owner" }),
            400,
            r#"The request is not valid: Invalid option: expected one of "reader"|"proposer"|"editor""#,
        ),
        (json!({ "name": "  ", "kind": "person", "role": "reader" }), 400, "The name needs 1 to 80 characters."),
        (
            json!({ "name": "bot 2", "kind": "agent", "role": "editor" }),
            400,
            "An agent reads or proposes. To let it publish, name the folders where it may.",
        ),
        (json!({ "name": "Caio", "kind": "person", "role": "reader", "email": "not an email" }), 400, "`not an email` is not an email."),
        (
            json!({ "name": "bot 3", "kind": "agent", "role": "reader", "publish_under": ["../x"] }),
            400,
            "`../x` is not a folder of the wiki.",
        ),
        (
            json!({ "name": "bia reis", "kind": "person", "role": "reader", "email": "bia@x.test" }),
            409,
            "The name bia reis is taken, or the email is. A name is never reused, because the history shows it.",
        ),
        (
            json!({ "name": "Bia Reis", "kind": "person", "role": "reader" }),
            409,
            "The name Bia Reis is taken, or the email is. A name is never reused, because the history shows it.",
        ),
    ] {
        let refused = kit.ask("POST", "/api/access", &owner, Some(body.clone())).await;
        assert_eq!((refused.status, refused.error().as_str()), (status, error), "{body}");
    }

    let list = kit.ask("GET", "/api/access", &owner, None).await.json();
    assert_eq!(list.as_object().unwrap().keys().collect::<Vec<_>>(), ["principals", "calls", "closed", "groups", "visitors"]);
    let people = list["principals"].as_array().unwrap();
    assert_eq!(people.iter().map(|one| one["name"].as_str().unwrap()).collect::<Vec<_>>(), ["owner", "Bia Reis", "bot"]);
    assert_eq!(
        people[1].as_object().unwrap().keys().collect::<Vec<_>>(),
        [
            "id",
            "name",
            "kind",
            "role",
            "publish_under",
            "protected",
            "email",
            "has_password",
            "second_factor",
            "created_at",
            "revoked_at",
            "last_call"
        ]
    );
    assert_eq!(
        (&people[1]["email"], &people[1]["has_password"], &people[1]["revoked_at"], &people[1]["last_call"]),
        (&json!("bia@x.test"), &json!(false), &json!(null), &json!(null))
    );
    // A moment is written as JavaScript writes it: with milliseconds, in UTC.
    let created = people[1]["created_at"].as_str().unwrap();
    assert!(created.len() == 24 && created.ends_with('Z') && created.as_bytes()[10] == b'T', "{created}");

    // The email of a person changes, and a call of a tool is listed.
    assert_eq!(kit.ask("POST", "/api/access/2/email", &owner, Some(json!({ "email": "bia.reis@x.test" }))).await.status, 200);
    let taken = kit.ask("POST", "/api/access/1/email", &owner, Some(json!({ "email": "bia.reis@x.test" }))).await;
    assert_eq!((taken.status, taken.error().as_str()), (409, "Another person has this email, or this access is not an active person."));
    let agent = kit.principals().by_token(bot["token"].as_str().unwrap()).await.unwrap().unwrap();
    kit.principals().log(&agent, "search", &json!({ "query": "fees", "limit": 5.0 }), false).await.unwrap();
    let calls = kit.ask("GET", "/api/access", &owner, None).await.json()["calls"].clone();
    assert_eq!(calls[0]["input"], json!(r#"{"query":"fees","limit":5}"#));
    assert_eq!(calls[0].as_object().unwrap().keys().collect::<Vec<_>>(), ["id", "name", "tool", "input", "failed", "created_at"]);

    // Revoked, an access opens nothing, stays in the list, and is not revoked twice.
    assert_eq!(kit.ask("DELETE", "/api/access/2", &owner, None).await.status, 200);
    assert_eq!(kit.enter(json!({ "token": made["token"] })).await.status, 401);
    let again = kit.ask("DELETE", "/api/access/2", &owner, None).await;
    assert_eq!((again.status, again.error().as_str()), (404, "There is no such active access, or it is the owner's."));
    assert_eq!(kit.ask("DELETE", "/api/access/1", &owner, None).await.status, 404);
    let wrong = kit.ask("DELETE", "/api/access/abc", &owner, None).await;
    assert_eq!((wrong.status, wrong.error().as_str()), (400, "`abc` is not a number of the wiki."));
    assert_eq!(kit.ask("GET", "/api/people", &owner, None).await.json(), json!(["owner"]));
}

#[tokio::test]
async fn a_person_sets_the_mail_and_the_language_of_the_account() {
    let kit = Kit::new().await;
    let (bia, token) = kit.create("Bia", Kind::Person, Role::Reader, Some("bia@x.test")).await;
    let cookie = kit.enter(json!({ "token": token })).await.cookie();
    assert_eq!(kit.ask("POST", "/api/account/mail", &cookie, Some(json!({ "mail": "off" }))).await.status, 200);
    assert_eq!(kit.ask("POST", "/api/account/language", &cookie, Some(json!({ "language": "pt" }))).await.status, 200);
    let account = kit.principals().account(bia.id).await.unwrap();
    assert_eq!((account.mail.as_str(), account.language.as_str()), ("off", "pt"));
    let wrong = kit.ask("POST", "/api/account/language", &cookie, Some(json!({ "language": "fr" }))).await;
    assert_eq!((wrong.status, wrong.error().as_str()), (400, r#"The request is not valid: Invalid option: expected one of "en"|"pt""#));
    assert_eq!(
        kit.principals().reachable(bia.id).await.unwrap().map(|one| (one.name, one.email, one.language)),
        Some(("Bia".to_owned(), "bia@x.test".to_owned(), "pt".to_owned()))
    );
    // An agent has no account.
    let (_, bot) = kit.create("bot", Kind::Agent, Role::Reader, None).await;
    let refused = kit.bearer(&bot, "/api/account/mail", Some(json!({ "mail": "off" }))).await;
    assert_eq!((refused.status, refused.error().as_str()), (403, "Only a person who signed in does this."));
    assert_eq!(kit.bearer(&bot, "/api/people", None).await.status, 403);
}

#[tokio::test]
async fn an_address_for_a_forgotten_password_signs_in_once() {
    // What `mail.forgot` of the TypeScript asks of the principals: `reset`, then `useReset`
    // through `/api/session`. The message itself, asked at `POST /api/forgot`, is in
    // `tests/mail.rs`.
    let kit = Kit::new().await;
    let (bia, _) = kit.create("Bia", Kind::Person, Role::Editor, Some("bia@x.test")).await;
    kit.principals().set_password(&bia, None, None, GOOD).await.unwrap();
    let before = kit.enter(json!({ "email": "bia@x.test", "password": GOOD })).await.cookie();
    assert_eq!(kit.principals().reset("nobody@x.test").await.unwrap(), None);
    let reset = kit.principals().reset(" Bia@X.test ").await.unwrap().unwrap();
    assert_eq!((reset.name.as_str(), reset.email.as_str(), reset.language.as_str()), ("Bia", "bia@x.test", "en"));
    // Asking changes nothing.
    assert_eq!(kit.session(&before).await, 200);
    let inside = kit.enter(json!({ "token": reset.token })).await;
    assert_eq!(inside.status, 200);
    assert!(inside.set_cookies()[0].ends_with("; Max-Age=7776000; Path=/; HttpOnly; SameSite=Strict"), "{:?}", inside.set_cookies().len());
    // It works once, the password is forgotten and the other sessions end.
    assert_eq!(kit.enter(json!({ "token": reset.token })).await.status, 401);
    assert_eq!(kit.session(&before).await, 401);
    assert_eq!(kit.session(&inside.cookie()).await, 200);
    assert_eq!(kit.enter(json!({ "email": "bia@x.test", "password": GOOD })).await.status, 401);
    assert_eq!(kit.me(&inside.cookie()).await["has_password"], json!(false));
    // Three addresses in a quarter of an hour for one email, and then none.
    assert!(kit.principals().reset("bia@x.test").await.unwrap().is_some());
    assert!(kit.principals().reset("bia@x.test").await.unwrap().is_some());
    assert_eq!(kit.principals().reset("bia@x.test").await.unwrap(), None);
}

#[tokio::test]
async fn an_identity_of_the_provider_signs_in_whom_the_owner_named() {
    // What `oidc.finish` of the TypeScript asks of the principals. The flow itself, with a
    // provider that the browser goes to and comes back from, is in `tests/oidc.rs`.
    use lonely_wiki_server::principals::Identity;
    let kit = Kit::new().await;
    let (bia, _) = kit.create("Bia", Kind::Person, Role::Editor, Some("bia@x.test")).await;
    let who = |subject: &str, email: &str, name: &str, role| Identity {
        subject: subject.to_owned(),
        email: email.to_owned(),
        name: name.to_owned(),
        role,
    };
    let session = kit.principals().sign_in(&who("provider|1", "bia@x.test", "Bia R.", None)).await.unwrap();
    assert_eq!(kit.principals().by_token(&session).await.unwrap().map(|one| one.id), Some(bia.id));
    // After the first time it is the identity that counts, not the email.
    let again = kit.principals().sign_in(&who("provider|1", "other@x.test", "Bia R.", None)).await.unwrap();
    assert_eq!(kit.principals().by_token(&again).await.unwrap().map(|one| one.id), Some(bia.id));
    let stranger = kit.principals().sign_in(&who("provider|2", "leo@x.test", "Leo", None)).await.unwrap_err();
    assert_eq!((stranger.status(), stranger.to_string().as_str()), (403, "leo@x.test has no access to this wiki. Ask its owner."));
    let unnamed = kit.principals().sign_in(&who("provider|3", "", "", None)).await.unwrap_err();
    assert_eq!(
        unnamed.to_string(),
        "This identity has no access to this wiki. Ask its owner, and check that the provider confirms your email."
    );
    // With a role for whoever the provider names, a stranger gets an access, and a second one with the same name too.
    let leo = kit.principals().sign_in(&who("provider|2", "leo@x.test", "Leo", Some(Role::Reader))).await.unwrap();
    let leo = kit.principals().by_token(&leo).await.unwrap().unwrap();
    assert_eq!((leo.name.as_str(), leo.role), ("Leo", Role::Reader));
    let other = kit.principals().sign_in(&who("provider|4", "leo2@x.test", "Leo", Some(Role::Reader))).await.unwrap();
    assert_eq!(kit.principals().by_token(&other).await.unwrap().unwrap().name, "Leo (leo2@x.test)");
    // A revoked access stays refused.
    kit.principals().revoke(leo.id).await.unwrap();
    assert_eq!(kit.principals().sign_in(&who("provider|2", "leo@x.test", "Leo", Some(Role::Reader))).await.unwrap_err().status(), 403);
}
