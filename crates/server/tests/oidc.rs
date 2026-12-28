//! Sign-in with an identity provider: the four tests that the Node server had for it, and
//! what `jose` and the Node server said of the tokens, the providers and the answers of
//! `tests/node/oidc.json`.
//!
//! The provider of the four first tests is a listener on this machine: it signs in whoever
//! the test says, and checks what the wiki sends as a provider does. The other tests give the
//! module a sender that asks no network. No test reaches another machine.
//!
//! The tests ask `/api/me` who a session signs in (`kit.me`) and `/api/sign-in` why someone
//! was refused.
//!
//! `tests/node/oidc.json` was made by the Node server that this server replaced: tokens that
//! `jwtVerify` of `jose` 6.3.1 judged with the options of that server, and what its `Oidc`
//! asked a provider and said of its answers, with a `fetch` that stood for the provider. The
//! keys of the fixture were made for it and thrown away. Nothing writes the file again; a
//! change that is meant is made in the file.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;
mod network;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::rsa::KeySize;
use aws_lc_rs::signature::{self, Ed25519KeyPair, KeyPair as _, RsaKeyPair};
use axum::Router;
use axum::extract::{Request as Asked, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse as _, Response};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use kit::{Answer as Answered, BASE, Kit};
use lonely_wiki_server::config;
use lonely_wiki_server::errors::Error;
use lonely_wiki_server::fetch::{self, Answer, Failure, Keep, Redirect, Request, Sender, sender_of};
use lonely_wiki_server::oidc::{Installed, MOST_ANSWER, Oidc, verified};
use lonely_wiki_server::principals::{Kind, Role, SESSION_COOKIE};
use serde_json::{Map, Value, json};
use sha2::{Digest as _, Sha256};

fn fixture() -> Value {
    serde_json::from_str(include_str!("node/oidc.json")).unwrap()
}

