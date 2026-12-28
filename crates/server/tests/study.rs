//! Private notes, source visibility, links and atomic scheduling.
#![allow(clippy::unwrap_used, reason = "test assertions")]
mod kit;
mod own;
use lonely_wiki_server::db::Queries as _;
use own::{moves, world, write};
use serde_json::{Value, json};

fn note(title: &str) -> Value {
    json!({"kind":"permanent","title":title,"body":"An idea","document":null,"links":[],"question":"Recall it?"})
}

#[tokio::test]
async fn only_the_owner_can_link_review_edit_or_delete_a_note() {
    let w = world().await;
    let (me, other) = (&w.eva, &w.owner);
    let create = w.ask(me, "/api/study", Some(note("First"))).await;
    assert_eq!(create.status, 200, "{}", create.text());
    let id = create.json()["id"].clone();
    let mut second = note("Second");
    second["links"] = json!([id]);
    second["question"] = json!("");
    assert_eq!(w.ask(other, "/api/study", Some(second.clone())).await.status, 404);
    assert_eq!(w.ask(me, "/api/study", Some(second)).await.status, 200);
    assert_eq!(w.ask(other, "/api/study", None).await.json()["notes"], json!([]));
    assert_eq!(w.ask(&w.agent, "/api/study", None).await.status, 403);
    assert_eq!(w.ask("", "/api/study", None).await.status, 401);
    let items = w.ask(me, "/api/study", None).await.json();
    assert_eq!(items["notes"][0]["links"], json!([id]));
    assert!(items["notes"][0]["due"].is_null());
    let mut edit = note("Renamed");
    edit["id"] = id.clone();
    edit["version"] = json!(1);
    assert_eq!(w.ask(other, "/api/study", Some(edit.clone())).await.status, 404);
    for op in ["review", "delete"] {
        assert_eq!(w.ask(other, &format!("/api/study/{id}/{op}"), Some(json!({"version":1,"grade":2}))).await.status, 404);
    }
    assert_eq!(w.ask(me, "/api/study", Some(edit.clone())).await.status, 200);
    assert_eq!(w.ask(me, "/api/study", Some(edit)).await.status, 409);
    let delete = format!("/api/study/{id}/delete");
    assert_eq!(w.ask(me, &delete, Some(json!({"version":1}))).await.status, 409);
    assert_eq!(w.ask(me, &delete, Some(json!({"version":2}))).await.status, 200);
    assert_eq!(w.ask(me, "/api/study", None).await.json()["notes"][0]["links"], json!([]));
}

#[tokio::test]
async fn follows_moves_and_hides_notes_and_links_when_access_changes() {
    let w = world().await;
    w.publish(&w.owner, json!([write("Home.md", "# Home")])).await;
    let home = w.read("Home.md").await;
    let mut draft = note("Private");
    draft["document"] = home["id"].clone();
    let id = w.ask(&w.eva, "/api/study", Some(draft.clone())).await.json()["id"].clone();
    let mut linked = note("Link");
    linked["links"] = json!([id]);
    w.ask(&w.eva, "/api/study", Some(linked.clone())).await;
    w.publish(&w.owner, json!([moves("Home.md", "staff/Ideas.md", &home["revision"])])).await;
    let notes = w.ask(&w.eva, "/api/study", None).await.json();
    assert_eq!(notes["notes"][1]["path"], "staff/Ideas.md");
    w.close("staff", &[]).await;
    let hidden = w.ask(&w.eva, "/api/study", None).await.json();
    assert_eq!(hidden["notes"].as_array().unwrap().len(), 1);
    assert_eq!(hidden["notes"][0]["links"], json!([]));
    assert_eq!(w.ask(&w.eva, "/api/study", Some(draft)).await.status, 404);
    assert_eq!(w.ask(&w.eva, &format!("/api/study/{id}/review"), Some(json!({"version":1,"grade":2}))).await.status, 404);
    linked["id"] = hidden["notes"][0]["id"].clone();
    linked["version"] = json!(1);
    linked["links"] = json!([]);
    assert_eq!(w.ask(&w.eva, "/api/study", Some(linked)).await.status, 200);
    w.close("staff", &[w.eva_id]).await;
    assert_eq!(w.ask(&w.eva, "/api/study", None).await.json()["notes"][0]["links"], json!([id]));
}

#[tokio::test]
async fn grades_use_server_time_and_cannot_be_applied_twice() {
    let w = world().await;
    let me = &w.eva;
    let id = w.ask(me, "/api/study", Some(note("A"))).await.json()["id"].clone();
    let route = format!("/api/study/{id}/review");
    assert_eq!(w.ask(me, &route, Some(json!({"version":1,"grade":4}))).await.status, 400);
    for (step, (grade, minutes)) in [(2, 1440), (2, 4320), (3, 20160), (1, 10080), (0, 10)].into_iter().enumerate() {
        let version = step + 1;
        let before = w.ask(me, "/api/study", None).await.json();
        assert_eq!(before["notes"][0]["minutes"][grade], minutes);
        let request = json!({"version":version,"grade":grade});
        let result = w.ask(me, &route, Some(request.clone())).await;
        assert_eq!(result.status, 200, "{}", result.text());
        let delay = result.json()["due"].as_i64().unwrap() - before["now"].as_i64().unwrap();
        assert!((minutes * 60000..minutes * 60000 + 5000).contains(&delay));
        assert_eq!(w.ask(me, &route, Some(request)).await.status, 409);
        assert_eq!(w.ask(me, &route, Some(json!({"version":version+1,"grade":2}))).await.status, 409);
        w.kit.db().execute("update study_notes set due_at=now()", &[]).await.unwrap();
    }
    let mut edit = note("New");
    edit["id"] = id;
    edit["version"] = json!(6);
    edit["body"] = json!("Changed answer");
    assert_eq!(w.ask(me, "/api/study", Some(edit)).await.status, 200);
    let after = w.ask(me, "/api/study", None).await.json();
    assert_eq!(after["notes"][0]["reviews"], 0);
    assert_eq!(after["notes"][0]["minutes"], json!([10, 360, 1440, 4320]));
}
