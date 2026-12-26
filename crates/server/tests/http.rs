//! What stands in front of every address: the headers, the limit of a body, the check that a
//! write comes from the screens, the sign-in, and what answers when no address does. The first
//! three tests are the ones that the Node server had for "the API". The others test what
//! `src/app.rs` does and those tests did not ask.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use kit::Kit;
use lonely_wiki_server::principals::{Kind, Role};
use serde_json::json;

const POLICY: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self' data: blob:; worker-src 'self' blob:; frame-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

async fn owner(kit: &Kit) -> String {
    kit.enter(json!({ "token": kit.owner_token().await })).await.cookie()
}

#[tokio::test]
async fn the_api_asks_for_a_session_and_refuses_a_write_from_another_site() {
    let kit = Kit::new().await;
    let cookie = owner(&kit).await;
    assert_eq!(kit.send("GET", "/api/documents", &[], None).await.status, 401);
    assert_eq!(kit.send("GET", "/api/documents", &[("cookie", &cookie)], None).await.status, 200);
    let change = json!({ "message": "x", "publish": true, "edits": [{ "action": "write", "path": "a.md", "content": "x" }] }).to_string();
    let write = async |headers: &[(&str, &str)]| {
        let mut all = vec![("cookie", cookie.as_str())];
        all.extend_from_slice(headers);
        kit.send("POST", "/api/changes", &all, Some(change.clone())).await.status
    };
    assert_eq!(write(&[("content-type", "application/json"), ("origin", "http://evil.test")]).await, 403);
    assert_eq!(write(&[("content-type", "text/plain")]).await, 403);
    assert_eq!(write(&[("content-type", "application/json"), ("origin", "http://wiki.test"), ("host", "wiki.test")]).await, 200);

    // The same of two other addresses, with each header that the check reads.
    let stranger = kit.send("GET", "/api/access", &[], None).await;
    assert_eq!((stranger.status, stranger.json()), (401, json!({ "error": "Sign in first." })));
    assert_eq!(kit.send("GET", "/api/access", &[("cookie", &cookie)], None).await.status, 200);
    let body = json!({ "on": false }).to_string();
    let post = async |headers: &[(&str, &str)]| {
        let mut all = vec![("cookie", cookie.as_str())];
        all.extend_from_slice(headers);
        kit.send("POST", "/api/visitors", &all, Some(body.clone())).await
    };
    let elsewhere = post(&[("content-type", "application/json"), ("origin", "http://evil.test")]).await;
    assert_eq!((elsewhere.status, elsewhere.json()), (403, json!({ "error": "The request does not come from the wiki." })));
    assert_eq!(post(&[("content-type", "text/plain")]).await.status, 403);
    assert_eq!(post(&[]).await.status, 403);
    assert_eq!(post(&[("content-type", "application/json"), ("sec-fetch-site", "cross-site")]).await.status, 403);
    assert_eq!(post(&[("content-type", "application/json"), ("origin", "http://wiki.test")]).await.status, 200);
    assert_eq!(
        post(&[("content-type", "application/json"), ("origin", "http://wiki.test"), ("sec-fetch-site", "same-origin")]).await.status,
        200
    );
    // The check of where a write comes from is before the sign-in.
    assert_eq!(kit.send("POST", "/api/visitors", &[("content-type", "text/plain")], Some(body.clone())).await.status, 403);
    assert_eq!(kit.send("POST", "/api/visitors", &[("content-type", "application/json")], Some(body.clone())).await.status, 401);
}

