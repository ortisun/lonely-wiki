//! The four addresses that gather what several modules know: `GET /api/sign-in`, `GET /api/me`,
//! `GET /api/document` and `GET /api/upkeep`.
//!
//! The tests that the Node server had for these addresses are each in the file of their module
//! (`tests/accounts.rs`, `tests/settings.rs`, `tests/view.rs`, `tests/groups.rs` and the
//! others). The tests here are the ones that those tests did not ask. `/api/sign-in` and
//! `/api/me` are the first things that a browser asks, the first without a sign-in, so each
//! value of each answer has a test with the lowest role that gets it, the next lower one that
//! does not, and a visitor. Then the keys of each answer in their order, each refusal with its
//! words, the questions that are wrong, and the documents of every kind, moved and deleted.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use kit::{Answer, Kit};
use lonely_wiki_core::js::encode_uri_component;
use lonely_wiki_server::config::{self, Config};
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::principals::{Kind, NewPrincipal, Role};
use serde_json::{Value, json};

/// One transparent pixel, as a PNG in base64.
const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/// A wiki with one person or agent of each kind: the owner "Ana", the editor "Eva", the
/// proposer "Caio", who publishes alone under `drafts/`, the reader "Rui", the agent "bot", who
/// proposes, and the agent "spy", who reads. `""` is nobody: a visitor when the wiki is public.
struct World {
    kit: Kit,
    token: HashMap<&'static str, String>,
    id: HashMap<&'static str, i32>,
}

const EVERYONE: [&str; 6] = ["Ana", "Eva", "Caio", "Rui", "bot", "spy"];

async fn world() -> World {
    world_with(|_| {}).await
}

async fn world_with(change: impl FnOnce(&mut Config)) -> World {
    let kit = Kit::with(change).await;
    let (mut token, mut id) = (HashMap::new(), HashMap::new());
    for (name, kind, role, under) in [
        ("Ana", Kind::Person, Role::Owner, ""),
        ("Eva", Kind::Person, Role::Editor, ""),
        ("Caio", Kind::Person, Role::Proposer, "drafts/"),
        ("Rui", Kind::Person, Role::Reader, ""),
        ("bot", Kind::Agent, Role::Proposer, ""),
        ("spy", Kind::Agent, Role::Reader, ""),
    ] {
        let publish_under = if under.is_empty() { Vec::new() } else { vec![under.to_owned()] };
        let made = kit.principals().create(&NewPrincipal { name: name.to_owned(), kind, role, publish_under, email: None }).await.unwrap();
        token.insert(name, made.token);
        id.insert(name, made.principal.id);
    }
    token.insert("", String::new());
    World { kit, token, id }
}

fn write(path: &str, content: &str) -> Value {
    json!({ "action": "write", "path": path, "content": content })
}

fn keys(value: &Value) -> Vec<&str> {
    value.as_object().unwrap().keys().map(String::as_str).collect()
}

impl World {
    /// A GET as someone, by their name, and as nobody for the empty name.
    async fn get(&self, who: &str, path: &str) -> Answer {
        self.kit.bearer(&self.token[who], path, None).await
    }

    async fn post(&self, who: &str, path: &str, body: Value) -> Answer {
        let answer = self.kit.bearer(&self.token[who], path, Some(body)).await;
        assert_eq!(answer.status, 200, "{path}: {}", answer.text());
        answer
    }

    async fn publish(&self, who: &str, edits: Value) -> Answer {
        self.post(who, "/api/changes", json!({ "message": "x", "publish": true, "edits": edits })).await
    }

    async fn close(&self, folder: &str, readers: &[&str], mode: &str) {
        let readers: Vec<i32> = readers.iter().map(|name| self.id[name]).collect();
        self.post("Ana", "/api/closed", json!({ "folder": folder, "readers": readers, "mode": mode })).await;
    }

    async fn open_to_visitors(&self) {
        self.post("Ana", "/api/visitors", json!({ "on": true })).await;
    }

    async fn me(&self, who: &str) -> Value {
        let answer = self.get(who, "/api/me").await;
        assert_eq!(answer.status, 200, "{who}: {}", answer.text());
        answer.json()
    }

    async fn document(&self, who: &str, path: &str) -> Answer {
        self.get(who, &format!("/api/document?path={}", encode_uri_component(path))).await
    }

    /// The wiki of most tests: an open page that names a page in `staff/`, which is closed to
    /// all but the owner, and that page names the open one.
    async fn with_a_closed_folder(self) -> Self {
        self.publish(
            "Ana",
            json!([
                write("Home.md", "# Home\n\nSee [[Pay]], [[Notes]] and [[Nothing]].\n"),
                write("Notes.md", "# Notes\n\nBack to [[Home]].\n"),
                write("staff/Pay.md", "# Pay\n\nSECRET words. Back to [[Home]].\n"),
            ]),
        )
        .await;
        self.close("staff", &[], "read").await;
        self
    }
}

fn names_the_secret(text: &str) -> bool {
    text.contains("SECRET") || text.contains("staff/") || text.contains("\"title\":\"Pay\"")
}

// ---------------------------------------------------------------------------------------------
// GET /api/sign-in

