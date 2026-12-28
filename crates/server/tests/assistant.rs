//! The assistant may prepare drafts from visible documents. The model has no write access.
#![allow(clippy::unwrap_used, reason = "a failed test should point to the unexpected response")]
mod kit;
mod own;

use kit::Kit;
use lonely_wiki_server::{
    assistant,
    fetch::{Answer, Fetch, Redirect, sender_of},
    principals::{Kind, Role},
};
use own::{World, write};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

async fn setup() -> World {
    let kit = Kit::with(|config| {
        config.features.chat = true;
        config.assistant = assistant::providers(|name| match name {
            "WIKI_AI_OLLAMA_URL" => None,
            _ if name.ends_with("_KEY") => Some("private-key".to_owned()),
            _ => Some("test-model".to_owned()),
        });
    })
    .await;
    let (_, owner) = kit.create("Ana", Kind::Person, Role::Owner, None).await;
    let (editor, eva) = kit.create("Eva", Kind::Person, Role::Editor, None).await;
    let (_, agent) = kit.create("bot", Kind::Agent, Role::Proposer, None).await;
    let world = World { kit, owner, eva, eva_id: editor.id, agent };
    world.publish(&world.owner, json!([write("Home.md", "# Home\nPublic text"), write("staff/Plan.md", "# Plan\nPrivate text")])).await;
    world
}

fn question() -> Value {
    json!({"provider":"ollama","prompt":"Make a page","scope":"","language":"en","seen":0})
}

fn model(world: &World, answer: Value) -> Arc<Mutex<Vec<String>>> {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&requests);
    world.kit.state.put(Fetch::new(sender_of(move |request| {
        assert_eq!(request.redirect, Redirect::Refuse);
        let body = String::from_utf8(request.body.unwrap().to_vec()).unwrap();
        recorded.lock().unwrap().push(body);
        let auth = |key: &str| request.headers.iter().any(|(name, val)| name == key && val.contains("private-key"));
        let reply = if request.url.contains("anthropic.com") {
            assert!(auth("x-api-key"));
            json!({"content":[{"type":"text","text":answer.to_string()}]})
        } else if request.url.contains("chat/completions") {
            assert!(auth("authorization"));
            json!({"choices":[{"message":{"content":answer.to_string()}}]})
        } else {
            assert!(!auth("authorization"));
            json!({"message":{"content":answer.to_string()}})
        };
        async move { Ok(Answer::new(200, reply.to_string())) }
    })));
    requests
}

#[tokio::test]
async fn lists_models_without_credentials_and_checks_all_four_protocols() {
    let world = setup().await;
    let requests = model(&world, json!({"answer":"Done","edits":[],"moves":[]}));
    let settings = world.ask(&world.eva, "/api/assistant", None).await;
    assert_eq!(settings.status, 200);
    assert!(!settings.text().contains("private-key"));
    assert_eq!(settings.json()["providers"].as_array().unwrap().len(), 4);
    for name in ["ollama", "openai", "claude", "gemini"] {
        let mut q = question();
        q["provider"] = json!(name);
        q["scope"] = json!("Home.md");
        let answer = world.ask(&world.eva, "/api/assistant", Some(q)).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(answer.json()["turns"][0]["answer"], "Done");
    }
    let log = requests.lock().unwrap();
    assert_eq!(log.len(), 4);
    assert!(log.iter().all(|body| body.contains("Public text") && !body.contains("Private text") && !body.contains("private-key")));
}

