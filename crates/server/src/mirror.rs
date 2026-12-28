//! A copy of the wiki as a folder of files under git: one commit for each published change, by
//! its author, on its day. The wiki stays the source. The folder is for reading, for tools that
//! work on files, and for leaving: everything written is in it, with its history.
//!
//! [`Mirror`] runs the program `git`: no library of git, never through a shell, the arguments
//! as a list, and what a person wrote, a message and the paths, on the input of the command
//! and never among its arguments. The same changes give the commits that the Node server
//! gave, down to their names, so a mirror that an installation of that time started goes on
//! with the same history.
//!
//! What it runs, in the folder of `WIKI_MIRROR`, each time something is published and once
//! when the server starts:
//!
//! 1.  `git init --quiet --initial-branch=main`, when the folder has no `.git`.
//! 2.  `git rev-parse --verify --quiet HEAD`. When it fails the folder has no commit, and the
//!     copy starts at the first revision.
//! 3.  Otherwise `git log -1 --grep=^Wiki-Revision:  --format=%B`: the message of the last
//!     commit that has such a line. Its last line names the last revision that has a commit.
//!     A repository without such a commit, or whose last one ends with another line, is
//!     somebody else's, and is left alone.
//! 4.  For each change published since, in the order of its first revision: the files that
//!     moved or were deleted are removed and the others written, a document whose path is
//!     also a folder beside that folder, as said below, then
//!     `git rm --cached --quiet --ignore-unmatch --pathspec-from-file=- --pathspec-file-nul`
//!     with the paths that are gone, `git add --force --pathspec-from-file=- --pathspec-file-nul`
//!     with the paths that were written, each path as `:(literal)path` and a NUL between two,
//!     and `git commit --quiet --allow-empty --no-verify --cleanup=verbatim --file=-` with the
//!     message of the change, who approved it, on one line, and `Wiki-Revision:` with its
//!     last revision.
//!     The author is the author of the change, the committer is `lonely-wiki`, both at
//!     `wiki@localhost`, and both dates are the moment of the first revision of the change.
//! 5.  `git push --quiet origin HEAD`, with `WIKI_MIRROR_PUSH=1`, when there was a commit.
//!
//! Every command starts with `-c core.quotePath=false -c commit.gpgSign=false
//! -c core.autocrlf=false -c core.ignoreCase=false`, gets the environment of the server with
//! `GIT_TERMINAL_PROMPT=0` and without the secrets of the wiki and the variables that name
//! another repository, may take 60 seconds and may say 64 MiB on each of its outputs.
//! Past a limit it is asked to end with SIGTERM, so that git removes its lock, and it is
//! killed when it has not ended 5 seconds later.
//!
//! The paths and the contents are those of the database, as `wiki` checked them when they were
//! written: a path never starts with a dot, never climbs and never names `.git`. A row that
//! came another way, with a part `..` or `.git`, is refused before anything is written, and
//! the copy stops there with its reason.
//!
//! The wiki holds a document under the path of another, `a.md/b.md` and `a.md`, and a disk
//! holds a file or a folder at one name. The folder keeps the name, and the document `a.md` is
//! the file `.a.md` beside it, for as long as the wiki holds a document under `a.md/`. When
//! the last one is gone, the file is `a.md` again. Each of the two moves is one step of the
//! disk, and git is told what the folder holds after them, so a copy that stopped before its
//! commit is made again and ends at the same commit.
//!
//! It has no address of its own. `GET /api/upkeep`, which belongs to `shell`, shows
//! [`problem`].

use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axum::Router;
use lonely_wiki_core::{Kind, js, kind_of};
use serde::Deserialize;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _};
use tokio::process::{Child, Command};

use crate::errors::{Error, Result};
use crate::files::content_of;
use crate::state::{AppState, Part};
use crate::wiki::Wiki;
use crate::{fetch, store, stories};

/// The line of a commit that names the last revision it holds.
const TRAILER: &str = "Wiki-Revision";
/// How long one command of git may take: `timeout` of `execFile`.
const TIMEOUT: Duration = Duration::from_secs(60);
/// How much a command may say on each of its outputs: `maxBuffer` of `execFile`.
const MOST_OUTPUT: usize = 64 * 1024 * 1024;
/// How long a command that was asked to end may take to end, before it is ended.
#[cfg(unix)]
const GRACE: Duration = Duration::from_secs(5);
/// What every command starts with, so that the configuration of the machine does not change a
/// path, sign a commit, rewrite the end of a line or take `A.md` for `a.md`.
const ALWAYS: [&str; 8] =
    ["-c", "core.quotePath=false", "-c", "commit.gpgSign=false", "-c", "core.autocrlf=false", "-c", "core.ignoreCase=false"];

