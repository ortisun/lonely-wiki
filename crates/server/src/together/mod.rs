//! Several people write one text at the same time. A session is the text of one document as the
//! people in it see it now, in the memory of the server, which the connections keep the same.
//! Saving is still a change of the wiki, made by a person, with a base.
//!
//! **Not built yet.** This file is the place of `apps/server/src/together.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `POST /api/together/save`
//! *   `the WebSocket of the sessions, which `together.attach` of the TypeScript adds to the server`
//!
//! It needs: `view`, `wiki`. Planned crate: `yrs`. Its tests: `apps/server/test/together.test.ts`.

use axum::Router;

use crate::state::AppState;

use crate::errors::Result;
use crate::events::Change;

/// Tell the open sessions that a document changed outside them. Does nothing until this
/// module is ported: `together.changed` of the TypeScript.
///
/// # Errors
/// When a session cannot be told, once this is ported.
#[allow(clippy::unused_async)]
pub async fn changed(_state: &AppState, _change: i32, _what: Change) -> Result<()> {
    Ok(())
}

/// End every session, when the server stops. Does nothing until this module is ported:
/// `together.close` of the TypeScript.
pub fn close(_state: &AppState) {}

/// The addresses of this module. None until `apps/server/src/together.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
