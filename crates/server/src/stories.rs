//! The stories of chart++. Its command line checks a story and writes it as one page that
//! plays with no network; the wiki shows that page in an isolated frame. The pages are a cache,
//! named by their content, so the folder can be deleted at any time.
//!
//! [`Stories`] runs the command line with nothing in its environment, for 15 seconds at the
//! most. The command may say 4 MiB on each of its two outputs, and four run at once. `wiki`
//! asks it to build a story with the files that the story names.
//!
//! A page is named by the SHA-256 of the story, of its files, and of the size and the time of
//! writing of the command line, each written as the Node server wrote it. So a story has the
//! name that it had there, and a cache that an installation of that time filled still serves.
//!
//! The addresses that this module owns:
//!
//! *   `GET /render/{hash}`: it sends the page that a build kept, to whoever signed in and to
//!     a visitor of a public wiki, with the headers that give the page an origin of its own.
//! *   `GET /api/story?path=`, for whoever reads, a visitor included: the story of a document as
//!     it is published, built with the documents that it names and that who asks may read.
//!     With `&block=`, the story written in a page, named by the number of its block among
//!     the diagrams of the page: the server takes its text from the published page.
//! *   `POST /api/story`, for whoever signed in: the same for a text that is being written, of
//!     at most the 8 MiB of a document ([`MAX_CONTENT`]), so that a story that can be saved
//!     can be played. It is a POST because the content of a story does not fit in an address.
//!     The path says where the files of the story are looked for, so the story of a page is
//!     sent with the path of the page.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, UNIX_EPOCH};

use axum::Router;
use axum::extract::{RawQuery, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode, Uri};
use axum::response::{IntoResponse as _, Response};
use axum::routing::get;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt as _};
use tokio::process::Command;
use tokio::sync::Semaphore;
use wiki_pp_core::MAX_CONTENT;
use wiki_pp_core::js::{self, Pattern, decode_uri_component, len16};

use crate::auth::query;
use crate::errors::{Error, Result};
use crate::input::{Input, object, string};
use crate::principals::{Role, require_role};
use crate::reply;
use crate::state::{AppState, Part};
use crate::view::View;

/// How long the command line may take to build one story.
const TIMEOUT: Duration = Duration::from_secs(15);
/// How many stories are built at the same time. The others wait for their turn.
const MOST_AT_ONCE: usize = 4;
/// How much the command line may say on each of its outputs: `maxBuffer` of Node.
const MOST_OUTPUT: usize = 4 * 1024 * 1024;

/// What the command line says of each file it reads and writes, which is not about the story.
static NOTES: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^(Wrote|Checked) .*$", "gm"));

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new().route("/render/{hash}", get(render)).route("/api/story", get(published).post(story))
}

/// What a browser may do with the page of a story. A story runs its own script, so it has an
/// origin of its own: it cannot read the wiki, its cookie or the network, even when someone
/// opens its address outside the frame. Only the wiki itself shows it in a frame.
const ORIGIN_OF_ITS_OWN: &str = "sandbox allow-scripts allow-downloads; frame-ancestors 'self'";

pub(crate) fn with_pointers(mut page: String) -> String {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    // The offline player has its own script allowlist. Add only the fixed
    // bridge, never executable text from the room or its query parameters.
    use sha2::{Digest as _, Sha256};
    const BRIDGE: &str = include_str!("rooms/stage.js");
    let digest = STANDARD.encode(Sha256::digest(BRIDGE.as_bytes()));
    page = page.replacen("script-src ", &format!("script-src 'sha256-{digest}' "), 1);
    page.push_str("<script>");
    page.push_str(BRIDGE);
    page.push_str("</script>");
    page
}

