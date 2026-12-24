//! The messages of the wiki, by email: what gathered for who follows something, the address of
//! a new person, and an address for who forgot the password. The installation names the server
//! that sends them, and without one the wiki sends nothing.
//!
//! **Not built yet.** This file is the place of `apps/server/src/mail.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `POST /api/forgot, open without a sign-in`
//!
//! It needs: `notices`. Planned crate: `lettre`. Its tests: the email of `apps/server/test/accounts.test.ts`, `notices.test.ts` and `second-factor.test.ts`.

use axum::Router;

use crate::state::AppState;

use std::sync::Arc;

use crate::errors::Result;
use crate::principals::Principal;

/// The sender of email. Nobody makes one until this module is ported, so it is a type with no
/// value: the code that sends an invitation is written already and never runs.
#[derive(Debug)]
pub enum Mail {}

impl Mail {
    /// Send to a person the address that signs them in: `mail.invite` of the TypeScript.
    ///
    /// # Errors
    /// When the message is not sent, with the reason, which the owner reads.
    #[allow(clippy::unused_async)]
    pub async fn invite(&self, _id: i32, _token: &str, _by: &Principal) -> Result<()> {
        match *self {}
    }
}

/// The sender of email, when the installation named a server for it. Nothing until this
/// module is ported, so the wiki says that it sends no email.
#[must_use]
pub fn of(_state: &AppState) -> Option<Arc<Mail>> {
    None
}

/// Send what gathered for who follows something. Does nothing until this module is ported:
/// `mail?.sync()` of the TypeScript.
pub fn sync(_state: &AppState) {}

/// Start looking at the email every minute. Does nothing until this module is ported: the
/// `setInterval` of `apps/server/src/main.ts`.
pub fn start(_state: &AppState) {}

/// The addresses of this module. None until `apps/server/src/mail.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
