//! What a public wiki gives to whoever runs no script: a search engine, a reader of feeds, a
//! browser with scripts turned off. Each document is drawn inside the page of the screens, and
//! the wiki has a `robots.txt`, a sitemap and a feed of its changes.
//!
//! **Not built yet.** This file is the place of `apps/server/src/public.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `GET /robots.txt`
//! *   `GET /sitemap.xml`
//! *   `GET /feed.xml`
//!
//! It needs: `view`, `wiki`, `markdown`, `settings`. Its tests: `apps/server/test/public.test.ts`.

use axum::Router;

use crate::state::AppState;

use crate::errors::Result;

/// The page of the screens with a document of a public wiki drawn in it, for whoever runs no
/// script: `pages.page` of the TypeScript. `path` is nothing for the first page, and
/// `accept_language` is the header of the request. Answers nothing until this module is
/// ported, and [`crate::web`] then sends the page of the screens alone.
///
/// # Errors
/// When the database refuses, once this is ported.
#[allow(clippy::unused_async)]
pub async fn page(_state: &AppState, _index: &str, _path: Option<&str>, _accept_language: Option<&str>) -> Result<Option<String>> {
    Ok(None)
}

/// The addresses of this module. None until `apps/server/src/public.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
