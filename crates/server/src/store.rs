//! Where the bytes of images and files are kept. Without a storage they stay in the database,
//! in base64, beside the text of the other documents. With one, each file goes to a bucket of
//! S3 or of any service that speaks its language, such as Cloudflare R2, `MinIO` or Backblaze B2,
//! under the fingerprint of its bytes, and the database keeps only that name.
//!
//! Ports `apps/server/src/store.ts`. It has no address of its own: `wiki` calls [`Files::keep`]
//! when it writes a version and [`Files::whole`] or [`Files::rows`] where it reads one, and the
//! start of the server prints [`note`].
//!
//! The TypeScript signs each request with `aws4fetch`. Here the signature, version 4 of AWS, is
//! written with `hmac` and `sha2`, and `crates/server/tests/store.rs` compares it with what
//! `aws4fetch` signs for the same requests at the same moment. What `aws4fetch` does around the
//! signature is kept too: a storage that is busy (a status of 500 or more, or 429) is asked
//! again, at most ten times, after a wait that doubles, and each try is signed at its moment.
//!
//! Two limits are of this server only. The wiki reads at most [`MOST_ANSWER`] bytes of one
//! file of the bucket, and waits at most five minutes for an answer, which is what the `fetch`
//! of Node waits between the parts of one. The TypeScript names neither.
//!
//! Its tests: `crates/server/tests/store.rs`.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::http::Method;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit as _, Mac as _};
use lonely_wiki_core::js::{Pattern, decode_uri_component, encode_uri_component, len16, start16, trim};
use lonely_wiki_core::{Kind, is_bytes, kind_of};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use std::sync::LazyLock;
use url::Url;

use crate::config;
use crate::db::Moment;
use crate::errors::{Error, Result};
use crate::fetch::{self, Keep, Request, Sender};
use crate::passwords::{Clock, clock};
use crate::state::{AppState, Part};

/// The bytes read from the storage that the wiki keeps in memory, so a page read twice asks
/// once: 64 MiB of base64, counted in the units of JavaScript.
const MOST_KEPT: usize = 64 * 1024 * 1024;
/// The most that is read of one file of the bucket. The largest file that the wiki takes has
/// six of these in a hundred.
pub const MOST_ANSWER: usize = 64 * 1024 * 1024;
/// How long the wiki waits for an answer of the storage, in milliseconds.
const WAIT: u64 = 300_000;
/// How many times a storage that is busy is asked again: `retries` of `aws4fetch`.
const RETRIES: u32 = 10;
/// The first wait before asking again, in milliseconds, at most: `initRetryMs` of `aws4fetch`.
const FIRST_RETRY: f64 = 50.0;
const PREFIX: &str = "blob:sha256:";

static WHITE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\s+", "g"));

/// A bucket, by the address that reaches it.
pub struct Store {
    /// What the storage is, for a message: the address of the bucket, without any secret.
    name: String,
    /// The address as the installation wrote it, without a `/` at the end.
    base: String,
    /// Whether the address is one.
    valid: bool,
    region: String,
    key_id: String,
    secret: String,
    send: Sender,
    now: Clock,
    first_retry: f64,
}

impl std::fmt::Debug for Store {
    /// Without the secret, and without the key that goes with it.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Store").field("name", &self.name).field("region", &self.region).finish_non_exhaustive()
    }
}

/// A bucket, by the address that reaches it: `https://<account>.r2.cloudflarestorage.com/wiki`
/// for R2, `https://wiki.s3.eu-west-1.amazonaws.com` for S3. A path after the bucket is a
/// folder inside it.
///
/// The Node server does not start when the address is not one. Here the storage is made, and
/// every write and every reading fails: see [`note`].
#[must_use]
pub fn s3(options: &config::Files, send: Sender) -> Store {
    let base = options.url.trim_end_matches('/').to_owned();
    let address = Url::parse(&base).ok();
    Store {
        name: address.as_ref().map_or_else(|| base.clone(), |url| format!("{}{}", host_of(url), url.path())),
        valid: address.is_some(),
        base,
        region: options.region.clone(),
        key_id: options.key_id.clone(),
        secret: options.secret.clone(),
        send,
        now: clock(),
        first_retry: FIRST_RETRY,
    }
}

/// The host of an address with its port, when the port is not the one of the scheme: `host`
/// of a `URL` of JavaScript.
fn host_of(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    url.port().map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn hmac(key: &[u8], text: &str) -> Result<Vec<u8>> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(Error::internal)?;
    mac.update(text.as_bytes());
    Ok(mac.finalize().into_bytes().to_vec())
}

