//! The mirror in git: the three tests that the Node server had for it, and what those tests
//! did not ask: every command of git with its arguments, its input and its environment, in
//! order; the day of a commit; a restore, an image, a file and a path outside ASCII; a push;
//! calls that wait for each other; git that is absent, that fails, that takes too long and
//! that says too much.
//!
//! One test lives the changes of `tests/node/example.json` again, at the same moments, and
//! expects the commits that the Node server wrote for them, down to their names. Nothing
//! writes the file again.
//!
//! The last tests are of what a person writes and the mirror must not stop at: the cut line of
//! git in a message, a new line in the name of who approved, and a document under the path of
//! another. Each stopped the mirror of the Node server, and this one at first: a folder of
//! that time must go on. After them are the two things that still stop it.
//!
//! The folder of a mirror is in the folder of temporary files of the system, and never under
//! `target`: that one is inside a checkout, and a command of git that finds no repository
//! where it runs looks for one above. No test runs git in a folder that has a repository
//! above it.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kit::Kit;
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::example;
use lonely_wiki_server::mirror::{self, Mirror};
use lonely_wiki_server::principals::{self, Principal, Role};
use lonely_wiki_server::store::Files;
use lonely_wiki_server::stories::Stories;
use lonely_wiki_server::wiki::{EditInput, Submit, Wiki, everything};
use serde_json::{Value, json};

const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
/// What every command of the mirror starts with.
const ALWAYS: &str = "-c core.quotePath=false -c commit.gpgSign=false -c core.autocrlf=false -c core.ignoreCase=false";

static MADE: AtomicU32 = AtomicU32::new(0);

/// A folder of its own for one test, in the folder of temporary files of the system:
/// `mkdtempSync(join(tmpdir(), "lw-mirror-"))`. It is removed at the end.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        // A variable that sends git to another repository would send the mirror there too.
        for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR", "GIT_NAMESPACE"] {
            assert!(
                std::env::var_os(name).is_none(),
                "{name} is set: these tests run git, and would run it in the repository that it names"
            );
        }
        let nanoseconds = std::time::UNIX_EPOCH.elapsed().unwrap().subsec_nanos();
        let name = format!("lw-mirror-{}-{}-{nanoseconds}", std::process::id(), MADE.fetch_add(1, Ordering::SeqCst));
        let folder = std::env::temp_dir().canonicalize().unwrap().join(name);
        for above in folder.ancestors() {
            assert!(
                !above.join(".git").exists(),
                "{} is inside a repository of git: these tests run git only outside one",
                folder.display()
            );
        }
        let mut builder = std::fs::DirBuilder::new();
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&folder).unwrap();
        Self(folder)
    }

    /// The folder of the mirror, which the mirror makes.
    fn wiki(&self) -> PathBuf {
        self.0.join("wiki")
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// A program for `/bin/sh` in this folder.
    fn program(&self, name: &str, script: &str) -> PathBuf {
        let file = self.at(name);
        // Written beside its place and moved there: a program that is started while its file
        // is still open for writing is "busy".
        let partial = self.at(&format!("{name}.partial"));
        std::fs::write(&partial, script).unwrap();
        std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::rename(&partial, &file).unwrap();
        file
    }

    /// A program that writes down what it was asked, gives the same to git, and writes down
    /// how git ended.
    fn recorder(&self) -> PathBuf {
        let script = format!(
            "#!/bin/sh\nlog='{log}'\ninput=$(/usr/bin/mktemp '{folder}/input.XXXXXX') || exit 97\n/bin/cat > \"$input\"\n{{\n  printf 'start\\n'\n  for one in \"$@\"; do printf 'arg %s\\n' \"$one\"; done\n  printf 'prompt %s\\n' \"$GIT_TERMINAL_PROMPT\"\n  printf 'author %s <%s> %s\\n' \"$GIT_AUTHOR_NAME\" \"$GIT_AUTHOR_EMAIL\" \"$GIT_AUTHOR_DATE\"\n  printf 'committer %s <%s> %s\\n' \"$GIT_COMMITTER_NAME\" \"$GIT_COMMITTER_EMAIL\" \"$GIT_COMMITTER_DATE\"\n  printf 'path %s\\n' \"${{PATH:+inherited}}\"\n  printf 'input '; /usr/bin/tr '\\0\\n' '|;' < \"$input\"; printf '\\n'\n}} >> \"$log\"\n'{git}' \"$@\" < \"$input\"\ncode=$?\n/bin/rm -f \"$input\"\nprintf 'end %s\\n' \"$code\" >> \"$log\"\nexit $code\n",
            log = self.at("git.log").display(),
            folder = self.0.display(),
            git = real_git().display(),
        );
        self.program("recorder", &script)
    }

    /// What the recorder wrote down: one command for each `start`.
    fn recorded(&self) -> Vec<Recorded> {
        let log = std::fs::read_to_string(self.at("git.log")).unwrap_or_default();
        let mut found: Vec<Recorded> = Vec::new();
        for line in log.lines() {
            let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
            if what == "start" {
                found.push(Recorded::default());
                continue;
            }
            let last = found.last_mut().unwrap();
            match what {
                "arg" => last.args.push(rest.to_owned()),
                "prompt" => last.prompt = rest.to_owned(),
                "author" => last.author = rest.to_owned(),
                "committer" => last.committer = rest.to_owned(),
                "path" => last.path = rest.to_owned(),
                "input" => last.input = rest.to_owned(),
                "end" => last.code = rest.to_owned(),
                _ => {}
            }
        }
        found
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One command that the recorder was asked.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Recorded {
    args: Vec<String>,
    prompt: String,
    author: String,
    committer: String,
    /// `inherited` when the command got the `PATH` of the server.
    path: String,
    /// What it got on its input, with `|` for a NUL and `;` for a new line.
    input: String,
    code: String,
}

impl Recorded {
    /// The arguments after the ones that every command starts with.
    fn asked(&self) -> String {
        let all = self.args.join(" ");
        all.strip_prefix(ALWAYS).map_or_else(|| format!("WITHOUT ITS START: {all}"), |rest| rest.trim_start().to_owned())
    }
}

/// The git of this machine, by its whole path.
fn real_git() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap();
    std::env::split_paths(&path).map(|folder| folder.join("git")).find(|file| file.is_file()).expect("git is installed")
}

/// Runs git for the test itself, in a folder that the test made, and never above it.
fn git(folder: &Path, args: &[&str]) -> String {
    let above = folder.parent().unwrap();
    let ran = Command::new("git")
        .args(args)
        .current_dir(folder)
        .env("GIT_CEILING_DIRECTORIES", above)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .unwrap();
    assert!(ran.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&ran.stderr));
    String::from_utf8(ran.stdout).unwrap().trim().to_owned()
}

/// The same, with what git said as it said it.
fn git_whole(folder: &Path, args: &[&str]) -> String {
    let ran = Command::new("git")
        .args(args)
        .current_dir(folder)
        .env("GIT_CEILING_DIRECTORIES", folder.parent().unwrap())
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .unwrap();
    assert!(ran.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&ran.stderr));
    String::from_utf8(ran.stdout).unwrap()
}

