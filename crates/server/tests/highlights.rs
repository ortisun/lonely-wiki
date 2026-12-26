//! What a person highlights in a page: the tests that the Node server had for the highlights,
//! one for one, the cases of `fixtures/server/highlights.json`, and then what those tests left
//! out.
//!
//! The first tests ask the module, with a wiki that tells the notices of each change and of
//! each comment (`written/mod.rs`). The two tests of a mention are in `tests/mentions.rs`.
//!
//! After them, each rule that keeps a highlight private has a test that tries to break it
//! through the addresses that a browser calls: another person, the owner among them, an agent,
//! a visitor of a public wiki, and a reader whose folder was closed. Then the limits, and each
//! refusal with its words.
//!
//! One test asks `Highlights::shared`, which is what the tool `highlighted` of `/mcp` asks,
//! and `tests/mcp.rs` asks the tool.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;
mod written;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use kit::{Answer, Kit};
use lonely_wiki_core::{Kind as DocumentKind, Passage};
use lonely_wiki_server::comments::{Comments, NewComment};
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::engine::Engine;
use lonely_wiki_server::errors::{Error, Result};
use lonely_wiki_server::highlights::{self, Chosen, Highlighted, Highlights, New, passage_in, text_of};
use lonely_wiki_server::markdown::{Target, render_page};
use lonely_wiki_server::notices::{self, Only, What};
use lonely_wiki_server::principals::{Kind, Mode, Principal, Role};
use lonely_wiki_server::view::{self, View};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use written::{Written, page_with};

const RETRIES: &str = "# Retries

The acquirer retries once. The issuer **never** retries.

After a refusal, the acquirer retries once more, a day later & no sooner.

![[flow.mmd]]

```js
const retries = 1 < 2;
```
";

/// What every test starts from: a wiki with its people and one page.
struct World {
    kit: Kit,
    wiki: Written,
    highlights: Highlights,
    comments: Comments,
    ana: Principal,
    bia: Principal,
    caio: Principal,
    davi: Principal,
    agent: Principal,
    /// The tokens of the five, in that order, for the tests that ask the addresses.
    tokens: [String; 5],
}

async fn world() -> World {
    let kit = Kit::new().await;
    let (ana, ana_token) = kit.create("Ana Lima", Kind::Person, Role::Owner, Some("ana@example.com")).await;
    let (bia, bia_token) = kit.create("Bia Reis", Kind::Person, Role::Editor, Some("bia@example.com")).await;
    let (caio, caio_token) = kit.create("Caio Sá", Kind::Person, Role::Reader, Some("caio@example.com")).await;
    let (davi, davi_token) = kit.create("Davi", Kind::Person, Role::Proposer, Some("davi@example.com")).await;
    let (agent, agent_token) = kit.create("claude", Kind::Agent, Role::Proposer, None).await;
    let wiki = Written::new(&kit);
    wiki.write(
        &ana,
        "Start",
        true,
        &[
            page_with("Retries.md", RETRIES),
            page_with("flow.mmd", "flowchart LR\n  a --> b\n"),
            page_with("board/Plan.md", "# Plan\n\nThe plan of the board is secret.\n"),
        ],
    )
    .await;
    let highlights = Highlights::new(kit.db().clone(), 3);
    // `comments.onAdded = (id) => notices.commented(id)`: the helper tells the notices.
    let comments = Comments::new(kit.db().clone());
    World {
        kit,
        wiki,
        highlights,
        comments,
        ana,
        bia,
        caio,
        davi,
        agent,
        tokens: [ana_token, bia_token, caio_token, davi_token, agent_token],
    }
}

fn chosen(quote: &str) -> Chosen {
    Chosen { quote: quote.to_owned(), prefix: None, suffix: None }
}

fn message(result: Result<impl std::fmt::Debug>) -> String {
    result.unwrap_err().to_string()
}

impl World {
    async fn view(&self, person: &Principal) -> View {
        view::of(&self.kit.state, person.clone()).await.unwrap()
    }

    /// `new View(wiki, VISITOR, [])`.
    async fn visitor(&self) -> View {
        self.view(&Principal::visitor()).await
    }

    /// Highlights the first place of some words in a page, with a note.
    async fn mark_at(&self, person: &Principal, quote: &str, note: &str, path: &str) -> Result<i32> {
        let input = New { path: path.to_owned(), passage: chosen(quote), note: Some(note.to_owned()) };
        self.highlights.add(&self.view(person).await, &input).await
    }

    async fn mark(&self, person: &Principal, quote: &str, note: &str) -> i32 {
        self.mark_at(person, quote, note, "Retries.md").await.unwrap()
    }

    /// What a person sees of the highlights of the page.
    async fn seen(&self, person: &Principal) -> Highlighted {
        self.highlights.of(&self.view(person).await, "Retries.md").await.unwrap()
    }

    /// Adds a comment, and tells the notices of it.
    async fn comment(&self, person: &Principal, input: NewComment) -> Result<i32> {
        let id = self.comments.add(&self.view(person).await, &input).await?;
        notices::commented(&self.kit.state, id).await.unwrap();
        Ok(id)
    }

    /// What a person was told, each notice as a few words.
    async fn told(&self, person: &Principal) -> Vec<String> {
        let hidden = self.kit.principals().hidden(person).await.unwrap();
        let list = notices::of(&self.kit.state).of(person, &hidden, Only::All).await.unwrap();
        list.iter()
            .map(|one| format!("{} {} by {}", one.kind, one.path.as_deref().unwrap_or("null"), one.by.as_deref().unwrap_or("null")))
            .collect()
    }

    async fn close(&self, folder: &str, readers: &[i32]) {
        self.kit.principals().close(folder, readers, &[], Mode::Read).await.unwrap();
    }

    /// A request with the token of one of the five.
    async fn ask(&self, who: usize, method: &str, path: &str, body: Option<Value>) -> Answer {
        self.kit.bearer_as(method, &self.tokens[who], path, body).await
    }
}

fn comment(path: &str, text: &str) -> NewComment {
    NewComment { path: path.to_owned(), text: text.to_owned(), reply_to: None, passage: None }
}

