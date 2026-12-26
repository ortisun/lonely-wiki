//! The stories of lonely-chart: what the tests of the Node server asked of its stories, asked
//! of the module, the page of a story at `GET /render/{hash}`, and the cases of
//! `fixtures/server/stories.json`.
//!
//! The file was made by the Node server that this server replaced: its `Stories` with a
//! program that stands for the command line of lonely-chart: a script for `/bin/sh`, written at
//! a fixed time, so that the name of the page is the one that the Node server gave it. A case
//! holds what the first build answers, the page that was kept, and what a second build
//! answers. Nothing writes the file again; a change that is meant is made in the file.
//!
//! The tests with the real command line find it in `LONELY_CHART_BIN`, in
//! `data/bin/lonely-chart` or in a checkout of lonely-chart beside this one, and are skipped
//! when there is none. Each of those story tests is here twice: asked of the module, and then
//! through `POST /api/story`, `GET /render/{hash}` and a change that is published.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

use kit::Kit;
use lonely_wiki_core::Kind;
use lonely_wiki_server::guides::guide;
use lonely_wiki_server::stories::{self, Stories, StoryResult};
use lonely_wiki_server::wiki::{self, EditInput, everything};
use serde::Deserialize;
use serde_json::{Value, json};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[derive(Deserialize)]
struct Fixture {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    call: String,
    args: Vec<Value>,
    expected: Value,
}

fn fixture() -> Fixture {
    let folder = std::env::var("SERVER_FIXTURES").map_or_else(|_| root().join("fixtures/server"), PathBuf::from);
    serde_json::from_str(&std::fs::read_to_string(folder.join("stories.json")).unwrap()).unwrap()
}

// ---------------------------------------------------------------------------------------------
// Programs that stand for the command line

/// The fourth argument is the story. `${4%/*}` is its folder: the program starts with nothing
/// in its environment, so it names every other program by its whole path.
const WRITES: &str = "#!/bin/sh\nprintf '<!doctype html><title>built</title>' > \"${4%/*}/story.html\"\n";

/// The programs of this file, all written before any of them is started. A program that is
/// started while another thread still writes one may find it "busy", so no test writes one.
struct Programs {
    folder: PathBuf,
    of: HashMap<String, PathBuf>,
}

static PROGRAMS: OnceLock<Programs> = OnceLock::new();
static MADE: AtomicU32 = AtomicU32::new(0);

fn programs() -> &'static Programs {
    PROGRAMS.get_or_init(|| {
        let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("stories-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let (turns, place) = (folder.join("turns.log"), folder.join("place.txt"));
        let mut scripts: Vec<(String, String)> = fixture()
            .cases
            .iter()
            .filter(|case| case.call == "build")
            .map(|case| (case.name.clone(), case.args[0].as_str().unwrap().to_owned()))
            .collect();
        scripts.extend([
            ("writes".to_owned(), WRITES.to_owned()),
            ("writes, otherwise".to_owned(), format!("{WRITES}# another program\n")),
            ("slow".to_owned(), "#!/bin/sh\necho before\n/bin/sleep 30\necho after\n".to_owned()),
            ("loud".to_owned(), format!("{WRITES}/usr/bin/yes | /usr/bin/head -c 5000000\necho after >&2\n")),
            ("loud in errors".to_owned(), format!("{WRITES}/usr/bin/yes | /usr/bin/head -c 5000000 >&2\n")),
            ("as loud as may be".to_owned(), format!("{WRITES}/usr/bin/yes | /usr/bin/head -c 4194304\n")),
            (
                "in turns".to_owned(),
                format!("#!/bin/sh\necho start >> '{0}'\n/bin/sleep 0.4\necho end >> '{0}'\n{1}", turns.display(), &WRITES[10..]),
            ),
            ("says its place".to_owned(), format!("{WRITES}echo \"${{4%/*}}\" > '{0}'\n", place.display())),
            ("refuses, and says its place".to_owned(), format!("#!/bin/sh\necho \"${{4%/*}}\" > '{0}'\nexit 1\n", place.display())),
        ]);
        let mut of = HashMap::new();
        for (at, (name, script)) in scripts.into_iter().enumerate() {
            let file = folder.join(format!("lonely-chart-{at}"));
            std::fs::write(&file, script).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
            // The second and the fraction of a second at which the script of the fixture was
            // written.
            let written = UNIX_EPOCH + Duration::new(1_700_000_000, 15_625_000);
            std::fs::File::options().append(true).open(&file).unwrap().set_modified(written).unwrap();
            of.insert(name, file);
        }
        Programs { folder, of }
    })
}

fn program(name: &str) -> PathBuf {
    programs().of[name].clone()
}