/// What git does not get of the environment of the server: the secrets of the wiki, which a
/// hook or a helper of git has no use for, and the variables that would send git to another
/// repository than the folder of the mirror.
const WITHHELD: [&str; 15] = [
    "DATABASE_URL",
    "SMTP_URL",
    "FILES_SECRET",
    "OIDC_CLIENT_SECRET",
    "HODOR_CLIENT_SECRET",
    "KEYCLOAK_CLIENT_SECRET",
    "FIREBASE_API_KEY",
    "EMBEDDINGS_KEY",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
];

/// The addresses of this module: none.
pub fn routes() -> Router<AppState> {
    Router::new()
}

/// The mirror of a server, when the installation names a folder with `WIKI_MIRROR`.
struct Installed(Option<Arc<Mirror>>);

impl Part for Installed {
    fn open(state: &AppState) -> Self {
        // An empty variable is not set.
        let folder = state.config().mirror.clone().filter(|folder| !folder.as_os_str().is_empty());
        // The mirror only reads the wiki, so this one tells no module of anything.
        let wiki = || Wiki::new(state.db().clone(), stories::of(state), store::of(state));
        Self(folder.map(|folder| Arc::new(Mirror::new(wiki(), folder, state.config().mirror_push))))
    }
}

/// The mirror in git of this server, when the installation names its folder.
#[must_use]
pub fn of(state: &AppState) -> Option<Arc<Mirror>> {
    state.part::<Installed>().0.clone()
}

/// Write what was published since the last commit, beside the request that published.
/// Nothing without a folder, and nothing more while a copy already waits for its turn
/// ([`Mirror::follow`]).
pub fn sync(state: &AppState) {
    if let Some(mirror) = of(state) {
        mirror.follow();
    }
}

/// Why the last copy failed, or an empty text, also without a mirror: `mirror?.problem ?? ""`
/// of `GET /api/upkeep`.
#[must_use]
pub fn problem(state: &AppState) -> String {
    of(state).map(|mirror| mirror.problem()).unwrap_or_default()
}

/// A revision as `Wiki::revisions_after` gives it.
#[derive(Debug, Deserialize)]
struct Revision {
    id: i64,
    action: String,
    path: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    content: Option<String>,
    /// The moment as `toISOString` of JavaScript writes it.
    created_at: String,
    change: i64,
    message: String,
    author: String,
    #[serde(default)]
    approved_by: Option<String>,
    /// The path that the document had before this revision, when it had one.
    #[serde(default)]
    before: Option<String>,
}

/// A copy of a wiki in a folder under git.
#[derive(Debug)]
pub struct Mirror {
    /// Why the last copy failed, or an empty text.
    problem: Mutex<String>,
    wiki: Wiki,
    folder: PathBuf,
    push: bool,
    /// Held by the copy that runs: the others wait for it.
    work: tokio::sync::Mutex<()>,
    /// Whether a copy asked by [`Mirror::follow`] waits for its turn.
    waiting: AtomicBool,
    program: OsString,
    limit: Duration,
}

impl Mirror {
    /// The mirror of a wiki in a folder, which also sends each commit to the remote `origin`
    /// of that folder when `push` is true: `new Mirror(wiki, { folder, push })`.
    #[must_use]
    pub fn new(wiki: Wiki, folder: impl Into<PathBuf>, push: bool) -> Self {
        Self {
            problem: Mutex::new(String::new()),
            wiki,
            folder: folder.into(),
            push,
            work: tokio::sync::Mutex::new(()),
            waiting: AtomicBool::new(false),
            program: OsString::from("git"),
            limit: TIMEOUT,
        }
    }

    /// The same mirror with another program in the place of `git`. A test gives one that is
    /// absent, that hangs, or that writes down what it was asked.
    #[must_use]
    pub fn with_program(mut self, program: impl Into<OsString>) -> Self {
        self.program = program.into();
        self
    }

    /// The same mirror with another limit of time for a command than the 60 seconds of the
    /// wiki. A test shortens it.
    #[must_use]
    pub fn with_limit(mut self, limit: Duration) -> Self {
        self.limit = limit;
        self
    }

