//! The favorites of each person: the three tests of "favorites" in
//! `apps/server/test/own.test.ts`, one for one, and then a test for each refusal of
//! `favorites.ts` and of its two addresses that the TypeScript tests leave out.
//!
//! Everything goes through the addresses that a browser calls. Where the TypeScript reads a
//! document at `/api/document`, which belongs to `shell`, these tests ask the view of the owner.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;
mod own;

use kit::Answer;
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::favorites;
use own::{World, deletes, moves, world, write};
use serde_json::{Value, json};

/// `beforeEach` of "favorites".
async fn filled() -> World {
    let world = world().await;
    world
        .publish(&world.owner, json!([write("Home.md", "# Home"), write("Clearing.md", "# Clearing"), write("staff/Pay.md", "salary")]))
        .await;
    world
}

impl World {
    /// `mark(token, path, on)` of `own.test.ts`.
    async fn mark(&self, token: &str, path: &str, on: bool) -> Answer {
        self.ask(token, "/api/favorite", Some(json!({ "path": path, "on": on }))).await
    }

    /// `ids(token)` of `own.test.ts`.
    async fn ids(&self, token: &str) -> Value {
        let answer = self.ask(token, "/api/favorites", None).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer.json()
    }
}

// ---------------------------------------------------------------------------------------------
// favorites

#[tokio::test]
async fn belong_to_each_person_on_and_off() {
    let world = filled().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    let (home, clearing) = (world.read("Home.md").await, world.read("Clearing.md").await);
    assert_eq!(world.ids(eva).await, json!([]));
    assert_eq!(world.mark(eva, "Home.md", true).await.status, 200);
    world.mark(eva, "Clearing.md", true).await;
    world.mark(eva, "Clearing.md", true).await;
    world.mark(owner, "Clearing.md", true).await;
    // The numbers come in their order, and `home` was written first.
    assert_eq!(world.ids(eva).await, json!([home["id"], clearing["id"]]));
    assert_eq!(world.ids(owner).await, json!([clearing["id"]]));
    world.mark(eva, "Home.md", false).await;
    assert_eq!(world.ids(eva).await, json!([clearing["id"]]));
}

#[tokio::test]
async fn drop_a_deleted_document_and_one_the_person_no_longer_reads() {
    let world = filled().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    let (home, pay) = (world.read("Home.md").await, world.read("staff/Pay.md").await);
    world.mark(eva, "Home.md", true).await;
    world.mark(eva, "staff/Pay.md", true).await;
    assert_eq!(world.ids(eva).await, json!([home["id"], pay["id"]]));
    world.close("staff", &[]).await;
    assert_eq!(world.ids(eva).await, json!([home["id"]]));
    assert_eq!(world.mark(eva, "staff/Pay.md", true).await.status, 404);
    world.close("staff", &[world.eva_id]).await;
    assert_eq!(world.ids(eva).await, json!([home["id"], pay["id"]]));
    world.publish(owner, json!([deletes("Home.md", &home["revision"])])).await;
    assert_eq!(world.ids(eva).await, json!([pay["id"]]));
    assert_eq!(world.mark(eva, "Home.md", true).await.status, 409);
    assert_eq!(world.mark(eva, "Nowhere.md", true).await.status, 404);
}

#[tokio::test]
async fn are_not_for_a_visitor_or_an_agent() {
    let world = filled().await;
    let (owner, agent) = (world.owner.as_str(), world.agent.as_str());
    assert_eq!(world.ask(owner, "/api/visitors", Some(json!({ "on": true }))).await.status, 200);
    assert_eq!(world.ask("", "/api/favorites", None).await.status, 401);
    assert_eq!(world.mark("", "Home.md", true).await.status, 401);
    assert_eq!(world.ask(agent, "/api/favorites", None).await.status, 403);
    assert_eq!(world.mark(agent, "Home.md", true).await.status, 403);
}

// ---------------------------------------------------------------------------------------------
// What the tests of the TypeScript leave out.

