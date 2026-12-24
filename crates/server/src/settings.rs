//! What makes a wiki its people's: the name and the logo that replace "lonely-wiki" on the
//! screens, and the menu that the owner writes for the sidebar.
//!
//! **Not built yet.** This file is the place of `apps/server/src/settings.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `GET /logo, for anyone`
//! *   `GET /api/settings`
//! *   `POST /api/settings`
//!
//! It needs: `view`. Its tests: the name, the logo and the menu of `apps/server/test/own.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/settings.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
