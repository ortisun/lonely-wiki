//! Groups, a rule for one page, and a folder that only some people change:
//! `apps/server/test/groups.test.ts`, one test for one, and before them what the principals
//! answer of the same rules.
//!
//! As in the tests of the closed folders, everything goes through the addresses that a browser
//! calls. `/api/document` is not built, since it joins modules that are not: where the
//! TypeScript asks it, these tests ask the view of the same person, the principals and
//! `may_publish` what the address asks them.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::collections::HashMap;

use kit::Kit;
use lonely_wiki_core::js::encode_uri_component;
use lonely_wiki_server::principals::{Kind, Limits, Mode, NewPrincipal, Principal, Role};
use lonely_wiki_server::view;
use lonely_wiki_server::wiki::may_publish;
use serde_json::{Value, json};

fn write(path: &str, content: &str, base: Option<i64>) -> Value {
    json!({ "action": "write", "path": path, "content": content, "base_revision": base })
}

/// The people of `groups.test.ts`: Ana owns the wiki, Eva and Bia edit, Caio proposes, Rui reads.
struct People {
    kit: Kit,
    token: HashMap<&'static str, String>,
    who: HashMap<&'static str, Principal>,
}

impl People {
    async fn new() -> Self {
        let kit = Kit::new().await;
        let (mut token, mut who) = (HashMap::new(), HashMap::new());
        for (name, role) in
            [("Ana", Role::Owner), ("Eva", Role::Editor), ("Bia", Role::Editor), ("Caio", Role::Proposer), ("Rui", Role::Reader)]
        {
            let (principal, made) = kit.create(name, Kind::Person, role, None).await;
            token.insert(name, made);
            who.insert(name, principal);
        }
        Self { kit, token, who }
    }

    fn id(&self, name: &str) -> i32 {
        self.who[name].id
    }

    async fn ask(&self, who: &str, path: &str, body: Option<Value>) -> kit::Answer {
        self.kit.bearer(&self.token[who], path, body).await
    }

    async fn delete(&self, who: &str, path: &str) -> kit::Answer {
        self.kit.bearer_as("DELETE", &self.token[who], path, Some(json!({}))).await
    }

    async fn access(&self) -> Value {
        self.ask("Ana", "/api/access", None).await.json()
    }

    async fn group(&self, name: &str, members: &[&str]) -> i64 {
        let members: Vec<i32> = members.iter().map(|one| self.id(one)).collect();
        self.ask("Ana", "/api/groups", Some(json!({ "name": name, "members": members }))).await.json()["id"].as_i64().unwrap()
    }

    async fn publish(&self, who: &str, edits: Value) -> kit::Answer {
        self.ask(who, "/api/changes", Some(json!({ "message": "x", "publish": true, "edits": edits }))).await
    }

    async fn propose(&self, who: &str, edits: Value) -> kit::Answer {
        self.ask(who, "/api/changes", Some(json!({ "message": "x", "publish": false, "edits": edits }))).await
    }

    /// `revisionOf` of the TypeScript: the current revision of a document, as the owner reads it.
    async fn revision_of(&self, path: &str) -> i64 {
        self.ask("Ana", &format!("/api/history?path={}", encode_uri_component(path)), None).await.json()[0]["id"].as_i64().unwrap()
    }

    /// What `/api/document` answers of the document itself: the status, and the document.
    async fn document(&self, who: &str, path: &str) -> (u16, Value) {
        let view = view::of(&self.kit.state, self.now(who).await).await.unwrap();
        match view.read(path).await {
            Ok(document) => (200, document),
            Err(refused) => (refused.status(), refused.body()),
        }
    }

    /// What `/api/document` says of who changes a document: `may_publish` and `limits`.
    async fn rights(&self, who: &str, path: &str) -> (bool, Limits) {
        (may_publish(&self.now(who).await, &[path]), self.kit.principals().limits(path).await.unwrap())
    }