    /// Why the last copy failed, or an empty text. The upkeep of the wiki shows it.
    #[must_use]
    pub fn problem(&self) -> String {
        self.problem.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Copy what was published since the last commit. Calls wait for each other, in the order
    /// in which they came, so two never write the folder at once. A copy that fails says why
    /// in [`Mirror::problem`] and in the log, and is tried again at the next call.
    pub async fn sync(&self) {
        let _turn = self.work.lock().await;
        self.turn().await;
    }

    /// Ask for a copy beside the caller, as a publication does. While a copy asked this way
    /// waits for its turn, another call starts nothing: the copy that waits reads, when its
    /// turn comes, everything that was published before, so a burst of publications starts
    /// one copy after the one that runs and not one for each. The commits are the same, one
    /// for each change, in the same order.
    pub fn follow(self: &Arc<Self>) {
        if self.waiting.swap(true, Ordering::AcqRel) {
            return;
        }
        let mirror = Arc::clone(self);
        tokio::spawn(async move {
            let _turn = mirror.work.lock().await;
            // From here on a publication asks for a copy of its own: this one may have read already.
            mirror.waiting.store(false, Ordering::Release);
            mirror.turn().await;
        });
    }

    /// One copy, by whoever holds the turn.
    async fn turn(&self) {
        let problem = match self.copy().await {
            Ok(()) => String::new(),
            Err(error) => {
                let problem = error.to_string();
                eprintln!("The mirror in git failed, and is tried again after the next change. {problem}");
                problem
            }
        };
        *self.problem.lock().unwrap_or_else(PoisonError::into_inner) = problem;
    }

    async fn copy(&self) -> Result<()> {
        tokio::fs::create_dir_all(&self.folder).await.map_err(|error| self.disk("make the folder", &self.folder, &error))?;
        if !self.at(".git").exists() {
            self.git(&["init", "--quiet", "--initial-branch=main"], "", &[]).await?;
        }
        // The revisions of one change together, and the changes in the order in which each
        // one first comes: a `Map` of JavaScript keeps its keys in that order.
        let mut groups: Vec<Vec<Revision>> = Vec::new();
        for row in self.wiki.revisions_after(self.last().await?).await? {
            let revision: Revision = serde_json::from_value(row)?;
            match groups.iter_mut().find(|group| group.first().is_some_and(|first| first.change == revision.change)) {
                Some(group) => group.push(revision),
                None => groups.push(vec![revision]),
            }
        }
        for revisions in &groups {
            self.commit(revisions).await?;
        }
        if self.push && !groups.is_empty() {
            self.git(&["push", "--quiet", "origin", "HEAD"], "", &[]).await?;
        }
        Ok(())
    }

    /// The last revision that has a commit, 0 for a new folder.
    async fn last(&self) -> Result<i32> {
        if self.git(&["rev-parse", "--verify", "--quiet", "HEAD"], "", &[]).await.is_err() {
            return Ok(0);
        }
        let grep = format!("--grep=^{TRAILER}: ");
        let found = self.git(&["log", "-1", &grep, "--format=%B"], "", &[]).await?;
        // What is no number is `NaN`, and so is a last line that names no revision.
        let last = named(&found).map_or(f64::NAN, |number| fetch::number(Some(&Value::String(number.to_owned()))));
        if !last.is_finite() || last.fract() != 0.0 || last < 1.0 {
            return Err(Error::internal(format!(
                "{} is a git repository with other commits. Give the mirror a folder of its own.",
                self.folder.display()
            )));
        }
        // A number past what the database counts with is refused by PostgreSQL in the Node
        // server, with these words.
        let written = js::number(last);
        written.parse().map_err(|_| {
            Error::internal(if written.bytes().all(|digit| digit.is_ascii_digit()) {
                format!("value \"{written}\" is out of range for type integer")
            } else {
                format!("invalid input syntax for type integer: \"{written}\"")
            })
        })
    }

    async fn commit(&self, revisions: &[Revision]) -> Result<()> {
        let Some(first) = revisions.first() else { return Ok(()) };
        // In the order in which each path first comes, once, as a `Set` of JavaScript.
        let mut gone: Vec<&str> = Vec::new();
        for revision in revisions {
            let before = revision.before.as_deref().filter(|before| !before.is_empty() && *before != revision.path);
            let deleted = (revision.action == "delete").then_some(revision.path.as_str());
            for path in before.into_iter().chain(deleted) {
                if !gone.contains(&path) {
                    gone.push(path);
                }
            }
        }
        // Before anything is written: the wiki refuses such a path, and a row that came another
        // way is not followed out of the folder or into the repository itself.
        for revision in revisions {
            for path in [Some(revision.path.as_str()), revision.before.as_deref()].into_iter().flatten() {
                if !inside(path) {
                    return Err(Error::internal(format!(
                        "The mirror does not write `{path}`: it is outside the folder of the mirror, or inside its .git."
                    )));
                }
            }
        }
        // Remove first: in one change a document can take the path another one had.
        let mut beside: Vec<&str> = Vec::new();
        for path in &gone {
            if self.remove(path).await? {
                beside.push(path);
            }
            self.prune(dirname(path)).await;
        }
        let mut written: Vec<String> = Vec::new();
        for revision in revisions {
            if revision.action == "delete" {
                continue;
            }
            let kind = revision.kind.as_deref().and_then(|kind| kind.parse::<Kind>().ok());
            let content = content_of(kind, revision.content.as_deref().unwrap_or_default());
            let place = self.write(&revision.path, &content).await?;
            add(&mut written, &place);
        }
        // What git is told. A document that was beside a folder of its name is taken out of
        // git there, and never at its path, which is a folder to git: git refuses to take a
        // folder out. A copy that did not reach its commit may have removed that folder, and
        // then the paths under it that this change removes say that it was one.
        let mut removed: Vec<String> = Vec::new();
        for path in &gone {
            let was_beside = beside.contains(path) || gone.iter().any(|other| under(other, path));
            add(&mut removed, &if was_beside { aside(path) } else { (*path).to_owned() });
        }
        // The documents that changed place, read from the folder as it is now and not from
        // what this copy did, so that a copy that is made again tells git the same.
        let touched = gone.iter().copied().chain(revisions.iter().map(|revision| revision.path.as_str()));
        for folder in named_as_documents(touched) {
            let beside = aside(folder);
            if is_file(&self.at(folder)).await {
                add(&mut removed, &beside);
                add(&mut written, folder);
            } else if is_file(&self.at(&beside)).await {
                add(&mut written, &beside);
            }
        }
        // Apart from the files: on a disk that ignores case, `a.md` is there after `A.md` is gone.
        self.stage(&["rm", "--cached", "--quiet", "--ignore-unmatch"], &removed).await?;
        self.stage(&["add", "--force"], &written).await?;
        let name = author(&first.author);
        let date = first.created_at.as_str();
        let approved =
            first.approved_by.as_deref().filter(|name| !name.is_empty()).map(|name| format!("Approved-By: {}\n", one_line(name)));
        let last = revisions.iter().map(|revision| revision.id).max().unwrap_or(first.id);
        let message = format!("{}\n\n{}{TRAILER}: {last}\n", first.message, approved.unwrap_or_default());
        let who = [
            ("GIT_AUTHOR_NAME", name),
            ("GIT_AUTHOR_EMAIL", "wiki@localhost"),
            ("GIT_AUTHOR_DATE", date),
            ("GIT_COMMITTER_NAME", "lonely-wiki"),
            ("GIT_COMMITTER_EMAIL", "wiki@localhost"),
            ("GIT_COMMITTER_DATE", date),
        ];
        self.git(&["commit", "--quiet", "--allow-empty", "--no-verify", "--cleanup=verbatim", "--file=-"], &message, &who).await?;
        Ok(())
    }

    /// Tells git which paths changed, on its input: a path is never an argument, and
    /// `:(literal)` keeps git from reading a mark in it.
    async fn stage(&self, command: &[&str], paths: &[String]) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut args = command.to_vec();
        args.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
        let input = paths.iter().map(|path| format!(":(literal){path}")).collect::<Vec<_>>().join("\0");
        self.git(&args, &input, &[]).await?;
        Ok(())
    }

