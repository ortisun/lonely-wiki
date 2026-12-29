//! The HTTP application: every address of the wiki, and what stands in front of all of them.
//!
//! A request passes, in this order: the headers that every answer gets, the limit of 24 MiB
//! of a body, the check that a request that writes comes from the screens and the sign-in
//! ([`crate::auth::guard`]), and then the address of a module, or [`crate::web::fallback`].

use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::{
    CONTENT_LENGTH, CONTENT_SECURITY_POLICY, CONTENT_TYPE, REFERRER_POLICY, TRANSFER_ENCODING, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderValue, Method, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use tower::ServiceExt as _;

use crate::db::Queries;
use crate::errors::{Error, Result};
use crate::input::MOST_BYTES;
use crate::state::AppState;
use crate::{
    auth, comments, example, favorites, files, guides, highlights, mail, markdown, mcp, meaning, mentions, merge, mermaid, mirror, notices,
    oidc, principals, public, reads, related, reply, settings, shell, sources, store, stories, together, view, web, webhooks, wiki,
};

/// The application of a server.
///
/// # Errors
/// When `DRAWIO_URL` is not an address, since the policy of every page names its origin.
pub fn app(state: AppState) -> Result<Router> {
    observed(state, None)
}

/// Make the server with an optional telemetry layer inside path matching.
///
/// # Errors
/// An invalid draw.io address prevents the page security policy from being built.
pub fn observed(state: AppState, telemetry: Option<std::sync::Arc<crate::telemetry::Telemetry>>) -> Result<Router> {
    let policy = policy(state.config().drawio.as_deref())?;
    let routes = Router::new()
        .route("/health", get(health))
        .merge(principals::routes::routes())
        // One line for each module, in the order of the alphabet. A module declares its
        // addresses in its own `routes`.
        .merge(crate::assistant::routes())
        .merge(crate::assistant::admin::routes())
        .merge(comments::routes())
        .merge(example::routes())
        .merge(favorites::routes())
        .merge(files::routes())
        .merge(guides::routes())
        .merge(highlights::routes())
        .merge(mail::routes())
        .merge(markdown::routes())
        .merge(mcp::routes())
        .merge(meaning::routes())
        .merge(mentions::routes())
        .merge(merge::routes())
        .merge(mermaid::routes())
        .merge(mirror::routes())
        .merge(notices::routes())
        .merge(oidc::routes())
        .merge(public::routes())
        .merge(reads::routes())
        .merge(related::routes())
        .merge(settings::routes())
        .merge(shell::routes())
        .merge(sources::routes())
        .merge(store::routes())
        .merge(stories::routes())
        .merge(crate::study::routes())
        .merge(crate::notes::routes())
        .merge(crate::rooms::routes())
        .merge(together::routes())
        .merge(view::routes())
        .merge(webhooks::routes())
        .merge(wiki::routes())
        .fallback(web::fallback)
        .method_not_allowed_fallback(web::fallback);
    let routes = routes
        .layer(middleware::from_fn_with_state(state.clone(), auth::guard))
        .layer(middleware::from_fn(limit))
        .layer(middleware::from_fn_with_state(policy, headers))
        .with_state(state);
    let routes = match telemetry {
        Some(t) => routes.layer(middleware::from_fn_with_state(t, crate::telemetry::observe)),
        None => routes,
    };
    // The address is read as Hono reads it before any of the above looks for it. A layer of
    // the router runs after the address was found, so this stands outside the router.
    Ok(Router::new().fallback(move |mut request: Request| {
        if let Some(uri) = plain(request.uri()) {
            *request.uri_mut() = uri;
        }
        routes.clone().oneshot(request)
    }))
}

/// The address as Hono reads it: it finds an address after `decodeURI`, so `/api/%61ccess` is
/// `/api/access` for it. An escape of a letter, a digit or a mark that an address may hold as
/// it is becomes that character here, and every other escape stays as it is written, for the
/// handler to read. `None` when nothing changes.
fn plain(uri: &Uri) -> Option<Uri> {
    let path = uri.path();
    if !path.contains('%') {
        return None;
    }
    let bytes = path.as_bytes();
    let mut written = String::with_capacity(path.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = (bytes[at] == b'%')
            .then(|| path.get(at + 1..at + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok()))
            .flatten()
            .filter(|byte| byte.is_ascii_alphanumeric() || b"-._~!*'()".contains(byte));
        if let Some(byte) = escaped {
            written.push(char::from(byte));
            at += 3;
        } else {
            // A path is ASCII: `http` refuses any other byte in it.
            written.push(char::from(bytes[at]));
            at += 1;
        }
    }
    if written == path {
        return None;
    }
    if let Some(query) = uri.query() {
        written.push('?');
        written.push_str(query);
    }
    let mut parts = uri.clone().into_parts();
    parts.path_and_query = Some(written.parse().ok()?);
    Uri::from_parts(parts).ok()
}

/// Only this server, and the draw.io of the installation in a frame: opening a page never
/// tells another site that someone read it.
fn policy(drawio: Option<&str>) -> Result<HeaderValue> {
    let origin = match drawio.filter(|address| !address.is_empty()) {
        Some(address) => url::Url::parse(address)
            .map_err(|error| Error::internal(format!("DRAWIO_URL is not an address: {error}")))?
            .origin()
            .ascii_serialization(),
        None => String::new(),
    };
    let frames = format!("frame-src 'self' {origin}");
    let policy = [
        "default-src 'self'",
        "script-src 'self' 'wasm-unsafe-eval'",
        "style-src 'self' 'unsafe-inline'",
        "img-src 'self' data: blob:",
        "font-src 'self' data:",
        "connect-src 'self' data: blob:",
        "worker-src 'self' blob:",
        frames.trim(),
        "object-src 'none'",
        "base-uri 'none'",
        "form-action 'self'",
        "frame-ancestors 'none'",
    ]
    .join("; ");
    HeaderValue::from_str(&policy).map_err(Error::internal)
}

/// The headers of every answer. A handler that sets its own policy, as the one of a story
/// does, keeps it.
async fn headers(State(policy): State<HeaderValue>, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("same-origin"));
    if !headers.contains_key(CONTENT_SECURITY_POLICY) {
        headers.insert(CONTENT_SECURITY_POLICY, policy);
    }
    response
}

