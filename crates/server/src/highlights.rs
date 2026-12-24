//! What a person highlights in the text of a page, as in a reader of books. A highlight and its
//! note are for the person alone. What everyone sees is only how many people highlighted the
//! same words, once they are enough, and never who.
//!
//! **Not built yet.** This file is the place of `apps/server/src/highlights.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `GET /api/highlights`
//! *   `POST /api/highlights`
//! *   `POST /api/highlights/{id}`
//! *   `DELETE /api/highlights/{id}`
//!
//! It needs: `view`, `markdown`. Its tests: `apps/server/test/highlights.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/highlights.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
