//! The documents and their history. Every write is a change: one or more edits with an author
//! and a message, published at once or proposed for a review. Publishing adds revisions and
//! never alters one, so any version can be read, compared and restored.
//!
//! **Not built yet.** This file is the place of `apps/server/src/wiki.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! It has no address of its own.
//!
//! It needs: `markdown`, `merge`, `mermaid`, `related`, `store`, `stories`, `files`. A change calls [`crate::events::changed`] and [`crate::events::published`] where the TypeScript calls `onChange` and `onPublished`. Its tests: `apps/server/test/wiki.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/wiki.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