/// A body is at most 24 MiB: `bodyLimit` of Hono. A request that says its length is refused by
/// it. One that does not is read here, up to the limit, before anyone looks at who sent it.
async fn limit(request: Request, next: Next) -> Response {
    if request.method() == Method::GET || request.method() == Method::HEAD {
        return next.run(request).await;
    }
    let said = request
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok())
        .map(|length| length.trim().parse::<u64>().unwrap_or(0));
    if let (Some(length), false) = (said, request.headers().contains_key(TRANSFER_ENCODING)) {
        if length > MOST_BYTES as u64 {
            return Error::TooLarge.into_response();
        }
        return next.run(request).await;
    }
    let (parts, body) = request.into_parts();
    match axum::body::to_bytes(body, MOST_BYTES).await {
        Ok(bytes) => next.run(Request::from_parts(parts, Body::from(bytes))).await,
        Err(_) => Error::TooLarge.into_response(),
    }
}

/// For whatever watches the server: it answers only when the database does.
async fn health(State(state): State<AppState>) -> Result<Response> {
    state.db().query("select 1", &[]).await?;
    // Hono answers a text with no status and no header of its own through a shorter way, and
    // the kind of the answer is then written without the space.
    let mut response = reply::text(200, "ok");
    response.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("text/plain;charset=UTF-8"));
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_draw_io_of_the_installation_in_the_policy() {
        let without = policy(None).unwrap();
        assert_eq!(
            without,
            "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self' data: blob:; worker-src 'self' blob:; frame-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'"
        );
        let with = policy(Some("https://draw.example.com:8443/app/?x=1")).unwrap();
        assert!(with.to_str().unwrap().contains("; frame-src 'self' https://draw.example.com:8443; "));
        assert!(policy(Some("http://localhost:8080")).unwrap().to_str().unwrap().contains("frame-src 'self' http://localhost:8080;"));
        assert!(policy(Some("not an address")).is_err());
    }

    #[test]
    fn reads_an_address_as_hono_does() {
        let read = |address: &str| plain(&address.parse().unwrap()).map(|uri| uri.to_string());
        assert_eq!(read("/api/access"), None);
        assert_eq!(read("/api/%61ccess?x=%61"), Some("/api/access?x=%61".to_owned()));
        assert_eq!(read("/%61pi/%2E%2e/%7Ex"), Some("/api/../~x".to_owned()));
        // What an address does not hold as it is stays escaped: a bar, a space, a letter with an accent.
        assert_eq!(read("/w/a%2Fb%20c%C3%A9.md"), None);
        assert_eq!(read("/w/%41%2Fb%20c%C3%A9.md"), Some("/w/A%2Fb%20c%C3%A9.md".to_owned()));
        // An escape that is cut or is not a number is left for whoever reads the path.
        assert_eq!(read("/x%4"), None);
        assert_eq!(read("/x%zz%41"), Some("/x%zzA".to_owned()));
        assert_eq!(read("/%E0%A4%A"), None);
    }
}
