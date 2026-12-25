//! What makes a wiki its people's: the eleven tests of "the name and the logo of the wiki" and
//! the four of "the menu of the owner" that the Node server had, one for one, and then a test
//! for each refusal of the module and of its three addresses that those tests left out.
//!
//! Everything is asked through the addresses that a browser calls, `/api/me` and
//! `/api/sign-in` among them (`tests/own/mod.rs`).

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;
mod own;

use lonely_wiki_core::Kind;
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::files::content_of;
use lonely_wiki_server::principals::{Kind as Who, Role};
use lonely_wiki_server::settings;
use own::{PIXEL, World, deletes, moves, world, write};
use serde_json::{Value, json};

/// The policy of every answer that sets none of its own.
const POLICY: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self' data: blob:; worker-src 'self' blob:; frame-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

/// What the tests of "the name and the logo of the wiki" start from.
async fn branded() -> World {
    let world = world().await;
    let edits = json!([
        write("Home.md", "# Home"),
        write("brand/logo.png", PIXEL),
        write("staff/seal.png", PIXEL),
        write("staff/Pay.md", "salary")
    ]);
    world.publish(&world.owner, edits).await;
    world
}

/// What the tests of "the menu of the owner" start from.
async fn with_menu() -> World {
    let world = world().await;
    let edits = json!([
        write("Home.md", "# Home"),
        write("guides/Start here.md", "# Start"),
        write("staff/Pay.md", "salary"),
        write("map.mmd", "flowchart LR\n  a --> b\n")
    ]);
    world.publish(&world.owner, edits).await;
    world.close("staff", &[]).await;
    world
}

/// `menu` of "the menu of the owner".
fn menu() -> Value {
    json!([
        { "label": "Start here", "to": "guides/Start here.md" },
        { "label": " Status ", "to": " https://status.example.com/now?x=1 " },
        { "label": "Pay", "to": "staff/Pay.md" },
        { "label": "The map", "to": "map.mmd" },
    ])
}

fn pixel() -> Vec<u8> {
    content_of(Some(Kind::Image), PIXEL)
}

// ---------------------------------------------------------------------------------------------
// the name and the logo of the wiki

#[tokio::test]
async fn has_no_name_and_no_logo_until_the_owner_gives_them() {
    let world = branded().await;
    assert_eq!(world.brand().await, json!({ "name": "", "logo": null }));
    assert_eq!(world.wiki_of(&world.owner).await, json!({ "name": "", "logo": null, "menu": [] }));
    assert_eq!(world.ask("", "/logo", None).await.status, 404);
}

#[tokio::test]
async fn shows_the_name_to_whoever_is_not_signed_in_and_to_everyone_who_is() {
    let world = branded().await;
    assert_eq!(world.settings(json!({ "name": "  Payments   handbook " })).await.status, 200);
    assert_eq!(world.brand().await, json!({ "name": "Payments handbook", "logo": null }));
    assert_eq!(world.wiki_of(&world.eva).await["name"], "Payments handbook");
    let kept = world.for_owner().await;
    assert_eq!((&kept["name"], &kept["logo"], &kept["menu"]), (&json!("Payments handbook"), &Value::Null, &json!([])));
}

#[tokio::test]
async fn lets_only_the_owner_change_it() {
    let world = branded().await;
    assert_eq!(world.settings_as(&world.eva, json!({ "name": "Mine" })).await.status, 403);
    assert_eq!(world.ask(&world.eva, "/api/settings", None).await.status, 403);
    assert_eq!(world.settings_as("", json!({ "name": "Mine" })).await.status, 401);
    assert_eq!(world.ask("", "/api/settings", None).await.status, 401);
    assert_eq!(world.sign_in().await["name"], "");
}

#[tokio::test]
async fn refuses_a_name_that_is_too_long() {
    let world = branded().await;
    let refused = world.settings(json!({ "name": "x".repeat(61) })).await;
    assert_eq!(refused.status, 400);
    assert!(refused.error().contains("60 characters"));
    assert_eq!(world.settings(json!({ "name": "x".repeat(60) })).await.status, 200);
}

#[tokio::test]
async fn serves_the_logo_and_only_it_without_a_session() {
    let world = branded().await;
    assert_eq!(world.settings(json!({ "logo": "brand/logo.png" })).await.status, 200);
    let logo = world.sign_in().await["logo"].as_str().unwrap().to_owned();
    let version = logo.strip_prefix("/logo?v=").unwrap();
    assert!(!version.is_empty() && version.bytes().all(|byte| byte.is_ascii_digit()), "{logo}");
    assert_eq!(world.wiki_of(&world.eva).await["logo"], logo.as_str());
    let image = world.ask("", &logo, None).await;
    assert_eq!(image.status, 200);
    assert_eq!(image.header("content-type"), "image/png");
    assert_eq!(image.header("x-content-type-options"), "nosniff");
    assert_eq!(image.header("content-security-policy"), "default-src 'none'; sandbox");
    assert_eq!(image.bytes, pixel());
    // The address names no document, so it can give no other one.
    let other = world.read("staff/seal.png").await["revision"].as_i64().unwrap();
    assert_eq!(world.ask("", &format!("/logo?v={other}"), None).await.bytes, pixel());
    assert_eq!(world.ask("", &format!("/raw/{other}"), None).await.status, 401);
    assert!(!world.ask("", &format!("/logo/{other}"), None).await.header("content-type").contains("image"));
}

#[tokio::test]
async fn answers_that_the_logo_did_not_change_to_a_browser_that_has_it() {
    let world = branded().await;
    world.settings(json!({ "logo": "brand/logo.png" })).await;
    let first = world.ask("", "/logo", None).await;
    let again = world.kit.send("GET", "/logo", &[("if-none-match", first.header("etag"))], None).await;
    assert_eq!(again.status, 304);
}

