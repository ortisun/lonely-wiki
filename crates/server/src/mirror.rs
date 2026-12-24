//! A copy of the wiki as a folder of files under git: one commit for each published change, by
//! its author, on its day. The wiki stays the source.
//!
//! **Not built yet.** This file is the place of `apps/server/src/mirror.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! It has no address of its own.
//!
//! It needs: `wiki`, `files`. Its tests: the mirror of `apps/server/test/files.test.ts`.

use axum::Router;

use crate::state::AppState;

/// Write what was published since the last commit. Does nothing until this module is ported:
/// `mirror?.sync()` of `apps/server/src/main.ts`.
pub fn sync(_state: &AppState) {}

/// The addresses of this module. None until `apps/server/src/mirror.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
