//! The addresses that gather what several modules know, for the shell of the screens. In
//! `apps/server/src/app.ts` each of them reads from many classes at once, so none belongs to
//! one module.
//!
//! | Address | Who | What |
//! |---|---|---|
//! | `GET /api/sign-in` | anyone, without a sign-in | Whether there is an identity provider and email, why the last sign-in was refused, and the name and the logo of the wiki. |
//! | `GET /api/me` | signed in, or a visitor of a public wiki | Who asks, their account, what they may do, what the installation has, and the name, the logo and the menu. |
//! | `GET /api/document?path=` | anyone who reads | A document with its page, its links, who made it and what the person may do there. |
//! | `GET /api/upkeep` | signed in | What needs care: links to nothing, pages nobody links, days of review, open conversations, what is read, and why the mirror, the search by meaning or the email failed. |
//!
//! **Nothing is read around the view.** `/api/document` reads the document with [`View::read`],
//! its links with [`View::outgoing`] and [`View::backlinks`], and draws the page with the
//! finder of the view, so a closed folder is closed here as in every other answer. What a
//! visitor is not told is `null`: the count of readings, the number of versions, and whether a
//! rule of folders is about the document.
//!
//! **What `/api/sign-in` says is for anyone.** It is the first thing that a browser asks, before
//! a session exists: two yes-or-no answers about the installation, the name of the wiki and the
//! address of its logo. The name and the logo are read as a visitor reads, so a logo in a
//! closed folder is not shown. Why the last sign-in with the identity provider was refused comes
//! in a cookie that `oidc` sets for this address alone, so that no link can put words on the
//! screen. It is answered once and the cookie is taken away.
//!
//! The answers say nothing of writing together or of `/mcp`: the TypeScript says nothing of
//! them either, so these addresses are the same with and without those two modules.
//!
//! Its tests: `crates/server/tests/shell.rs`, and the tests of the TypeScript that ask these
//! addresses, each in the file of its module.

use axum::Router;
use axum::extract::{RawQuery, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::routing::get;
use serde_json::{Map, Value, json};

use crate::auth::{add_cookie, cookie, delete_cookie, query};
use crate::db::json_answer;
use crate::engine::Engine;
use crate::errors::{Error, Result};
use crate::markdown::{Target, draw_page};
use crate::principals::{Role, at_least};
use crate::state::AppState;
use crate::view::View;
use crate::wiki::may_publish;
use crate::{comments, mail, meaning, mirror, notices, oidc, reads, settings, sources};

/// The cookie that says why the last sign-in with the identity provider failed. `oidc` sets it
/// for the path of `/api/sign-in` alone: `REFUSED` of `app.ts`.
const REFUSED: &str = "lonely_wiki_refused";

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/sign-in", get(sign_in))
        .route("/api/me", get(me))
        .route("/api/document", get(document))
        .route("/api/upkeep", get(upkeep))
}

/// An object of JSON as its keys and values, to put together an answer as the TypeScript does
/// with `{ ...one, ...other }`. A key that comes again keeps its first place and takes the new
/// value, as in JavaScript.
fn spread(into: &mut Map<String, Value>, value: impl serde::Serialize) -> Result<()> {
    if let Value::Object(more) = serde_json::to_value(value)? {
        into.extend(more);
    }
    Ok(())
}

/// `GET /api/sign-in`: what the sign-in page shows before anyone signed in. Why the last
/// sign-in failed comes in a cookie, so that no link can put words on the screen. The page
/// also shows whose wiki this is: its name and its logo, and nothing else of it.
async fn sign_in(State(state): State<AppState>, headers: HeaderMap) -> Result<Response> {
    let refused = cookie(&headers, REFUSED).unwrap_or_default();
    let brand = settings::brand_for_all(&state).await?;
    let mut answer = Map::new();
    answer.insert("provider".to_owned(), json!(oidc::of(&state).is_some()));
    answer.insert("mail".to_owned(), json!(mail::of(&state).is_some()));
    answer.insert("refused".to_owned(), json!(refused));
    spread(&mut answer, brand)?;
    let mut response = json_answer(&answer);
    if !refused.is_empty() {
        add_cookie(&mut response, delete_cookie(REFUSED, "/api/sign-in"));
    }
    Ok(response)
}