#[tokio::test]
async fn says_why_each_mark_is_refused() {
    let world = filled().await;
    let (owner, eva, agent) = (world.owner.as_str(), world.eva.as_str(), world.agent.as_str());
    let home = world.read("Home.md").await;
    world.mark(eva, "Home.md", true).await;
    world.close("staff", &[]).await;
    world.publish(owner, json!([deletes("Home.md", &home["revision"])])).await;

    // A deleted document: the words name the path that the document has, not the one asked.
    let deleted = world.mark(eva, "home", true).await;
    assert_eq!((deleted.status, deleted.json()), (409, json!({ "error": "`Home.md` was deleted. Restore it from its history first." })));
    // The mark of a deleted document is taken away without a word: it was not shown already.
    let taken = world.mark(eva, "Home.md", false).await;
    assert_eq!((taken.status, taken.json()), (200, json!({})));
    let rows = world.kit.db().query("select 1 from favorites", &[]).await.unwrap();
    assert!(rows.is_empty());

    // What the person does not read answers as what does not exist, on and off.
    for on in [true, false] {
        let closed = world.mark(eva, "staff/Pay.md", on).await;
        assert_eq!((closed.status, closed.json()), (404, json!({ "error": "There is no document at `staff/Pay.md`." })), "{on}");
        let nowhere = world.mark(eva, "Nowhere.md", on).await;
        assert_eq!((nowhere.status, nowhere.json()), (404, json!({ "error": "There is no document at `Nowhere.md`." })), "{on}");
    }

    // Who is not a person who signed in, with the same words for a visitor of a public wiki
    // as for anybody: the two addresses are not among the ones a visitor may ask.
    let words = json!({ "error": "Only a person who signed in does this." });
    for answer in [
        world.ask(agent, "/api/favorites", None).await,
        world.mark(agent, "Home.md", true).await,
        world.mark(agent, "Home.md", false).await,
    ] {
        assert_eq!((answer.status, answer.json()), (403, words.clone()));
    }
    let nobody = json!({ "error": "Sign in first." });
    for public in [false, true] {
        world.ask(owner, "/api/visitors", Some(json!({ "on": public }))).await;
        for answer in [
            world.ask("", "/api/favorites", None).await,
            world.mark("", "Clearing.md", true).await,
            world.mark("", "Clearing.md", false).await,
        ] {
            assert_eq!((answer.status, answer.json()), (401, nobody.clone()), "{public}");
        }
    }
    // An agent never marks a closed document either: it is refused before the path is read.
    assert_eq!(world.mark(agent, "staff/Pay.md", true).await.status, 403);
}

