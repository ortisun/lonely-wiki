//! Sign-in with an identity provider, by OpenID Connect: the authorization code flow with PKCE.
//! The provider says who someone is. The wiki says what they may do, in Access, as before.
//!
//! **Not built yet.** This file is the place of `apps/server/src/oidc.ts` in the Rust server. It
//! is ported by editing this file, its tests and the dependencies of `Cargo.toml`, and nothing
//! else: the module is declared in `lib.rs` and its addresses are merged into the application
//! already. See `docs/server-in-rust.md`.
//!
//! The addresses that this module owns, as `apps/server/src/app.ts` declares them:
//!
//! *   `GET /api/oidc/start, open without a sign-in`
//! *   `GET /api/oidc/callback, open without a sign-in`
//!
//! It needs: only the foundation: [`crate::principals::Principals::sign_in`] is built. Planned crates: `jsonwebtoken`, and `reqwest` with rustls. Its tests: `apps/server/test/oidc.test.ts`.

use axum::Router;

use crate::state::AppState;

/// The addresses of this module. None until `apps/server/src/oidc.ts` is ported.
pub fn routes() -> Router<AppState> {
    Router::new()
}