const ANA: usize = 0;
const BIA: usize = 1;
const CAIO: usize = 2;
const DAVI: usize = 3;
const AGENT: usize = 4;

// ---------------------------------------------------------------------------------------------
// the text of a page

#[test]
fn is_what_a_reader_sees_without_the_marks_of_html() {
    assert_eq!(
        text_of("<h1 id=\"a\">Fees &amp; <em>taxes</em></h1>\n<p>1 &lt; 2,\n  &quot;so&quot; it&#39;s&nbsp;true &#x1F600;</p>"),
        "Fees & taxes 1 < 2, \"so\" it's true 😀"
    );
}

#[test]
fn leaves_a_name_that_html_does_not_have_as_it_is_written() {
    // The six names that a page of the wiki writes are read, in any case of letters.
    assert_eq!(text_of("&amp; &LT; &gt; &quot; &apos; a&nbsp;b"), "& < > \" ' a b");
    // Any other name is text. The names of what every object of JavaScript has are among them.
    for name in ["constructor", "CONSTRUCTOR", "toString", "tostring", "valueOf", "hasOwnProperty", "prototype", "copy", "x"] {
        let written = format!("&{name};");
        assert_eq!(text_of(&written), written, "{name}");
        assert_eq!(text_of(&format!("<p>a {written} b</p>")), format!("a {written} b"), "{name}");
    }
    assert_eq!(text_of("&__proto__; &constructor"), "&__proto__; &constructor");
}

#[tokio::test]
async fn finds_a_passage_over_the_name_of_something_that_every_object_of_javascript_has() {
    let world = world().await;
    let content = "# Names\n\nThe page says &constructor; and &toString; and &\\_\\_proto\\_\\_; and `&__proto__;` as they are written.\n";
    world.wiki.write(&world.ana, "Names", true, &[page_with("Names.md", content)]).await;
    // The page is drawn with each name as text: the `&` is escaped.
    let page = world.ask(BIA, "GET", "/api/document?path=Names.md", None).await.json();
    let html = page["html"].as_str().unwrap();
    assert!(
        html.contains(
            "The page says &amp;constructor; and &amp;toString; and &amp;__proto__; and <code>&amp;__proto__;</code> as they are written."
        ),
        "{html}"
    );
    assert_eq!(text_of(html), "Names The page says &constructor; and &toString; and &__proto__; and &__proto__; as they are written.");
    // A person who selects those words in the page finds them, with the words around them.
    for quote in ["says &constructor; and", "&toString;", "and &__proto__; and &__proto__; as"] {
        let input = New { path: "Names.md".to_owned(), passage: chosen(quote), note: None };
        let id = world.highlights.add(&world.view(&world.bia).await, &input).await.unwrap_or_else(|refused| panic!("{quote}: {refused}"));
        let mine = world.highlights.of(&world.view(&world.bia).await, "Names.md").await.unwrap().mine;
        let one = mine.iter().find(|one| one.id == id).unwrap();
        assert_eq!((one.quote.as_str(), one.found), (quote, true), "{quote}");
    }
}

// ---------------------------------------------------------------------------------------------
// a highlight

#[tokio::test]
async fn is_kept_with_the_words_around_it_and_only_its_author_sees_it() {
    let world = world().await;
    let id = world.mark(&world.bia, "issuer never retries", "Is this still true for debit?").await;
    let mine = world.seen(&world.bia).await.mine;
    assert_eq!(mine.len(), 1);
    let one = &mine[0];
    assert_eq!(
        (one.id, one.quote.as_str(), one.prefix.as_str(), one.suffix.as_str(), one.note.as_str(), one.found),
        (
            id,
            "issuer never retries",
            " The acquirer retries once. The ",
            ". After a refusal, the acquirer ",
            "Is this still true for debit?",
            true
        )
    );
    assert_eq!(json!(world.seen(&world.ana).await), json!({ "mine": [], "popular": [], "least": 3 }));
}

#[tokio::test]
async fn takes_words_that_cross_the_marks_of_the_text_and_words_of_a_block_of_code() {
    let world = world().await;
    world.mark(&world.bia, "a day later & no sooner. const retries = 1 < 2;", "").await;
    assert!(world.seen(&world.bia).await.mine[0].found);
}

#[tokio::test]
async fn is_told_from_the_same_words_elsewhere_by_the_words_around_it() {
    let world = world().await;
    let passage = Chosen {
        quote: "acquirer retries once".to_owned(),
        prefix: Some("After a refusal, the ".to_owned()),
        suffix: Some(" more".to_owned()),
    };
    world.highlights.add(&world.view(&world.bia).await, &New { path: "Retries.md".to_owned(), passage, note: None }).await.unwrap();
    let mine = world.seen(&world.bia).await.mine;
    assert_eq!(
        (mine[0].prefix.as_str(), mine[0].suffix.as_str()),
        ("r retries. After a refusal, the ", " more, a day later & no sooner. ")
    );
}

#[tokio::test]
async fn refuses_words_that_are_not_in_the_page_an_empty_passage_and_a_note_that_is_too_long() {
    let world = world().await;
    let world = &world;
    let at =
        |quote: &'static str, note: String, path: &'static str| async move { message(world.mark_at(&world.bia, quote, &note, path).await) };
    assert!(at("the issuer always retries", String::new(), "Retries.md").await.contains("These words are not in the text of `Retries.md`"));
    assert_eq!(at("   ", String::new(), "Retries.md").await, "Select the words to highlight.");
    assert_eq!(at("issuer", "x".repeat(2001), "Retries.md").await, "A note has up to 2,000 characters.");
    assert!(at("a --> b", String::new(), "flow.mmd").await.contains("Only the text of a page is highlighted"));
}

#[tokio::test]
async fn joins_the_highlights_of_one_person_that_overlap_with_their_notes() {
    let world = world().await;
    world.mark(&world.bia, "acquirer retries once", "first").await;
    world.mark(&world.bia, "once. The issuer", "second").await;
    world.mark(&world.bia, "a day later", "").await;
    let mine = world.seen(&world.bia).await.mine;
    let said: Vec<(&str, &str)> = mine.iter().map(|one| (one.quote.as_str(), one.note.as_str())).collect();
    assert_eq!(said, [("acquirer retries once. The issuer", "first\n\nsecond"), ("a day later", "")]);
}