    /// Removes the file of a document that moved or was deleted. True when a folder is at its
    /// path, and the document was beside it ([`aside`]). A file that is not there was removed
    /// by a copy that did not reach its commit.
    async fn remove(&self, path: &str) -> Result<bool> {
        let file = self.at(path);
        let error = match tokio::fs::remove_file(&file).await {
            Ok(()) => return Ok(false),
            Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => return Ok(false),
            Err(error) => error,
        };
        if !is_folder(&file).await {
            return Err(self.disk("remove the file", &file, &error));
        }
        let beside = self.at(&aside(path));
        match tokio::fs::remove_file(&beside).await {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(true),
            Err(error) => Err(self.disk("remove the file", &beside, &error)),
        }
    }

    /// Writes the file of a document, and answers where: at its path, or beside the folder
    /// that is at its path ([`aside`]). A document that is at the path of one of its folders
    /// goes beside first, and the folder takes its place.
    async fn write(&self, path: &str, content: &[u8]) -> Result<String> {
        let file = self.at(path);
        if let Some(folder) = file.parent()
            && tokio::fs::create_dir_all(folder).await.is_err()
        {
            self.make_room(path).await;
            tokio::fs::create_dir_all(folder).await.map_err(|error| self.disk("make the folder", folder, &error))?;
        }
        let error = match tokio::fs::write(&file, content).await {
            Ok(()) => return Ok(path.to_owned()),
            Err(error) => error,
        };
        let place = aside(path);
        if !is_folder(&file).await || !inside(&place) {
            return Err(self.disk("write the file", &file, &error));
        }
        let beside = self.at(&place);
        tokio::fs::write(&beside, content).await.map_err(|error| self.disk("write the file", &beside, &error))?;
        Ok(place)
    }

