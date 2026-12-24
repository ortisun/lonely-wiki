//! The answers of the handlers, written as Hono writes them for `apps/server/src/app.ts`:
//! `c.json`, `c.text` and `c.html`, with the same header `Content-Type`.

use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use lonely_wiki_core::js::stringify;
use serde::Serialize;

use crate::errors::Error;

/// A value as JSON, with the status 200: `c.json(value)`. The text is the one that
/// `JSON.stringify` writes, so a whole number that the database gives as a fraction is `1`
/// and not `1.0`.
///
/// ```
/// use lonely_wiki_server::reply::json;
/// let response = json(&serde_json::json!({ "views": 3.0 }));
/// assert_eq!(response.status(), 200);
/// assert_eq!(response.headers()["content-type"], "application/json");
/// ```
pub fn json(value: &impl Serialize) -> Response {
    match serde_json::to_value(value) {
        Ok(value) => (StatusCode::OK, [(CONTENT_TYPE, HeaderValue::from_static("application/json"))], stringify(&value)).into_response(),
        Err(error) => Error::from(error).into_response(),
    }
}

/// Plain words, with a status: `c.text(words, status)`.
pub fn text(status: u16, words: impl Into<String>) -> Response {
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, [(CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=UTF-8"))], words.into()).into_response()
}

/// A page, with the status 200: `c.html(page)`.
pub fn html(page: impl Into<String>) -> Response {
    (StatusCode::OK, [(CONTENT_TYPE, HeaderValue::from_static("text/html; charset=UTF-8"))], page.into()).into_response()
}