#[tokio::test]
async fn access_to_conversations_is_personal_and_checked_again_after_a_folder_closes() {
    let world = setup().await;
    let requests = model(&world, json!({"answer":"A draft","edits":[{"path":"New.md","content":"# Draft"}],"moves":[]}));
    let (_, reader) = world.kit.create("Tom", Kind::Person, Role::Reader, None).await;
    for token in [&world.agent, &reader] {
        assert_eq!(world.ask(token, "/api/assistant", Some(question())).await.status, 403);
    }
    assert!(requests.lock().unwrap().is_empty());
    let mut q = question();
    q["scope"] = json!("staff/Plan.md");
    let response = world.ask(&world.eva, "/api/assistant", Some(q.clone())).await;
    assert_eq!(response.status, 200, "{}", response.text());
    let chat = response.json();
    assert_eq!(chat["turns"][0]["edits"][0]["report"]["does"], "create");
    assert_eq!(world.ask(&world.eva, "/api/document?path=New.md", None).await.status, 404);
    let path = format!("/api/assistant/{}", chat["id"]);
    assert_eq!(world.ask(&world.owner, &path, None).await.status, 404);
    assert_eq!(world.ask(&world.eva, &path, None).await.status, 200);
    q["id"] = chat["id"].clone();
    assert_eq!(world.ask(&world.eva, "/api/assistant", Some(q.clone())).await.status, 409);
    q["seen"] = json!(1);
    let second = world.ask(&world.eva, "/api/assistant", Some(q.clone())).await;
    assert_eq!(second.status, 200, "{}", second.text());
    assert_eq!(second.json()["turns"].as_array().unwrap().len(), 2);
    world.close("staff", &[]).await;
    assert_eq!(world.ask(&world.eva, &path, None).await.status, 404);
    assert_eq!(world.ask(&world.eva, "/api/assistant", Some(q)).await.status, 404);
    assert_eq!(requests.lock().unwrap().len(), 2);
    assert_eq!(world.kit.bearer_as("DELETE", &world.eva, &path, None).await.status, 200);
    assert_eq!(world.ask(&world.eva, "/api/assistant", None).await.json()["chats"], json!([]));
}

#[tokio::test]
async fn never_sends_hidden_documents_or_trusts_a_model_to_delete_or_pick_a_revision() {
    let world = setup().await;
    world.close("staff", &[]).await;
    let requests = model(&world, json!({"answer":"A move","edits":[],"moves":[{"path":"Home.md","new_path":"Archive/Home.md"}]}));
    let result = world.ask(&world.eva, "/api/assistant", Some(question())).await;
    assert_eq!(result.status, 200, "{}", result.text());
    assert_eq!(result.json()["turns"][0]["edits"][0]["base_revision"], world.read("Home.md").await["revision"]);
    assert!(!requests.lock().unwrap()[0].contains("staff/Plan.md"));
    for edit in [
        json!({"path":"Home.md","action":"delete"}),
        json!({"path":"staff/Secret.md","content":"# Test"}),
        json!({"path":"../New.md","content":"# Test"}),
        json!({"path":"Home.md","content":"# Test","base_revision":1}),
    ] {
        model(&world, json!({"answer":"Unsafe","edits":[edit],"moves":[]}));
        assert_eq!(world.ask(&world.eva, "/api/assistant", Some(question())).await.status, 422);
    }
}

#[tokio::test]
async fn organization_uses_only_the_catalog_and_keeps_names_and_extensions() {
    let world = setup().await;
    let requests =
        model(&world, json!({"answer":"Proposed move","edits":[],"moves":[{"folder":"Archive","paths":["Home.md","staff/Plan.md"]}]}));
    let mut q = question();
    q["task"] = json!("organize");
    let result = world.ask(&world.owner, "/api/assistant", Some(q)).await;
    assert_eq!(result.status, 200, "{}", result.text());
    let chat = result.json();
    assert_eq!(chat["turns"][0]["edits"][0]["new_path"], "Archive/Home.md");
    assert_eq!(chat["turns"][0]["edits"][1]["new_path"], "Archive/Plan.md");
    assert_eq!(world.read("Home.md").await["content"], "# Home\nPublic text");
    let requests = requests.lock().unwrap();
    assert!(!requests[0].contains("Private text"));
    assert!(requests[0].contains("staff/Plan.md"));
}
