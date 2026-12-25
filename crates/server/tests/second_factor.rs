//! The second factor, over the addresses that a browser calls: the tests of
//! `apps/server/test/second-factor.test.ts` after its first two groups, which are beside the
//! code in `src/second_factor.rs`.
//!
//! `Kit::me` and `Kit::session` ask `/api/me`, as the TypeScript does. The two tests of the
//! address for a forgotten password are here with the token asked of the principals, which is
//! what `mail` asks them, and again in `tests/mail.rs` as the TypeScript asks them: through
//! `POST /api/forgot`, with the token read from the message.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use kit::{Answer, GOOD, Kit};
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::principals::{Identity, Kind, Role};
use lonely_wiki_server::second_factor::{base32, from_base32, otpauth, qr, totp};
use serde_json::{Value, json};

const STEP: i64 = 30_000;

/// A person with a password, signed in.
struct Person {
    id: i32,
    cookie: String,
    secret: Vec<u8>,
    codes: Vec<String>,
}

async fn person(kit: &Kit, name: &str, email: &str) -> Person {
    let (principal, token) = kit.create(name, Kind::Person, Role::Editor, Some(email)).await;
    let first = kit.enter(json!({ "token": token })).await.cookies();
    let chosen = kit.ask("POST", "/api/account", &first, Some(json!({ "password": GOOD }))).await;
    Person { id: principal.id, cookie: chosen.cookies(), secret: Vec::new(), codes: Vec::new() }
}

async fn bia(kit: &Kit) -> Person {
    person(kit, "Bia Reis", "bia@x.test").await
}

/// The same person with the second factor on: the secret of the app and the recovery codes.
async fn with_factor_as(kit: &Kit, name: &str, email: &str) -> Person {
    let mut someone = person(kit, name, email).await;
    let started = kit.ask("POST", "/api/account/second-factor/start", &someone.cookie, Some(json!({ "current": GOOD }))).await.json();
    someone.secret = from_base32(started["secret"].as_str().unwrap()).unwrap();
    let confirmed = kit
        .ask("POST", "/api/account/second-factor/confirm", &someone.cookie, Some(json!({ "code": totp(&someone.secret, kit.time()) })))
        .await;
    assert_eq!(confirmed.status, 200);
    someone.codes = confirmed.json()["recovery_codes"].as_array().unwrap().iter().map(|code| code.as_str().unwrap().to_owned()).collect();
    // The code that confirmed is spent, so the tests start at the step after it.
    kit.later(STEP);
    someone
}

async fn with_factor(kit: &Kit) -> Person {
    with_factor_as(kit, "Bia Reis", "bia@x.test").await
}

/// The password, then the ticket that waits for the code.
async fn password_of(kit: &Kit, email: &str) -> String {
    let first = kit.enter(json!({ "email": email, "password": GOOD })).await;
    assert_eq!(first.status, 202);
    first.cookies()
}

async fn password(kit: &Kit) -> String {
    password_of(kit, "bia@x.test").await
}

async fn code(kit: &Kit, ticket: &str, value: &str) -> Answer {
    kit.ask("POST", "/api/session/code", ticket, Some(json!({ "code": value }))).await
}

async fn count(kit: &Kit, sql: &str, id: i32) -> i32 {
    kit.db().one(sql, &[&id]).await.unwrap().get("count")
}

/// Every row of a table, as text, to look for what must not be kept.
async fn kept(kit: &Kit, table: &str) -> String {
    let rows = kit.db().query(&format!("select row_to_json(t)::text as row from {table} t"), &[]).await.unwrap();
    rows.iter().map(|row| row.get::<_, String>("row")).collect()
}

// Turning the second factor on.

