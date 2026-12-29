//! Who a request comes from: what stands before the addresses. The check that a request that
//! writes comes from the screens, the sign-in ([`guard`]), the cookies, the helpers `number`,
//! `person` and `over_https`, and [`query`], which reads a value of the question of an address
//! for every module, as `c.req.query` of Hono read it for the Node server.
//!
//! Every address under `/api/`, `/render/` and `/raw/` asks for a sign-in, but the few that
//! [`OPEN`] lists. An address that a module adds is closed without a line here.

use axum::extract::{FromRequestParts, Request, State};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, COOKIE, HOST, ORIGIN, SET_COOKIE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use wiki_pp_core::js::{decode_uri_component, encode_uri_component, is_space};

use crate::errors::{Error, Result};
use crate::principals::{Kind, Principal, SESSION_COOKIE};
use crate::state::AppState;

/// The addresses under `/api/` that answer without a sign-in: the ones that sign in.
pub const OPEN: [(&str, &str); 7] = [
    ("POST", "/api/session"),
    ("POST", "/api/session/firebase"),
    ("POST", "/api/session/code"),
    ("GET", "/api/sign-in"),
    ("POST", "/api/forgot"),
    ("GET", "/api/oidc/start"),
    ("GET", "/api/oidc/callback"),
];

/// Whether a path is the folder itself or something under it: `/api/*` of Hono.
fn under(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// What a visitor of a public wiki may ask for with GET. Anything else answers as it does to
/// a stranger.
fn for_visitors(path: &str) -> bool {
    let one = |rest: &str| !rest.is_empty() && !rest.contains('/');
    matches!(path, "/api/me" | "/api/documents" | "/api/document" | "/api/search" | "/api/graph" | "/api/story" | "/api/notes")
        || path.strip_prefix("/api/notes/").is_some_and(one)
        || path.strip_prefix("/render/").is_some_and(one)
        || path.strip_prefix("/raw/").is_some_and(one)
}

/// The text of a header, or nothing when it is absent or is not text.
#[must_use]
pub fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

/// The token after `Bearer ` in the header `Authorization`, in any case of the word.
#[must_use]
pub fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = header(headers, AUTHORIZATION.as_str())?;
    let (word, token) = (value.get(..7)?, value.get(7..)?);
    (word.eq_ignore_ascii_case("bearer ") && !token.is_empty()).then_some(token)
}

/// The value of a cookie of the request, as `getCookie` of Hono reads it.
#[must_use]
pub fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let sent: Vec<&str> = headers.get_all(COOKIE).iter().filter_map(|value| value.to_str().ok()).collect();
    let sent = sent.join(", ");
    let blank = |text: &'_ str| -> String { text.trim_matches(|one: char| one == ' ' || one == '\t').to_owned() };
    for pair in sent.split(';') {
        let Some((key, value)) = pair.split_once('=') else { continue };
        if blank(key) != name {
            continue;
        }
        let mut value = blank(value);
        if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
            value = value[1..value.len() - 1].to_owned();
        }
        // What a cookie may hold: the visible characters but the quote, the comma, the semicolon and the backslash.
        if value.bytes().all(|byte| matches!(byte, b' ' | b'!' | b'#'..=b':' | b'<'..=b'[' | b']'..=b'~')) {
            return Some(decode_uri_component(&value).unwrap_or(value));
        }
    }
    None
}

/// Whether the browser reached the wiki over HTTPS. The server itself speaks HTTP, so it is
/// what the proxy in front of it says.
#[must_use]
pub fn over_https(headers: &HeaderMap) -> bool {
    header(headers, "x-forwarded-proto") == Some("https")
}

