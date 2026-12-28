//! Browser sign-in exchanges a Firebase ID token once. OAuth access tokens stay
//! request-local, never provision an account and never become session cookies.
use super::{MOST_ANSWER, Oidc, Provider, open, text};
use crate::auth::{add_cookie, session_cookie};
use crate::errors::{Error, Result};
use crate::fetch::{self, Keep, Redirect, Request};
use crate::input::{Input, object, string, union};
use crate::principals::Principal;
use crate::state::{AppState, Part};
use axum::extract::State;
use axum::http::{HeaderMap, Method};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

const FIREBASE_KEYS: &str = "https://www.googleapis.com/service_accounts/v1/jwk/securetoken@system.gserviceaccount.com";

impl Oidc {
    // A static issuer without a discovery endpoint, such as Firebase.
    fn published(&self, keys: String) {
        let provider = Provider {
            issuer: self.options.issuer.clone(),
            authorization_endpoint: None,
            token_endpoint: None,
            methods: None,
            keys,
            read: tokio::sync::Mutex::new(None),
        };
        *self.found.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::new(provider));
    }
}

#[derive(Debug)]
struct External {
    firebase: Option<Oidc>,
    api: Option<Oidc>,
}
impl Part for External {
    fn open(state: &AppState) -> Self {
        let settings = state.config();
        let Some(id) = &settings.oidc else { return Self { firebase: None, api: None } };
        let firebase = (settings.iam.label() == Some("Firebase")).then(|| {
            let mut auth = Oidc::new(id.clone(), fetch::of(state));
            auth.required.clone_from(&settings.iam.required);
            auth.published(FIREBASE_KEYS.to_owned());
            auth
        });
        let api = settings.iam.api.as_ref().map(|server| {
            let options = crate::config::Oidc {
                issuer: server.issuer.clone(),
                client_id: server.audience.clone(),
                client_secret: None,
                role: None,
                trust_email: false,
                wiki: settings.address.clone(),
            };
            let auth = Oidc::new(options, fetch::of(state));
            if let Some(keys) = &server.keys {
                auth.published(keys.clone());
            }
            auth
        });
        Self { firebase, api }
    }
}

fn invalid() -> Error {
    Error::wiki(401, "The identity provider did not confirm this token.")
}
fn denied() -> Error {
    Error::wiki(403, "The authorization server and wiki must both allow this request.")
}

#[derive(Deserialize)]
pub(super) struct FirebaseInput {
    id_token: Option<String>,
    email: Option<String>,
    password: Option<String>,
}

async fn password_token(auth: &Oidc, key: &str, input: &FirebaseInput) -> Result<String> {
    let payload = json!({"email":input.email,"password":input.password,"returnSecureToken":true});
    let url = format!(
        "https://identitytoolkit.googleapis.com/v1/accounts:signInWithPassword?key={}",
        lonely_wiki_core::js::encode_uri_component(key)
    );
    let request = Request::post(url, payload.to_string())
        .header("content-type", "application/json")
        .redirect(Redirect::Leave)
        .wait(10000)
        .keep(Keep::AtMost(MOST_ANSWER));
    let answer = (auth.send)(request).await.map_err(|_| invalid())?;
    if !answer.ok() {
        return Err(invalid());
    }
    answer.json().and_then(|v| v.get("idToken")?.as_str().map(str::to_owned)).ok_or_else(invalid)
}

pub(super) async fn firebase(State(state): State<AppState>, headers: HeaderMap, input: Input) -> Result<Response> {
    let configured = state.part::<External>();
    let auth = configured.firebase.as_ref().ok_or_else(|| Error::wiki(404, "Firebase is not configured."))?;
    let input: FirebaseInput = input.read(&union([
        object([("id_token", string().max(16384))]),
        object([("email", string().max(254)), ("password", string().max(1000))]),
    ]))?;
    let jwt = match &input.id_token {
        Some(value) => value.clone(),
        None => password_token(auth, state.config().iam.firebase_key.as_deref().ok_or_else(invalid)?, &input).await?,
    };
    let token = open(&jwt).map_err(|_| invalid())?;
    if token.alg != "RS256" || text(token.header.get("kid")).is_empty() {
        return Err(invalid());
    }
    let provider = auth.provider().await?;
    let claims = auth.verify(&provider, &jwt).await.map_err(|_| invalid())?;
    let now = (auth.now)().div_euclid(1000);
    let time = |name| claims.get(name).and_then(Value::as_i64);
    if claims.get("aud").and_then(Value::as_str) != Some(auth.options.client_id.as_str())
        || time("auth_time").is_none_or(|v| v < 0 || v > now)
        || time("iat").is_none_or(|v| v < 0 || v > now)
        || time("exp").is_none_or(|v| v <= now)
        || text(claims.get("sub")).len() > 128
    {
        return Err(invalid());
    }
    let session = auth.bind(state.principals(), &provider.issuer, &claims).await?;
    let mut response = crate::db::json_answer(&json!({"signed_in":true}));
    add_cookie(&mut response, session_cookie(&session, 30, &headers));
    Ok(response)
}

// The API's service audience is distinct from the sign-in client's ID. Only
// the explicit content surface accepts these credentials, never account edits.
pub(crate) async fn bearer(state: &AppState, method: &Method, path: &str, jwt: &str) -> Result<Principal> {
    let config = state.config();
    let policy = config.iam.api.as_ref().ok_or_else(invalid)?;
    let external = state.part::<External>();
    let auth = external.api.as_ref().ok_or_else(invalid)?;
    let token = open(jwt).map_err(|_| invalid())?;
    let provider = auth.provider().await.map_err(|_| invalid())?;
    let claims = auth.verify(&provider, jwt).await.map_err(|_| invalid())?;
    let now = (auth.now)().div_euclid(1000);
    if claims.get("iat").and_then(Value::as_i64).is_none_or(|v| v > now)
        || claims.get("exp").and_then(Value::as_i64).is_none_or(|v| v <= now)
        || text(claims.get("sub")).is_empty()
        || token
            .header
            .get("typ")
            .and_then(Value::as_str)
            .is_some_and(|typ| !matches!(typ.to_ascii_lowercase().as_str(), "jwt" | "at+jwt" | "application/at+jwt"))
    {
        return Err(invalid());
    }
    let needed = if method == Method::GET
        && (matches!(
            path,
            "/api/me" | "/api/document" | "/api/documents" | "/api/graph" | "/api/search" | "/api/changes" | "/api/history" | "/api/story"
        ) || path.starts_with("/raw/")
            || path.starts_with("/render/")
            || path.starts_with("/api/revisions/"))
    {
        &policy.read
    } else if method == Method::POST && matches!(path, "/api/changes" | "/api/check") {
        &policy.write
    } else {
        return Err(denied());
    };
    if !text(claims.get("scope")).split_ascii_whitespace().any(|s| s == needed) {
        return Err(denied());
    }
    let object = Value::Object(claims);
    let subject = object.pointer(&policy.subject).and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or_else(denied)?;
    let issuer = if let Some(browser) = super::of(state) {
        browser.provider().await.map_err(|_| invalid())?.issuer.clone()
    } else {
        config.oidc.as_ref().ok_or_else(invalid)?.issuer.clone()
    };
    state.principals().linked(&format!("{issuer} {subject}")).await?.ok_or_else(denied)
}
