//! The layer for agents: the same operations as the screens, as tools of the Model Context
//! Protocol. A tool appears only when the role of the agent allows it, and every call is kept.
//! The module holds the tools and the part of the packages `@modelcontextprotocol/sdk` and
//! `zod` that the Node server ran them on.
//!
//! The address that this module owns:
//!
//! *   `ALL /mcp`, which reads the token itself and is not under `/api/`
//!
//! # Who may ask
//!
//! Whoever sends `Authorization: Bearer <token>` with the token of an access that is not
//! revoked, or of a session that has not ended. Nothing else opens the address: no cookie, and
//! no visitor of a public wiki. The answer without it is 401, before anything else of the
//! request is read. The role of the access then decides which tools exist for it
//! ([`tools`]), and its view of the wiki decides what each tool reads and writes.
//!
//! # How it is built
//!
//! The Node server gave the work to the SDK of the protocol. This server writes the protocol
//! out over `serde_json`, in four parts, because a client that spoke to the Node server must
//! get the same answers and no crate answers as the SDK does (`docs/server-in-rust.md` has the
//! comparison with `rmcp`):
//!
//! *   this file is the transport, `WebStandardStreamableHTTPServerTransport` of the SDK as
//!     the Node server set it up: no session, and one answer in JSON for each POST;
//! *   [`protocol`] is the messages and the methods;
//! *   [`zod`] is what a value must be, the words of a refusal, and the JSON Schema of a tool;
//! *   [`json`] and [`moment`] read JSON and a moment as JavaScript does.
//!
//! # Limits
//!
//! A body is at most 4 MiB ([`MOST_BODY`]) and a batch at most 100 messages
//! ([`protocol::MOST_MESSAGES`]), as in the SDK. A body is nested at most 128 deep, which is a
//! limit of this server only. The text of a document in an answer is cut at 200,000 units of
//! UTF-16, as a text of JavaScript is counted.

mod json;
mod moment;
mod protocol;
mod tools;
mod zod;

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::header::{ALLOW, CACHE_CONTROL, CONNECTION, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use futures_util::stream;
use http_body_util::BodyExt as _;
use lonely_wiki_core::js::trim;
use tokio::sync::mpsc;
use tokio::time::{Instant, interval_at};

use self::json::{Js, quoted};
use self::protocol::{Answers, Reply, VERSIONS};
use self::tools::Layer;
use crate::errors::{Error, Result};
use crate::principals::Principal;
use crate::state::AppState;
use crate::{meaning, view};

/// The most bytes of the body of a request: `DEFAULT_MAX_REQUEST_BODY_SIZE` of the SDK.
pub const MOST_BODY: usize = 4 * 1024 * 1024;

/// How often an open stream is told that the server is still there: `DEFAULT_SSE_KEEP_ALIVE_MS`.
const KEEP_ALIVE: Duration = Duration::from_secs(15);

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    // Every method comes here, as with `app.all` of Hono: the transport refuses those that it
    // does not have, after the token was read.
    Router::new().route("/mcp", any(serve))
}

/// A header as `Headers.get` of JavaScript gives it: its values joined with a comma, each
/// without the white space at its ends, and each byte read as one character.
fn said(headers: &HeaderMap, name: &str) -> Option<String> {
    let mut values = headers.get_all(name).iter().map(|value| {
        let text: String = value.as_bytes().iter().map(|byte| char::from(*byte)).collect();
        text.trim_matches([' ', '\t', '\r', '\n']).to_owned()
    });
    let first = values.next()?;
    Some(values.fold(first, |mut all, next| {
        all.push_str(", ");
        all.push_str(&next);
        all
    }))
}

/// The token of the request: what follows `Bearer ` in `Authorization`, in any case of the
/// word: what `/^Bearer (.+)$/i` finds.
fn token(headers: &HeaderMap) -> Option<String> {
    let value = said(headers, "authorization")?;
    let (word, token) = (value.get(..7)?, value.get(7..)?);
    (word.eq_ignore_ascii_case("bearer ") && !token.is_empty()).then(|| token.to_owned())
}

