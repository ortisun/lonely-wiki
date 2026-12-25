//! What one module tells the others, written once: a change that was published, proposed or
//! rejected, a comment that was added, the server that starts and the server that stops. Each
//! is a function here, and a module calls it where the thing happens, so no module knows who
//! listens.

use crate::errors::Result;
use crate::state::AppState;
use crate::{mail, meaning, mirror, notices, store, stories, together, webhooks};

/// What happened to a change.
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
    /// The word as the messages to other programs write it.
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
/// says about how it was installed, one line each, in the order in which they are printed.
#[must_use]
pub fn started(state: &AppState) -> Vec<String> {
    published(state);
    mail::start(state);
    let mut notes = Vec::new();
    notes.extend(stories::note(state));
    // An empty `DRAWIO_URL` names nothing.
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