/// A folder of its own, for the pages of one test.
fn fresh(name: &str) -> PathBuf {
    let folder = programs().folder.join(format!("{name}-{}", MADE.fetch_add(1, Ordering::SeqCst)));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn none() -> HashMap<String, Vec<u8>> {
    HashMap::new()
}

fn decode(base64: &str) -> Vec<u8> {
    lonely_wiki_server::files::content_of(Some(Kind::File), base64)
}

// ---------------------------------------------------------------------------------------------
// The cases of the fixture

#[tokio::test]
async fn builds_every_case_as_the_typescript_does() {
    let cases = fixture().cases;
    let mut built = 0;
    for Case { name, call, args, expected } in &cases {
        let answered = match call.as_str() {
            "build" => {
                let stories = Stories::new(Some(program(name)), fresh("cache"));
                let files: Vec<(String, String)> = serde_json::from_value(args[2].clone()).unwrap();
                let files: HashMap<String, Vec<u8>> = files.into_iter().map(|(path, bytes)| (path, decode(&bytes))).collect();
                let content = args[1].as_str().unwrap();
                let first = stories.build(content, &files).await.unwrap();
                let page = match &first {
                    StoryResult::Ready { hash, .. } => stories.page(hash).await,
                    _ => None,
                };
                let again = stories.build(content, &files).await.unwrap();
                built += 1;
                json!({ "first": first, "page": page, "again": again })
            }
            "without" => {
                let stories = Stories::new(args[0].as_str().map(PathBuf::from), fresh("cache"));
                json!({ "available": stories.available(), "built": stories.build("lcl: 1.0\n", &none()).await.unwrap() })
            }
            "page" => {
                let cache = fresh("cache");
                std::fs::write(cache.join(format!("{}.html", "ab".repeat(32))), "<p>kept</p>").unwrap();
                json!(Stories::new(None, cache).page(args[0].as_str().unwrap()).await)
            }
            // The tests of `stories.rs` read these.
            "mtimeMs" => continue,
            other => panic!("no call named {other}"),
        };
        assert_eq!(&answered, expected, "{call}: {name}");
    }
    assert!(built >= 11, "the file holds the cases");
    println!("{built} stories are built, named and refused as the TypeScript does");
}

// ---------------------------------------------------------------------------------------------
// The page of a story, at its address

/// A wiki whose stories are built by a program of this file, and the name of one that it built.
async fn kit_with_a_story() -> (Kit, String) {
    let kit = Kit::new().await;
    kit.state.put(Stories::new(Some(program("writes")), fresh("cache")));
    let built = stories::of(&kit.state).build("lcl: 1.0\n", &none()).await.unwrap();
    let StoryResult::Ready { hash, .. } = built else { panic!("the program writes a page: {built:?}") };
    (kit, hash)
}

#[tokio::test]
async fn sends_the_page_of_a_story_in_an_origin_of_its_own() {
    // What "plays a story in an origin of its own", further down, asks of the address, with
    // a program in the place of the command line, so that it runs on every machine.
    let (kit, hash) = kit_with_a_story().await;
    let cookie = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let page = kit.ask("GET", &format!("/render/{hash}"), &cookie, None).await;
    assert_eq!((page.status, page.text().as_str()), (200, "<!doctype html><title>built</title>"));
    assert_eq!(page.header("content-type"), "text/html; charset=utf-8");
    assert_eq!(page.header("cache-control"), "private, max-age=31536000, immutable");
    // The page runs its script and reads nothing of the wiki: no `allow-same-origin`.
    assert_eq!(page.header("content-security-policy"), "sandbox allow-scripts allow-downloads; frame-ancestors 'self'");
    assert_eq!((page.header("x-content-type-options"), page.header("referrer-policy")), ("nosniff", "same-origin"));
    // An agent reads it with its token.
    let (_, bot) =
        kit.create("claude", lonely_wiki_server::principals::Kind::Agent, lonely_wiki_server::principals::Role::Reader, None).await;
    assert_eq!(kit.bearer_as("GET", &bot, &format!("/render/{hash}"), None).await.status, 200);
    // A story that was not built, and what is not the name of one.
    for name in [
        "0".repeat(64),
        hash.to_uppercase(),
        format!("{hash}.html"),
        hash[..63].to_owned(),
        format!("{hash}0"),
        "..%2F..%2Fetc%2Fpasswd".to_owned(),
        // Not text when its escapes are undone: the name of no story, and not a wrong request.
        "%ff".to_owned(),
        "abc".to_owned(),
    ] {
        let none = kit.ask("GET", &format!("/render/{name}"), &cookie, None).await;
        assert_eq!((none.status, none.error().as_str()), (404, "This story is not built."), "{name}");
        assert_eq!(none.header("content-type"), "application/json");
    }
    // The name may come with escapes, as any address.
    assert_eq!(kit.ask("GET", &format!("/render/{}", hash.replace('a', "%61").replace('1', "%31")), &cookie, None).await.status, 200);
    // Nobody reads it without a sign-in, and nobody writes to it.
    assert_eq!(kit.ask("GET", &format!("/render/{hash}"), "", None).await.status, 401);
    assert_eq!(kit.ask("POST", &format!("/render/{hash}"), &cookie, None).await.status, 404);
}

#[tokio::test]
async fn gets_the_published_story_without_sending_one() {
    // The part of this test of the accounts that asks `GET /render/{hash}` as a visitor of a
    // public wiki, with a page that a program of this file built. `tests/accounts.rs`
    // has the test whole: the story is published and found through `GET /api/story`.
    let (kit, hash) = kit_with_a_story().await;
    let owner = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    assert_eq!(kit.ask("GET", &format!("/render/{hash}"), "", None).await.status, 401);
    kit.ask("POST", "/api/visitors", &owner, Some(json!({ "on": true }))).await;
    let page = kit.ask("GET", &format!("/render/{hash}"), "", None).await;
    assert_eq!((page.status, page.text().as_str()), (200, "<!doctype html><title>built</title>"));
    assert_eq!(page.header("content-security-policy"), "sandbox allow-scripts allow-downloads; frame-ancestors 'self'");
    assert_eq!(kit.ask("GET", &format!("/render/{}", "0".repeat(64)), "", None).await.status, 404);
    kit.ask("POST", "/api/visitors", &owner, Some(json!({ "on": false }))).await;
    assert_eq!(kit.ask("GET", &format!("/render/{hash}"), "", None).await.status, 401);
}

/// The example of the guide, followed by lines that the compiler does not read, in exactly
/// `bytes` bytes. `line` is one of those lines.
fn long(bytes: usize, line: &str) -> String {
    let mut story = guide(Kind::LonelyChart).example.to_owned();
    while story.len() + line.len() <= bytes {
        story.push_str(line);
    }
    story.push_str(&"#".repeat(bytes - story.len()));
    story
}

#[tokio::test]
async fn plays_a_story_as_large_as_a_document_may_be() {
    // A story that is saved is a story that plays. A person who is signed in sends its text to
    // `POST /api/story`, which once read 1 MiB of it while a document takes 8 MiB. A program
    // stands for the command line, so that this runs on every machine.
    let kit = Kit::with(|config| config.lonely_chart = Some(program("writes"))).await;
    let cookie = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let large = long(3 * 1024 * 1024, "# a line that the compiler does not read\n");
    assert_eq!(save(&kit, &cookie, json!([{ "action": "write", "path": "large.lcl", "content": large }])).await.status, 200);
    let published = kit.ask("GET", "/api/story?path=large.lcl", &cookie, None).await.json();
    assert_eq!(published["state"], "ready", "{published}");
    let written = kit.ask("POST", "/api/story", &cookie, Some(json!({ "path": "large.lcl", "content": large }))).await;
    assert_eq!((written.status, &written.json()["state"]), (200, &json!("ready")), "{}", written.text());
    assert_eq!(written.json()["hash"], published["hash"]);
    // The most that a document holds, to the byte. The bytes are counted, as for a document,
    // and not the letters: this one has fewer letters than bytes.
    let most = long(lonely_wiki_core::MAX_CONTENT, "# uma linha que o compilador não lê\n");
    assert_eq!(most.len(), lonely_wiki_core::MAX_CONTENT);
    let written = kit.ask("POST", "/api/story", &cookie, Some(json!({ "path": "most.lcl", "content": most }))).await;
    assert_eq!((written.status, &written.json()["state"]), (200, &json!("ready")), "{}", written.text());
    assert_eq!(save(&kit, &cookie, json!([{ "action": "write", "path": "most.lcl", "content": most }])).await.status, 200);
    // One byte more is refused where it is played in the words that refuse it where it is saved.
    let more = format!("{most}#");
    let refused = kit.ask("POST", "/api/story", &cookie, Some(json!({ "path": "more.lcl", "content": more }))).await;
    assert_eq!((refused.status, refused.error().as_str()), (400, "The content is larger than 8 MiB."));
    let unsaved = save(&kit, &cookie, json!([{ "action": "write", "path": "more.lcl", "content": more }])).await;
    assert_eq!(unsaved.status, 422);
    assert!(unsaved.text().contains("The content is larger than 8 MiB."), "{}", unsaved.text());
    // Letters of two bytes: fewer than 8 MiB of them, and more than 8 MiB of bytes.
    let wide = format!("{}# {}", guide(Kind::LonelyChart).example, "é".repeat(5 * 1024 * 1024));
    let refused = kit.ask("POST", "/api/story", &cookie, Some(json!({ "path": "wide.lcl", "content": wide }))).await;
    assert_eq!((refused.status, refused.error().as_str()), (400, "The content is larger than 8 MiB."));
}

// ---------------------------------------------------------------------------------------------
// With the command line of lonely-chart

/// Where the tests find the command line, which is where the configuration of the server does.
fn compiler() -> Option<PathBuf> {
    if let Ok(named) = std::env::var("LONELY_CHART_BIN") {
        return Some(PathBuf::from(named));
    }
    let data = std::env::var("WIKI_DATA").map_or_else(|_| root().join("data"), PathBuf::from);
    [data.join("bin/lonely-chart"), root().join("../lonely-chart/target/release/lonely-chart")].into_iter().find(|file| file.exists())
}

/// The stories of a test with the real command line, or nothing and a line that says so.
fn real(test: &str) -> Option<Stories> {
    let Some(command) = compiler() else {
        println!("skipped: {test} needs the command line of lonely-chart. Set LONELY_CHART_BIN.");
        return None;
    };
    Some(Stories::new(Some(command), fresh("cache")))
}

/// A story that draws a Mermaid document.
fn told(source: &str) -> String {
    format!(
        "lcl: 1.0\ndocument: {{id: t, title: Told, language: en}}\nmodel: {{entities: [{{id: a, title: A}}]}}\nviews: [{{id: v, kind: mermaid, source: {source}, appearances: [{{entity: a, node: a}}]}}]\nstories: [{{id: main, scenes: [{{id: s, view: v}}]}}]\n"
    )
}

fn with(path: &str, content: &str) -> HashMap<String, Vec<u8>> {
    HashMap::from([(path.to_owned(), content.as_bytes().to_vec())])
}

fn state(result: &StoryResult) -> &'static str {
    match result {
        StoryResult::Ready { .. } => "ready",
        StoryResult::Refused { .. } => "refused",
        StoryResult::Unchecked { .. } => "unchecked",
    }
}

