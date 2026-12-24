//! What people and agents say about a document, beside it and outside its history. A comment
//! opens a conversation, replies join it, and it stays open until someone resolves it.
//!
//! **Not built yet.** This file is the place of `apps/server/src/comments.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `GET /api/comments`
//! *   `POST /api/comments`
//! *   `POST /api/comments/{id}/resolve`
//! *   `DELETE /api/comments/{id}`
//!
//! It needs: `view`, `highlights`, `markdown`, `mentions`; a new comment calls [`crate::events::commented`]. Its tests: `apps/server/test/comments.test.ts`, and the comments of `http.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/comments.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