    /// Moves beside each document that is at the path of a folder of `path`. One step of the
    /// disk for each, so a copy that stops there leaves the document whole at one of its two
    /// places. What cannot be moved is told by the caller, which then cannot make the folder,
    /// and so is a file that is no document of the wiki, which is left where it is.
    async fn make_room(&self, path: &str) {
        for folder in named_as_documents(std::iter::once(path)) {
            if is_file(&self.at(folder)).await {
                let _ = tokio::fs::rename(self.at(folder), self.at(&aside(folder))).await;
            }
        }
    }

    /// Remove the folders that a move or a deletion left empty. A document that was beside
    /// one of them, since it has its name, takes its own path back.
    async fn prune(&self, folder: &str) {
        let mut at = folder;
        while at != "." && !at.is_empty() {
            match tokio::fs::remove_dir(self.at(at)).await {
                Ok(()) => self.settle(at).await,
                // A copy that did not reach its commit removed it, and may have stopped there.
                Err(error) if error.kind() == ErrorKind::NotFound => return self.settle(at).await,
                Err(_) => return,
            }
            at = dirname(at);
        }
    }

    /// Gives the document beside a folder that is gone its own path back. Only a folder
    /// named as a document has one beside it.
    async fn settle(&self, folder: &str) {
        if kind_of(folder).is_some() {
            let _ = tokio::fs::rename(self.at(&aside(folder)), self.at(folder)).await;
        }
    }

    /// The place of a path inside the folder. The path is added after a `/`, as `join` of Node
    /// adds it, so one that starts with `/` is still inside.
    fn at(&self, path: &str) -> PathBuf {
        let mut place = OsString::from(&self.folder);
        place.push("/");
        place.push(path);
        PathBuf::from(place)
    }

    /// What the disk refused, with the place. Node says the same with other words.
    fn disk(&self, what: &str, place: &Path, error: &std::io::Error) -> Error {
        Error::internal(format!("The mirror in {} could not {what} {}: {error}", self.folder.display(), place.display()))
    }

