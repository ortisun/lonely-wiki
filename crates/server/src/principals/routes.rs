//! The addresses of the people and their rights, as `apps/server/src/app.ts` declares them:
//! the session, the account, the second factor, the access that the owner gives, the visitors,
//! the rules of the closed folders and the groups.
//!
//! | Address | Who | What |
//! |---|---|---|
//! | `POST /api/session` | anyone | Signs in with a token, or with an email and a password. |
//! | `POST /api/session/code` | anyone with a ticket | The code of the second factor. |
//! | `DELETE /api/session` | signed in | Signs out. |
//! | `POST /api/account` | a person | Chooses a password. |
//! | `POST /api/account/second-factor/{start,confirm,off,recovery-codes}` | a person | The second factor. |
//! | `POST /api/account/mail`, `POST /api/account/language` | a person | Two settings of the account. |
//! | `GET /api/people` | a person | The names that a comment can mention. |
//! | `GET /api/access`, `POST /api/access`, `POST /api/access/{id}/renew`, `POST /api/access/{id}/email`, `DELETE /api/access/{id}` | the owner | Who has access. |
//! | `POST /api/visitors` | the owner | Opens the wiki to visitors, or closes it. |
//! | `POST /api/closed`, `DELETE /api/closed/{id}` | the owner | The rules of folders and pages. |
//! | `POST /api/groups`, `POST /api/groups/{id}`, `DELETE /api/groups/{id}` | the owner | The groups. |

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{delete, get, post};
use lonely_wiki_core::js::trim;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{Entry, Mode, NewPrincipal, Principal, Role, SESSION_COOKIE, require_role};
use crate::auth::{User, add_cookie, cookie, delete_cookie, hostname, number, over_https, person, session_cookie, set_cookie};
use crate::db::ints;
use crate::errors::{Error, Result};
use crate::input::{Input, array, boolean, int, object, one_of, string, union};
use crate::mail;
use crate::reply::json as answer;
use crate::state::AppState;

/// The ticket between the password and the code of the second factor. It goes only to the
/// address that takes the code.
const TICKET: &str = "lonely_wiki_code";
const NO_MAIL: &str = "This wiki sends no email. Give the address to the person yourself.";

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/session", post(sign_in).delete(sign_out))
        .route("/api/session/code", post(sign_in_with_code))
        .route("/api/account", post(set_password))
        .route("/api/account/second-factor/start", post(start_second_factor))
        .route("/api/account/second-factor/confirm", post(confirm_second_factor))
        .route("/api/account/second-factor/off", post(turn_off_second_factor))
        .route("/api/account/second-factor/recovery-codes", post(renew_recovery_codes))
        .route("/api/account/mail", post(set_mail))
        .route("/api/account/language", post(set_language))
        .route("/api/people", get(people))
        .route("/api/access", get(access).post(create))
        .route("/api/visitors", post(set_visitors))
        .route("/api/access/{id}/renew", post(renew))
        .route("/api/access/{id}/email", post(set_email))
        .route("/api/access/{id}", delete(revoke))
        .route("/api/closed", post(close))
        .route("/api/closed/{id}", delete(open))
        .route("/api/groups", post(new_group))
        .route("/api/groups/{id}", post(change_group).delete(remove_group))
}

#[derive(Deserialize)]
struct Session {
    token: Option<String>,
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
}

async fn sign_in(State(state): State<AppState>, headers: HeaderMap, input: Input) -> Result<Response> {
    let input: Session =
        input.read(&union([object([("token", string())]), object([("email", string().max(254)), ("password", string().max(1000))])]))?;
    let principals = state.principals();
    let mut token = input.token.as_deref().map(trim).unwrap_or_default().to_owned();
    let mut user = if token.is_empty() { None } else { principals.by_token(&token).await? };
    if user.is_none() {
        // A password, or an address that came by email for someone who forgot it, which works once.
        let entry = if input.token.is_some() {
            principals.use_reset(&token).await?
        } else {
            Some(principals.sign_in_with_password(&input.email, &input.password).await?)
        };
        match entry {
            Some(Entry::Ticket(ticket)) => {
                // Someone with a second factor has no session yet: the browser holds a ticket for the code.
                let mut response = answer(&json!({ "second_factor": true }));
                *response.status_mut() = StatusCode::ACCEPTED;
                add_cookie(&mut response, set_cookie(TICKET, &ticket, "Strict", "/api/session", 5 * 60, over_https(&headers)));
                return Ok(response);
            }
            Some(Entry::Session(session)) => {
                user = principals.by_token(&session).await?;
                token = session;
            }
            None => {}
        }
    }
    let Some(user) = user.filter(|user| user.kind == super::Kind::Person) else {
        return Err(Error::wiki(401, "This is not the token of a person with access."));
    };
    let days = if input.token.is_some() { 90 } else { 30 };
    let mut response = answer(&user);
    add_cookie(&mut response, session_cookie(&token, days, &headers));
    Ok(response)
}