#[tokio::test]
async fn a_browser_that_has_the_logo_is_answered_as_one_that_has_none_but_for_the_image() {
    // The tag is compared before the image is read: whatever takes the logo away, or changes
    // it, is told to a browser that has the old one as it is told to a browser that has none.
    let world = branded().await;
    let owner = &world.owner;
    let both = async |tag: &str| {
        let without = world.ask("", "/logo", None).await;
        let with = world.kit.send("GET", "/logo", &[("if-none-match", tag)], None).await;
        (without, with)
    };
    world.settings(json!({ "logo": "staff/seal.png" })).await;
    let (first, again) = both("\"0\"").await;
    let tag = first.header("etag").to_owned();
    assert_eq!((first.status, again.status, again.header("etag")), (200, 200, tag.as_str()), "another tag gets the image");
    assert_eq!(again.bytes, pixel());
    let (first, again) = both(&tag).await;
    assert_eq!((first.status, again.status, again.header("etag"), again.header("cache-control")), (200, 304, tag.as_str(), "no-cache"));
    assert!(again.bytes.is_empty() && again.header("content-type").is_empty());
    // The image changes: the old tag gets the new image and its tag.
    let before = world.read("staff/seal.png").await;
    let other = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
    world
        .publish(owner, json!([{ "action": "write", "path": "staff/seal.png", "content": other, "base_revision": before["revision"] }]))
        .await;
    let (first, again) = both(&tag).await;
    let newer = first.header("etag").to_owned();
    assert_ne!(newer, tag);
    assert_eq!((first.status, again.status, again.header("etag")), (200, 200, newer.as_str()));
    assert_eq!(again.bytes, content_of(Some(Kind::Image), other));
    assert_eq!(both(&newer).await.1.status, 304);
    // Its folder closes, even to who reads the folder: no logo, with the tag or without.
    world.close("staff", &[]).await;
    let (first, again) = both(&newer).await;
    assert_eq!((first.status, again.status), (404, 404));
    assert_eq!(again.json(), first.json());
    assert_eq!(
        world
            .kit
            .send("GET", "/logo", &[("if-none-match", newer.as_str()), ("authorization", &format!("Bearer {}", world.eva))], None)
            .await
            .status,
        404
    );
    // Another image is chosen, and then deleted.
    world.settings(json!({ "logo": "brand/logo.png" })).await;
    let (first, again) = both(&newer).await;
    let third = first.header("etag").to_owned();
    assert_eq!((first.status, again.status, again.bytes == pixel()), (200, 200, true));
    assert_eq!(both(&third).await.1.status, 304);
    let before = world.read("brand/logo.png").await;
    world.publish(owner, json!([deletes("brand/logo.png", &before["revision"])])).await;
    let (first, again) = both(&third).await;
    assert_eq!((first.status, again.status), (404, 404));
    // No logo chosen.
    world.settings(json!({ "logo": null })).await;
    assert_eq!(both(&third).await.1.status, 404);
}

#[tokio::test]
async fn takes_only_an_image_that_the_wiki_holds() {
    let world = branded().await;
    for (logo, reason) in [("Home.md", "not an image"), ("brand/none.png", "no document"), ("staff/Pay.md", "not an image")] {
        let refused = world.settings(json!({ "logo": logo })).await;
        assert_eq!(refused.status, 400, "{logo}");
        assert!(refused.error().contains(reason), "{logo}: {}", refused.error());
    }
    assert_eq!(world.ask("", "/logo", None).await.status, 404);
}

#[tokio::test]
async fn refuses_a_logo_in_a_closed_folder_and_says_why() {
    let world = branded().await;
    world.close("staff", &[]).await;
    let refused = world.settings(json!({ "logo": "staff/seal.png" })).await;
    assert_eq!(refused.status, 400);
    let words = refused.error();
    let (closed, shows) = (words.find("closed folder").unwrap(), words.find("sign-in page shows the logo to everyone").unwrap());
    assert!(closed < shows, "{words}");
    assert_eq!(
        world.for_owner().await["images"],
        json!([{ "path": "brand/logo.png", "closed": false }, { "path": "staff/seal.png", "closed": true }])
    );
}

#[tokio::test]
async fn shows_no_logo_once_its_folder_is_closed_even_to_who_reads_the_folder_and_says_why_to_the_owner() {
    let world = branded().await;
    world.settings(json!({ "name": "Payments", "logo": "staff/seal.png" })).await;
    assert_eq!(world.ask("", "/logo", None).await.status, 200);
    world.close("staff", &[world.eva_id]).await;
    assert_eq!(world.ask("", "/logo", None).await.status, 404);
    assert_eq!(world.ask(&world.eva, "/logo", None).await.status, 404);
    assert_eq!(world.brand().await, json!({ "name": "Payments", "logo": null }));
    assert_eq!(world.wiki_of(&world.eva).await["logo"], Value::Null);
    assert_eq!(world.for_owner().await["logo"], json!({ "path": "staff/seal.png", "problem": "closed" }));
}

#[tokio::test]
async fn shows_no_logo_once_the_image_is_deleted_and_follows_it_when_it_moves_or_changes() {
    let world = branded().await;
    let owner = world.owner.as_str();
    world.settings(json!({ "logo": "brand/logo.png" })).await;
    let before = world.read("brand/logo.png").await;
    world.publish(owner, json!([moves("brand/logo.png", "pictures/mark.png", &before["revision"])])).await;
    assert_eq!(world.for_owner().await["logo"], json!({ "path": "pictures/mark.png", "problem": null }));
    let moved = world.read("pictures/mark.png").await;
    assert_eq!(world.sign_in().await["logo"], format!("/logo?v={}", moved["revision"]).as_str());
    assert_eq!(world.ask("", "/logo", None).await.status, 200);
    world.publish(owner, json!([deletes("pictures/mark.png", &moved["revision"])])).await;
    assert_eq!(world.ask("", "/logo", None).await.status, 404);
    assert_eq!(world.sign_in().await["logo"], Value::Null);
    assert_eq!(world.for_owner().await["logo"], json!({ "path": "pictures/mark.png", "problem": "gone" }));
}

