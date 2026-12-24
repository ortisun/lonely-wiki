//! Join two edits of one text that started from the same version, as git does: when they touch
//! different lines, both stay. When they touch the same lines, or lines side by side, only a
//! person or the agent that wrote can say which one is right.
//!
//! **Not built yet.** This file is the place of `apps/server/src/merge.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! It has no address of its own.
//!
//! It needs: nothing. It needs a crate that compares lines as the package `diff` does. Its tests: the merges of `apps/server/test/wiki.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/merge.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
