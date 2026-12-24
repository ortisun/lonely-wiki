//! The words that carry the subject of a text: what the wiki searches for, to show the
//! documents close to what a person writes. No model reads the text.
//!
//! **Not built yet.** This file is the place of `apps/server/src/related.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `POST /api/related`
//!
//! It needs: nothing, and for the address `view`. Its tests: `apps/server/test/related.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/related.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