/// `encodeRfc3986` of `aws4fetch`: the four marks that `encodeURIComponent` leaves and AWS escapes.
fn rfc3986(text: &str) -> String {
    text.replace('!', "%21").replace('\'', "%27").replace('(', "%28").replace(')', "%29").replace('*', "%2A")
}

/// A number from 0 to 1, 1 left out: `Math.random()`.
fn random() -> f64 {
    let mut bytes = [0_u8; 8];
    if getrandom::fill(&mut bytes).is_err() {
        return 0.5;
    }
    // 53 bits, which is every number that a float holds between 0 and 1 at that step.
    #[allow(clippy::cast_precision_loss)]
    let fraction = (u64::from_le_bytes(bytes) >> 11) as f64 / (1_u64 << 53) as f64;
    fraction
}

impl Store {
    /// What the storage is, for a message: the address of the bucket, without any secret.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The clock that dates each signature. A test gives its own.
    #[must_use]
    pub fn with_clock(mut self, now: Clock) -> Self {
        self.now = now;
        self
    }

    /// The most that the wiki waits before it asks a busy storage again for the first time, in
    /// milliseconds. Each wait after it is at most the double of the one before.
    #[must_use]
    pub fn with_retry_wait(mut self, milliseconds: f64) -> Self {
        self.first_retry = milliseconds;
        self
    }

    /// The request for a key, signed at this moment as `AwsV4Signer` of `aws4fetch` signs it
    /// for the service `s3`: the payload is not signed, and the path is escaped once.
    fn signed(&self, method: Method, key: &str, body: Option<Bytes>) -> Result<Request> {
        let invalid = || Error::internal("FILES_URL is not an address: the storage of files cannot be asked.");
        if !self.valid {
            return Err(invalid());
        }
        let url = Url::parse(&format!("{}/{key}", self.base)).map_err(|_| invalid())?;
        // `2026-12-24T12:34:56.789Z` as `20261224T123456Z`.
        let iso = Moment((self.now)()).iso();
        let datetime: String =
            iso.split('.').next().unwrap_or_default().chars().filter(|one| !matches!(one, '-' | ':')).collect::<String>() + "Z";
        let date = start16(&datetime, 8);

        let path = decode_uri_component(&url.path().replace('+', " ")).unwrap_or_else(|| url.path().to_owned());
        let path = rfc3986(&encode_uri_component(&path).replace("%2F", "/"));
        // Each name of the question once, the first that is written, and none without a name.
        let mut seen: Vec<String> = Vec::new();
        let mut pairs: Vec<(String, String)> = Vec::new();
        for (name, value) in url.query_pairs() {
            if name.is_empty() || seen.iter().any(|one| *one == name) {
                continue;
            }
            seen.push(name.clone().into_owned());
            pairs.push((rfc3986(&encode_uri_component(&name)), rfc3986(&encode_uri_component(&value))));
        }
        pairs.sort();
        let search = pairs.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("&");

        let payload = "UNSIGNED-PAYLOAD";
        let signed_headers = "host;x-amz-content-sha256;x-amz-date";
        let canonical = format!(
            "{method}\n{path}\n{search}\nhost:{host}\nx-amz-content-sha256:{payload}\nx-amz-date:{datetime}\n\n{signed_headers}\n{payload}",
            host = host_of(&url)
        );
        let credential = format!("{date}/{}/s3/aws4_request", self.region);
        let to_sign = format!("AWS4-HMAC-SHA256\n{datetime}\n{credential}\n{}", hex(&Sha256::digest(canonical.as_bytes())));
        let mut key = hmac(format!("AWS4{}", self.secret).as_bytes(), &date)?;
        for part in [self.region.as_str(), "s3", "aws4_request"] {
            key = hmac(&key, part)?;
        }
        let signature = hex(&hmac(&key, &to_sign)?);

        let mut request = Request::new(method, url.to_string());
        if let Some(body) = body {
            request = request.body(body).header("content-type", "application/octet-stream");
        }
        Ok(request
            .header("x-amz-content-sha256", payload)
            .header("x-amz-date", datetime)
            .header(
                "authorization",
                format!("AWS4-HMAC-SHA256 Credential={}/{credential}, SignedHeaders={signed_headers}, Signature={signature}", self.key_id),
            )
            .wait(WAIT))
    }

