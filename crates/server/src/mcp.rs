//! The layer for agents: the same operations as the screens, as tools of the Model Context
//! Protocol. A tool appears only when the role of the agent allows it, and every call is kept.
//!
//! **Not built yet.** This file is the place of `apps/server/src/mcp.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `ALL /mcp, which reads the token itself and is not under `/api/``
//!
//! It needs: `view`, `wiki`, `comments`, `highlights`, `settings`, `meaning`, `guides`. Its tests: the tools of `apps/server/test/kit.test.ts` and `http.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/mcp.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
