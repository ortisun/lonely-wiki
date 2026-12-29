//! A named draft never enters the normal editor or a reader's copy.
#![allow(clippy::unwrap_used, reason = "test assertions")]
mod kit;
mod own;
use own::{world, write};
use serde_json::json;

#[tokio::test]
async fn rooms_are_private_and_each_action_checks_membership_and_document_access() {
    let w = world().await;
    w.publish(&w.owner, json!([write("Guide/A.md", "Hello")])).await;
    let start = json!({"path":"Guide/A.md","title":"Rehearsal"});
    let result = w.ask(&w.owner, "/api/rooms", Some(start.clone())).await;
    assert_eq!(result.status, 200, "{}", result.text());
    let url = format!("/api/rooms/{}", result.json()["id"]);
    assert_eq!(w.ask(&w.agent, "/api/rooms", Some(start)).await.status, 403);
    assert_eq!(w.ask(&w.eva, &url, None).await.status, 404);
    assert_eq!(w.ask(&w.eva, "/api/rooms", None).await.json(), json!([]));
    let invite = json!({"action":"member","name":"Eva","role":"observer"});
    assert_eq!(w.ask(&w.owner, &url, Some(invite.clone())).await.status, 200);
    assert_eq!(w.ask(&w.eva, &url, None).await.json()["role"], "observer");
    assert_eq!(w.ask(&w.eva, &url, Some(invite)).await.status, 403);
    let chat = json!({"action":"say","text":"One question"});
    assert_eq!(w.ask(&w.eva, &url, Some(chat.clone())).await.status, 403);
    assert_eq!(w.ask(&w.owner, &url, Some(json!({"action":"member","name":"Eva","role":"author"}))).await.status, 200);
    assert_eq!(w.ask(&w.eva, &url, Some(chat)).await.status, 200);
    assert_eq!(w.ask(&w.owner, &url, None).await.json()["messages"][0]["text"], "One question");
    w.close("Guide", &[]).await;
    assert_eq!(w.ask(&w.eva, &url, None).await.status, 404);
    assert_eq!(w.ask(&w.eva, "/api/rooms", None).await.json(), json!([]));
}

#[tokio::test]
async fn concurrent_updates_converge_and_proposal_freezes_the_confirmed_snapshot() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use wiki_pp_server::together::text;
    let w = world().await;
    w.publish(&w.owner, json!([write("A.md", "Hello")])).await;
    let make = json!({"path":"A.md","title":"Rehearsal"});
    let result = w.ask(&w.owner, "/api/rooms", Some(make.clone())).await.json();
    let url = format!("/api/rooms/{}", result["id"]);
    let initial = w.ask(&w.owner, &url, None).await.json();
    let seed = STANDARD.decode(initial["draft"].as_str().unwrap()).unwrap();
    let edit = |client, to| {
        let doc = text::doc(client);
        text::apply(&doc, &seed).unwrap();
        text::rewrite(&doc, &text::text(&doc), "Hello", to).unwrap();
        json!({"action":"update","update":STANDARD.encode(text::state(&doc))})
    };
    let first = edit(9101, "Olá Hello");
    let last = edit(9102, "Hello world");
    let member = |role| json!({"action":"member","name":"Eva","role":role});
    w.ask(&w.owner, &url, Some(member("observer"))).await;
    assert_eq!(w.ask(&w.eva, &url, Some(first.clone())).await.status, 403);
    w.ask(&w.owner, &url, Some(member("author"))).await;
    let (one, two) = tokio::join!(w.ask(&w.owner, &url, Some(first.clone())), w.ask(&w.eva, &url, Some(last)));
    assert_eq!(one.status, 200, "{}", one.text());
    assert_eq!(two.status, 200, "{}", two.text());
    assert_eq!(w.ask(&w.owner, &url, Some(first.clone())).await.status, 200);
    let now = w.ask(&w.eva, &url, None).await.json();
    assert_eq!(now["version"], 3);
    let doc = text::doc(99);
    text::apply(&doc, &STANDARD.decode(now["draft"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(text::string(&doc), "Olá Hello world");
    let proposal = |version| json!({"action":"propose","version":version,"current":now["current"],"text":"Review"});
    assert_eq!(w.ask(&w.eva, &url, Some(proposal(2))).await.status, 409);
    let result = w.ask(&w.eva, &url, Some(proposal(3))).await;
    assert_eq!(result.status, 200, "{}", result.text());
    assert_eq!(w.ask(&w.eva, &url, Some(proposal(3))).await.json()["id"], result.json()["id"]);
    assert_eq!(w.read("A.md").await["content"], "Hello");
    assert_eq!(w.ask(&w.owner, &url, Some(first.clone())).await.status, 409);
    let change = result.json()["id"].as_i64().unwrap();
    w.view(&w.owner).await.reject(i32::try_from(change).unwrap(), "Revise").await.unwrap();
    assert_eq!(w.ask(&w.owner, &url, Some(first)).await.status, 200);
    let again = w.ask(&w.eva, &url, Some(proposal(3))).await.json();
    assert_ne!(again["id"], change);
    w.view(&w.owner).await.approve(i32::try_from(again["id"].as_i64().unwrap()).unwrap(), "Yes").await.unwrap();
    assert_eq!(w.read("A.md").await["content"], "Olá Hello world");
    w.ask(&w.owner, &url, Some(member("remove"))).await;
    assert_eq!(w.ask(&w.eva, &url, None).await.status, 404);
}

#[tokio::test]
async fn only_members_see_presence_and_scene_selection() {
    let w = world().await;
    w.publish(&w.owner, json!([write("Talk.md", "Hello")])).await;
    let room = w.ask(&w.owner, "/api/rooms", Some(json!({"path":"Talk.md","title":"Presentation"}))).await.json();
    let url = format!("/api/rooms/{}", room["id"]);
    let poll = json!({"action":"sync","client":42,"version":1,"scene":"scene:one","cursor":null});
    let r = w.ask(&w.owner, &url, Some(poll.clone())).await;
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["online"][0]["name"], "Ana");
    assert!(r.json()["draft"].is_null());
    assert_eq!(w.ask(&w.eva, &url, Some(poll)).await.status, 404);
}