/// Every file of the folder outside `.git`, in order.
fn files(folder: &Path) -> Vec<String> {
    fn walk(at: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().is_some_and(|name| name == ".git") {
                continue;
            }
            if path.is_dir() { walk(&path, found) } else { found.push(path) }
        }
    }
    let mut found = Vec::new();
    walk(folder, &mut found);
    let mut names: Vec<String> = found.iter().map(|file| file.strip_prefix(folder).unwrap().to_str().unwrap().to_owned()).collect();
    names.sort_unstable();
    names
}

/// What every test starts from: a wiki, its owner Ana Lima and the agent claude.
async fn filled() -> (Kit, Wiki, Principal, Principal) {
    let kit = Kit::new().await;
    let wiki =
        Wiki::new(kit.db().clone(), Arc::new(Stories::new(None, kit.state.config().data.join("stories"))), Arc::new(Files::new(None)));
    let (owner, _) = kit.create("Ana Lima", principals::Kind::Person, Role::Owner, None).await;
    let (agent, _) = kit.create("claude", principals::Kind::Agent, Role::Proposer, None).await;
    (kit, wiki, owner, agent)
}

async fn publish(wiki: &Wiki, owner: &Principal, message: &str, edits: Vec<EditInput>) -> i32 {
    wiki.submit(owner, Submit { message: message.to_owned(), publish: true, edits }, &everything).await.unwrap().id
}

async fn propose(wiki: &Wiki, agent: &Principal, message: &str, edits: Vec<EditInput>) -> i32 {
    wiki.submit(agent, Submit { message: message.to_owned(), publish: false, edits }, &everything).await.unwrap().id
}

fn write(path: &str, content: &str) -> EditInput {
    EditInput::write(path, content, None)
}

/// The current revision of a document.
async fn at(wiki: &Wiki, path: &str) -> Option<i32> {
    Some(i32::try_from(wiki.read(path).await.unwrap()["revision"].as_i64().unwrap()).unwrap())
}

// ---------------------------------------------------------------------------------------------
// describe("the mirror in git")