#[tokio::test]
async fn turning_it_on_asks_for_the_password_shows_the_secret_and_waits_for_a_code_of_the_app() {
    let kit = Kit::new().await;
    let bia = bia(&kit).await;
    let me = kit.me(&bia.cookie).await;
    assert_eq!((&me["has_password"], &me["second_factor"], &me["recovery_codes"]), (&json!(true), &json!(false), &json!(0)));
    assert_eq!(
        kit.ask("POST", "/api/account/second-factor/start", &bia.cookie, Some(json!({ "current": "not the password" }))).await.status,
        403
    );
    let response = kit.ask("POST", "/api/account/second-factor/start", &bia.cookie, Some(json!({ "current": GOOD }))).await;
    assert_eq!(response.status, 200);
    let started = response.json();
    let secret = started["secret"].as_str().unwrap();
    assert!(
        secret.len() == 32 && secret.bytes().all(|byte| byte.is_ascii_uppercase() || (b'2'..=b'7').contains(&byte)),
        "{}",
        secret.len()
    );
    let bytes = from_base32(secret).unwrap();
    assert_eq!(started["uri"], json!(otpauth(&bytes, "bia@x.test", "wiki.test")));
    assert_eq!(started["qr"], json!(qr(started["uri"].as_str().unwrap()).unwrap()));
    assert_eq!(started.as_object().unwrap().keys().collect::<Vec<_>>(), ["secret", "uri", "qr"]);
    // Nothing is on yet: the app may not have read the secret.
    assert_eq!(kit.me(&bia.cookie).await["second_factor"], json!(false));
    assert_eq!(kit.enter(json!({ "email": "bia@x.test", "password": GOOD })).await.status, 200);

    let wrong = kit
        .ask("POST", "/api/account/second-factor/confirm", &bia.cookie, Some(json!({ "code": totp(&bytes, kit.time() + 10 * STEP) })))
        .await;
    assert_eq!(wrong.status, 403);
    assert!(wrong.error().contains("code is wrong"), "{}", wrong.error());
    assert_eq!(kit.me(&bia.cookie).await["second_factor"], json!(false));

    let confirmed = kit
        .ask("POST", "/api/account/second-factor/confirm", &bia.cookie, Some(json!({ "code": format!(" {} ", totp(&bytes, kit.time())) })))
        .await;
    assert_eq!(confirmed.status, 200);
    let codes: Vec<String> =
        confirmed.json()["recovery_codes"].as_array().unwrap().iter().map(|code| code.as_str().unwrap().to_owned()).collect();
    assert_eq!(codes.len(), 10);
    assert_eq!(codes.iter().collect::<std::collections::HashSet<_>>().len(), 10);
    for one in &codes {
        let groups: Vec<&str> = one.split('-').collect();
        let readable = |group: &&str| group.len() == 4 && group.bytes().all(|byte| b"0123456789abcdefghjkmnpqrstvwxyz".contains(&byte));
        assert!(groups.len() == 3 && groups.iter().all(readable), "a recovery code has another shape");
    }
    let me = kit.me(&bia.cookie).await;
    assert_eq!((&me["second_factor"], &me["recovery_codes"]), (&json!(true), &json!(10)));
    // The session that turned it on goes on.
    assert_eq!(kit.session(&bia.cookie).await, 200);
}

#[tokio::test]
async fn turning_it_on_keeps_the_recovery_codes_as_fingerprints() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    let kept = kept(&kit, "recovery_codes").await;
    for one in &bia.codes {
        assert!(!kept.contains(one.as_str()) && !kept.contains(&one.replace('-', "")));
    }
    assert_eq!(count(&kit, "select count(*)::int as count from recovery_codes where principal_id = $1", bia.id).await, 10);
}