#[tokio::test]
async fn takes_the_logo_away() {
    let world = branded().await;
    world.settings(json!({ "logo": "brand/logo.png" })).await;
    world.settings(json!({ "logo": null })).await;
    assert_eq!(world.ask("", "/logo", None).await.status, 404);
    assert_eq!(world.for_owner().await["logo"], Value::Null);
}

// ---------------------------------------------------------------------------------------------
// the menu of the owner

#[tokio::test]
async fn is_shown_in_its_order_each_link_to_a_document_or_to_an_outside_address() {
    let world = with_menu().await;
    assert_eq!(world.settings(json!({ "menu": menu() })).await.status, 200);
    assert_eq!(
        world.wiki_of(&world.owner).await["menu"],
        json!([
            { "label": "Start here", "path": "guides/Start here.md", "kind": "page" },
            { "label": "Status", "url": "https://status.example.com/now?x=1" },
            { "label": "Pay", "path": "staff/Pay.md", "kind": "page" },
            { "label": "The map", "path": "map.mmd", "kind": "mermaid" },
        ])
    );
    assert_eq!(
        world.for_owner().await["menu"],
        json!([
            { "label": "Start here", "to": "guides/Start here.md", "missing": false },
            { "label": "Status", "to": "https://status.example.com/now?x=1", "missing": false },
            { "label": "Pay", "to": "staff/Pay.md", "missing": false },
            { "label": "The map", "to": "map.mmd", "missing": false },
        ])
    );
    world.settings(json!({ "menu": [menu()[3], menu()[0]] })).await;
    assert_eq!(world.labels(&world.eva).await, ["The map", "Start here"]);
}

#[tokio::test]
async fn hides_a_link_to_a_document_from_whoever_does_not_read_it() {
    let world = with_menu().await;
    world.settings(json!({ "menu": menu() })).await;
    assert_eq!(world.labels(&world.eva).await, ["Start here", "Status", "The map"]);
    let shown = world.wiki_of(&world.eva).await.to_string();
    assert!(!shown.contains("Pay") && !shown.contains("staff"), "{shown}");
    world.ask(&world.owner, "/api/visitors", Some(json!({ "on": true }))).await;
    assert_eq!(world.labels("").await, ["Start here", "Status", "The map"]);
    world.close("staff", &[world.eva_id]).await;
    assert_eq!(world.labels(&world.eva).await, ["Start here", "Status", "Pay", "The map"]);
    // The sign-in page of a wiki that is not public gets the name and the logo, never the menu.
    assert_eq!(world.sign_in().await.get("menu"), None);
}

#[tokio::test]
async fn follows_a_document_that_moves_and_drops_one_that_was_deleted() {
    let world = with_menu().await;
    let owner = world.owner.as_str();
    world.settings(json!({ "menu": menu() })).await;
    let start = world.read("guides/Start here.md").await;
    world.publish(owner, json!([moves(start["path"].as_str().unwrap(), "Begin.md", &start["revision"])])).await;
    assert_eq!(world.wiki_of(&world.eva).await["menu"][0], json!({ "label": "Start here", "path": "Begin.md", "kind": "page" }));
    let moved = world.read("Begin.md").await;
    world.publish(owner, json!([deletes("Begin.md", &moved["revision"])])).await;
    assert_eq!(world.labels(&world.eva).await, ["Status", "The map"]);
    assert_eq!(world.for_owner().await["menu"][0], json!({ "label": "Start here", "to": "Begin.md", "missing": true }));
}

#[tokio::test]
async fn checks_every_value_again() {
    let world = with_menu().await;
    let many = |count: usize| Value::Array((0..count).map(|index| json!({ "label": format!("Link {index}"), "to": "Home.md" })).collect());
    let refusals = [
        (json!([{ "label": "Old", "to": "http://example.com" }]), "Link 1, Old: an outside address starts with `https://`"),
        (json!([{ "label": "Run", "to": "javascript:alert(1)" }]), "starts with `https://`"),
        (json!([{ "label": "Data", "to": "data:text/html,x" }]), "starts with `https://`"),
        (json!([{ "label": "Near", "to": "//example.com/x" }]), "no document"),
        (json!([{ "label": "Bad", "to": "https://" }]), "not an address"),
        (json!([{ "label": "Secret", "to": "https://ana:pw@example.com/" }]), "user or a password"),
        (json!([menu()[0], { "label": "   ", "to": "Home.md" }]), "Link 2 needs a label"),
        (json!([{ "label": "x".repeat(41), "to": "Home.md" }]), "at most 40 characters"),
        (json!([{ "label": "Nothing", "to": "Nowhere.md" }]), "Link 1, Nothing: there is no document at `Nowhere.md`"),
        (json!([{ "label": "Empty", "to": "  " }]), "needs a document or an outside address"),
        (many(13), "at most 12 links"),
    ];
    for (links, reason) in refusals {
        let refused = world.settings(json!({ "menu": links })).await;
        assert_eq!(refused.status, 400, "{reason}");
        assert!(refused.error().contains(reason), "{reason}: {}", refused.error());
    }
    assert_eq!(world.wiki_of(&world.owner).await["menu"], json!([]));
    assert_eq!(world.settings(json!({ "menu": many(12) })).await.status, 200);
}

// ---------------------------------------------------------------------------------------------
// What the tests of the Node server left out.

