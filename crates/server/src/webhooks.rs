//! Addresses that the wiki tells when something happens: a change published, a proposal that
//! waits or was refused, a comment. The owner names them. A message carries no content of a
//! document and nothing of a closed folder, and is signed.
//!
//! **Not built yet.** This file is the place of `apps/server/src/webhooks.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `GET /api/webhooks`
//! *   `POST /api/webhooks`
//! *   `POST /api/webhooks/{id}/test`
//! *   `DELETE /api/webhooks/{id}`
//!
//! It needs: only the foundation. Planned crate: `reqwest` with rustls. Its tests: `apps/server/test/webhooks.test.ts`, and the webhooks of `accounts.test.ts`.

use axum::Router;

use crate::state::AppState;

use crate::errors::Result;
use crate::events::Change;

/// Tell the addresses that listen that a change was published, proposed or rejected. Does
/// nothing until this module is ported: `hooks.changed` of the TypeScript.
///
/// # Errors
/// When the database refuses, once this is ported.
#[allow(clippy::unused_async)]
pub async fn changed(_state: &AppState, _change: i32, _what: Change) -> Result<()> {
    Ok(())
}

/// Tell the addresses that listen that someone commented. Does nothing until this module is
/// ported: `hooks.commented` of the TypeScript.
///
/// # Errors
/// When the database refuses, once this is ported.
#[allow(clippy::unused_async)]
pub async fn commented(_state: &AppState, _comment: i32) -> Result<()> {
    Ok(())
}

/// The addresses of this module. None until `apps/server/src/webhooks.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