#[tokio::test]
async fn changes_its_note_and_is_removed_by_its_author_only() {
    let world = world().await;
    let id = world.mark(&world.bia, "issuer never retries", "").await;
    world.highlights.note(&world.bia, id, "Checked with the scheme").await.unwrap();
    assert_eq!(world.seen(&world.bia).await.mine[0].note, "Checked with the scheme");
    assert_eq!(message(world.highlights.note(&world.ana, id, "mine now").await), format!("There is no highlight {id}."));
    assert_eq!(message(world.highlights.remove(&world.ana, id).await), format!("There is no highlight {id}."));
    world.highlights.remove(&world.bia, id).await.unwrap();
    assert!(world.seen(&world.bia).await.mine.is_empty());
}

#[tokio::test]
async fn is_for_a_person_who_signed_in_in_a_document_that_the_person_reads() {
    let world = world().await;
    assert_eq!(message(world.mark_at(&world.agent, "issuer", "", "Retries.md").await), "Only a person who signed in highlights.");
    let input = New { path: "Retries.md".to_owned(), passage: chosen("issuer"), note: None };
    assert_eq!(message(world.highlights.add(&world.visitor().await, &input).await), "Only a person who signed in highlights.");
    world.close("board", &[]).await;
    assert_eq!(
        message(world.mark_at(&world.bia, "plan of the board", "", "board/Plan.md").await),
        "There is no document at `board/Plan.md`."
    );
}

#[tokio::test]
async fn stays_when_its_words_leave_the_page_and_says_so() {
    let world = world().await;
    world.mark(&world.bia, "issuer never retries", "keep").await;
    let changed = RETRIES.replace("**never** retries", "retries on a soft refusal");
    world.wiki.write(&world.ana, "The issuer may retry", true, &[page_with("Retries.md", &changed)]).await;
    let mine = world.seen(&world.bia).await.mine;
    assert_eq!(mine.len(), 1);
    assert_eq!((mine[0].quote.as_str(), mine[0].note.as_str(), mine[0].found), ("issuer never retries", "keep", false));
}

#[tokio::test]
async fn lists_the_highlights_of_a_person_in_the_whole_wiki_newest_document_first_without_what_the_person_no_longer_reads() {
    let world = world().await;
    world.mark(&world.bia, "issuer never retries", "one").await;
    world.mark_at(&world.bia, "plan of the board", "two", "board/Plan.md").await.unwrap();
    let all = world.highlights.all(&world.view(&world.bia).await).await.unwrap();
    let said: Vec<(&str, &str, Vec<String>)> = all
        .iter()
        .map(|one| {
            (one.path.as_str(), one.title.as_str(), one.highlights.iter().map(|kept| format!("{}: {}", kept.quote, kept.note)).collect())
        })
        .collect();
    assert_eq!(
        said,
        [
            ("board/Plan.md", "Plan", vec!["plan of the board: two".to_owned()]),
            ("Retries.md", "Retries", vec!["issuer never retries: one".to_owned()])
        ]
    );
    world.close("board", &[]).await;
    let all = world.highlights.all(&world.view(&world.bia).await).await.unwrap();
    assert_eq!(all.iter().map(|one| one.path.as_str()).collect::<Vec<_>>(), ["Retries.md"]);
}

// ---------------------------------------------------------------------------------------------
// what many people highlighted

#[tokio::test]
async fn is_shown_to_everyone_who_reads_the_page_with_how_many_people_and_never_who() {
    let world = world().await;
    world.mark(&world.ana, "The issuer never retries.", "").await;
    world.mark(&world.bia, "issuer never retries", "").await;
    assert!(world.seen(&world.caio).await.popular.is_empty());
    world.mark(&world.davi, "never retries. After a refusal", "private words").await;
    let seen = world.seen(&world.caio).await;
    assert_eq!(
        json!(seen.popular),
        json!([{ "quote": "never retries", "prefix": "quirer retries once. The issuer ", "suffix": ". After a refusal, the acquirer ", "people": 3 }])
    );
    assert!(seen.mine.is_empty());
    assert!(!json!(seen).to_string().contains("private words"));
}

#[tokio::test]
async fn does_not_count_a_person_twice_a_person_without_access_or_words_that_left_the_page() {
    let world = world().await;
    world.mark(&world.ana, "issuer never retries", "").await;
    world.mark(&world.bia, "issuer never retries", "").await;
    world.mark(&world.bia, "never", "").await;
    assert!(world.seen(&world.caio).await.popular.is_empty());
    world.mark(&world.davi, "issuer never retries", "").await;
    assert_eq!(world.seen(&world.caio).await.popular.len(), 1);
    world.kit.principals().revoke(world.davi.id).await.unwrap();
    assert!(world.seen(&world.caio).await.popular.is_empty());
}

#[tokio::test]
async fn is_not_shown_to_a_visitor() {
    let world = world().await;
    for person in [&world.ana, &world.bia, &world.davi] {
        world.mark(person, "issuer never retries", "").await;
    }
    assert_eq!(message(world.highlights.of(&world.visitor().await, "Retries.md").await), "Only a person who signed in highlights.");
}

// ---------------------------------------------------------------------------------------------
// a comment on a passage

#[tokio::test]
async fn keeps_the_passage_for_the_first_comment_of_a_conversation() {
    let world = world().await;
    let asked = NewComment { passage: Some(chosen("issuer never retries")), ..comment("Retries.md", "Since when?") };
    let first = world.comment(&world.bia, asked).await.unwrap();
    world.comment(&world.ana, NewComment { reply_to: Some(i64::from(first)), ..comment("Retries.md", "Since 2024.") }).await.unwrap();
    let list = world.comments.of(&world.view(&world.caio).await, "Retries.md").await.unwrap();
    let said: Vec<(&str, Option<&Passage>)> = list.iter().map(|one| (one.text.as_str(), one.passage.as_ref())).collect();
    let passage = Passage {
        quote: "issuer never retries".to_owned(),
        prefix: " The acquirer retries once. The ".to_owned(),
        suffix: ". After a refusal, the acquirer ".to_owned(),
    };
    assert_eq!(said, [("Since when?", Some(&passage)), ("Since 2024.", None)]);
}