#[tokio::test]
async fn refuses_who_is_not_the_owner_before_it_reads_the_body() {
    let world = branded().await;
    let (_, proposer) = world.kit.create("Rui", Who::Person, Role::Proposer, None).await;
    let (_, reader) = world.kit.create("Lia", Who::Person, Role::Reader, None).await;
    let (_, spy) = world.kit.create("spy", Who::Agent, Role::Reader, None).await;
    let others = [
        (world.eva.as_str(), "Eva", "editor"),
        (proposer.as_str(), "Rui", "proposer"),
        (reader.as_str(), "Lia", "reader"),
        (world.agent.as_str(), "bot", "proposer"),
        (spy.as_str(), "spy", "reader"),
    ];
    for (token, name, role) in others {
        let words = json!({ "error": format!("This needs the role owner; {name} has the role {role}.") });
        let read = world.ask(token, "/api/settings", None).await;
        assert_eq!((read.status, read.json()), (403, words.clone()), "{role}");
        // The role is refused before the body: a body that is no settings gets the same answer.
        for body in [json!({ "name": "Mine", "logo": null, "menu": [] }), json!({}), json!([]), json!({ "name": 5 })] {
            let saved = world.ask(token, "/api/settings", Some(body)).await;
            assert_eq!((saved.status, saved.json()), (403, words.clone()), "{role}");
        }
    }
    // Nobody, in a wiki that is not public and in one that is: a visitor asks neither address.
    for public in [false, true] {
        world.ask(&world.owner, "/api/visitors", Some(json!({ "on": public }))).await;
        for answer in [world.ask("", "/api/settings", None).await, world.settings_as("", json!({ "name": "Mine" })).await] {
            assert_eq!((answer.status, answer.json()), (401, json!({ "error": "Sign in first." })), "{public}");
        }
    }
    // A request that writes comes from the screens, for the owner too.
    let authorization = format!("Bearer {}", world.owner);
    let body = json!({ "name": "Mine", "logo": null, "menu": [] }).to_string();
    let elsewhere = world
        .kit
        .send(
            "POST",
            "/api/settings",
            &[("content-type", "application/json"), ("origin", "http://evil.test"), ("authorization", &authorization)],
            Some(body.clone()),
        )
        .await;
    assert_eq!((elsewhere.status, elsewhere.error().as_str()), (403, "The request does not come from the wiki."));
    let plain =
        world.kit.send("POST", "/api/settings", &[("content-type", "text/plain"), ("authorization", &authorization)], Some(body)).await;
    assert_eq!(plain.status, 403);
    assert_eq!(world.brand().await, json!({ "name": "", "logo": null }));
}

#[tokio::test]
async fn refuses_a_body_that_is_not_the_settings_with_the_words_of_zod() {
    let world = branded().await;
    let link = json!({ "label": "Home", "to": "Home.md" });
    let wrong = [
        (Value::Null, "Invalid input: expected object, received null"),
        (json!([]), "Invalid input: expected object, received array"),
        (json!("x"), "Invalid input: expected object, received string"),
        (json!({}), "Invalid input: expected string, received undefined"),
        (json!({ "name": "x" }), "Invalid input: expected string, received undefined"),
        (json!({ "name": "x", "logo": null }), "Invalid input: expected array, received undefined"),
        (json!({ "logo": null, "menu": [] }), "Invalid input: expected string, received undefined"),
        (json!({ "name": 5, "logo": null, "menu": [] }), "Invalid input: expected string, received number"),
        (json!({ "name": null, "logo": null, "menu": [] }), "Invalid input: expected string, received null"),
        (json!({ "name": "x", "logo": 5, "menu": [] }), "Invalid input: expected string, received number"),
        (json!({ "name": "x", "logo": false, "menu": [] }), "Invalid input: expected string, received boolean"),
        (json!({ "name": "x", "logo": null, "menu": null }), "Invalid input: expected array, received null"),
        (json!({ "name": "x", "logo": null, "menu": {} }), "Invalid input: expected array, received object"),
        (json!({ "name": "x", "logo": null, "menu": "Home.md" }), "Invalid input: expected array, received string"),
        (json!({ "name": "x", "logo": null, "menu": [null] }), "Invalid input: expected object, received null"),
        (json!({ "name": "x", "logo": null, "menu": ["Home.md"] }), "Invalid input: expected object, received string"),
        (json!({ "name": "x", "logo": null, "menu": [[]] }), "Invalid input: expected object, received array"),
        (json!({ "name": "x", "logo": null, "menu": [{}] }), "Invalid input: expected string, received undefined"),
        (json!({ "name": "x", "logo": null, "menu": [{ "label": "Home" }] }), "Invalid input: expected string, received undefined"),
        (json!({ "name": "x", "logo": null, "menu": [{ "to": "Home.md" }] }), "Invalid input: expected string, received undefined"),
        (
            json!({ "name": "x", "logo": null, "menu": [link, { "label": 5, "to": "Home.md" }] }),
            "Invalid input: expected string, received number",
        ),
        (json!({ "name": "x", "logo": null, "menu": [{ "label": "Home", "to": null }] }), "Invalid input: expected string, received null"),
        (
            json!({ "name": "x", "logo": null, "menu": [{ "label": "Home", "to": { "path": "Home.md" } }] }),
            "Invalid input: expected string, received object",
        ),
        // The sizes that the address takes at all, before the wiki counts what it keeps.
        (json!({ "name": "x".repeat(1001), "logo": null, "menu": [] }), "Too big: expected string to have <=1000 characters"),
        (json!({ "name": "x", "logo": "x".repeat(1001), "menu": [] }), "Too big: expected string to have <=1000 characters"),
        (
            json!({ "name": "x", "logo": null, "menu": [{ "label": "x".repeat(1001), "to": "Home.md" }] }),
            "Too big: expected string to have <=1000 characters",
        ),
        (
            json!({ "name": "x", "logo": null, "menu": [{ "label": "Home", "to": "x".repeat(4001) }] }),
            "Too big: expected string to have <=4000 characters",
        ),
        (json!({ "name": "x", "logo": null, "menu": vec![link.clone(); 101] }), "Too big: expected array to have <=100 items"),
    ];
    for (body, words) in wrong {
        let refused = world.ask(&world.owner, "/api/settings", Some(body.clone())).await;
        let shown: String = body.to_string().chars().take(120).collect();
        assert_eq!((refused.status, refused.error()), (400, format!("The request is not valid: {words}")), "{shown}");
    }
    let authorization = format!("Bearer {}", world.owner);
    for raw in ["", "{not json", "{\"name\":\"x\",\"logo\":null,\"menu\":[]"] {
        let refused = world
            .kit
            .send("POST", "/api/settings", &[("content-type", "application/json"), ("authorization", &authorization)], Some(raw.to_owned()))
            .await;
        assert_eq!((refused.status, refused.error().as_str()), (400, "The request is not JSON."), "{raw}");
    }
    // Nothing was kept by a refusal, and a key that the address does not know is dropped.
    assert_eq!(world.wiki_of(&world.owner).await, json!({ "name": "", "logo": null, "menu": [] }));
    let more = json!({ "name": "x", "logo": null, "menu": [{ "label": "Home", "to": "Home.md", "icon": "<svg>" }], "theme": "dark" });
    assert_eq!(world.ask(&world.owner, "/api/settings", Some(more)).await.status, 200);
    assert_eq!(
        world.wiki_of(&world.owner).await,
        json!({ "name": "x", "logo": null, "menu": [{ "label": "Home", "path": "Home.md", "kind": "page" }] })
    );
    // The addresses take the methods that `src/app.rs` names.
    assert_eq!(world.kit.bearer_as("DELETE", &world.owner, "/api/settings", None).await.status, 404);
    assert_eq!(world.kit.bearer_as("PUT", &world.owner, "/api/settings", Some(json!({}))).await.status, 404);
}