#[tokio::test]
async fn plays_a_story_in_an_origin_of_its_own_and_refuses_one_with_an_error() {
    // The story is built by the module, and a story with an error is refused by the module.
    // The page is asked of `GET /render/{hash}`. The same test through `POST /api/story` and
    // `POST /api/changes` is further down.
    let Some(stories) = real("plays_a_story_in_an_origin_of_its_own_and_refuses_one_with_an_error") else { return };
    let kit = Kit::new().await;
    kit.state.put(stories);
    let stories = stories::of(&kit.state);
    let cookie = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    let built = stories.build(guide(Kind::LonelyChart).example, &none()).await.unwrap();
    let StoryResult::Ready { hash, .. } = &built else { panic!("the example of the guide is built: {built:?}") };
    assert_eq!(hash.len(), 64);
    let page = kit.ask("GET", &format!("/render/{hash}"), &cookie, None).await;
    assert_eq!(page.status, 200);
    assert!(page.header("content-security-policy").starts_with("sandbox allow-scripts"));
    assert!(!page.header("content-security-policy").contains("allow-same-origin"));
    assert!(page.text().contains("<html"), "the page is a page of HTML");
    assert_eq!(Some(page.text()), stories.page(hash).await);
    let refused = stories.build("lcl: 1.0\nfoo", &none()).await.unwrap();
    let StoryResult::Refused { diagnostics } = &refused else { panic!("a story with an error is refused: {refused:?}") };
    assert!(diagnostics.contains("LCL-P016"), "{diagnostics}");
    // The folder of the build is in no sentence: the story has the name that the wiki gave it.
    assert!(diagnostics.contains("story.lcl") && !diagnostics.contains("lonely-wiki-"), "{diagnostics}");
}

