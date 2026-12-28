//! One way to ask another server, for the five modules that do: the storage of files, Crossref,
//! the identity provider, the model of the search by meaning and the webhooks. It keeps the
//! waits and the limits that the `fetch` of Node had for the Node server.
//!
//! A [`Request`] says everything about one question: the address, what is sent, how long the
//! wiki waits, what it does when the answer sends it elsewhere, and how much of the answer it
//! keeps in memory. A [`Sender`] asks it. The one of the server is [`of`]; a test gives a
//! module another, which answers without a network.
//!
//! What the sender of the server does, and does not:
//!
//! *   **HTTP/1.1, and TLS by `rustls`** with the certificate authorities of Mozilla compiled
//!     in, as Node has them. Nothing of the system is linked, and no proxy is read from the
//!     environment, as the `fetch` of Node reads none.
//! *   **It waits ten seconds for a connection**, as Node does, and for the whole answer as
//!     long as the request says.
//! *   **It keeps no more of an answer than the request allows.** An answer of success that is
//!     larger fails. An answer that is not a success is only ever shown in a message, so it is
//!     cut at [`MOST_REFUSAL`] bytes and not refused. The `fetch` of Node reads without a limit.
//! *   **It asks for no compression**, so it needs no code to undo one.
//!
//! When a request fails before an answer, the [`Failure`] has the two texts that the error of
//! Node has: its message, which is `fetch failed` for anything of the network, and its cause.
//! The cause of a connection that is refused, of a name that is not found and of an answer
//! that sends elsewhere are the words of Node. Any other cause is in the words of this code.
//!
//! ```no_run
//! # async fn example(state: &lonely_wiki_server::state::AppState) {
//! use lonely_wiki_server::fetch::{self, Keep, Redirect, Request};
//! let request = Request::get("https://api.crossref.org/works?rows=1")
//!     .header("accept", "application/json")
//!     .wait(8000)
//!     .redirect(Redirect::Refuse)
//!     .keep(Keep::AtMost(1024 * 1024));
//! match fetch::of(state)(request).await {
//!     Ok(answer) if answer.ok() => println!("{}", answer.text()),
//!     Ok(answer) => println!("it answered {}", answer.status),
//!     Err(failure) => println!("{}", failure.reason()),
//! }
//! # }
//! ```

use std::error::Error as StdError;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::http::header::{ACCEPT, AUTHORIZATION, CONTENT_LENGTH, COOKIE, HOST, LOCATION, PROXY_AUTHORIZATION, USER_AGENT};
use axum::http::{HeaderMap, Method, Request as HttpRequest};
use http_body_util::{BodyExt as _, Full};
use hyper_rustls::HttpsConnector;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use lonely_wiki_core::js::{is_space, number as written};
use serde_json::Value;
use url::Url;

use crate::state::{AppState, Part};

/// How long the wiki waits for a connection: what the `fetch` of Node waits.
const CONNECT: Duration = Duration::from_secs(10);
/// How many times an answer may send the wiki elsewhere, as `fetch` allows.
const MOST_REDIRECTS: usize = 20;
/// The most that is kept of an answer that is not a success. Every caller shows the start of
/// it in a message and nothing else.
pub const MOST_REFUSAL: usize = 64 * 1024;
/// Who asks, when the request does not say. Node says `node`.
const AGENT: &str = "lonely-wiki";

/// What the wiki does when an answer sends it to another address: the `redirect` of `fetch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redirect {
    /// Goes there, at most twenty times: `follow`, which `fetch` does when nothing is said.
    Follow,
    /// Fails: `error`.
    Refuse,
    /// Gives the answer as it came, with its status 3xx: `manual`.
    Leave,
}

/// How much of the body of an answer is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// None of it: the caller reads the status only.
    Nothing,
    /// Only what an answer that is not a success says, at most [`MOST_REFUSAL`] bytes: the
    /// caller shows it in a message, and reads nothing of a success.
    Refusal,
    /// At most this many bytes. A larger answer of success fails.
    AtMost(usize),
}

