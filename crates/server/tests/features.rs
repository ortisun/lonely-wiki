//! Deployment switches apply to the shell and to direct HTTP requests independently.
mod kit;

use kit::Kit;
use lonely_wiki_server::{
    config::{Config, Features},
    principals::{Kind, Role},
};
use serde_json::{Value, json};

fn settings(pairs: &[(&str, &str)]) -> Config {
    Config::read(|name| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value).to_owned()))
}

#[test]
fn existing_agents_and_configured_models_keep_working_unless_switched_off() {
    let model = ("WIKI_AI_OLLAMA_MODEL", "local");
    assert_eq!(settings(&[]).features, Features { anonymous: None, mcp: true, chat: false });
    assert!(!settings(&[("WIKI_AI_OPENAI_MODEL", "missing-key")]).features.chat);
    assert!(settings(&[model, ("WIKI_CHAT_ENABLED", "")]).features.chat);
    assert_eq!(
        settings(&[("WIKI_MCP_ENABLED", " OFF "), ("WIKI_CHAT_ENABLED", "True")]).features,
        Features { anonymous: None, mcp: false, chat: true }
    );
    for value in ["0", "false", "off", "invalid"] {
        let config = settings(&[model, ("WIKI_CHAT_ENABLED", value), ("WIKI_MCP_ENABLED", value)]);
        assert_eq!(config.features, Features { anonymous: None, mcp: false, chat: false });
        assert!(config.assistant.is_empty());
    }
}

#[tokio::test]
async fn switches_control_the_transport_and_all_chat_routes_independently() {
    for (mcp, chat) in [(true, true), (true, false), (false, true), (false, false)] {
        let kit = Kit::with(|config| {
            let env = settings(&[
                ("WIKI_MCP_ENABLED", if mcp { "1" } else { "0" }),
                ("WIKI_CHAT_ENABLED", if chat { "1" } else { "0" }),
                ("WIKI_AI_OPENAI_MODEL", "demo"),
                ("WIKI_AI_OPENAI_KEY", "test-key"),
            ]);
            config.features = env.features;
            config.assistant = env.assistant;
        })
        .await;
        let owner = kit.owner_token().await;
        let (_, agent) = kit.create("Bot", Kind::Agent, Role::Proposer, None).await;
        let (_, reader) = kit.create("Reader", Kind::Person, Role::Reader, None).await;
        for (token, may_chat) in [(&owner, chat), (&agent, false), (&reader, false)] {
            let me = kit.bearer(token, "/api/me", None).await;
            assert_eq!(me.json()["features"], json!({"mcp":mcp, "chat":may_chat}));
            assert!(!me.text().contains("test-key"));
            let index = kit.bearer(token, "/api/assistant", None).await;
            assert_eq!(
                index.status,
                if may_chat {
                    200
                } else if chat {
                    403
                } else {
                    404
                }
            );
        }
        if !chat {
            for (method, path) in [("POST", "/api/assistant"), ("GET", "/api/assistant/1"), ("DELETE", "/api/assistant/1")] {
                assert_eq!(kit.bearer_as(method, &owner, path, Some(json!({}))).await.status, 404);
            }
        }
        let auth = format!("Bearer {agent}");
        let headers = [("authorization", auth.as_str()), ("accept", "application/json, text/event-stream")];
        let list = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"});
        let response = kit.ask_with("POST", "/mcp", "", Some(list), &headers).await;
        if mcp {
            assert_eq!(response.status, 200);
            assert!(response.text().contains("read_document"));
            assert_eq!(kit.bearer("", "/mcp", None).await.status, 401);
        } else {
            assert_eq!(response.status, 404);
            for method in ["GET", "DELETE", "PUT"] {
                assert_eq!(kit.bearer_as(method, &agent, "/mcp", None).await.status, 404);
            }
        }
    }
}