#[tokio::test]
async fn says_why_each_name_logo_and_link_is_refused_in_the_order_of_the_checks() {
    let world = with_menu().await;
    let owner = world.owner.as_str();
    world
        .publish(
            owner,
            json!([write("brand/logo.png", PIXEL), write("staff/seal.png", PIXEL), write("rules/Fees.pdf", "JVBERi0xLjcKJSVFT0YK")]),
        )
        .await;
    let seal = world.read("brand/logo.png").await;
    world.publish(owner, json!([write("old/gone.png", PIXEL)])).await;
    let gone = world.read("old/gone.png").await;
    world.publish(owner, json!([deletes("old/gone.png", &gone["revision"])])).await;
    let long = format!("https://example.com/{}", "a".repeat(481));
    let refusals: Vec<(Value, String)> = vec![
        // The name, counted after its spaces are joined, in the units of JavaScript.
        (json!({ "name": "x".repeat(61) }), "The name of the wiki has at most 60 characters. This one has 61.".to_owned()),
        (json!({ "name": format!("  {}  ", "é ".repeat(31)) }), "The name of the wiki has at most 60 characters. This one has 61.".to_owned()),
        (json!({ "name": "😀".repeat(31) }), "The name of the wiki has at most 60 characters. This one has 62.".to_owned()),
        // The logo: the words name what was asked when nothing is there, and the document when one is.
        (json!({ "logo": "brand/none.png" }), "There is no document at `brand/none.png` to be the logo.".to_owned()),
        (json!({ "logo": " old/gone.png " }), "There is no document at ` old/gone.png ` to be the logo.".to_owned()),
        (json!({ "logo": "../logo.png" }), "There is no document at `../logo.png` to be the logo.".to_owned()),
        (json!({ "logo": "home" }), "`Home.md` is not an image. The logo is a document that ends in .png, .jpg, .jpeg, .gif, .webp.".to_owned()),
        (json!({ "logo": "map.mmd" }), "`map.mmd` is not an image. The logo is a document that ends in .png, .jpg, .jpeg, .gif, .webp.".to_owned()),
        (json!({ "logo": "rules/Fees.pdf" }), "`rules/Fees.pdf` is not an image. The logo is a document that ends in .png, .jpg, .jpeg, .gif, .webp.".to_owned()),
        (
            json!({ "logo": "staff/seal.png" }),
            "`staff/seal.png` is in a closed folder, and the sign-in page shows the logo to everyone. Choose an image outside it, or open the folder in Access.".to_owned(),
        ),
        // The name is checked before the logo, and the logo before the menu.
        (json!({ "name": "x".repeat(61), "logo": "brand/none.png", "menu": [{ "label": "", "to": "" }] }), "The name of the wiki has at most 60 characters. This one has 61.".to_owned()),
        (json!({ "logo": "brand/none.png", "menu": [{ "label": "", "to": "" }] }), "There is no document at `brand/none.png` to be the logo.".to_owned()),
        // The menu.
        (json!({ "menu": (0..13).map(|index| json!({ "label": "", "to": index.to_string() })).collect::<Vec<_>>() }), "The menu has at most 12 links, so that the sidebar stays a sidebar. This one has 13.".to_owned()),
        (json!({ "menu": [{ "label": " \t\n ", "to": "Home.md" }] }), "Link 1 needs a label.".to_owned()),
        (json!({ "menu": [{ "label": "x".repeat(41), "to": "Home.md" }] }), "The label of link 1 has at most 40 characters. This one has 41.".to_owned()),
        (json!({ "menu": [{ "label": "Home", "to": "Home.md" }, { "label": "Empty", "to": " \u{a0} " }] }), "Link 2, Empty: it needs a document or an outside address.".to_owned()),
        (json!({ "menu": [{ "label": "Old", "to": "http://example.com" }] }), "Link 1, Old: an outside address starts with `https://`.".to_owned()),
        (json!({ "menu": [{ "label": "Mail", "to": "mailto:ana@example.com" }] }), "Link 1, Mail: an outside address starts with `https://`.".to_owned()),
        (json!({ "menu": [{ "label": "Run", "to": "JavaScript:alert(1)" }] }), "Link 1, Run: an outside address starts with `https://`.".to_owned()),
        (json!({ "menu": [{ "label": "One bar", "to": "https:/example.com" }] }), "Link 1, One bar: an outside address starts with `https://`.".to_owned()),
        (json!({ "menu": [{ "label": "Back", "to": "https:\\\\example.com\\path" }] }), "Link 1, Back: an outside address starts with `https://`.".to_owned()),
        (json!({ "menu": [{ "label": "Long", "to": long }] }), "Link 1, Long: the address has at most 500 characters.".to_owned()),
        (json!({ "menu": [{ "label": "Bad", "to": "https://" }] }), "Link 1, Bad: `https://` is not an address.".to_owned()),
        (json!({ "menu": [{ "label": "Port", "to": "https://example.com:99999/" }] }), "Link 1, Port: `https://example.com:99999/` is not an address.".to_owned()),
        (json!({ "menu": [{ "label": "Space", "to": "https://exa mple.com/" }] }), "Link 1, Space: `https://exa mple.com/` is not an address.".to_owned()),
        (json!({ "menu": [{ "label": "Zero", "to": "https://%00/" }] }), "Link 1, Zero: `https://%00/` is not an address.".to_owned()),
        (json!({ "menu": [{ "label": "Bar", "to": "https://a%2fb/" }] }), "Link 1, Bar: `https://a%2fb/` is not an address.".to_owned()),
        (json!({ "menu": [{ "label": "Turned", "to": "https://\u{202e}example.com/" }] }), "Link 1, Turned: `https://\u{202e}example.com/` is not an address.".to_owned()),
        (
            json!({ "menu": [{ "label": "Secret", "to": "https://ana:pw@example.com/" }] }),
            "Link 1, Secret: the address carries a user or a password, and the menu is shown to every reader. Take them out.".to_owned(),
        ),
        (
            json!({ "menu": [{ "label": "User", "to": "https://ana@example.com/" }] }),
            "Link 1, User: the address carries a user or a password, and the menu is shown to every reader. Take them out.".to_owned(),
        ),
        (
            json!({ "menu": [{ "label": "Password", "to": "https://:pw@example.com/" }] }),
            "Link 1, Password: the address carries a user or a password, and the menu is shown to every reader. Take them out.".to_owned(),
        ),
        (
            json!({ "menu": [{ "label": "Nothing", "to": "Nowhere.md" }] }),
            "Link 1, Nothing: there is no document at `Nowhere.md`. An outside address starts with `https://`.".to_owned(),
        ),
        (
            json!({ "menu": [{ "label": "Gone", "to": "old/gone.png" }] }),
            "Link 1, Gone: there is no document at `old/gone.png`. An outside address starts with `https://`.".to_owned(),
        ),
        (
            json!({ "menu": [{ "label": "Near", "to": "//example.com/x" }] }),
            "Link 1, Near: there is no document at `//example.com/x`. An outside address starts with `https://`.".to_owned(),
        ),
        (
            json!({ "menu": [{ "label": "<b>Bold</b>", "to": "<script>alert(1)</script>" }] }),
            "Link 1, <b>Bold</b>: there is no document at `<script>alert(1)</script>`. An outside address starts with `https://`.".to_owned(),
        ),
    ];
    for (changes, words) in refusals {
        let refused = world.settings(changes.clone()).await;
        let shown: String = changes.to_string().chars().take(120).collect();
        assert_eq!((refused.status, refused.json()), (400, json!({ "error": words })), "{shown}");
    }
    // Every value is kept or none: nothing of a refused request was.
    assert_eq!(world.wiki_of(owner).await, json!({ "name": "", "logo": null, "menu": [] }));
    let rows = world.kit.db().query("select 1 from settings where key in ('name', 'logo', 'menu')", &[]).await.unwrap();
    assert!(rows.is_empty());
    // What is at each limit is taken: the name, the links, a label, an address.
    let exact = format!("https://example.com/{}", "a".repeat(480));
    let mut links: Vec<Value> =
        (0..11).map(|index| json!({ "label": "x".repeat(40), "to": format!("Home.md{}", " ".repeat(index)) })).collect();
    links.push(json!({ "label": "Long", "to": exact }));
    let taken = json!({ "name": "é".repeat(60), "logo": " brand/logo.png ", "menu": links });
    let saved = world.settings(taken).await;
    assert_eq!((saved.status, saved.json()), (200, json!({})));
    let kept = world.for_owner().await;
    assert_eq!(kept["name"], "é".repeat(60).as_str());
    assert_eq!(kept["logo"], json!({ "path": "brand/logo.png", "problem": null }));
    assert_eq!(kept["menu"].as_array().unwrap().len(), 12);
    assert_eq!(kept["menu"][11], json!({ "label": "Long", "to": exact, "missing": false }));
    assert_eq!(world.sign_in().await["logo"], format!("/logo?v={}", seal["revision"]).as_str());
}

