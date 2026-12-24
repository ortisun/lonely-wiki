//! Who follows what, and what each person is told. A person follows a document, a folder or the
//! whole wiki, and is told when someone else changes it or comments on it. Nobody is told about
//! a folder they do not read, and an agent is never told.
//!
//! **Not built yet.** This file is the place of `apps/server/src/notices.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `GET /api/notices`
//! *   `POST /api/notices/read`
//! *   `GET /api/following`
//! *   `POST /api/follow`
//!
//! It needs: `mentions`, and for `POST /api/follow` with a path `view`. Its tests: `apps/server/test/notices.test.ts`, and the following of `accounts.test.ts`.

use axum::Router;

use crate::state::AppState;

use crate::errors::Result;
use crate::events::Change;

/// Tell who follows a document that it changed. Does nothing until this module is ported:
/// `notices.changed` of the TypeScript, which [`crate::events::changed`] waits for.
///
/// # Errors
/// When the database refuses, once this is ported.
#[allow(clippy::unused_async)]
pub async fn changed(_state: &AppState, _change: i32, _what: Change) -> Result<()> {
    Ok(())
}

/// Tell who follows a document, and who was mentioned, that someone commented. Does nothing
/// until this module is ported: `notices.commented` of the TypeScript.
///
/// # Errors
/// When the database refuses, once this is ported.
#[allow(clippy::unused_async)]
pub async fn commented(_state: &AppState, _comment: i32) -> Result<()> {
    Ok(())
}

/// The addresses of this module. None until `apps/server/src/notices.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