    async fn rules(&self) -> Value {
        self.access().await["closed"].clone()
    }

    /// The principal as the wiki reads them now, with what is protected from them.
    async fn now(&self, name: &str) -> Principal {
        self.kit.principals().by_token(&self.token[name]).await.unwrap().unwrap()
    }
}

#[tokio::test]
async fn a_group_is_made_renamed_given_other_members_and_removed_by_the_owner_only() {
    let people = People::new().await;
    let (eva, caio, bia) = (people.id("Eva"), people.id("Caio"), people.id("Bia"));
    assert_eq!(people.ask("Eva", "/api/groups", Some(json!({ "name": "People team", "members": [] }))).await.status, 403);
    let made = people.ask("Ana", "/api/groups", Some(json!({ "name": " People team ", "members": [eva, caio, 9999] }))).await;
    assert_eq!(made.status, 200);
    let number = made.json()["id"].as_i64().unwrap();
    assert_eq!(made.json(), json!({ "id": number }));
    assert_eq!(people.access().await["groups"], json!([{ "id": number, "name": "People team", "members": [eva, caio] }]));

    let taken = people.ask("Ana", "/api/groups", Some(json!({ "name": "people TEAM", "members": [] }))).await;
    assert_eq!((taken.status, taken.error().as_str()), (409, "Another group is named people TEAM."));
    let empty = people.ask("Ana", "/api/groups", Some(json!({ "name": "  ", "members": [] }))).await;
    assert_eq!((empty.status, empty.error().as_str()), (400, "The name of a group needs 1 to 80 characters."));

    let address = format!("/api/groups/{number}");
    assert_eq!(people.ask("Ana", &address, Some(json!({ "name": "People", "members": [bia] }))).await.status, 200);
    assert_eq!(people.access().await["groups"], json!([{ "id": number, "name": "People", "members": [bia] }]));

    assert_eq!(people.delete("Eva", &address).await.status, 403);
    assert_eq!(people.delete("Ana", &address).await.status, 200);
    assert_eq!(people.access().await["groups"], json!([]));
    let gone = people.delete("Ana", &address).await;
    assert_eq!((gone.status, gone.error().as_str()), (404, "There is no such group."));
    // Another name for a group that is gone is 404, and a body that is not a group is 400.
    assert_eq!(people.ask("Ana", &address, Some(json!({ "name": "Again", "members": [] }))).await.status, 404);
    let wrong = people.ask("Ana", "/api/groups", Some(json!({ "name": "x", "members": [1.5] }))).await;
    assert_eq!((wrong.status, wrong.error().as_str()), (400, "The request is not valid: Invalid input: expected int, received number"));
}

#[tokio::test]
async fn a_closed_folder_is_read_through_the_members_of_a_group_and_stops_when_someone_leaves_it() {
    // The rule of "reads a closed folder through its members, and stops when someone leaves
    // it", asked of the principals: `hidden` is what a view then leaves out of every answer.
    let people = People::new().await;
    let team = people.group("People team", &["Eva"]).await;
    let closed =
        people.ask("Ana", "/api/closed", Some(json!({ "folder": "people", "readers": [people.id("Caio")], "groups": [team] }))).await;
    assert_eq!(closed.status, 200);
    let rules = people.access().await["closed"].clone();
    let id = rules[0]["id"].as_i64().unwrap();
    assert_eq!(
        rules,
        json!([{ "id": id, "path": "people/", "page": false, "mode": "read", "readers": [people.id("Caio")], "groups": [team] }])
    );

    let principals = people.kit.principals();
    let hidden = async |name: &str| principals.hidden(&people.who[name]).await.unwrap();
    assert_eq!(hidden("Eva").await, Vec::<String>::new());
    assert_eq!(hidden("Caio").await, Vec::<String>::new());
    assert_eq!(hidden("Ana").await, Vec::<String>::new());
    assert_eq!(hidden("Bia").await, ["people/"]);
    assert_eq!(principals.hidden(&Principal::visitor()).await.unwrap(), ["people/"]);
    assert_eq!(principals.limits("People/Salaries.md").await.unwrap(), Limits { read: true, write: false });
    assert_eq!(principals.limits("Open.md").await.unwrap(), Limits { read: false, write: false });

    people.ask("Ana", &format!("/api/groups/{team}"), Some(json!({ "name": "People team", "members": [people.id("Bia")] }))).await;
    assert_eq!(hidden("Eva").await, ["people/"]);
    assert_eq!(hidden("Bia").await, Vec::<String>::new());

    // A group that is removed opens nothing: the folder stays closed to its members.
    people.delete("Ana", &format!("/api/groups/{team}")).await;
    assert_eq!(hidden("Bia").await, ["people/"]);
    let rules = people.access().await["closed"].clone();
    assert_eq!(
        (&rules[0]["path"], &rules[0]["readers"], &rules[0]["groups"]),
        (&json!("people/"), &json!([people.id("Caio")]), &json!([]))
    );
}

