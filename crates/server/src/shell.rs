//! The addresses that gather what several modules know, for the shell of the screens. In
//! `apps/server/src/app.ts` each of them reads from many classes at once, so none belongs to
//! one module, and they are written when the modules that they read are ported.
//!
//! **Not built yet.** This file is ported last. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns:
//!
//! *   `GET /api/me`: who is signed in, their account, what they may do, and the name, the logo
//!     and the menu of the wiki. It reads `principals`, `notices`, `comments`, `stories`,
//!     `meaning`, `oidc`, `sources`, `mail` and `settings`.
//! *   `GET /api/sign-in`, open without a sign-in: whether there is an identity provider and
//!     email, why the last sign-in was refused, and the name and the logo. It reads `oidc`,
//!     `mail` and `settings`.
//! *   `GET /api/document`: a document with its page, its links and what the person may do
//!     there. It reads `view`, `markdown`, `notices`, `reads`, `principals` and `wiki`.
//! *   `GET /api/upkeep`: what needs care. It reads `view`, `comments`, `reads`, `mirror`,
//!     `meaning` and `mail`.
//!
//! Its tests: the parts of `accounts.test.ts`, `own.test.ts`, `second-factor.test.ts` and
//! `http.test.ts` that ask these addresses.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until the modules that they read are ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