    /// Asks the storage, and asks again while it is busy: `fetch` of `AwsClient`. A network
    /// that fails is not asked again.
    async fn ask(&self, method: &Method, key: &str, body: Option<&Bytes>, keep: Keep) -> Result<fetch::Answer> {
        let mut tried = 0;
        loop {
            let request = self.signed(method.clone(), key, body.cloned())?.keep(keep);
            let answer = (self.send)(request).await.map_err(Error::internal)?;
            if tried == RETRIES || (answer.status < 500 && answer.status != 429) {
                return Ok(answer);
            }
            let wait = random() * self.first_retry * f64::from(2_u32.pow(tried));
            tokio::time::sleep(Duration::from_secs_f64(wait.max(0.0) / 1000.0)).await;
            tried += 1;
        }
    }

    /// What the storage answered, in one line, for the log.
    fn refused(answer: &fetch::Answer, doing: &str) -> Error {
        let said = start16(&WHITE.replace_all(&answer.text(), |_| " ".to_owned()), 200);
        Error::internal(trim(&format!("The storage of files answered {} to {doing}. {said}", answer.status)))
    }

    /// Writes bytes under a key.
    ///
    /// # Errors
    /// When the storage cannot be reached or refuses. The reason goes to the log, and the
    /// person reads that the wiki failed.
    pub async fn put(&self, key: &str, bytes: Bytes) -> Result<()> {
        let answer = self.ask(&Method::PUT, key, Some(&bytes), Keep::Refusal).await?;
        if answer.ok() { Ok(()) } else { Err(Self::refused(&answer, "a write")) }
    }

    /// The bytes under a key, or nothing when the storage has nothing there.
    ///
    /// # Errors
    /// When the storage cannot be reached, refuses, or gives more than [`MOST_ANSWER`] bytes.
    pub async fn get(&self, key: &str) -> Result<Option<Bytes>> {
        let answer = self.ask(&Method::GET, key, None, Keep::AtMost(MOST_ANSWER)).await?;
        if answer.status == 404 {
            return Ok(None);
        }
        if answer.ok() { Ok(Some(answer.body)) } else { Err(Self::refused(&answer, "a reading")) }
    }
}