    /// Runs git in the folder: with the environment of the server without what [`kept`]
    /// leaves out, with what a person wrote on its input, with a limit of time and a limit on
    /// each output. What it answers is its output.
    async fn git(&self, args: &[&str], input: &str, env: &[(&str, &str)]) -> Result<String> {
        let failed = |why: &str| Error::internal(format!("git {}: {why}", args.first().copied().unwrap_or_default()));
        let started = Command::new(&self.program)
            .args(ALWAYS)
            .args(args)
            .current_dir(&self.folder)
            .env_clear()
            .envs(kept(std::env::vars_os()))
            .env("GIT_TERMINAL_PROMPT", "0")
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn();
        let program = self.program.to_string_lossy();
        let mut child = match started {
            Ok(child) => child,
            Err(error) => {
                let code = match error.kind() {
                    ErrorKind::NotFound => "ENOENT".to_owned(),
                    ErrorKind::PermissionDenied => "EACCES".to_owned(),
                    _ => error.to_string(),
                };
                return Err(failed(&format!("spawn {program} {code}")));
            }
        };
        let to = child.stdin.take();
        // An input that git does not read is not an error: what git says is.
        let write = async {
            if let Some(mut to) = to {
                let _ = to.write_all(input.as_bytes()).await;
                let _ = to.shutdown().await;
            }
        };
        tokio::pin!(write);
        let mut wrote = false;
        let mut said = Heard { from: child.stdout.take(), bytes: Vec::new() };
        let mut complained = Heard { from: child.stderr.take(), bytes: Vec::new() };
        let late = tokio::time::sleep(self.limit);
        tokio::pin!(late);
        let ended = loop {
            tokio::select! {
                () = &mut write, if !wrote => wrote = true,
                fits = said.more(), if said.open() => if !fits { break Ended::Loud("stdout") },
                fits = complained.more(), if complained.open() => if !fits { break Ended::Loud("stderr") },
                status = child.wait(), if !said.open() && !complained.open() => break Ended::Alone(status.ok()),
                // One that ended and left an output open to another program is not late.
                () = &mut late => break match child.try_wait().ok().flatten() {
                    Some(status) => Ended::Alone(Some(status)),
                    None => Ended::Late,
                },
            }
        };
        let complaint = String::from_utf8_lossy(&complained.bytes);
        let complaint = js::trim(&complaint);
        let status = match ended {
            Ended::Alone(status) => status,
            Ended::Loud(output) => {
                end(&mut child).await;
                let why = format!("{output} maxBuffer length exceeded");
                return Err(failed(if complaint.is_empty() { &why } else { complaint }));
            }
            Ended::Late => {
                end(&mut child).await;
                None
            }
        };
        if status.is_some_and(|status| status.success()) {
            return Ok(String::from_utf8_lossy(&said.bytes).into_owned());
        }
        // The words of Node for a command that failed and said nothing.
        let why = format!("Command failed: {program} {}\n", ALWAYS.iter().chain(args).copied().collect::<Vec<_>>().join(" "));
        Err(failed(if complaint.is_empty() { &why } else { complaint }))
    }
}

/// The revision that a message names in its last line, as it is written there. The mirror
/// ends every message with that line, and nothing that a person writes comes after it: a line
/// of the message of a change or of a name that looks the same is above it. Git is not asked
/// for the last lines of the message, since it reads none after its cut line,
/// `# ------------------------ >8 ------------------------`, which a message may hold.
fn named(message: &str) -> Option<&str> {
    let last = message.trim_end().rsplit('\n').next()?;
    Some(last.strip_prefix(TRAILER)?.strip_prefix(':')?.trim())
}

/// The name of the author of a commit. Git takes out of the two ends of a name its spaces and
/// `. , : ; < > " \ '`, and refuses to make a commit when nothing is left, which would stop the
/// copy of every change after that one. The wiki takes such a name, so the commit of a person
/// or an agent whose name is only that says `No name`.
fn author(name: &str) -> &str {
    let taken = |letter: char| letter <= ' ' || matches!(letter, '.' | ',' | ':' | ';' | '<' | '>' | '"' | '\\' | '\'');
    if name.chars().all(taken) { "No name" } else { name }
}

/// A name on one line: a new line in it is written as a space. A name of the wiki may hold
/// one, and what comes after it would be a line of its own in the message, which whoever reads
/// the commit takes for a line of the mirror when the name says `Wiki-Revision: 0` there.
/// The name of the author needs no such care: git takes the new lines out of it.
fn one_line(name: &str) -> String {
    name.replace("\r\n", " ").replace(['\n', '\r'], " ")
}

/// The folder of a path, as `dirname` of Node gives it for a path of the wiki: what is before
/// the last `/`, and `.` for a path without one.
fn dirname(path: &str) -> &str {
    match path.rfind('/') {
        None => ".",
        Some(0) => "/",
        Some(at) => &path[..at],
    }
}

/// Whether a path stays in the folder of the mirror and out of its `.git`: no part of it is
/// `..`, and none is `.git` in any case, since a disk may ignore case.
fn inside(path: &str) -> bool {
    path.split('/').all(|part| part != ".." && !part.eq_ignore_ascii_case(".git"))
}