#[tokio::test]
async fn turning_it_on_is_for_a_person_with_a_password_and_is_not_started_twice() {
    let kit = Kit::new().await;
    let (_, token) = kit.create("Leo", Kind::Person, Role::Reader, Some("leo@x.test")).await;
    let leo = kit.enter(json!({ "token": token })).await.cookies();
    let refused = kit.ask("POST", "/api/account/second-factor/start", &leo, Some(json!({ "current": "" }))).await;
    assert_eq!(refused.status, 409);
    assert!(refused.error().contains("Choose a password first"));
    assert_eq!(kit.ask("POST", "/api/account/second-factor/confirm", &leo, Some(json!({ "code": "123456" }))).await.status, 409);
    let (_, bot) = kit.create("bot", Kind::Agent, Role::Proposer, None).await;
    assert_eq!(kit.bearer(&bot, "/api/account/second-factor/start", Some(json!({ "current": "" }))).await.status, 403);
    assert_eq!(kit.ask("POST", "/api/account/second-factor/start", "", Some(json!({ "current": GOOD }))).await.status, 401);

    let bia = with_factor(&kit).await;
    let again = kit.ask("POST", "/api/account/second-factor/start", &bia.cookie, Some(json!({ "current": GOOD }))).await;
    assert_eq!((again.status, again.error().as_str()), (409, "The second factor is already on. To use another app, turn it off first."));
}

#[tokio::test]
async fn turning_it_on_starts_again_with_a_new_secret_and_the_one_before_confirms_nothing() {
    let kit = Kit::new().await;
    let bia = bia(&kit).await;
    let start = async || {
        from_base32(
            kit.ask("POST", "/api/account/second-factor/start", &bia.cookie, Some(json!({ "current": GOOD }))).await.json()["secret"]
                .as_str()
                .unwrap(),
        )
        .unwrap()
    };
    let (first, second) = (start().await, start().await);
    assert_ne!(first, second);
    assert_eq!(
        kit.ask("POST", "/api/account/second-factor/confirm", &bia.cookie, Some(json!({ "code": totp(&first, kit.time()) }))).await.status,
        403
    );
    assert_eq!(
        kit.ask("POST", "/api/account/second-factor/confirm", &bia.cookie, Some(json!({ "code": totp(&second, kit.time()) }))).await.status,
        200
    );
}

#[tokio::test]
async fn turning_it_on_gives_the_key_an_hour_to_be_confirmed() {
    let kit = Kit::new().await;
    let bia = bia(&kit).await;
    let started = kit.ask("POST", "/api/account/second-factor/start", &bia.cookie, Some(json!({ "current": GOOD }))).await.json();
    kit.db().execute("update second_factors set started_at = now() - interval '61 minutes'", &[]).await.unwrap();
    let secret = from_base32(started["secret"].as_str().unwrap()).unwrap();
    let late = kit.ask("POST", "/api/account/second-factor/confirm", &bia.cookie, Some(json!({ "code": totp(&secret, kit.time()) }))).await;
    assert_eq!(
        (late.status, late.error().as_str()),
        (409, "No key waits for a code, or it waited for more than an hour. Start turning the second factor on again.")
    );
    assert_eq!(kit.me(&bia.cookie).await["second_factor"], json!(false));
    // Starting again gives another hour.
    let again = kit.ask("POST", "/api/account/second-factor/start", &bia.cookie, Some(json!({ "current": GOOD }))).await.json();
    let secret = from_base32(again["secret"].as_str().unwrap()).unwrap();
    assert_eq!(
        kit.ask("POST", "/api/account/second-factor/confirm", &bia.cookie, Some(json!({ "code": totp(&secret, kit.time()) }))).await.status,
        200
    );
}

// Signing in with the second factor on.