async fn serve(State(state): State<AppState>, request: Request) -> Result<Response> {
    // Keep this path out of the browser fallback even when the transport is off.
    if !crate::assistant::admin::load(&state).await?.mcp(&state) {
        return Err(Error::wiki(404, "MCP is disabled."));
    }
    let (parts, body) = request.into_parts();
    let agent = match token(&parts.headers) {
        Some(token) => state.principals().by_token(&token).await?,
        None => None,
    };
    let Some(agent) = agent else { return Err(Error::wiki(401, "Send the token of an agent as `Authorization: Bearer <token>`.")) };
    if parts.method == Method::POST {
        post(&state, agent, &parts.headers, body).await
    } else if parts.method == Method::GET {
        Ok(get(&parts.headers))
    } else if parts.method == Method::DELETE {
        // There is no session to end.
        Ok(version(&parts.headers).unwrap_or_else(|| StatusCode::OK.into_response()))
    } else {
        let mut refused = refuse(405, -32000, "Method not allowed.");
        refused.headers_mut().insert(ALLOW, HeaderValue::from_static("GET, POST, DELETE"));
        Ok(refused)
    }
}

/// What the transport answers to a request that it refuses: `createJsonErrorResponse`.
fn refuse(status: u16, code: i32, message: &str) -> Response {
    let body = format!("{{\"jsonrpc\":\"2.0\",\"error\":{{\"code\":{code},\"message\":{}}},\"id\":null}}", quoted(message));
    answer(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), body)
}

fn answer(status: StatusCode, body: String) -> Response {
    (status, [(CONTENT_TYPE, HeaderValue::from_static("application/json"))], body).into_response()
}

/// Refuses a request that names a version of the protocol that the SDK does not speak:
/// `validateProtocolVersion`. A request that names none is taken.
fn version(headers: &HeaderMap) -> Option<Response> {
    let asked = said(headers, "mcp-protocol-version")?;
    (!VERSIONS.contains(&asked.as_str())).then(|| {
        refuse(400, -32000, &format!("Bad Request: Unsupported protocol version: {asked} (supported versions: {})", VERSIONS.join(", ")))
    })
}

/// A character of a token of HTTP: what a kind of content and the name of a parameter are made of.
fn in_token(character: char) -> bool {
    character.is_ascii_alphanumeric() || "!#$%&'*+.^_`|~-".contains(character)
}

/// The length of one parameter at the start of a text, `; name=value`, as the package
/// `content-type` reads it. Nothing when the text does not start with one.
fn parameter(rest: &[char]) -> Option<usize> {
    let mut at = 0;
    let spaces = |at: &mut usize| {
        while rest.get(*at) == Some(&' ') {
            *at += 1;
        }
    };
    let word = |at: &mut usize| {
        let start = *at;
        while rest.get(*at).is_some_and(|character| in_token(*character)) {
            *at += 1;
        }
        *at > start
    };
    if rest.first() != Some(&';') {
        return None;
    }
    at += 1;
    spaces(&mut at);
    if !word(&mut at) {
        return None;
    }
    spaces(&mut at);
    if rest.get(at) != Some(&'=') {
        return None;
    }
    at += 1;
    spaces(&mut at);
    if rest.get(at) == Some(&'"') {
        at += 1;
        loop {
            match *rest.get(at)? {
                '"' => break,
                '\\' if rest.get(at + 1).is_some_and(|next| matches!(next, '\u{b}' | ' '..='\u{ff}')) => at += 2,
                '\u{b}' | ' ' | '!' | '#'..='[' | ']'..='~' | '\u{80}'..='\u{ff}' => at += 1,
                _ => return None,
            }
        }
        at += 1;
    } else if !word(&mut at) {
        return None;
    }
    spaces(&mut at);
    Some(at)
}

/// Whether a `Content-Type` is JSON: `isJsonContentType` of the SDK, which reads the kind
/// before the first semicolon and never looks for the word inside the header.
fn is_json(header: &str) -> bool {
    const JSON: &str = "application/json";
    let Some((kind, _)) = header.split_once(';') else { return trim(header).eq_ignore_ascii_case(JSON) };
    if !trim(kind).eq_ignore_ascii_case(JSON) {
        return false;
    }
    let characters: Vec<char> = header.chars().collect();
    let mut at = kind.chars().count();
    while let Some(length) = parameter(&characters[at..]) {
        at += length;
    }
    // With parameters that are not parameters, the SDK takes the kind when no comma follows
    // it: a comma would be a second kind.
    at == characters.len() || !characters.iter().skip(JSON.len()).any(|character| *character == ',')
}