/// A cookie that the answer sets, as `setCookie` of Hono writes it: kept from scripts, and
/// sent only to this path.
#[must_use]
pub fn set_cookie(name: &str, value: &str, same_site: &str, path: &str, seconds: u32, secure: bool) -> HeaderValue {
    let secure = if secure { "; Secure" } else { "" };
    let written = format!("{name}={}; Max-Age={seconds}; Path={path}; HttpOnly{secure}; SameSite={same_site}", encode_uri_component(value));
    HeaderValue::from_str(&written).unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// A cookie that the answer takes away, as `deleteCookie` of Hono writes it.
#[must_use]
pub fn delete_cookie(name: &str, path: &str) -> HeaderValue {
    HeaderValue::from_str(&format!("{name}=; Max-Age=0; Path={path}")).unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// Adds a cookie to an answer. An answer may set several.
pub fn add_cookie(response: &mut Response, cookie: HeaderValue) {
    response.headers_mut().append(SET_COOKIE, cookie);
}

/// The cookie that holds a session, for a number of days.
#[must_use]
pub fn session_cookie(token: &str, days: u32, headers: &HeaderMap) -> HeaderValue {
    set_cookie(SESSION_COOKIE, token, "Strict", "/", 60 * 60 * 24 * days, over_https(headers))
}

/// The host of an address as JavaScript writes `new URL(address).host`: with the port, unless
/// it is the one of the scheme.
pub(crate) fn host_of(address: &str) -> Option<String> {
    let url = url::Url::parse(address).ok()?;
    let host = url.host_str().unwrap_or("");
    Some(url.port().map_or_else(|| host.to_owned(), |port| format!("{host}:{port}")))
}

/// The name of the machine in the header `Host`, without the port: the hostname of the
/// address that the browser shows. The second factor names the wiki by it.
#[must_use]
pub fn hostname(headers: &HeaderMap) -> String {
    let host = header(headers, HOST.as_str()).unwrap_or("localhost");
    url::Url::parse(&format!("http://{host}")).ok().and_then(|url| url.host_str().map(str::to_owned)).unwrap_or_else(|| host.to_owned())
}

/// The cookie authorizes the screens, so a request that writes must come from them.
fn from_the_wiki(method: &Method, headers: &HeaderMap) -> Result<()> {
    if method == Method::GET {
        return Ok(());
    }
    let json = header(headers, CONTENT_TYPE.as_str()).is_some_and(|kind| kind.starts_with("application/json"));
    let site = header(headers, "sec-fetch-site").filter(|site| !site.is_empty());
    let origin = header(headers, ORIGIN.as_str()).filter(|origin| !origin.is_empty());
    let elsewhere = match origin {
        None => false,
        // An origin that is not an address is an error of the server, as it is for Node.
        Some(origin) => {
            host_of(origin).ok_or_else(|| Error::internal(format!("The header Origin is not an address: {origin}")))?
                != header(headers, HOST.as_str()).unwrap_or("")
        }
    };
    if !json || site.is_some_and(|site| site != "same-origin") || elsewhere {
        return Err(Error::wiki(403, "The request does not come from the wiki."));
    }
    Ok(())
}

/// The middleware in front of every address: under `/api/` a request that writes comes from
/// the screens, and under `/api/`, `/render/` and `/raw/` someone signed in, or is a visitor of
/// a public wiki who only reads. Whoever it is, the handler reads them with [`User`].
pub async fn guard(State(state): State<AppState>, mut request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let api = under(&path, "/api");
    if api && let Err(refused) = from_the_wiki(request.method(), request.headers()) {
        return refused.into_response();
    }
    let open = OPEN.iter().any(|(method, address)| request.method().as_str() == *method && path == *address);
    if (api || under(&path, "/render") || under(&path, "/raw")) && !open {
        match signed_in(&state, request.method(), &path, request.headers()).await {
            Ok(user) => {
                request.extensions_mut().insert(user);
            }
            Err(refused) => return refused.into_response(),
        }
    }
    next.run(request).await
}

async fn signed_in(state: &AppState, method: &Method, path: &str, headers: &HeaderMap) -> Result<Principal> {
    let token = bearer(headers).map(str::to_owned).or_else(|| cookie(headers, SESSION_COOKIE)).filter(|token| !token.is_empty());
    let user = match token {
        Some(token) => state.principals().by_token(&token).await?,
        None => None,
    };
    if let Some(user) = user {
        return Ok(user);
    }
    if state.config().iam.api.is_some()
        && let Some(jwt) = bearer(headers)
        && jwt.matches('.').count() == 2
    {
        return crate::oidc::bearer(state, method, path, jwt).await;
    }
    // A visitor reads, and tells the wiki that a page was opened, which says nothing about who opened it.
    let open = if method == Method::GET { for_visitors(path) } else { method == Method::POST && path == "/api/read" };
    if open && state.principals().is_public().await? {
        return Ok(Principal::visitor());
    }
    Err(Error::wiki(401, "Sign in first."))
}

/// Who the request comes from: a person, an agent, or the visitor of a public wiki.
#[derive(Debug, Clone)]
pub struct User(pub Principal);

impl<S: Send + Sync> FromRequestParts<S> for User {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self> {
        // The guard put it there for every address that asks for a sign-in.
        parts.extensions.get::<Principal>().cloned().map(Self).ok_or_else(|| Error::wiki(401, "Sign in first."))
    }
}

/// Only a person who signed in has an account: not a visitor, and not an agent.
///
/// # Errors
/// 403 for a visitor and for an agent.
pub fn person(user: &Principal) -> Result<&Principal> {
    if user.is_visitor() || user.kind != Kind::Person {
        return Err(Error::wiki(403, "Only a person who signed in does this."));
    }
    Ok(user)
}

/// The number in an address, such as the `7` of `/api/groups/7`: a whole number that the
/// database holds.
///
/// # Errors
/// 400 when the text is not a number from 1 to 2147483647.
pub fn number(value: &str) -> Result<i32> {
    // `Number(value)` of JavaScript: spaces around are dropped, and the empty text is 0.
    let text = value.trim_matches(is_space);
    let read = if text.is_empty() { Some(0.0) } else { javascript_number(text) };
    match read {
        #[allow(clippy::cast_possible_truncation)]
        Some(read) if read.fract() == 0.0 && (1.0..=2_147_483_647.0).contains(&read) => Ok(read as i32),
        _ => Err(Error::wiki(400, format!("`{value}` is not a number of the wiki."))),
    }
}

/// A text as `Number` of JavaScript reads it, when it is a number.
fn javascript_number(text: &str) -> Option<f64> {
    let digits = |text: &str, radix: u32| {
        u64::from_str_radix(text, radix).ok().map(|whole| {
            #[allow(clippy::cast_precision_loss)]
            let read = whole as f64;
            read
        })
    };
    if let Some(rest) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return digits(rest, 16);
    }
    if let Some(rest) = text.strip_prefix("0o").or_else(|| text.strip_prefix("0O")) {
        return digits(rest, 8);
    }
    if let Some(rest) = text.strip_prefix("0b").or_else(|| text.strip_prefix("0B")) {
        return digits(rest, 2);
    }
    // Rust also reads `inf`, `nan` and `infinity`, which JavaScript does not.
    let plain = text.bytes().all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'e' | b'E' | b'+' | b'-'));
    if text == "Infinity" || text == "+Infinity" || text == "-Infinity" || !plain {
        return None;
    }
    text.parse::<f64>().ok()
}

