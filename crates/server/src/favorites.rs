//! The documents that a person marked as favorites, for the list at the top of their sidebar. A
//! favorite is a mark of one person on one document. Visitors and agents have none.
//!
//! **Not built yet.** This file is the place of `apps/server/src/favorites.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `GET /api/favorites`
//! *   `POST /api/favorite`
//!
//! It needs: `view`. Its tests: the favorites of `apps/server/test/own.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/favorites.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