#[tokio::test]
async fn signing_in_gives_no_session_before_the_code_is_right() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    let first = kit.enter(json!({ "email": "bia@x.test", "password": GOOD })).await;
    assert_eq!(first.status, 202);
    assert_eq!(first.json(), json!({ "second_factor": true }));
    // What the browser holds is a ticket for the code and nothing else.
    assert!(first.cookies().starts_with("lonely_wiki_code=lwt_"));
    assert!(first.set_cookies()[0].ends_with("; Max-Age=300; Path=/api/session; HttpOnly; SameSite=Strict"));
    let ticket = first.cookies().split_once('=').unwrap().1.to_owned();
    // The ticket opens nothing, the layer for agents included.
    assert_eq!(kit.session(&first.cookies()).await, 401);
    assert_eq!(kit.session(&format!("lonely_wiki={ticket}")).await, 401);
    assert_eq!(kit.bearer(&ticket, "/api/me", None).await.status, 401);
    assert_eq!(kit.ask("GET", "/api/documents", &format!("lonely_wiki={ticket}"), None).await.status, 401);
    let as_a_token = [("authorization", format!("Bearer {ticket}"))];
    let as_a_token: Vec<(&str, &str)> = as_a_token.iter().map(|(name, value)| (*name, value.as_str())).collect();
    assert_eq!(kit.ask_with("POST", "/mcp", "", Some(json!({})), &as_a_token).await.status, 401);
    let sessions = "select count(*)::int as count from sessions where principal_id = $1";
    let before = count(&kit, sessions, bia.id).await;
    // Only the fingerprint of the ticket is kept.
    assert!(!kept(&kit, "tickets").await.contains(&ticket));

    let wrong = code(&kit, &first.cookies(), &totp(&bia.secret, kit.time() + 10 * STEP)).await;
    assert_eq!(
        (wrong.status, wrong.error().as_str()),
        (401, "This code is wrong. Type the six digits that the app shows now, or one of your recovery codes.")
    );
    assert_eq!(wrong.cookies(), "");
    assert_eq!(count(&kit, sessions, bia.id).await, before);

    let right = code(&kit, &first.cookies(), &totp(&bia.secret, kit.time())).await;
    assert_eq!(right.status, 200);
    assert_eq!((&right.json()["name"], &right.json()["role"]), (&json!("Bia Reis"), &json!("editor")));
    assert!(right.cookies().starts_with("lonely_wiki=lw_"));
    // The ticket is taken from the browser, and the session is given, in this order.
    assert_eq!(right.set_cookies()[0], "lonely_wiki_code=; Max-Age=0; Path=/api/session");
    assert!(right.set_cookies()[1].ends_with("; Max-Age=2592000; Path=/; HttpOnly; SameSite=Strict"));
    let me = kit.me(&right.cookies()).await;
    assert_eq!((&me["name"], &me["second_factor"]), (&json!("Bia Reis"), &json!(true)));
    // The ticket is spent with the code.
    assert_eq!(code(&kit, &first.cookies(), &totp(&bia.secret, kit.time() + STEP)).await.status, 401);
}

#[tokio::test]
async fn signing_in_never_accepts_a_code_twice() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    let value = totp(&bia.secret, kit.time());
    assert_eq!(code(&kit, &password(&kit).await, &value).await.status, 200);
    let again = code(&kit, &password(&kit).await, &value).await;
    assert_eq!((again.status, again.error().as_str()), (401, "This code was used already. Wait for the app to show the next one."));
    // Nor one of a step before the last that was used.
    assert_eq!(code(&kit, &password(&kit).await, &totp(&bia.secret, kit.time() - STEP)).await.status, 401);
    kit.later(STEP);
    assert_eq!(code(&kit, &password(&kit).await, &totp(&bia.secret, kit.time())).await.status, 200);
}

#[tokio::test]
async fn signing_in_accepts_the_step_before_and_the_step_after_since_clocks_drift() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    kit.later(10 * STEP);
    let now = kit.time();
    assert_eq!(code(&kit, &password(&kit).await, &totp(&bia.secret, now - 2 * STEP)).await.status, 401);
    assert_eq!(code(&kit, &password(&kit).await, &totp(&bia.secret, now + 2 * STEP)).await.status, 401);
    assert_eq!(code(&kit, &password(&kit).await, &totp(&bia.secret, now - STEP)).await.status, 200);
    assert_eq!(code(&kit, &password(&kit).await, &totp(&bia.secret, now + STEP)).await.status, 200);
    // The step in the middle is older than the last one used.
    assert_eq!(code(&kit, &password(&kit).await, &totp(&bia.secret, now)).await.status, 401);
}

