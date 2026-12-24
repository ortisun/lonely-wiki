//! The wiki as one person or agent may see it. The screens and the tools for agents read only
//! through a view, so a folder that is closed to someone is closed in every answer. What is
//! hidden is answered as what does not exist.
//!
//! **Not built yet.** This file is the place of `apps/server/src/view.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `GET /api/documents`
//! *   `GET /api/history`
//! *   `GET /api/revisions/{id}`
//! *   `POST /api/revisions/{id}/restore`
//! *   `GET /api/search`
//! *   `GET /api/graph`
//! *   `GET /api/changes`
//! *   `POST /api/changes`
//! *   `POST /api/check`
//! *   `GET /api/changes/{id}`
//! *   `POST /api/changes/{id}/approve`
//! *   `POST /api/changes/{id}/reject`
//! *   `GET /raw/{revision}`
//!
//! It needs: `wiki`. It gives the other modules the extractor of a view, which is `c.get("view")` of the TypeScript: [`crate::auth::User`] and [`crate::principals::Principals::hidden`] are built for it. Its tests: `apps/server/test/view.test.ts`, `http.test.ts`, and the closed folders of `groups.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/view.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