#[tokio::test]
async fn a_rule_is_one_for_each_path_and_is_refused_for_a_page_that_the_wiki_does_not_have() {
    let people = People::new().await;
    let refused = people.ask("Ana", "/api/closed", Some(json!({ "folder": "People/Nothing.md", "readers": [] }))).await;
    assert_eq!(
        (refused.status, refused.error().as_str()),
        (404, "The wiki has no document `People/Nothing.md`. A rule is for a document that exists, or for a folder.")
    );
    assert_eq!(people.ask("Eva", "/api/closed", Some(json!({ "folder": "people", "readers": [] }))).await.status, 403);
    for (folder, error) in [("  ", "`  ` is not a folder of the wiki."), ("../x", "`../x` is not a folder of the wiki.")] {
        let refused = people.ask("Ana", "/api/closed", Some(json!({ "folder": folder, "readers": [] }))).await;
        assert_eq!((refused.status, refused.error().as_str()), (400, error));
    }

    people.ask("Ana", "/api/closed", Some(json!({ "folder": "/People/", "readers": [] }))).await;
    people.ask("Ana", "/api/closed", Some(json!({ "folder": "people", "readers": [people.id("Eva"), 9999], "mode": "write" }))).await;
    let rules = people.access().await["closed"].clone();
    let id = rules[0]["id"].as_i64().unwrap();
    // The folder keeps the name that it was first given, and the rule is the last one.
    assert_eq!(
        rules,
        json!([{ "id": id, "path": "People/", "page": false, "mode": "write", "readers": [people.id("Eva")], "groups": [] }])
    );

    // What only some change is protected from everyone else, whatever their role, but the owner.
    assert_eq!(people.now("Bia").await.protected, ["people/"]);
    assert_eq!(people.now("Eva").await.protected, Vec::<String>::new());
    assert_eq!(people.now("Ana").await.protected, Vec::<String>::new());
    assert_eq!(people.kit.principals().hidden(&people.who["Bia"]).await.unwrap(), Vec::<String>::new());
    assert_eq!(people.kit.principals().limits("people/Leave.md").await.unwrap(), Limits { read: false, write: true });

    assert_eq!(people.delete("Eva", &format!("/api/closed/{id}")).await.status, 403);
    assert_eq!(people.delete("Ana", &format!("/api/closed/{id}")).await.status, 200);
    assert_eq!(people.access().await["closed"], json!([]));
    let gone = people.delete("Ana", &format!("/api/closed/{id}")).await;
    assert_eq!((gone.status, gone.error().as_str()), (404, "There is no such rule."));
}