/// `GET /render/{hash}`: the page of a story that was built. Its name is its content, so a
/// browser keeps it for a year.
async fn render(State(state): State<AppState>, address: Uri) -> Result<Response> {
    // The name is read from the address as it came. One that is not text when its escapes are
    // undone is the name of no story, as for Hono, and not a request that is wrong.
    let written = address.path().rsplit('/').next().unwrap_or("");
    let hash = decode_uri_component(written).unwrap_or_else(|| written.to_owned());
    let Some(page) = of(&state).page(&hash).await else { return Err(Error::wiki(404, "This story is not built.")) };
    let page = if crate::auth::query(address.query(), "pointers").as_deref() == Some("1") { with_pointers(page) } else { page };
    let headers = [
        (CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8")),
        (CACHE_CONTROL, HeaderValue::from_static("private, max-age=31536000, immutable")),
        (CONTENT_SECURITY_POLICY, HeaderValue::from_static(ORIGIN_OF_ITS_OWN)),
    ];
    Ok((StatusCode::OK, headers, page).into_response())
}

/// What the server says when it starts, when the command line of chart++ was not found:
/// the line about `LONELY_CHART_BIN`.
#[must_use]
pub fn note(state: &AppState) -> Option<String> {
    (!of(state).available())
        .then(|| "The command line of chart++ was not found: stories are saved but not checked or played. Set LONELY_CHART_BIN.".to_owned())
}

/// The stories of this server: the command line that the installation names, and the folder
/// `stories` of its data.
#[must_use]
pub fn of(state: &AppState) -> Arc<Stories> {
    state.part::<Stories>()
}

impl Part for Stories {
    fn open(state: &AppState) -> Self {
        Self::new(state.config().lonely_chart.clone(), state.config().data.join("stories"))
    }
}

/// What came of building a story. As JSON it is `{"state": ..., "hash": ..., "diagnostics":
/// ...}`, with `hash` only for a story that is ready.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum StoryResult {
    /// The story is built, and its page is kept under `hash`.
    Ready {
        /// The name of the page: 64 letters of hexadecimal.
        hash: String,
        /// What the command line said, such as a warning. Empty for a page that was kept already.
        diagnostics: String,
    },
    /// The command line refused the story.
    Refused {
        /// Why, in the words of the command line.
        diagnostics: String,
    },
    /// There is no compiler, so nothing is known of the story.
    Unchecked {
        /// The sentence that says how to name the command line.
        diagnostics: String,
    },
}

/// The command line of chart++, and the pages that it built.
#[derive(Debug)]
pub struct Stories {
    command: Option<PathBuf>,
    cache: PathBuf,
    turns: Semaphore,
    limit: Duration,
}

impl Stories {
    /// The stories built by `command`, which may be absent, with their pages in `cache`. The
    /// folder is made now. When it cannot be made, the first story that is built says so.
    #[must_use]
    pub fn new(command: Option<PathBuf>, cache: impl Into<PathBuf>) -> Self {
        let cache = cache.into();
        let _ = std::fs::create_dir_all(&cache);
        Self { command, cache, turns: Semaphore::new(MOST_AT_ONCE), limit: TIMEOUT }
    }

    /// The same stories with another limit of time than the 15 seconds of the wiki. A test
    /// shortens it.
    #[must_use]
    pub fn with_limit(mut self, limit: Duration) -> Self {
        self.limit = limit;
        self
    }

    /// Whether there is a command line to build with.
    #[must_use]
    pub fn available(&self) -> bool {
        self.command.as_deref().is_some_and(Path::exists)
    }

