//! The stories of lonely-chart. Its command line checks a story and writes it as one page that
//! plays with no network; the wiki shows that page in an isolated frame. The pages are a cache,
//! named by their content.
//!
//! **Not built yet.** This file is the place of `apps/server/src/stories.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `GET /api/story`
//! *   `POST /api/story`
//! *   `GET /render/{hash}`
//!
//! It needs: only the foundation, and for the addresses `view`. Its tests: the stories of `apps/server/test/wiki.test.ts` and `view.test.ts`.

use axum::Router;

use crate::state::AppState;

/// What the server says when it starts, when the command line of lonely-chart was not found.
/// Nothing until this module is ported: the line of `main.ts` about `LONELY_CHART_BIN`.
#[must_use]
pub fn note(_state: &AppState) -> Option<String> {
    None
}

/// The addresses of this module. None until `apps/server/src/stories.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
