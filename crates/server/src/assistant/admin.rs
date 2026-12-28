//! Owner-managed feature defaults and model selection. Service URLs come only from
//! the installation. The HTTP response is assembled separately from encrypted storage.
use std::collections::BTreeMap;

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};
use axum::{
    Router,
    extract::{FromRequestParts, State},
    http::request::Parts,
    response::Response,
    routing::get,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{Provider, model};
use crate::auth::{User, person};
use crate::db::{Queries, json_answer};
use crate::errors::{Error, Result};
use crate::input::{Input, boolean, int, object, one_of, string};
use crate::principals::{Role, require_role};
use crate::state::AppState;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Installation {
    master: Option<[u8; 32]>,
    catalog: Vec<Provider>,
}

impl Installation {
    pub(crate) fn read(set: impl Fn(&str) -> Option<String>) -> Self {
        let master = set("WIKI_AI_MASTER_KEY").and_then(|raw| {
            let key = STANDARD.decode(raw.trim()).ok().and_then(|v| v.try_into().ok());
            if key.is_none() {
                eprintln!("Invalid WIKI_AI_MASTER_KEY. Expected 32 bytes in Base64. Stored AI credentials are unavailable.");
            }
            key
        });
        Self { master, catalog: model::catalog(set) }
    }

    fn cipher(&self) -> Option<RandomizedNonceKey> {
        RandomizedNonceKey::new(&AES_256_GCM, self.master.as_ref()?).ok()
    }

    fn seal(&self, provider: &str, value: String) -> Result<String> {
        let key = self.cipher().ok_or_else(|| Error::wiki(409, "Configure WIKI_AI_MASTER_KEY before saving a key."))?;
        let mut bytes = value.into_bytes();
        let nonce = key
            .seal_in_place_append_tag(Aad::from(provider.as_bytes()), &mut bytes)
            .map_err(|_| Error::internal("Could not encrypt the model credential."))?;
        Ok(STANDARD.encode([nonce.as_ref().as_slice(), &bytes].concat()))
    }

    fn open(&self, provider: &str, sealed: &str) -> Option<String> {
        let mut bytes = STANDARD.decode(sealed).ok()?;
        let (nonce, payload) = bytes.split_at_mut_checked(12)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let plain = self.cipher()?.open_in_place(nonce, Aad::from(provider.as_bytes()), payload).ok()?;
        String::from_utf8(plain.to_vec()).ok()
    }
}

#[derive(Serialize, Deserialize)]
struct Selection {
    provider: String,
    model: String,
    max_tokens: u32,
    timeout: u64,
    temperature: u16,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Policy {
    version: u64,
    mcp: Option<bool>,
    chat: Option<bool>,
    ai: Option<Selection>,
    keys: BTreeMap<String, String>,
    // The existing Access screen shares this preference.
    #[serde(skip)]
    anonymous: Option<bool>,
}

async fn read(db: &impl Queries) -> Result<Policy> {
    let mut policy = Policy::default();
    let mut anonymous = None;
    for row in db.query("select key, value from settings where key in ('features', 'public')", &[]).await? {
        let value: String = row.try_get(1)?;
        if row.try_get::<_, String>(0)? == "features" {
            policy = serde_json::from_str(&value)?;
        } else {
            anonymous = Some(value == "yes");
        }
    }
    policy.anonymous = anonymous;
    Ok(policy)
}

pub(crate) async fn load(state: &AppState) -> Result<Policy> {
    read(state.db()).await
}

impl Policy {
    pub(crate) fn mcp(&self, state: &AppState) -> bool {
        self.mcp.unwrap_or(state.config().features.mcp)
    }

    pub(crate) fn chat(&self, state: &AppState) -> bool {
        self.chat.unwrap_or(state.config().features.chat)
    }

    fn revision(&self) -> String {
        format!(
            "{}-{}",
            self.version,
            match self.anonymous {
                Some(true) => "on",
                Some(false) => "off",
                None => "default",
            }
        )
    }

    fn credential(&self, state: &AppState, provider: &Provider) -> Option<String> {
        match self.keys.get(provider.id) {
            Some(sealed) => state.config().ai.open(provider.id, sealed),
            None => provider.key.clone(),
        }
    }

    pub(super) fn providers(&self, state: &AppState) -> Vec<Provider> {
        let cfg = state.config();
        let Some(ai) = &self.ai else {
            // Restoring the model defaults uses only the installation's choices.
            if cfg.features.chat {
                return cfg.assistant.clone();
            }
            return cfg.ai.catalog.iter().filter(|p| p.ready()).cloned().collect();
        };
        let Some(mut p) = cfg.ai.catalog.iter().find(|p| p.id == ai.provider).cloned() else { return vec![] };
        p.key = self.credential(state, &p);
        p.model.clone_from(&ai.model);
        p.max_tokens = ai.max_tokens;
        p.timeout = ai.timeout;
        p.temperature = ai.temperature;
        if p.ready() { vec![p] } else { vec![] }
    }

    fn response(&self, state: &AppState) -> Response {
        let cfg = state.config();
        let providers: Vec<_> = cfg
            .ai
            .catalog
            .iter()
            .map(|p| {
                let credential = if self.keys.contains_key(p.id) {
                    if self.credential(state, p).is_some() { "stored" } else { "locked" }
                } else if p.key.is_some() {
                    "environment"
                } else {
                    "none"
                };
                json!({"id":p.id,"model":p.model,"credential":credential,"available":p.ready()})
            })
            .collect();
        let mut response = json_answer(&json!({
            "revision":self.revision(), "mcp":self.mcp,"chat":self.chat,"anonymous":self.anonymous,"ai":self.ai,
            "defaults":{"anonymous":cfg.features.anonymous.unwrap_or(false),"mcp":cfg.features.mcp,"chat":cfg.features.chat},
            "can_store":cfg.ai.master.is_some(),"providers":providers
        }));
        response.headers_mut().insert("cache-control", axum::http::HeaderValue::from_static("no-store"));
        response
    }
}

// Every chat route, including private history and deletion, checks the live policy.
impl FromRequestParts<AppState> for Policy {
    type Rejection = Error;
    async fn from_request_parts(_: &mut Parts, state: &AppState) -> Result<Self> {
        let policy = load(state).await?;
        if !policy.chat(state) {
            return Err(Error::wiki(404, "There is no such address in the API."));
        }
        Ok(policy)
    }
}

pub(crate) fn routes() -> Router<AppState> {
    Router::new().route("/api/admin/features", get(show).post(save))
}

async fn show(State(state): State<AppState>, User(user): User) -> Result<Response> {
    require_role(person(&user)?, Role::Owner)?;
    Ok(load(&state).await?.response(&state))
}

#[derive(Deserialize)]
struct KeyChange {
    provider: String,
    value: Option<String>,
}

#[derive(Deserialize)]
struct Update {
    revision: String,
    anonymous: Option<bool>,
    mcp: Option<bool>,
    chat: Option<bool>,
    ai: Option<Selection>,
    credential: Option<KeyChange>,
}

async fn save(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    require_role(person(&user)?, Role::Owner)?;
    let mut update: Update = input
        .read(&object([
            ("revision", string().max(48)),
            ("anonymous", boolean().nullable()),
            ("mcp", boolean().nullable()),
            ("chat", boolean().nullable()),
            (
                "ai",
                object([
                    ("provider", one_of(["ollama", "openai", "claude", "gemini"])),
                    ("model", string().min(1).max(160)),
                    ("max_tokens", int().min(256).max(8192)),
                    ("timeout", int().min(5).max(300)),
                    ("temperature", int().min(0).max(100)),
                ])
                .nullable(),
            ),
            (
                "credential",
                object([("provider", one_of(["openai", "claude", "gemini"])), ("value", string().min(1).max(4096).nullable())])
                    .nullable()
                    .optional(),
            ),
        ]))
        .map_err(|_| Error::wiki(400, "Check the feature and model settings."))?;
    if let Some(ai) = &mut update.ai {
        ai.model = ai.model.trim().to_owned();
        if ai.model.is_empty() || ai.model.chars().any(char::is_control) {
            return Err(Error::wiki(400, "Enter a model name."));
        }
    }
    let tx = state.db().begin().await?;
    tx.execute("insert into settings (key,value) values ('features','{}') on conflict do nothing", &[]).await?;
    tx.query("select key from settings where key in ('features','public') order by key for update", &[]).await?;
    let mut policy = read(&tx).await?;
    if policy.revision() != update.revision {
        return Err(Error::wiki(409, "The settings changed. Reload and try again."));
    }
    if let Some(change) = update.credential {
        if let Some(value) = change.value {
            if !value.bytes().all(|c| c.is_ascii_graphic()) {
                return Err(Error::wiki(400, "Check the API key."));
            }
            let sealed = state.config().ai.seal(&change.provider, value)?;
            policy.keys.insert(change.provider, sealed);
        } else {
            policy.keys.remove(&change.provider);
        }
    }
    policy.version += 1;
    policy.anonymous = update.anonymous;
    policy.mcp = update.mcp;
    policy.chat = update.chat;
    policy.ai = update.ai;
    if policy.chat(&state) && policy.ai.is_some() && policy.providers(&state).is_empty() {
        return Err(Error::wiki(400, "This provider needs a working API key."));
    }
    if let Some(on) = policy.anonymous {
        let value = if on { "yes" } else { "no" };
        tx.execute("insert into settings (key,value) values ('public',$1) on conflict (key) do update set value=excluded.value", &[&value])
            .await?;
    } else {
        tx.execute("delete from settings where key='public'", &[]).await?;
    }
    tx.execute("update settings set value=$1 where key='features'", &[&serde_json::to_string(&policy)?]).await?;
    tx.commit().await?;
    Ok(policy.response(&state))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_are_bound_to_the_provider_and_installation() {
        let setup = |byte: u8| Installation::read(|name| (name == "WIKI_AI_MASTER_KEY").then(|| STANDARD.encode([byte; 32])));
        let first = setup(3);
        let sealed = first.seal("claude", "test-value".into()).expect("encrypt");
        assert_eq!(first.open("claude", &sealed).as_deref(), Some("test-value"));
        assert!(first.open("gemini", &sealed).is_none());
        assert!(setup(4).open("claude", &sealed).is_none());
        assert!(first.open("claude", "invalid").is_none());
    }
}