fn challenge_of(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// A token: a header and some claims, with the signature that `sign` makes of them.
fn token(header: &Value, claims: &Value, sign: impl FnOnce(&[u8]) -> Vec<u8>) -> String {
    let signed = format!("{}.{}", URL_SAFE_NO_PAD.encode(header.to_string()), URL_SAFE_NO_PAD.encode(claims.to_string()));
    let mark = sign(signed.as_bytes());
    format!("{signed}.{}", URL_SAFE_NO_PAD.encode(mark))
}

/// The two numbers of a public key of RSA, the modulus and the exponent, read from its DER: a
/// sequence of two integers.
fn numbers(der: &[u8]) -> (Vec<u8>, Vec<u8>) {
    // What a piece holds, and what comes after it.
    fn piece(bytes: &[u8]) -> (&[u8], &[u8]) {
        let (length, at) = if bytes[1] < 0x80 {
            (usize::from(bytes[1]), 2)
        } else {
            let count = usize::from(bytes[1] & 0x7f);
            (bytes[2..2 + count].iter().fold(0, |length, byte| (length << 8) | usize::from(*byte)), 2 + count)
        };
        bytes[at..].split_at(length)
    }
    let whole = |number: &[u8]| number[number.iter().take_while(|byte| **byte == 0).count()..].to_vec();
    let (inside, _) = piece(der);
    let (modulus, rest) = piece(inside);
    let (exponent, _) = piece(rest);
    (whole(modulus), whole(exponent))
}

/// An answer of the provider: JSON, with a status.
fn sends(status: StatusCode, body: &Value) -> Response {
    (status, [("content-type", "application/json")], body.to_string()).into_response()
}

/// A provider that signs in whoever `claims` says, and checks what the wiki sends as one does.
struct Provider {
    issuer: OnceLock<String>,
    /// The keys that the provider publishes: the public half of the first signer.
    keys: Value,
    signer: Mutex<Arc<RsaKeyPair>>,
    claims: Mutex<Value>,
    challenge: Mutex<String>,
    nonce: Mutex<String>,
}

impl Provider {
    fn issuer(&self) -> String {
        self.issuer.get().unwrap().clone()
    }

    /// Who the provider signs in from now on.
    fn says(&self, claims: Value) {
        *self.claims.lock().unwrap() = claims;
    }

    /// The claims as they are, with one more or one changed.
    fn with(&self, name: &str, value: Value) {
        self.claims.lock().unwrap()[name] = value;
    }
}

async fn answers(State(provider): State<Arc<Provider>>, request: Asked) -> Response {
    let (parts, body) = request.into_parts();
    let issuer = provider.issuer();
    let path = parts.uri.path();
    if path == "/.well-known/openid-configuration" {
        let found = json!({
            "issuer": issuer, "authorization_endpoint": format!("{issuer}/authorize"), "token_endpoint": format!("{issuer}/token"), "jwks_uri": format!("{issuer}/keys"),
        });
        return sends(StatusCode::OK, &found);
    }
    if path == "/keys" {
        return sends(StatusCode::OK, &provider.keys);
    }
    let body = axum::body::to_bytes(body, 1024 * 1024).await.unwrap();
    let form: Vec<(String, String)> = url::form_urlencoded::parse(&body).into_owned().collect();
    let get = |name: &str| form.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str());
    let proven = challenge_of(get("code_verifier").unwrap_or_default()) == *provider.challenge.lock().unwrap();
    let known = parts.headers.get("authorization").and_then(|value| value.to_str().ok())
        == Some(format!("Basic {}", STANDARD.encode("wiki:hush")).as_str());
    if !proven || !known || get("code") != Some("good") || get("redirect_uri") != Some(format!("{BASE}/api/oidc/callback").as_str()) {
        return sends(StatusCode::BAD_REQUEST, &json!({ "error": "invalid_grant" }));
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let mut claims = Map::new();
    claims.insert("iss".to_owned(), json!(issuer));
    claims.insert("aud".to_owned(), json!("wiki"));
    claims.insert("nonce".to_owned(), json!(*provider.nonce.lock().unwrap()));
    claims.extend(provider.claims.lock().unwrap().as_object().unwrap().clone());
    claims.insert("iat".to_owned(), json!(now));
    claims.insert("exp".to_owned(), json!(now + 300));
    let signer = Arc::clone(&provider.signer.lock().unwrap());
    let id_token = token(&json!({ "alg": "RS256" }), &Value::Object(claims), |signed| {
        let mut mark = vec![0; signer.public_modulus_len()];
        signer.sign(&signature::RSA_PKCS1_SHA256, &SystemRandom::new(), signed, &mut mark).unwrap();
        mark
    });
    sends(StatusCode::OK, &json!({ "id_token": id_token }))
}

fn pair() -> Arc<RsaKeyPair> {
    Arc::new(RsaKeyPair::generate(KeySize::Rsa2048).unwrap())
}

/// A wiki and a provider on this machine.
async fn begin() -> (Kit, Arc<Provider>) {
    let signer = pair();
    let (modulus, exponent) = numbers(signer.public_key().as_ref());
    let keys = json!({ "keys": [{ "kty": "RSA", "n": URL_SAFE_NO_PAD.encode(modulus), "e": URL_SAFE_NO_PAD.encode(exponent), "alg": "RS256", "use": "sig" }] });
    let provider = Arc::new(Provider {
        issuer: OnceLock::new(),
        keys,
        signer: Mutex::new(signer),
        claims: Mutex::new(json!({ "sub": "1", "email": "eva@example.com", "email_verified": true, "name": "Eva" })),
        challenge: Mutex::new(String::new()),
        nonce: Mutex::new(String::new()),
    });
    let issuer = network::listen(Router::new().fallback(answers).with_state(Arc::clone(&provider))).await;
    provider.issuer.set(issuer).unwrap();
    (Kit::new().await, provider)
}

/// The cookies of an answer as a browser sends them back.
fn cookies(answer: &Answered) -> String {
    let pairs: Vec<String> = answer.set_cookies().iter().filter_map(|cookie| cookie.split(';').next().map(str::to_owned)).collect();
    pairs.join("; ")
}

/// How someone came back from the provider.
enum Came {
    /// Signed in: the cookie of the session, and who the wiki says it is.
    In { cookie: String, me: Value },
    /// Refused, and why.
    Refused(String),
}

impl Came {
    fn me(self) -> (String, Value) {
        match self {
            Self::In { cookie, me } => (cookie, me),
            Self::Refused(reason) => panic!("{reason}"),
        }
    }

    fn refused(self) -> String {
        match self {
            Self::In { me, .. } => panic!("signed in as {me}"),
            Self::Refused(reason) => reason,
        }
    }
}

/// Go to the provider and come back, as a browser does. Gives who the wiki says it is, or why
/// not.
async fn sign_in_with(
    kit: &Kit,
    provider: &Provider,
    options: impl FnOnce(&mut config::Oidc),
    alter: impl FnOnce(&mut Vec<(String, String)>),
) -> Came {
    let mut installed = config::Oidc {
        issuer: provider.issuer(),
        client_id: "wiki".to_owned(),
        client_secret: Some("hush".to_owned()),
        role: None,
        trust_email: false,
        wiki: BASE.to_owned(),
    };
    options(&mut installed);
    kit.state.put(Installed::with(Oidc::new(installed, fetch::sender())));
    let start = kit.send("GET", "/api/oidc/start", &[], None).await;
    assert_eq!(start.status, 302, "{}", start.text());
    let address = url::Url::parse(start.header("location")).unwrap();
    let sent = |name: &str| address.query_pairs().find(|(key, _)| key == name).map(|(_, value)| value.into_owned()).unwrap();
    *provider.challenge.lock().unwrap() = sent("code_challenge");
    *provider.nonce.lock().unwrap() = sent("nonce");
    let mut back = vec![("code".to_owned(), "good".to_owned()), ("state".to_owned(), sent("state"))];
    alter(&mut back);
    let back = format!("/api/oidc/callback?{}", url::form_urlencoded::Serializer::new(String::new()).extend_pairs(&back).finish());
    let response = kit.send("GET", &back, &[("cookie", cookies(&start).as_str())], None).await;
    assert_eq!(response.status, 302, "{}", response.text());
    let cookie = |name: &str| cookies(&response).split("; ").find(|cookie| cookie.starts_with(&format!("{name}="))).map(str::to_owned);
    if response.header("location") != "/" {
        assert_eq!(response.header("location"), "/sign-in");
        assert!(cookie("lonely_wiki_refused").is_some());
        let told = kit.send("GET", "/api/sign-in", &[("cookie", cookies(&response).as_str())], None).await;
        assert_eq!(told.status, 200, "{}", told.text());
        return Came::Refused(told.json()["refused"].as_str().unwrap().to_owned());
    }
    let cookie = cookie(SESSION_COOKIE).unwrap();
    let me = kit.me(&cookie).await;
    Came::In { cookie, me }
}

async fn sign_in(kit: &Kit, provider: &Provider) -> Came {
    sign_in_with(kit, provider, |_| {}, |_| {}).await
}

#[tokio::test]
async fn finds_a_person_by_the_email_the_owner_gave_and_then_by_the_identity() {
    let (kit, provider) = begin().await;
    assert!(sign_in(&kit, &provider).await.refused().contains("eva@example.com has no access"));
    let (principal, _) = kit.create("Eva L", Kind::Person, Role::Editor, Some("Eva@Example.com")).await;
    let (_, me) = sign_in(&kit, &provider).await.me();
    assert_eq!((&me["name"], &me["role"], &me["id"]), (&json!("Eva L"), &json!("editor"), &json!(principal.id)));
    provider.with("email", json!("new@example.com"));
    let (_, me) = sign_in(&kit, &provider).await.me();
    assert_eq!(me["id"], json!(principal.id));
    // The old email now belongs to another identity, which gets nothing from it.
    provider.says(json!({ "sub": "2", "email": "eva@example.com", "email_verified": true }));
    assert!(sign_in(&kit, &provider).await.refused().contains("has no access"));
}

#[tokio::test]
async fn ends_a_session_on_signing_out_and_for_a_revoked_access_which_a_role_for_everyone_does_not_bring_back() {
    let (kit, provider) = begin().await;
    let reader = |options: &mut config::Oidc| options.role = Some(Role::Reader);
    let (cookie, me) = sign_in_with(&kit, &provider, reader, |_| {}).await.me();
    assert_eq!((&me["name"], &me["role"]), (&json!("Eva"), &json!("reader")));
    assert_eq!(kit.session(&cookie).await, 200);
    kit.ask("DELETE", "/api/session", &cookie, None).await;
    assert_eq!(kit.session(&cookie).await, 401);
    let (again, me) = sign_in_with(&kit, &provider, reader, |_| {}).await.me();
    kit.principals().revoke(i32::try_from(me["id"].as_i64().unwrap()).unwrap()).await.unwrap();
    assert_eq!(kit.session(&again).await, 401);
    assert!(sign_in_with(&kit, &provider, reader, |_| {}).await.refused().contains("has no access"));
    kit.create("Eva again", Kind::Person, Role::Reader, Some("eva@example.com")).await;
    let (_, me) = sign_in(&kit, &provider).await.me();
    assert_eq!(me["name"], json!("Eva again"));
}

#[tokio::test]
async fn trusts_an_email_only_when_the_provider_confirms_it_or_the_owner_says_so() {
    let (kit, provider) = begin().await;
    let trusting = |options: &mut config::Oidc| options.trust_email = true;
    kit.create("Eva L", Kind::Person, Role::Editor, Some("eva@example.com")).await;
    provider.says(json!({ "sub": "1", "email": "eva@example.com", "email_verified": false }));
    assert!(sign_in(&kit, &provider).await.refused().contains("provider confirms your email"));
    assert!(sign_in_with(&kit, &provider, trusting, |_| {}).await.refused().contains("has no access"));
    provider.says(json!({ "sub": "1", "email": "eva@example.com" }));
    assert!(
        sign_in_with(&kit, &provider, |options| options.role = Some(Role::Reader), |_| {}).await.refused().contains("provider confirms")
    );
    let (_, me) = sign_in_with(&kit, &provider, trusting, |_| {}).await.me();
    assert_eq!(me["name"], json!("Eva L"));
}

#[tokio::test]
async fn refuses_an_answer_that_is_not_for_this_sign_in_this_wiki_or_this_provider() {
    let (kit, provider) = begin().await;
    kit.create("Eva L", Kind::Person, Role::Editor, Some("eva@example.com")).await;
    let good = provider.claims.lock().unwrap().clone();
    let another = |back: &mut Vec<(String, String)>| back[1].1 = "x".to_owned();
    assert!(sign_in_with(&kit, &provider, |_| {}, another).await.refused().contains("another browser"));
    provider.says(good.clone());
    let denied = |back: &mut Vec<(String, String)>| {
        back.retain(|(name, _)| name != "code");
        back.push(("error".to_owned(), "access_denied".to_owned()));
    };
    assert!(sign_in_with(&kit, &provider, |_| {}, denied).await.refused().contains("access_denied"));
    provider.says(good.clone());
    provider.with("nonce", json!("another"));
    assert!(sign_in(&kit, &provider).await.refused().contains("another sign-in"));
    for (name, wrong) in [("aud", "other"), ("iss", "http://elsewhere")] {
        provider.says(good.clone());
        provider.with(name, json!(wrong));
        assert!(sign_in(&kit, &provider).await.refused().contains("log of the wiki"), "{name}");
    }
    provider.says(good.clone());
    *provider.signer.lock().unwrap() = pair();
    assert!(sign_in(&kit, &provider).await.refused().contains("log of the wiki"));
    provider.says(good);
    assert!(
        sign_in_with(&kit, &provider, |options| options.client_secret = Some("wrong".to_owned()), |_| {})
            .await
            .refused()
            .contains("log of the wiki")
    );
}

/// Whether two values of JSON are the same for JavaScript, where 1 and 1.0 are one number.
fn same(one: &Value, other: &Value) -> bool {
    match (one, other) {
        (Value::Number(one), Value::Number(other)) => one.as_f64() == other.as_f64(),
        (Value::Array(one), Value::Array(other)) => one.len() == other.len() && one.iter().zip(other).all(|(one, other)| same(one, other)),
        (Value::Object(one), Value::Object(other)) => {
            one.len() == other.len() && one.iter().all(|(name, one)| other.get(name).is_some_and(|other| same(one, other)))
        }
        _ => one == other,
    }
}

#[test]
fn believes_the_tokens_that_jose_believes_and_no_other() {
    let fixture = fixture();
    let (now, issuer, audience) =
        (fixture["now"].as_i64().unwrap(), fixture["issuer"].as_str().unwrap(), fixture["audience"].as_str().unwrap());
    let cases = fixture["cases"].as_array().unwrap();
    let mut believed = 0;
    let mut wrong = Vec::new();
    for case in cases {
        let keys = &fixture["sets"][case["set"].as_str().unwrap()];
        let said = verified(case["token"].as_str().unwrap(), keys, issuer, audience, now);
        match (&said, case["result"].get("payload")) {
            (Ok(claims), Some(payload)) if same(&Value::Object(claims.clone()), payload) => believed += 1,
            // "No key fits" is what makes the wiki ask for the keys again, so it is said of the
            // same tokens. The other reasons only go to the log.
            (Err(reason), None)
                if (reason == "no applicable key found in the JSON Web Key Set")
                    == (case["result"]["refused"] == "ERR_JWKS_NO_MATCHING_KEY") => {}
            _ => wrong.push(format!("{}: jose says {}, and here {said:?}", case["name"], case["result"])),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // The fixture has tokens of both kinds, so this test cannot pass by refusing or by
    // believing everything.
    assert_eq!(cases.len(), 164);
    assert!(believed > 40 && cases.len() - believed > 80, "{believed} believed of {}", cases.len());
}

/// The headers of a request, by name.
fn headers(request: &Request) -> BTreeMap<String, String> {
    request.headers.iter().cloned().collect()
}

fn redirect(request: &Request) -> &'static str {
    match request.redirect {
        Redirect::Follow => "follow",
        Redirect::Refuse => "error",
        Redirect::Leave => "manual",
    }
}

/// A sender that keeps what it is asked and answers with what `answer` says.
fn keeping(asked: &Arc<Mutex<Vec<Request>>>, answer: impl Fn(&Request) -> Result<Answer, Failure> + Send + Sync + 'static) -> Sender {
    let asked = Arc::clone(asked);
    sender_of(move |request: Request| {
        let answer = answer(&request);
        asked.lock().unwrap().push(request);
        async move { answer }
    })
}

fn options(given: &Value) -> config::Oidc {
    config::Oidc {
        issuer: given["issuer"].as_str().unwrap().to_owned(),
        client_id: given["clientId"].as_str().unwrap().to_owned(),
        client_secret: given["clientSecret"].as_str().map(str::to_owned),
        role: None,
        trust_email: false,
        wiki: "https://wiki.test".to_owned(),
    }
}

#[tokio::test]
async fn sends_the_browser_and_asks_for_a_code_as_the_node_server_does() {
    let kit = Kit::new().await;
    let fixture = fixture();
    let (starts, exchanges) = (fixture["starts"].as_array().unwrap(), fixture["exchanges"].as_array().unwrap());
    assert_eq!((starts.len(), exchanges.len()), (11, 11));
    for (start, exchange) in starts.iter().zip(exchanges) {
        let name = start["name"].as_str().unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let discovery = start["discovery"].to_string();
        let oidc = Oidc::new(
            options(&start["options"]),
            keeping(&asked, move |request| {
                Ok(if request.url.ends_with("/.well-known/openid-configuration") {
                    Answer::new(200, discovery.clone())
                } else {
                    Answer::new(400, "{}")
                })
            }),
        );

        let (address, kept) = oidc.start().await.unwrap();
        let parts: Vec<&str> = kept.split('.').collect();
        let [state, nonce, verifier] = parts[..] else { panic!("{name}: three parts are kept") };
        for part in &parts {
            assert!(part.len() == 43 && part.chars().all(|one| one.is_ascii_alphanumeric() || one == '-' || one == '_'), "{name}");
        }
        let address = address.replace(state, "STATE").replace(nonce, "NONCE").replace(&challenge_of(verifier), "CHALLENGE");
        assert_eq!(address, start["address"].as_str().unwrap(), "{name}");
        {
            let asked = asked.lock().unwrap();
            let node = &start["asked"];
            assert_eq!((asked.len(), node.as_array().unwrap().len()), (1, 1), "{name}");
            assert_eq!(
                (asked[0].url.as_str(), asked[0].method.as_str(), redirect(&asked[0])),
                (node[0]["url"].as_str().unwrap(), "GET", "follow"),
                "{name}"
            );
            assert_eq!(
                (node[0]["method"].as_str(), node[0]["redirect"].as_str(), &node[0]["headers"], &node[0]["body"]),
                (Some("GET"), Some("follow"), &json!({}), &Value::Null)
            );
            assert!(asked[0].headers.is_empty() && asked[0].body.is_none(), "{name}");
            assert_eq!((asked[0].wait, asked[0].keep), (Some(Duration::from_secs(15)), Keep::AtMost(MOST_ANSWER)), "{name}");
        }

        // The code: the provider is not asked again who it is.
        asked.lock().unwrap().clear();
        let back = [("state".to_owned(), state.to_owned()), ("code".to_owned(), "a code/with+letters".to_owned())];
        let refused = oidc.finish(kit.principals(), &back, &format!("{state}.{nonce}.a-verifier")).await.unwrap_err();
        assert_eq!(refused.to_string(), exchange["refused"].as_str().unwrap(), "{name}");
        let asked = asked.lock().unwrap();
        let node = &exchange["asked"];
        assert_eq!((asked.len(), node.as_array().unwrap().len()), (1, 1), "{name}");
        assert_eq!(
            (asked[0].url.as_str(), asked[0].method.as_str(), redirect(&asked[0])),
            (node[0]["url"].as_str().unwrap(), node[0]["method"].as_str().unwrap(), node[0]["redirect"].as_str().unwrap()),
            "{name}"
        );
        assert_eq!(std::str::from_utf8(asked[0].body.as_deref().unwrap()).unwrap(), node[0]["body"].as_str().unwrap(), "{name}");
        // Node writes the type of a form by itself: here the module names it.
        let mut sent = headers(&asked[0]);
        assert_eq!(
            (node[0]["form"].as_bool(), sent.remove("content-type").as_deref()),
            (Some(true), Some("application/x-www-form-urlencoded;charset=UTF-8")),
            "{name}"
        );
        let node: BTreeMap<String, String> = node[0]["headers"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, value)| (name.clone(), value.as_str().unwrap().to_owned()))
            .collect();
        assert_eq!(sent, node, "{name}");
        assert_eq!((asked[0].wait, asked[0].keep), (Some(Duration::from_secs(15)), Keep::AtMost(MOST_ANSWER)), "{name}");
    }
}

#[tokio::test]
async fn says_of_a_provider_and_of_its_answer_to_a_code_what_the_node_server_says() {
    let kit = Kit::new().await;
    let fixture = fixture();
    let discoveries = fixture["discoveries"].as_array().unwrap();
    assert_eq!(discoveries.len(), 17);
    for case in discoveries {
        let name = case["name"].as_str().unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (status, body) = (u16::try_from(case["status"].as_u64().unwrap()).unwrap(), case["body"].as_str().unwrap().to_owned());
        let installed = config::Oidc {
            issuer: "https://id.test/".to_owned(),
            client_id: "wiki".to_owned(),
            client_secret: None,
            role: None,
            trust_email: false,
            wiki: "https://wiki.test".to_owned(),
        };
        let oidc = Oidc::new(installed, keeping(&asked, move |_| Ok(Answer::new(status, body.clone()))));
        let refused = oidc.start().await.unwrap_err();
        if case["words"] == json!(true) {
            assert_eq!((refused.status(), refused.to_string().as_str()), (500, case["refused"].as_str().unwrap()), "{name}");
        } else {
            // A SyntaxError in Node, which the Node server answered as a request that is not JSON.
            assert!(matches!(refused, Error::NotJson) && refused.status() == 400, "{name}");
        }
        // A provider that was not understood is asked again at the next sign-in. One that was
        // is not, even when the address that it gives to sign in is none.
        oidc.start().await.unwrap_err();
        assert_eq!(asked.lock().unwrap().len(), if name.contains("address to sign in") { 1 } else { 2 }, "{name}");
    }

    let codes = fixture["codes"].as_array().unwrap();
    assert_eq!(codes.len(), 27);
    for case in codes {
        let name = case["name"].as_str().unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (status, body) = (u16::try_from(case["status"].as_u64().unwrap()).unwrap(), case["body"].as_str().unwrap().to_owned());
        let discovery = case["discovery"].to_string();
        let installed = config::Oidc {
            issuer: "https://id.test".to_owned(),
            client_id: "wiki".to_owned(),
            client_secret: Some("hush".to_owned()),
            role: None,
            trust_email: false,
            wiki: "https://wiki.test".to_owned(),
        };
        let oidc = Oidc::new(
            installed,
            keeping(&asked, move |request| {
                Ok(if request.url.ends_with("/.well-known/openid-configuration") {
                    Answer::new(200, discovery.clone())
                } else {
                    Answer::new(status, body.clone())
                })
            }),
        );
        let back = [("state".to_owned(), "s".to_owned()), ("code".to_owned(), "c".to_owned())];
        let refused = oidc.finish(kit.principals(), &back, "s.n.v").await.unwrap_err().to_string();
        assert_eq!(refused, case["refused"].as_str().unwrap(), "{name}");
        let asked = asked.lock().unwrap();
        let node = case["asked"].as_array().unwrap();
        assert_eq!(asked.len() - 1, node.len(), "{name}");
        for (here, node) in asked.iter().skip(1).zip(node) {
            assert_eq!(here.url, node["url"].as_str().unwrap(), "{name}");
            assert_eq!(here.header_of("authorization"), node["authorization"].as_str(), "{name}");
            assert_eq!(std::str::from_utf8(here.body.as_deref().unwrap()).unwrap(), node["body"].as_str().unwrap(), "{name}");
        }
        // Neither the secret of the client nor the code is in what goes to the log.
        assert!(!refused.contains("hush") && !refused.contains("d2lraTpodXNo"), "{name}");
    }
}

/// A provider that asks no network, with a clock that the test moves: its description, its
/// keys, which change, and a token for whoever brings a code.
struct World {
    now: Arc<AtomicI64>,
    described: AtomicUsize,
    keys_asked: AtomicUsize,
    /// What the address of the keys answers.
    keys: Mutex<(u16, String)>,
    signer: Mutex<(Arc<Ed25519KeyPair>, String)>,
    /// What the provider gives for a code in the place of a token that it signs, when a test
    /// says so.
    given: Mutex<Option<String>>,
    last: Mutex<Option<Request>>,
}

impl World {
    /// A new key with a name, which signs from now on. Gives the set that publishes it.
    fn rotate(&self, kid: &str) -> String {
        let pair = Arc::new(Ed25519KeyPair::generate().unwrap());
        let set =
            json!({ "keys": [{ "kty": "OKP", "crv": "Ed25519", "kid": kid, "x": URL_SAFE_NO_PAD.encode(pair.public_key().as_ref()) }] })
                .to_string();
        *self.signer.lock().unwrap() = (pair, kid.to_owned());
        set
    }

    fn publish(&self, status: u16, body: impl Into<String>) {
        *self.keys.lock().unwrap() = (status, body.into());
    }

    fn later(&self, milliseconds: i64) {
        self.now.fetch_add(milliseconds, Ordering::SeqCst);
    }

    fn answer(&self, request: &Request) -> Answer {
        match request.url.as_str() {
            "https://id.test/.well-known/openid-configuration" => {
                self.described.fetch_add(1, Ordering::SeqCst);
                Answer::new(
                    200,
                    json!({ "issuer": "https://id.test", "authorization_endpoint": "https://id.test/authorize", "token_endpoint": "https://id.test/token", "jwks_uri": "https://id.test/keys" })
                        .to_string(),
                )
            }
            "https://id.test/keys" => {
                self.keys_asked.fetch_add(1, Ordering::SeqCst);
                *self.last.lock().unwrap() = Some(request.clone());
                let (status, body) = self.keys.lock().unwrap().clone();
                Answer::new(status, body)
            }
            "https://id.test/token" => {
                let now = self.now.load(Ordering::SeqCst) / 1000;
                let (pair, kid) = self.signer.lock().unwrap().clone();
                let claims = json!({ "iss": "https://id.test", "aud": "wiki", "sub": "1", "nonce": "n", "iat": now, "exp": now + 300, "email": "eva@example.com", "email_verified": true });
                let signed = token(&json!({ "alg": "EdDSA", "kid": kid }), &claims, |signed| pair.sign(signed).as_ref().to_vec());
                let id_token = self.given.lock().unwrap().clone().unwrap_or(signed);
                Answer::new(200, json!({ "id_token": id_token }).to_string())
            }
            other => panic!("nothing is at {other}"),
        }
    }
}

#[tokio::test]
async fn keeps_the_keys_of_the_provider_ten_minutes_and_asks_again_when_no_key_fits_a_token() {
    let kit = Kit::new().await;
    let world = Arc::new(World {
        now: Arc::new(AtomicI64::new(1_798_115_696_789)),
        described: AtomicUsize::new(0),
        keys_asked: AtomicUsize::new(0),
        keys: Mutex::new((200, String::new())),
        signer: Mutex::new((Arc::new(Ed25519KeyPair::generate().unwrap()), String::new())),
        given: Mutex::new(None),
        last: Mutex::new(None),
    });
    let first = world.rotate("a");
    world.publish(200, first.clone());
    let installed = config::Oidc {
        issuer: "https://id.test".to_owned(),
        client_id: "wiki".to_owned(),
        client_secret: None,
        role: Some(Role::Reader),
        trust_email: false,
        wiki: BASE.to_owned(),
    };
    let (asked, clock) = (Arc::clone(&world), Arc::clone(&world.now));
    let oidc = Oidc::new(
        installed,
        sender_of(move |request: Request| {
            let answer = asked.answer(&request);
            async move { Ok(answer) }
        }),
    )
    .with_clock(Arc::new(move || clock.load(Ordering::SeqCst)));
    let back = [("state".to_owned(), "s".to_owned()), ("code".to_owned(), "c".to_owned())];
    let come = || async { oidc.finish(kit.principals(), &back, "s.n.v").await.map_err(|refused| refused.to_string()) };
    let keys_asked = || world.keys_asked.load(Ordering::SeqCst);

    // The keys are asked when a token first needs them, as jose asks them: not for a text that
    // is not a token, and then for a token whatever its algorithm.
    for (given, reason) in [
        ("abc", "Invalid Compact JWS"),
        ("a.b.c", "JWS Protected Header is invalid"),
        ("e30.e30.", "JWS \"alg\" (Algorithm) Header Parameter missing or invalid"),
    ] {
        *world.given.lock().unwrap() = Some(given.to_owned());
        assert_eq!(come().await.unwrap_err(), reason);
        assert_eq!(keys_asked(), 0, "{given}");
    }
    *world.given.lock().unwrap() = Some(format!("{}.e30.", URL_SAFE_NO_PAD.encode(r#"{"alg":"none"}"#)));
    assert_eq!(come().await.unwrap_err(), "Unsupported \"alg\" value for a JSON Web Key Set");
    assert_eq!(keys_asked(), 1);
    *world.given.lock().unwrap() = None;
    let session = come().await.unwrap();
    assert_eq!(kit.principals().by_token(&session).await.unwrap().unwrap().role, Role::Reader);
    assert_eq!(keys_asked(), 1);
    {
        let last = world.last.lock().unwrap();
        let request = last.as_ref().unwrap();
        assert_eq!((request.method.as_str(), redirect(request), request.wait), ("GET", "manual", Some(Duration::from_secs(5))));
        assert_eq!(headers(request), BTreeMap::from([("accept".to_owned(), "application/json, application/jwk-set+json".to_owned())]));
        assert_eq!((request.keep, request.body.is_none()), (Keep::AtMost(MOST_ANSWER), true));
    }

    // They are kept ten minutes, and the description of the provider for ever.
    world.later(599_999);
    come().await.unwrap();
    assert_eq!(keys_asked(), 1);
    world.later(1);
    come().await.unwrap();
    assert_eq!((keys_asked(), world.described.load(Ordering::SeqCst)), (2, 1));

    // The provider changes its key. A token of the new key finds no key in what was read, and
    // the keys are not asked again in the thirty seconds after they were read.
    let second = world.rotate("b");
    world.publish(200, second.clone());
    world.later(29_999);
    assert_eq!(come().await.unwrap_err(), "no applicable key found in the JSON Web Key Set");
    assert_eq!(keys_asked(), 2);
    world.later(1);
    come().await.unwrap();
    assert_eq!(keys_asked(), 3);

    // A key that the provider does not publish: the keys are asked once more, and no more.
    world.rotate("c");
    world.later(30_000);
    assert_eq!(come().await.unwrap_err(), "no applicable key found in the JSON Web Key Set");
    assert_eq!(keys_asked(), 4);
    assert_eq!(come().await.unwrap_err(), "no applicable key found in the JSON Web Key Set");
    assert_eq!(keys_asked(), 4);

    // A key of the same name that is another key: the signature is not the one of the token.
    let third = world.rotate("c");
    world.rotate("c");
    world.publish(200, third);
    world.later(30_000);
    assert_eq!(come().await.unwrap_err(), "signature verification failed");
    assert_eq!(keys_asked(), 5);

    // What is not a set of keys is refused, and what was read before is not believed again
    // once it is old.
    let fourth = world.rotate("d");
    for (status, body, reason) in [
        (302, fourth.as_str(), "Expected 200 OK from the JSON Web Key Set HTTP response"),
        (500, fourth.as_str(), "Expected 200 OK from the JSON Web Key Set HTTP response"),
        (201, fourth.as_str(), "Expected 200 OK from the JSON Web Key Set HTTP response"),
        (200, "<html>", "Failed to parse the JSON Web Key Set HTTP response as JSON"),
        (200, "{\"keys\":5}", "JSON Web Key Set malformed"),
        (200, "{\"keys\":[1]}", "JSON Web Key Set malformed"),
        (200, "[]", "JSON Web Key Set malformed"),
    ] {
        world.publish(status, body);
        world.later(600_000);
        let before = keys_asked();
        assert_eq!(come().await.unwrap_err(), reason, "{status} {body}");
        assert_eq!(keys_asked(), before + 1, "{status} {body}");
    }
    world.publish(200, fourth);
    come().await.unwrap();

    assert_eq!(world.described.load(Ordering::SeqCst), 1);
}

fn installation(settings: &[(&str, &str)]) -> config::Config {
    config::Config::read(|name| settings.iter().find(|pair| pair.0 == name).map(|pair| pair.1.to_owned()))
}

#[tokio::test]
async fn only_hodor_requests_the_confirmed_email_in_the_id_token() {
    let (_server, provider) = begin().await;
    for name in ["hodor", "saml2", "ldap", "keycloak"] {
        let kit = Kit::with(|config| {
            let issuer = provider.issuer();
            let settings = installation(&[
                ("IAM_PROVIDER", name),
                ("HODOR_ISSUER", &issuer),
                ("HODOR_DOMAIN_HINT", "Example.ORG"),
                ("HODOR_CLIENT_ID", "wiki-client"),
                ("KEYCLOAK_ISSUER", &issuer),
            ]);
            config.iam = settings.iam;
            config.oidc = settings.oidc;
        })
        .await;
        let start = kit.send("GET", "/api/oidc/start", &[], None).await;
        assert_eq!(start.status, 302, "{}", start.text());
        let address = url::Url::parse(start.header("location")).unwrap();
        let claims =
            address.query_pairs().find(|(key, _)| key == "claims").map(|(_, value)| serde_json::from_str::<Value>(&value).unwrap());
        let hint = address.query_pairs().find(|(key, _)| key == "domain_hint").map(|(_, value)| value.into_owned());
        assert_eq!(hint.as_deref(), (name != "keycloak").then_some("example.org"));
        let expected = (name != "keycloak").then(|| json!({"id_token":{"email":null,"email_verified":null,"name":null}}));
        assert_eq!(claims, expected);
    }
}

#[test]
fn hodor_is_the_default_and_explicit_providers_do_not_mix_secrets() {
    let hodor = installation(&[("HODOR_URL", "https://id.example.com/"), ("HODOR_TENANT", "acme"), ("HODOR_CLIENT_SECRET", "hide-this")]);
    assert_eq!(hodor.iam.label(), Some("Hodor"));
    assert!(!format!("{hodor:?}").contains("hide-this"));
    let options = hodor.oidc.unwrap();
    assert_eq!(options.issuer, "https://id.example.com/t/acme");
    assert_eq!(options.client_id, "lonely-wiki");
    let other = installation(&[
        ("IAM_PROVIDER", "keycloak"),
        ("KEYCLOAK_URL", "https://sso.example.com"),
        ("KEYCLOAK_REALM", "sales"),
        ("HODOR_CLIENT_SECRET", "hide-this"),
    ]);
    let options = other.oidc.unwrap();
    assert_eq!(options.issuer, "https://sso.example.com/realms/sales");
    assert_eq!(options.client_secret, None);
    assert!(installation(&[("IAM_PROVIDER", "invalid")]).iam.validate().is_err());
    assert!(installation(&[("IAM_PROVIDER", "firebase")]).iam.validate().is_err());
    assert!(installation(&[("HODOR_URL", "http://public.example.com"), ("HODOR_TENANT", "a")]).iam.validate().is_err());
    assert!(installation(&[("IAM_PROVIDER", "local"), ("HODOR_ISSUER", "https://id.example.com/t/sales")]).oidc.is_none());
}

fn rsa_token(signer: &RsaKeyPair, claims: &Value) -> String {
    token(&json!({"alg":"RS256","kid":"test"}), claims, |signed| {
        let mut mark = vec![0; signer.public_modulus_len()];
        signer.sign(&signature::RSA_PKCS1_SHA256, &SystemRandom::new(), signed, &mut mark).unwrap();
        mark
    })
}

#[tokio::test]
async fn firebase_verifies_the_project_before_binding_and_external_access_only_reaches_the_requested_scope() {
    let kit = Kit::with(|config| {
        let settings = installation(&[
            ("IAM_PROVIDER", "firebase"),
            ("FIREBASE_PROJECT_ID", "wiki-test"),
            ("IAM_REQUIRED_CLAIM", "/groups"),
            ("IAM_REQUIRED_VALUE", "members"),
            ("IAM_API_ISSUER", "https://api-id.test"),
            ("IAM_API_AUDIENCE", "wiki-api"),
            ("IAM_API_JWKS_URI", "https://api-id.test/keys"),
            ("IAM_API_SUBJECT_CLAIM", "/uid"),
        ]);
        config.iam = settings.iam;
        config.oidc = settings.oidc;
    })
    .await;
    let signer = pair();
    let (n, e) = numbers(signer.public_key().as_ref());
    let keys = json!({"keys":[{"kty":"RSA","kid":"test","alg":"RS256","n":URL_SAFE_NO_PAD.encode(n),"e":URL_SAFE_NO_PAD.encode(e)}]});
    kit.state.put(fetch::Fetch::new(sender_of(move |request| {
        let answer = keys.clone();
        async move {
            assert!(
                request.url == "https://www.googleapis.com/service_accounts/v1/jwk/securetoken@system.gserviceaccount.com"
                    || request.url == "https://api-id.test/keys"
            );
            Ok(Answer::new(200, answer.to_string()))
        }
    })));
    let (person, _) = kit.create("Lia", Kind::Person, Role::Editor, Some("lia@example.com")).await;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let mut claims = json!({"iss":"https://securetoken.google.com/wiki-test","aud":"other","sub":"uid-1","email":"lia@example.com","email_verified":true,
        "iat":now,"exp":now+300,"auth_time":now});
    let enter = |claims: &Value| kit.ask("POST", "/api/session/firebase", "", Some(json!({"id_token":rsa_token(&signer,claims)})));
    assert_eq!(enter(&claims).await.status, 401);
    claims["aud"] = json!("wiki-test");
    assert_eq!(enter(&claims).await.status, 403);
    claims["groups"] = json!(["members"]);
    let signed = enter(&claims).await;
    assert_eq!(signed.status, 200, "{}", signed.text());
    assert_eq!(kit.me(&signed.cookie()).await["id"], person.id);
    claims["auth_time"] = json!(now + 300);
    assert_eq!(enter(&claims).await.status, 401);
    let mut api = json!({"iss":"https://api-id.test","aud":"wiki-api","sub":"external","uid":"uid-1","scope":"wiki.read-extra","iat":now,"exp":now+300});
    assert_eq!(kit.bearer(&rsa_token(&signer, &api), "/api/documents", None).await.status, 403);
    api["scope"] = json!("wiki.read");
    let read = rsa_token(&signer, &api);
    assert_eq!(kit.bearer(&read, "/api/documents", None).await.status, 200);
    assert_eq!(kit.bearer(&read, "/api/changes", Some(json!({}))).await.status, 403);
    assert_eq!(kit.bearer(&read, "/api/account", Some(json!({}))).await.status, 403);
    api["uid"] = json!("missing");
    assert_eq!(kit.bearer(&rsa_token(&signer, &api), "/api/documents", None).await.status, 403);
}

#[tokio::test]
async fn firebase_password_uses_only_the_configured_service_and_checks_its_response() {
    let kit = Kit::with(|config| {
        let settings =
            installation(&[("IAM_PROVIDER", "firebase"), ("FIREBASE_PROJECT_ID", "wiki-test"), ("FIREBASE_API_KEY", "private-test-key")]);
        assert!(!format!("{settings:?}").contains("private-test-key"));
        config.iam = settings.iam;
        config.oidc = settings.oidc;
    })
    .await;
    let signer = pair();
    let (n, e) = numbers(signer.public_key().as_ref());
    let keys = json!({"keys":[{"kty":"RSA","kid":"test","alg":"RS256","n":URL_SAFE_NO_PAD.encode(n),"e":URL_SAFE_NO_PAD.encode(e)}]});
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let jwt = rsa_token(
        &signer,
        &json!({"iss":"https://securetoken.google.com/wiki-test","aud":"wiki-test","sub":"u2","email":"member@example.com","email_verified":true,
        "iat":now,"exp":now+300,"auth_time":now}),
    );
    kit.state.put(fetch::Fetch::new(sender_of(move |request| {
        let answer = if request.url.starts_with("https://identitytoolkit.googleapis.com/") {
            assert_eq!(request.url, "https://identitytoolkit.googleapis.com/v1/accounts:signInWithPassword?key=private-test-key");
            let sent: Value = serde_json::from_slice(&request.body.unwrap()).unwrap();
            assert_eq!(sent["email"], "member@example.com");
            if sent["password"] == "correct" {
                Answer::new(200, json!({"idToken":jwt}).to_string())
            } else {
                Answer::new(400, "do not expose private-test-key")
            }
        } else {
            assert!(request.url.starts_with("https://www.googleapis.com/service_accounts/"));
            Answer::new(200, keys.to_string())
        };
        async move { Ok(answer) }
    })));
    let info = kit.ask("GET", "/api/sign-in", "", None).await;
    assert_eq!(info.json()["firebase_password"], true);
    assert!(!info.text().contains("private-test-key"));
    kit.create("Member", Kind::Person, Role::Reader, Some("member@example.com")).await;
    let login =
        |password: &str| kit.ask("POST", "/api/session/firebase", "", Some(json!({"email":"member@example.com","password":password})));
    let rejected = login("wrong").await;
    assert_eq!(rejected.status, 401);
    assert!(!rejected.text().contains("private-test-key"));
    assert_eq!(kit.me(&login("correct").await.cookie()).await["role"], "reader");
}

#[test]
fn federation_requires_an_application_and_keeps_email_verification() {
    for (name, label) in [("saml2", "SAML 2.0"), ("ldap", "LDAP")] {
        let profile = ("IAM_PROVIDER", name);
        let issuer = ("HODOR_ISSUER", "https://id.example.org/t/staff");
        let client = ("HODOR_CLIENT_ID", "wiki-staff");
        let config = installation(&[profile, issuer, client, ("OIDC_TRUST_EMAIL", "1")]);
        assert_eq!(config.iam.label(), Some(label));
        assert!(!config.oidc.unwrap().trust_email);
        assert!(installation(&[profile, issuer]).iam.validate().is_err());
        assert!(installation(&[profile, client]).iam.validate().is_err());
        for hint in ["a@example.org", "example.org&prompt=none", "bad..example", "-a.org"] {
            assert!(installation(&[profile, issuer, client, ("HODOR_DOMAIN_HINT", hint)]).iam.validate().is_err());
        }
    }
}
