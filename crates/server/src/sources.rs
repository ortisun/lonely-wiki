//! The papers that a person may cite in a page, asked of Crossref: a public index of what was
//! published with a DOI. The wiki asks only when the installation turned this on and a person
//! pressed the button, and it sends the words of the question and nothing else: no name, no
//! address of the wiki, no cookie. What comes back is read as plain words.
//!
//! Ports `apps/server/src/sources.ts`, and the address that `apps/server/src/app.ts` declares
//! for it:
//!
//! | Address | Who | What |
//! |---|---|---|
//! | `GET /api/sources?q=` | who writes: a proposer or more | The works that fit the words, at most five. 404 when the installation did not set `SOURCES=crossref`. |
//!
//! The wiki waits eight seconds for Crossref, follows no answer that sends it elsewhere, and
//! reads at most [`MOST_ANSWER`] bytes of the answer, where the Node server reads without a limit.
//!
//! Its tests: `crates/server/tests/sources.rs`.

use std::sync::{Arc, LazyLock};

use axum::Router;
use axum::extract::{RawQuery, State};
use axum::response::Response;
use axum::routing::get;
use lonely_wiki_core::js::{Pattern, decode_uri_component, is_space, number as written, start16, trim};
use serde::Serialize;
use serde_json::Value;

use crate::auth::User;
use crate::errors::{Error, Result};
use crate::fetch::{self, Keep, Redirect, Request, Sender};
use crate::principals::{Role, require_role};
use crate::reply;
use crate::state::{AppState, Part};

const WORKS: &str = "https://api.crossref.org/works";
/// The most of a question that is sent, in the units of JavaScript.
const MOST_QUESTION: usize = 300;
/// The most that is read of an answer of Crossref. Twenty works with the six fields that the
/// wiki asks for are far smaller, even when a work has thousands of authors.
pub const MOST_ANSWER: usize = 32 * 1024 * 1024;

static DOI: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r#"^10\.\d{4,9}\/[^\s"<>]+$"#, ""));
static TAG: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"<[^>]*>", "g"));
static WHITE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\s+", "g"));

/// A published work, as a page cites it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Source {
    /// The title.
    pub title: String,
    /// Each author as `Given Family`, in the order of the work.
    pub authors: Vec<String>,
    /// The year it was issued, when Crossref gives one.
    pub year: Option<i64>,
    /// The journal, the book or the proceedings it is in.
    #[serde(rename = "where")]
    pub place: String,
    /// The DOI.
    pub doi: String,
    /// The address that the DOI resolves at.
    pub url: String,
    /// The type that Crossref gives, such as `journal-article`.
    pub kind: String,
}

/// Words of an answer as plain text: no tag, no entity, and none of the marks that mean
/// something in a page.
fn plain(value: Option<&Value>, most: usize) -> String {
    let Some(Value::String(value)) = value else { return String::new() };
    let text = TAG
        .replace_all(value, |_| String::new())
        .replace("&amp;", "&")
        .replace("&lt;", "")
        .replace("&gt;", "")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace(['[', ']', '<', '>', '`', '|', '\\'], "");
    start16(trim(&WHITE.replace_all(&text, |_| " ".to_owned())), most)
}

/// The first of a list, or nothing for what is not a list: `Array.isArray(value) ? value[0] : undefined`.
fn first(value: Option<&Value>) -> Option<&Value> {
    value?.as_array()?.first()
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

/// A value of JSON as `Number(value)` of JavaScript reads it. Nothing is `undefined`.
fn number_of(value: Option<&Value>) -> f64 {
    match value {
        None | Some(Value::Object(_)) => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(value)) => f64::from(u8::from(*value)),
        Some(Value::Number(value)) => value.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(value)) => number_of_text(value),
        Some(list @ Value::Array(_)) => number_of_text(&text_of(list)),
    }
}

/// A text as `encodeURI` of JavaScript writes it: what an address may hold stays, and the
/// rest is escaped.
fn encode_uri(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b";/?:@&=+$,-_.!~*'()#".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn read(item: &Value) -> Option<Source> {
    let work = item.as_object()?;
    let doi = work.get("DOI").and_then(Value::as_str).map(trim).unwrap_or_default();
    let title = plain(first(work.get("title")), 300);
    if title.is_empty() || !DOI.test(doi) {
        return None;
    }
    let authors = work
        .get("author")
        .and_then(Value::as_array)
        .map(|authors| {
            authors
                .iter()
                .take(20)
                .filter_map(|one| {
                    let one = one.as_object()?;
                    let names: Vec<String> =
                        [plain(one.get("given"), 80), plain(one.get("family"), 80)].into_iter().filter(|name| !name.is_empty()).collect();
                    let whole = if names.is_empty() { plain(one.get("name"), 160) } else { names.join(" ") };
                    (!whole.is_empty()).then_some(whole)
                })
                .collect()
        })
        .unwrap_or_default();
    let year = number_of(first(first(work.get("issued").and_then(Value::as_object).and_then(|issued| issued.get("date-parts")))));
    #[allow(clippy::cast_possible_truncation)]
    let year = (year.fract() == 0.0 && year > 0.0 && year < 3000.0).then_some(year as i64);
    Some(Source {
        title,
        authors,
        year,
        place: plain(first(work.get("container-title")), 200),
        url: format!("https://doi.org/{}", encode_uri(doi)),
        doi: doi.to_owned(),
        kind: plain(work.get("type"), 40),
    })
}

/// What asks Crossref for the works that fit some words.
pub struct Sources {
    /// Whether the installation turned this on.
    on: bool,
    send: Sender,
    /// How long the wiki waits for the answer, in milliseconds.
    wait: u64,
}

impl std::fmt::Debug for Sources {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Sources").field("on", &self.on).field("wait", &self.wait).finish_non_exhaustive()
    }
}