#[tokio::test]
async fn refuses_words_that_are_not_in_the_page() {
    let world = world().await;
    let nothing = NewComment { passage: Some(chosen("nothing like this")), ..comment("Retries.md", "?") };
    assert!(message(world.comment(&world.bia, nothing).await).contains("These words are not in the text of `Retries.md`"));
    let diagram = NewComment { passage: Some(chosen("a --> b")), ..comment("flow.mmd", "?") };
    assert!(message(world.comment(&world.bia, diagram).await).contains("Only the text of a page"));
}

// ---------------------------------------------------------------------------------------------
// a mention. Its first two tests are in `tests/mentions.rs`.

#[tokio::test]
async fn tells_the_person_named_once_even_one_who_does_not_follow_the_page() {
    let world = world().await;
    let retries = world.wiki.read("Retries.md").await.id;
    notices::of(&world.kit.state).follow(&world.caio, &What::Document(retries)).await.unwrap();
    world.comment(&world.bia, comment("Retries.md", "@Davi and @caio sá, is this right? @Bia Reis @claude @Nobody")).await.unwrap();
    assert_eq!(world.told(&world.davi).await, ["mention Retries.md by Bia Reis"]);
    assert_eq!(world.told(&world.caio).await, ["mention Retries.md by Bia Reis"]);
    // Ana created the page, so she follows it.
    assert_eq!(world.told(&world.ana).await, ["comment Retries.md by Bia Reis"]);
    assert!(world.told(&world.bia).await.is_empty());
}

#[tokio::test]
async fn tells_nobody_about_a_folder_that_the_person_does_not_read() {
    let world = world().await;
    world.close("board", &[world.bia.id]).await;
    world.comment(&world.bia, comment("board/Plan.md", "@Davi, look")).await.unwrap();
    assert!(world.told(&world.davi).await.is_empty());
}

// ---------------------------------------------------------------------------------------------
// What the tools for agents say of a page

#[tokio::test]
async fn gives_the_passages_that_several_readers_highlighted_and_nothing_of_who_or_what_they_wrote() {
    let kit = Kit::new().await;
    let owner = kit.owner_token().await;
    let publish = |path: &'static str, content: &'static str| {
        kit.bearer(
            &owner,
            "/api/changes",
            Some(json!({ "message": "x", "publish": true, "edits": [{ "action": "write", "path": path, "content": content }] })),
        )
    };
    assert_eq!(publish("fees.md", "# Fees\n\nThe fee is one percent of the sale. It is charged at settlement.\n").await.status, 200);
    for name in ["Eva", "Bia", "Caio"] {
        let (_, token) = kit.create(name, Kind::Person, Role::Reader, None).await;
        let body =
            json!({ "path": "fees.md", "quote": "The fee is one percent of the sale.", "note": format!("a private note of {name}") });
        assert_eq!(kit.bearer(&token, "/api/highlights", Some(body)).await.status, 200);
    }
    // The tool `highlighted` of `/mcp` asks this of the view of the agent.
    let (reader, _) = kit.create("reader", Kind::Agent, Role::Reader, None).await;
    let view = view::of(&kit.state, reader).await.unwrap();
    let highlights = highlights::of(&kit.state);
    let answer = json!(highlights.shared(&view, "fees.md").await.unwrap());
    assert_eq!(
        answer,
        json!({ "path": "fees.md", "at_least": 3, "passages": [{ "quote": "The fee is one percent of the sale.", "readers": 3 }] })
    );
    assert_eq!(
        answer.to_string(),
        r#"{"path":"fees.md","at_least":3,"passages":[{"quote":"The fee is one percent of the sale.","readers":3}]}"#
    );
    for word in ["private note", "Eva", "Bia", "Caio"] {
        assert!(!answer.to_string().contains(word), "{word}");
    }
    assert_eq!(publish("flow.mmd", "flowchart LR\n  a --> b\n").await.status, 200);
    assert_eq!(json!(highlights.shared(&view, "flow.mmd").await.unwrap()), json!({ "path": "flow.mmd", "at_least": 3, "passages": [] }));
    let refused = highlights.shared(&view, "nothing.md").await.unwrap_err();
    assert_eq!((refused.status(), refused.to_string()), (404, "There is no document at `nothing.md`.".to_owned()));
}

// ---------------------------------------------------------------------------------------------
// The cases of `fixtures/server/highlights.json`, which the Node server wrote

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[derive(Deserialize)]
struct Text {
    html: String,
    text: String,
}

#[derive(Deserialize)]
struct Page {
    family: String,
    name: String,
    text: Option<String>,
    sha256: Option<String>,
    length: Option<usize>,
}

#[derive(Deserialize)]
struct Found {
    #[serde(flatten)]
    passage: Passage,
    start: usize,
    end: usize,
}

#[derive(Deserialize)]
struct Placed {
    text: String,
    path: String,
    input: Chosen,
    found: Option<Found>,
    refused: Option<(u16, String)>,
}

#[derive(Deserialize)]
struct Fixture {
    about: String,
    texts: Vec<Text>,
    pages: Vec<Page>,
    passages: Vec<Placed>,
}

fn fixture() -> Fixture {
    let fixture: Fixture = serde_json::from_str(&std::fs::read_to_string(written::fixtures().join("highlights.json")).unwrap()).unwrap();
    assert!(fixture.about.contains("apps/server/test/fixtures.highlights.test.ts"), "the fixture says how it was made");
    fixture
}

#[test]
fn reads_the_text_of_some_html_as_the_typescript_does() {
    let texts = fixture().texts;
    assert!(texts.len() >= 400);
    let wrong: Vec<String> = texts
        .iter()
        .filter(|one| text_of(&one.html) != one.text)
        .map(|one| format!("{:?}\n  Node: {:?}\n  Rust: {:?}", one.html, one.text, text_of(&one.html)))
        .collect();
    assert!(wrong.is_empty(), "{} of {} texts differ:\n{}", wrong.len(), texts.len(), wrong.join("\n"));
}

