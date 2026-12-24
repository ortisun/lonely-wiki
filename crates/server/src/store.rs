//! Where the bytes of images and files are kept. Without a storage they stay in the database,
//! in base64. With one, each file goes to a bucket of S3 or of any service that speaks its
//! language, under the fingerprint of its bytes.
//!
//! **Not built yet.** This file is the place of `apps/server/src/store.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! It has no address of its own.
//!
//! It needs: only the foundation. Planned crate: `reqwest` with rustls, and the signature of S3 written with `hmac` and `sha2`. Its tests: `apps/server/test/store.test.ts`.

use axum::Router;

use crate::state::AppState;

/// What the server says when it starts, when the bytes are kept in a bucket. Nothing until
/// this module is ported: the line `Images and files are kept at ...` of `main.ts`.
#[must_use]
pub fn note(_state: &AppState) -> Option<String> {
    None
}

/// The addresses of this module. None until `apps/server/src/store.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