#[tokio::test]
async fn the_api_answers_a_conflict_with_what_is_wrong() {
    let kit = Kit::new().await;
    let cookie = owner(&kit).await;
    let change =
        |content: &str| json!({ "message": "x", "publish": true, "edits": [{ "action": "write", "path": "a.md", "content": content }] });
    assert_eq!(kit.ask("POST", "/api/changes", &cookie, Some(change("x"))).await.status, 200);
    let same = kit.ask("POST", "/api/changes", &cookie, Some(change("x"))).await;
    assert_eq!((same.status, same.text().as_str()), (409, r#"{"error":"Nothing changes: the wiki already has this content."}"#));
    let refused = kit.ask("POST", "/api/changes", &cookie, Some(change("y"))).await;
    assert_eq!(refused.status, 422);
    let problem = refused.json()["details"][0]["problems"][0].as_str().unwrap().to_owned();
    assert!(problem.contains("exists"), "{problem}");
    assert_eq!(
        refused.text(),
        r#"{"error":"a.md: `a.md` exists. Read it, and send its revision 1 as the base.","details":[{"path":"a.md","problems":["`a.md` exists. Read it, and send its revision 1 as the base."],"warnings":[],"does":"edit"}]}"#
    );
}

#[tokio::test]
async fn the_api_does_not_let_an_agents_token_open_the_screens() {
    let kit = Kit::new().await;
    let (_, token) = kit.create("bot", Kind::Agent, Role::Proposer, None).await;
    let refused = kit.enter(json!({ "token": token })).await;
    assert_eq!((refused.status, refused.error().as_str()), (401, "This is not the token of a person with access."));
    assert_eq!(refused.set_cookies(), Vec::<String>::new());
    // The token itself is the access of the agent, sent with each request.
    assert_eq!(kit.bearer(&token, "/api/access", None).await.status, 403);
    assert_eq!(kit.send("GET", "/api/access", &[("authorization", &format!("bearer {token}"))], None).await.status, 403);
}

#[tokio::test]
async fn every_answer_has_the_headers_that_keep_a_page_to_this_server() {
    let kit = Kit::new().await;
    for (method, path) in [
        ("GET", "/health"),
        ("GET", "/api/access"),
        ("POST", "/api/session"),
        ("GET", "/somewhere"),
        ("PUT", "/somewhere"),
        ("GET", "/assets/none.js"),
    ] {
        let answer = kit.ask(method, path, "", None).await;
        assert_eq!(answer.header("x-content-type-options"), "nosniff", "{method} {path}");
        assert_eq!(answer.header("referrer-policy"), "same-origin", "{method} {path}");
        assert_eq!(answer.header("content-security-policy"), POLICY, "{method} {path}");
    }
    let with = Kit::with(|config| config.drawio = Some("https://draw.example.com/app".to_owned())).await;
    assert!(
        with.ask("GET", "/health", "", None)
            .await
            .header("content-security-policy")
            .contains("; frame-src 'self' https://draw.example.com; ")
    );
}

#[tokio::test]
async fn health_answers_when_the_database_does() {
    let kit = Kit::new().await;
    let answer = kit.send("GET", "/health", &[], None).await;
    // The kind is written as the Node server wrote it for this one answer, without a space.
    assert_eq!((answer.status, answer.text().as_str(), answer.header("content-type")), (200, "ok", "text/plain;charset=UTF-8"));
    // Only GET is an address: anything else is the 404 of an address that nothing answers.
    let post = kit.send("POST", "/health", &[], None).await;
    assert_eq!((post.status, post.text().as_str()), (404, "404 Not Found"));
    kit.db().close();
    let down = kit.send("GET", "/health", &[], None).await;
    assert_eq!((down.status, down.json()), (500, json!({ "error": "The wiki failed to answer. The error is in its log." })));
}

#[tokio::test]
async fn a_body_is_json_of_at_most_24_mib_and_what_the_address_takes() {
    let kit = Kit::new().await;
    let cookie = owner(&kit).await;
    let json_type = ("content-type", "application/json");
    let send = async |body: String, more: &[(&str, &str)]| {
        let mut headers = vec![json_type, ("cookie", cookie.as_str())];
        headers.extend_from_slice(more);
        kit.send("POST", "/api/visitors", &headers, Some(body)).await
    };
    for body in ["", "not json", "{\"on\": tru"] {
        let refused = send(body.to_owned(), &[]).await;
        assert_eq!((refused.status, refused.json()), (400, json!({ "error": "The request is not JSON." })), "{body}");
    }
    let wrong = send("{\"on\": \"yes\"}".to_owned(), &[]).await;
    assert_eq!(
        (wrong.status, wrong.json()),
        (400, json!({ "error": "The request is not valid: Invalid input: expected boolean, received string" }))
    );
    assert_eq!(send("null".to_owned(), &[]).await.error(), "The request is not valid: Invalid input: expected object, received null");
    assert_eq!(send("{\"on\": true, \"more\": [1, 2]}".to_owned(), &[]).await.status, 200);

    // A body that says it is too large is refused before anyone reads it, and before the sign-in.
    let large = ("content-length", "25165825");
    let refused = kit.send("POST", "/api/visitors", &[json_type, large], None).await;
    assert_eq!((refused.status, refused.json()), (400, json!({ "error": "The request is larger than 24 MiB." })));
    assert_eq!(kit.send("POST", "/nowhere", &[large], None).await.status, 400);
    // One that does not say its length is counted as it comes.
    let long = format!("{{\"on\": true, \"pad\": \"{}\"}}", "x".repeat(24 * 1024 * 1024));
    let refused =
        kit.send("POST", "/api/visitors", &[json_type, ("cookie", cookie.as_str()), ("transfer-encoding", "chunked")], Some(long)).await;
    assert_eq!((refused.status, refused.json()), (400, json!({ "error": "The request is larger than 24 MiB." })));
    let fits = format!("{{\"on\": true, \"pad\": \"{}\"}}", "x".repeat(23 * 1024 * 1024));
    assert_eq!(send(fits, &[]).await.status, 200);

    // The role is checked before the body is read, so who may not do it is told that first.
    let (_, reader) = kit.create("Rui", Kind::Person, Role::Reader, None).await;
    let refused = kit.bearer(&reader, "/api/visitors", Some(json!("not an object"))).await;
    assert_eq!((refused.status, refused.error().as_str()), (403, "This needs the role owner; Rui has the role reader."));
    // The body of a renewal may be left out, or be anything that is not JSON.
    let (bia, _) = kit.create("Bia", Kind::Person, Role::Reader, None).await;
    let renewed = kit
        .send("POST", &format!("/api/access/{}/renew", bia.id), &[json_type, ("cookie", cookie.as_str())], Some("not json".to_owned()))
        .await;
    assert_eq!(renewed.status, 200);
}

#[tokio::test]
async fn an_address_that_the_api_does_not_have_says_so_to_whoever_signed_in() {
    let kit = Kit::new().await;
    let cookie = owner(&kit).await;
    for (method, path) in [
        ("GET", "/api/nothing"),
        ("GET", "/api"),
        ("GET", "/api/"),
        ("GET", "/api/session"),
        ("PUT", "/api/access"),
        ("POST", "/api/people"),
        ("GET", "/api/access/"),
    ] {
        let stranger = kit.ask(method, path, "", None).await;
        assert_eq!((stranger.status, stranger.error().as_str()), (401, "Sign in first."), "{method} {path}");
        let signed = kit.ask(method, path, &cookie, None).await;
        assert_eq!((signed.status, signed.json()), (404, json!({ "error": "There is no such address in the API." })), "{method} {path}");
        assert_eq!(signed.header("content-type"), "application/json");
    }
    // An address written with escapes is the same address.
    assert_eq!(kit.ask("GET", "/api/%61ccess", &cookie, None).await.status, 200);
    assert_eq!(kit.ask("GET", "/%61pi/access", &cookie, None).await.status, 200);
    assert_eq!(kit.ask("GET", "/%61pi/access", "", None).await.status, 401);
    assert_eq!(kit.ask("GET", "/%68ealth", "", None).await.text(), "ok");
    assert_eq!(
        kit.ask("POST", "/api/%73ession", "", Some(json!({ "token": "x" }))).await.error(),
        "This is not the token of a person with access."
    );
    // The addresses that sign in are open, and only with their own method.
    assert_eq!(kit.ask("POST", "/api/session", "", Some(json!({}))).await.error(), "The request is not valid: Invalid input");
    assert_eq!(
        kit.ask("POST", "/api/session/code", "", Some(json!({ "code": "123456" }))).await.error(),
        "The sign-in took too long. Start again with your email and password."
    );
    assert_eq!(kit.ask("DELETE", "/api/session", "", None).await.status, 401);
    // The page of the sign-in is told about the wiki before anyone signed in. The other open
    // addresses say what this installation does not have.
    assert_eq!(kit.ask("GET", "/api/sign-in", "", None).await.status, 200);
    for (method, path, words) in [
        ("POST", "/api/forgot", "This wiki sends no email. Ask its owner for a new address to sign in."),
        ("GET", "/api/oidc/start", "This wiki has no identity provider."),
        ("GET", "/api/oidc/callback", "This wiki has no identity provider."),
    ] {
        let answer = kit.ask(method, path, "", None).await;
        assert_eq!((answer.status, answer.error().as_str()), (404, words), "{method} {path}");
    }
    // Under `/render/` and `/raw/` a stranger is asked to sign in as well.
    assert_eq!(kit.ask("GET", "/render/abc", "", None).await.status, 401);
    assert_eq!(kit.ask("GET", "/raw/1", "", None).await.status, 401);
}

#[tokio::test]
async fn signing_out_ends_the_session_and_takes_the_cookie() {
    let kit = Kit::new().await;
    let first = owner(&kit).await;
    // The cookie of someone who came with a token holds the token, which is not a session. One
    // who chose a password has a session, and that is what signing out ends.
    let cookie = kit.ask("POST", "/api/account", &first, Some(json!({ "email": "ana@x.test", "password": kit::GOOD }))).await.cookie();
    assert_eq!(kit.session(&cookie).await, 200);
    let out = kit.ask("DELETE", "/api/session", &cookie, None).await;
    assert_eq!((out.status, out.json()), (200, json!({})));
    assert_eq!(out.set_cookies(), ["lonely_wiki=; Max-Age=0; Path=/"]);
    assert_eq!(kit.session(&cookie).await, 401);
    // Behind a proxy that speaks HTTPS, the cookie is for HTTPS only.
    let again = kit
        .ask_with(
            "POST",
            "/api/session",
            "",
            Some(json!({ "token": kit.principals().owner_token(true).await.unwrap() })),
            &[("x-forwarded-proto", "https")],
        )
        .await;
    assert!(again.set_cookies()[0].ends_with("; Max-Age=7776000; Path=/; HttpOnly; Secure; SameSite=Strict"));
}

#[tokio::test]
async fn the_page_of_the_screens_is_the_one_of_its_file_each_time_the_file_changes() {
    // The page is kept while its file has the same moment of writing and the same length.
    let folder = std::env::temp_dir().join(format!("lw-web-kept-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let index = folder.join("index.html");
    let web = folder.clone();
    let kit = Kit::with(move |config| config.web = web).await;
    let page = async || {
        let answer = kit.send("GET", "/sign-in", &[], None).await;
        (answer.status, answer.text())
    };
    let is = |text: &str| (200, text.to_owned());
    // No file yet: nothing is kept of that, and the file is read as soon as it is there.
    assert_eq!(page().await.0, 503);
    std::fs::write(&index, "<title>one</title>").unwrap();
    assert_eq!(page().await, is("<title>one</title>"));
    assert_eq!(page().await, is("<title>one</title>"), "the second time it is the kept one");
    let first = std::fs::metadata(&index).unwrap().modified().unwrap();
    // Another text of another length, written at the very same moment.
    std::fs::write(&index, "<title>another</title>").unwrap();
    std::fs::File::options().write(true).open(&index).unwrap().set_modified(first).unwrap();
    assert_eq!(page().await, is("<title>another</title>"));
    // Another text of the same length, written at another moment.
    std::fs::write(&index, "<title>ANOTHER</title>").unwrap();
    std::fs::File::options().write(true).open(&index).unwrap().set_modified(first + std::time::Duration::from_millis(1)).unwrap();
    assert_eq!(page().await, is("<title>ANOTHER</title>"));
    assert_eq!(page().await, is("<title>ANOTHER</title>"));
    // The file goes, and then it is not text: the screens are not built, as before.
    std::fs::remove_file(&index).unwrap();
    assert_eq!(page().await, (503, "The screens are not built. Run `pnpm build`.".to_owned()));
    std::fs::write(&index, [0xff, 0xfe, 0xfd]).unwrap();
    assert_eq!(page().await.0, 503);
    std::fs::write(&index, "").unwrap();
    assert_eq!(page().await.0, 503);
    std::fs::write(&index, "<title>back</title>").unwrap();
    assert_eq!(page().await, is("<title>back</title>"));
    // A second server on the same folder reads the file for itself.
    let web = folder.clone();
    let other = Kit::with(move |config| config.web = web).await;
    std::fs::write(&index, "<title>for both</title>").unwrap();
    assert_eq!(other.send("GET", "/sign-in", &[], None).await.text(), "<title>for both</title>");
    assert_eq!(page().await, is("<title>for both</title>"));
    std::fs::remove_dir_all(folder).unwrap();
}

#[tokio::test]
async fn the_screens_are_sent_as_files_and_any_other_address_is_their_page() {
    let folder = std::env::temp_dir().join(format!("lw-web-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("assets")).unwrap();
    std::fs::write(folder.join("index.html"), "<!doctype html><title>wiki</title>").unwrap();
    std::fs::write(folder.join("assets/app-1a2b.js"), "console.log(1)").unwrap();
    std::fs::write(folder.join("manifest.json"), "{}").unwrap();
    std::fs::write(folder.join("notes.txt"), "not of the screens").unwrap();
    let web = folder.clone();
    let kit = Kit::with(move |config| config.web = web).await;

    let script = kit.send("GET", "/assets/app-1a2b.js", &[], None).await;
    assert_eq!((script.status, script.text().as_str()), (200, "console.log(1)"));
    assert_eq!(
        (script.header("content-type"), script.header("cache-control")),
        ("text/javascript; charset=utf-8", "public, max-age=31536000, immutable")
    );
    let manifest = kit.send("GET", "/manifest.json", &[], None).await;
    assert_eq!((manifest.header("content-type"), manifest.header("cache-control")), ("application/json", "no-cache"));
    assert_eq!(kit.send("GET", "/assets/../manifest.json", &[], None).await.text(), "{}");
    assert_eq!(kit.send("GET", "/manifest%2Ejson", &[], None).await.text(), "{}");

    let missing = kit.send("GET", "/assets/gone.js", &[], None).await;
    assert_eq!((missing.status, missing.text().as_str(), missing.header("content-type")), (404, "Not found", "text/plain; charset=UTF-8"));
    assert_eq!(kit.send("GET", "/excalidraw/font.woff2", &[], None).await.status, 404);

    // Any other address is a page of the screens: the first page, a document, a file of another kind.
    // `/robots.txt` is not one of them: `public` answers it, and `tests/public.rs` asks it.
    for path in ["/", "/w/Notes.md", "/w/manifest.json", "/sign-in", "/notes.txt", "/index.htm", "/../../etc/passwd", "/robots.txt.bak"] {
        let page = kit.send("GET", path, &[], None).await;
        assert_eq!((page.status, page.text().as_str()), (200, "<!doctype html><title>wiki</title>"), "{path}");
        assert_eq!(
            (page.header("content-type"), page.header("cache-control"), page.header("x-robots-tag")),
            ("text/html; charset=UTF-8", "no-cache", "noindex"),
            "{path}"
        );
    }
    assert_eq!(kit.send("GET", "/index.html", &[], None).await.header("content-type"), "text/html; charset=utf-8");
    // HEAD answers as GET does, without the body.
    let head = kit.send("HEAD", "/manifest.json", &[], None).await;
    assert_eq!((head.status, head.bytes.len(), head.header("content-type")), (200, 0, "application/json"));
    // Only GET reads the screens.
    let post = kit.send("POST", "/sign-in", &[], None).await;
    assert_eq!((post.status, post.text().as_str()), (404, "404 Not Found"));
    // An escape that is not one is an address that is not one, and the character zero names no file.
    let wrong = kit.send("GET", "/%E0%A4%A", &[], None).await;
    assert_eq!((wrong.status, wrong.text().as_str()), (400, "The address has an escape that is not one."));
    let zero = kit.send("GET", "/manifest.json%00", &[], None).await;
    assert_eq!((zero.status, zero.text().as_str()), (404, "Not found"));
    std::fs::remove_dir_all(folder).unwrap();

    // Without the built screens the server says how to build them.
    let none = Kit::new().await;
    let page = none.send("GET", "/", &[], None).await;
    assert_eq!((page.status, page.text().as_str()), (503, "The screens are not built. Run `pnpm build`."));
    assert_eq!(none.send("GET", "/assets/app.js", &[], None).await.status, 404);
}