#[tokio::test]
async fn visitor_defaults_apply_to_documents_and_feeds_until_an_owner_changes_them() {
    for (value, public) in [("true", true), ("0", false), ("invalid", false), ("", false)] {
        let kit = Kit::with(|config| {
            config.features = settings(&[("WIKI_ANONYMOUS_ENABLED", value)]).features;
        })
        .await;
        let owner = kit.owner_token().await;
        assert_eq!(kit.session("").await, if public { 200 } else { 401 });
        assert_eq!(kit.bearer("", "/api/documents", None).await.status, if public { 200 } else { 401 });
        for path in ["/sitemap.xml", "/feed.xml"] {
            assert_eq!(kit.bearer("", path, None).await.status, if public { 200 } else { 404 });
        }
        assert_eq!(kit.bearer("", "/robots.txt", None).await.text().contains("Sitemap:"), public);
        assert_eq!(kit.bearer(&owner, "/api/visitors", Some(json!({"on": !public}))).await.status, 200);
        assert_eq!(kit.session("").await, if public { 401 } else { 200 });
        let admin = kit.bearer(&owner, ADMIN, None).await.json();
        assert_eq!(admin["anonymous"], !public);
        assert_eq!(admin["defaults"]["anonymous"], public);
    }
}

#[tokio::test]
async fn anonymous_readers_cannot_open_closed_pages_write_or_use_chat_and_mcp() {
    let kit = Kit::with(|config| {
        config.features = settings(&[("WIKI_ANONYMOUS_ENABLED", "1"), ("WIKI_CHAT_ENABLED", "1")]).features;
    })
    .await;
    let owner = kit.owner_token().await;
    let edits = json!({"message":"publish","publish":true,"edits":[
        {"action":"write","path":"Home.md","content":"Welcome"},
        {"action":"write","path":"staff/Plan.md","content":"Private"}
    ]});
    assert_eq!(kit.bearer(&owner, "/api/changes", Some(edits.clone())).await.status, 200);
    assert_eq!(kit.bearer(&owner, "/api/closed", Some(json!({"folder":"staff","readers":[]}))).await.status, 200);
    let visitor = kit.me("").await;
    assert_eq!(visitor["visitor"], true);
    assert_eq!(visitor["features"]["chat"], false);
    assert_eq!(visitor["can"], json!({"propose":false,"publish":false,"manage":false,"comment":false}));
    assert_eq!(kit.bearer("", "/api/document?path=Home.md", None).await.status, 200);
    let private = "/api/document?path=staff/Plan.md";
    assert_eq!(kit.bearer("", private, None).await.status, 404);
    assert_eq!(kit.bearer(&owner, private, None).await.status, 200);
    for path in ["/api/documents", "/sitemap.xml", "/feed.xml"] {
        assert!(!kit.bearer("", path, None).await.text().contains("Plan.md"));
    }
    for path in ["/api/access", "/api/assistant", "/api/changes", "/mcp"] {
        assert_eq!(kit.bearer("", path, None).await.status, 401);
    }
    assert_eq!(kit.bearer("", "/api/changes", Some(edits)).await.status, 401);
}

const ADMIN: &str = "/api/admin/features";

fn change(revision: &Value) -> Value {
    json!({"revision":revision,"anonymous":true,"mcp":false,"chat":true,
        "ai":{"provider":"openai","model":"chosen","max_tokens":1024,"temperature":20,"timeout":30}})
}