    /// Build a story with the files it names, each by the path that the story gives it. The
    /// caller chooses the paths: `files_of_story` of `wiki-pp-core` gives only paths that
    /// stay inside the folder of the story.
    ///
    /// # Errors
    /// When a path has a `..` in it, when the command line cannot be read, or when a file of
    /// the story or its page cannot be written. A story that the command line refuses is not an error: it is
    /// [`StoryResult::Refused`].
    pub async fn build(&self, content: &str, files: &HashMap<String, Vec<u8>>) -> Result<StoryResult> {
        let Some(command) = self.command.as_deref().filter(|command| command.exists()) else {
            return Ok(StoryResult::Unchecked {
                diagnostics: "The command line of chart++ was not found. Set LONELY_CHART_BIN to its path.".to_owned(),
            });
        };
        // The caller gives paths that stay inside the folder of the story. One that climbs out
        // of it would be written beside the files of the machine, so it is never written.
        if let Some(path) = files.keys().find(|path| path.split(['/', '\\']).any(|part| part == "..")) {
            return Err(Error::internal(format!("A file of a story has a path that leaves its folder: `{path}`.")));
        }
        // Another build of chart++ writes another page for the same story.
        let written = tokio::fs::metadata(command).await?;
        let mut digest = Sha256::new();
        digest.update(format!("{}:{}\n{}\n{content}", js::number(milliseconds(&written)), written.len(), len16(content)));
        // In the order in which JavaScript sorts texts: by their UTF-16 code units.
        let mut sorted: Vec<(&String, &Vec<u8>)> = files.iter().collect();
        sorted.sort_by(|(one, _), (other, _)| one.encode_utf16().cmp(other.encode_utf16()));
        for (path, bytes) in sorted {
            digest.update(format!("\n{path}\n{}\n", bytes.len()));
            digest.update(bytes);
        }
        let hash: String = digest.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        let kept = self.file(&hash);
        if kept.exists() {
            return Ok(StoryResult::Ready { hash, diagnostics: String::new() });
        }
        let _turn = self.turns.acquire().await.map_err(Error::internal)?;
        // Dropped at the end, whatever the end is, and the folder goes with it.
        let folder = Folder::new()?;
        // XML is the other spelling of LCL, and its extension says so.
        let name = if js::trim_start(content).starts_with('<') { "story.lcl.xml" } else { "story.lcl" };
        let source = folder.at(name);
        tokio::fs::write(&source, content).await?;
        for (path, bytes) in files {
            let file = folder.at(path);
            if let Some(parent) = file.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::write(&file, bytes).await?;
        }
        let Ran { ok, output } = run(command, &source, self.limit).await;
        let diagnostics = output.replace(&*source.to_string_lossy(), name);
        let diagnostics = js::trim(&NOTES.replace_all(&diagnostics, |_| String::new())).to_owned();
        let page = folder.at("story.html");
        if !ok || !page.exists() {
            let diagnostics = if diagnostics.is_empty() { "The story was not built.".to_owned() } else { diagnostics };
            return Ok(StoryResult::Refused { diagnostics });
        }
        // Written beside its place and then moved there, so nobody reads half a page.
        let mut partial = OsString::from(&kept);
        partial.push(format!(".{}.{}", std::process::id(), letters(11)?));
        tokio::fs::create_dir_all(&self.cache).await?;
        tokio::fs::write(&partial, tokio::fs::read(&page).await?).await?;
        tokio::fs::rename(&partial, &kept).await?;
        Ok(StoryResult::Ready { hash, diagnostics })
    }

    /// The page of a story that was built, by the name that [`Stories::build`] gave it.
    pub async fn page(&self, hash: &str) -> Option<String> {
        if hash.len() != 64 || !hash.bytes().all(|letter| matches!(letter, b'0'..=b'9' | b'a'..=b'f')) {
            return None;
        }
        tokio::fs::read(self.file(hash)).await.ok().map(|page| String::from_utf8_lossy(&page).into_owned())
    }

    fn file(&self, hash: &str) -> PathBuf {
        self.cache.join(format!("{hash}.html"))
    }
}

/// When a file was last written, in milliseconds since 1970 with their fraction: `mtimeMs` of
/// Node.
#[allow(clippy::cast_precision_loss, reason = "the seconds of a file are far below what a double holds whole")]
fn milliseconds(file: &Metadata) -> f64 {
    match file.modified().map(|written| written.duration_since(UNIX_EPOCH)) {
        Ok(Ok(since)) => milliseconds_of(since.as_secs() as f64, since.subsec_nanos()),
        // Before 1970 the seconds are below zero and the nanoseconds still count forward.
        Ok(Err(before)) => {
            let before = before.duration();
            match before.subsec_nanos() {
                0 => milliseconds_of(-(before.as_secs() as f64), 0),
                nanoseconds => milliseconds_of(-(before.as_secs() as f64) - 1.0, 1_000_000_000 - nanoseconds),
            }
        }
        Err(_) => 0.0,
    }
}

/// The milliseconds of a time that the system gives in seconds and nanoseconds, computed in
/// the two steps of Node, so that the last digits of the fraction are the same.
fn milliseconds_of(seconds: f64, nanoseconds: u32) -> f64 {
    seconds * 1e3 + f64::from(nanoseconds) / 1e6
}