#[tokio::test]
async fn a_rule_for_one_page_follows_the_page_when_it_moves() {
    // The rule of "closes that page and no other" and of "follows the page when it moves",
    // asked of the principals.
    let people = People::new().await;
    assert_eq!(people.publish("Ana", json!([write("People/Salaries.md", "# Salaries\n", None)])).await.status, 200);

    let closed = people.ask("Ana", "/api/closed", Some(json!({ "folder": "people/salaries.md", "readers": [people.id("Bia")] }))).await;
    assert_eq!(closed.status, 200, "{}", closed.text());
    let rules = people.access().await["closed"].clone();
    assert_eq!(
        (&rules[0]["path"], &rules[0]["page"], &rules[0]["mode"], &rules[0]["readers"]),
        (&json!("People/Salaries.md"), &json!(true), &json!("read"), &json!([people.id("Bia")]))
    );
    let principals = people.kit.principals();
    assert_eq!(principals.hidden(&people.who["Eva"]).await.unwrap(), ["people/salaries.md"]);
    assert_eq!(principals.hidden(&people.who["Bia"]).await.unwrap(), Vec::<String>::new());
    assert_eq!(principals.limits("People/Salaries.md").await.unwrap(), Limits { read: true, write: false });
    assert_eq!(principals.limits("People/Salaries.md.md").await.unwrap(), Limits { read: false, write: false });
    assert_eq!(principals.limits("People/Team.md").await.unwrap(), Limits { read: false, write: false });

    // The page moves, and the rule is about where it is now. A second rule for it is the same rule.
    let moved = json!([{ "action": "write", "path": "People/Salaries.md", "new_path": "Pay/What we pay.md", "base_revision": 1 }]);
    assert_eq!(people.publish("Ana", moved).await.status, 200);
    people.kit.principals().close("Pay/What we pay.md", &[], &[], Mode::Write).await.unwrap();
    let rules = principals.closed().await.unwrap();
    assert_eq!(rules.len(), 1);
    assert_eq!((rules[0].path.as_str(), rules[0].page, rules[0].mode), ("Pay/What we pay.md", true, Mode::Write));
    assert_eq!(people.now("Eva").await.protected, ["pay/what we pay.md"]);
}

// ---------------------------------------------------------------------------------------------
// The tests of `groups.test.ts` with the documents.
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn a_group_reads_a_closed_folder_through_its_members_and_stops_when_someone_leaves_it() {
    let people = People::new().await;
    people.publish("Ana", json!([write("People/Salaries.md", "# Salaries\n\nSECRET words.\n", None)])).await;
    let team = people.group("People team", &["Eva"]).await;
    let closed =
        people.ask("Ana", "/api/closed", Some(json!({ "folder": "people", "readers": [people.id("Caio")], "groups": [team] }))).await;
    assert_eq!(closed.status, 200);
    let rule = people.rules().await[0].clone();
    assert_eq!(
        (&rule["path"], &rule["page"], &rule["mode"], &rule["readers"], &rule["groups"]),
        (&json!("people/"), &json!(false), &json!("read"), &json!([people.id("Caio")]), &json!([team]))
    );

    assert_eq!(people.document("Eva", "People/Salaries.md").await.0, 200);
    assert_eq!(people.document("Caio", "People/Salaries.md").await.0, 200);
    assert_eq!(people.document("Bia", "People/Salaries.md").await.0, 404);
    assert!(!people.ask("Bia", "/api/search?q=secret", None).await.text().contains("Salaries"));
    assert!(people.ask("Eva", "/api/search?q=secret", None).await.text().contains("Salaries"));

    people.ask("Ana", &format!("/api/groups/{team}"), Some(json!({ "name": "People team", "members": [people.id("Bia")] }))).await;
    assert_eq!(people.document("Eva", "People/Salaries.md").await.0, 404);
    assert_eq!(people.document("Bia", "People/Salaries.md").await.0, 200);

    // Who follows the wiki is told of a change there only when they read it, by a group too.
    for who in ["Bia", "Rui"] {
        assert_eq!(people.ask(who, "/api/follow", Some(json!({ "folder": "", "on": true }))).await.status, 200);
    }
    let next = write("People/Salaries.md", "# Salaries\n\nSECRET and new words.\n", Some(people.revision_of("People/Salaries.md").await));
    assert_eq!(people.publish("Ana", json!([next])).await.status, 200);
    let told = people.ask("Bia", "/api/notices", None).await.json();
    assert_eq!((told.as_array().unwrap().len(), &told[0]["path"]), (1, &json!("People/Salaries.md")));
    assert_eq!(people.ask("Rui", "/api/notices", None).await.json(), json!([]));

    // A group that is removed opens nothing: the folder stays closed to its members.
    people.delete("Ana", &format!("/api/groups/{team}")).await;
    assert_eq!(people.document("Bia", "People/Salaries.md").await.0, 404);
    let rule = people.rules().await[0].clone();
    assert_eq!((&rule["path"], &rule["readers"], &rule["groups"]), (&json!("people/"), &json!([people.id("Caio")]), &json!([])));
}