/// One question to another server.
#[derive(Debug, Clone)]
pub struct Request {
    /// `GET`, `POST` or `PUT`.
    pub method: Method,
    /// The address, with `http://` or `https://`.
    pub url: String,
    /// The headers, each name once.
    pub headers: Vec<(String, String)>,
    /// What is sent, when something is.
    pub body: Option<Bytes>,
    /// How long the wiki waits for the whole answer. Without it, only for the connection.
    pub wait: Option<Duration>,
    /// What happens when the answer sends the wiki elsewhere.
    pub redirect: Redirect,
    /// How much of the answer is read.
    pub keep: Keep,
}

impl Request {
    /// A request with a method, which follows where it is sent, waits for ever and keeps
    /// nothing of the answer until [`Request::keep`] says how much.
    #[must_use]
    pub fn new(method: Method, url: impl Into<String>) -> Self {
        Self { method, url: url.into(), headers: Vec::new(), body: None, wait: None, redirect: Redirect::Follow, keep: Keep::Nothing }
    }

    /// A `GET`.
    #[must_use]
    pub fn get(url: impl Into<String>) -> Self {
        Self::new(Method::GET, url)
    }

    /// A `POST` with a body.
    #[must_use]
    pub fn post(url: impl Into<String>, body: impl Into<Bytes>) -> Self {
        Self::new(Method::POST, url).body(body)
    }

    /// A `PUT` with a body.
    #[must_use]
    pub fn put(url: impl Into<String>, body: impl Into<Bytes>) -> Self {
        Self::new(Method::PUT, url).body(body)
    }

    /// With a header. A name that the request has already gets the new value.
    #[must_use]
    pub fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.retain(|(one, _)| !one.eq_ignore_ascii_case(name));
        self.headers.push((name.to_ascii_lowercase(), value.into()));
        self
    }

    /// With a body.
    #[must_use]
    pub fn body(mut self, body: impl Into<Bytes>) -> Self {
        self.body = Some(body.into());
        self
    }

    /// Waits this many milliseconds for the whole answer: `AbortSignal.timeout`.
    #[must_use]
    pub fn wait(mut self, milliseconds: u64) -> Self {
        self.wait = Some(Duration::from_millis(milliseconds));
        self
    }

    /// What happens when the answer sends the wiki elsewhere.
    #[must_use]
    pub fn redirect(mut self, redirect: Redirect) -> Self {
        self.redirect = redirect;
        self
    }

    /// How much of the answer is read.
    #[must_use]
    pub fn keep(mut self, keep: Keep) -> Self {
        self.keep = keep;
        self
    }

    /// The value of a header of the request, whatever the case of its name.
    #[must_use]
    pub fn header_of(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(one, _)| one.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }
}

/// What another server answered.
#[derive(Debug, Clone)]
pub struct Answer {
    /// The status.
    pub status: u16,
    /// The headers.
    pub headers: HeaderMap,
    /// What was kept of the body.
    pub body: Bytes,
}

impl Answer {
    /// An answer with a status and a body, as a test gives one.
    #[must_use]
    pub fn new(status: u16, body: impl Into<Bytes>) -> Self {
        Self { status, headers: HeaderMap::new(), body: body.into() }
    }

    /// Whether the status is one of success, 200 to 299: `response.ok`.
    #[must_use]
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// The body as text: `await response.text()`. What is not UTF-8 becomes the mark of a
    /// character that is not one, and a mark of the order of the bytes at the start is dropped.
    #[must_use]
    pub fn text(&self) -> String {
        let text = String::from_utf8_lossy(&self.body);
        text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned()
    }

    /// The body as JSON, or nothing when it is not: `await response.json()`.
    #[must_use]
    pub fn json(&self) -> Option<Value> {
        self.json_or_reason().ok()
    }

    /// The body as JSON, or why it is not, in the words of the reader of JSON.
    ///
    /// # Errors
    /// When the body is not JSON.
    pub fn json_or_reason(&self) -> Result<Value, String> {
        // A body that ends too soon, or is empty, has the words of Node. Any other has the words
        // of the reader of this server, which are not those of Node.
        serde_json::from_str(&self.text())
            .map_err(|error| if error.is_eof() { "Unexpected end of JSON input".to_owned() } else { error.to_string() })
    }
}