#[tokio::test]
async fn refuses_a_body_that_is_not_a_mark_before_it_looks_at_who_asks() {
    let world = filled().await;
    let (eva, agent) = (world.eva.as_str(), world.agent.as_str());
    let wrong = [
        (json!({}), "The request is not valid: Invalid input: expected string, received undefined"),
        (json!({ "path": "Home.md" }), "The request is not valid: Invalid input: expected boolean, received undefined"),
        (json!({ "on": true }), "The request is not valid: Invalid input: expected string, received undefined"),
        (json!({ "path": 5, "on": true }), "The request is not valid: Invalid input: expected string, received number"),
        (json!({ "path": null, "on": true }), "The request is not valid: Invalid input: expected string, received null"),
        (json!({ "path": "Home.md", "on": "yes" }), "The request is not valid: Invalid input: expected boolean, received string"),
        (json!({ "path": "Home.md", "on": 1 }), "The request is not valid: Invalid input: expected boolean, received number"),
        (json!({ "path": ["Home.md"], "on": true }), "The request is not valid: Invalid input: expected string, received array"),
        (json!([]), "The request is not valid: Invalid input: expected object, received array"),
        (json!("Home.md"), "The request is not valid: Invalid input: expected object, received string"),
        (Value::Null, "The request is not valid: Invalid input: expected object, received null"),
    ];
    for (body, words) in wrong {
        // The body is read before the person, as in `app.ts`, so an agent hears of the body.
        for token in [eva, agent] {
            let refused = world.ask(token, "/api/favorite", Some(body.clone())).await;
            assert_eq!((refused.status, refused.error().as_str()), (400, words), "{body}");
        }
    }
    let not_json = world
        .kit
        .send(
            "POST",
            "/api/favorite",
            &[("content-type", "application/json"), ("authorization", &format!("Bearer {eva}"))],
            Some("{not json".to_owned()),
        )
        .await;
    assert_eq!((not_json.status, not_json.error().as_str()), (400, "The request is not JSON."));
    // A request that writes comes from the screens.
    let elsewhere = world
        .kit
        .send(
            "POST",
            "/api/favorite",
            &[("content-type", "text/plain"), ("authorization", &format!("Bearer {eva}"))],
            Some(json!({ "path": "Home.md", "on": true }).to_string()),
        )
        .await;
    assert_eq!((elsewhere.status, elsewhere.error().as_str()), (403, "The request does not come from the wiki."));
    // A key that the address does not know is dropped, and nothing was marked by the refusals.
    assert_eq!(world.ask(eva, "/api/favorite", Some(json!({ "path": "Home.md", "on": true, "other": 1 }))).await.status, 200);
    assert_eq!(world.ids(eva).await, json!([world.read("Home.md").await["id"]]));
    // The addresses take one method each.
    assert_eq!(world.kit.bearer_as("POST", eva, "/api/favorites", Some(json!({}))).await.status, 404);
    assert_eq!(world.ask(eva, "/api/favorite", None).await.status, 404);
}

#[tokio::test]
async fn follow_a_document_that_moves_and_find_it_by_any_spelling_of_its_path() {
    let world = filled().await;
    let (owner, eva) = (world.owner.as_str(), world.eva.as_str());
    let clearing = world.read("Clearing.md").await;
    // Without its `.md`, and in another case: the view finds the document as it finds a page.
    assert_eq!(world.mark(eva, "clearing", true).await.status, 200);
    assert_eq!(world.ids(eva).await, json!([clearing["id"]]));
    world.publish(owner, json!([moves("Clearing.md", "process/The clearing.md", &clearing["revision"])])).await;
    assert_eq!(world.ids(eva).await, json!([clearing["id"]]));
    // The path that it had still names it.
    assert_eq!(world.mark(eva, "Clearing.md", false).await.status, 200);
    assert_eq!(world.ids(eva).await, json!([]));
    // It moves into a folder that the person does not read, and comes back out of it.
    world.mark(eva, "process/The clearing.md", true).await;
    world.close("process", &[]).await;
    assert_eq!(world.ids(eva).await, json!([]));
    let moved = world.read("process/The clearing.md").await;
    world.publish(owner, json!([moves("process/The clearing.md", "Clearing.md", &moved["revision"])])).await;
    assert_eq!(world.ids(eva).await, json!([clearing["id"]]));
}

#[tokio::test]
async fn keeps_a_mark_for_one_person_and_one_document_and_nothing_else() {
    let world = filled().await;
    let eva = world.eva.as_str();
    let home = world.read("Home.md").await;
    world.mark(eva, "Home.md", true).await;
    world.mark(eva, "Home.md", true).await;
    let rows = world.kit.db().query("select principal_id, document_id from favorites", &[]).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].get::<_, i32>("principal_id"), i64::from(rows[0].get::<_, i32>("document_id"))),
        (world.eva_id, home["id"].as_i64().unwrap())
    );
    // The module answers the same as its address, to who has the view.
    let (user, view) = (world.kit.principals().by_token(eva).await.unwrap().unwrap(), world.view(eva).await);
    assert_eq!(json!(favorites::of(&world.kit.state).of(&user, &view).await.unwrap()), json!([home["id"]]));
}