#[tokio::test]
async fn signing_in_accepts_a_recovery_code_once_however_it_is_typed() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    let (first, second) = (bia.codes[0].clone(), bia.codes[1].clone());
    let entered = code(&kit, &password(&kit).await, &format!(" {} ", first.to_uppercase().replace('-', " "))).await;
    assert_eq!(entered.status, 200);
    let me = kit.me(&entered.cookies()).await;
    assert_eq!((&me["second_factor"], &me["recovery_codes"]), (&json!(true), &json!(9)));
    let again = code(&kit, &password(&kit).await, &first).await;
    assert_eq!(again.status, 401);
    assert!(again.error().contains("code is wrong"));
    assert_eq!(code(&kit, &password(&kit).await, &second).await.status, 200);
    assert_eq!(kit.me(&entered.cookies()).await["recovery_codes"], json!(8));
    // A recovery code of someone else opens nothing.
    let leo = with_factor_as(&kit, "Leo", "leo@x.test").await;
    assert_eq!(code(&kit, &password(&kit).await, &leo.codes[0]).await.status, 401);
}

#[tokio::test]
async fn signing_in_slows_wrong_codes_as_it_slows_wrong_passwords() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    let ticket = password(&kit).await;
    for _ in 0..10 {
        assert_eq!(code(&kit, &ticket, "000000").await.status, 401);
    }
    let stopped = code(&kit, &ticket, &totp(&bia.secret, kit.time())).await;
    assert_eq!((stopped.status, stopped.error().as_str()), (429, "Too many wrong codes for this account. Try again in 15 minutes."));
    // A new ticket does not start the count again, and a recovery code waits too.
    assert_eq!(code(&kit, &password(&kit).await, &bia.codes[0]).await.status, 429);
    // An open session goes on, and after the quarter of an hour the person signs in.
    assert_eq!(kit.session(&bia.cookie).await, 200);
    kit.later(15 * 60_000 + STEP);
    assert_eq!(code(&kit, &password(&kit).await, &totp(&bia.secret, kit.time())).await.status, 200);
}

#[tokio::test]
async fn signing_in_gives_the_ticket_five_minutes_and_only_to_the_code() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    let ticket = password(&kit).await;
    let seconds: i32 =
        kit.db().one("select extract(epoch from expires_at - now())::int as seconds from tickets", &[]).await.unwrap().get("seconds");
    assert!(seconds > 290 && seconds <= 300, "{seconds}");
    kit.db().execute("update tickets set expires_at = now() - interval '1 second'", &[]).await.unwrap();
    let now = totp(&bia.secret, kit.time());
    let late = code(&kit, &ticket, &now).await;
    assert_eq!((late.status, late.error().as_str()), (401, "The sign-in took too long. Start again with your email and password."));
    assert_eq!(code(&kit, "", &now).await.status, 401);
    assert_eq!(code(&kit, "lonely_wiki_code=lwt_invented", &now).await.status, 401);
    // A session is not a ticket either.
    assert_eq!(code(&kit, &bia.cookie.replace("lonely_wiki=", "lonely_wiki_code="), &now).await.status, 401);
}

#[tokio::test]
async fn signing_in_ends_the_ticket_when_the_password_changes() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    let ticket = password(&kit).await;
    assert_eq!(
        kit.ask("POST", "/api/account", &bia.cookie, Some(json!({ "current": GOOD, "password": "another long password" }))).await.status,
        200
    );
    assert_eq!(code(&kit, &ticket, &totp(&bia.secret, kit.time())).await.status, 401);
}

