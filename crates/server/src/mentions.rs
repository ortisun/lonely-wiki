//! A person named in a comment with `@` and their name. The names of the people of the wiki
//! have spaces, so a mention is the longest name that fits after the `@`, whatever its case.
//!
//! **Not built yet.** This file is the place of `apps/server/src/mentions.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! It has no address of its own.
//!
//! It needs: nothing. Its tests: the mentions of `apps/server/test/notices.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/mentions.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