/// What an escape of an address says, with a `+` as a space: `_decodeURI` of Hono. An escape
/// that is not one stays as it is written, and what is around it is still read.
fn unescaped(text: &str) -> String {
    let text = text.replace('+', " ");
    if !text.contains('%') {
        return text;
    }
    if let Some(whole) = decode_uri_component(&text) {
        return whole;
    }
    // Each run of escapes apart: `(?:%[0-9A-Fa-f]{2})+`.
    let bytes = text.as_bytes();
    let escape =
        |at: usize| bytes.get(at) == Some(&b'%') && bytes.get(at + 1..at + 3).is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit));
    let (mut out, mut at, mut last) = (String::with_capacity(text.len()), 0, 0);
    while at < bytes.len() {
        if !escape(at) {
            at += 1;
            continue;
        }
        let start = at;
        while escape(at) {
            at += 3;
        }
        out.push_str(&text[last..start]);
        let run = &text[start..at];
        out.push_str(&decode_uri_component(run).unwrap_or_else(|| run.to_owned()));
        last = at;
    }
    out.push_str(&text[last..]);
    out
}

/// A value of the question of an address, as `c.req.query(name)` of Hono reads it: the first
/// that has the name. Nothing when no value has it.
///
/// ```
/// use wiki_pp_server::auth::query;
/// assert_eq!(query(Some("path=a+b.md&path=c.md"), "path").as_deref(), Some("a b.md"));
/// assert_eq!(query(Some("q=%C3%A7%ZZ"), "q").as_deref(), Some("ç%ZZ"));
/// assert_eq!(query(Some("status"), "status").as_deref(), Some(""));
/// assert_eq!(query(None, "q"), None);
/// ```
#[must_use]
pub fn query(raw: Option<&str>, name: &str) -> Option<String> {
    raw?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (!key.is_empty() && unescaped(key) == name).then(|| unescaped(value))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        pairs.iter().map(|(name, value)| (axum::http::HeaderName::from_static(name), HeaderValue::from_static(value))).collect()
    }

    #[test]
    fn reads_the_number_of_an_address_as_javascript_does() {
        // A whole number above zero, written in any way that `Number` of JavaScript reads.
        for (text, read) in
            [("1", 1), ("2147483647", 2_147_483_647), (" 7 ", 7), ("7.0", 7), ("1e3", 1000), ("0x10", 16), ("+5", 5), ("007", 7)]
        {
            assert_eq!(number(text).ok(), Some(read), "{text}");
        }
        for text in ["0", "", "-1", "1.5", "2147483648", "abc", "1 2", "Infinity", "inf", "nan", "0x", "1_000", "١"] {
            let refused = number(text).unwrap_err();
            assert_eq!((refused.status(), refused.to_string()), (400, format!("`{text}` is not a number of the wiki.")), "{text}");
        }
    }

    #[test]
    fn reads_a_token_and_a_cookie() {
        assert_eq!(bearer(&headers(&[("authorization", "Bearer lw_x")])), Some("lw_x"));
        assert_eq!(bearer(&headers(&[("authorization", "bearer lw_x")])), Some("lw_x"));
        assert_eq!(bearer(&headers(&[("authorization", "Bearer ")])), None);
        assert_eq!(bearer(&headers(&[("authorization", "Basic lw_x")])), None);
        let sent = headers(&[("cookie", "other=1; lonely_wiki=lw_abc-_; lonely_wiki_code=\"lwt_q\"; bad=a\\b")]);
        assert_eq!(cookie(&sent, "lonely_wiki").as_deref(), Some("lw_abc-_"));
        assert_eq!(cookie(&sent, "lonely_wiki_code").as_deref(), Some("lwt_q"));
        assert_eq!(cookie(&sent, "bad"), None);
        assert_eq!(cookie(&sent, "absent"), None);
        assert_eq!(cookie(&headers(&[("cookie", "a=b%20c")]), "a").as_deref(), Some("b c"));
    }

    #[test]
    fn writes_a_cookie_as_hono_does() {
        // The texts are what `setCookie` and `deleteCookie` of Hono 5.0.3 write for the same options.
        assert_eq!(
            set_cookie("lonely_wiki", "lw_x", "Strict", "/", 2_592_000, false),
            "lonely_wiki=lw_x; Max-Age=2592000; Path=/; HttpOnly; SameSite=Strict"
        );
        assert_eq!(
            set_cookie("lonely_wiki_code", "lwt_x", "Strict", "/api/session", 300, true),
            "lonely_wiki_code=lwt_x; Max-Age=300; Path=/api/session; HttpOnly; Secure; SameSite=Strict"
        );
        assert_eq!(delete_cookie("lonely_wiki", "/"), "lonely_wiki=; Max-Age=0; Path=/");
    }

    #[test]
    fn lets_a_request_that_writes_come_only_from_the_screens() {
        let post = Method::POST;
        assert!(from_the_wiki(&Method::GET, &headers(&[])).is_ok());
        assert!(from_the_wiki(&post, &headers(&[("content-type", "application/json")])).is_ok());
        assert!(
            from_the_wiki(
                &post,
                &headers(&[
                    ("content-type", "application/json; charset=utf-8"),
                    ("sec-fetch-site", "same-origin"),
                    ("origin", "http://wiki.test"),
                    ("host", "wiki.test")
                ])
            )
            .is_ok()
        );
        assert!(
            from_the_wiki(
                &post,
                &headers(&[("content-type", "application/json"), ("origin", "https://wiki.test:443"), ("host", "wiki.test")])
            )
            .is_ok()
        );
        for wrong in [
            headers(&[]),
            headers(&[("content-type", "text/plain")]),
            headers(&[("content-type", "application/json"), ("sec-fetch-site", "cross-site")]),
            headers(&[("content-type", "application/json"), ("origin", "http://evil.test"), ("host", "wiki.test")]),
            headers(&[("content-type", "application/json"), ("origin", "http://wiki.test:8080"), ("host", "wiki.test")]),
        ] {
            let refused = from_the_wiki(&post, &wrong).unwrap_err();
            assert_eq!((refused.status(), refused.to_string().as_str()), (403, "The request does not come from the wiki."));
        }
        // HEAD is not GET.
        assert_eq!(from_the_wiki(&Method::HEAD, &headers(&[])).unwrap_err().status(), 403);
        assert_eq!(from_the_wiki(&post, &headers(&[("content-type", "application/json"), ("origin", "null")])).unwrap_err().status(), 500);
    }

    #[test]
    fn knows_what_a_visitor_asks_for() {
        for path in ["/api/me", "/api/documents", "/api/document", "/api/search", "/api/graph", "/api/story", "/render/abc", "/raw/12"] {
            assert!(for_visitors(path), "{path}");
        }
        for path in ["/api/access", "/api/documents/", "/api/me/x", "/render/", "/render/a/b", "/raw", "/api/history"] {
            assert!(!for_visitors(path), "{path}");
        }
        assert!(under("/api", "/api") && under("/api/x", "/api") && !under("/apis", "/api"));
        assert_eq!(hostname(&headers(&[("host", "wiki.test:4780")])), "wiki.test");
        assert_eq!(hostname(&headers(&[("host", "[::1]:4780")])), "[::1]");
    }

    #[test]
    fn reads_the_question_of_an_address_as_hono_does() {
        // What `getQueryParam(url, "q")` of Hono 4.13.27 gives for the same addresses.
        for (raw, read) in [
            ("q=a+b&q=c", Some("a b")),
            ("x=1&q=%C3%A7%ZZ", Some("ç%ZZ")),
            ("%71=by+its+escape", Some("by its escape")),
            ("Q=x", None),
            ("q", Some("")),
            ("", None),
            ("q=", Some("")),
            ("a=1&q", Some("")),
            ("q=%E0%A4%A&x", Some("%E0%A4%A")),
            ("qq=1&q=2", Some("2")),
            ("x=%&q=3", Some("3")),
            ("q=a%2Bb+c%26d", Some("a+b c&d")),
            ("=x&q=4", Some("4")),
            ("q=%F0%9F%98%80", Some("😀")),
            ("q=a&%71=b", Some("a")),
            ("x+y=1&q=5", Some("5")),
            ("q=%C3%28", Some("%C3%28")),
            ("q==x=y", Some("=x=y")),
            ("&&q=6&", Some("6")),
        ] {
            assert_eq!(query(Some(raw), "q").as_deref(), read, "{raw}");
        }
        assert_eq!(query(None, "q"), None);
    }
}
