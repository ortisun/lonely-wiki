//! What the tests of `settings` and `favorites` share: the wiki of `beforeEach` in
//! `apps/server/test/own.test.ts`, and its helpers under the names they have there.
//!
//! Everything is asked through the addresses that a browser calls, as in the TypeScript:
//! [`World::wiki_of`] asks `/api/me` for the name, the logo and the menu, [`World::sign_in`]
//! asks `/api/sign-in`, and [`World::read`] reads a document at `/api/document`.
#![allow(dead_code, clippy::missing_panics_doc, clippy::must_use_candidate)]

use lonely_wiki_core::js::encode_uri_component;
use lonely_wiki_server::principals::{Kind, Principal, Role};
use lonely_wiki_server::view::{self, View};
use serde_json::{Map, Value, json};

use crate::kit::{Answer, Kit};

/// One transparent pixel, as a PNG in base64: `PIXEL` of `own.test.ts`.
pub const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/// What `beforeEach` of `own.test.ts` makes: the owner "Ana", the editor "Eva" and the agent
/// "bot", who proposes.
pub struct World {
    /// The wiki of the test.
    pub kit: Kit,
    /// The token of the owner.
    pub owner: String,
    /// The token of the editor.
    pub eva: String,
    /// The number of the editor.
    pub eva_id: i32,
    /// The token of the agent.
    pub agent: String,
}

/// The wiki of one test of `own.test.ts`.
pub async fn world() -> World {
    let kit = Kit::new().await;
    let (_, owner) = kit.create("Ana", Kind::Person, Role::Owner, None).await;
    let (second, eva) = kit.create("Eva", Kind::Person, Role::Editor, None).await;
    let (_, agent) = kit.create("bot", Kind::Agent, Role::Proposer, None).await;
    World { kit, owner, eva, eva_id: second.id, agent }
}

/// `write(path, content)` of `own.test.ts`: a new document.
pub fn write(path: &str, content: &str) -> Value {
    json!({ "action": "write", "path": path, "content": content, "base_revision": null })
}

/// A document that moves, over the revision that was read.
pub fn moves(path: &str, new_path: &str, base: &Value) -> Value {
    json!({ "action": "write", "path": path, "new_path": new_path, "base_revision": base })
}

/// A document that is deleted, over the revision that was read.
pub fn deletes(path: &str, base: &Value) -> Value {
    json!({ "action": "delete", "path": path, "base_revision": base })
}

impl World {
    /// `ask` of `own.test.ts`: with a body it is a POST, without one a GET, and the empty
    /// token is nobody.
    pub async fn ask(&self, token: &str, path: &str, body: Option<Value>) -> Answer {
        self.kit.bearer(token, path, body).await
    }

    /// The owner or someone else publishes some edits.
    pub async fn publish(&self, token: &str, edits: Value) -> Answer {
        let answer = self.ask(token, "/api/changes", Some(json!({ "message": "x", "publish": true, "edits": edits }))).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer
    }

    /// The view that the server gives the bearer of a token, and the one of a visitor for the
    /// empty token.
    pub async fn view(&self, token: &str) -> View {
        let user = if token.is_empty() { Principal::visitor() } else { self.kit.principals().by_token(token).await.unwrap().unwrap() };
        view::of(&self.kit.state, user).await.unwrap()
    }

    /// The wiki as a visitor sees it, which is how the name and the logo are public: `open()`
    /// of `app.ts`.
    pub async fn open(&self) -> View {
        self.view("").await
    }

    /// `read` of `own.test.ts`: a document as `/api/document` answers it to the owner, with
    /// its `id` and its `revision`.
    pub async fn read(&self, path: &str) -> Value {
        let answer = self.ask(&self.owner, &format!("/api/document?path={}", encode_uri_component(path)), None).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer.json()
    }

    /// The owner closes a folder to everyone but these readers.
    pub async fn close(&self, folder: &str, readers: &[i32]) -> Answer {
        let answer = self.ask(&self.owner, "/api/closed", Some(json!({ "folder": folder, "readers": readers }))).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer
    }

    /// `settings(changes)` of `own.test.ts`: the owner saves no name, no logo and no menu, but
    /// for what the test changes.
    pub async fn settings(&self, changes: Value) -> Answer {
        self.settings_as(&self.owner, changes).await
    }

    /// The same, by someone else.
    pub async fn settings_as(&self, token: &str, changes: Value) -> Answer {
        let mut body = Map::new();
        body.insert("name".to_owned(), json!(""));
        body.insert("logo".to_owned(), Value::Null);
        body.insert("menu".to_owned(), json!([]));
        if let Value::Object(changes) = changes {
            body.extend(changes);
        }
        self.ask(token, "/api/settings", Some(Value::Object(body))).await
    }

    /// What `GET /api/settings` answers the owner.
    pub async fn for_owner(&self) -> Value {
        let answer = self.ask(&self.owner, "/api/settings", None).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer.json()
    }

    /// `wikiOf(token)` of `own.test.ts`: the `wiki` of `/api/me`, which is what `settings`
    /// shows to one reader. The empty token is a visitor.
    pub async fn wiki_of(&self, token: &str) -> Value {
        let answer = self.ask(token, "/api/me", None).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer.json()["wiki"].clone()
    }

    /// What `/api/sign-in` answers to whoever did not sign in.
    pub async fn sign_in(&self) -> Value {
        let answer = self.ask("", "/api/sign-in", None).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer.json()
    }

    /// What `/api/sign-in` says of whose wiki this is: its name and its logo, which is what
    /// `toMatchObject` of `own.test.ts` compares.
    pub async fn brand(&self) -> Value {
        let shown = self.sign_in().await;
        json!({ "name": shown["name"], "logo": shown["logo"] })
    }

    /// The labels of the menu that someone is shown.
    pub async fn labels(&self, token: &str) -> Vec<String> {
        let wiki = self.wiki_of(token).await;
        wiki["menu"].as_array().unwrap().iter().map(|one| one["label"].as_str().unwrap().to_owned()).collect()
    }
}
