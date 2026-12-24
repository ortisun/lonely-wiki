//! Mermaid reads a diagram here only to say what is wrong with it. The browser draws it.
//!
//! **Not built yet.** This file is the place of `apps/server/src/mermaid.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! It has no address of its own.
//!
//! It needs: nothing. The TypeScript calls the parser of Mermaid, which has no port in Rust: how the Rust server checks a diagram is still to decide. Its tests: the diagrams of `apps/server/test/wiki.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/mermaid.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
