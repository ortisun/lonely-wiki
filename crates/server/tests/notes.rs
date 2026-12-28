//! Visibility and ownership never depend on the buttons a reader sees.
#![allow(clippy::unwrap_used, reason = "test assertions")]
mod kit;
mod own;
use own::world;
use serde_json::{Value, json};

fn note() -> Value {
    json!({"title":"Private idea","topic":"Projects","pinned":true,"body":"An early sketch of Mercury"})
}
fn grant(version: i32, audience: &str, readers: &[&str]) -> Value {
    json!({"version":version,"audience":audience,"readers":readers})
}

#[tokio::test]
async fn only_the_author_can_change_or_share_and_revocation_is_immediate() {
    let w = world().await;
    let create = w.ask(&w.eva, "/api/notes", Some(note())).await;
    assert_eq!(create.status, 200, "{}", create.text());
    let id = create.json()["id"].clone();
    let url = format!("/api/notes/{id}");
    let access = format!("{url}/access");
    let delete = format!("{url}/delete");
    let list = w.ask(&w.eva, "/api/notes?q=mercURY", None).await;
    assert_eq!(list.status, 200, "{}", list.text());
    assert_eq!(list.json()[0]["audience"], "private");
    assert_eq!(list.json()[0]["topic"], "Projects");
    assert_eq!(w.ask(&w.owner, "/api/notes?q=Mercury", None).await.json(), json!([]));
    assert_eq!(w.ask(&w.owner, &url, None).await.status, 404);
    assert_eq!(w.ask(&w.agent, "/api/notes", None).await.status, 403);
    assert_eq!(w.ask("", &url, None).await.status, 401);
    for names in [vec![], vec!["Eva"], vec!["bot"], vec!["Ana", "Ana"], vec!["Nobody"]] {
        assert_eq!(w.ask(&w.eva, &access, Some(grant(1, "shared", &names))).await.status, 400);
    }
    let share = w.ask(&w.eva, &access, Some(grant(1, "shared", &["Ana"]))).await;
    assert_eq!(share.status, 200, "{}", share.text());
    assert_eq!(w.ask(&w.eva, &url, None).await.json()["readers"], json!(["Ana"]));
    let shared = w.ask(&w.owner, &url, None).await.json();
    assert_eq!(shared["body"], note()["body"]);
    assert_eq!(shared["readers"], json!([]));
    assert_eq!(shared["mine"], false);
    assert_eq!(shared["pinned"], false);
    assert_eq!(w.ask(&w.owner, &access, Some(grant(2, "public", &[]))).await.status, 404);
    assert_eq!(w.ask(&w.owner, &delete, Some(json!({"version":2}))).await.status, 404);
    let mut edit = note();
    edit["id"] = id;
    edit["version"] = json!(2);
    edit["body"] = json!("New text");
    assert_eq!(w.ask(&w.owner, "/api/notes", Some(edit.clone())).await.status, 404);
    assert_eq!(w.ask(&w.eva, "/api/notes", Some(edit.clone())).await.status, 200);
    assert_eq!(w.ask(&w.eva, "/api/notes", Some(edit)).await.status, 409);
    assert_eq!(w.ask(&w.eva, &access, Some(grant(2, "public", &[]))).await.status, 409);
    assert_eq!(w.ask(&w.owner, &url, None).await.json()["body"], "New text");
    assert_eq!(w.ask(&w.eva, &access, Some(grant(3, "private", &[]))).await.status, 200);
    assert_eq!(w.ask(&w.owner, &url, None).await.status, 404);
    assert_eq!(w.ask(&w.owner, "/api/notes", None).await.json(), json!([]));
    assert_eq!(w.ask(&w.eva, &delete, Some(json!({"version":3}))).await.status, 409);
    assert_eq!(w.ask(&w.eva, &delete, Some(json!({"version":4}))).await.status, 200);
    assert_eq!(w.ask(&w.eva, &url, None).await.status, 404);
}

#[tokio::test]
async fn public_notes_respect_the_anonymous_setting_and_never_enter_document_indexes() {
    let w = world().await;
    let id = w.ask(&w.eva, "/api/notes", Some(note())).await.json()["id"].clone();
    let url = format!("/api/notes/{id}");
    let access = format!("{url}/access");
    assert_eq!(w.ask(&w.eva, &access, Some(grant(1, "public", &[]))).await.status, 200);
    assert_eq!(w.ask("", &url, None).await.status, 401);
    assert_eq!(w.ask(&w.owner, &url, None).await.status, 200);
    assert_eq!(w.ask(&w.owner, "/api/visitors", Some(json!({"on":true}))).await.status, 200);
    assert_eq!(w.ask("", &url, None).await.json()["body"], note()["body"]);
    assert_eq!(w.ask(&w.agent, &url, None).await.status, 403);
    assert_eq!(w.ask("", "/api/notes", Some(note())).await.status, 401);
    assert_eq!(w.ask(&w.eva, &access, Some(grant(2, "shared", &["Ana"]))).await.status, 200);
    assert_eq!(w.ask("", &url, None).await.status, 404);
    assert_eq!(w.ask("", "/api/notes", None).await.json(), json!([]));
    for path in ["/api/documents", "/api/search?q=Mercury", "/api/graph"] {
        let result = w.ask(&w.eva, path, None).await;
        assert_eq!(result.status, 200);
        assert!(!result.text().contains("Private idea"));
    }
}