/// A page of `fixtures/markdown/`, and the documents that its links find.
#[derive(Deserialize)]
struct Drawn {
    name: String,
    content: String,
}

#[derive(Deserialize)]
struct Known {
    path: String,
    kind: DocumentKind,
    title: String,
    revision: i32,
}

#[derive(Deserialize)]
struct Family {
    documents: HashMap<String, Known>,
    cases: Vec<Drawn>,
}

#[tokio::test]
async fn reads_the_text_of_the_pages_of_the_fixtures_as_the_typescript_does() {
    let pages = fixture().pages;
    assert!(pages.len() >= 1500);
    let engine = Engine::new();
    let mut families: HashMap<String, Family> = HashMap::new();
    let mut wrong = Vec::new();
    for page in &pages {
        let family = families.entry(page.family.clone()).or_insert_with(|| {
            let file = root().join(format!("fixtures/markdown/pages-{}.json", page.family));
            serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
        });
        let case =
            family.cases.iter().find(|case| case.name == page.name).unwrap_or_else(|| panic!("{} has the page {}", page.family, page.name));
        let documents = &family.documents;
        let find = |target: &str| {
            documents.get(target).map(|known| Target {
                path: known.path.clone(),
                kind: known.kind,
                title: known.title.clone(),
                revision: known.revision,
            })
        };
        let text = text_of(&render_page(&engine, &case.content, &find, None, None).await.html);
        let same = match &page.text {
            Some(expected) => *expected == text,
            None => {
                let fingerprint = Sha256::digest(text.as_bytes()).iter().fold(String::new(), |mut hex, byte| {
                    let _ = write!(hex, "{byte:02x}");
                    hex
                });
                page.sha256.as_deref() == Some(&fingerprint) && page.length == Some(text.len())
            }
        };
        if !same {
            wrong.push(format!(
                "{}: {}\n  Node: {:?}\n  Rust: {:?}",
                page.family,
                page.name,
                page.text,
                text.chars().take(300).collect::<String>()
            ));
        }
    }
    assert!(wrong.is_empty(), "{} of {} pages differ:\n{}", wrong.len(), pages.len(), wrong.join("\n"));
}

#[test]
fn finds_a_passage_in_a_text_as_the_typescript_does() {
    let passages = fixture().passages;
    assert!(passages.len() >= 500);
    let mut wrong = Vec::new();
    for (at, one) in passages.iter().enumerate() {
        let answered = match passage_in(&one.text, &one.path, &one.input) {
            Ok(placed) => {
                json!({ "found": [placed.passage.quote, placed.passage.prefix, placed.passage.suffix, placed.stretch.start, placed.stretch.end] })
            }
            Err(Error::Wiki { status, message, .. }) => json!({ "refused": [status.as_u16(), message] }),
            Err(other) => panic!("passage {at} failed: {other}"),
        };
        let expected = match (&one.found, &one.refused) {
            (Some(found), _) => {
                json!({ "found": [found.passage.quote, found.passage.prefix, found.passage.suffix, found.start, found.end] })
            }
            (None, Some((status, message))) => json!({ "refused": [status, message] }),
            (None, None) => panic!("passage {at} has no answer"),
        };
        if answered != expected {
            wrong.push(format!(
                "passage {at}, {:?} in {:?}\n  Node: {expected}\n  Rust: {answered}",
                one.input,
                one.text.chars().take(80).collect::<String>()
            ));
        }
    }
    assert!(wrong.is_empty(), "{} of {} passages differ:\n{}", wrong.len(), passages.len(), wrong.join("\n"));
}

// ---------------------------------------------------------------------------------------------
// What keeps a highlight private, tried through the addresses

const SECRET: &str = "a note that only Bia reads";

/// Bia highlights a passage with a note, and two others highlight inside it. Answers the
/// number of the highlight of Bia.
async fn noted(world: &World) -> i64 {
    let body = json!({ "path": "Retries.md", "quote": "The issuer never retries.", "note": SECRET });
    let made = world.ask(BIA, "POST", "/api/highlights", Some(body)).await;
    assert_eq!(made.status, 200, "{}", made.text());
    made.json()["id"].as_i64().unwrap()
}

/// The highlights and the notes as the database holds them.
async fn kept(world: &World) -> Vec<(i32, i32, String, String)> {
    let rows = world.kit.db().query("select id, principal_id, quote, note from highlights order by id", &[]).await.unwrap();
    rows.iter().map(|row| (row.get("id"), row.get("principal_id"), row.get("quote"), row.get("note"))).collect()
}