/// `beforeEach` of "a rule for one page".
async fn pages() -> People {
    let people = People::new().await;
    let edits = json!([
        write("open.md", "# Open\n\nSee [[Salaries]].", None),
        write("People/Salaries.md", "# Salaries\n\nSECRET words.\n", None),
        write("People/Salaries.md.md", "# Not it\n", None),
        write("People/Team.md", "# Team\n", None),
    ]);
    assert_eq!(people.publish("Ana", edits).await.status, 200);
    people
}

#[tokio::test]
async fn a_rule_for_one_page_closes_that_page_and_no_other_in_every_answer() {
    let people = pages().await;
    let closed = people.ask("Ana", "/api/closed", Some(json!({ "folder": "people/salaries.md", "readers": [people.id("Bia")] }))).await;
    assert_eq!(closed.status, 200);
    let rule = people.rules().await[0].clone();
    assert_eq!(
        (&rule["path"], &rule["page"], &rule["mode"], &rule["readers"]),
        (&json!("People/Salaries.md"), &json!(true), &json!("read"), &json!([people.id("Bia")]))
    );

    let secret = |text: &str| text.contains("SECRET") || text.contains("\"title\":\"Salaries\"");
    for path in ["/api/documents", "/api/search?q=secret", "/api/graph"] {
        let answer = people.ask("Eva", path, None).await;
        assert_eq!(answer.status, 200, "{path}");
        assert!(!secret(&answer.text()), "{path}");
    }
    let export = people.ask("Eva", "/api/export", None).await;
    assert_eq!(export.status, 200);
    let archive = String::from_utf8_lossy(&export.bytes).into_owned();
    assert!(archive.contains("People/Team.md") && archive.contains("People/Salaries.md.md") && !archive.contains("People/Salaries.mdPK"));
    // `/api/document?path=open.md`, with what it says of the link to the closed page.
    let (status, open) = people.document("Eva", "open.md").await;
    let eva = view::of(&people.kit.state, people.now("Eva").await).await.unwrap();
    let links = eva.outgoing(i32::try_from(open["id"].as_i64().unwrap()).unwrap()).await.unwrap();
    assert_eq!(status, 200);
    assert!(!secret(&json!([open, links]).to_string()));
    assert_eq!(people.document("Eva", "People/Salaries.md").await.0, 404);
    assert_eq!(people.document("Eva", "People/Team.md").await.0, 200);
    assert_eq!(people.document("Eva", "People/Salaries.md.md").await.0, 200);
    let (status, seen) = people.document("Bia", "People/Salaries.md").await;
    assert_eq!((status, &seen["path"]), (200, &json!("People/Salaries.md")));
    assert_eq!(people.rights("Bia", "People/Salaries.md").await.1, Limits { read: true, write: false });
    // A path that the wiki has is read as it was asked, even when the same path with `.md` exists too.
    assert_eq!(people.document("Ana", "People/Salaries.md").await.1["title"], "Salaries");
}