#[derive(Deserialize)]
struct Code {
    code: String,
}

fn code_of(input: &Input) -> Result<String> {
    Ok(input.read::<Code>(&object([("code", string().max(100))]))?.code)
}

/// The second step, for someone with a second factor: the code of the app, or a recovery code.
async fn sign_in_with_code(State(state): State<AppState>, headers: HeaderMap, input: Input) -> Result<Response> {
    let code = code_of(&input)?;
    let token = state.principals().sign_in_with_code(&cookie(&headers, TICKET).unwrap_or_default(), &code).await?;
    let mut response = answer(&state.principals().by_token(&token).await?);
    add_cookie(&mut response, delete_cookie(TICKET, "/api/session"));
    add_cookie(&mut response, session_cookie(&token, 30, &headers));
    Ok(response)
}

async fn sign_out(State(state): State<AppState>, headers: HeaderMap) -> Result<Response> {
    state.principals().sign_out(&cookie(&headers, SESSION_COOKIE).unwrap_or_default()).await?;
    let mut response = answer(&json!({}));
    add_cookie(&mut response, delete_cookie(SESSION_COOKIE, "/"));
    Ok(response)
}

#[derive(Deserialize)]
struct Password {
    email: Option<String>,
    current: Option<String>,
    password: String,
}

async fn set_password(State(state): State<AppState>, User(user): User, headers: HeaderMap, input: Input) -> Result<Response> {
    let input: Password = input.read(&object([
        ("email", string().max(254).optional()),
        ("current", string().max(1000).optional()),
        ("password", string().max(1000)),
    ]))?;
    let token = state.principals().set_password(&user, input.email.as_deref(), input.current.as_deref(), &input.password).await?;
    let mut response = answer(&json!({}));
    add_cookie(&mut response, session_cookie(&token, 30, &headers));
    Ok(response)
}

#[derive(Deserialize)]
struct Current {
    current: String,
}

// The second factor of whoever signs in with a password. The secret and the recovery codes are answered once.
async fn start_second_factor(State(state): State<AppState>, User(user): User, headers: HeaderMap, input: Input) -> Result<Response> {
    let Current { current } = input.read(&object([("current", string().max(1000))]))?;
    // The app lists the code under the name that the person sees in the address of the wiki.
    Ok(answer(&state.principals().start_second_factor(person(&user)?, &current, &hostname(&headers)).await?))
}

async fn confirm_second_factor(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    let code = code_of(&input)?;
    Ok(answer(&json!({ "recovery_codes": state.principals().confirm_second_factor(person(&user)?, &code).await? })))
}

#[derive(Deserialize)]
struct Off {
    current: Option<String>,
    code: String,
}

async fn turn_off_second_factor(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    let input: Off = input.read(&object([("current", string().max(1000).optional()), ("code", string().max(100))]))?;
    state.principals().turn_off_second_factor(person(&user)?, input.current.as_deref(), &input.code).await?;
    Ok(answer(&json!({})))
}

async fn renew_recovery_codes(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    let code = code_of(&input)?;
    Ok(answer(&json!({ "recovery_codes": state.principals().renew_recovery_codes(person(&user)?, &code).await? })))
}

#[derive(Deserialize)]
struct MailSetting {
    mail: String,
}

async fn set_mail(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    let MailSetting { mail } = input.read(&object([("mail", one_of(["each", "off"]))]))?;
    state.principals().set_mail(person(&user)?, &mail).await?;
    Ok(answer(&json!({})))
}

#[derive(Deserialize)]
struct Language {
    language: String,
}

async fn set_language(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    let Language { language } = input.read(&object([("language", one_of(["en", "pt"]))]))?;
    state.principals().set_language(person(&user)?, &language).await?;
    Ok(answer(&json!({})))
}

/// The names that a comment can mention: the people of the wiki, and never the agents.
async fn people(State(state): State<AppState>, User(user): User) -> Result<Response> {
    person(&user)?;
    Ok(answer(&state.principals().people().await?))
}

async fn access(State(state): State<AppState>, User(user): User) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    let principals = state.principals();
    let (list, calls, closed, groups, visitors) =
        tokio::try_join!(principals.list(), principals.calls(), principals.closed(), principals.groups(), principals.is_public())?;
    Ok(answer(&json!({ "principals": list, "calls": calls, "closed": closed, "groups": groups, "visitors": visitors })))
}

#[derive(Deserialize)]
struct On {
    on: bool,
}

