//! What an agent needs to write each kind of document. Each example is checked by a test.
//!
//! **Not built yet.** This file is the place of `apps/server/src/guides.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! It has no address of its own.
//!
//! It needs: only `lonely-wiki-core`. Its tests: the guides of `apps/server/test/kit.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/guides.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