#[tokio::test]
async fn signing_in_asks_no_code_of_whoever_comes_from_the_identity_provider_nor_of_someone_without_the_factor() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    let session = kit
        .principals()
        .sign_in(&Identity { subject: "provider|1".to_owned(), email: "bia@x.test".to_owned(), name: "Bia Reis".to_owned(), role: None })
        .await
        .unwrap();
    let me = kit.me(&format!("lonely_wiki={session}")).await;
    assert_eq!((&me["name"], &me["second_factor"]), (&json!("Bia Reis"), &json!(true)));
    assert!(bia.id > 0);
    person(&kit, "Leo", "leo@x.test").await;
    assert_eq!(kit.enter(json!({ "email": "leo@x.test", "password": GOOD })).await.status, 200);
}

// The address for a forgotten password, with the second factor on.

/// The token of the address that the wiki sends by email: what `mail.forgot` of the
/// TypeScript asks of the principals. The message itself is read in `tests/mail.rs`.
async fn forgot(kit: &Kit) -> String {
    kit.principals().reset("bia@x.test").await.unwrap().unwrap().token
}

#[tokio::test]
async fn a_forgotten_password_still_asks_for_the_code_and_changes_nothing_until_it_is_right() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    let first = kit.enter(json!({ "token": forgot(&kit).await })).await;
    assert_eq!(first.status, 202);
    assert_eq!(first.json(), json!({ "second_factor": true }));
    assert!(first.cookies().starts_with("lonely_wiki_code=lwt_"));
    // Whoever only reads the email of the person ends nothing: the session and the password go on.
    assert_eq!(kit.session(&bia.cookie).await, 200);
    assert_eq!(code(&kit, &first.cookies(), "000000").await.status, 401);
    assert_eq!(code(&kit, &password(&kit).await, &totp(&bia.secret, kit.time())).await.status, 200);

    kit.later(STEP);
    let second = kit.enter(json!({ "token": forgot(&kit).await })).await;
    let inside = code(&kit, &second.cookies(), &totp(&bia.secret, kit.time())).await;
    assert_eq!(inside.status, 200);
    // Now it is the person: the password is forgotten and the other sessions end.
    let me = kit.me(&inside.cookies()).await;
    assert_eq!((&me["name"], &me["has_password"], &me["second_factor"]), (&json!("Bia Reis"), &json!(false), &json!(true)));
    assert_eq!(kit.session(&bia.cookie).await, 401);
    assert_eq!(kit.enter(json!({ "email": "bia@x.test", "password": GOOD })).await.status, 401);
    // The new password is chosen without the old one, and the factor stays on.
    let chosen = kit.ask("POST", "/api/account", &inside.cookies(), Some(json!({ "password": "another long password" }))).await;
    assert_eq!(chosen.status, 200);
    assert_eq!(kit.enter(json!({ "email": "bia@x.test", "password": "another long password" })).await.status, 202);
}

#[tokio::test]
async fn a_forgotten_password_works_once_and_takes_a_recovery_code() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    let token = forgot(&kit).await;
    let first = kit.enter(json!({ "token": token })).await;
    assert_eq!(kit.enter(json!({ "token": token })).await.status, 401);
    assert_eq!(code(&kit, &first.cookies(), &bia.codes[3]).await.status, 200);
}

// Turning the second factor off.

#[tokio::test]
async fn turning_it_off_asks_for_the_password_and_a_code() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    let off = async |body: Value| kit.ask("POST", "/api/account/second-factor/off", &bia.cookie, Some(body)).await;
    assert_eq!(off(json!({ "current": "not the password", "code": totp(&bia.secret, kit.time()) })).await.status, 403);
    let wrong = off(json!({ "current": GOOD, "code": "000000" })).await;
    assert_eq!(wrong.status, 403);
    assert!(wrong.error().contains("code is wrong"));
    assert_eq!(kit.me(&bia.cookie).await["second_factor"], json!(true));
    assert_eq!(off(json!({ "current": GOOD, "code": totp(&bia.secret, kit.time()) })).await.status, 200);
    let me = kit.me(&bia.cookie).await;
    assert_eq!((&me["second_factor"], &me["recovery_codes"]), (&json!(false), &json!(0)));
    assert!(kit.db().query("select 1 from recovery_codes", &[]).await.unwrap().is_empty());
    assert!(kit.db().query("select 1 from second_factors", &[]).await.unwrap().is_empty());
    assert_eq!(kit.enter(json!({ "email": "bia@x.test", "password": GOOD })).await.status, 200);
    let again = off(json!({ "current": GOOD, "code": "000000" })).await;
    assert_eq!((again.status, again.error().as_str()), (409, "The second factor is not on."));
}

