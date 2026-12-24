//! The documents as files: the path of a document is already the path of a file, and its
//! content is already the file, apart from an image and a file, which the wiki holds in base64.
//! It also writes them as one zip.
//!
//! **Not built yet.** This file is the place of `apps/server/src/files.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `GET /api/export`
//!
//! It needs: nothing, and for the address `view`. `wiki` calls it for the bytes of a document.
//! It needs a crate that writes a zip. Its tests: `apps/server/test/files.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/files.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