impl Part for Sources {
    fn open(state: &AppState) -> Self {
        Self { on: state.config().sources, ..Self::new(fetch::of(state)) }
    }
}

impl Sources {
    /// The papers of a wiki that asks for them, through a sender. A test gives one that asks
    /// no network. The wiki waits eight seconds for the answer.
    #[must_use]
    pub fn new(send: Sender) -> Self {
        Self { on: true, send, wait: 8000 }
    }

    /// How long the wiki waits for the answer, in milliseconds.
    #[must_use]
    pub fn with_wait(mut self, wait: u64) -> Self {
        self.wait = wait;
        self
    }

    /// The works that fit the words, the closest first, at most `most`, which the TypeScript
    /// takes as five when nothing is said. None for no words.
    ///
    /// # Errors
    /// 502 when Crossref cannot be reached, answers with an error, or answers something that
    /// is not its list of works.
    pub async fn search(&self, words: &str, most: usize) -> Result<Vec<Source>> {
        let question = start16(trim(&WHITE.replace_all(words, |_| " ".to_owned())), MOST_QUESTION);
        let question = trim(&question);
        if question.is_empty() {
            return Ok(Vec::new());
        }
        let mut url = url::Url::parse(WORKS).map_err(Error::internal)?;
        url.query_pairs_mut()
            .append_pair("query.bibliographic", question)
            .append_pair("rows", &most.clamp(1, 20).to_string())
            .append_pair("select", "DOI,title,author,issued,container-title,type");
        let request = Request::get(url)
            .header("accept", "application/json")
            .header("user-agent", "lonely-wiki")
            .redirect(Redirect::Refuse)
            .wait(self.wait)
            .keep(Keep::AtMost(MOST_ANSWER));
        let Ok(response) = (self.send)(request).await else {
            return Err(Error::wiki(502, "Crossref could not be reached. Try again in a while."));
        };
        if !response.ok() {
            return Err(Error::wiki(502, format!("Crossref did not answer ({}). Try again in a while.", response.status)));
        }
        let answer = response.json();
        let Some(items) =
            answer.as_ref().and_then(|answer| answer.get("message")).and_then(|message| message.get("items")).and_then(Value::as_array)
        else {
            return Err(Error::wiki(502, "Crossref answered something that is not a list of works."));
        };
        Ok(items.iter().filter_map(read).collect())
    }
}

/// What asks Crossref, when the installation turned it on with `SOURCES=crossref`. The
/// screens show the button only then: `Boolean(sources)` of `/api/me`.
#[must_use]
pub fn of(state: &AppState) -> Option<Arc<Sources>> {
    Some(state.part::<Sources>()).filter(|sources| sources.on)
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
fn query(raw: Option<&str>, name: &str) -> Option<String> {
    raw?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (!key.is_empty() && unescaped(key) == name).then(|| unescaped(value))
    })
}

/// The addresses of this module. Papers to cite, from Crossref: only when the installation
/// turned it on, and only at the press of a button.
pub fn routes() -> Router<AppState> {
    Router::new().route("/api/sources", get(search))
}

async fn search(State(state): State<AppState>, User(user): User, RawQuery(raw): RawQuery) -> Result<Response> {
    require_role(&user, Role::Proposer)?;
    let Some(sources) = of(&state) else {
        return Err(Error::wiki(404, "This wiki does not ask for papers. Its installation turns it on with SOURCES=crossref."));
    };
    Ok(reply::json(&sources.search(&query(raw.as_deref(), "q").unwrap_or_default(), 5).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(number_of(None).is_nan());
    }

    #[test]
    fn escapes_an_identifier_as_encode_uri_does() {
        // What `encodeURI` gives in Node.
        assert_eq!(encode_uri("10.1000/ü[x]^{y}%25#?a=1&b;c,d"), "10.1000/%C3%BC%5Bx%5D%5E%7By%7D%2525#?a=1&b;c,d");
        assert_eq!(encode_uri("a b|c\\d`e(f)*g'h!i~j$k+l@m:n"), "a%20b%7Cc%5Cd%60e(f)*g'h!i~j$k+l@m:n");
    }
}