#[tokio::test]
async fn draws_the_documents_a_story_names() {
    let Some(stories) = real("draws_the_documents_a_story_names") else { return };
    let alone = stories.build(&told("flow.mmd"), &none()).await.unwrap();
    assert_eq!(state(&alone), "refused", "{alone:?}");
    let drawn = stories.build(&told("flow.mmd"), &with("flow.mmd", "flowchart LR\n a --> b\n")).await.unwrap();
    assert_eq!(state(&drawn), "ready", "{drawn:?}");
}

#[tokio::test]
async fn plays_a_story_written_in_xml() {
    let Some(stories) = real("plays_a_story_written_in_xml") else { return };
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<lcl xmlns="https://github.com/ortisun/lonely-chart/lcl/1.0" version="1.0">
  <!-- [[flow.mmd]] -->
  <document id="x" title="In XML" language="en"/>
  <model><entities><entity id="a" title="A"/></entities></model>
  <views><mermaid id="v" source="flow.mmd"><appearances><appearance entity="a" node="a"/></appearances></mermaid></views>
  <stories><story id="main"><scenes><scene id="s" view="v"/></scenes></story></stories>
</lcl>
"#;
    let built = stories.build(xml, &with("flow.mmd", "flowchart LR\n a --> b\n")).await.unwrap();
    assert_eq!(state(&built), "ready", "{built:?}");
}

