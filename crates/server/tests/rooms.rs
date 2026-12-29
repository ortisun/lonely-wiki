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

#[tokio::test]
async fn pointers_are_scoped_to_a_room_and_removed_with_access() {
    use futures_util::{SinkExt as _, StreamExt as _};
    use tokio::{
        net::{TcpListener, TcpStream},
        time::{Duration, timeout},
    };
    use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest as _};
    let w = world().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = listener.local_addr().unwrap().to_string();
    let app = w.kit.app.clone();
    tokio::spawn(async move { axum::serve(listener, app).await });
    w.publish(&w.owner, json!([write("A.md", "Hello")])).await;
    let make = || w.ask(&w.owner, "/api/rooms", Some(json!({"path":"A.md","title":"Demo"})));
    let url = format!("/api/rooms/{}", make().await.json()["id"]);
    let second = format!("/api/rooms/{}", make().await.json()["id"]);
    let connect = async |path: &str, token: &str, origin: &str| {
        let mut request = format!("ws://{host}{path}/pointers").into_client_request().unwrap();
        request.headers_mut().insert("origin", format!("http://{origin}").parse().unwrap());
        request.headers_mut().insert("cookie", format!("lonely_wiki={token}").parse().unwrap());
        tokio_tungstenite::client_async(request, TcpStream::connect(&host).await.unwrap()).await.map(|r| r.0)
    };
    assert!(connect(&url, &w.owner, "other.invalid").await.is_err());
    assert!(connect(&url, &w.eva, &host).await.is_err());
    let member = |role| json!({"action":"member","name":"Eva","role":role});
    w.ask(&w.owner, &url, Some(member("reviewer"))).await;
    let mut ana = connect(&url, &w.owner, &host).await.unwrap();
    let mut eva = connect(&url, &w.eva, &host).await.unwrap();
    let mut elsewhere = connect(&second, &w.owner, &host).await.unwrap();
    let point = json!({"surface":"page","x":0.25,"y":0.75,"block":1,"version":1,"ping":true});
    ana.send(Message::text(point.to_string())).await.unwrap();
    let msg = timeout(Duration::from_secs(2), eva.next()).await.unwrap().unwrap().unwrap();
    let received: serde_json::Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
    assert_eq!(received["name"], "Ana");
    assert_eq!(received["point"]["x"], 0.25);
    assert_eq!(received["point"]["ping"], true);
    assert!(timeout(Duration::from_millis(80), elsewhere.next()).await.is_err());
    let mut forged = point;
    forged["name"] = json!("Ana");
    eva.send(Message::text(forged.to_string())).await.unwrap();
    let event = timeout(Duration::from_secs(2), ana.next()).await.unwrap().unwrap().unwrap();
    let gone: serde_json::Value = serde_json::from_str(event.to_text().unwrap()).unwrap();
    assert_eq!(gone, json!({"name":"Eva","point":null}));
    let mut eva = connect(&url, &w.eva, &host).await.unwrap();
    w.ask(&w.owner, &url, Some(member("remove"))).await;
    let closed = timeout(Duration::from_secs(2), eva.next()).await.unwrap();
    assert!(!matches!(closed, Some(Ok(Message::Text(_)))));
    assert!(connect(&url, &w.eva, &host).await.is_err());
}

#[tokio::test]
async fn ordinary_pages_share_presence_without_invitations_and_keep_drafts_separate() {
    use futures_util::{SinkExt as _, StreamExt as _};
    use tokio::{
        net::{TcpListener, TcpStream},
        time::{Duration, timeout},
    };
    use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest as _};
    use wiki_pp_server::principals::{Kind, Role};
    let w = world().await;
    let (_, reader) = w.kit.create("Reader", Kind::Person, Role::Reader, None).await;
    w.publish(&w.owner, json!([write("Home/Talk.md", "Hello")])).await;
    let revision = w.read("Home/Talk.md").await["revision"].clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = listener.local_addr().unwrap().to_string();
    let app = w.kit.app.clone();
    tokio::spawn(async move { axum::serve(listener, app).await });
    let connect = async |token: &str, mode: &str| {
        let mut request = format!("ws://{host}/api/live/{mode}/{revision}/pointers").into_client_request().unwrap();
        request.headers_mut().insert("origin", format!("http://{host}").parse().unwrap());
        request.headers_mut().insert("cookie", format!("lonely_wiki={token}").parse().unwrap());
        tokio_tungstenite::client_async(request, TcpStream::connect(&host).await.unwrap()).await.map(|r| r.0)
    };
    assert!(connect(&reader, "edit").await.is_err());
    assert!(connect(&w.agent, "read").await.is_err());
    let mut ana = connect(&w.owner, "read").await.unwrap();
    let mut eva = connect(&reader, "read").await.unwrap();
    let mut editor = connect(&w.eva, "edit").await.unwrap();
    macro_rules! receive {
        ($socket:ident) => {
            serde_json::from_str::<serde_json::Value>(
                timeout(Duration::from_secs(2), $socket.next()).await.unwrap().unwrap().unwrap().to_text().unwrap(),
            )
            .unwrap()
        };
    }
    assert_eq!(receive!(ana)["people"], json!(["Ana"]));
    assert_eq!(receive!(ana)["people"], json!(["Ana", "Reader"]));
    assert_eq!(receive!(eva)["people"], json!(["Ana", "Reader"]));
    assert_eq!(receive!(editor)["people"], json!(["Eva"]));
    let point = json!({"surface":"page","version":revision,"x":0.5,"y":0.7,"ping":false,"block":2});
    eva.send(Message::text(point.to_string())).await.unwrap();
    assert_eq!(receive!(ana)["point"]["block"], 2);
    assert!(timeout(Duration::from_millis(100), editor.next()).await.is_err());
    w.close("Home", &[]).await;
    assert!(connect(&w.eva, "read").await.is_err());
    assert!(connect(&w.eva, "edit").await.is_err());
}
