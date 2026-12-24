//! How many times each document was opened, day by day. The wiki keeps a number for a document
//! and a day, and never who opened it: nobody can ask the wiki what a colleague read.
//!
//! **Not built yet.** This file is the place of `apps/server/src/reads.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `POST /api/read, which a visitor of a public wiki may call`
//!
//! It needs: `view`. Its tests: `apps/server/test/reading.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/reads.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