/// The bytes of a text in base64, as `Buffer.from(text, "base64")` of Node reads it: a
/// character that is not of base64 is passed over, both alphabets are read, and the first `=`
/// ends it.
fn bytes_of(text: &str) -> Vec<u8> {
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

/// The fingerprint in a name that the database holds for a file of the storage:
/// `/^blob:sha256:[0-9a-f]{64}$/`.
fn fingerprint(content: &str) -> Option<&str> {
    content.strip_prefix(PREFIX).filter(|hash| hash.len() == 64 && hash.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')))
}

/// Where a file is in the bucket.
fn key(hash: &str) -> String {
    format!("sha256/{}/{hash}", hash.get(..2).unwrap_or_default())
}

/// What was read, the oldest first.
#[derive(Default)]
struct Kept {
    held: HashMap<String, Arc<str>>,
    order: VecDeque<String>,
    size: usize,
}

/// The content of an image or a file, in the database or in the storage. Everything else in
/// the wiki sees base64, as before: [`Files::keep`] gives what to write in the database, and
/// [`Files::whole`] gives the base64 back from what was read.
pub struct Files {
    store: Option<Store>,
    kept: Mutex<Kept>,
    most: usize,
}

impl std::fmt::Debug for Files {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Files").field("store", &self.store).finish_non_exhaustive()
    }
}

impl Part for Files {
    fn open(state: &AppState) -> Self {
        Self::new(state.config().files.as_ref().map(|options| s3(options, fetch::of(state))))
    }
}

impl Files {
    /// The files of a wiki that keeps them in a storage, or in its database when there is none.
    #[must_use]
    pub fn new(store: Option<Store>) -> Self {
        Self { store, kept: Mutex::new(Kept::default()), most: MOST_KEPT }
    }

    /// How much of what was read stays in memory, in letters of base64. A test gives less
    /// than the 64 MiB of the wiki.
    #[must_use]
    pub fn with_most_kept(mut self, most: usize) -> Self {
        self.most = most;
        self
    }

    /// The storage, when the installation named one.
    #[must_use]
    pub fn store(&self) -> Option<&Store> {
        self.store.as_ref()
    }

    /// What the database holds for this content: its name in the storage, or itself.
    ///
    /// # Errors
    /// When the storage cannot be reached or refuses.
    pub async fn keep(&self, kind: Option<Kind>, content: &str) -> Result<String> {
        let Some(store) = self.store.as_ref().filter(|_| is_bytes(kind) && fingerprint(content).is_none()) else {
            return Ok(content.to_owned());
        };
        let bytes = bytes_of(content);
        let hash = hex(&Sha256::digest(&bytes));
        // The same bytes have the same name, so a file saved twice is kept once.
        if self.known(&hash).is_none() && store.get(&key(&hash)).await?.is_none() {
            store.put(&key(&hash), bytes.into()).await?;
        }
        self.remember(&hash, content);
        Ok(format!("{PREFIX}{hash}"))
    }

    /// The base64 of what the database holds for an image or a file.
    ///
    /// # Errors
    /// 502 when the file is in a storage and the wiki has none now, when the storage does not
    /// have the file any more, and when it gives other bytes for it.
    pub async fn whole(&self, kind: Option<Kind>, content: &str) -> Result<String> {
        let Some(hash) = fingerprint(content).filter(|_| is_bytes(kind)) else {
            return Ok(content.to_owned());
        };
        if let Some(known) = self.known(hash) {
            return Ok(known.to_string());
        }
        let Some(store) = &self.store else {
            return Err(Error::wiki(502, "This file is in a storage of files, and the wiki has none now. Set FILES_URL as it was."));
        };
        let Some(bytes) = store.get(&key(hash)).await? else {
            return Err(Error::wiki(502, format!("The storage of files at {} does not have this file any more.", store.name)));
        };
        if hex(&Sha256::digest(&bytes)) != hash {
            return Err(Error::wiki(502, format!("The storage of files at {} gave other bytes for this file.", store.name)));
        }
        let content = STANDARD.encode(&bytes);
        self.remember(hash, &content);
        Ok(content)
    }

    /// Rows as the database gave them, with the base64 back in the named fields. A row is of
    /// an image or a file by its `kind`, or by its `path` when it has no kind.
    ///
    /// # Errors
    /// What [`Files::whole`] refuses.
    pub async fn rows(&self, rows: &mut [Value], fields: &[&str]) -> Result<()> {
        for row in rows {
            let kind = match row.get("kind") {
                Some(Value::String(kind)) => kind.parse::<Kind>().ok(),
                _ => kind_of(row.get("path").and_then(Value::as_str).unwrap_or_default()),
            };
            if !is_bytes(kind) {
                continue;
            }
            for field in fields {
                let Some(Value::String(content)) = row.get(*field) else { continue };
                let whole = self.whole(kind, content).await?;
                row[*field] = Value::String(whole);
            }
        }
        Ok(())
    }

    fn known(&self, hash: &str) -> Option<Arc<str>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner).held.get(hash).cloned()
    }

    fn remember(&self, hash: &str, content: &str) {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.held.contains_key(hash) {
            return;
        }
        kept.held.insert(hash.to_owned(), Arc::from(content));
        kept.order.push_back(hash.to_owned());
        kept.size += len16(content);
        while kept.size > self.most {
            let Some(oldest) = kept.order.pop_front() else { break };
            if let Some(value) = kept.held.remove(&oldest) {
                kept.size -= len16(&value);
            }
        }
    }
}

/// The files of the wiki: in the bucket that the installation names with `FILES_URL`,
/// `FILES_KEY_ID` and `FILES_SECRET`, or in the database.
#[must_use]
pub fn of(state: &AppState) -> Arc<Files> {
    state.part::<Files>()
}

/// What the server says when it starts, when the bytes are kept in a bucket: the line
/// `Images and files are kept at ...` of `main.ts`.
///
/// With a `FILES_URL` that is not an address the Node server does not start. This one starts,
/// says so here, and fails every write and every reading of an image or a file.
#[must_use]
pub fn note(state: &AppState) -> Option<String> {
    let files = of(state);
    let store = files.store()?;
    Some(if store.valid {
        format!("Images and files are kept at {}.", store.name)
    } else {
        "FILES_URL is not an address: images and files cannot be kept or read until it is one.".to_owned()
    })
}

/// The addresses of this module: none. The storage is asked by `wiki`.
pub fn routes() -> Router<AppState> {
    Router::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_name_of_the_storage_from_anything_else() {
        let hash = "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881";
        assert_eq!(fingerprint(&format!("blob:sha256:{hash}")), Some(hash));
        for other in [
            hash.to_owned(),
            format!("blob:sha256:{}", &hash[1..]),
            format!("blob:sha256:{hash}0"),
            format!("blob:sha256:{}", hash.to_uppercase()),
            format!("blob:sha256:{hash}\n"),
            format!(" blob:sha256:{hash}"),
        ] {
            assert_eq!(fingerprint(&other), None, "{other}");
        }
        assert_eq!(key(hash), format!("sha256/2d/{hash}"));
    }

    #[test]
    fn gives_a_number_under_one() {
        for _ in 0..1000 {
            assert!((0.0..1.0).contains(&random()));
        }
    }
}