#[tokio::test]
async fn makes_one_commit_for_each_change_with_its_author_its_day_and_its_files() {
    let (_kit, wiki, owner, agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    publish(&wiki, &owner, "First line\n\nAnd why", vec![write("deep/er/a.md", "a"), write("p.png", PIXEL)]).await;
    let proposal = propose(&wiki, &agent, "Add b", vec![write("b é.md", "b")]).await;
    let mirror = Mirror::new(wiki.clone(), &folder, false);
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(files(&folder), ["deep/er/a.md", "p.png"]);
    assert_eq!(STANDARD.encode(std::fs::read(folder.join("p.png")).unwrap()), PIXEL);
    wiki.approve(&owner, proposal, "", &everything).await.unwrap();
    mirror.sync().await;
    assert_eq!(git(&folder, &["log", "--format=%an|%s"]).lines().collect::<Vec<_>>(), ["claude|Add b", "Ana Lima|First line"]);
    assert!(git(&folder, &["log", "-1", "--format=%b"]).contains("Approved-By: Ana Lima"));
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
    mirror.sync().await;
    assert_eq!(git(&folder, &["rev-list", "--count", "HEAD"]), "2");
}

#[tokio::test]
async fn follows_a_move_a_swap_a_new_spelling_and_a_deletion_from_a_folder_that_starts_late() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    publish(&wiki, &owner, "Fill", vec![write("x/a.md", "a"), write("b.md", "b"), write("c.md", "c")]).await;
    let swap = vec![EditInput::moves("b.md", "c.md", at(&wiki, "b.md").await), EditInput::moves("c.md", "b.md", at(&wiki, "c.md").await)];
    publish(&wiki, &owner, "Swap", swap).await;
    let mirror = Mirror::new(wiki.clone(), &folder, false);
    mirror.sync().await;
    assert_eq!(std::fs::read_to_string(folder.join("c.md")).unwrap(), "b");
    publish(&wiki, &owner, "Move", vec![EditInput::moves("x/a.md", "A.md", at(&wiki, "x/a.md").await)]).await;
    publish(&wiki, &owner, "Spell", vec![EditInput::moves("A.md", "a.md", at(&wiki, "A.md").await)]).await;
    publish(&wiki, &owner, "Delete", vec![EditInput::delete("b.md", at(&wiki, "b.md").await)]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(files(&folder), ["a.md", "c.md"]);
    assert!(!folder.join("x").exists());
    assert_eq!(git(&folder, &["ls-files"]).lines().collect::<Vec<_>>(), ["a.md", "c.md"]);
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn leaves_a_repository_with_other_commits_alone() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    publish(&wiki, &owner, "Fill", vec![write("a.md", "a")]).await;
    git(&scratch.0, &["init", "--quiet", folder.to_str().unwrap()]);
    git(
        &folder,
        &[
            "-c",
            "user.name=x",
            "-c",
            "user.email=x@localhost",
            "-c",
            "commit.gpgSign=false",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "Mine",
        ],
    );
    let mirror = Mirror::new(wiki.clone(), &folder, false);
    mirror.sync().await;
    assert!(mirror.problem().contains("other commits"), "{}", mirror.problem());
    assert_eq!(
        mirror.problem(),
        format!("{} is a git repository with other commits. Give the mirror a folder of its own.", folder.display())
    );
    assert_eq!(files(&folder), Vec::<String>::new());
    assert_eq!(git(&folder, &["log", "--format=%s"]), "Mine");
}

// ---------------------------------------------------------------------------------------------
// The commands, as the mirror writes them.

/// The moment of the first revision of each change, as the wiki writes it, by the number of
/// the change.
async fn moments(wiki: &Wiki) -> Vec<(i64, String)> {
    let mut found: Vec<(i64, String)> = Vec::new();
    for row in wiki.revisions_after(0).await.unwrap() {
        let change = row["change"].as_i64().unwrap();
        if found.iter().all(|(one, _)| *one != change) {
            found.push((change, row["created_at"].as_str().unwrap().to_owned()));
        }
    }
    found
}

#[tokio::test]
async fn runs_git_with_these_arguments_this_input_and_this_environment_in_this_order() {
    let (_kit, wiki, owner, agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    let mirror = Mirror::new(wiki.clone(), &folder, false).with_program(scratch.recorder());

    publish(&wiki, &owner, "First line\n\nAnd why", vec![write("deep/er/a.md", "a"), write("p.png", PIXEL)]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    let days = moments(&wiki).await;
    let first = scratch.recorded();
    let asked: Vec<String> = first.iter().map(Recorded::asked).collect();
    assert_eq!(
        asked,
        [
            "init --quiet --initial-branch=main",
            "rev-parse --verify --quiet HEAD",
            "add --force --pathspec-from-file=- --pathspec-file-nul",
            "commit --quiet --allow-empty --no-verify --cleanup=verbatim --file=-",
        ]
    );
    // No commit yet: `rev-parse` fails, and the copy starts at the first revision.
    assert_eq!(first.iter().map(|one| one.code.as_str()).collect::<Vec<_>>(), ["0", "1", "0", "0"]);
    assert_eq!(
        first.iter().map(|one| one.input.as_str()).collect::<Vec<_>>(),
        ["", "", ":(literal)deep/er/a.md|:(literal)p.png", "First line;;And why;;Wiki-Revision: 2;"]
    );
    // Git never asks a person for anything, gets the environment of the server, and only a
    // commit says who and when.
    assert!(first.iter().all(|one| one.prompt == "0" && one.path == "inherited"));
    assert!(first[..3].iter().all(|one| one.author == " <> " && one.committer == " <> "));
    assert_eq!(first[3].author, format!("Ana Lima <wiki@localhost> {}", days[0].1));
    assert_eq!(first[3].committer, format!("lonely-wiki <wiki@localhost> {}", days[0].1));

    // A proposal of an agent that a person approves: a move, a deletion and a new document.
    let edits = vec![
        EditInput::moves("deep/er/a.md", "b é.md", at(&wiki, "deep/er/a.md").await),
        EditInput::delete("p.png", at(&wiki, "p.png").await),
        write("-c.md", "c"),
    ];
    let proposal = propose(&wiki, &agent, "Move, delete and add", edits).await;
    wiki.approve(&owner, proposal, "", &everything).await.unwrap();
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    let days = moments(&wiki).await;
    let second = scratch.recorded().split_off(first.len());
    let asked: Vec<String> = second.iter().map(Recorded::asked).collect();
    assert_eq!(
        asked,
        [
            "rev-parse --verify --quiet HEAD",
            "log -1 --grep=^Wiki-Revision:  --format=%B",
            "rm --cached --quiet --ignore-unmatch --pathspec-from-file=- --pathspec-file-nul",
            "add --force --pathspec-from-file=- --pathspec-file-nul",
            "commit --quiet --allow-empty --no-verify --cleanup=verbatim --file=-",
        ]
    );
    assert_eq!(
        second.iter().map(|one| one.input.as_str()).collect::<Vec<_>>(),
        [
            "",
            "",
            ":(literal)deep/er/a.md|:(literal)p.png",
            ":(literal)b é.md|:(literal)-c.md",
            "Move, delete and add;;Approved-By: Ana Lima;Wiki-Revision: 5;"
        ]
    );
    assert!(second.iter().all(|one| one.code == "0" && one.prompt == "0"));
    assert_eq!(second[4].author, format!("claude <wiki@localhost> {}", days[1].1));
    assert_eq!(second[4].committer, format!("lonely-wiki <wiki@localhost> {}", days[1].1));

    // Nothing new: the mirror reads where it is, and writes nothing.
    mirror.sync().await;
    let third = scratch.recorded().split_off(first.len() + second.len());
    assert_eq!(third.iter().map(Recorded::asked).collect::<Vec<_>>(), [asked[0].as_str(), asked[1].as_str()]);

    // What git kept: the author, the committer, the day of the change in both dates, and the
    // message with its last lines.
    let log = git(&folder, &["log", "--reverse", "--format=%an <%ae> %aI|%cn <%ce> %cI|%B%x00"]);
    // Git writes UTC as `Z` or as `+00:00`, by its version.
    let log = log.replace("+00:00", "Z");
    let commits: Vec<&str> = log.split('\0').map(str::trim).filter(|one| !one.is_empty()).collect();
    let day = |at: usize| format!("{}Z", &days[at].1[..19]);
    assert_eq!(
        commits,
        [
            format!("Ana Lima <wiki@localhost> {0}|lonely-wiki <wiki@localhost> {0}|First line\n\nAnd why\n\nWiki-Revision: 2", day(0)),
            format!(
                "claude <wiki@localhost> {0}|lonely-wiki <wiki@localhost> {0}|Move, delete and add\n\nApproved-By: Ana Lima\nWiki-Revision: 5",
                day(1)
            ),
        ]
    );
    assert_eq!(files(&folder), ["-c.md", "b é.md"]);
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn writes_a_restore_an_image_a_file_and_a_path_outside_ascii_as_the_wiki_holds_them() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    let table = STANDARD.encode("bank;fee\nAcquirer Norte;0,8\n");
    let pdf = STANDARD.encode(b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n\xff\x00\xfe");
    let fill = vec![
        write("ação/Über café ☕.md", "# Ação\n\nline one\r\nline two\n"),
        write("pictures/dot.png", PIXEL),
        write("rules/fees.csv", &table),
        write("rules/Fees 2026.pdf", &pdf),
        write("-rf.md", "a path that starts as an option"),
        write("empty.md", ""),
    ];
    publish(&wiki, &owner, "Fill", fill).await;
    let first = at(&wiki, "ação/Über café ☕.md").await;
    publish(&wiki, &owner, "--amend", vec![EditInput::write("ação/Über café ☕.md", "another text", first)]).await;
    let mirror = Mirror::new(wiki.clone(), &folder, false);
    mirror.sync().await;
    wiki.restore(&owner, first.unwrap(), &everything).await.unwrap();
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");

    // Every live document is a file with the same bytes, and the folder holds nothing else.
    let contents = wiki.contents().await.unwrap();
    let mut paths: Vec<&str> = contents.iter().map(|document| document.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(files(&folder), paths);
    for document in &contents {
        let bytes = lonely_wiki_server::files::content_of(Some(document.kind), &document.content);
        assert_eq!(std::fs::read(folder.join(&document.path)).unwrap(), bytes, "{}", document.path);
    }
    assert_eq!(std::fs::read(folder.join("rules/Fees 2026.pdf")).unwrap(), b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n\xff\x00\xfe");
    assert_eq!(std::fs::read(folder.join("ação/Über café ☕.md")).unwrap(), b"# A\xc3\xa7\xc3\xa3o\n\nline one\r\nline two\n");
    // Git holds the same paths, written as they are, and nothing waits to be committed.
    let mut held: Vec<String> = git(&folder, &["-c", "core.quotePath=false", "ls-files"]).lines().map(str::to_owned).collect();
    held.sort_unstable();
    assert_eq!(held, paths);
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
    assert_eq!(
        git(&folder, &["log", "--format=%s"]).lines().collect::<Vec<_>>(),
        [format!("Restore revision {}", first.unwrap()).as_str(), "--amend", "Fill"]
    );
    // The page of the second commit is the other text, and the restore brought the first back.
    assert_eq!(git(&folder, &["-c", "core.quotePath=false", "show", "HEAD~1:ação/Über café ☕.md"]), "another text");
}

#[tokio::test]
async fn sends_each_commit_to_the_remote_when_asked_and_only_when_there_is_one() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let (folder, remote) = (scratch.wiki(), scratch.at("remote.git"));
    git(&scratch.0, &["init", "--quiet", "--bare", "--initial-branch=main", remote.to_str().unwrap()]);
    git(&scratch.0, &["init", "--quiet", "--initial-branch=main", folder.to_str().unwrap()]);
    git(&folder, &["remote", "add", "origin", remote.to_str().unwrap()]);
    let mirror = Mirror::new(wiki.clone(), &folder, true).with_program(scratch.recorder());
    publish(&wiki, &owner, "One", vec![write("a.md", "a")]).await;
    publish(&wiki, &owner, "Two", vec![write("b.md", "b")]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    let first: Vec<String> = scratch.recorded().iter().map(|one| one.args[8].clone()).collect();
    // The folder is a repository already, so it is not made again. One push for the two commits.
    assert_eq!(first, ["rev-parse", "add", "commit", "add", "commit", "push"]);
    assert_eq!(scratch.recorded().last().unwrap().asked(), "push --quiet origin HEAD");
    assert_eq!(git(&remote, &["log", "--format=%H %s", "main"]), git(&folder, &["log", "--format=%H %s"]));
    assert_eq!(git(&remote, &["rev-list", "--count", "main"]), "2");
    mirror.sync().await;
    let second: Vec<String> = scratch.recorded().split_off(first.len()).iter().map(|one| one.args[8].clone()).collect();
    assert_eq!(second, ["rev-parse", "log"]);
}

#[tokio::test]
async fn keeps_the_commits_when_the_push_fails_and_says_so_until_the_next_copy() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    let mirror = Mirror::new(wiki.clone(), &folder, true);
    publish(&wiki, &owner, "One", vec![write("a.md", "a")]).await;
    mirror.sync().await;
    // The folder has no remote: what git says is the problem.
    assert!(mirror.problem().starts_with("git push: fatal: 'origin' does not appear to be a git repository"), "{}", mirror.problem());
    assert_eq!(git(&folder, &["rev-list", "--count", "HEAD"]), "1");
    // With nothing new to copy there is nothing to push, and no problem.
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
}

#[tokio::test]
async fn lets_calls_wait_for_each_other() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    let mirror = Arc::new(Mirror::new(wiki.clone(), &folder, false).with_program(scratch.recorder()));
    let mut calls = Vec::new();
    for at in 0..6 {
        publish(&wiki, &owner, &format!("Change {at}"), vec![write(&format!("{at}.md"), "x")]).await;
        let mirror = Arc::clone(&mirror);
        calls.push(tokio::spawn(async move { mirror.sync().await }));
    }
    for call in calls {
        call.await.unwrap();
    }
    assert_eq!(mirror.problem(), "");
    assert_eq!(git(&folder, &["rev-list", "--count", "HEAD"]), "6");
    assert_eq!(
        git(&folder, &["log", "--reverse", "--format=%s"]).lines().collect::<Vec<_>>(),
        ["Change 0", "Change 1", "Change 2", "Change 3", "Change 4", "Change 5"]
    );
    // A command starts only after the one before it ended: the lines of the log never cross.
    let log = std::fs::read_to_string(scratch.at("git.log")).unwrap();
    let marks: Vec<&str> = log.lines().filter(|line| *line == "start" || line.starts_with("end ")).map(|line| &line[..3]).collect();
    assert!(marks.len() >= 2 * (1 + 6 * 3));
    assert!(marks.chunks(2).all(|pair| pair == ["sta", "end"]), "{marks:?}");
    // Six calls, six times the question of where the folder is.
    assert_eq!(scratch.recorded().iter().filter(|one| one.args[8] == "rev-parse").count(), 6);
}

#[tokio::test]
async fn starts_one_copy_for_a_burst_of_publications() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    let mirror = Arc::new(Mirror::new(wiki.clone(), &folder, false).with_program(scratch.recorder()));
    for at in 0..6 {
        publish(&wiki, &owner, &format!("Change {at}"), vec![write(&format!("{at}.md"), "x")]).await;
    }
    for _ in 0..6 {
        mirror.follow();
    }
    // One task holds the mirror beside this test: the five other calls started nothing.
    assert_eq!(Arc::strong_count(&mirror), 2);
    // The copy that was asked takes its turn, and this call waits for it.
    tokio::task::yield_now().await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(
        git(&folder, &["log", "--reverse", "--format=%s"]).lines().collect::<Vec<_>>(),
        ["Change 0", "Change 1", "Change 2", "Change 3", "Change 4", "Change 5"]
    );
    let asked_where = || scratch.recorded().iter().filter(|one| one.args[8] == "rev-parse").count();
    // The copy of the six publications, and the one of this test.
    assert_eq!(asked_where(), 2);
    // A publication after the copy took its turn asks for another.
    publish(&wiki, &owner, "Change 6", vec![write("6.md", "x")]).await;
    mirror.follow();
    tokio::task::yield_now().await;
    mirror.sync().await;
    assert_eq!(git(&folder, &["rev-list", "--count", "HEAD"]), "7");
    assert_eq!(asked_where(), 4);
}

#[tokio::test]
async fn says_why_when_git_is_absent_and_copies_at_the_next_call() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    let program = scratch.at("git-that-comes-later");
    let mirror = Mirror::new(wiki.clone(), &folder, false).with_program(&program);
    publish(&wiki, &owner, "One", vec![write("a.md", "a")]).await;
    mirror.sync().await;
    // The words of Node for a program that does not exist.
    assert_eq!(mirror.problem(), format!("git init: spawn {} ENOENT", program.display()));
    assert_eq!(files(&folder), Vec::<String>::new());
    scratch.program("git-that-comes-later", &format!("#!/bin/sh\nexec '{}' \"$@\"\n", real_git().display()));
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(files(&folder), ["a.md"]);
    assert_eq!(git(&folder, &["log", "--format=%s"]), "One");
}

#[tokio::test]
async fn says_what_git_says_when_a_command_fails() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    // A `.git` that is no repository. `Scratch::new` saw that no folder above has one either.
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    publish(&wiki, &owner, "One", vec![write("a.md", "a")]).await;
    let mirror = Mirror::new(wiki.clone(), &folder, false);
    mirror.sync().await;
    assert!(mirror.problem().starts_with("git add: fatal: not a git repository"), "{}", mirror.problem());
    // A command that fails and says nothing: the words of Node, with the whole command.
    let silent = scratch.program("silent", "#!/bin/sh\nexit 3\n");
    let mirror = Mirror::new(wiki.clone(), scratch.at("another"), false).with_program(&silent);
    mirror.sync().await;
    assert_eq!(mirror.problem(), format!("git init: Command failed: {} {ALWAYS} init --quiet --initial-branch=main\n", silent.display()));
    // What it says is trimmed.
    let loud = scratch.program("complains", "#!/bin/sh\nprintf '\\n  fatal: no \\n\\n' >&2\nexit 3\n");
    let mirror = Mirror::new(wiki.clone(), scratch.at("a third"), false).with_program(&loud);
    mirror.sync().await;
    assert_eq!(mirror.problem(), "git init: fatal: no");
}

#[tokio::test]
async fn asks_a_command_that_takes_too_long_to_end_as_node_does() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    publish(&wiki, &owner, "One", vec![write("a.md", "a")]).await;
    // A system may take a while to start a program that it never saw, longer than the limit
    // of this test. So each program is started once before, and ends at once when asked so.
    let warm = |program: &Path| assert!(Command::new(program).arg("warm").status().unwrap().success());
    let limit = Duration::from_millis(1500);
    // SIGTERM can be caught, and a kill cannot: the file says which of the two came.
    let asked = scratch.at("asked-to-end");
    let script = format!(
        "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\ntrap '/usr/bin/touch \"{}\"; exit 143' TERM\nwhile :; do /bin/sleep 0.05; done\n",
        asked.display()
    );
    let slow = scratch.program("slow", &script);
    warm(&slow);
    let mirror = Mirror::new(wiki.clone(), scratch.wiki(), false).with_program(&slow).with_limit(limit);
    let started = Instant::now();
    mirror.sync().await;
    assert_eq!(mirror.problem(), format!("git init: Command failed: {} {ALWAYS} init --quiet --initial-branch=main\n", slow.display()));
    assert!(asked.exists(), "the command was asked to end with SIGTERM");
    assert!(started.elapsed() >= limit && started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());

    // One that does not end when asked is ended, so the calls behind it do not wait for ever.
    let deaf = scratch.program("deaf", "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\ntrap '' TERM\nwhile :; do /bin/sleep 0.05; done\n");
    warm(&deaf);
    let mirror = Mirror::new(wiki.clone(), scratch.at("another"), false).with_program(&deaf).with_limit(limit);
    let started = Instant::now();
    mirror.sync().await;
    assert_eq!(mirror.problem(), format!("git init: Command failed: {} {ALWAYS} init --quiet --initial-branch=main\n", deaf.display()));
    assert!(started.elapsed() > Duration::from_secs(6) && started.elapsed() < Duration::from_secs(15), "{:?}", started.elapsed());
}

