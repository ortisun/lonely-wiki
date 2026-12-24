//! Groups and the rules of folders: the tests of `apps/server/test/groups.test.ts` as far as
//! the principals own them. A rule is kept and listed here. What a rule then hides or protects
//! in the documents is tested with `view` and `wiki`: `docs/server-in-rust.md` lists the tests
//! that wait.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::collections::HashMap;

use kit::Kit;
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::principals::{Kind, Limits, Mode, Principal, Role};
use serde_json::{Value, json};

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
    // asked of the principals. The documents are written as rows, since `wiki` is not built.
    let people = People::new().await;
    let db = people.kit.db();
    let document: i32 =
        db.one("insert into documents (path, path_key, kind, title) values ('People/Salaries.md', 'people/salaries.md', 'page', 'Salaries') returning id", &[]).await.unwrap().get("id");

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
    db.execute("update documents set path = 'Pay/What we pay.md', path_key = 'pay/what we pay.md' where id = $1", &[&document])
        .await
        .unwrap();
    people.kit.principals().close("Pay/What we pay.md", &[], &[], Mode::Write).await.unwrap();
    let rules = principals.closed().await.unwrap();
    assert_eq!(rules.len(), 1);
    assert_eq!((rules[0].path.as_str(), rules[0].page, rules[0].mode), ("Pay/What we pay.md", true, Mode::Write));
    assert_eq!(people.now("Eva").await.protected, ["pay/what we pay.md"]);
}