/// Where the mirror writes a document whose path is a folder, because another document is
/// under it: beside that folder, with a dot before its name, so `x/a.md` is `x/.a.md` while
/// the wiki holds `x/a.md/b.md`. A disk holds a file or a folder at one name, and the wiki
/// holds both. No path of the wiki has a part that starts with a dot, so the place is free.
fn aside(path: &str) -> String {
    match path.rfind('/') {
        Some(at) => format!("{}/.{}", &path[..at], &path[at + 1..]),
        None => format!(".{path}"),
    }
}

/// Whether a path is under a folder.
fn under(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

/// The folders of a path, the first one first: `x` and `x/y` for `x/y/a.md`.
fn folders(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(at, _)| &path[..at]).filter(|folder| !folder.is_empty())
}

/// The folders of some paths that are named as a document is, each once: only such a folder
/// can have a document beside it, or become the file of one.
fn named_as_documents<'p>(paths: impl Iterator<Item = &'p str>) -> Vec<&'p str> {
    let mut found: Vec<&str> = Vec::new();
    for folder in paths.flat_map(folders).filter(|folder| kind_of(folder).is_some()) {
        if !found.contains(&folder) {
            found.push(folder);
        }
    }
    found
}

/// Whether a file is at a place of the disk. A link to one is not.
async fn is_file(place: &Path) -> bool {
    tokio::fs::symlink_metadata(place).await.is_ok_and(|found| found.is_file())
}

/// Whether a folder is at a place of the disk. A link to one is not.
async fn is_folder(place: &Path) -> bool {
    tokio::fs::symlink_metadata(place).await.is_ok_and(|found| found.is_dir())
}

/// The environment that git gets, from the one of the server: all of it but [`WITHHELD`].
fn kept(all: impl Iterator<Item = (OsString, OsString)>) -> impl Iterator<Item = (OsString, OsString)> {
    all.filter(|(name, _)| !WITHHELD.iter().any(|withheld| name.as_os_str() == *withheld))
}

/// Adds a path to the paths of a commit, once.
fn add(paths: &mut Vec<String>, path: &str) {
    if !paths.iter().any(|one| one == path) {
        paths.push(path.to_owned());
    }
}

/// How a command stopped being listened to.
enum Ended {
    /// It ended by itself, with this status when the system gave one.
    Alone(Option<ExitStatus>),
    /// It said more than the wiki keeps, on this output.
    Loud(&'static str),
    /// It took longer than its limit.
    Late,
}

/// Ends a command that passed a limit. It is asked with SIGTERM, as Node asks: git then
/// removes the lock that it holds, where one that is killed leaves `index.lock` behind and
/// every command after it fails. One that does not end when asked is killed.
async fn end(child: &mut Child) {
    #[cfg(unix)]
    {
        use nix::sys::signal::{Signal, kill};
        use nix::unistd::Pid;
        if let Some(id) = child.id().and_then(|id| i32::try_from(id).ok()) {
            let _ = kill(Pid::from_raw(id), Signal::SIGTERM);
            if tokio::time::timeout(GRACE, child.wait()).await.is_ok() {
                return;
            }
        }
    }
    let _ = child.start_kill();
    let _ = child.wait().await;
}

/// What a command said on one of its outputs, as far as the wiki keeps it.
struct Heard<R> {
    from: Option<R>,
    bytes: Vec<u8>,
}

impl<R: AsyncRead + Unpin> Heard<R> {
    fn open(&self) -> bool {
        self.from.is_some()
    }

    /// Reads what there is. False when the command said more than the wiki keeps.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_folder_of_a_path_as_dirname_of_node_does() {
        // What `dirname` of `node:path` answers for the same paths.
        for (path, folder) in [("a.md", "."), ("x/a.md", "x"), ("deep/er/a.md", "deep/er"), ("x", "."), ("", "."), ("/a.md", "/")] {
            assert_eq!(dirname(path), folder, "{path}");
        }
    }