#[tokio::test]
async fn leaves_no_lock_behind_when_git_takes_too_long() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    publish(&wiki, &owner, "One", vec![write("a.md", "a")]).await;
    // The real git, which waits for ever for the paths of `git add` while the file `hang`
    // exists: its input is a pipe that nobody writes to. By then it holds `index.lock`.
    let (hang, pipe) = (scratch.at("hang"), scratch.at("pipe"));
    assert!(Command::new("/usr/bin/mkfifo").arg(&pipe).status().unwrap().success());
    std::fs::write(&hang, "").unwrap();
    let script = format!(
        "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\nif [ \"$9\" = add ] && [ -e '{hang}' ]; then exec '{git}' \"$@\" <> '{pipe}'; fi\nexec '{git}' \"$@\"\n",
        hang = hang.display(),
        pipe = pipe.display(),
        git = real_git().display(),
    );
    let program = scratch.program("git-that-waits", &script);
    assert!(Command::new(&program).arg("warm").status().unwrap().success());
    let mirror = Mirror::new(wiki.clone(), &folder, false).with_program(&program).with_limit(Duration::from_millis(1500));
    mirror.sync().await;
    assert_eq!(
        mirror.problem(),
        format!("git add: Command failed: {} {ALWAYS} add --force --pathspec-from-file=- --pathspec-file-nul\n", program.display())
    );
    // Asked to end with SIGTERM, git removed its lock. A git that is killed leaves it, and
    // every `git add` after it fails.
    assert!(!folder.join(".git/index.lock").exists());
    std::fs::remove_file(&hang).unwrap();
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(git(&folder, &["log", "--format=%s"]), "One");
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn refuses_a_command_that_says_more_than_64_mib() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    publish(&wiki, &owner, "One", vec![write("a.md", "a")]).await;
    let loud = scratch.program("loud", "#!/bin/sh\n/usr/bin/yes | /usr/bin/head -c 68000000\n/bin/sleep 30\n");
    let mirror = Mirror::new(wiki.clone(), scratch.wiki(), false).with_program(&loud);
    let started = Instant::now();
    mirror.sync().await;
    assert_eq!(mirror.problem(), "git init: stdout maxBuffer length exceeded");
    assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());
    // Exactly the limit is not past it.
    let full = scratch.program("full", "#!/bin/sh\n/usr/bin/yes | /usr/bin/head -c 67108864\nexit 3\n");
    let mirror = Mirror::new(wiki.clone(), scratch.at("another"), false).with_program(&full);
    mirror.sync().await;
    assert_eq!(mirror.problem(), format!("git init: Command failed: {} {ALWAYS} init --quiet --initial-branch=main\n", full.display()));
}