/// Letters and digits taken by chance, for a name that nothing else has.
fn letters(count: usize) -> Result<String> {
    const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut random = vec![0_u8; count];
    getrandom::fill(&mut random).map_err(Error::internal)?;
    Ok(random.iter().map(|byte| char::from(LETTERS[usize::from(*byte) % LETTERS.len()])).collect())
}

/// A folder of its own for one build, in the folder of temporary files, as `mkdtemp` makes
/// it: `wiki-pp-` and six letters, open to this user only. It is removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Result<Self> {
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        let mut last = None;
        for _ in 0..16 {
            let folder = std::env::temp_dir().join(format!("wiki-pp-{}", letters(6)?));
            match builder.create(&folder) {
                Ok(()) => return Ok(Self(folder)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => last = Some(error),
                Err(error) => return Err(error.into()),
            }
        }
        Err(last.map_or_else(|| Error::internal("No folder was made for the story."), Error::from))
    }

    /// The place of a path inside the folder. The path is added after a `/`, as `join` of
    /// Node adds it, so one that starts with `/` is still inside.
    fn at(&self, path: &str) -> PathBuf {
        let mut place = OsString::from(&self.0);
        place.push("/");
        place.push(path);
        PathBuf::from(place)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What the command line said on one of its outputs, as far as the wiki keeps it.
struct Heard<R> {
    from: Option<R>,
    bytes: Vec<u8>,
}

impl<R: AsyncRead + Unpin> Heard<R> {
    fn open(&self) -> bool {
        self.from.is_some()
    }

    /// Reads what there is. False when the command line said more than the wiki keeps.
    async fn more(&mut self) -> bool {
        let Some(from) = self.from.as_mut() else { return true };
        let mut some = [0_u8; 16 * 1024];
        match from.read(&mut some).await {
            Ok(0) | Err(_) => {
                self.from = None;
                true
            }
            Ok(count) => {
                let room = MOST_OUTPUT - self.bytes.len();
                self.bytes.extend_from_slice(&some[..count.min(room)]);
                count <= room
            }
        }
    }
}

/// How a run of the command line ended.
struct Ran {
    /// Whether it ended by itself, in time, and said that all went well.
    ok: bool,
    /// What it said: its output, a new line, and its errors.
    output: String,
}

/// Runs the command line on a story: with nothing in its environment, with a limit of time
/// and a limit on each output. Past a limit it is ended, and what it said until then is kept.
async fn run(command: &Path, source: &Path, limit: Duration) -> Ran {
    let started = Command::new(command)
        .args(["build", "--html", "--play-only"])
        .arg(source)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn();
    // A command line that does not start said nothing.
    let Ok(mut child) = started else { return Ran { ok: false, output: "\n".to_owned() } };
    // Node keeps the input open and writes nothing to it. So does this.
    let _input = child.stdin.take();
    let mut said = Heard { from: child.stdout.take(), bytes: Vec::new() };
    let mut complained = Heard { from: child.stderr.take(), bytes: Vec::new() };
    let late = tokio::time::sleep(limit);
    tokio::pin!(late);
    let mut took_too_long = false;
    let ended = loop {
        tokio::select! {
            fits = said.more(), if said.open() => if !fits { break None },
            fits = complained.more(), if complained.open() => if !fits { break None },
            ended = child.wait(), if !said.open() && !complained.open() => break ended.ok(),
            () = &mut late => {
                // One that ended and left an output open to another program is not late.
                let ended = child.try_wait().ok().flatten();
                took_too_long = ended.is_none();
                break ended;
            }
        }
    };
    let ok = match ended {
        Some(status) => status.success(),
        None => {
            let _ = child.start_kill();
            let _ = child.wait().await;
            false
        }
    };
    let late = if took_too_long { "\nThe story took longer than 15 seconds to build." } else { "" };
    Ran { ok, output: format!("{}\n{}{late}", String::from_utf8_lossy(&said.bytes), String::from_utf8_lossy(&complained.bytes)) }
}

// ---------------------------------------------------------------------------------------------
// The addresses that build a story through the view of who asks.
// ---------------------------------------------------------------------------------------------

/// `GET /api/story?path=`: the story as it is published, for whoever may not ask to build
/// another text.
async fn published(view: View, RawQuery(raw): RawQuery) -> Result<Response> {
    // `block` names a story written in a page, by its number among the diagrams of the page.
    let block = match query(raw.as_deref(), "block") {
        None => None,
        Some(written) if !written.is_empty() && written.bytes().all(|digit| digit.is_ascii_digit()) && written.len() <= 6 => {
            written.parse::<usize>().ok()
        }
        Some(_) => return Err(Error::wiki(400, "`block` is the number of a diagram of the page, counted from zero.")),
    };
    Ok(reply::json(&view.published(&query(raw.as_deref(), "path").unwrap_or_default(), block).await?))
}

#[derive(Deserialize)]
struct Written {
    path: String,
    content: String,
}

/// `POST /api/story`: a story that is being written, built with the documents that it names.
///
/// The text is taken as far as a document is, [`MAX_CONTENT`] bytes, and past it the refusal
/// is the sentence that refuses the save. A lower limit here would leave a story that the wiki
/// saved and that nobody who is signed in could play, since the screens send the text.
async fn story(view: View, input: Input) -> Result<Response> {
    require_role(view.user(), Role::Reader)?;
    let Written { path, content } = input.read(&object([("path", string()), ("content", string())]))?;
    if content.len() > MAX_CONTENT {
        return Err(Error::wiki(400, "The content is larger than 8 MiB."));
    }
    Ok(reply::json(&view.story(&path, &content).await?))
}

impl Stories {
    // Do not put a private rehearsal in the normal hash-addressed render cache.
    pub(crate) async fn rehearse(&self, source: &str, files: &HashMap<String, Vec<u8>>) -> Result<String> {
        let _slot = self.turns.acquire().await.map_err(Error::internal)?;
        let folder = Folder::new()?;
        let temporary = Self::new(self.command.clone(), folder.at("preview")).with_limit(self.limit);
        match temporary.build(source, files).await? {
            StoryResult::Ready { hash, .. } => {
                temporary.page(&hash).await.ok_or_else(|| Error::wiki(422, "The story could not be played."))
            }
            StoryResult::Unchecked { diagnostics } | StoryResult::Refused { diagnostics } => Err(Error::wiki(422, diagnostics)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::Value;

    use super::*;

    /// The cases `mtimeMs` of `fixtures/server/stories.json` were made by Node: the text of
    /// `seconds * 1e3 + nanoseconds / 1e6`, which is how it computes the `mtimeMs` of a file.
    #[test]
    fn writes_the_time_of_a_file_as_node_does() {
        let folder = std::env::var("SERVER_FIXTURES")
            .map_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/server"), PathBuf::from);
        let fixture: Value = serde_json::from_str(&std::fs::read_to_string(folder.join("stories.json")).unwrap()).unwrap();
        let cases: Vec<&Value> = fixture["cases"].as_array().unwrap().iter().filter(|case| case["call"] == "mtimeMs").collect();
        assert!(cases.len() >= 20, "the file holds the cases");
        for case in cases {
            let (seconds, nanoseconds) = (case["args"][0].as_f64().unwrap(), u32::try_from(case["args"][1].as_u64().unwrap()).unwrap());
            assert_eq!(js::number(milliseconds_of(seconds, nanoseconds)), case["expected"].as_str().unwrap(), "{}", case["name"]);
        }
    }

    #[test]
    fn puts_a_path_inside_the_folder_as_join_of_node_does() {
        let folder = Folder(PathBuf::from("/tmp/wiki-pp-abc123-not-made"));
        assert_eq!(folder.at("story.lcl"), PathBuf::from("/tmp/wiki-pp-abc123-not-made/story.lcl"));
        assert_eq!(folder.at("deep/er/a.mmd"), PathBuf::from("/tmp/wiki-pp-abc123-not-made/deep/er/a.mmd"));
        assert!(folder.at("/etc/x").starts_with("/tmp/wiki-pp-abc123-not-made"));
    }
}
