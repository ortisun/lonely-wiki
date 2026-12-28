//! Deployment switches apply to the shell and to direct HTTP requests independently.
mod kit;

use kit::Kit;
use lonely_wiki_server::{
    config::{Config, Features},
    principals::{Kind, Role},
};
use serde_json::json;

fn settings(pairs: &[(&str, &str)]) -> Config {
    Config::read(|name| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value).to_owned()))
}

#[test]
fn existing_agents_and_configured_models_keep_working_unless_switched_off() {
    let model = ("WIKI_AI_OLLAMA_MODEL", "local");
    assert_eq!(settings(&[]).features, Features { mcp: true, chat: false });
    assert!(!settings(&[("WIKI_AI_OPENAI_MODEL", "missing-key")]).features.chat);
    assert!(settings(&[model, ("WIKI_CHAT_ENABLED", "")]).features.chat);
    assert_eq!(settings(&[("WIKI_MCP_ENABLED", " OFF "), ("WIKI_CHAT_ENABLED", "True")]).features, Features { mcp: false, chat: true });
    for value in ["0", "false", "off", "invalid"] {
        let config = settings(&[model, ("WIKI_CHAT_ENABLED", value), ("WIKI_MCP_ENABLED", value)]);
        assert_eq!(config.features, Features { mcp: false, chat: false });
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