#[tokio::test]
async fn a_rule_for_one_page_follows_the_page_when_it_moves_with_the_documents() {
    let people = pages().await;
    people.ask("Ana", "/api/closed", Some(json!({ "folder": "People/Salaries.md", "readers": [] }))).await;
    let moves = json!([{
        "action": "write", "path": "People/Salaries.md", "new_path": "Pay/What we pay.md",
        "base_revision": people.revision_of("People/Salaries.md").await,
    }]);
    let moved = people.publish("Ana", moves).await;
    assert_eq!(moved.status, 200, "{}", moved.text());
    let rule = people.rules().await[0].clone();
    assert_eq!((&rule["path"], &rule["page"]), (&json!("Pay/What we pay.md"), &json!(true)));
    assert_eq!(people.document("Eva", "Pay/What we pay.md").await.0, 404);
    let documents = people.ask("Eva", "/api/documents", None).await.text();
    assert!(!documents.contains("What we pay") && !documents.contains("Salaries.md\""), "{documents}");
}

#[tokio::test]
async fn a_rule_for_one_page_is_refused_for_a_page_that_the_wiki_does_not_have_and_is_one_rule_for_each_page() {
    let people = pages().await;
    assert_eq!(people.ask("Ana", "/api/closed", Some(json!({ "folder": "People/Nothing.md", "readers": [] }))).await.status, 404);
    people.ask("Ana", "/api/closed", Some(json!({ "folder": "People/Salaries.md", "readers": [] }))).await;
    people.ask("Ana", "/api/closed", Some(json!({ "folder": "people/salaries.md", "readers": [people.id("Eva")], "mode": "write" }))).await;
    let rules = people.rules().await;
    assert_eq!(rules.as_array().unwrap().len(), 1);
    assert_eq!(
        (&rules[0]["path"], &rules[0]["mode"], &rules[0]["readers"]),
        (&json!("People/Salaries.md"), &json!("write"), &json!([people.id("Eva")]))
    );
    assert_eq!(people.delete("Ana", &format!("/api/closed/{}", rules[0]["id"])).await.status, 200);
    assert_eq!(people.rules().await, json!([]));
}

/// `beforeEach` of "a folder that only some people change". Gives the people and the group.
async fn policies() -> (People, i64) {
    let people = People::new().await;
    let edits = json!([write("Policies/Leave.md", "# Leave\n\nTwenty days.\n", None), write("open.md", "# Open\n", None)]);
    assert_eq!(people.publish("Ana", edits).await.status, 200);
    let team = people.group("People team", &["Bia"]).await;
    let rule = json!({ "folder": "policies", "readers": [], "groups": [team], "mode": "write" });
    assert_eq!(people.ask("Ana", "/api/closed", Some(rule)).await.status, 200);
    (people, team)
}

#[tokio::test]
async fn a_folder_that_only_some_people_change_is_read_by_everyone() {
    let (people, _) = policies().await;
    for who in ["Eva", "Bia", "Caio", "Rui"] {
        assert_eq!(people.document(who, "Policies/Leave.md").await.0, 200, "{who}");
    }
    assert!(people.ask("Eva", "/api/search?q=twenty", None).await.text().contains("Leave"));
}

