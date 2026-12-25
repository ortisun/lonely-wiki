//! What one module tells the others, written once. In the TypeScript, `apps/server/src/app.ts`
//! sets `wiki.onChange` and `comments.onAdded`, and `apps/server/src/main.ts` sets
//! `wiki.onPublished`, starts the timer of the email and ends the sessions when the server
//! stops. Here each of those is a function, and a module calls it where the TypeScript calls
//! the callback.
//!
//! The functions call into modules that are not ported yet. Each of those has the function
//! already, with nothing in it, so the module that is ported later fills its own file and this
//! one stays as it is.

use crate::errors::Result;
use crate::state::AppState;
use crate::{mail, meaning, mirror, notices, store, stories, together, webhooks};

/// What happened to a change: the `what` of `wiki.onChange`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Change {
    /// It was published.
    Published,
    /// It waits for a review.
    Proposed,
    /// It was refused.
    Rejected,
}

impl Change {
    /// The word as the TypeScript and the messages to other programs write it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Published => "published",
            Self::Proposed => "proposed",
            Self::Rejected => "rejected",
        }
    }
}

/// A change was published, proposed or rejected: `wiki.onChange`. Whoever follows a document
/// is told at once, and the caller waits for that. The email, the webhooks and the sessions of
/// writing together are told beside, and what fails there goes to the log.
///
/// # Errors
/// When the notices are not written.
pub async fn changed(state: &AppState, change: i32, what: Change) -> Result<()> {
    notices::changed(state, change, what).await?;
    mail::sync(state);
    let told = state.clone();
    tokio::spawn(async move {
        if let Err(error) = webhooks::changed(&told, change, what).await {
            eprintln!("A webhook was not told: {error}");
        }
    });
    let told = state.clone();
    tokio::spawn(async move {
        if let Err(error) = together::changed(&told, change, what).await {
            eprintln!("A session was not told: {error}");
        }
    });
    Ok(())
}

/// Someone commented: `comments.onAdded`. The notices are written before the caller goes on,
/// and the email and the webhooks are told beside.
///
/// # Errors
/// When the notices are not written.
pub async fn commented(state: &AppState, comment: i32) -> Result<()> {
    notices::commented(state, comment).await?;
    mail::sync(state);
    let told = state.clone();
    tokio::spawn(async move {
        if let Err(error) = webhooks::commented(&told, comment).await {
            eprintln!("A webhook was not told: {error}");
        }
    });
    Ok(())
}

/// Something was published: `wiki.onPublished`. The mirror and the search by meaning follow,
/// each in its own time.
pub fn published(state: &AppState) {
    mirror::sync(state);
    meaning::sync(state);
}

/// The server answers now. Starts what runs beside the requests, and answers what the server
/// says about how it was installed, one line each, as `main.ts` prints them.
#[must_use]
pub fn started(state: &AppState) -> Vec<String> {
    published(state);
    mail::start(state);
    let mut notes = Vec::new();
    notes.extend(stories::note(state));
    // An empty `DRAWIO_URL` names nothing: `!config.drawio` of `main.ts`.
    if state.config().drawio.as_deref().is_none_or(str::is_empty) {
        notes.push("DRAWIO_URL is not set: draw.io diagrams show their words only.".to_owned());
    }
    if mail::of(state).is_none() {
        notes.push("SMTP_URL and MAIL_FROM are not set: the wiki sends no email.".to_owned());
    }
    notes.extend(store::note(state));
    notes
}

/// The server stops. Ends what holds connections open.
pub fn stopped(state: &AppState) {
    together::close(state);
}