/// The bytes of a text in base64, as `Buffer.from(text, "base64")` of Node reads it: a
/// character that is not of base64 is passed over, both alphabets are read, and the first `=`
/// ends it. It is how the wiki reads the content of an image, and how Node reads the numbers
/// of a public key.
#[must_use]
pub fn base64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 3);
    let (mut bits, mut held) = (0_u32, 0_u32);
    for byte in text.bytes() {
        let six = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => continue,
        };
        bits = (bits << 6) | u32::from(six);
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held).to_le_bytes()[0]);
        }
    }
    out
}

/// A value of an answer as `String(value)` of JavaScript writes it, which is how a template
/// writes it too: a text is itself, `null` is `null`, a list is its values with a comma between
/// them, and any other object is `[object Object]`.
#[must_use]
pub fn string(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        other => text_of(other),
    }
}

/// A value as `String(value)` of JavaScript writes it inside a list that is made a number.
fn text_of(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => written(value.as_f64().unwrap_or(f64::NAN)),
        Value::String(value) => value.clone(),
        Value::Array(values) => values.iter().map(text_of).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// A text as `Number(text)` of JavaScript reads it.
fn number_of_text(text: &str) -> f64 {
    let text = text.trim_matches(is_space);
    if text.is_empty() {
        return 0.0;
    }
    let radix = |digits: &str, radix: u32| -> f64 {
        if digits.is_empty() || !digits.chars().all(|digit| digit.is_digit(radix)) {
            return f64::NAN;
        }
        digits.chars().fold(0.0, |sum, digit| sum * f64::from(radix) + f64::from(digit.to_digit(radix).unwrap_or(0)))
    };
    for (prefixes, base) in [(["0x", "0X"], 16), (["0o", "0O"], 8), (["0b", "0B"], 2)] {
        if let Some(digits) = prefixes.iter().find_map(|prefix| text.strip_prefix(prefix)) {
            return radix(digits, base);
        }
    }
    match text {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    // Rust also reads `inf`, `nan` and `infinity`, which JavaScript does not.
    let decimal = text.bytes().all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'e' | b'E' | b'+' | b'-'));
    if decimal { text.parse().unwrap_or(f64::NAN) } else { f64::NAN }
}

/// A value of an answer as `Number(value)` of JavaScript reads it: a text that writes a number
/// is that number, `null` is 0, `true` is 1, and what is no number is `NaN`. Nothing is
/// `undefined`, which is `NaN` too.
#[must_use]
pub fn number(value: Option<&Value>) -> f64 {
    match value {
        None | Some(Value::Object(_)) => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(value)) => f64::from(u8::from(*value)),
        Some(Value::Number(value)) => value.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(value)) => number_of_text(value),
        Some(list @ Value::Array(_)) => number_of_text(&text_of(list)),
    }
}

/// Why a request has no answer: what `fetch` throws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// The message of the error of Node: `fetch failed`, or that the wait ended.
    pub message: String,
    /// The message of its cause, when it has one: what the network said.
    pub cause: Option<String>,
}

impl Failure {
    /// A failure with the message of an error, and no cause: what a test throws.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into(), cause: None }
    }

    /// The network failed, and why: the `TypeError: fetch failed` of Node, with its cause.
    #[must_use]
    pub fn failed(cause: impl Into<String>) -> Self {
        Self { message: "fetch failed".to_owned(), cause: Some(cause.into()) }
    }

    /// The wait ended: what `AbortSignal.timeout` throws.
    #[must_use]
    pub fn timeout() -> Self {
        Self::new("The operation was aborted due to timeout")
    }

    /// The cause when there is one, or else the message: `error.cause?.message ?? error.message`.
    #[must_use]
    pub fn reason(&self) -> &str {
        self.cause.as_deref().unwrap_or(&self.message)
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.cause {
            Some(cause) => write!(formatter, "{}: {cause}", self.message),
            None => formatter.write_str(&self.message),
        }
    }
}

impl StdError for Failure {}

/// An answer on its way.
pub type Asked = Pin<Box<dyn Future<Output = Result<Answer, Failure>> + Send>>;

/// What asks a request. A module keeps one, and a test gives it one that asks no network.
pub type Sender = Arc<dyn Fn(Request) -> Asked + Send + Sync>;