#[tokio::test]
async fn lends_no_drawing_to_a_story_that_comes_without_it() {
    let Some(stories) = real("lends_no_drawing_to_a_story_that_comes_without_it") else { return };
    let story = "lcl: 1.0\ndocument: {id: t, title: T, language: en}\nmodel: {entities: [{id: a, title: A}]}\nviews: [{id: v, kind: mermaid, source: org.mmd, appearances: [{entity: a, node: boss}]}]\nstories: [{id: main, scenes: [{id: s, view: v}]}]\n";
    let lent = stories.build(story, &with("org.mmd", "flowchart LR\n boss --> ana\n")).await.unwrap();
    assert_eq!(state(&lent), "ready", "{lent:?}");
    // The view of whoever may not read the drawing gives the story no file.
    let refused = stories.build(story, &none()).await.unwrap();
    let StoryResult::Refused { diagnostics } = &refused else { panic!("a story without its drawing is refused: {refused:?}") };
    assert!(diagnostics.contains("no file"), "{diagnostics}");
}

// ---------------------------------------------------------------------------------------------
// The same tests through the addresses and a change

/// A wiki whose stories the real command line builds, and the cookie of its owner. Nothing,
/// and a line that says so, where the machine has no command line.
async fn played(test: &str) -> Option<(Kit, String)> {
    let Some(command) = compiler() else {
        println!("skipped: {test} needs the command line of lonely-chart. Set LONELY_CHART_BIN.");
        return None;
    };
    let kit = Kit::with(|config| config.lonely_chart = Some(command)).await;
    let cookie = kit.enter(json!({ "token": kit.owner_token().await })).await.cookie();
    Some((kit, cookie))
}

/// A change that is published.
async fn save(kit: &Kit, cookie: &str, edits: Value) -> kit::Answer {
    kit.ask("POST", "/api/changes", cookie, Some(json!({ "message": "x", "publish": true, "edits": edits }))).await
}

/// Whether the story that the wiki has at a path plays.
async fn plays(kit: &Kit, path: &str) -> &'static str {
    let wiki = wiki::of(&kit.state);
    let read = wiki.read(path).await.unwrap();
    state(&wiki.story(path, read["content"].as_str().unwrap(), &everything).await.unwrap())
}

async fn revision(kit: &Kit, path: &str) -> i32 {
    i32::try_from(wiki::of(&kit.state).read(path).await.unwrap()["revision"].as_i64().unwrap()).unwrap()
}

#[tokio::test]
async fn plays_a_story_in_an_origin_of_its_own_and_refuses_one_with_an_error_through_the_addresses() {
    let Some((kit, cookie)) = played("plays_a_story_in_an_origin_of_its_own_and_refuses_one_with_an_error_through_the_addresses").await
    else {
        return;
    };
    let story = json!({ "path": "g.lcl", "content": guide(Kind::LonelyChart).example });
    let built = kit.ask("POST", "/api/story", &cookie, Some(story)).await.json();
    assert_eq!(built["state"], "ready", "{built}");
    let page = kit.ask("GET", &format!("/render/{}", built["hash"].as_str().unwrap()), &cookie, None).await;
    assert_eq!(page.status, 200);
    assert!(page.header("content-security-policy").starts_with("sandbox allow-scripts"));
    assert!(!page.header("content-security-policy").contains("allow-same-origin"));
    let refused = save(&kit, &cookie, json!([{ "action": "write", "path": "s.lcl", "content": "lcl: 1.0\nfoo" }])).await;
    assert_eq!(refused.status, 422);
    assert!(refused.error().contains("LCL-P016"), "{}", refused.error());
}

#[tokio::test]
async fn plays_a_story_of_megabytes_that_the_compiler_built_when_it_was_saved() {
    let Some((kit, cookie)) = played("plays_a_story_of_megabytes_that_the_compiler_built_when_it_was_saved").await else { return };
    let large = long(2 * 1024 * 1024 + 7, "# a line that the compiler does not read\n");
    let saved = save(&kit, &cookie, json!([{ "action": "write", "path": "large.lcl", "content": large }])).await;
    assert_eq!(saved.status, 200, "{}", saved.text());
    // The reader who is signed in sends the text, and gets the page that the save built.
    let built = kit.ask("POST", "/api/story", &cookie, Some(json!({ "path": "large.lcl", "content": large }))).await.json();
    assert_eq!(built["state"], "ready", "{built}");
    assert_eq!(built["hash"], kit.ask("GET", "/api/story?path=large.lcl", &cookie, None).await.json()["hash"]);
    let page = kit.ask("GET", &format!("/render/{}", built["hash"].as_str().unwrap()), &cookie, None).await;
    assert_eq!(page.status, 200);
    assert!(page.text().contains("<html"), "the page is a page of HTML");
    // The compiler has the limit of a document too, and says so in its own words when asked.
    let more = long(lonely_wiki_core::MAX_CONTENT + 1, "# a line that the compiler does not read\n");
    let refused = stories::of(&kit.state).build(&more, &none()).await.unwrap();
    let StoryResult::Refused { diagnostics } = &refused else { panic!("a story of more than 8 MiB is refused: {}", state(&refused)) };
    assert!(diagnostics.contains("LCL-P012"), "{}", &diagnostics[..diagnostics.len().min(300)]);
}