// ---------------------------------------------------------------------------------------------
// The commits that the Node server wrote, for the same changes at the same moments.

/// Every commit of the folder, the first one first, and every file that git holds in the last
/// one, as `tests/node/example.json` holds them.
fn history(folder: &Path) -> Value {
    let log = git_whole(folder, &["log", "--reverse", "--format=%H%x01%T%x01%an <%ae>%x01%at%x01%cn <%ce>%x01%ct%x01%B%x00"]);
    let commits: Vec<Value> = log
        .split('\0')
        .map(|one| one.strip_prefix('\n').unwrap_or(one))
        .filter(|one| !one.is_empty())
        .map(|one| {
            let parts: Vec<&str> = one.split('\u{1}').collect();
            json!({
                "commit": parts[0], "tree": parts[1], "author": parts[2], "authored": parts[3].parse::<i64>().unwrap(),
                "committer": parts[4], "committed": parts[5].parse::<i64>().unwrap(), "message": parts[6],
            })
        })
        .collect();
    let files: Vec<String> = git(folder, &["-c", "core.quotePath=false", "ls-tree", "-r", "HEAD"]).lines().map(str::to_owned).collect();
    json!({ "commits": commits, "files": files })
}

/// A history without the names that git gives, for a git that does not name with SHA-1.
fn unnamed(mut history: Value) -> Value {
    for commit in history["commits"].as_array_mut().unwrap() {
        commit["commit"] = Value::Null;
        commit["tree"] = Value::Null;
    }
    for file in history["files"].as_array_mut().unwrap() {
        *file = json!(file.as_str().unwrap().split_once('\t').unwrap().1);
    }
    history
}

#[tokio::test]
async fn writes_the_commits_that_the_node_server_writes_for_the_same_changes() {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/node/example.json");
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let kit = Kit::new().await;
    let token = kit.owner_token().await;
    let owner = kit.principals().by_token(&token).await.unwrap().unwrap();
    let wiki =
        Wiki::new(kit.db().clone(), Arc::new(Stories::new(None, kit.state.config().data.join("stories"))), Arc::new(Files::new(None)));
    example::fill(&wiki, kit.principals()).await.unwrap();
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    let mirror = Mirror::new(wiki.clone(), &folder, false);
    // The clock of the revisions, fixed after each step as the Node code fixed it.
    let clock = fixture["clock"].as_str().unwrap();
    let mut histories = Vec::new();
    for step in std::iter::once(&Value::Null).chain(fixture["steps"].as_array().unwrap()) {
        assert!(step.is_null() || step["as"] == "owner", "the steps are those of the owner");
        match step["does"].as_str() {
            Some("approve") => {
                wiki.approve(&owner, i32::try_from(step["change"].as_i64().unwrap()).unwrap(), "", &everything).await.unwrap()
            }
            Some("publish") => {
                let mut edits = Vec::new();
                for edit in step["edits"].as_array().unwrap() {
                    let mut edit = edit.clone();
                    if let Some(base) = edit["base"].as_str() {
                        edit["base_revision"] = wiki.read(base).await.unwrap()["revision"].clone();
                    }
                    edit.as_object_mut().unwrap().remove("base");
                    edits.push(serde_json::from_value::<EditInput>(edit).unwrap());
                }
                publish(&wiki, &owner, step["message"].as_str().unwrap(), edits).await;
            }
            // The first version of the document: the one that the example wrote.
            Some("restore") => {
                let document = i32::try_from(wiki.read(step["path"].as_str().unwrap()).await.unwrap()["id"].as_i64().unwrap()).unwrap();
                let first = wiki.history(document).await.unwrap().last().unwrap()["id"].as_i64().unwrap();
                wiki.restore(&owner, i32::try_from(first).unwrap(), &everything).await.unwrap();
            }
            _ => assert!(step.is_null(), "a step that this test does not know: {step}"),
        }
        kit.db().execute(clock, &[]).await.unwrap();
        mirror.sync().await;
        assert_eq!(mirror.problem(), "");
        histories.push(history(&folder));
    }
    let expected = fixture["histories"].as_array().unwrap();
    assert_eq!(histories.len(), expected.len());
    // The names of the commits and of the trees are the same when git names with SHA-1, as
    // the git of the fixture did.
    let sha1 = git(&folder, &["rev-parse", "--show-object-format"]) == "sha1";
    for (at, (found, expected)) in histories.into_iter().zip(expected).enumerate() {
        if sha1 {
            assert_eq!(&found, expected, "after step {at}");
        } else {
            assert_eq!(unnamed(found), unnamed(expected.clone()), "after step {at}");
        }
    }
    // And the wiki holds the same rows.
    for (name, sql) in fixture["queries"].as_object().unwrap() {
        assert_eq!(Value::Array(kit.db().json(sql.as_str().unwrap(), &[]).await.unwrap()), fixture["rows"][name], "{name}");
    }
}