#[tokio::test]
async fn another_person_the_owner_among_them_never_reads_changes_or_removes_a_highlight() {
    let world = world().await;
    let id = noted(&world).await;
    let before = kept(&world).await;
    for who in [ANA, CAIO, DAVI] {
        let seen = world.ask(who, "GET", "/api/highlights?path=Retries.md", None).await;
        assert_eq!((seen.status, seen.text().as_str()), (200, r#"{"mine":[],"least":3,"popular":[]}"#), "{who}");
        let all = world.ask(who, "GET", "/api/highlights", None).await;
        assert_eq!((all.status, all.text().as_str()), (200, "[]"), "{who}");
        let noted = world.ask(who, "POST", &format!("/api/highlights/{id}"), Some(json!({ "note": "mine now" }))).await;
        assert_eq!((noted.status, noted.error()), (404, format!("There is no highlight {id}.")), "{who}");
        let removed = world.ask(who, "DELETE", &format!("/api/highlights/{id}"), None).await;
        assert_eq!((removed.status, removed.error()), (404, format!("There is no highlight {id}.")), "{who}");
    }
    assert_eq!(kept(&world).await, before);
    // The same words highlighted by another person are another highlight, with no note.
    let own = world.ask(ANA, "POST", "/api/highlights", Some(json!({ "path": "Retries.md", "quote": "The issuer never retries." }))).await;
    assert_ne!(own.json()["id"].as_i64().unwrap(), id);
    let seen = world.ask(ANA, "GET", "/api/highlights?path=Retries.md", None).await.text();
    assert!(!seen.contains(SECRET) && !seen.contains("Bia"), "{seen}");
    assert_eq!(kept(&world).await[0], before[0]);
}

#[tokio::test]
async fn an_agent_has_no_highlights_and_reaches_nobody_elses() {
    let world = world().await;
    let id = noted(&world).await;
    let before = kept(&world).await;
    for (method, path, body) in [
        ("GET", "/api/highlights?path=Retries.md".to_owned(), None),
        ("GET", "/api/highlights".to_owned(), None),
        ("POST", "/api/highlights".to_owned(), Some(json!({ "path": "Retries.md", "quote": "issuer" }))),
    ] {
        let answer = world.ask(AGENT, method, &path, body).await;
        assert_eq!((answer.status, answer.error().as_str()), (403, "Only a person who signed in highlights."), "{method} {path}");
    }
    // The note and the removal name the one who asks, so an agent finds nothing there.
    let noted = world.ask(AGENT, "POST", &format!("/api/highlights/{id}"), Some(json!({ "note": "an agent was here" }))).await;
    assert_eq!((noted.status, noted.error()), (404, format!("There is no highlight {id}.")));
    assert_eq!(world.ask(AGENT, "DELETE", &format!("/api/highlights/{id}"), None).await.status, 404);
    assert_eq!(kept(&world).await, before);
    // What an agent is told of a page has a passage and a number, and nothing else.
    for who in [ANA, DAVI] {
        world
            .ask(
                who,
                "POST",
                "/api/highlights",
                Some(json!({ "path": "Retries.md", "quote": "issuer never retries", "note": "another secret" })),
            )
            .await;
    }
    let shared = json!(highlights::of(&world.kit.state).shared(&world.view(&world.agent).await, "Retries.md").await.unwrap()).to_string();
    assert_eq!(shared, r#"{"path":"Retries.md","at_least":3,"passages":[{"quote":"issuer never retries","readers":3}]}"#);
}

#[tokio::test]
async fn a_visitor_of_a_public_wiki_reaches_no_highlight() {
    let world = world().await;
    let id = noted(&world).await;
    for who in [ANA, DAVI] {
        world.ask(who, "POST", "/api/highlights", Some(json!({ "path": "Retries.md", "quote": "issuer never retries" }))).await;
    }
    let before = kept(&world).await;
    world.kit.principals().set_public(true).await.unwrap();
    // A visitor reads the page, and no address of the highlights.
    assert_eq!(world.kit.ask("GET", "/api/documents", "", None).await.status, 200);
    for (method, path, body) in [
        ("GET", "/api/highlights?path=Retries.md".to_owned(), None),
        ("GET", "/api/highlights".to_owned(), None),
        ("POST", "/api/highlights".to_owned(), Some(json!({ "path": "Retries.md", "quote": "issuer" }))),
        ("POST", format!("/api/highlights/{id}"), Some(json!({ "note": "a visitor was here" }))),
        ("DELETE", format!("/api/highlights/{id}"), None),
    ] {
        let answer = world.kit.ask(method, &path, "", body).await;
        assert_eq!((answer.status, answer.error().as_str()), (401, "Sign in first."), "{method} {path}");
        assert!(!answer.text().contains("retries"), "{method} {path}");
    }
    // Asked of the module, as the page of a document would ask for a visitor.
    let visitor = world.visitor().await;
    let highlights = highlights::of(&world.kit.state);
    assert_eq!(message(highlights.of(&visitor, "Retries.md").await), "Only a person who signed in highlights.");
    assert_eq!(message(highlights.all(&visitor).await), "Only a person who signed in highlights.");
    let user = Principal::visitor();
    assert_eq!(message(highlights.note(&user, i32::try_from(id).unwrap(), "x").await), format!("There is no highlight {id}."));
    assert_eq!(message(highlights.remove(&user, i32::try_from(id).unwrap()).await), format!("There is no highlight {id}."));
    assert_eq!(kept(&world).await, before);
}

#[tokio::test]
async fn a_reader_whose_folder_was_closed_reads_nothing_of_it_through_the_highlights() {
    let world = world().await;
    for who in [BIA, CAIO, DAVI] {
        let body = json!({ "path": "board/Plan.md", "quote": "The plan of the board is secret.", "note": "what I think of the plan" });
        assert_eq!(world.ask(who, "POST", "/api/highlights", Some(body)).await.status, 200);
    }
    let popular = world.ask(CAIO, "GET", "/api/highlights?path=board/Plan.md", None).await.json();
    assert_eq!(popular["popular"][0]["people"], 3);
    // The folder closes to everyone but Bia. Caio and Davi highlighted there.
    world.close("board", &[world.bia.id]).await;
    for who in [CAIO, DAVI] {
        for (method, path, body) in [
            ("GET", "/api/highlights?path=board/Plan.md", None),
            ("GET", "/api/highlights?path=board/Plan", None),
            ("GET", "/api/highlights?path=BOARD/plan.md", None),
            ("POST", "/api/highlights", Some(json!({ "path": "board/Plan.md", "quote": "plan of the board" }))),
        ] {
            let answer = world.ask(who, method, path, body).await;
            assert_eq!(answer.status, 404, "{method} {path}");
            assert!(answer.error().starts_with("There is no document at `"), "{}", answer.error());
            assert!(!answer.text().contains("secret"), "{}", answer.text());
        }
        // Their own highlights there leave the list of the whole wiki, words and notes.
        let all = world.ask(who, "GET", "/api/highlights", None).await;
        assert_eq!((all.status, all.text().as_str()), (200, "[]"));
    }
    // Bia still reads it, and what the three highlighted.
    let seen = world.ask(BIA, "GET", "/api/highlights?path=board/Plan.md", None).await.json();
    assert_eq!((seen["mine"].as_array().unwrap().len(), &seen["popular"][0]["people"]), (1, &json!(3)));
    assert_eq!(world.ask(BIA, "GET", "/api/highlights", None).await.json()[0]["path"], "board/Plan.md");
    // An agent that does not read the folder is told nothing of it either.
    let refused = highlights::of(&world.kit.state).shared(&world.view(&world.agent).await, "board/Plan.md").await.unwrap_err();
    assert_eq!((refused.status(), refused.to_string()), (404, "There is no document at `board/Plan.md`.".to_owned()));
}

#[tokio::test]
async fn what_everyone_sees_has_a_passage_and_a_number_and_nothing_of_a_person() {
    let world = world().await;
    for (who, quote, note) in [
        (ANA, "The issuer never retries.", "the note of Ana"),
        (BIA, "issuer never retries", "the note of Bia"),
        (DAVI, "never retries. After a refusal", "the note of Davi"),
    ] {
        world.ask(who, "POST", "/api/highlights", Some(json!({ "path": "Retries.md", "quote": quote, "note": note }))).await;
    }
    let seen = world.ask(CAIO, "GET", "/api/highlights?path=Retries.md", None).await;
    assert_eq!(
        seen.text(),
        r#"{"mine":[],"least":3,"popular":[{"quote":"never retries","prefix":"quirer retries once. The issuer ","suffix":". After a refusal, the acquirer ","people":3}]}"#
    );
    // Each of the three sees the same passage, and of the notes only their own.
    let mine = world.ask(BIA, "GET", "/api/highlights?path=Retries.md", None).await.text();
    assert!(mine.contains("the note of Bia") && !mine.contains("the note of Ana") && !mine.contains("the note of Davi"), "{mine}");
    for word in ["Ana", "Davi", "principal", "person"] {
        assert!(!mine.replace("the note of Bia", "").contains(word), "{word}: {mine}");
    }
    // Two people are not enough, whatever the installation asks for.
    world.ask(DAVI, "DELETE", &format!("/api/highlights/{}", kept(&world).await[2].0), None).await;
    assert_eq!(world.ask(CAIO, "GET", "/api/highlights?path=Retries.md", None).await.json()["popular"], json!([]));
    let two = Highlights::new(world.kit.db().clone(), 1);
    assert_eq!(json!(two.of(&world.view(&world.caio).await, "Retries.md").await.unwrap())["least"], 2);
}

// ---------------------------------------------------------------------------------------------
// The limits, and each refusal with its words

#[tokio::test]
async fn keeps_the_limits_of_a_passage_a_note_and_a_page() {
    let world = world().await;
    let long = "word ".repeat(600);
    world.wiki.write(&world.ana, "A long page", true, &[page_with("Long.md", &format!("# Long\n\n{long}\n"))]).await;
    let add = |body: Value| world.ask(BIA, "POST", "/api/highlights", Some(body));
    // 2,000 units of a passage are kept, and one more is refused.
    let most = long[..2000].trim_end();
    assert_eq!(add(json!({ "path": "Long.md", "quote": &long[..2000] })).await.status, 200);
    assert_eq!(kept(&world).await[0].2, most);
    let refused = add(json!({ "path": "Long.md", "quote": &long[..2001] })).await;
    assert_eq!((refused.status, refused.error().as_str()), (400, "A passage has up to 2,000 characters."));
    // What the address takes is checked before the page is read.
    for (body, said) in [
        (json!({ "path": "Long.md", "quote": "x".repeat(20_001) }), "Too big: expected string to have <=20000 characters"),
        (json!({ "path": "Long.md", "quote": "word", "prefix": "x".repeat(201) }), "Too big: expected string to have <=200 characters"),
        (json!({ "path": "Long.md", "quote": "word", "suffix": "x".repeat(201) }), "Too big: expected string to have <=200 characters"),
        (json!({ "quote": "word" }), "Invalid input: expected string, received undefined"),
        (json!({ "path": "Long.md" }), "Invalid input: expected string, received undefined"),
        (json!({ "path": "Long.md", "quote": "word", "note": 5 }), "Invalid input: expected string, received number"),
        (json!({ "path": "Long.md", "quote": "word", "prefix": null }), "Invalid input: expected string, received null"),
        (json!([]), "Invalid input: expected object, received array"),
    ] {
        let refused = add(body).await;
        assert_eq!((refused.status, refused.error()), (400, format!("The request is not valid: {said}")));
    }
    // A note of 2,000 units, counted as JavaScript counts, and of one more.
    let id = add(json!({ "path": "Retries.md", "quote": "issuer", "note": format!(" {} ", "😀".repeat(1000)) })).await.json()["id"]
        .as_i64()
        .unwrap();
    let address = format!("/api/highlights/{id}");
    let note = |note: String| world.ask(BIA, "POST", &address, Some(json!({ "note": note })));
    assert_eq!(note("é".repeat(2000)).await.status, 200);
    let refused = note(format!("{}x", "😀".repeat(1000))).await;
    assert_eq!((refused.status, refused.error().as_str()), (400, "A note has up to 2,000 characters."));
    let refused = add(json!({ "path": "Retries.md", "quote": "issuer", "note": "x".repeat(2001) })).await;
    assert_eq!((refused.status, refused.error().as_str()), (400, "A note has up to 2,000 characters."));
    // 500 highlights of one person in one page, and no more.
    let retries = world.wiki.read("Retries.md").await.id;
    world
        .kit
        .db()
        .execute(
            "insert into highlights (document_id, principal_id, quote) select $1, $2, 'words that left the page ' || n from generate_series(1, 499) n",
            &[&retries, &world.bia.id],
        )
        .await
        .unwrap();
    let refused = add(json!({ "path": "Retries.md", "quote": "acquirer" })).await;
    assert_eq!((refused.status, refused.error().as_str()), (409, "A person keeps up to 500 highlights in one page. Remove some first."));
    // The limit is of one person in one page: another page and another person are free.
    assert_eq!(add(json!({ "path": "Long.md", "quote": "word word word" })).await.status, 200);
    assert_eq!(world.ask(ANA, "POST", "/api/highlights", Some(json!({ "path": "Retries.md", "quote": "acquirer" }))).await.status, 200);
}

#[tokio::test]
async fn answers_each_address_as_the_typescript_does() {
    let world = world().await;
    let id = noted(&world).await;
    // A page, with the keys in their order.
    let seen = world.ask(BIA, "GET", "/api/highlights?path=Retries", None).await;
    let mine = &seen.json()["mine"][0];
    assert_eq!(mine.as_object().unwrap().keys().collect::<Vec<_>>(), ["id", "quote", "prefix", "suffix", "note", "created_at", "found"]);
    assert_eq!(seen.json().as_object().unwrap().keys().collect::<Vec<_>>(), ["mine", "least", "popular"]);
    assert!(mine["created_at"].as_str().unwrap().ends_with('Z'));
    // A diagram has no text to highlight, and its screen asks all the same.
    let diagram = world.ask(BIA, "GET", "/api/highlights?path=flow.mmd", None).await;
    assert_eq!((diagram.status, diagram.text().as_str()), (200, r#"{"mine":[],"popular":[],"least":3}"#));
    let nothing = world.ask(BIA, "GET", "/api/highlights?path=nothing.md", None).await;
    assert_eq!((nothing.status, nothing.error().as_str()), (404, "There is no document at `nothing.md`."));
    // The empty path is a path, and no path at all asks for the whole wiki.
    assert_eq!(world.ask(BIA, "GET", "/api/highlights?path=", None).await.status, 404);
    let all = world.ask(BIA, "GET", "/api/highlights", None).await.json();
    assert_eq!(all[0].as_object().unwrap().keys().collect::<Vec<_>>(), ["path", "title", "highlights"]);
    assert_eq!(all[0]["highlights"][0].as_object().unwrap().keys().collect::<Vec<_>>(), ["id", "quote", "note", "created_at"]);
    // The number in the address.
    for wrong in ["0", "x", "1.5", "2147483648", "-1"] {
        let refused = world.ask(BIA, "DELETE", &format!("/api/highlights/{wrong}"), None).await;
        assert_eq!((refused.status, refused.error()), (400, format!("`{wrong}` is not a number of the wiki.")));
    }
    // The body is read before the number.
    let refused = world.ask(BIA, "POST", "/api/highlights/x", Some(json!({}))).await;
    assert_eq!(refused.error(), "The request is not valid: Invalid input: expected string, received undefined");
    let refused = world.ask(BIA, "POST", "/api/highlights/x", Some(json!({ "note": "n" }))).await;
    assert_eq!(refused.error(), "`x` is not a number of the wiki.");
    // A note is kept without the spaces at its ends, and the empty note takes it away.
    assert_eq!(world.ask(BIA, "POST", &format!("/api/highlights/{id}"), Some(json!({ "note": "\u{feff} again \n" }))).await.text(), "{}");
    assert_eq!(kept(&world).await[0].3, "again");
    assert_eq!(world.ask(BIA, "POST", &format!("/api/highlights/{id}"), Some(json!({ "note": "  " }))).await.status, 200);
    assert_eq!(kept(&world).await[0].3, "");
    assert_eq!(world.ask(BIA, "DELETE", &format!("/api/highlights/{id}"), None).await.text(), "{}");
    assert_eq!(world.ask(BIA, "DELETE", &format!("/api/highlights/{id}"), None).await.status, 404);
    // A page that was deleted keeps its highlights, shows them, and takes no more.
    let made = world.ask(BIA, "POST", "/api/highlights", Some(json!({ "path": "board/Plan.md", "quote": "plan of the board" }))).await;
    assert_eq!(made.status, 200);
    world
        .wiki
        .write(
            &world.ana,
            "Remove",
            true,
            &[written::Edit { action: "delete", path: "board/Plan.md".to_owned(), new_path: None, content: None }],
        )
        .await;
    let refused = world.ask(BIA, "POST", "/api/highlights", Some(json!({ "path": "board/Plan.md", "quote": "secret" }))).await;
    assert_eq!((refused.status, refused.error().as_str()), (409, "`board/Plan.md` was deleted."));
    assert_eq!(world.ask(BIA, "GET", "/api/highlights?path=board/Plan.md", None).await.json()["mine"][0]["found"], true);
    assert_eq!(world.ask(BIA, "GET", "/api/highlights", None).await.text(), "[]");
    // A page that moved is found at the path it had, and the highlight goes with it.
    world.ask(BIA, "POST", "/api/highlights", Some(json!({ "path": "Retries.md", "quote": "issuer never retries" }))).await;
    world
        .wiki
        .write(
            &world.ana,
            "Move",
            true,
            &[written::Edit {
                action: "write",
                path: "Retries.md".to_owned(),
                new_path: Some("rules/Retries.md".to_owned()),
                content: None,
            }],
        )
        .await;
    for path in ["Retries.md", "rules/Retries.md"] {
        let seen = world.ask(BIA, "GET", &format!("/api/highlights?path={path}"), None).await.json();
        assert_eq!(seen["mine"][0]["quote"], "issuer never retries", "{path}");
    }
    assert_eq!(world.ask(BIA, "GET", "/api/highlights", None).await.json()[0]["path"], "rules/Retries.md");
}

#[tokio::test]
async fn counts_the_places_of_a_text_as_javascript_does() {
    let world = world().await;
    let content = "# Sorrisos\n\n😀😀 A compensação é à noite 😀, e a liquidação é de manhã 😀😀.\n";
    world.wiki.write(&world.ana, "Smiles", true, &[page_with("Sorrisos.md", content)]).await;
    let body = json!({ "path": "Sorrisos.md", "quote": "é à noite 😀, e a liquidação" });
    assert_eq!(world.ask(BIA, "POST", "/api/highlights", Some(body)).await.status, 200);
    let mine = world.ask(BIA, "GET", "/api/highlights?path=Sorrisos.md", None).await.json()["mine"][0].clone();
    // Thirty-two units before and after, as the screens count them: an emoji is two.
    assert_eq!(mine["prefix"], "Sorrisos 😀😀 A compensação ");
    assert_eq!(mine["suffix"], " é de manhã 😀😀.");
    assert_eq!(mine["found"], true);
}