#[tokio::test]
async fn draws_the_documents_a_story_names_also_from_the_same_change_and_after_they_move() {
    let Some((kit, cookie)) = played("draws_the_documents_a_story_names_also_from_the_same_change_and_after_they_move").await else {
        return;
    };
    let story = json!({ "action": "write", "path": "d/s.lcl", "content": told("flow.mmd") });
    assert_eq!(save(&kit, &cookie, json!([story])).await.status, 422);
    let drawing = json!({ "action": "write", "path": "d/flow.mmd", "content": "flowchart LR\n a --> b\n" });
    assert_eq!(save(&kit, &cookie, json!([story, drawing])).await.status, 200);
    assert_eq!(plays(&kit, "d/s.lcl").await, "ready");
    let wiki = wiki::of(&kit.state);
    let story = wiki.read("d/s.lcl").await.unwrap();
    let outgoing = wiki.outgoing(i32::try_from(story["id"].as_i64().unwrap()).unwrap()).await.unwrap();
    assert_eq!(outgoing.len(), 1);
    assert_eq!((&outgoing[0]["path"], &outgoing[0]["relation"]), (&json!("d/flow.mmd"), &json!("draws")));
    let moves = json!({ "action": "write", "path": "d/flow.mmd", "new_path": "elsewhere/way.mmd", "base_revision": revision(&kit, "d/flow.mmd").await });
    assert_eq!(save(&kit, &cookie, json!([moves])).await.status, 200);
    assert_eq!(plays(&kit, "d/s.lcl").await, "ready");
}

#[tokio::test]
async fn builds_again_when_a_drawing_changes_and_warns_when_the_change_stops_a_story() {
    let Some((kit, cookie)) = played("builds_again_when_a_drawing_changes_and_warns_when_the_change_stops_a_story").await else { return };
    let filled = json!([
        { "action": "write", "path": "s.lcl", "content": told("flow.mmd") },
        { "action": "write", "path": "flow.mmd", "content": "flowchart LR\n a --> b\n" },
    ]);
    assert_eq!(save(&kit, &cookie, filled).await.status, 200);
    let wiki = wiki::of(&kit.state);
    let read = wiki.read("s.lcl").await.unwrap();
    let content = read["content"].as_str().unwrap();
    let before = wiki.story("s.lcl", content, &everything).await.unwrap();
    let revision = revision(&kit, "flow.mmd").await;
    let write = |text: &str| EditInput::write("flow.mmd", text, Some(revision));
    let bad = wiki.check(vec![write("flowchart LR\n z --> b\n")], &everything).await.unwrap();
    assert_eq!(bad[0].problems, Vec::<String>::new());
    assert!(bad[0].warnings.join(",").contains("`s.lcl` shows this and would stop playing"), "{:?}", bad[0].warnings);
    let gone = wiki.check(vec![EditInput::delete("flow.mmd", Some(revision))], &everything).await.unwrap();
    assert!(gone[0].warnings.join(",").contains("would stop playing"), "{:?}", gone[0].warnings);
    let fine = wiki.check(vec![write("flowchart LR\n a --> c\n")], &everything).await.unwrap();
    assert_eq!(fine[0].warnings, Vec::<String>::new());
    let next = json!([{ "action": "write", "path": "flow.mmd", "content": "flowchart LR\n a --> c\n", "base_revision": revision }]);
    assert_eq!(save(&kit, &cookie, next).await.status, 200);
    let after = wiki.story("s.lcl", content, &everything).await.unwrap();
    let (StoryResult::Ready { hash: before, .. }, StoryResult::Ready { hash: after, .. }) = (&before, &after) else {
        panic!("the story plays before and after: {before:?} {after:?}")
    };
    assert_ne!(before, after);
}

#[tokio::test]
async fn plays_a_story_written_in_xml_through_a_change() {
    let Some((kit, cookie)) = played("plays_a_story_written_in_xml_through_a_change").await else { return };
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<lcl xmlns="https://github.com/ortisun/lonely-chart/lcl/1.0" version="1.0">
  <!-- [[flow.mmd]] -->
  <document id="x" title="In XML" language="en"/>
  <model><entities><entity id="a" title="A"/></entities></model>
  <views><mermaid id="v" source="flow.mmd"><appearances><appearance entity="a" node="a"/></appearances></mermaid></views>
  <stories><story id="main"><scenes><scene id="s" view="v"/></scenes></story></stories>
</lcl>
"#;
    let edits = json!([
        { "action": "write", "path": "x.lcl.xml", "content": xml },
        { "action": "write", "path": "flow.mmd", "content": "flowchart LR\n a --> b\n" },
    ]);
    let saved = save(&kit, &cookie, edits).await;
    assert_eq!(saved.json()["status"], "published", "{}", saved.text());
    let read = wiki::of(&kit.state).read("x.lcl.xml").await.unwrap();
    assert_eq!((&read["title"], &read["kind"]), (&json!("In XML"), &json!("lonely-chart")));
    assert_eq!(plays(&kit, "x.lcl.xml").await, "ready");
}