#[tokio::test]
async fn turning_it_off_takes_a_recovery_code_for_someone_who_lost_the_phone() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    assert_eq!(
        kit.ask("POST", "/api/account/second-factor/off", &bia.cookie, Some(json!({ "current": GOOD, "code": bia.codes[9] }))).await.status,
        200
    );
    assert_eq!(kit.me(&bia.cookie).await["second_factor"], json!(false));
}

#[tokio::test]
async fn turning_it_off_ends_a_ticket_that_waited_for_a_code() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    let ticket = password(&kit).await;
    kit.ask("POST", "/api/account/second-factor/off", &bia.cookie, Some(json!({ "current": GOOD, "code": totp(&bia.secret, kit.time()) })))
        .await;
    assert_eq!(code(&kit, &ticket, &bia.codes[0]).await.status, 401);
}

async fn listed(kit: &Kit, owner: &str) -> Vec<(String, bool)> {
    let access = kit.ask("GET", "/api/access", owner, None).await.json();
    access["principals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| (one["name"].as_str().unwrap().to_owned(), one["second_factor"].as_bool().unwrap()))
        .collect()
}

fn names(list: &[(&str, bool)]) -> Vec<(String, bool)> {
    list.iter().map(|(name, on)| ((*name).to_owned(), *on)).collect()
}

#[tokio::test]
async fn turning_it_off_is_what_the_owner_does_by_resetting_the_password() {
    let kit = Kit::new().await;
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookies();
    let bia = with_factor(&kit).await;
    assert_eq!(listed(&kit, &owner).await, names(&[("owner", false), ("Bia Reis", true)]));
    let ticket = password(&kit).await;
    let renewed = kit.ask("POST", &format!("/api/access/{}/renew", bia.id), &owner, None).await.json();
    assert_eq!(renewed.as_object().unwrap().keys().collect::<Vec<_>>(), ["token"]);
    assert_eq!(listed(&kit, &owner).await, names(&[("owner", false), ("Bia Reis", false)]));
    assert_eq!(code(&kit, &ticket, &totp(&bia.secret, kit.time())).await.status, 401);
    // The new address signs in without a code, and so does the password chosen after it.
    let back = kit.enter(json!({ "token": renewed["token"] })).await;
    assert_eq!(back.status, 200);
    let me = kit.me(&back.cookies()).await;
    assert_eq!((&me["second_factor"], &me["recovery_codes"]), (&json!(false), &json!(0)));
    kit.ask("POST", "/api/account", &back.cookies(), Some(json!({ "password": GOOD }))).await;
    assert_eq!(kit.enter(json!({ "email": "bia@x.test", "password": GOOD })).await.status, 200);
    assert!(kit.db().query("select 1 from recovery_codes", &[]).await.unwrap().is_empty());
}

#[tokio::test]
async fn turning_it_off_is_what_the_server_command_does_for_the_owner() {
    let kit = Kit::new().await;
    let first = kit.enter(json!({ "token": kit.owner_token().await })).await.cookies();
    let chosen = kit.ask("POST", "/api/account", &first, Some(json!({ "email": "ana@x.test", "password": GOOD }))).await.cookies();
    let started = kit.ask("POST", "/api/account/second-factor/start", &chosen, Some(json!({ "current": GOOD }))).await.json();
    let secret = from_base32(started["secret"].as_str().unwrap()).unwrap();
    assert_eq!(
        kit.ask("POST", "/api/account/second-factor/confirm", &chosen, Some(json!({ "code": totp(&secret, kit.time()) }))).await.status,
        200
    );
    assert_eq!(kit.enter(json!({ "email": "ana@x.test", "password": GOOD })).await.status, 202);
    let fresh = kit.principals().owner_token(true).await.unwrap().unwrap();
    let back = kit.enter(json!({ "token": fresh })).await;
    assert_eq!(back.status, 200);
    let me = kit.me(&back.cookies()).await;
    assert_eq!((&me["role"], &me["has_password"], &me["second_factor"]), (&json!("owner"), &json!(false), &json!(false)));
}

// New recovery codes.

#[tokio::test]
async fn new_recovery_codes_ask_for_a_code_and_end_the_old_ones() {
    let kit = Kit::new().await;
    let bia = with_factor(&kit).await;
    let again =
        async |value: &str| kit.ask("POST", "/api/account/second-factor/recovery-codes", &bia.cookie, Some(json!({ "code": value }))).await;
    assert_eq!(again("000000").await.status, 403);
    let made = again(&totp(&bia.secret, kit.time())).await;
    assert_eq!(made.status, 200);
    let fresh: Vec<String> =
        made.json()["recovery_codes"].as_array().unwrap().iter().map(|code| code.as_str().unwrap().to_owned()).collect();
    assert_eq!(fresh.len(), 10);
    assert!(!fresh.iter().any(|one| bia.codes.contains(one)));
    let me = kit.me(&bia.cookie).await;
    assert_eq!((&me["second_factor"], &me["recovery_codes"]), (&json!(true), &json!(10)));
    assert_eq!(code(&kit, &password(&kit).await, &bia.codes[0]).await.status, 401);
    assert_eq!(code(&kit, &password(&kit).await, &fresh[0]).await.status, 200);
    // One of the codes that are left makes the next ten.
    assert_eq!(again(&fresh[1]).await.status, 200);
    assert_eq!(again(&fresh[2]).await.status, 403);
}

#[tokio::test]
async fn new_recovery_codes_are_for_someone_who_has_the_factor_on() {
    let kit = Kit::new().await;
    let bia = bia(&kit).await;
    assert_eq!(
        kit.ask("POST", "/api/account/second-factor/recovery-codes", &bia.cookie, Some(json!({ "code": "000000" }))).await.status,
        409
    );
}

// Who has the second factor.

#[tokio::test]
async fn who_has_the_second_factor_is_said_to_the_owner_and_never_the_secret() {
    let kit = Kit::new().await;
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookies();
    let bia = with_factor(&kit).await;
    person(&kit, "Leo", "leo@x.test").await;
    kit.create("bot", Kind::Agent, Role::Proposer, None).await;
    assert_eq!(listed(&kit, &owner).await, names(&[("owner", false), ("Bia Reis", true), ("Leo", false), ("bot", false)]));
    let answer = kit.ask("GET", "/api/access", &owner, None).await.text();
    assert!(!answer.contains(&base32(&bia.secret)));
    assert!(!kit.me(&bia.cookie).await.to_string().contains(&base32(&bia.secret)));
    // A secret that no code confirmed is not a factor.
    let leo = kit.enter(json!({ "email": "leo@x.test", "password": GOOD })).await.cookies();
    kit.ask("POST", "/api/account/second-factor/start", &leo, Some(json!({ "current": GOOD }))).await;
    assert_eq!(kit.me(&leo).await["second_factor"], json!(false));
    assert_eq!(listed(&kit, &owner).await[2], ("Leo".to_owned(), false));
}

#[tokio::test]
async fn who_has_the_second_factor_is_false_for_a_visitor() {
    let kit = Kit::new().await;
    kit.principals().set_public(true).await.unwrap();
    let me = kit.me("").await;
    assert_eq!((&me["visitor"], &me["second_factor"], &me["recovery_codes"]), (&json!(true), &json!(false), &json!(0)));
}
