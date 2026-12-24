//! The papers that a person may cite in a page, asked of Crossref: a public index of what was
//! published with a DOI. The wiki asks only when the installation turned this on and a person
//! pressed the button.
//!
//! **Not built yet.** This file is the place of `apps/server/src/sources.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `GET /api/sources`
//!
//! It needs: only the foundation. Planned crate: `reqwest` with rustls. Its tests: `apps/server/test/sources.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/sources.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
