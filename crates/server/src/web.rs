//! The built screens, and what answers an address that nothing else does. Ports the handler
//! `/*` of `apps/server/src/app.ts`, its catch-all `/api/*`, and the 404 of Hono.
//!
//! A file of `apps/web/dist` is sent when its extension is one that the screens have. Any
//! other address is a page of the screens, so it gets `index.html`, which then draws the
//! page: `/w/...` is always a page of the wiki, whatever its extension.

use std::path::Path;

use axum::extract::State;
use axum::http::header::{ACCEPT_LANGUAGE, CACHE_CONTROL, CONTENT_TYPE, VARY};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use lonely_wiki_core::js::decode_uri_component;

use crate::auth::header;
use crate::errors::{Error, Result};
use crate::state::AppState;
use crate::{public, reply};

/// The kinds of file that the screens are made of, by extension: `TYPES` of the TypeScript.
const TYPES: [(&str, &str); 9] = [
    (".html", "text/html; charset=utf-8"),
    (".js", "text/javascript; charset=utf-8"),
    (".css", "text/css; charset=utf-8"),
    (".svg", "image/svg+xml"),
    (".woff2", "font/woff2"),
    (".woff", "font/woff"),
    (".ttf", "font/ttf"),
    (".json", "application/json"),
    (".png", "image/png"),
];

/// `path.posix.normalize` of Node for a path that starts with `/`: no `.`, no `..`, no `//`.
fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    let mut normal = format!("/{}", parts.join("/"));
    if path.ends_with('/') && !parts.is_empty() {
        normal.push('/');
    }
    normal
}

/// `path.extname` of Node: from the last `.` of the last name, when that is not its first
/// character.
fn extname(path: &str) -> &str {
    let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    match name.rfind('.') {
        Some(place) if place > 0 => &name[place..],
        _ => "",
    }
}

/// What answers when no address of a module does: `app.all("/api/*")`, `app.get("/*")`, and
/// the 404 of Hono for the rest.
pub async fn fallback(State(state): State<AppState>, method: Method, uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path();
    if path == "/api" || path.starts_with("/api/") {
        return Error::wiki(404, "There is no such address in the API.").into_response();
    }
    if method != Method::GET && method != Method::HEAD {
        return reply::text(404, "404 Not Found");
    }
    screens(&state, path, &headers).await.unwrap_or_else(IntoResponse::into_response)
}

async fn screens(state: &AppState, path: &str, headers: &HeaderMap) -> Result<Response> {
    let decoded =
        decode_uri_component(path).ok_or_else(|| Error::internal(format!("The address `{path}` has an escape that is not one.")))?;
    let normal = normalize(&decoded);
    let asked = normal.trim_start_matches('/');
    let web = &state.config().web;
    let kind = TYPES.iter().find(|(extension, _)| *extension == extname(asked)).map(|(_, kind)| *kind);
    // `/w/…` is always a page of the wiki, whatever its extension.
    if let Some(kind) = kind
        && !asked.starts_with("w/")
        && !asked.starts_with("..")
        && let Some(bytes) = file(&web.join(asked)).await?
    {
        let cache = if asked.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
        return Ok((
            StatusCode::OK,
            [(CONTENT_TYPE, HeaderValue::from_static(kind)), (CACHE_CONTROL, HeaderValue::from_static(cache))],
            bytes,
        )
            .into_response());
    }
    if asked.starts_with("assets/") || asked.starts_with("excalidraw/") {
        return Ok(reply::text(404, "Not found"));
    }
    let index = tokio::fs::read_to_string(web.join("index.html")).await.unwrap_or_default();
    if index.is_empty() {
        return Ok(reply::text(503, "The screens are not built. Run `pnpm build`."));
    }
    // A document of a public wiki goes drawn in the page, for whoever runs no script. The few
    // words around it are in the language that the browser asks for first, as the screens are.
    let document = if asked.is_empty() || asked.starts_with("w/") {
        let page = if asked.is_empty() { None } else { Some(&asked[2..]) };
        public::page(state, &index, page, header(headers, ACCEPT_LANGUAGE.as_str())).await?
    } else {
        None
    };
    let mut response = reply::html(document.clone().unwrap_or(index));
    response.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    if document.is_some() {
        response.headers_mut().insert(VARY, HeaderValue::from_static("Accept-Language"));
    } else {
        // The page of the screens alone says nothing, so no search engine keeps it.
        response.headers_mut().insert("x-robots-tag", HeaderValue::from_static("noindex"));
    }
    Ok(response)
}

/// The bytes of a file, or nothing when there is no such file.
async fn file(path: &Path) -> Result<Option<Vec<u8>>> {
    match tokio::fs::metadata(path).await {
        Ok(_) => Ok(Some(tokio::fs::read(path).await?)),
        Err(_) => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_path_as_node_does() {
        // What `path.posix.normalize` and `path.extname` of Node 26 answer for the same texts.
        for (path, normal) in [
            ("/", "/"),
            ("/a/b", "/a/b"),
            ("/a//b/", "/a/b/"),
            ("/a/./b/../c", "/a/c"),
            ("/../../etc/passwd", "/etc/passwd"),
            ("/a/..", "/"),
            ("/a/../", "/"),
            ("//x", "/x"),
        ] {
            assert_eq!(normalize(path), normal, "{path}");
        }
        for (path, extension) in [
            ("index.html", ".html"),
            ("assets/app.min.js", ".js"),
            ("w/Notes.md", ".md"),
            (".html", ""),
            ("a/.hidden", ""),
            ("a.b/c", ""),
            ("name.", "."),
            ("a/b.js/", ".js"),
            ("", ""),
        ] {
            assert_eq!(extname(path), extension, "{path}");
        }
    }
}