#[tokio::test]
async fn a_folder_that_only_some_people_change_is_changed_by_the_owner_and_by_whom_the_rule_names_and_proposed_by_the_others() {
    let (people, _) = policies().await;
    let revision = people.revision_of("Policies/Leave.md").await;
    let refused = people.publish("Eva", json!([write("Policies/Leave.md", "# Leave\n\nThirty days.\n", Some(revision))])).await;
    assert_eq!(refused.status, 403);
    assert!(refused.text().contains("Only some people change `Policies/Leave.md`. Propose the change instead"), "{}", refused.text());
    assert_eq!(people.publish("Eva", json!([write("Policies/New.md", "# New\n", None)])).await.status, 403);
    let moves = json!([{ "action": "write", "path": "open.md", "new_path": "Policies/open.md", "base_revision": people.revision_of("open.md").await }]);
    assert_eq!(people.publish("Eva", moves).await.status, 403);
    assert_eq!(
        people.publish("Eva", json!([{ "action": "delete", "path": "Policies/Leave.md", "base_revision": revision }])).await.status,
        403
    );
    assert_ne!(people.ask("Eva", &format!("/api/revisions/{revision}/restore"), Some(json!({}))).await.status, 200);

    assert_eq!(people.rights("Eva", "Policies/Leave.md").await, (false, Limits { read: false, write: true }));
    assert_eq!(people.rights("Bia", "Policies/Leave.md").await, (true, Limits { read: false, write: true }));
    assert_eq!(people.rights("Eva", "open.md").await, (true, Limits { read: false, write: false }));

    assert_eq!(
        people.publish("Bia", json!([write("Policies/Leave.md", "# Leave\n\nTwenty-two days.\n", Some(revision))])).await.status,
        200
    );
    let now = people.revision_of("Policies/Leave.md").await;
    assert_eq!(people.publish("Ana", json!([write("Policies/Leave.md", "# Leave\n\nTwenty-five days.\n", Some(now))])).await.status, 200);
}

#[tokio::test]
async fn a_folder_that_only_some_people_change_has_its_proposals_decided_by_whom_the_rule_names() {
    let (people, _) = policies().await;
    let revision = people.revision_of("Policies/Leave.md").await;
    let proposed = people.propose("Eva", json!([write("Policies/Leave.md", "# Leave\n\nThirty days.\n", Some(revision))])).await;
    assert_eq!(proposed.status, 200);
    let change = proposed.json()["id"].clone();
    for decision in ["approve", "reject"] {
        let refused = people.ask("Eva", &format!("/api/changes/{change}/{decision}"), Some(json!({ "note": "" }))).await;
        assert_eq!(refused.status, 403, "{decision}");
        assert!(refused.text().contains("Only some people change `Policies/Leave.md`. One of them decides"), "{}", refused.text());
    }
    assert_eq!(people.ask("Bia", &format!("/api/changes/{change}/approve"), Some(json!({ "note": "" }))).await.status, 200);
    assert!(people.document("Rui", "Policies/Leave.md").await.1["content"].as_str().unwrap().contains("Thirty days"));
}

#[tokio::test]
async fn a_folder_that_only_some_people_change_gives_nobody_more_than_their_role() {
    let (people, _) = policies().await;
    let rule = json!({ "folder": "policies", "readers": [people.id("Caio"), people.id("Rui")], "groups": [], "mode": "write" });
    people.ask("Ana", "/api/closed", Some(rule)).await;
    let revision = people.revision_of("Policies/Leave.md").await;
    assert_eq!(people.publish("Caio", json!([write("Policies/Leave.md", "# Leave\n\nForty days.\n", Some(revision))])).await.status, 403);
    assert_eq!(people.propose("Caio", json!([write("Policies/Leave.md", "# Leave\n\nForty days.\n", Some(revision))])).await.status, 200);
    assert_eq!(people.propose("Rui", json!([write("Policies/Leave.md", "# Leave\n\nFifty days.\n", Some(revision))])).await.status, 403);
}

#[tokio::test]
async fn a_folder_that_only_some_people_change_tells_an_agent_that_it_proposes_there() {
    let (mut people, _) = policies().await;
    let agent = people
        .kit
        .principals()
        .create(&NewPrincipal {
            name: "Bot".to_owned(),
            kind: Kind::Agent,
            role: Role::Proposer,
            publish_under: vec!["policies/".to_owned(), "notes/".to_owned()],
            email: None,
        })
        .await
        .unwrap();
    people.token.insert("Bot", agent.token);
    assert_eq!(people.publish("Bot", json!([write("notes/A.md", "# A\n", None)])).await.status, 200);
    assert_eq!(people.publish("Bot", json!([write("Policies/B.md", "# B\n", None)])).await.status, 403);
    assert_eq!(people.propose("Bot", json!([write("Policies/B.md", "# B\n", None)])).await.status, 200);
}