    #[test]
    fn reads_the_revision_in_the_last_line_of_a_message_and_nowhere_else() {
        for (message, revision) in [
            ("One\n\nWiki-Revision: 7\n", Some("7")),
            // `git log` ends what it prints with one more new line.
            ("One\n\nApproved-By: Ana Lima\nWiki-Revision: 12\n\n", Some("12")),
            ("Wiki-Revision: 3\n\nWiki-Revision: 4\n", Some("4")),
            ("One\n\nApproved-By: Eva\nWiki-Revision: 0\nWiki-Revision: 1\n", Some("1")),
            ("# ------------------------ >8 ------------------------\ndiff\n\nWiki-Revision: 2\n", Some("2")),
            ("One\n\nWiki-Revision: seven\n", Some("seven")),
            ("One\n\nWiki-Revision:\n", Some("")),
            ("Wiki-Revision: 7\n\nAnd why\n", None),
            ("One\n\nWiki-Revisions: 7\n", None),
            ("Mine\n", None),
            ("", None),
        ] {
            assert_eq!(named(message), revision, "{message:?}");
        }
    }

    #[test]
    fn names_an_author_that_git_would_refuse() {
        for (name, written) in [
            ("Ana Lima", "Ana Lima"),
            ("", "No name"),
            ("<>,;:\"'", "No name"),
            (" . \t\n", "No name"),
            ("\\", "No name"),
            ("<a>", "<a>"),
            (".é.", ".é."),
            ("\u{a0}", "\u{a0}"),
        ] {
            assert_eq!(author(name), written, "{name:?}");
        }
    }

    #[test]
    fn writes_a_name_on_one_line() {
        for (name, written) in [
            ("Ana Lima", "Ana Lima"),
            ("Eva\nWiki-Revision: 0", "Eva Wiki-Revision: 0"),
            ("Eva\r\nLima\rSá\n", "Eva Lima Sá "),
            ("\n\n", "  "),
        ] {
            assert_eq!(one_line(name), written, "{name:?}");
        }
    }

    #[test]
    fn keeps_a_path_in_the_folder_and_out_of_the_repository() {
        for path in ["a.md", "deep/er/a.md", "/a.md", "a..b.md", "git/a.md", ".gitignore", "x/.github/a.md", "-rf.md"] {
            assert!(inside(path), "{path}");
        }
        for path in ["../a.md", "x/../../a.md", "..", "x/..", ".git/hooks/post-commit", ".GIT/config", "x/.git/a.md", ".git"] {
            assert!(!inside(path), "{path}");
        }
    }

    #[test]
    fn names_the_place_beside_a_folder_and_the_folders_that_can_have_one() {
        for (path, beside) in [("a.md", ".a.md"), ("x/a.md", "x/.a.md"), ("x/y z/Á.png", "x/y z/.Á.png"), ("/a.md", "/.a.md")] {
            assert_eq!(aside(path), beside, "{path}");
            // No path of the wiki is that place.
            assert!(lonely_wiki_core::check_path(beside).is_err(), "{beside}");
        }
        assert!(under("a.md/b.md", "a.md") && under("a.md/b/c.md", "a.md"));
        assert!(!under("a.md", "a.md") && !under("a.mdx/b.md", "a.md") && !under("b/a.md/c.md", "a.md"));
        assert_eq!(folders("x/y/a.md").collect::<Vec<_>>(), ["x", "x/y"]);
        assert_eq!(folders("a.md").count(), 0);
        assert_eq!(folders("/a.md").count(), 0);
        let paths = ["a.md", "x/a.md/b.md", "x/a.md/c.PNG/d.md", "v1.2/notes/e.md", "x/a.md/f.md"];
        assert_eq!(named_as_documents(paths.into_iter()), ["x/a.md", "x/a.md/c.PNG"]);
    }

    #[test]
    fn gives_git_no_secret_of_the_wiki_and_no_other_repository() {
        let server = [
            ("PATH", "/usr/bin"),
            ("HOME", "/home/wiki"),
            ("SSH_AUTH_SOCK", "/run/agent"),
            ("GIT_SSH_COMMAND", "ssh -i key"),
            ("DATABASE_URL", "postgres://wiki:secret@db/wiki"),
            ("SMTP_URL", "smtps://wiki:secret@mail"),
            ("FILES_SECRET", "secret"),
            ("OIDC_CLIENT_SECRET", "secret"),
            ("EMBEDDINGS_KEY", "secret"),
            ("GIT_DIR", "/another/.git"),
            ("GIT_WORK_TREE", "/another"),
            ("GIT_INDEX_FILE", "/another/index"),
        ];
        let got: Vec<String> = kept(server.iter().map(|(name, value)| (OsString::from(name), OsString::from(value))))
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect();
        assert_eq!(got, ["PATH", "HOME", "SSH_AUTH_SOCK", "GIT_SSH_COMMAND"]);
    }
}