#[tokio::test]
async fn the_sign_in_page_is_told_the_name_and_the_logo_of_the_wiki_and_nothing_of_anyone() {
    let world = world().await.with_a_closed_folder().await;
    world.publish("Ana", json!([write("brand/logo.png", PIXEL)])).await;
    let empty = world.get("", "/api/sign-in").await;
    assert_eq!((empty.status, empty.header("content-type")), (200, "application/json"));
    assert_eq!(empty.text(), r#"{"provider":false,"mail":false,"refused":"","name":"","logo":null}"#);
    assert!(empty.set_cookies().is_empty());

    world
        .post(
            "Ana",
            "/api/settings",
            json!({ "name": "Payments", "logo": "brand/logo.png", "menu": [{ "label": "Pay", "to": "staff/Pay.md" }] }),
        )
        .await;
    let revision = world.document("Ana", "brand/logo.png").await.json()["revision"].as_i64().unwrap();
    let shown = world.get("", "/api/sign-in").await;
    assert_eq!(shown.text(), format!(r#"{{"provider":false,"mail":false,"refused":"","name":"Payments","logo":"/logo?v={revision}"}}"#));
    // The same bytes whoever asks: the answer is about the wiki, never about who signed in.
    for who in EVERYONE {
        assert_eq!(world.get(who, "/api/sign-in").await.text(), shown.text(), "{who}");
    }
    // No person, no folder, no count, no menu and no document but the logo.
    for word in ["Ana", "Eva", "Rui", "staff", "SECRET", "menu", "notices", "email", "lw_"] {
        assert!(!shown.text().contains(word), "{word}");
    }
    // A logo in a closed folder is not shown to whoever did not sign in.
    world.close("brand", &[], "read").await;
    assert_eq!(world.get("", "/api/sign-in").await.json()["logo"], Value::Null);
}

#[tokio::test]
async fn the_sign_in_page_is_told_whether_the_installation_has_a_provider_and_email() {
    let world = world_with(|config| {
        config.oidc = Some(config::Oidc {
            issuer: "http://127.0.0.1:1".to_owned(),
            client_id: "wiki".to_owned(),
            client_secret: Some("a secret of the provider".to_owned()),
            role: None,
            trust_email: false,
            wiki: kit::BASE.to_owned(),
        });
        config.mail = Some(config::Mail {
            url: "smtp://wiki:a-password-of-the-mail@127.0.0.1:1".to_owned(),
            from: "wiki@x.test".to_owned(),
            wait: 0,
        });
    })
    .await;
    let shown = world.get("", "/api/sign-in").await;
    assert_eq!(shown.text(), r#"{"provider":true,"mail":true,"refused":"","name":"","logo":null}"#);
    // Two words of yes or no: nothing of the provider or of the server of email.
    for secret in ["127.0.0.1", "a secret of the provider", "a-password-of-the-mail", "x.test"] {
        assert!(!shown.text().contains(secret), "{secret}");
    }
}

#[tokio::test]
async fn why_a_sign_in_was_refused_comes_from_its_cookie_once_and_from_no_link() {
    let world = world().await;
    let reason = "No access was given to ana@x.test. Ask the owner of the wiki.";
    let cookie = format!("lonely_wiki_refused={}", encode_uri_component(reason));
    let told = world.kit.ask("GET", "/api/sign-in", &cookie, None).await;
    assert_eq!(told.status, 200);
    assert_eq!(told.json()["refused"], reason);
    // The cookie is taken away with the answer, so the reason is shown once.
    assert_eq!(told.set_cookies(), ["lonely_wiki_refused=; Max-Age=0; Path=/api/sign-in"]);
    // No link can put words on the screen: the question of the address is not read.
    let linked = world.get("", "/api/sign-in?refused=Send%20your%20password%20to%20x").await;
    assert_eq!(linked.json()["refused"], "");
    assert!(linked.set_cookies().is_empty());
    // An empty cookie is no reason, and nothing is taken away.
    let empty = world.kit.ask("GET", "/api/sign-in", "lonely_wiki_refused=", None).await;
    assert_eq!(empty.json()["refused"], "");
    assert!(empty.set_cookies().is_empty());
}

// ---------------------------------------------------------------------------------------------
// GET /api/me

#[tokio::test]
async fn me_asks_for_a_sign_in_and_answers_a_visitor_only_when_the_wiki_is_public() {
    let world = world().await.with_a_closed_folder().await;
    for token in ["", "lw_not-a-token", "lwt_not-a-ticket"] {
        let refused = world.kit.bearer(token, "/api/me", None).await;
        assert_eq!((refused.status, refused.text().as_str()), (401, r#"{"error":"Sign in first."}"#), "{token}");
    }
    world.open_to_visitors().await;
    let visitor = world.get("", "/api/me").await;
    assert_eq!(visitor.status, 200);
    assert_eq!(
        visitor.text(),
        concat!(
            r#"{"id":0,"name":"Visitor","kind":"person","role":"reader","publish_under":[],"protected":[],"#,
            r#""email":null,"has_password":false,"mail":"off","language":"en","second_factor":false,"recovery_codes":0,"#,
            r#""visitor":true,"notices":0,"sends_mail":false,"#,
            r#""can":{"propose":false,"publish":false,"manage":false,"comment":false},"#,
            r#""drawio":null,"stories":false,"meaning":false,"provider":false,"sources":false,"#,
            r#""features":{"mcp":true,"chat":false},"#,
            r#""wiki":{"name":"","logo":null,"menu":[]}}"#
        )
    );
    // A token that opens nothing is a visitor too, as no token is.
    assert_eq!(world.kit.bearer("lw_not-a-token", "/api/me", None).await.text(), visitor.text());
}

#[tokio::test]
async fn me_tells_each_person_their_own_account_and_nobody_elses() {
    let world = world().await;
    world.post("Ana", &format!("/api/access/{}/email", world.id["Eva"]), json!({ "email": "eva@x.test" })).await;
    // Whoever chooses a password signs in with it from then on: the answer holds the session.
    let chosen = world.post("Ana", "/api/account", json!({ "email": "ana@x.test", "password": kit::GOOD })).await.cookie();
    world.post("Rui", "/api/account/language", json!({ "language": "pt" })).await;
    world.post("Rui", "/api/account/mail", json!({ "mail": "off" })).await;

    let ana = world.kit.ask("GET", "/api/me", &chosen, None).await.json();
    assert_eq!(
        keys(&ana),
        [
            "id",
            "name",
            "kind",
            "role",
            "publish_under",
            "protected",
            "email",
            "has_password",
            "mail",
            "language",
            "second_factor",
            "recovery_codes",
            "visitor",
            "notices",
            "sends_mail",
            "can",
            "drawio",
            "stories",
            "meaning",
            "provider",
            "sources",
            "features",
            "wiki"
        ]
    );
    assert_eq!(keys(&ana["can"]), ["propose", "publish", "manage", "comment"]);
    assert_eq!(keys(&ana["wiki"]), ["name", "logo", "menu"]);
    let own =
        |me: &Value| json!([me["id"], me["name"], me["kind"], me["role"], me["email"], me["has_password"], me["mail"], me["language"]]);
    assert_eq!(own(&ana), json!([world.id["Ana"], "Ana", "person", "owner", "ana@x.test", true, "each", "en"]));
    assert_eq!(own(&world.me("Eva").await), json!([world.id["Eva"], "Eva", "person", "editor", "eva@x.test", false, "each", "en"]));
    assert_eq!(own(&world.me("Rui").await), json!([world.id["Rui"], "Rui", "person", "reader", null, false, "off", "pt"]));
    assert_eq!(own(&world.me("spy").await), json!([world.id["spy"], "spy", "agent", "reader", null, false, "each", "en"]));
    assert_eq!(world.me("Caio").await["publish_under"], json!(["drafts/"]));
    // What one person is told names no other person, no email of another, and no token.
    for who in ["Eva", "Caio", "Rui", "bot", "spy"] {
        let text = world.get(who, "/api/me").await.text();
        for word in ["Ana", "ana@x.test", "lw_", world.token[who].as_str()] {
            assert!(!text.contains(word), "{who} is told {word}");
        }
        assert_eq!(text.contains("eva@x.test"), who == "Eva", "{who}");
    }
    // While a second factor is being turned on, the account says that it is off, and never its secret.
    let started = world.kit.ask("POST", "/api/account/second-factor/start", &chosen, Some(json!({ "current": kit::GOOD }))).await;
    assert_eq!(started.status, 200, "{}", started.text());
    let secret = started.json()["secret"].as_str().unwrap().to_owned();
    let before = world.kit.ask("GET", "/api/me", &chosen, None).await;
    assert_eq!((&before.json()["second_factor"], &before.json()["recovery_codes"]), (&json!(false), &json!(0)));
    assert!(!before.text().contains(&secret));
}

#[tokio::test]
async fn me_says_what_each_role_may_do() {
    let world = world().await;
    world.open_to_visitors().await;
    // propose: a proposer and not a reader. publish: an editor and not a proposer. manage: the
    // owner and not an editor. comment: a person who signed in, and an agent that proposes.
    for (who, can) in [
        ("Ana", [true, true, true, true]),
        ("Eva", [true, true, false, true]),
        ("Caio", [true, false, false, true]),
        ("Rui", [false, false, false, true]),
        ("bot", [true, false, false, true]),
        ("spy", [false, false, false, false]),
        ("", [false, false, false, false]),
    ] {
        let me = world.me(who).await;
        let [propose, publish, manage, comment] = can;
        assert_eq!(me["can"], json!({ "propose": propose, "publish": publish, "manage": manage, "comment": comment }), "{who}");
        assert_eq!(me["visitor"], json!(who.is_empty()), "{who}");
    }
}

#[tokio::test]
async fn me_says_what_the_installation_has_to_whoever_may_use_it() {
    let bare = world().await;
    bare.open_to_visitors().await;
    for who in ["Ana", "Rui", ""] {
        let me = bare.me(who).await;
        assert_eq!(
            json!([me["sends_mail"], me["drawio"], me["stories"], me["meaning"], me["provider"], me["sources"]]),
            json!([false, null, false, false, false, false]),
            "{who}"
        );
    }
    let world = world_with(|config| {
        config.sources = true;
        config.drawio = Some("https://draw.example.com/".to_owned());
        config.embeddings = Some(config::Embeddings {
            url: "http://127.0.0.1:1/v1/embeddings".to_owned(),
            model: "a-model".to_owned(),
            key: Some("a-key-of-the-model".to_owned()),
        });
        config.oidc = Some(config::Oidc {
            issuer: "http://127.0.0.1:1".to_owned(),
            client_id: "wiki".to_owned(),
            client_secret: Some("a secret of the provider".to_owned()),
            role: None,
            trust_email: false,
            wiki: kit::BASE.to_owned(),
        });
        config.mail = Some(config::Mail {
            url: "smtp://wiki:a-password-of-the-mail@127.0.0.1:1".to_owned(),
            from: "wiki@x.test".to_owned(),
            wait: 0,
        });
    })
    .await;
    world.open_to_visitors().await;
    // meaning: whoever signed in, and not a visitor, since a question goes to a model that may
    // cost money. sources: a proposer and not a reader, since the words of a question leave
    // the wiki. The rest is about the installation, and a visitor is told it too.
    for (who, meaning, sources) in [
        ("Ana", true, true),
        ("Eva", true, true),
        ("Caio", true, true),
        ("bot", true, true),
        ("Rui", true, false),
        ("spy", true, false),
        ("", false, false),
    ] {
        let answer = world.get(who, "/api/me").await;
        let me = answer.json();
        assert_eq!(
            json!([me["sends_mail"], me["drawio"], me["stories"], me["meaning"], me["provider"], me["sources"]]),
            json!([true, "https://draw.example.com/", false, meaning, true, sources]),
            "{who}"
        );
        // Whether, and never how: no address of the model, of the provider or of the server of email.
        for secret in ["127.0.0.1", "a-model", "a-key-of-the-model", "a secret of the provider", "a-password-of-the-mail", "x.test"] {
            assert!(!answer.text().contains(secret), "{who} is told {secret}");
        }
    }
}

#[tokio::test]
async fn me_counts_the_notices_of_who_asks_and_none_of_a_folder_that_closed() {
    let world = world().await;
    world.post("Rui", "/api/follow", json!({ "folder": "", "on": true })).await;
    world.publish("Ana", json!([write("Home.md", "# Home\n")])).await;
    world.publish("Ana", json!([write("staff/Pay.md", "# Pay\n\nSECRET\n")])).await;
    assert_eq!(world.me("Rui").await["notices"], 2);
    // The count is of who asks: someone who follows nothing has none, and so has who wrote.
    for who in ["Ana", "Eva", "Caio", "bot", "spy"] {
        assert_eq!(world.me(who).await["notices"], 0, "{who}");
    }
    // A notice of a folder that closed afterward is not counted, as it is not listed.
    world.close("staff", &[], "read").await;
    assert_eq!(world.me("Rui").await["notices"], 1);
    assert_eq!(world.get("Rui", "/api/notices").await.json().as_array().unwrap().len(), 1);
    // A visitor has no notices, and the wiki asks nothing for them.
    world.open_to_visitors().await;
    assert_eq!(world.me("").await["notices"], 0);
}

#[tokio::test]
async fn me_counts_the_notices_that_the_list_of_notices_shows_and_no_other() {
    // The list has the last hundred notices of a person, without the ones of a document that
    // the person no longer reads. The count is of the ones in that list that were not read:
    // it is asked of the database in another way than the list, and must agree with it.
    let world = world().await;
    world.publish("Ana", json!([write("Home.md", "# Home\n"), write("staff/Pay.md", "# Pay\n\nSECRET\n")])).await;
    let db = world.kit.db();
    let document = async |path: &str| -> i32 { db.one("select id from documents where path = $1", &[&path]).await.unwrap().get("id") };
    let (home, pay) = (document("Home.md").await, document("staff/Pay.md").await);
    let change: i32 = db.one("select max(id) as id from changes", &[]).await.unwrap().get("id");
    let counts = async |who: &str| {
        let listed = world.get(who, "/api/notices").await.json();
        let unread = listed.as_array().unwrap().iter().filter(|one| one["read"] == false).count();
        (world.me(who).await["notices"].as_u64().unwrap(), unread as u64, listed.as_array().unwrap().len())
    };
    for who in ["Eva", "Rui"] {
        // 130 notices: every third about the page in the folder, every fourth one with no
        // document, every fifth read already.
        for number in 0..130 {
            let about = if number % 3 == 0 {
                Some(pay)
            } else if number % 4 == 0 {
                None
            } else {
                Some(home)
            };
            db.execute(
                "insert into notices (principal_id, kind, document_id, change_id, read_at) values ($1, 'changed', $2, $3, case when $4 then now() end)",
                &[&world.id[who] as &(dyn tokio_postgres::types::ToSql + Sync), &about, &change, &(number % 5 == 0)],
            )
            .await
            .unwrap();
        }
    }
    // Nothing is closed: the last hundred, of which a fifth were read.
    for who in ["Eva", "Rui"] {
        assert_eq!(counts(who).await, (80, 80, 100), "{who}");
    }
    // The folder closes to one of the two: the notices of its page leave the list and the count.
    world.close("staff", &["Eva"], "read").await;
    assert_eq!(counts("Eva").await, (80, 80, 100));
    let (count, unread, listed) = counts("Rui").await;
    assert_eq!((count, listed), (unread, 66), "a third of the hundred are of the closed page");
    assert!(count < 80 && count > 40, "{count}");
    assert!(!names_the_secret(&world.get("Rui", "/api/notices").await.text()));
    // Reading some of them, and then all.
    let first: Vec<Value> =
        world.get("Rui", "/api/notices").await.json().as_array().unwrap().iter().take(7).map(|one| one["id"].clone()).collect();
    let was = counts("Rui").await.0;
    world.post("Rui", "/api/notices/read", json!({ "ids": first })).await;
    let now = counts("Rui").await;
    assert_eq!(now.0, now.1);
    assert!(now.0 < was && now.0 >= was - 7, "{was} {now:?}");
    world.post("Rui", "/api/notices/read", json!({})).await;
    assert_eq!((counts("Rui").await.0, counts("Eva").await.0), (0, 80));
}

#[tokio::test]
async fn me_shows_in_the_menu_only_what_who_asks_reads() {
    let world = world().await.with_a_closed_folder().await;
    world.close("Notes.md", &["Eva"], "read").await;
    let menu = json!([
        { "label": "Pay", "to": "staff/Pay.md" },
        { "label": "Notes", "to": "Notes.md" },
        { "label": "Home", "to": "Home.md" },
        { "label": "Status", "to": "https://status.example.com/" }
    ]);
    world.post("Ana", "/api/settings", json!({ "name": "Payments", "logo": null, "menu": menu })).await;
    world.open_to_visitors().await;
    let labels = |me: &Value| -> Vec<String> {
        me["wiki"]["menu"].as_array().unwrap().iter().map(|one| one["label"].as_str().unwrap().to_owned()).collect()
    };
    for (who, shown) in [
        ("Ana", vec!["Pay", "Notes", "Home", "Status"]),
        ("Eva", vec!["Notes", "Home", "Status"]),
        ("Caio", vec!["Home", "Status"]),
        ("Rui", vec!["Home", "Status"]),
        ("spy", vec!["Home", "Status"]),
        ("", vec!["Home", "Status"]),
    ] {
        let answer = world.get(who, "/api/me").await;
        assert_eq!(labels(&answer.json()), shown, "{who}");
        assert_eq!(answer.json()["wiki"]["name"], "Payments", "{who}");
        assert_eq!(names_the_secret(&answer.text()), who == "Ana", "{who}");
    }
}

// ---------------------------------------------------------------------------------------------
// GET /api/document

#[tokio::test]
async fn a_document_has_its_keys_in_the_order_of_the_node_server() {
    let world = world().await.with_a_closed_folder().await;
    world.publish("Ana", json!([write("flow.mmd", "flowchart LR\n  a --> b\n")])).await;
    let page = world.document("Rui", "Home.md").await;
    assert_eq!((page.status, page.header("content-type")), (200, "application/json"));
    let document =
        ["id", "path", "kind", "title", "tags", "deleted", "revision", "review_on", "content", "updated_at", "author", "message"];
    let rest =
        ["created_at", "created_by", "created_by_kind", "revisions", "links", "backlinks", "follows", "views", "limits", "may_publish"];
    assert_eq!(keys(&page.json()), [&document[..], &["html", "headings"], &rest[..]].concat());
    // Only a page is drawn.
    let diagram = world.document("Rui", "flow.mmd").await.json();
    assert_eq!(keys(&diagram), [&document[..], &rest[..]].concat());
    assert_eq!(keys(&page.json()["follows"]), ["document", "folder"]);
    assert_eq!(keys(&page.json()["limits"]), ["read", "write"]);
    assert_eq!(keys(&page.json()["links"][0]), ["target", "relation", "path", "title", "kind", "revision"]);
    assert_eq!(keys(&page.json()["headings"][0]), ["level", "text", "id"]);
}

#[tokio::test]
async fn a_document_in_a_closed_folder_is_no_document_and_no_link_for_whoever_does_not_read_it() {
    let world = world().await.with_a_closed_folder().await;
    world.open_to_visitors().await;
    let absent = world.document("Ana", "staff/Nothing.md").await;
    assert_eq!((absent.status, absent.error().as_str()), (404, "There is no document at `staff/Nothing.md`."));
    for who in ["Eva", "Caio", "Rui", "bot", "spy", ""] {
        // By every form of its path, the answer is the one of a document that nobody wrote.
        for path in ["staff/Pay.md", "staff/Pay", "STAFF/pay.MD", "/staff/Pay.md", "staff/pay"] {
            let closed = world.document(who, path).await;
            assert_eq!((closed.status, closed.error()), (404, format!("There is no document at `{path}`.")), "{who} {path}");
        }
        // The open page that names it: the link is one to nothing, in the page as in the list.
        let home = world.document(who, "Home.md").await;
        assert_eq!(home.status, 200, "{who}");
        assert!(!names_the_secret(&home.text()), "{who}: {}", home.text());
        let json = home.json();
        assert_eq!(
            json["links"][0],
            json!({ "target": "Pay", "relation": "links", "path": null, "title": null, "kind": null, "revision": null })
        );
        assert!(json["html"].as_str().unwrap().contains(r#"<a class="missing" href="/new?path=Pay""#), "{who}");
        // What names the open page from inside the folder is not among its backlinks.
        let backlinks: Vec<&str> = json["backlinks"].as_array().unwrap().iter().map(|one| one["path"].as_str().unwrap()).collect();
        assert_eq!(backlinks, ["Notes.md"], "{who}");
    }
    let owner = world.document("Ana", "Home.md").await.json();
    assert_eq!(owner["links"][0]["path"], "staff/Pay.md");
    assert!(owner["html"].as_str().unwrap().contains(r#"<a href="/w/staff/Pay.md" data-kind="page">Pay</a>"#));
    assert_eq!(owner["backlinks"].as_array().unwrap().len(), 2);
    assert_eq!(world.document("Ana", "staff/Pay.md").await.json()["content"], "# Pay\n\nSECRET words. Back to [[Home]].\n");
    // A reader that the owner names reads it as the owner does.
    world.close("staff", &["Rui"], "read").await;
    assert_eq!(world.document("Rui", "staff/Pay.md").await.status, 200);
    assert_eq!(world.document("Eva", "staff/Pay.md").await.status, 404);
}

#[tokio::test]
async fn a_visitor_is_not_told_the_readings_the_versions_or_the_rules_of_a_document() {
    let world = world().await.with_a_closed_folder().await;
    world.close("Notes.md", &["Eva"], "write").await;
    world.post("Rui", "/api/read", json!({ "path": "Notes.md" })).await;
    world.post("Eva", "/api/read", json!({ "path": "Notes.md" })).await;
    world.post("Rui", "/api/follow", json!({ "path": "Notes.md", "on": true })).await;
    world.open_to_visitors().await;
    // The lowest role that is told: a reader, person or agent.
    for who in ["Rui", "spy"] {
        let notes = world.document(who, "Notes.md").await.json();
        assert_eq!(
            (&notes["views"], &notes["revisions"], &notes["limits"]),
            (&json!(2), &json!(1), &json!({ "read": false, "write": true })),
            "{who}"
        );
    }
    let visitor = world.document("", "Notes.md").await;
    assert_eq!(visitor.status, 200);
    let notes = visitor.json();
    assert_eq!((&notes["views"], &notes["revisions"], &notes["limits"]), (&Value::Null, &Value::Null, &Value::Null));
    // Who follows is told to that person alone: Rui, who asked to, and Ana, who wrote the page.
    for who in ["Rui", "Ana"] {
        assert_eq!(world.document(who, "Notes.md").await.json()["follows"], json!({ "document": true, "folder": null }), "{who}");
    }
    for who in ["Eva", "spy", ""] {
        assert_eq!(world.document(who, "Notes.md").await.json()["follows"], json!({ "document": false, "folder": null }), "{who}");
    }
    // The rules say whether, and never who: no name and no number of a person or of a group.
    let text = world.document("Rui", "Notes.md").await.text();
    assert!(!text.contains("Eva") && !text.contains("readers") && !text.contains("groups"), "{text}");
}

#[tokio::test]
async fn a_document_says_whether_who_asks_publishes_there() {
    let world = world().await.with_a_closed_folder().await;
    world.publish("Ana", json!([write("drafts/Idea.md", "# Idea\n"), write("rules/Law.md", "# Law\n")])).await;
    world.close("rules", &["Caio"], "write").await;
    world.open_to_visitors().await;
    let may = |who: &'static str, path: &'static str| {
        let world = &world;
        async move { world.document(who, path).await.json()["may_publish"].clone() }
    };
    // An editor publishes, and a proposer and a reader do not.
    for (who, publishes) in [("Ana", true), ("Eva", true), ("Caio", false), ("bot", false), ("Rui", false), ("spy", false), ("", false)] {
        assert_eq!(may(who, "Home.md").await, json!(publishes), "{who}");
    }
    // A proposer publishes under the folders that the owner named for them, and no other does.
    assert_eq!(may("Caio", "drafts/Idea.md").await, json!(true));
    assert_eq!(may("bot", "drafts/Idea.md").await, json!(false));
    // Where only some change a document, an editor who is not among them proposes. The owner is always among them.
    assert_eq!(may("Eva", "rules/Law.md").await, json!(false));
    assert_eq!(may("Ana", "rules/Law.md").await, json!(true));
    // The one named is still a proposer there: the rule lets them in, and gives them no role.
    assert_eq!(may("Caio", "rules/Law.md").await, json!(false));
}

#[tokio::test]
async fn a_deleted_document_is_read_by_who_signed_in_and_is_nothing_for_a_visitor() {
    let world = world().await.with_a_closed_folder().await;
    world.open_to_visitors().await;
    let notes = world.document("Ana", "Notes.md").await.json()["revision"].clone();
    world.publish("Ana", json!([{ "action": "delete", "path": "Notes.md", "base_revision": notes }])).await;
    for who in ["Ana", "Rui", "spy"] {
        let gone = world.document(who, "Notes.md").await;
        assert_eq!(gone.status, 200, "{who}");
        let json = gone.json();
        assert_eq!((&json["deleted"], &json["backlinks"], &json["revisions"]), (&json!(true), &json!([]), &json!(2)), "{who}");
    }
    let visitor = world.document("", "Notes.md").await;
    assert_eq!((visitor.status, visitor.error().as_str()), (404, "There is no document at `Notes.md`."));
}

#[tokio::test]
async fn a_document_answers_at_the_path_that_it_had_and_by_every_form_of_its_path() {
    let world = world().await.with_a_closed_folder().await;
    let revision = world.document("Ana", "Notes.md").await.json()["revision"].clone();
    world
        .publish("Ana", json!([{ "action": "write", "path": "Notes.md", "new_path": "archive/Old notes.md", "base_revision": revision }]))
        .await;
    for path in ["Notes.md", "archive/Old notes.md", "archive/old notes", "ARCHIVE/OLD NOTES.MD"] {
        let moved = world.document("Rui", path).await;
        assert_eq!(moved.status, 200, "{path}");
        assert_eq!((&moved.json()["path"], &moved.json()["revisions"]), (&json!("archive/Old notes.md"), &json!(2)), "{path}");
    }
    // A document that moved into a closed folder does not answer at the path that it had.
    let revision = world.document("Ana", "archive/Old notes.md").await.json()["revision"].clone();
    world
        .publish(
            "Ana",
            json!([{ "action": "write", "path": "archive/Old notes.md", "new_path": "staff/Notes.md", "base_revision": revision }]),
        )
        .await;
    for path in ["Notes.md", "archive/Old notes.md", "staff/Notes.md"] {
        let hidden = world.document("Rui", path).await;
        assert_eq!((hidden.status, hidden.error()), (404, format!("There is no document at `{path}`.")), "{path}");
        assert_eq!(world.document("Ana", path).await.json()["path"], "staff/Notes.md", "{path}");
    }
}

#[tokio::test]
async fn a_document_of_each_kind_is_read_and_only_a_page_is_drawn() {
    let world = world().await;
    let csv = "YmFuaztmZWUKTm9ydGU7MCw4Cg==";
    world
        .publish(
            "Ana",
            json!([
                write("Page.md", "---\ntags: [money]\nreview: 2031-01-01\n---\n# Page\n\n## Part\n\n```js\nlet a = 1;\n```\n\n$x^2$\n\n```mermaid\nflowchart LR\n  a --> b\n```\n"),
                write("flow.mmd", "flowchart LR\n  a --> b\n"),
                write("dot.png", PIXEL),
                write("fees.csv", csv),
                write("story.lcl", "story \"x\" {}\n"),
            ]),
        )
        .await;
    let page = world.document("Rui", "Page.md").await.json();
    assert_eq!(
        (&page["kind"], &page["title"], &page["tags"], &page["review_on"]),
        (&json!("page"), &json!("Page"), &json!(["money"]), &json!("2031-01-01"))
    );
    let html = page["html"].as_str().unwrap();
    assert!(html.contains("<h1 id=\"page\">Page</h1>") && html.contains("hljs-keyword") && html.contains("class=\"katex\""), "{html}");
    assert!(html.contains("<div class=\"mermaid-block\" data-source=\"flowchart LR"), "{html}");
    assert_eq!(page["headings"], json!([{ "level": 1, "text": "Page", "id": "page" }, { "level": 2, "text": "Part", "id": "part" }]));
    for (path, kind, content) in [
        ("flow.mmd", "mermaid", "flowchart LR\n  a --> b\n"),
        ("dot.png", "image", PIXEL),
        ("fees.csv", "file", csv),
        ("story.lcl", "lonely-chart", "story \"x\" {}\n"),
    ] {
        let document = world.document("Rui", path).await.json();
        assert_eq!((&document["kind"], &document["content"]), (&json!(kind), &json!(content)), "{path}");
        assert!(document.get("html").is_none() && document.get("headings").is_none(), "{path}");
        assert_eq!(document["created_by"], "Ana", "{path}");
    }
}

#[tokio::test]
async fn a_question_that_is_wrong_is_no_document() {
    let world = world().await.with_a_closed_folder().await;
    for (question, status, error) in [
        ("", 404, "There is no document at ``."),
        ("?path=", 404, "There is no document at ``."),
        ("?other=Home.md", 404, "There is no document at ``."),
        ("?PATH=Home.md", 404, "There is no document at ``."),
        ("?path=%20", 404, "There is no document at ` `."),
        ("?path=%ZZ", 404, "There is no document at `%ZZ`."),
        ("?path=..%2F..%2Fetc%2Fpasswd", 404, "There is no document at `../../etc/passwd`."),
        ("?path=nothing.md&path=Home.md", 404, "There is no document at `nothing.md`."),
        // PostgreSQL holds no text with the character zero, so no document is there.
        ("?path=Home.md%00", 404, "There is no document at `Home.md\u{0}`."),
    ] {
        let answer = world.get("Rui", &format!("/api/document{question}")).await;
        assert_eq!((answer.status, answer.error().as_str()), (status, error), "{question}");
    }
    // The first value that has the name is the one that is read.
    assert_eq!(world.get("Rui", "/api/document?path=Home.md&path=nothing.md").await.status, 200);
    assert_eq!(world.get("Rui", "/api/document?x=1&path=Home").await.json()["path"], "Home.md");
    // A closed folder is refused as a path that names nothing is, with the character zero too.
    assert_eq!(world.get("Rui", "/api/document?path=staff/Pay.md%00").await.status, 404);
}

// ---------------------------------------------------------------------------------------------
// GET /api/upkeep

#[tokio::test]
async fn the_upkeep_is_for_who_signed_in_and_never_for_a_visitor() {
    let world = world().await.with_a_closed_folder().await;
    assert_eq!(world.get("", "/api/upkeep").await.status, 401);
    world.open_to_visitors().await;
    let visitor = world.get("", "/api/upkeep").await;
    assert_eq!((visitor.status, visitor.text().as_str()), (401, r#"{"error":"Sign in first."}"#));
    // The lowest role that is told: a reader, person or agent.
    for who in EVERYONE {
        let upkeep = world.get(who, "/api/upkeep").await;
        assert_eq!(upkeep.status, 200, "{who}");
        assert_eq!(
            keys(&upkeep.json()),
            ["missing", "unlinked", "review", "old", "comments", "reading", "mirror", "meaning", "mail"],
            "{who}"
        );
        assert_eq!(keys(&upkeep.json()["reading"]), ["since", "most", "unopened"], "{who}");
    }
}

#[tokio::test]
async fn the_upkeep_says_nothing_of_a_closed_folder_to_whoever_does_not_read_it() {
    let world = world().await;
    world
        .publish(
            "Ana",
            json!([
                write("Home.md", "# Home\n\nSee [[Pay]] and [[Nothing]].\n"),
                write("staff/Pay.md", "---\nreview: 2020-01-01\n---\n# Pay\n\nSECRET words. See [[Gone]].\n"),
                write("staff/Alone.md", "# Alone\n"),
            ]),
        )
        .await;
    world.post("Ana", "/api/comments", json!({ "path": "staff/Pay.md", "text": "SECRET question" })).await;
    world.post("Rui", "/api/comments", json!({ "path": "Home.md", "text": "An open question" })).await;
    world.post("Ana", "/api/read", json!({ "path": "staff/Pay.md" })).await;
    world.post("Rui", "/api/read", json!({ "path": "Home.md" })).await;
    let whole = world.get("Rui", "/api/upkeep").await;
    assert!(names_the_secret(&whole.text()));
    world.close("staff", &[], "read").await;

    let owner = world.get("Ana", "/api/upkeep").await.json();
    let paths = |list: &Value, key: &str| -> Vec<String> {
        list.as_array().unwrap().iter().map(|one| one[key].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(paths(&owner["missing"], "target"), ["Gone", "Nothing"]);
    assert_eq!(paths(&owner["unlinked"], "path"), ["Home.md", "staff/Alone.md"]);
    assert_eq!(paths(&owner["review"], "path"), ["staff/Pay.md"]);
    assert_eq!(paths(&owner["comments"], "path"), ["Home.md", "staff/Pay.md"]);
    assert_eq!(paths(&owner["reading"]["most"], "path"), ["Home.md", "staff/Pay.md"]);
    for who in ["Eva", "Caio", "Rui", "bot", "spy"] {
        let answer = world.get(who, "/api/upkeep").await;
        assert!(!names_the_secret(&answer.text()) && !answer.text().contains("Gone"), "{who}: {}", answer.text());
        let upkeep = answer.json();
        // The link that names the closed page by its name alone is a link to nothing, as it is in the page.
        assert_eq!(paths(&upkeep["missing"], "target"), ["Nothing", "Pay"], "{who}");
        assert_eq!(paths(&upkeep["unlinked"], "path"), ["Home.md"], "{who}");
        assert_eq!(upkeep["review"], json!([]), "{who}");
        assert_eq!(paths(&upkeep["comments"], "path"), ["Home.md"], "{who}");
        assert_eq!(upkeep["reading"]["most"], json!([{ "path": "Home.md", "title": "Home", "views": 1 }]), "{who}");
    }
}

#[tokio::test]
async fn the_upkeep_names_no_path_inside_a_closed_folder_to_whoever_does_not_read_it() {
    let world = world().await;
    world
        .publish(
            "Ana",
            json!([
                // By its path, by a path that nobody wrote, by its path in other letters, and by its name alone.
                write("Home.md", "# Home\n\nSee [[staff/Pay]], [[staff/Nowhere]], [[/STAFF/páy]], [[Pay]] and [[Nothing]].\n"),
                // Beside the page that names them: `desk/private/Plan.md` and a page that nobody wrote.
                write("desk/Index.md", "# Index\n\nSee [[private/Plan]], [[private/Absent]], [[staff/Nowhere]] and [[Nothing]].\n"),
                write("staff/Pay.md", "# Pay\n\nSECRET words.\n"),
                write("desk/private/Plan.md", "# Plan\n\nSECRET words.\n"),
            ]),
        )
        .await;
    let missing = |upkeep: &Value| -> Vec<(String, i64, Vec<String>)> {
        let mut rows: Vec<(String, i64, Vec<String>)> = upkeep["missing"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| {
                let sources = one["sources"].as_array().unwrap().iter().map(|path| path.as_str().unwrap().to_owned()).collect();
                (one["target"].as_str().unwrap().to_owned(), one["wanted_by"].as_i64().unwrap(), sources)
            })
            .collect();
        rows.sort();
        rows
    };
    let row = |target: &str, sources: &[&str]| -> (String, i64, Vec<String>) {
        (target.to_owned(), i64::try_from(sources.len()).unwrap(), sources.iter().map(|path| (*path).to_owned()).collect())
    };
    // While nothing is closed, everyone is told the two pages that nobody wrote.
    let open = [
        row("Nothing", &["Home.md", "desk/Index.md"]),
        row("private/Absent", &["desk/Index.md"]),
        row("staff/Nowhere", &["Home.md", "desk/Index.md"]),
    ];
    for who in ["Ana", "Rui", "spy"] {
        assert_eq!(missing(&world.get(who, "/api/upkeep").await.json()), open, "{who}");
    }
    world.close("staff", &[], "read").await;
    world.close("desk/private", &[], "read").await;
    // The owner reads everything, and is told the same.
    assert_eq!(missing(&world.get("Ana", "/api/upkeep").await.json()), open);
    for who in ["Eva", "Caio", "Rui", "bot", "spy"] {
        let answer = world.get(who, "/api/upkeep").await;
        // A path inside a closed folder is not in the answer, whether a document is there or
        // not: the two look the same, so the list does not say which of them exists. The link
        // by a name alone stays a link to nothing, as the page of the reader draws it.
        assert_eq!(missing(&answer.json()), [row("Nothing", &["Home.md", "desk/Index.md"]), row("Pay", &["Home.md"])], "{who}");
        let text = answer.text().to_lowercase();
        assert!(
            !names_the_secret(&answer.text()) && !text.contains("staff") && !text.contains("private") && !text.contains("absent"),
            "{who}: {text}"
        );
    }
    // The order is the one of before: the most wanted first, and then by the target.
    let rui = world.get("Rui", "/api/upkeep").await.json();
    assert_eq!(
        rui["missing"],
        json!([{ "target": "Nothing", "wanted_by": 2, "sources": ["Home.md", "desk/Index.md"] }, { "target": "Pay", "wanted_by": 1, "sources": ["Home.md"] }])
    );

    // One page that is closed, in a folder that is open. A rule about a page exists only
    // while the page does, so leaving its link out would tell the reader that the page is
    // there: the link stays a link to nothing, as the page of the reader draws it.
    world
        .publish(
            "Ana",
            json!([
                write("desk/Solo.md", "# Solo\n\nSECRET words.\n"),
                write("Notes.md", "# Notes\n\nSee [[desk/Solo]] and [[desk/Never]].\n")
            ]),
        )
        .await;
    world.close("desk/Solo.md", &[], "read").await;
    let rui = world.get("Rui", "/api/upkeep").await;
    assert_eq!(
        missing(&rui.json()),
        [
            row("Nothing", &["Home.md", "desk/Index.md"]),
            row("Pay", &["Home.md"]),
            row("desk/Never", &["Notes.md"]),
            row("desk/Solo", &["Notes.md"])
        ]
    );
    assert!(!rui.text().contains("SECRET") && !rui.text().contains("\"title\":\"Solo\""), "{}", rui.text());
    let page = world.document("Rui", "Notes.md").await.json();
    let html = page["html"].as_str().unwrap();
    assert!(html.contains("href=\"/new?path=desk%2FSolo\"") && html.contains("href=\"/new?path=desk%2FNever\""), "{html}");
}

#[tokio::test]
async fn the_upkeep_says_why_a_part_of_the_installation_failed_to_the_owner_alone() {
    // A folder that cannot be made: its parent is a file.
    let scratch = std::env::temp_dir().join(format!("lonely-wiki-shell-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    std::fs::write(scratch.join("a file"), "x").unwrap();
    let folder = scratch.join("a file").join("mirror");
    let world = world_with(|config| config.mirror = Some(folder.clone())).await;
    assert_eq!(world.get("Rui", "/api/upkeep").await.json()["mirror"], "");
    world.publish("Ana", json!([write("Home.md", "# Home\n")])).await;
    let until = Instant::now() + Duration::from_secs(30);
    let problem = loop {
        let problem = world.get("Ana", "/api/upkeep").await.json()["mirror"].as_str().unwrap().to_owned();
        if !problem.is_empty() {
            break problem;
        }
        assert!(Instant::now() < until, "the mirror did not fail");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert!(problem.contains("mirror") && problem.contains(scratch.to_str().unwrap()), "{problem}");
    // The words of the failure hold the folder of the server, and may hold the path of a
    // document. They are for the owner, who can repair it. Everyone else who signed in is
    // told that it failed, and nothing of why.
    for who in ["Eva", "Caio", "Rui", "bot", "spy"] {
        let answer = world.get(who, "/api/upkeep").await;
        assert_eq!(answer.json()["mirror"], "The owner of the wiki sees why.", "{who}");
        assert!(!answer.text().contains(scratch.to_str().unwrap()) && !answer.text().contains("a file"), "{who}: {}", answer.text());
        // What did not fail says nothing, to anyone.
        assert_eq!((&answer.json()["meaning"], &answer.json()["mail"]), (&json!(""), &json!("")), "{who}");
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

// ---------------------------------------------------------------------------------------------
// The four addresses, asked another way

#[tokio::test]
async fn the_four_addresses_answer_a_get_and_nothing_else() {
    let world = world().await.with_a_closed_folder().await;
    for path in ["/api/me", "/api/sign-in", "/api/document?path=Home.md", "/api/upkeep"] {
        for method in ["POST", "PUT", "PATCH", "DELETE"] {
            let answer = world.kit.bearer_as(method, &world.token["Ana"], path, Some(json!({}))).await;
            assert_eq!((answer.status, answer.error().as_str()), (404, "There is no such address in the API."), "{method} {path}");
            // Without a sign-in, a request that writes is refused before the address is looked for.
            let nobody = world.kit.bearer_as(method, "", path, Some(json!({}))).await;
            assert_eq!((nobody.status, nobody.error().as_str()), (401, "Sign in first."), "{method} {path}");
        }
        for longer in ["/", "/x"] {
            let (address, question) = path.split_once('?').unwrap_or((path, ""));
            let answer = world.get("Ana", &format!("{address}{longer}?{question}")).await;
            assert_eq!((answer.status, answer.error().as_str()), (404, "There is no such address in the API."), "{path}{longer}");
        }
    }
}

#[tokio::test]
async fn no_answer_of_the_four_holds_a_token() {
    let world = world().await.with_a_closed_folder().await;
    world.open_to_visitors().await;
    let cookie = world.kit.enter(json!({ "token": world.token["Ana"] })).await.cookie();
    let session = cookie.split_once('=').unwrap().1.to_owned();
    for path in ["/api/me", "/api/sign-in", "/api/document?path=Home.md", "/api/upkeep"] {
        let answer = world.kit.ask("GET", path, &cookie, None).await;
        assert_eq!(answer.status, 200, "{path}");
        let text = answer.text();
        assert!(!text.contains(&session) && !text.contains(world.token["Ana"].as_str()) && !text.contains("lw_"), "{path}");
        assert!(answer.set_cookies().is_empty(), "{path}");
    }
}

// ---------------------------------------------------------------------------------------------
// A path that no document can have

#[tokio::test]
async fn a_path_with_the_character_zero_or_a_wrong_escape_is_refused_and_never_an_error_of_the_server() {
    let web = std::env::temp_dir().join(format!("lonely-wiki-shell-web-{}", std::process::id()));
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<!doctype html><title>wiki</title>").unwrap();
    let folder = web.clone();
    let world = world_with(move |config| config.web = folder).await.with_a_closed_folder().await;
    world.open_to_visitors().await;
    // PostgreSQL holds no text with the character zero, so no document is at such a path:
    // each address that reads a document by its path says so, as for any path that names nothing.
    let zero = [
        ("/api/document?path=Home.md%00", "There is no document at `Home.md\u{0}`."),
        ("/api/document?path=%00", "There is no document at `\u{0}`."),
        ("/api/history?path=Home.md%00", "There is no document at `Home.md\u{0}`."),
        ("/api/story?path=Home.md%00", "There is no document at `Home.md\u{0}`."),
        ("/api/comments?path=Home.md%00", "There is no document at `Home.md\u{0}`."),
        ("/api/highlights?path=Home.md%00", "There is no document at `Home.md\u{0}`."),
    ];
    for who in ["Ana", "Rui", "spy", ""] {
        for (address, error) in zero {
            let answer = world.get(who, address).await;
            // Only a person highlights: an agent and a visitor are refused before the path is read.
            if address.starts_with("/api/highlights") && !matches!(who, "Ana" | "Rui") {
                assert_eq!(answer.status, if who.is_empty() { 401 } else { 403 }, "{who} {address}");
                continue;
            }
            // A visitor reads a document, and is asked to sign in at some of the other addresses.
            if who.is_empty() && answer.status == 401 && !address.starts_with("/api/document") {
                continue;
            }
            assert_eq!((answer.status, answer.error().as_str()), (404, error), "{who} {address}");
        }
    }
    for address in ["/api/read", "/api/favorite", "/api/follow"] {
        let answer = world.kit.bearer(&world.token["Rui"], address, Some(json!({ "path": "Home.md\u{0}", "on": true }))).await;
        assert_eq!((answer.status, answer.error().as_str()), (404, "There is no document at `Home.md\u{0}`."), "{address}");
    }
    // The page of a document: a public wiki looks for the document, a private one does not.
    for who in ["Ana", ""] {
        for address in ["/w/Home.md%00", "/w/%00", "/%00", "/w/staff/Pay.md%00"] {
            let answer = world.get(who, address).await;
            assert_eq!((answer.status, answer.text().as_str()), (404, "Not found"), "{who} {address}");
        }
        // An escape that is not one is an address that is not one.
        for address in ["/w/%ZZ", "/w/Home.md%", "/%E0%A4%A", "/w/%C3"] {
            let answer = world.get(who, address).await;
            assert_eq!((answer.status, answer.text().as_str()), (400, "The address has an escape that is not one."), "{who} {address}");
        }
        assert_eq!(world.get(who, "/w/Home.md").await.status, 200);
        assert_eq!(world.get(who, "/w/Nothing.md").await.status, 200);
    }
    let _ = std::fs::remove_dir_all(&web);
}

// A text or a number that PostgreSQL does not hold

#[tokio::test]
async fn a_text_with_the_character_zero_or_a_number_too_large_is_refused_and_never_an_error_of_the_server() {
    let world = world().await.with_a_closed_folder().await;
    let ana = &world.token["Ana"];
    const ZERO: &str = "A text of the request has the character U+0000, which the wiki does not keep.";
    const LARGE: &str = "A number of the request is outside what the wiki holds.";
    // The words of a search and the status of the changes come in the address.
    for address in ["/api/search?q=a%00b", "/api/changes?status=%00"] {
        let answer = world.get("Ana", address).await;
        assert_eq!((answer.status, answer.error().as_str()), (400, ZERO), "{address}");
    }
    // The texts of a body: each is kept in the database, which holds no such character.
    let write = json!({ "action": "write", "path": "Zero.md", "content": "# Zero\n" });
    let bodies = [
        ("/api/changes", json!({ "message": "A message\u{0}", "edits": [write], "publish": true })),
        ("/api/comments", json!({ "path": "Home.md", "text": "A comment\u{0}" })),
        ("/api/access", json!({ "name": "Zed\u{0}", "kind": "person", "role": "reader" })),
        ("/api/closed", json!({ "folder": "secret\u{0}/", "readers": [] })),
    ];
    for (address, body) in bodies {
        let answer = world.kit.bearer(ana, address, Some(body)).await;
        assert_eq!((answer.status, answer.error().as_str()), (400, ZERO), "{address}");
    }
    // Nothing of a refused change is kept, and the wiki goes on answering.
    assert_eq!(world.get("Ana", "/api/document?path=Zero.md").await.status, 404);
    assert_eq!(world.get("Ana", "/api/document?path=Home.md").await.status, 200);
    // A number past what the database holds as an integer names nothing.
    let answer = world.kit.bearer(ana, "/api/comments/99999999999/resolve", Some(json!({ "resolved": true }))).await;
    assert_eq!((answer.status, answer.error().as_str()), (400, "`99999999999` is not a number of the wiki."));
    let answer = world
        .kit
        .bearer(ana, "/api/comments", Some(json!({ "path": "Home.md", "text": "An answer", "reply_to": 99_999_999_999_i64 })))
        .await;
    assert_eq!((answer.status, answer.error().as_str()), (400, LARGE));
}
