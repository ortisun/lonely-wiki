//! The account of a person: the tests of `apps/server/test/accounts.test.ts` that need no
//! module beyond the principals. The two tests of `passwords` are beside the code, in
//! `src/passwords.rs`. `docs/server-in-rust.md` lists the tests of that file that wait.
//!
//! Where the TypeScript asks `/api/me` to know whether a session is open, these ask
//! `/api/people`, which only a person who signed in reads: `/api/me` is not built yet.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use kit::{GOOD, Kit};
use lonely_wiki_server::principals::{Kind, Role};
use serde_json::json;

#[tokio::test]
async fn sending_email_is_refused_when_the_installation_named_no_server() {
    // The part of "says that it sends no email when the installation named no server" that
    // the principals answer. `/api/forgot` and `/api/sign-in` wait for `mail` and `shell`.
    let kit = Kit::new().await;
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
    assert_eq!((&me["role"], &me["email"], &me["has_password"]), (&json!("owner"), &json!("ana@x.test"), &json!(true)));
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
async fn a_visitor_passes_only_once_the_owner_opens_the_wiki_and_not_after_it_closes() {
    // The part of "reads nothing until the owner opens the wiki, and nothing after it closes"
    // that the sign-in answers. `/api/documents` is not built, so a visitor who passes gets
    // the 404 of an address that the API does not have, where a stranger gets 401.
    let kit = Kit::new().await;
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    assert_eq!(kit.ask("GET", "/api/documents", "", None).await.status, 401);
    assert_eq!(kit.ask("POST", "/api/visitors", "", Some(json!({ "on": true }))).await.status, 401);
    assert_eq!(kit.ask("POST", "/api/visitors", &owner, Some(json!({ "on": true }))).await.status, 200);
    let passed = kit.ask("GET", "/api/documents", "", None).await;
    assert_eq!((passed.status, passed.error().as_str()), (404, "There is no such address in the API."));
    // A visitor only reads: what is not in the list for visitors still asks for a sign-in.
    assert_eq!(kit.ask("GET", "/api/people", "", None).await.status, 401);
    assert_eq!(kit.ask("GET", "/api/access", "", None).await.status, 401);
    assert_eq!(kit.ask("POST", "/api/visitors", "", Some(json!({ "on": false }))).await.status, 401);
    assert_eq!(kit.ask("GET", "/api/access", &owner, None).await.json()["visitors"], json!(true));
    kit.ask("POST", "/api/visitors", &owner, Some(json!({ "on": false }))).await;
    assert_eq!(kit.ask("GET", "/api/documents", "", None).await.status, 401);
    let nobody = kit.principals().account(0).await.unwrap();
    assert_eq!(
        json!(nobody),
        json!({ "email": null, "has_password": false, "mail": "off", "language": "en", "second_factor": false, "recovery_codes": 0 })
    );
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
    // through `/api/session`. The message itself waits for `mail`.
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
    // What `oidc.finish` of the TypeScript asks of the principals. The flow itself waits for `oidc`.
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