async fn set_visitors(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    let On { on } = input.read(&object([("on", boolean())]))?;
    state.principals().set_public(on).await?;
    Ok(answer(&json!({})))
}

#[derive(Deserialize)]
struct Send {
    send: Option<bool>,
}

/// Send to a person the address that signs them in. The address is made already, so a message
/// that fails is said beside it and the owner still has the address to give.
async fn post_address(state: &AppState, id: i32, token: &str, by: &Principal) -> Map<String, Value> {
    let sent = match mail::of(state) {
        Some(mail) => mail.invite(id, token, by).await,
        None => Ok(()),
    };
    let mut said = Map::new();
    said.insert("sent".to_owned(), Value::Bool(sent.is_ok()));
    if let Err(problem) = sent {
        said.insert("mail_problem".to_owned(), Value::String(problem.to_string()));
    }
    said
}

async fn renew(State(state): State<AppState>, User(user): User, Path(id): Path<String>, input: Input) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    let Send { send } = input.read_or_empty(&object([("send", boolean().optional())]))?;
    let send = send.unwrap_or(false);
    let id = number(&id)?;
    if send && mail::of(&state).is_none() {
        return Err(Error::wiki(409, NO_MAIL));
    }
    let token = state.principals().renew(id).await?;
    let mut said = Map::new();
    said.insert("token".to_owned(), Value::String(token.clone()));
    if send {
        said.extend(post_address(&state, id, &token, &user).await);
    }
    Ok(answer(&said))
}

#[derive(Deserialize)]
struct NewAccess {
    #[serde(flatten)]
    person: NewPrincipal,
    send: Option<bool>,
}

async fn create(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    let input: NewAccess = input.read(&object([
        ("name", string()),
        ("kind", one_of(["person", "agent"])),
        ("role", one_of(["reader", "proposer", "editor"])),
        ("publish_under", array(string()).default(json!([]))),
        ("email", string().optional()),
        // Send the address to sign in to the email of the person.
        ("send", boolean().optional()),
    ]))?;
    let send = input.send.unwrap_or(false);
    if send && mail::of(&state).is_none() {
        return Err(Error::wiki(409, NO_MAIL));
    }
    let created = state.principals().create(&input.person).await?;
    let Value::Object(mut said) = serde_json::to_value(&created)? else { return Err(Error::internal("A new access is not an object.")) };
    if send {
        said.extend(post_address(&state, created.principal.id, &created.token, &user).await);
    }
    Ok(answer(&said))
}

#[derive(Deserialize)]
struct Email {
    email: String,
}

async fn set_email(State(state): State<AppState>, User(user): User, Path(id): Path<String>, input: Input) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    let Email { email } = input.read(&object([("email", string())]))?;
    state.principals().set_email(number(&id)?, &email).await?;
    Ok(answer(&json!({})))
}

async fn revoke(State(state): State<AppState>, User(user): User, Path(id): Path<String>) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    state.principals().revoke(number(&id)?).await?;
    Ok(answer(&json!({})))
}

#[derive(Deserialize)]
struct Closed {
    folder: String,
    readers: Vec<i64>,
    groups: Vec<i64>,
    mode: Mode,
}

async fn close(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    let input: Closed = input.read(&object([
        // A folder, or the path of one document.
        ("folder", string().max(1000)),
        ("readers", array(int())),
        ("groups", array(int()).default(json!([]))),
        ("mode", one_of(["read", "write"]).default(json!("read"))),
    ]))?;
    state.principals().close(&input.folder, &ints(&input.readers)?, &ints(&input.groups)?, input.mode).await?;
    Ok(answer(&json!({})))
}

async fn open(State(state): State<AppState>, User(user): User, Path(id): Path<String>) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    state.principals().open(number(&id)?).await?;
    Ok(answer(&json!({})))
}

#[derive(Deserialize)]
struct Group {
    name: String,
    members: Vec<i64>,
}

fn group_of(input: &Input) -> Result<Group> {
    input.read(&object([("name", string().max(200)), ("members", array(int()).max(10_000))]))
}

async fn new_group(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    let group = group_of(&input)?;
    Ok(answer(&json!({ "id": state.principals().keep_group(None, &group.name, &ints(&group.members)?).await? })))
}

async fn change_group(State(state): State<AppState>, User(user): User, Path(id): Path<String>, input: Input) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    // The number is read before the body, as the TypeScript does.
    let id = number(&id)?;
    let group = group_of(&input)?;
    Ok(answer(&json!({ "id": state.principals().keep_group(Some(id), &group.name, &ints(&group.members)?).await? })))
}

async fn remove_group(State(state): State<AppState>, User(user): User, Path(id): Path<String>) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    state.principals().remove_group(number(&id)?).await?;
    Ok(answer(&json!({})))
}