#[tokio::test]
async fn keeps_hostile_values_as_text_and_an_address_as_a_browser_reads_it() {
    let world = with_menu().await;
    let name = "<script>alert(1)</script> & \"Ação\" 😀 \u{202e}";
    let menu = json!([
        { "label": "<img src=x onerror=alert(1)>", "to": "Home.md" },
        { "label": "  Ação\u{a0}\u{a0}e\treação  ", "to": "HTTPS://Exämple.COM:443/a b/../ç?q=<x>&y=\"z\"#frag ment" },
        { "label": "e\u{301}", "to": "https://example.com/%7Euser/%zz?a=%20" },
        { "label": "javascript:alert(1)", "to": "https://xn--exmple-cua.com" },
        { "label": "Tab", "to": "https://exa\tmple.com/pa\nth" },
        { "label": "Slashes", "to": "https://example.com\\path\\to" },
        { "label": "Six", "to": "https://[::1]/x" },
        { "label": "Three numbers", "to": "https://1.2.3/" },
        { "label": "💩", "to": "https://💩.la/" },
        { "label": "Sharp", "to": "https://faß.de/" },
        { "label": "Port", "to": "https://example.com:080/x" },
        { "label": "No user", "to": "https://@example.com/" },
    ]);
    let saved = world.settings(json!({ "name": name, "menu": menu })).await;
    assert_eq!((saved.status, saved.text().as_str()), (200, "{}"));
    let shown = world.wiki_of(&world.eva).await;
    assert_eq!(shown["name"], "<script>alert(1)</script> & \"Ação\" 😀 \u{202e}");
    assert_eq!(
        shown["menu"],
        json!([
            { "label": "<img src=x onerror=alert(1)>", "path": "Home.md", "kind": "page" },
            { "label": "Ação e reação", "url": "https://xn--exmple-cua.com/%C3%A7?q=%3Cx%3E&y=%22z%22#frag%20ment" },
            { "label": "\u{e9}", "url": "https://example.com/%7Euser/%zz?a=%20" },
            { "label": "javascript:alert(1)", "url": "https://xn--exmple-cua.com/" },
            { "label": "Tab", "url": "https://example.com/path" },
            { "label": "Slashes", "url": "https://example.com/path/to" },
            { "label": "Six", "url": "https://[::1]/x" },
            { "label": "Three numbers", "url": "https://1.2.0.3/" },
            { "label": "💩", "url": "https://xn--ls8h.la/" },
            { "label": "Sharp", "url": "https://xn--fa-hia.de/" },
            { "label": "Port", "url": "https://example.com:80/x" },
            { "label": "No user", "url": "https://example.com/" },
        ])
    );
    // What the database holds is what `JSON.stringify` of the Node server wrote, so that a
    // wiki that the Node server kept opens with this one.
    let home = world.read("Home.md").await["id"].as_i64().unwrap();
    let row = world.kit.db().one("select value from settings where key = 'menu'", &[]).await.unwrap();
    assert!(row.get::<_, String>("value").starts_with(&format!(
        "[{{\"label\":\"<img src=x onerror=alert(1)>\",\"document\":{home}}},{{\"label\":\"Ação e reação\",\"url\":"
    )));
    let row = world.kit.db().one("select value from settings where key = 'logo'", &[]).await.unwrap();
    assert_eq!(row.get::<_, String>("value"), "");
}