#[tokio::test]
async fn installation_creates_one_owner_and_only_that_owner_can_change_the_defaults() {
    let kit = Kit::with(|c| c.owner = "Admin".into()).await;
    let owner = kit.owner_token().await;
    assert!(kit.principals().owner_token(false).await.expect("check owner").is_none());
    assert_eq!(kit.bearer(&owner, "/api/me", None).await.json()["name"], "Admin");
    let (_, editor) = kit.create("Editor", Kind::Person, Role::Editor, None).await;
    let (_, agent) = kit.create("Bot", Kind::Agent, Role::Proposer, None).await;
    for (token, status) in [("", 401), (editor.as_str(), 403), (agent.as_str(), 403)] {
        for body in [None, Some(json!({}))] {
            assert_eq!(kit.bearer(token, ADMIN, body).await.status, status);
        }
    }
    let first = kit.bearer(&owner, ADMIN, None).await.json();
    assert_eq!(first["can_store"], false);
    let mut next = change(&first["revision"]);
    next["credential"] = json!({"provider":"openai","value":"do-not-print"});
    let denied = kit.bearer(&owner, ADMIN, Some(next.clone())).await;
    assert_eq!(denied.status, 409);
    assert!(!denied.text().contains("do-not-print"));
    assert_eq!(kit.session("").await, 401);
    next["credential"] = Value::Null;
    next["ai"]["provider"] = json!("ollama");
    next["ai"]["max_tokens"] = json!(9000);
    assert_eq!(kit.bearer(&owner, ADMIN, Some(next.clone())).await.status, 400);
    next["ai"]["max_tokens"] = json!(1024);
    let applied = kit.bearer(&owner, ADMIN, Some(next.clone())).await;
    assert_eq!(applied.status, 200, "{}", applied.text());
    assert_eq!(kit.bearer(&owner, ADMIN, Some(next)).await.status, 409);
    assert_eq!(kit.session("").await, 200);
    assert_eq!(kit.bearer("", ADMIN, None).await.status, 401);
    assert_eq!(kit.bearer(&agent, "/mcp", None).await.status, 404);
    assert_eq!(kit.bearer(&editor, "/api/assistant", None).await.json()["providers"], json!([{"id":"ollama","model":"chosen"}]));
    let reset = json!({"revision":applied.json()["revision"],"anonymous":null,"mcp":null,"chat":null,"ai":null});
    assert_eq!(kit.bearer(&owner, ADMIN, Some(reset)).await.status, 200);
    assert_eq!(kit.session("").await, 401);
    assert_eq!(kit.bearer("", "/mcp", None).await.status, 401);
    assert_eq!(kit.bearer(&editor, "/api/assistant", None).await.status, 404);
}

#[tokio::test]
async fn a_key_is_encrypted_and_can_be_rotated_without_revealing_it_to_a_browser() {
    use lonely_wiki_server::{
        db::Queries,
        fetch::{Answer, Fetch, sender_of},
    };
    use std::time::Duration;
    const MASTER: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
    let kit = Kit::with(|cfg| {
        let mut env = settings(&[("WIKI_AI_MASTER_KEY", MASTER), ("WIKI_AI_OPENAI_KEY", "old-env")]);
        env.data.clone_from(&cfg.data);
        env.web.clone_from(&cfg.web);
        env.address.clone_from(&cfg.address);
        env.lonely_chart = None;
        *cfg = env;
    })
    .await;
    let owner = kit.owner_token().await;
    let (_, editor) = kit.create("Editor", Kind::Person, Role::Editor, None).await;
    let mut admin = kit.bearer(&owner, ADMIN, None).await.json();
    assert_eq!(admin["can_store"], true);
    for key in [Some("secret-one"), Some("secret-two"), None] {
        let mut update = change(&admin["revision"]);
        update["credential"] = json!({"provider":"openai","value":key});
        let reply = kit.bearer(&owner, ADMIN, Some(update)).await;
        assert_eq!(reply.status, 200);
        admin = reply.json();
        let provider = if key.is_some() { "stored" } else { "environment" };
        assert_eq!(admin["providers"][1]["credential"], provider);
        let stored = kit.db().first("select value from settings where key='features'", &[]).await.expect("query").expect("row");
        let raw: String = stored.try_get(0).expect("settings text");
        for secret in ["secret-one", "secret-two", "old-env", MASTER] {
            assert!(!raw.contains(secret));
            assert!(!admin.to_string().contains(secret));
            assert!(!format!("{:?}", kit.state.config()).contains(secret));
            assert!(!kit.bearer(&editor, "/api/assistant", None).await.text().contains(secret));
        }
        kit.state.put(Fetch::new(sender_of(move |request| {
            assert!(
                request
                    .headers
                    .iter()
                    .any(|(name, value)| name == "authorization" && value == &format!("Bearer {}", key.unwrap_or("old-env")))
            );
            assert_eq!(request.wait, Some(Duration::from_secs(30)));
            let body: Value = serde_json::from_slice(&request.body.expect("request body")).expect("JSON");
            assert_eq!(body["max_completion_tokens"], 1024);
            assert_eq!(body["model"], "chosen");
            async move {
                Ok(Answer::new(
                    200,
                    json!({"choices":[{"message":{"content":"{\"answer\":\"OK\",\"edits\":[],\"moves\":[]}"}}]}).to_string(),
                ))
            }
        })));
        let question = json!({"provider":"openai","prompt":"hello","scope":"","language":"en","seen":0});
        assert_eq!(kit.bearer(&editor, "/api/assistant", Some(question)).await.status, 200);
    }
}