/// Whether the header `Content-Length` says more than the limit: `Number(header) > limit`.
fn says_too_much(headers: &HeaderMap) -> bool {
    said(headers, "content-length").is_some_and(|length| {
        let length = trim(&length);
        !length.is_empty()
            && length.bytes().all(|byte| byte.is_ascii_digit())
            && length.parse::<usize>().map_or(true, |length| length > MOST_BODY)
    })
}

/// How long the rest of a refused body is read for.
const DRAINS: Duration = Duration::from_secs(30);

/// Reads what is left of a body and keeps none of it. A request that is refused for its
/// headers is answered at once, and its body is still taken beside the answer: a connection
/// that is closed while the client still writes loses the refusal, and the client sees a
/// broken connection instead. The body is at most the 24 MiB that the application lets in,
/// and it is read for at most [`DRAINS`].
async fn drain(mut body: Body) {
    while let Some(Ok(_)) = body.frame().await {}
}

/// A POST: the messages of a client. `handlePostRequest` of the transport.
async fn post(state: &AppState, agent: Principal, headers: &HeaderMap, body: Body) -> Result<Response> {
    let accepts = |kind: &str| said(headers, "accept").is_some_and(|accept| accept.contains(kind));
    let too_large = || refuse(413, -32000, &format!("Payload Too Large: Request body must not exceed {MOST_BODY} bytes"));
    let refused = if !accepts("application/json") || !accepts("text/event-stream") {
        Some(refuse(406, -32000, "Not Acceptable: Client must accept both application/json and text/event-stream"))
    } else if !said(headers, "content-type").is_some_and(|kind| is_json(&kind)) {
        Some(refuse(415, -32000, "Unsupported Media Type: Content-Type must be application/json"))
    } else if says_too_much(headers) {
        Some(too_large())
    } else {
        None
    };
    if let Some(refused) = refused {
        tokio::spawn(tokio::time::timeout(DRAINS, drain(body)));
        return Ok(refused);
    }
    let Ok(bytes) = axum::body::to_bytes(body, MOST_BODY).await else { return Ok(too_large()) };
    // `TextDecoder`: a byte that is not UTF-8 is U+FFFD, and one mark of byte order in front is left out.
    let text = String::from_utf8_lossy(&bytes);
    let Some(read) = json::parse(text.strip_prefix('\u{feff}').unwrap_or(&text)) else {
        return Ok(refuse(400, -32700, "Parse error: Invalid JSON"));
    };
    let messages = match read {
        Js::List(messages) => {
            if messages.len() > protocol::MOST_MESSAGES {
                let most = protocol::MOST_MESSAGES;
                return Ok(refuse(400, -32600, &format!("Invalid Request: Batch must not exceed {most} messages")));
            }
            messages
        }
        one => vec![one],
    };
    if !messages.iter().all(protocol::is_message) {
        return Ok(refuse(400, -32700, "Parse error: Invalid JSON-RPC message"));
    }
    if messages.iter().any(protocol::is_initialize) {
        if messages.len() > 1 {
            return Ok(refuse(400, -32600, "Invalid Request: Only one initialization request is allowed"));
        }
    } else if let Some(refused) = version(headers) {
        return Ok(refused);
    }
    if !messages.iter().any(protocol::is_request) {
        // Notifications and answers: the server has nothing to say.
        return Ok(StatusCode::ACCEPTED.into_response());
    }
    let asked = protocol::plan(&messages, &agent, meaning::of(state).is_some());
    let mut answers = Answers::of(&asked);

    // The tools start before any answer is written, as in the SDK, and each one runs to its
    // end beside this request: its call is kept even when the client has left, when another
    // request answered for its id, and when a notification cancelled it.
    let calls: Vec<(usize, &'static tools::Tool, serde_json::Value)> = asked
        .iter()
        .enumerate()
        .filter_map(|(place, one)| match &one.reply {
            Reply::Tool(tool, arguments) => Some((place, *tool, arguments.clone())),
            Reply::Now(..) => None,
        })
        .collect();
    let (tell, mut told) = mpsc::unbounded_channel::<(usize, String)>();
    if !calls.is_empty() {
        let layer = Arc::new(Layer { state: state.clone(), view: view::of(state, agent).await? });
        for (place, tool, arguments) in calls {
            let (layer, tell) = (Arc::clone(&layer), tell.clone());
            tokio::spawn(async move {
                let ran = tokio::spawn(async move { tools::call(&layer, tool, &arguments).await });
                // A tool that stopped without an answer failed, and says so.
                let result = ran.await.unwrap_or_else(|_| tools::failed());
                // Nobody listens when the request was answered already or the client left.
                let _ = tell.send((place, result));
            });
        }
    }
    drop(tell);

    let done = |body: String| Ok(answer(StatusCode::OK, body));
    for place in protocol::at_once(&asked) {
        let one = &asked[place];
        if let (false, Reply::Now(_, answer)) = (one.cancelled, &one.reply)
            && let Some(body) = answers.put(&one.id, answer.clone())
        {
            return done(body);
        }
    }
    while let Some((place, result)) = told.recv().await {
        let one = &asked[place];
        if !one.cancelled
            && let Some(body) = answers.put(&one.id, one.id.result(&result))
        {
            return done(body);
        }
    }
    // A request of the batch was cancelled by a notification of the same batch, so its id
    // gets no answer, and the SDK answers the HTTP request only when every id has one: it
    // never answers this one. The request ends when the client leaves.
    std::future::pending().await
}

/// A GET: the stream on which a server would send what it has to say by itself. This server
/// never says anything by itself, so the stream only carries the sign that it is there.
/// `handleGetRequest` of the transport.
fn get(headers: &HeaderMap) -> Response {
    if !said(headers, "accept").is_some_and(|accept| accept.contains("text/event-stream")) {
        return refuse(406, -32000, "Not Acceptable: Client must accept text/event-stream");
    }
    if let Some(refused) = version(headers) {
        return refused;
    }
    let ticks = stream::unfold(interval_at(Instant::now() + KEEP_ALIVE, KEEP_ALIVE), |mut clock| async move {
        clock.tick().await;
        Some((Ok::<_, Infallible>(Bytes::from_static(b": keepalive\n\n")), clock))
    });
    let headers = [
        (CONTENT_TYPE, HeaderValue::from_static("text/event-stream")),
        (CACHE_CONTROL, HeaderValue::from_static("no-cache, no-transform")),
        (CONNECTION, HeaderValue::from_static("keep-alive")),
        (axum::http::HeaderName::from_static("x-accel-buffering"), HeaderValue::from_static("no")),
    ];
    (StatusCode::OK, headers, Body::from_stream(ticks)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_kind_of_content_as_the_sdk_does() {
        for json in [
            "application/json",
            "APPLICATION/JSON",
            "application/json; charset=utf-8",
            "application/json;charset=\"utf-8\"; a=b",
            "application/json;",
            "application/json; charset",
            " application/json ;charset=utf-8",
        ] {
            assert!(is_json(json), "{json}");
        }
        for other in [
            "",
            "text/plain",
            "application/json, text/plain",
            "application/json; a, text/plain",
            "application/json-patch+json",
            "application/vnd.api+json",
            "application/json x; a=b",
            "text/plain; a=application/json",
        ] {
            assert!(!is_json(other), "{other}");
        }
    }

    #[test]
    fn reads_the_token_after_the_word() {
        let with = |value: &'static str| {
            let mut headers = HeaderMap::new();
            headers.insert("authorization", HeaderValue::from_static(value));
            token(&headers)
        };
        assert_eq!(with("Bearer abc").as_deref(), Some("abc"));
        assert_eq!(with("bEARER abc def").as_deref(), Some("abc def"));
        assert_eq!(with("Bearer "), None);
        assert_eq!(with("Bearer"), None);
        assert_eq!(with("Basic abc"), None);
        assert_eq!(token(&HeaderMap::new()), None);
    }

    #[test]
    fn joins_a_header_that_is_sent_twice() {
        let mut headers = HeaderMap::new();
        headers.append("accept", HeaderValue::from_static(" application/json"));
        headers.append("accept", HeaderValue::from_static("text/event-stream\t"));
        assert_eq!(said(&headers, "accept").as_deref(), Some("application/json, text/event-stream"));
        assert_eq!(said(&headers, "content-type"), None);
    }

    #[test]
    fn knows_a_length_that_is_too_much() {
        let with = |value: &'static str| {
            let mut headers = HeaderMap::new();
            headers.insert("content-length", HeaderValue::from_static(value));
            says_too_much(&headers)
        };
        assert!(!with("4194304"));
        assert!(with("4194305"));
        assert!(with("99999999999999999999999999"));
        assert!(!with("many"));
        assert!(!says_too_much(&HeaderMap::new()));
    }
}