// ---------------------------------------------------------------------------------------------
// The limits

#[tokio::test]
async fn ends_a_program_that_takes_too_long() {
    // Two seconds, because a machine that is busy takes a while to start a program it never ran.
    let stories = Stories::new(Some(program("slow")), fresh("cache")).with_limit(Duration::from_secs(2));
    let started = Instant::now();
    let refused = stories.build("lcl: 1.0\n", &none()).await.unwrap();
    assert!(started.elapsed() < Duration::from_secs(20), "the program is not waited for");
    // On a busy machine the program may be ended before it said its first word, so what it
    // said until then is not asked whole: only that it was ended, and that this is said.
    let StoryResult::Refused { diagnostics } = refused else { panic!("a program that is ended built nothing: {refused:?}") };
    assert!(diagnostics.ends_with("The story took longer than 15 seconds to build."), "{diagnostics}");
    assert!(diagnostics == "The story took longer than 15 seconds to build." || diagnostics.starts_with("before\n"), "{diagnostics}");
    assert!(!diagnostics.contains("after"), "{diagnostics}");
}

#[tokio::test]
async fn ends_a_program_that_says_more_than_four_mebibytes() {
    let most = 4 * 1024 * 1024;
    for (name, first) in [("loud", "y\ny\n"), ("loud in errors", "y\ny\n")] {
        let stories = Stories::new(Some(program(name)), fresh("cache"));
        let refused = stories.build("lcl: 1.0\n", &none()).await.unwrap();
        // What it said until then is kept, and nothing says that it was late: Node says the same.
        let StoryResult::Refused { diagnostics } = &refused else { panic!("{name} is refused") };
        assert_eq!(diagnostics.len(), most - 1, "{name}: the 4 MiB, without the new line at the end");
        assert!(diagnostics.starts_with(first) && diagnostics.ends_with("\ny") && !diagnostics.contains("longer"));
    }
    let stories = Stories::new(Some(program("as loud as may be")), fresh("cache"));
    let built = stories.build("lcl: 1.0\n", &none()).await.unwrap();
    let StoryResult::Ready { diagnostics, .. } = &built else { panic!("exactly 4 MiB are taken") };
    assert_eq!(diagnostics.len(), most - 1);
}

#[tokio::test]
async fn builds_four_stories_at_once_and_no_more() {
    let stories = std::sync::Arc::new(Stories::new(Some(program("in turns")), fresh("cache")));
    let mut waiting = tokio::task::JoinSet::new();
    for at in 0..9 {
        let stories = std::sync::Arc::clone(&stories);
        waiting.spawn(async move { stories.build(&format!("lcl: 1.0\n# story {at}\n"), &none()).await.unwrap() });
    }
    while let Some(built) = waiting.join_next().await {
        assert_eq!(state(&built.unwrap()), "ready");
    }
    let (mut running, mut most, mut started) = (0, 0, 0);
    for line in std::fs::read_to_string(programs().folder.join("turns.log")).unwrap().lines() {
        if line == "start" {
            running += 1;
            started += 1;
            most = most.max(running);
        } else {
            running -= 1;
        }
    }
    assert_eq!((started, most, running), (9, 4, 0));
}

#[tokio::test]
async fn builds_in_a_folder_of_its_own_and_removes_it() {
    for name in ["says its place", "refuses, and says its place"] {
        let stories = Stories::new(Some(program(name)), fresh("cache"));
        // One test at a time reads the place: the two programs write the same file.
        let built = stories.build("lcl: 1.0\n", &none()).await.unwrap();
        assert_eq!(state(&built), if name == "says its place" { "ready" } else { "refused" });
        let place = std::fs::read_to_string(programs().folder.join("place.txt")).unwrap();
        let place = Path::new(place.trim_end());
        assert_eq!(place.parent().map(Path::to_path_buf), Some(std::env::temp_dir().components().collect::<PathBuf>()));
        let folder = place.file_name().unwrap().to_str().unwrap();
        assert!(folder.starts_with("lonely-wiki-") && folder.len() == "lonely-wiki-".len() + 6, "{folder}");
        assert!(!place.exists(), "the folder is removed");
    }
}