/// A sender made of a function, for a test: it answers each request as the function says.
///
/// ```
/// use lonely_wiki_server::fetch::{Answer, Request, Sender, sender_of};
/// let sender: Sender = sender_of(|request: Request| async move { Ok(Answer::new(200, request.url)) });
/// ```
pub fn sender_of<F, A>(answer: F) -> Sender
where
    F: Fn(Request) -> A + Send + Sync + 'static,
    A: Future<Output = Result<Answer, Failure>> + Send + 'static,
{
    Arc::new(move |request| Box::pin(answer(request)))
}

type Connections = Client<HttpsConnector<HttpConnector>, Full<Bytes>>;

/// A sender that asks the network, with connections of its own that it keeps open between
/// requests to the same server.
#[must_use]
pub fn sender() -> Sender {
    let connections = connections().map_err(|reason| Failure::failed(format!("TLS is not ready: {reason}")));
    Arc::new(move |request| {
        let connections = connections.clone();
        Box::pin(async move { crate::telemetry::outbound(request.method.clone(), send(&connections?, request)).await })
    })
}

fn connections() -> Result<Connections, String> {
    let mut http = HttpConnector::new();
    http.enforce_http(false);
    http.set_connect_timeout(Some(CONNECT));
    let https = hyper_rustls::HttpsConnectorBuilder::new()
        .with_provider_and_webpki_roots(rustls::crypto::aws_lc_rs::default_provider())
        .map_err(|error| error.to_string())?
        .https_or_http()
        .enable_http1()
        .wrap_connector(http);
    Ok(Client::builder(TokioExecutor::new()).build(https))
}

/// The sender of a server, made once and shared by its modules.
pub struct Fetch(Sender);

impl fmt::Debug for Fetch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Fetch").finish_non_exhaustive()
    }
}

impl Fetch {
    /// A sender in the place of the one that asks the network. A test puts it in the state
    /// before the first module asks for it.
    #[must_use]
    pub fn new(sender: Sender) -> Self {
        Self(sender)
    }
}

impl Part for Fetch {
    fn open(_: &AppState) -> Self {
        Self(sender())
    }
}

/// The sender of this server.
#[must_use]
pub fn of(state: &AppState) -> Sender {
    Arc::clone(&state.part::<Fetch>().0)
}

async fn send(connections: &Connections, request: Request) -> Result<Answer, Failure> {
    match request.wait {
        Some(wait) => tokio::time::timeout(wait, follow(connections, &request)).await.unwrap_or_else(|_| Err(Failure::timeout())),
        None => follow(connections, &request).await,
    }
}

/// Asks, and asks again where the answer sends the request, by the rules of `fetch`.
async fn follow(connections: &Connections, request: &Request) -> Result<Answer, Failure> {
    let mut url = Url::parse(&request.url)
        .map_err(|_| Failure { message: format!("Failed to parse URL from {}", request.url), cause: Some("Invalid URL".to_owned()) })?;
    let (mut method, mut body, mut headers) = (request.method.clone(), request.body.clone(), request.headers.clone());
    for _ in 0..=MOST_REDIRECTS {
        if !matches!(url.scheme(), "http" | "https") {
            return Err(Failure::failed("unknown scheme"));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(Failure::failed("Request cannot be constructed from a URL that includes credentials"));
        }
        url.set_fragment(None);
        let mut asked = HttpRequest::builder().method(method.clone()).uri(url.as_str());
        if !headers.iter().any(|(name, _)| name == USER_AGENT.as_str()) {
            asked = asked.header(USER_AGENT, AGENT);
        }
        if !headers.iter().any(|(name, _)| name == ACCEPT.as_str()) {
            asked = asked.header(ACCEPT, "*/*");
        }
        for (name, value) in &headers {
            asked = asked.header(name.as_str(), value.as_str());
        }
        let asked = asked.body(Full::new(body.clone().unwrap_or_default())).map_err(|error| Failure::failed(error.to_string()))?;
        let response = connections.request(asked).await.map_err(|error| Failure::failed(cause_of(&error, &url)))?;
        let status = response.status().as_u16();
        let elsewhere = matches!(status, 301 | 302 | 303 | 307 | 308) && request.redirect != Redirect::Leave;
        let location = response.headers().get(LOCATION).and_then(|value| value.to_str().ok()).map(str::to_owned);
        let (true, Some(location)) = (elsewhere, location) else {
            return read(response, request.keep, &url).await;
        };
        if request.redirect == Redirect::Refuse {
            return Err(Failure::failed("unexpected redirect"));
        }
        let next = url.join(&location).map_err(|_| Failure::failed("invalid redirect"))?;
        // A form that was posted is read again with GET, as a browser does.
        if (status == 303 && method != Method::GET && method != Method::HEAD) || (matches!(status, 301 | 302) && method == Method::POST) {
            method = Method::GET;
            body = None;
            headers.retain(|(name, _)| {
                !matches!(name.as_str(), "content-encoding" | "content-language" | "content-location" | "content-type")
                    && name != CONTENT_LENGTH.as_str()
            });
        }
        // What proves who asks is for the server that was asked, and no other.
        if next.origin() != url.origin() {
            headers.retain(|(name, _)| ![AUTHORIZATION, PROXY_AUTHORIZATION, COOKIE, HOST].iter().any(|one| name == one.as_str()));
        }
        url = next;
    }
    Err(Failure::failed("redirect count exceeded"))
}

