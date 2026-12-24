//! Search by meaning, beside the search by words. A model turns each passage of a document into
//! a vector, and a question finds the passages whose vectors point the same way. Without a
//! model this is off, and no text leaves the wiki.
//!
//! **Not built yet.** This file is the place of `apps/server/src/meaning.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `GET /api/close`
//!
//! It needs: only the foundation, and for the address `view`. Planned crate: `reqwest` with rustls. Its tests: `apps/server/test/meaning.test.ts`.

use axum::Router;

use crate::state::AppState;

/// Bring the vectors up to date with what was published. Does nothing until this module is
/// ported: `meaning?.sync()` of `apps/server/src/main.ts`.
pub fn sync(_state: &AppState) {}

/// The addresses of this module. None until `apps/server/src/meaning.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