#[tokio::test]
async fn serves_the_logo_with_its_type_its_version_and_the_headers_of_a_file_that_is_only_shown() {
    let world = branded().await;
    let owner = world.owner.as_str();
    let refused = world.ask("", "/logo", None).await;
    assert_eq!((refused.status, refused.json()), (404, json!({ "error": "This wiki has no logo." })));
    assert_eq!(refused.header("content-security-policy"), POLICY);

    // Each kind of image that the wiki keeps, by the type that its extension names.
    let images = [
        ("mark.jpg", "/9j/4A==", "image/jpeg"),
        ("mark.JPEG", "/9j/4A==", "image/jpeg"),
        ("mark.gif", "R0lGODlh", "image/gif"),
        ("mark.webp", "UklGRgAAAABXRUJQ", "image/webp"),
    ];
    for (path, content, kind) in images {
        world.publish(owner, json!([write(path, content)])).await;
        assert_eq!(world.settings(json!({ "logo": path })).await.status, 200, "{path}");
        let image = world.ask("", "/logo", None).await;
        assert_eq!((image.status, image.header("content-type")), (200, kind), "{path}");
        assert_eq!(image.bytes, content_of(Some(Kind::Image), content), "{path}");
    }

    world.settings(json!({ "logo": "brand/logo.png" })).await;
    let logo = world.read("brand/logo.png").await;
    let tag = format!("\"{}\"", logo["revision"]);
    let image = world.ask("", "/logo", None).await;
    assert_eq!(image.status, 200);
    for (name, value) in [
        ("etag", tag.as_str()),
        ("cache-control", "no-cache"),
        ("content-type", "image/png"),
        ("content-security-policy", "default-src 'none'; sandbox"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "same-origin"),
        ("content-disposition", ""),
    ] {
        assert_eq!(image.header(name), value, "{name}");
    }
    // To a browser that has this version: no body, and the tag again.
    let same = world.kit.send("GET", "/logo?v=1", &[("if-none-match", &tag)], None).await;
    assert_eq!((same.status, same.bytes.len()), (304, 0));
    for (name, value) in [
        ("etag", tag.as_str()),
        ("cache-control", "no-cache"),
        ("content-type", ""),
        ("content-security-policy", POLICY),
        ("x-content-type-options", "nosniff"),
    ] {
        assert_eq!(same.header(name), value, "{name}");
    }
    // The tag is compared as it is written: a weak one, a list and a star are another text.
    let weak = format!("W/{tag}");
    let list = format!("{tag}, \"0\"");
    let bare = logo["revision"].to_string();
    for other in [weak.as_str(), list.as_str(), "*", bare.as_str(), "\"0\""] {
        let whole = world.kit.send("GET", "/logo", &[("if-none-match", other)], None).await;
        assert_eq!((whole.status, &whole.bytes), (200, &pixel()), "{other}");
    }
    // Whoever asks gets the same: a session and a token change nothing, and a visitor of a
    // public wiki neither.
    for token in [owner, world.eva.as_str(), world.agent.as_str(), "lw_invented_invented_invented"] {
        assert_eq!(world.ask(token, "/logo", None).await.bytes, pixel(), "{token}");
    }
    // The image changes: the version in its address and its tag change with it.
    let changed = "iVBORw0KGgoA";
    world
        .publish(owner, json!([{ "action": "write", "path": "brand/logo.png", "content": changed, "base_revision": logo["revision"] }]))
        .await;
    let newer = world.read("brand/logo.png").await;
    assert_ne!(newer["revision"], logo["revision"]);
    let again = world.kit.send("GET", "/logo", &[("if-none-match", &tag)], None).await;
    assert_eq!((again.status, again.header("etag")), (200, format!("\"{}\"", newer["revision"]).as_str()));
    assert_eq!(again.bytes, content_of(Some(Kind::Image), changed));
    assert_eq!(world.sign_in().await["logo"], format!("/logo?v={}", newer["revision"]).as_str());
    // Only GET, and only this address.
    assert_eq!(world.kit.send("POST", "/logo", &[("content-type", "application/json")], Some("{}".to_owned())).await.status, 404);
    assert!(!world.ask("", "/logo/", None).await.header("content-type").contains("image"));
    assert!(!world.ask("", "/logo.png", None).await.header("content-type").contains("image"));
}