#[tokio::test]
async fn writes_no_file_outside_the_folder_of_the_story() {
    // The Node server wrote whatever path it was given, and its only caller gave safe ones.
    // This server refuses a path that climbs, so a later caller cannot write elsewhere.
    let stories = Stories::new(Some(program("writes")), fresh("cache"));
    let outside = std::env::temp_dir().join("lonely-wiki-climbs.txt");
    let _ = std::fs::remove_file(&outside);
    for path in ["../lonely-wiki-climbs.txt", "a/../../lonely-wiki-climbs.txt", "a\\..\\b"] {
        let refused = stories.build("story", &with(path, "x")).await.unwrap_err();
        assert_eq!(refused.status(), 500, "{path}");
    }
    assert!(!outside.exists());
    // Two dots inside a name are a name like any other.
    assert_eq!(state(&stories.build("story", &with("a..b/c.txt", "x")).await.unwrap()), "ready");
}

#[tokio::test]
async fn names_a_page_by_the_story_its_files_and_the_program() {
    let cache = fresh("cache");
    let stories = Stories::new(Some(program("writes")), cache.clone());
    let hash = |result: StoryResult| match result {
        StoryResult::Ready { hash, .. } => hash,
        other => panic!("the story is built: {other:?}"),
    };
    let one = hash(stories.build("lcl: 1.0\n", &none()).await.unwrap());
    assert_eq!(hash(stories.build("lcl: 1.0\n", &none()).await.unwrap()), one);
    assert_ne!(hash(stories.build("lcl: 1.0\n\n", &none()).await.unwrap()), one);
    assert_ne!(hash(stories.build("lcl: 1.0\n", &with("a.mmd", "x")).await.unwrap()), one);
    assert_ne!(
        hash(stories.build("lcl: 1.0\n", &with("a.mmd", "y")).await.unwrap()),
        hash(stories.build("lcl: 1.0\n", &with("a.mmd", "x")).await.unwrap())
    );
    // Another build of lonely-chart writes another page for the same story.
    let other = Stories::new(Some(program("writes, otherwise")), cache.clone());
    assert_ne!(hash(other.build("lcl: 1.0\n", &none()).await.unwrap()), one);
    // A page is one file named by its content, and nothing is left beside it.
    let mut kept: Vec<String> = std::fs::read_dir(&cache).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    kept.sort();
    assert_eq!(kept.len(), 5);
    assert!(kept.iter().all(|name| name.len() == 69 && name.ends_with(".html")), "{kept:?}");
    assert_eq!(std::fs::read_to_string(cache.join(format!("{one}.html"))).unwrap(), "<!doctype html><title>built</title>");
}

#[test]
fn is_written_as_json_with_the_keys_of_the_typescript() {
    let ready = StoryResult::Ready { hash: "ab".repeat(32), diagnostics: "a warning".to_owned() };
    assert_eq!(
        serde_json::to_string(&ready).unwrap(),
        format!("{{\"state\":\"ready\",\"hash\":\"{}\",\"diagnostics\":\"a warning\"}}", "ab".repeat(32))
    );
    let refused = StoryResult::Refused { diagnostics: "The story was not built.".to_owned() };
    assert_eq!(serde_json::to_string(&refused).unwrap(), "{\"state\":\"refused\",\"diagnostics\":\"The story was not built.\"}");
    let unchecked = StoryResult::Unchecked { diagnostics: "x".to_owned() };
    assert_eq!(serde_json::to_string(&unchecked).unwrap(), "{\"state\":\"unchecked\",\"diagnostics\":\"x\"}");
}

// ---------------------------------------------------------------------------------------------
// In the server: the stories are made from the configuration, and the server says when there
// is no command line

#[tokio::test]
async fn keeps_the_pages_in_the_data_of_the_wiki_and_says_when_nothing_builds_them() {
    let data = fresh("data");
    let kit = Kit::with(|config| {
        config.lonely_chart = None;
        config.data.clone_from(&data);
    })
    .await;
    assert_eq!(
        stories::note(&kit.state).as_deref(),
        Some("The command line of lonely-chart was not found: stories are saved but not checked or played. Set LONELY_CHART_BIN.")
    );
    assert!(data.join("stories").is_dir(), "the folder of the pages is made when the server starts");
    assert_eq!(state(&stories::of(&kit.state).build("lcl: 1.0\n", &none()).await.unwrap()), "unchecked");

    let data = fresh("data");
    let kit = Kit::with(|config| {
        config.lonely_chart = Some(program("writes"));
        config.data.clone_from(&data);
    })
    .await;
    assert_eq!(stories::note(&kit.state), None);
    let StoryResult::Ready { hash, .. } = stories::of(&kit.state).build("lcl: 1.0\n", &none()).await.unwrap() else {
        panic!("the story is built")
    };
    assert!(data.join("stories").join(format!("{hash}.html")).is_file());
}