/// `GET /api/me`: who asks, their account, what they may do and what the installation has, so
/// that the shell asks once.
async fn me(State(state): State<AppState>, view: View) -> Result<Response> {
    let user = view.user();
    let visitor = user.is_visitor();
    // The account, the notices and what the owner chose are asked together: one wait.
    let unread = async { if visitor { Ok(0) } else { notices::of(&state).unread(user, view.hidden()).await } };
    let (account, unread, shown) = tokio::try_join!(state.principals().account(user.id), unread, settings::shown_to(&state, &view))?;
    let mut answer = Map::new();
    spread(&mut answer, user)?;
    spread(&mut answer, account)?;
    answer.insert("visitor".to_owned(), json!(visitor));
    answer.insert("notices".to_owned(), json!(unread));
    answer.insert("sends_mail".to_owned(), json!(mail::of(&state).is_some()));
    answer.insert(
        "can".to_owned(),
        json!({
            "propose": at_least(user, Role::Proposer),
            "publish": at_least(user, Role::Editor),
            "manage": at_least(user, Role::Owner),
            "comment": !visitor && comments::may_comment(user),
        }),
    );
    answer.insert("drawio".to_owned(), json!(state.config().drawio));
    answer.insert("stories".to_owned(), json!(view.stories_checked()));
    // A question by meaning goes to a model that may cost money, so a visitor does not ask it.
    answer.insert("meaning".to_owned(), json!(meaning::of(&state).is_some() && !visitor));
    answer.insert("provider".to_owned(), json!(oidc::of(&state).is_some()));
    // The words of a question for papers leave the wiki, so only who writes in it asks.
    answer.insert("sources".to_owned(), json!(sources::of(&state).is_some() && at_least(user, Role::Proposer)));
    // The name, the logo and the menu of the owner, so that the shell asks once.
    answer.insert("wiki".to_owned(), serde_json::to_value(shown)?);
    Ok(json_answer(&answer))
}

/// `GET /api/document`: a document as who asks may read it, with its page drawn, what it names
/// and what names it, who made it, and what the person may do there.
async fn document(State(state): State<AppState>, view: View, RawQuery(raw): RawQuery) -> Result<Response> {
    let document = view.read(&query(raw.as_deref(), "path").unwrap_or_default()).await?;
    let Value::Object(mut answer) = document else { return Err(Error::internal("A document is not an object of JSON.")) };
    let text = |key: &str| answer.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let id = answer.get("id").and_then(Value::as_i64).and_then(|id| i32::try_from(id).ok()).unwrap_or_default();
    let (path, kind, content) = (text("path"), text("kind"), text("content"));
    let deleted = answer.get("deleted") == Some(&Value::Bool(true));
    let user = view.user();
    let visitor = user.is_visitor();
    let (notices, reads) = (notices::of(&state), reads::of(&state));
    let whole = Value::Object(answer.clone());
    let backlinks = async { if deleted { Ok(Vec::new()) } else { view.backlinks(id).await } };
    let page = async {
        if kind != "page" {
            return Ok(None);
        }
        let finder = view.finder(&path).await?;
        let find = |target: &str| {
            let found = finder.find(target)?;
            Some(Target {
                path: found.path.clone(),
                kind: found.kind.parse().ok()?,
                title: found.title.clone(),
                revision: found.current_revision_id,
            })
        };
        Ok(Some(draw_page(&state.part::<Engine>(), &content, &find, None, None).await))
    };
    // How many times it was opened is for the people of the wiki.
    let views = async { if visitor { Ok(None) } else { reads.of(id).await.map(Some) } };
    // Whether only some read it, and whether only some change it. Who they are is for the owner, in Access.
    let limits = async { if visitor { Ok(None) } else { state.principals().limits(&path).await.map(Some) } };
    let (links, backlinks, page, origin, follows, views, limits) =
        tokio::try_join!(view.outgoing(id), backlinks, page, view.origin(&whole), notices.follows(user, id, &path), views, limits)?;
    if let Some(drawn) = page {
        spread(&mut answer, drawn.page())?;
    }
    spread(&mut answer, origin)?;
    answer.insert("links".to_owned(), json!(links));
    answer.insert("backlinks".to_owned(), json!(backlinks));
    answer.insert("follows".to_owned(), serde_json::to_value(follows)?);
    answer.insert("views".to_owned(), json!(views));
    answer.insert("limits".to_owned(), serde_json::to_value(limits)?);
    answer.insert("may_publish".to_owned(), json!(may_publish(user, &[path.as_str()])));
    Ok(json_answer(&answer))
}

/// `GET /api/upkeep`: what the wiki should have and does not, as who asks may know it, the
/// conversations that wait, what is read, and why a part of the installation failed.
async fn upkeep(State(state): State<AppState>, view: View) -> Result<Response> {
    let mut answer = Map::new();
    spread(&mut answer, view.upkeep().await?)?;
    answer.insert("comments".to_owned(), serde_json::to_value(comments::of(&state).open(&view).await?)?);
    answer.insert("reading".to_owned(), serde_json::to_value(reads::of(&state).summary(&view).await?)?);
    answer.insert("mirror".to_owned(), json!(mirror::problem(&state)));
    answer.insert("meaning".to_owned(), json!(meaning::of(&state).map(|meaning| meaning.problem()).unwrap_or_default()));
    answer.insert("mail".to_owned(), json!(mail::of(&state).map(|mail| mail.problem()).unwrap_or_default()));
    Ok(json_answer(&answer))
}