#[tokio::test]
async fn gives_the_logo_only_as_a_visitor_would_see_it() {
    let world = branded().await;
    let owner = world.owner.as_str();
    world.settings(json!({ "logo": "brand/logo.png" })).await;
    let logo = world.read("brand/logo.png").await;
    // A page that is closed, and not its folder.
    world.close("brand/logo.png", &[world.eva_id]).await;
    assert_eq!(world.ask("", "/logo", None).await.status, 404);
    assert_eq!(world.ask(owner, "/logo", None).await.status, 404);
    assert_eq!(world.for_owner().await["logo"], json!({ "path": "brand/logo.png", "problem": "closed" }));
    assert_eq!(world.for_owner().await["images"][0], json!({ "path": "brand/logo.png", "closed": true }));
    let rules = world.ask(owner, "/api/access", None).await.json();
    let rule = rules["closed"][0]["id"].as_i64().unwrap();
    assert_eq!(world.kit.bearer_as("DELETE", owner, &format!("/api/closed/{rule}"), None).await.status, 200);
    assert_eq!(world.ask("", "/logo", None).await.status, 200);
    // A folder that only some people change is not closed to who reads.
    assert_eq!(world.ask(owner, "/api/closed", Some(json!({ "folder": "brand", "readers": [], "mode": "write" }))).await.status, 200);
    assert_eq!(world.ask("", "/logo", None).await.status, 200);
    // It moves into a closed folder: the logo follows the document, and is not shown there.
    world.close("staff", &[]).await;
    world.publish(owner, json!([moves("brand/logo.png", "staff/logo.png", &logo["revision"])])).await;
    assert_eq!(world.ask("", "/logo", None).await.status, 404);
    assert_eq!(world.sign_in().await["logo"], Value::Null);
    assert_eq!(world.for_owner().await["logo"], json!({ "path": "staff/logo.png", "problem": "closed" }));
    // It moves out again, to another name.
    let moved = world.read("staff/logo.png").await;
    world.publish(owner, json!([moves("staff/logo.png", "brand/mark.png", &moved["revision"])])).await;
    assert_eq!(world.ask("", "/logo", None).await.status, 200);
    // The module answers the address: the type, the bytes and the version.
    let found = settings::of(&world.kit.state).logo(&world.open().await).await.unwrap().unwrap();
    let now = world.read("brand/mark.png").await;
    assert_eq!((found.kind, found.bytes, i64::from(found.revision)), ("image/png", pixel(), now["revision"].as_i64().unwrap()));
    // A logo that the database names and is no document.
    world.kit.db().execute("update settings set value = '99999' where key = 'logo'", &[]).await.unwrap();
    assert_eq!(world.ask("", "/logo", None).await.status, 404);
    assert_eq!(world.for_owner().await["logo"], Value::Null);
    assert_eq!(world.sign_in().await["logo"], Value::Null);
}

#[tokio::test]
async fn answers_the_owner_with_the_keys_in_the_order_of_the_node_server() {
    let world = with_menu().await;
    world.publish(&world.owner, json!([write("brand/logo.png", PIXEL), write("staff/seal.png", PIXEL)])).await;
    world.settings(json!({ "name": "Payments", "logo": "brand/logo.png", "menu": menu() })).await;
    let answer = world.ask(&world.owner, "/api/settings", None).await;
    assert_eq!(
        answer.text(),
        "{\"name\":\"Payments\",\"logo\":{\"path\":\"brand/logo.png\",\"problem\":null},\"menu\":[{\"label\":\"Start here\",\"to\":\"guides/Start here.md\",\"missing\":false},{\"label\":\"Status\",\"to\":\"https://status.example.com/now?x=1\",\"missing\":false},{\"label\":\"Pay\",\"to\":\"staff/Pay.md\",\"missing\":false},{\"label\":\"The map\",\"to\":\"map.mmd\",\"missing\":false}],\"images\":[{\"path\":\"brand/logo.png\",\"closed\":false},{\"path\":\"staff/seal.png\",\"closed\":true}],\"limits\":{\"name\":60,\"links\":12,\"label\":40}}"
    );
    let logo = world.read("brand/logo.png").await["revision"].as_i64().unwrap();
    let shown = serde_json::to_string(&world.wiki_of(&world.eva).await).unwrap();
    assert_eq!(
        shown,
        format!(
            "{{\"name\":\"Payments\",\"logo\":\"/logo?v={logo}\",\"menu\":[{{\"label\":\"Start here\",\"path\":\"guides/Start here.md\",\"kind\":\"page\"}},{{\"label\":\"Status\",\"url\":\"https://status.example.com/now?x=1\"}},{{\"label\":\"The map\",\"path\":\"map.mmd\",\"kind\":\"mermaid\"}}]}}"
        )
    );
    assert_eq!(
        serde_json::to_string(&world.sign_in().await).unwrap(),
        format!("{{\"provider\":false,\"mail\":false,\"refused\":\"\",\"name\":\"Payments\",\"logo\":\"/logo?v={logo}\"}}")
    );
}