// ---------------------------------------------------------------------------------------------
// The mirror of a server: there is one when `WIKI_MIRROR` names a folder, and a change that
// is published calls it.

#[tokio::test]
async fn copies_what_a_server_publishes_and_keeps_its_problem_for_the_upkeep() {
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    let kit = Kit::with(|config| config.mirror = Some(folder.clone())).await;
    let owner = kit.owner_token().await;
    assert_eq!(mirror::problem(&kit.state), "");
    let sent = kit.bearer(&owner, "/api/changes", Some(json!({ "message": "Through the address", "publish": true, "edits": [{ "action": "write", "path": "Home.md", "content": "# Home\n" }] }))).await;
    assert_eq!(sent.status, 200, "{}", sent.text());
    // The copy runs beside the request, as `void mirror?.sync()`.
    let until = Instant::now() + Duration::from_secs(30);
    while !(folder.join("Home.md").exists() && folder.join(".git/refs/heads/main").exists()) {
        assert!(Instant::now() < until, "the mirror did not copy: {}", mirror::problem(&kit.state));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // A call that waits behind the one of the request ends after it.
    mirror::of(&kit.state).unwrap().sync().await;
    assert_eq!(git(&folder, &["log", "--format=%an|%s"]), "owner|Through the address");
    assert_eq!(mirror::problem(&kit.state), "");
    assert_eq!(kit.bearer(&owner, "/api/upkeep", None).await.json()["mirror"], json!(""));

    // Without `WIKI_MIRROR`, and with an empty one, there is no mirror and no problem.
    let kit = Kit::new().await;
    assert!(mirror::of(&kit.state).is_none());
    assert_eq!(mirror::problem(&kit.state), "");
    assert_eq!(kit.bearer(&kit.owner_token().await, "/api/upkeep", None).await.json()["mirror"], json!(""));
    mirror::sync(&kit.state);
    let kit = Kit::with(|config| config.mirror = Some(PathBuf::new())).await;
    assert!(mirror::of(&kit.state).is_none());

    // A folder that is somebody else's: the problem is the one that the upkeep shows.
    let other = scratch.at("somebody else's");
    git(&scratch.0, &["init", "--quiet", other.to_str().unwrap()]);
    git(
        &other,
        &[
            "-c",
            "user.name=x",
            "-c",
            "user.email=x@localhost",
            "-c",
            "commit.gpgSign=false",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "Mine",
        ],
    );
    let kit = Kit::with(|config| config.mirror = Some(other.clone())).await;
    mirror::of(&kit.state).unwrap().sync().await;
    let problem = format!("{} is a git repository with other commits. Give the mirror a folder of its own.", other.display());
    assert_eq!(mirror::problem(&kit.state), problem);
    // `/api/upkeep` shows it.
    assert_eq!(kit.bearer(&kit.owner_token().await, "/api/upkeep", None).await.json()["mirror"], json!(problem));
}

// ---------------------------------------------------------------------------------------------
// What a person writes does not stop the mirror: a message, a name and a path reach the folder,
// and the next copy still finds where the last one ended. Each of the three stopped the mirror
// once, and a folder that stopped there goes on.

/// The cut line of git: git reads no line after it as the last lines of a message.
const CUT: &str = "# ------------------------ >8 ------------------------";

#[tokio::test]
async fn goes_on_after_a_message_that_holds_the_cut_line_of_git() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    let mirror = Mirror::new(wiki.clone(), &folder, false);
    publish(&wiki, &owner, "One", vec![write("a.md", "a")]).await;
    let paste = format!("Paste of a commit\n{CUT}\ndiff");
    publish(&wiki, &owner, &paste, vec![write("b.md", "b")]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    // The commit names no revision to whoever asks git for the last lines of its message.
    assert_eq!(git(&folder, &["log", "-1", "--format=%(trailers:key=Wiki-Revision,valueonly)"]), "");
    // The mirror reads the last line itself, and goes on.
    publish(&wiki, &owner, "Three", vec![write("c.md", "c")]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(files(&folder), ["a.md", "b.md", "c.md"]);
    assert_eq!(git(&folder, &["rev-list", "--count", "HEAD"]), "3");
    // The message is the one of the change, whole.
    assert_eq!(git(&folder, &["log", "-1", "--skip=1", "--format=%B"]), format!("{paste}\n\nWiki-Revision: 2"));
    // A server that starts again finds the same place, also when the cut line is the last commit.
    publish(&wiki, &owner, &format!("{CUT}\nWiki-Revision: 1"), vec![write("d.md", "d")]).await;
    Mirror::new(wiki.clone(), &folder, false).sync().await;
    publish(&wiki, &owner, "Five", vec![write("e.md", "e")]).await;
    let again = Mirror::new(wiki.clone(), &folder, false);
    again.sync().await;
    assert_eq!(again.problem(), "");
    assert_eq!(files(&folder), ["a.md", "b.md", "c.md", "d.md", "e.md"]);
    assert_eq!(git(&folder, &["rev-list", "--count", "HEAD"]), "5");
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn keeps_the_name_of_who_approved_on_one_line() {
    let (kit, wiki, _owner, agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    let mirror = Mirror::new(wiki.clone(), &folder, false);
    // A name is 1 to 80 characters, and a new line is one of them.
    let (eva, _) = kit.create("Eva\nWiki-Revision: 0", principals::Kind::Person, Role::Editor, None).await;
    let proposal = propose(&wiki, &agent, "Add a", vec![write("a.md", "a")]).await;
    wiki.approve(&eva, proposal, "", &everything).await.unwrap();
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    // The name cannot start a line of its own: the new line is written as a space.
    assert_eq!(git(&folder, &["log", "-1", "--format=%B"]), "Add a\n\nApproved-By: Eva Wiki-Revision: 0\nWiki-Revision: 1");
    assert_eq!(git(&folder, &["log", "-1", "--format=%(trailers:key=Wiki-Revision,valueonly)"]), "1");
    let proposal = propose(&wiki, &agent, "Add b", vec![write("b.md", "b")]).await;
    wiki.approve(&eva, proposal, "", &everything).await.unwrap();
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(files(&folder), ["a.md", "b.md"]);
    assert_eq!(git(&folder, &["rev-list", "--count", "HEAD"]), "2");
    // As an author the same name is no trouble: git takes the new line out of it.
    let (kit, wiki, _owner, _agent) = filled().await;
    let (eva, _) = kit.create("Eva\nWiki-Revision: 0", principals::Kind::Person, Role::Editor, None).await;
    let folder = scratch.at("another");
    let mirror = Mirror::new(wiki.clone(), &folder, false);
    publish(&wiki, &eva, "One", vec![write("a.md", "a")]).await;
    publish(&wiki, &eva, "Two", vec![write("b.md", "b")]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(git(&folder, &["log", "-1", "--format=%an"]), "EvaWiki-Revision: 0");
}

#[tokio::test]
async fn goes_on_in_a_folder_whose_commit_names_two_revisions() {
    // What the mirror wrote for an approval by `Eva\nWiki-Revision: 0` while the name reached
    // the commit as it was: two lines that name a revision. The last one is the mirror's.
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    publish(&wiki, &owner, "Add a", vec![write("a.md", "a")]).await;
    publish(&wiki, &owner, "Add b", vec![write("b.md", "b")]).await;
    std::fs::create_dir(&folder).unwrap();
    git(&folder, &["init", "--quiet", "--initial-branch=main"]);
    std::fs::write(folder.join("a.md"), "a").unwrap();
    std::fs::write(scratch.at("message"), "Add a\n\nApproved-By: Eva\nWiki-Revision: 0\nWiki-Revision: 1\n").unwrap();
    git(&folder, &["add", "a.md"]);
    let message = format!("--file={}", scratch.at("message").display());
    git(
        &folder,
        &[
            "-c",
            "user.name=claude",
            "-c",
            "user.email=wiki@localhost",
            "-c",
            "commit.gpgSign=false",
            "commit",
            "--quiet",
            "--cleanup=verbatim",
            &message,
        ],
    );
    let mirror = Mirror::new(wiki.clone(), &folder, false);
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(git(&folder, &["log", "--format=%s"]).lines().collect::<Vec<_>>(), ["Add b", "Add a"]);
    assert_eq!(files(&folder), ["a.md", "b.md"]);
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
}

/// What git holds in the last commit of a folder, in order.
fn held(folder: &Path) -> Vec<String> {
    git(folder, &["-c", "core.quotePath=false", "ls-tree", "-r", "--name-only", "HEAD"]).lines().map(str::to_owned).collect()
}

#[tokio::test]
async fn keeps_a_document_beside_the_folder_of_its_name() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    let mirror = Mirror::new(wiki.clone(), &folder, false);
    // A second mirror copies once, at the end: it must hold the same commits.
    let late = Mirror::new(wiki.clone(), scratch.at("late"), false);
    let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
    // The wiki holds both, and a disk holds a file or a folder at one name.
    publish(&wiki, &owner, "One", vec![write("a.md", "a")]).await;
    mirror.sync().await;
    publish(&wiki, &owner, "Two", vec![write("a.md/b.md", "b")]).await;
    publish(&wiki, &owner, "Three", vec![write("c.md", "c")]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(files(&folder), [".a.md", "a.md/b.md", "c.md"]);
    assert_eq!(held(&folder), [".a.md", "a.md/b.md", "c.md"]);
    assert_eq!((read(".a.md"), read("a.md/b.md")), ("a".to_owned(), "b".to_owned()));
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
    assert_eq!(git(&folder, &["log", "--format=%s"]).lines().collect::<Vec<_>>(), ["Three", "Two", "One"]);

    // A version of each, and a document deeper under both.
    publish(&wiki, &owner, "Four", vec![EditInput::write("a.md", "a2", at(&wiki, "a.md").await)]).await;
    publish(&wiki, &owner, "Five", vec![EditInput::write("a.md/b.md", "b2", at(&wiki, "a.md/b.md").await)]).await;
    publish(&wiki, &owner, "Six", vec![write("a.md/b.md/c.md", "c")]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(held(&folder), [".a.md", "a.md/.b.md", "a.md/b.md/c.md", "c.md"]);
    assert_eq!(files(&folder), held(&folder));
    assert_eq!((read(".a.md"), read("a.md/.b.md")), ("a2".to_owned(), "b2".to_owned()));
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");

    // The folder first, and then the document of its name.
    publish(&wiki, &owner, "Seven", vec![write("d.md/e.md", "e")]).await;
    publish(&wiki, &owner, "Eight", vec![write("d.md", "d")]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(held(&folder), [".a.md", ".d.md", "a.md/.b.md", "a.md/b.md/c.md", "c.md", "d.md/e.md"]);
    assert_eq!(read(".d.md"), "d");

    // A document takes its own path back when the folder of its name is gone, and a folder
    // stays when its document is gone.
    publish(&wiki, &owner, "Nine", vec![EditInput::delete("a.md/b.md/c.md", at(&wiki, "a.md/b.md/c.md").await)]).await;
    mirror.sync().await;
    assert_eq!(held(&folder), [".a.md", ".d.md", "a.md/b.md", "c.md", "d.md/e.md"]);
    assert_eq!(read("a.md/b.md"), "b2");
    publish(&wiki, &owner, "Ten", vec![EditInput::moves("a.md/b.md", "b.md", at(&wiki, "a.md/b.md").await)]).await;
    publish(&wiki, &owner, "Eleven", vec![EditInput::delete("d.md", at(&wiki, "d.md").await)]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(held(&folder), ["a.md", "b.md", "c.md", "d.md/e.md"]);
    assert_eq!(files(&folder), held(&folder));
    assert_eq!((read("a.md"), read("b.md")), ("a2".to_owned(), "b2".to_owned()));
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");

    // Both in one change, in each order, and both gone in one change, in each order.
    publish(&wiki, &owner, "Twelve", vec![write("f.md", "f"), write("f.md/g.md", "g"), write("h.md/i.md", "i"), write("h.md", "h")]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(held(&folder), [".f.md", ".h.md", "a.md", "b.md", "c.md", "d.md/e.md", "f.md/g.md", "h.md/i.md"]);
    assert_eq!(files(&folder), held(&folder));
    assert_eq!((read(".f.md"), read(".h.md")), ("f".to_owned(), "h".to_owned()));
    let both = vec![
        EditInput::delete("f.md", at(&wiki, "f.md").await),
        EditInput::delete("f.md/g.md", at(&wiki, "f.md/g.md").await),
        EditInput::delete("h.md/i.md", at(&wiki, "h.md/i.md").await),
        EditInput::delete("h.md", at(&wiki, "h.md").await),
    ];
    publish(&wiki, &owner, "Thirteen", both).await;
    // A document moves under its own name, and one moves to the name of its folder.
    publish(&wiki, &owner, "Fourteen", vec![EditInput::moves("a.md", "a.md/a.md", at(&wiki, "a.md").await)]).await;
    publish(&wiki, &owner, "Fifteen", vec![EditInput::moves("d.md/e.md", "d.md", at(&wiki, "d.md/e.md").await)]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(held(&folder), ["a.md/a.md", "b.md", "c.md", "d.md"]);
    assert_eq!(files(&folder), held(&folder));
    assert_eq!((read("a.md/a.md"), read("d.md")), ("a2".to_owned(), "e".to_owned()));
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
    assert_eq!(git(&folder, &["rev-list", "--count", "HEAD"]), "15");

    // The document beside a folder moves away and comes back, and in one change the last
    // document under its name leaves and another comes.
    publish(&wiki, &owner, "Sixteen", vec![write("m.md", "m"), write("m.md/n.md", "n")]).await;
    publish(&wiki, &owner, "Seventeen", vec![EditInput::moves("m.md", "o.md", at(&wiki, "m.md").await)]).await;
    mirror.sync().await;
    assert_eq!(held(&folder), ["a.md/a.md", "b.md", "c.md", "d.md", "m.md/n.md", "o.md"]);
    publish(&wiki, &owner, "Eighteen", vec![EditInput::moves("o.md", "m.md", at(&wiki, "o.md").await)]).await;
    let leaves = vec![EditInput::moves("m.md/n.md", "n.md", at(&wiki, "m.md/n.md").await), write("m.md/p.png", PIXEL)];
    publish(&wiki, &owner, "Nineteen", leaves).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(held(&folder), [".m.md", "a.md/a.md", "b.md", "c.md", "d.md", "m.md/p.png", "n.md"]);
    assert_eq!(files(&folder), held(&folder));
    assert_eq!((read(".m.md"), read("n.md")), ("m".to_owned(), "n".to_owned()));
    assert_eq!(STANDARD.encode(std::fs::read(folder.join("m.md/p.png")).unwrap()), PIXEL);
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");

    // The folder that copies everything at once holds the same commits, by their names.
    late.sync().await;
    assert_eq!(late.problem(), "");
    assert_eq!(git(&scratch.at("late"), &["rev-parse", "HEAD"]), git(&folder, &["rev-parse", "HEAD"]));
    assert_eq!(files(&scratch.at("late")), files(&folder));
}

#[tokio::test]
async fn makes_a_copy_that_did_not_end_again_with_a_document_beside_a_folder() {
    // A server that stops in the middle of a copy leaves the folder ahead of its last commit.
    // The next copy makes the same change again, and must end at the same files.
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    let mirror = Mirror::new(wiki.clone(), &folder, false);
    publish(&wiki, &owner, "One", vec![write("a.md", "a")]).await;
    mirror.sync().await;
    // The document went beside, the folder was made, and the copy ended before git was told.
    publish(&wiki, &owner, "Two", vec![write("a.md/b.md", "b")]).await;
    std::fs::rename(folder.join("a.md"), folder.join(".a.md")).unwrap();
    std::fs::create_dir(folder.join("a.md")).unwrap();
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(held(&folder), [".a.md", "a.md/b.md"]);
    assert_eq!(files(&folder), held(&folder));
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
    // The folder was removed, and the copy ended before the document took its path back.
    publish(&wiki, &owner, "Three", vec![EditInput::delete("a.md/b.md", at(&wiki, "a.md/b.md").await)]).await;
    std::fs::remove_dir_all(folder.join("a.md")).unwrap();
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(held(&folder), ["a.md"]);
    assert_eq!(files(&folder), held(&folder));
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
    // The document took its path back, and the copy ended before git was told.
    publish(&wiki, &owner, "Four", vec![write("a.md/b.md", "b")]).await;
    mirror.sync().await;
    publish(&wiki, &owner, "Five", vec![EditInput::delete("a.md/b.md", at(&wiki, "a.md/b.md").await)]).await;
    std::fs::remove_dir_all(folder.join("a.md")).unwrap();
    std::fs::rename(folder.join(".a.md"), folder.join("a.md")).unwrap();
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(held(&folder), ["a.md"]);
    assert_eq!(files(&folder), held(&folder));
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
    // Both were removed, the document and the last one under its name, and the copy ended there.
    publish(&wiki, &owner, "Six", vec![write("a.md/b.md", "b")]).await;
    mirror.sync().await;
    let both = vec![EditInput::delete("a.md", at(&wiki, "a.md").await), EditInput::delete("a.md/b.md", at(&wiki, "a.md/b.md").await)];
    publish(&wiki, &owner, "Seven", both).await;
    std::fs::remove_dir_all(folder.join("a.md")).unwrap();
    std::fs::remove_file(folder.join(".a.md")).unwrap();
    publish(&wiki, &owner, "Eight", vec![write("c.md", "c")]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(held(&folder), ["c.md"]);
    assert_eq!(files(&folder), held(&folder));
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn names_the_author_of_a_commit_when_git_takes_nothing_of_the_name() {
    let (kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    let mirror = Mirror::new(wiki.clone(), &folder, false);
    // Git takes these characters out of the two ends of a name, and refuses a name of nothing else.
    let (odd, _) = kit.create("<>,;:\"'", principals::Kind::Person, Role::Editor, None).await;
    let (dots, _) = kit.create(" . ", principals::Kind::Person, Role::Editor, None).await;
    publish(&wiki, &owner, "One", vec![write("a.md", "a")]).await;
    publish(&wiki, &odd, "Two", vec![write("b.md", "b")]).await;
    publish(&wiki, &dots, "Three", vec![write("c.md", "c")]).await;
    publish(&wiki, &owner, "Four", vec![write("d.md", "d")]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    let log = git(&folder, &["log", "--reverse", "--format=%an|%s"]);
    let commits: Vec<&str> = log.lines().collect();
    assert_eq!(commits.len(), 4, "{log}");
    assert_eq!(commits[1..3], ["No name|Two", "No name|Three"]);
    assert_eq!(files(&folder), ["a.md", "b.md", "c.md", "d.md"]);
}

#[tokio::test]
async fn holds_the_longest_name_of_the_wiki_also_beside_the_folder_of_that_name() {
    let (_kit, wiki, owner, _agent) = filled().await;
    let scratch = Scratch::new();
    let folder = scratch.wiki();
    let mirror = Mirror::new(wiki.clone(), &folder, false);
    // A name of the wiki has up to 250 bytes, and a name on a disk up to 255.
    let longest = format!("{}.md", "x".repeat(247));
    let longer = format!("{}.md", "x".repeat(248));
    assert_eq!(wiki.check(vec![write(&longer, "b")], &everything).await.unwrap_err().status(), 400);
    publish(&wiki, &owner, "One", vec![write(&longest, "a")]).await;
    publish(&wiki, &owner, "Two", vec![write(&format!("{longest}/b.md"), "b")]).await;
    publish(&wiki, &owner, "Three", vec![write("c.md", "c")]).await;
    mirror.sync().await;
    assert_eq!(mirror.problem(), "");
    assert_eq!(git(&folder, &["log", "--format=%s"]), "Three\nTwo\nOne");
    assert_eq!(std::fs::read_to_string(folder.join(format!(".{longest}"))).unwrap(), "a");
    assert_eq!(std::fs::read_to_string(folder.join(&longest).join("b.md")).unwrap(), "b");
}

#[tokio::test]
async fn writes_nothing_outside_its_folder_and_nothing_inside_its_repository() {
    // The wiki refuses such a path. A row that came another way is refused here.
    for (path, escaped) in [("../escaped.md", "escaped.md"), (".git/hooks/post-commit", "wiki/.git/hooks/post-commit")] {
        let (kit, wiki, owner, _agent) = filled().await;
        let scratch = Scratch::new();
        let folder = scratch.wiki();
        let mirror = Mirror::new(wiki.clone(), &folder, false);
        publish(&wiki, &owner, "One", vec![write("a.md", "a")]).await;
        mirror.sync().await;
        assert_eq!(mirror.problem(), "");
        publish(&wiki, &owner, "Two", vec![write("b.md", "b")]).await;
        kit.db().execute("update revisions set path = $1 where path = 'b.md'", &[&path]).await.unwrap();
        mirror.sync().await;
        assert_eq!(
            mirror.problem(),
            format!("The mirror does not write `{path}`: it is outside the folder of the mirror, or inside its .git.")
        );
        assert!(!scratch.at(escaped).exists(), "{escaped}");
        assert_eq!(files(&folder), ["a.md"]);
        assert_eq!(git(&folder, &["log", "--format=%s"]), "One");
    }
}