async fn read<B>(response: axum::http::Response<B>, keep: Keep, url: &Url) -> Result<Answer, Failure>
where
    B: axum::body::HttpBody<Data = Bytes> + Unpin,
    B::Error: StdError + 'static,
{
    let (parts, mut body) = response.into_parts();
    let status = parts.status.as_u16();
    let success = (200..300).contains(&status);
    let most = match keep {
        Keep::AtMost(most) => most,
        Keep::Refusal if !success => MOST_REFUSAL,
        Keep::Nothing | Keep::Refusal => return Ok(Answer { status, headers: parts.headers, body: Bytes::new() }),
    };
    let most_kept = if success { most } else { most.min(MOST_REFUSAL) };
    let mut kept: Vec<u8> = Vec::new();
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|error| Failure::failed(cause_of(&error, url)))?;
        let Ok(data) = frame.into_data() else { continue };
        let room = most_kept - kept.len();
        if data.len() > room {
            if success {
                return Err(Failure::failed(format!("the answer is larger than {most} bytes")));
            }
            kept.extend_from_slice(&data[..room]);
            break;
        }
        kept.extend_from_slice(&data);
    }
    Ok(Answer { status, headers: parts.headers, body: kept.into() })
}

/// Why the network failed, in the words of Node where it has words for it.
fn cause_of(error: &(dyn StdError + 'static), url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    let port = url.port_or_known_default().unwrap_or(0);
    let mut deepest = error.to_string();
    let mut source = Some(error);
    while let Some(one) = source {
        deepest = one.to_string();
        if deepest.starts_with("dns error") {
            return format!("getaddrinfo ENOTFOUND {host}");
        }
        if let Some(io) = one.downcast_ref::<std::io::Error>() {
            match io.kind() {
                std::io::ErrorKind::ConnectionRefused => return format!("connect ECONNREFUSED {host}:{port}"),
                std::io::ErrorKind::ConnectionReset => return "read ECONNRESET".to_owned(),
                std::io::ErrorKind::TimedOut => {
                    return format!("Connect Timeout Error (attempted address: {host}:{port}, timeout: {}ms)", CONNECT.as_millis());
                }
                _ => {}
            }
        }
        source = one.source();
    }
    deepest
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test fails when its helper does")]
mod tests {
    use axum::Router;
    use axum::extract::Request as Asked;
    use axum::http::StatusCode;
    use axum::response::IntoResponse as _;
    use axum::routing::any;

    use super::*;

    /// A server on this machine that says what it was asked, and sends elsewhere when asked to.
    async fn listen() -> String {
        async fn echo(request: Asked) -> axum::response::Response {
            let (parts, body) = request.into_parts();
            let body = body.collect().await.unwrap().to_bytes();
            let header = |name: &str| parts.headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or("-").to_owned();
            let said = format!(
                "{} {} agent={} accept={} type={} key={} body={}",
                parts.method,
                parts.uri,
                header("user-agent"),
                header("accept"),
                header("content-type"),
                header("authorization"),
                String::from_utf8_lossy(&body)
            );
            match parts.uri.path() {
                "/moved" => (StatusCode::FOUND, [(LOCATION, "/echo?moved")]).into_response(),
                "/kept" => (StatusCode::TEMPORARY_REDIRECT, [(LOCATION, "/echo?kept")]).into_response(),
                "/around" => (StatusCode::FOUND, [(LOCATION, "/around")]).into_response(),
                "/slow" => {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    said.into_response()
                }
                "/large" => "x".repeat(100_000).into_response(),
                "/refused" => (StatusCode::FORBIDDEN, "no ".repeat(40_000)).into_response(),
                _ => said.into_response(),
            }
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, Router::new().fallback(any(echo))).await });
        address
    }

    fn whole(request: Request) -> Request {
        request.keep(Keep::AtMost(1024 * 1024))
    }

    #[tokio::test]
    async fn sends_what_the_request_says_and_names_itself() {
        let (base, send) = (listen().await, sender());
        let answer = send(whole(Request::get(format!("{base}/echo?a=1#part")))).await.unwrap();
        assert_eq!((answer.status, answer.ok()), (200, true));
        assert_eq!(answer.text(), "GET /echo?a=1 agent=lonely-wiki accept=*/* type=- key=- body=");
        let posted = Request::post(format!("{base}/echo"), "{\"a\":1}")
            .header("Content-Type", "application/json")
            .header("user-agent", "another")
            .header("accept", "application/json")
            .header("authorization", "Bearer k");
        assert_eq!(posted.header_of("CONTENT-TYPE"), Some("application/json"));
        let answer = send(whole(posted)).await.unwrap();
        assert_eq!(answer.text(), "POST /echo agent=another accept=application/json type=application/json key=Bearer k body={\"a\":1}");
        // Nothing of the body is read when the request keeps nothing.
        let answer = send(Request::get(format!("{base}/echo"))).await.unwrap();
        assert_eq!((answer.status, answer.body.len()), (200, 0));
    }

    #[tokio::test]
    async fn follows_refuses_or_leaves_an_answer_that_sends_elsewhere() {
        let (base, send) = (listen().await, sender());
        // A form that was posted is read with GET where it was sent, without its body.
        let posted = whole(Request::post(format!("{base}/moved"), "x").header("content-type", "text/plain"));
        assert_eq!(send(posted.clone()).await.unwrap().text(), "GET /echo?moved agent=lonely-wiki accept=*/* type=- key=- body=");
        let put = whole(Request::put(format!("{base}/kept"), "x").header("authorization", "k"));
        assert_eq!(send(put).await.unwrap().text(), "PUT /echo?kept agent=lonely-wiki accept=*/* type=- key=k body=x");
        let refused = send(posted.clone().redirect(Redirect::Refuse)).await.unwrap_err();
        assert_eq!((refused.message.as_str(), refused.reason()), ("fetch failed", "unexpected redirect"));
        let left = send(posted.redirect(Redirect::Leave)).await.unwrap();
        assert_eq!((left.status, left.ok()), (302, false));
        let lost = send(whole(Request::get(format!("{base}/around")))).await.unwrap_err();
        assert_eq!(lost.reason(), "redirect count exceeded");
    }

    #[tokio::test]
    async fn waits_no_longer_and_keeps_no_more_than_the_request_says() {
        let (base, send) = (listen().await, sender());
        let late = send(whole(Request::get(format!("{base}/slow")).wait(50))).await.unwrap_err();
        assert_eq!((late.message.as_str(), late.cause.as_deref()), ("The operation was aborted due to timeout", None));
        assert_eq!(late.reason(), "The operation was aborted due to timeout");
        let large = send(Request::get(format!("{base}/large")).keep(Keep::AtMost(99_999))).await.unwrap_err();
        assert_eq!(large.to_string(), "fetch failed: the answer is larger than 99999 bytes");
        assert_eq!(send(Request::get(format!("{base}/large")).keep(Keep::AtMost(100_000))).await.unwrap().body.len(), 100_000);
        // A refusal is cut and not refused: only its start is ever shown.
        let refused = send(whole(Request::get(format!("{base}/refused")))).await.unwrap();
        assert_eq!((refused.status, refused.body.len()), (403, MOST_REFUSAL));
        let refused = send(Request::get(format!("{base}/refused")).keep(Keep::AtMost(10))).await.unwrap();
        assert_eq!(refused.text(), "no no no n");
        // What a caller reads when only a refusal has something to say.
        let refused = send(Request::get(format!("{base}/refused")).keep(Keep::Refusal)).await.unwrap();
        assert_eq!((refused.status, refused.body.len()), (403, MOST_REFUSAL));
        let fine = send(Request::get(format!("{base}/large")).keep(Keep::Refusal)).await.unwrap();
        assert_eq!((fine.status, fine.body.len()), (200, 0));
    }

    #[tokio::test]
    async fn says_why_the_network_failed_as_node_does() {
        let send = sender();
        // A port that nothing listens on: the listener is closed before the request.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let refused = send(Request::get(format!("http://127.0.0.1:{port}/"))).await.unwrap_err();
        assert_eq!(refused.to_string(), format!("fetch failed: connect ECONNREFUSED 127.0.0.1:{port}"));
        // A name that no server of names knows, as the client says it. No test asks one.
        let url = Url::parse("https://nowhere.test/x").unwrap();
        let unknown = std::io::Error::other("dns error: failed to lookup address information");
        assert_eq!(cause_of(&unknown, &url), "getaddrinfo ENOTFOUND nowhere.test");
        let late = std::io::Error::new(std::io::ErrorKind::TimedOut, "deadline has elapsed");
        assert_eq!(cause_of(&late, &url), "Connect Timeout Error (attempted address: nowhere.test:443, timeout: 10000ms)");
        assert_eq!(cause_of(&std::io::Error::other("certificate has expired"), &url), "certificate has expired");
        let wrong = send(Request::get("not an address")).await.unwrap_err();
        assert_eq!((wrong.message.as_str(), wrong.reason()), ("Failed to parse URL from not an address", "Invalid URL"));
        assert_eq!(send(Request::get("ftp://a.test/")).await.unwrap_err().reason(), "unknown scheme");
        let named = send(Request::get("http://user:secret@127.0.0.1:1/")).await.unwrap_err();
        assert!(!named.to_string().contains("secret"), "{named}");
    }

    #[test]
    fn reads_a_body_as_fetch_does() {
        let answer = Answer::new(200, "\u{feff}{\"a\": 1}");
        assert_eq!(answer.text(), "{\"a\": 1}");
        assert_eq!(answer.json(), Some(serde_json::json!({ "a": 1 })));
        assert_eq!(Answer::new(200, "<html>").json(), None);
        assert!(Answer::new(200, "<html>").json_or_reason().is_err());
        assert_eq!(Answer::new(200, &b"a\xffb"[..]).text(), "a\u{fffd}b");
        assert!(!Answer::new(404, "").ok() && Answer::new(204, "").ok() && !Answer::new(302, "").ok());
        assert_eq!(Failure::new("connect ECONNREFUSED").reason(), "connect ECONNREFUSED");
    }

    #[test]
    fn reads_a_number_as_javascript_does() {
        // What `Number(value)` gives in Node for the same values.
        for (text, read) in
            [("", 0.0), (" 12 ", 12.0), ("0x7d1", 2001.0), ("0b101", 5.0), ("0o17", 15.0), ("1e3", 1000.0), (".5", 0.5), ("5.", 5.0)]
        {
            assert!((number_of_text(text) - read).abs() < f64::EPSILON, "{text}");
        }
        for text in ["x", "0x", "0xg", "1 2", "inf", "nan", "infinity", "1_000", "--1", "0x-1"] {
            assert!(number_of_text(text).is_nan(), "{text}");
        }
        assert!(number_of_text("-Infinity").is_infinite());
        assert_eq!(text_of(&serde_json::json!([1, [2, null], "a", true, {}])), "1,2,,a,true,[object Object]");
        assert!(number(None).is_nan());
    }
}
