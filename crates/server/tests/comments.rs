//! The comments of a document: `apps/server/test/comments.test.ts`, one test for one, and
//! then what the TypeScript tests leave out, through the addresses that a browser calls.
//!
//! The tests of the TypeScript ask the module with a wiki that tells nobody, and so do the
//! first three here. The others ask the four addresses: what each one answers, with its keys
//! in their order, each refusal with its words, who may resolve and remove, a text that is
//! made to break out of the page, and that a comment made through an address tells the
//! notices. The comments on a passage and the mentions are in `tests/highlights.rs`, as in the
//! TypeScript.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;
mod written;

use kit::{Answer, Kit};
use lonely_wiki_server::comments::{Comments, NewComment, may_comment};
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::errors::Result;
use lonely_wiki_server::notices::{self, Only};
use lonely_wiki_server::principals::{Kind, Mode, Principal, Role};
use lonely_wiki_server::view::View;
use lonely_wiki_server::wiki::{EditInput, Submit};
use serde_json::{Value, json};
use written::{Written, page_with};

/// What `beforeEach` of `comments.test.ts` makes.
struct World {
    /// Dropping it closes the database of the test.
    kit: Kit,
    wiki: Written,
    comments: Comments,
    ana: View,
    leo: View,
    agent: View,
    mute: View,
}

async fn world() -> World {
    let kit = Kit::new().await;
    let wiki = Written::new(&kit);
    let comments = Comments::new(kit.db().clone());
    let mut views = Vec::new();
    for (name, kind, role) in [
        ("Ana", Kind::Person, Role::Owner),
        ("Leo", Kind::Person, Role::Reader),
        ("claude", Kind::Agent, Role::Proposer),
        ("bot", Kind::Agent, Role::Reader),
    ] {
        views.push(View::new(wiki.wiki(), kit.create(name, kind, role, None).await.0, Vec::new()));
    }
    let [ana, leo, agent, mute]: [View; 4] = views.try_into().ok().unwrap();
    ana.submit(Submit { message: "x".to_owned(), publish: true, edits: vec![EditInput::write("a.md", "a", None)] }).await.unwrap();
    World { kit, wiki, comments, ana, leo, agent, mute }
}

fn new(path: &str, text: &str, reply_to: Option<i32>) -> NewComment {
    NewComment { path: path.to_owned(), text: text.to_owned(), reply_to: reply_to.map(i64::from), passage: None }
}

fn message(result: Result<impl std::fmt::Debug>) -> String {
    result.unwrap_err().to_string()
}

#[tokio::test]
async fn keeps_a_conversation_until_it_is_resolved_and_opens_it_again_with_an_answer() {
    let World { kit: _kit, comments, ana, leo, agent, .. } = world().await;
    let id = comments.add(&leo, &new("a", " Is this right? ", None)).await.unwrap();
    let reply = comments.add(&agent, &new("a.md", "Yes", Some(id))).await.unwrap();
    // An answer to an answer stays in the one conversation.
    comments.add(&ana, &new("a.md", "Thanks", Some(reply))).await.unwrap();
    let list = comments.of(&leo, "a.md").await.unwrap();
    let said: Vec<(&str, Option<i32>, &str)> = list.iter().map(|one| (one.author.as_str(), one.parent, one.text.as_str())).collect();
    assert_eq!(said, [("Leo", None, "Is this right?"), ("claude", Some(id), "Yes"), ("Ana", Some(id), "Thanks")]);
    let open = comments.open(&leo).await.unwrap();
    assert_eq!(open.iter().map(|one| (one.path.as_str(), one.replies)).collect::<Vec<_>>(), [("a.md", 2)]);
    assert!(message(comments.resolve(&agent, id, true).await).contains("author of the comment or an editor"));
    assert!(message(comments.resolve(&ana, reply, true).await).contains("first comment"));
    comments.resolve(&leo, id, true).await.unwrap();
    assert!(comments.open(&ana).await.unwrap().is_empty());
    assert_eq!(comments.of(&ana, "a.md").await.unwrap()[0].resolved_by.as_deref(), Some("Leo"));
    comments.add(&agent, &new("a.md", "One more thing", Some(id))).await.unwrap();
    assert_eq!(comments.open(&ana).await.unwrap().len(), 1);
}

#[tokio::test]
async fn follows_a_document_that_moves_and_stays_closed_with_its_folder() {
    let World { kit: _kit, wiki, comments, ana, leo, .. } = world().await;
    let id = comments.add(&ana, &new("a.md", "x", None)).await.unwrap();
    let revision = wiki.read("a.md").await.revision;
    let moved = EditInput { new_path: Some("shut/a.md".to_owned()), content: None, ..EditInput::write("a.md", "", Some(revision)) };
    ana.submit(Submit { message: "x".to_owned(), publish: true, edits: vec![moved] }).await.unwrap();
    assert_eq!(comments.of(&ana, "shut/a.md").await.unwrap().len(), 1);
    let out = View::new(wiki.wiki(), leo.user().clone(), vec!["shut/".to_owned()]);
    assert!(comments.open(&out).await.unwrap().is_empty());
    assert!(message(comments.of(&out, "shut/a.md").await).contains("no document"));
    assert!(message(comments.add(&out, &new("shut/a.md", "x", None)).await).contains("no document"));
    assert!(message(comments.resolve(&out, id, true).await).contains("no comment"));
}

#[tokio::test]
async fn lets_the_author_remove_a_comment_without_answers_and_an_agent_that_only_reads_say_nothing() {
    let World { kit: _kit, comments, ana, leo, agent, mute, .. } = world().await;
    let id = comments.add(&leo, &new("a.md", "x", None)).await.unwrap();
    assert!(message(comments.remove(&agent, id).await).contains("removes it"));
    let reply = comments.add(&ana, &new("a.md", "y", Some(id))).await.unwrap();
    assert!(message(comments.remove(&leo, id).await).contains("has answers"));
    comments.remove(&ana, reply).await.unwrap();
    comments.remove(&leo, id).await.unwrap();
    assert!(comments.of(&ana, "a.md").await.unwrap().is_empty());
    assert!(message(comments.add(&mute, &new("a.md", "x", None)).await).contains("does not comment"));
    assert!(message(comments.add(&leo, &new("a.md", "  ", None)).await).contains("1 to 10,000"));
    assert!(message(comments.add(&leo, &new("a.md", "x", Some(999))).await).contains("no comment 999"));
}

// ---------------------------------------------------------------------------------------------
// The four addresses

/// A wiki with people of each role, an agent of each kind, and their tokens.
struct Asked {
    kit: Kit,
    wiki: Written,
    people: Vec<(Principal, String)>,
}

const ANA: usize = 0;
const BIA: usize = 1;
const DAVI: usize = 2;
const CAIO: usize = 3;
const AGENT: usize = 4;
const MUTE: usize = 5;

async fn asked() -> Asked {
    let kit = Kit::new().await;
    let mut people = Vec::new();
    for (name, kind, role, email) in [
        ("Ana Lima", Kind::Person, Role::Owner, Some("ana@example.com")),
        ("Bia Reis", Kind::Person, Role::Editor, Some("bia@example.com")),
        ("Davi", Kind::Person, Role::Proposer, Some("davi@example.com")),
        ("Caio Sá", Kind::Person, Role::Reader, Some("caio@example.com")),
        ("claude", Kind::Agent, Role::Proposer, None),
        ("bot", Kind::Agent, Role::Reader, None),
    ] {
        people.push(kit.create(name, kind, role, email).await);
    }
    let wiki = Written::new(&kit);
    let pages = [
        page_with("Home.md", "# Welcome\n\nThe acquirer retries once. The issuer never retries.\n"),
        page_with("guides/Retries.md", "# Retries\n\nOnce.\n"),
        page_with("board/Plan.md", "# Plan\n\nThe plan of the board is secret.\n"),
        page_with("flow.mmd", "flowchart LR\n  a --> b\n"),
    ];
    wiki.write(&people[ANA].0, "Start", true, &pages).await;
    Asked { kit, wiki, people }
}

impl Asked {
    async fn ask(&self, who: usize, method: &str, path: &str, body: Option<Value>) -> Answer {
        self.kit.bearer_as(method, &self.people[who].1, path, body).await
    }

    /// Comments, and gives the number of the comment.
    async fn comment(&self, who: usize, body: Value) -> i64 {
        let made = self.ask(who, "POST", "/api/comments", Some(body)).await;
        assert_eq!(made.status, 200, "{}", made.text());
        made.json()["id"].as_i64().unwrap()
    }

    async fn list(&self, who: usize, path: &str) -> Value {
        let list = self.ask(who, "GET", &format!("/api/comments?path={path}"), None).await;
        assert_eq!(list.status, 200, "{}", list.text());
        list.json()
    }

    async fn told(&self, who: usize) -> Vec<String> {
        let person = &self.people[who].0;
        let hidden = self.kit.principals().hidden(person).await.unwrap();
        let list = notices::of(&self.kit.state).of(person, &hidden, Only::All).await.unwrap();
        list.iter()
            .map(|one| format!("{} {} by {}", one.kind, one.path.as_deref().unwrap_or("null"), one.by.as_deref().unwrap_or("null")))
            .collect()
    }
}

#[tokio::test]
async fn answers_the_comments_of_a_document_with_the_keys_in_their_order_and_each_text_drawn() {
    let asked = asked().await;
    let first = asked.comment(CAIO, json!({ "path": "Home", "text": "  Is **this** right, @Ana Lima? See [[Retries]].  ", "passage": { "quote": "issuer never retries" } })).await;
    let reply = asked
        .comment(
            AGENT,
            json!({ "path": "home.md", "text": "Yes.[^1]\n\n[^1]: Since 2024.", "reply_to": first, "passage": { "quote": "acquirer" } }),
        )
        .await;
    let list = asked.list(CAIO, "Home.md").await;
    let keys: Vec<&String> = list[0].as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        [
            "id",
            "parent",
            "author",
            "author_kind",
            "text",
            "created_at",
            "resolved_by",
            "resolved_at",
            "passage",
            "may_resolve",
            "may_remove",
            "html"
        ]
    );
    assert_eq!(
        json!([
            list[0]["id"],
            list[0]["parent"],
            list[0]["author"],
            list[0]["author_kind"],
            list[0]["text"],
            list[0]["resolved_by"],
            list[0]["resolved_at"]
        ]),
        json!([first, null, "Caio Sá", "person", "Is **this** right, @Ana Lima? See [[Retries]].", null, null])
    );
    assert_eq!(list[0]["passage"], json!({ "quote": "issuer never retries", "prefix": " The acquirer retries once. The ", "suffix": "." }));
    assert_eq!(
        list[0]["passage"].to_string(),
        r#"{"quote":"issuer never retries","prefix":" The acquirer retries once. The ","suffix":"."}"#
    );
    assert!(list[0]["created_at"].as_str().unwrap().ends_with('Z'));
    // The text is drawn as a page is, with the link of the wiki and the person named.
    assert_eq!(
        list[0]["html"],
        "<p>Is <strong>this</strong> right, <span class=\"mention\">@Ana Lima</span>? See <a href=\"/w/guides/Retries.md\" data-kind=\"page\">Retries</a>.</p>\n"
    );
    // An answer is about what its conversation is about, and its footnote has its own anchor.
    assert_eq!(
        json!([list[1]["id"], list[1]["parent"], list[1]["author"], list[1]["author_kind"], list[1]["passage"]]),
        json!([reply, first, "claude", "agent", null])
    );
    let html = list[1]["html"].as_str().unwrap();
    assert!(
        html.contains(&format!("<li id=\"fn-c{reply}-1\""))
            && html.contains(&format!("<a href=\"#fn-c{reply}-1\" id=\"fnref-c{reply}-1\">")),
        "{html}"
    );
    // Who may do what is said to each one who asks.
    let may = |list: &Value| json!([list[0]["may_resolve"], list[0]["may_remove"], list[1]["may_resolve"], list[1]["may_remove"]]);
    assert_eq!(may(&list), json!([true, false, false, false]));
    assert_eq!(may(&asked.list(AGENT, "Home.md").await), json!([false, false, false, true]));
    assert_eq!(may(&asked.list(BIA, "Home.md").await), json!([true, false, false, false]));
    assert_eq!(may(&asked.list(ANA, "Home.md").await), json!([true, false, false, true]));
    assert_eq!(may(&asked.list(MUTE, "Home.md").await), json!([false, false, false, false]));
    // No path is the empty path, which no document has.
    for path in ["/api/comments", "/api/comments?path=", "/api/comments?path=nothing.md"] {
        let nothing = asked.ask(CAIO, "GET", path, None).await;
        assert_eq!(nothing.status, 404, "{path}");
        assert!(nothing.error().starts_with("There is no document at `"), "{}", nothing.error());
    }
    assert_eq!(asked.ask(CAIO, "GET", "/api/comments?path=flow.mmd", None).await.text(), "[]");
}

#[tokio::test]
async fn shows_a_text_made_to_break_out_of_the_page_as_the_text_it_is() {
    let asked = asked().await;
    let hostile = [
        "<script>alert(1)</script>",
        "<img src=x onerror=alert(1)>",
        "</p></div><script src=//evil.example/x.js></script>",
        "[click](javascript:alert(1))",
        "[click](JaVaScRiPt:alert(1))",
        "[click](data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==)",
        "[click](vbscript:msgbox(1))",
        "![x](javascript:alert(1))",
        "<a href=\"javascript:alert(1)\">x</a>",
        "<svg onload=alert(1)>",
        "<iframe srcdoc=\"<script>alert(1)</script>\"></iframe>",
        "<style>*{display:none}</style>",
        "<span style=\"position:fixed;inset:0\">over the page</span>",
        "<!-- a comment --><b>bold</b>",
        "&lt;script&gt;alert(1)&lt;/script&gt;",
        "&#60;script&#62;alert(1)&#60;/script&#62;",
        "```\n</code></pre><script>alert(1)</script>\n```",
        "```\"><script>alert(1)</script>\ncode\n```",
        "`<script>alert(1)</script>`",
        "[[Retries|<script>alert(1)</script>]]",
        "[[Nothing\"><script>alert(1)</script>]]",
        "![[x\" onerror=\"alert(1).png]]",
        "[x](https://example.com/\"onmouseover=\"alert(1))",
        "[x](<https://example.com/\" onmouseover=\"alert(1)>)",
        "[x](https://example.com \"a\\\" onmouseover=\\\"alert(1)\")",
        "<https://example.com/\"onmouseover=\"alert(1)>",
        "https://example.com/?q=\"><script>alert(1)</script>",
        "@Ana Lima<script>alert(1)</script>",
        "$\\href{javascript:alert(1)}{x}$",
        "$$\\htmlData{x=\"><script>alert(1)</script>}{y}$$",
        "[^a]\n\n[^a]: <script>alert(1)</script>",
        "# <script>alert(1)</script>",
        "| a |\n|---|\n| <script>alert(1)</script> |",
        "- [ ] <input onfocus=alert(1) autofocus>",
        "a\u{2028}<script>alert(1)</script>\u{2029}b",
    ];
    for text in hostile {
        asked.comment(DAVI, json!({ "path": "Home.md", "text": text })).await;
    }
    let list = asked.list(CAIO, "Home.md").await;
    assert_eq!(list.as_array().unwrap().len(), hostile.len());
    for (one, text) in list.as_array().unwrap().iter().zip(hostile) {
        assert_eq!(one["text"], text.trim());
        let html = one["html"].as_str().unwrap();
        // A tag that the comment wrote is text: its `<` is drawn as `&lt;`.
        if text.contains("<s") || text.contains("<i") || text.contains("<a ") || text.contains("<b>") || text.contains("<!--") {
            assert!(html.contains("&lt;"), "{text:?} drew {html}");
        }
        // No tag that the comment wrote is a tag of the page, no tag has an attribute that
        // runs a script, and no address does.
        for (name, attributes) in tags(html) {
            assert!(DRAWN.contains(&name.as_str()), "{text:?} drew <{name}>: {html}");
            for (attribute, value) in attributes {
                // Only a formula has a style, and KaTeX wrote it.
                let styled = attribute == "style" && !(name == "span" && html.contains("class=\"katex"));
                assert!(!attribute.starts_with("on") && attribute != "srcdoc" && !styled, "{text:?} drew {attribute}=: {html}");
                if attribute == "href" || attribute == "src" {
                    let address = value.trim().to_lowercase();
                    assert!(
                        ["/", "#", "https://", "http://", "mailto:"].iter().any(|start| address.starts_with(start)),
                        "{text:?} drew the address {value}: {html}"
                    );
                }
            }
        }
    }
}

/// The tags that the text of a comment may draw. KaTeX draws a formula with `span` and the
/// tags of MathML.
const DRAWN: [&str; 38] = [
    "p",
    "a",
    "span",
    "code",
    "pre",
    "em",
    "strong",
    "h1",
    "table",
    "thead",
    "tbody",
    "tr",
    "th",
    "td",
    "ul",
    "ol",
    "li",
    "input",
    "sup",
    "section",
    "hr",
    "br",
    "math",
    "semantics",
    "mrow",
    "mi",
    "mo",
    "mn",
    "mtext",
    "annotation",
    "img",
    "blockquote",
    "div",
    "del",
    "msup",
    "mstyle",
    "mspace",
    "s",
];

/// The tags that open in some HTML, each with its attributes: every value is in double
/// quotes, as the Markdown of the wiki writes it.
fn tags(html: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut found = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        if rest.starts_with('/') {
            continue;
        }
        let end = rest.find(|character: char| character.is_whitespace() || character == '>' || character == '/').unwrap_or(rest.len());
        let name = rest[..end].to_lowercase();
        rest = &rest[end..];
        let mut attributes = Vec::new();
        loop {
            rest = rest.trim_start();
            if rest.is_empty() || rest.starts_with('>') || rest.starts_with("/>") {
                break;
            }
            let end = rest.find(|character: char| character.is_whitespace() || character == '=' || character == '>').unwrap_or(rest.len());
            let attribute = rest[..end].to_lowercase();
            rest = &rest[end..];
            let mut value = String::new();
            if let Some(after) = rest.strip_prefix('=') {
                let after = after.strip_prefix('"').unwrap_or_else(|| panic!("an attribute without quotes in {html}"));
                let close = after.find('"').unwrap_or_else(|| panic!("a quote that never closes in {html}"));
                value = after[..close].to_owned();
                rest = &after[close + 1..];
            }
            attributes.push((attribute, value));
        }
        found.push((name, attributes));
    }
    found
}

#[tokio::test]
async fn refuses_each_wrong_request_with_its_words() {
    let asked = asked().await;
    let first = asked.comment(CAIO, json!({ "path": "Home.md", "text": "first" })).await;
    let other = asked.comment(CAIO, json!({ "path": "guides/Retries.md", "text": "elsewhere" })).await;
    let post = |who: usize, body: Value| asked.ask(who, "POST", "/api/comments", Some(body));
    for (body, said) in [
        (json!({}), "Invalid input: expected string, received undefined"),
        (json!({ "path": "Home.md" }), "Invalid input: expected string, received undefined"),
        (json!({ "path": 5, "text": "x" }), "Invalid input: expected string, received number"),
        (json!({ "path": "Home.md", "text": null }), "Invalid input: expected string, received null"),
        (json!({ "path": "Home.md", "text": "x", "reply_to": "1" }), "Invalid input: expected number, received string"),
        (json!({ "path": "Home.md", "text": "x", "reply_to": 1.5 }), "Invalid input: expected int, received number"),
        (json!({ "path": "Home.md", "text": "x", "passage": "words" }), "Invalid input: expected object, received string"),
        (json!({ "path": "Home.md", "text": "x", "passage": {} }), "Invalid input: expected string, received undefined"),
        (
            json!({ "path": "Home.md", "text": "x", "passage": { "quote": "x".repeat(20_001) } }),
            "Too big: expected string to have <=20000 characters",
        ),
        (
            json!({ "path": "Home.md", "text": "x", "passage": { "quote": "x", "prefix": "x".repeat(201) } }),
            "Too big: expected string to have <=200 characters",
        ),
        (json!([]), "Invalid input: expected object, received array"),
        (json!("text"), "Invalid input: expected object, received string"),
    ] {
        let refused = post(CAIO, body).await;
        assert_eq!((refused.status, refused.error()), (400, format!("The request is not valid: {said}")));
    }
    let refused = asked
        .kit
        .send(
            "POST",
            "/api/comments",
            &[("content-type", "application/json"), ("authorization", &format!("Bearer {}", asked.people[CAIO].1))],
            Some("{".to_owned()),
        )
        .await;
    assert_eq!((refused.status, refused.error().as_str()), (400, "The request is not JSON."));
    for (who, body, status, said) in [
        (MUTE, json!({ "path": "Home.md", "text": "x" }), 403, "bot reads, and does not comment.".to_owned()),
        // Who may not comment is refused before anything is said of the document.
        (MUTE, json!({ "path": "nothing.md", "text": "" }), 403, "bot reads, and does not comment.".to_owned()),
        (CAIO, json!({ "path": "Home.md", "text": " \n\u{feff} " }), 400, "A comment needs 1 to 10,000 characters.".to_owned()),
        (CAIO, json!({ "path": "Home.md", "text": "x".repeat(10_001) }), 400, "A comment needs 1 to 10,000 characters.".to_owned()),
        (CAIO, json!({ "path": "Home.md", "text": "😀".repeat(5001) }), 400, "A comment needs 1 to 10,000 characters.".to_owned()),
        (CAIO, json!({ "path": "nothing.md", "text": "x" }), 404, "There is no document at `nothing.md`.".to_owned()),
        (CAIO, json!({ "path": "Home.md", "text": "x", "reply_to": 999 }), 404, "There is no comment 999 on `Home.md`.".to_owned()),
        (CAIO, json!({ "path": "Home.md", "text": "x", "reply_to": -1 }), 404, "There is no comment -1 on `Home.md`.".to_owned()),
        // A comment of another document is not answered here.
        (CAIO, json!({ "path": "home", "text": "x", "reply_to": other }), 404, format!("There is no comment {other} on `Home.md`.")),
        (
            CAIO,
            json!({ "path": "Home.md", "text": "x", "passage": { "quote": "nothing like this" } }),
            400,
            "These words are not in the text of `Home.md`. The page may have changed: open it again.".to_owned(),
        ),
        (CAIO, json!({ "path": "Home.md", "text": "x", "passage": { "quote": "  " } }), 400, "Select the words to highlight.".to_owned()),
        (
            CAIO,
            json!({ "path": "flow.mmd", "text": "x", "passage": { "quote": "a" } }),
            400,
            "Only the text of a page is highlighted, and `flow.mmd` is not a page.".to_owned(),
        ),
    ] {
        let refused = post(who, body.clone()).await;
        assert_eq!((refused.status, refused.error()), (status, said), "{body}");
    }
    // The longest comment, a reply that names nothing, and a passage that an answer leaves out.
    assert_eq!(post(CAIO, json!({ "path": "Home.md", "text": format!(" {} ", "é".repeat(10_000)) })).await.status, 200);
    assert_eq!(post(CAIO, json!({ "path": "Home.md", "text": "x", "reply_to": 0, "passage": null })).await.status, 200);
    assert_eq!(post(CAIO, json!({ "path": "Home.md", "text": "x", "reply_to": null })).await.status, 200);
    assert_eq!(
        post(CAIO, json!({ "path": "Home.md", "text": "x", "reply_to": first, "passage": { "quote": "not in the page" } })).await.status,
        200
    );
    // A number that the database does not hold fails as it does in the TypeScript.
    let failed = post(CAIO, json!({ "path": "Home.md", "text": "x", "reply_to": 10_000_000_000_i64 })).await;
    assert_eq!((failed.status, failed.error().as_str()), (500, "The wiki failed to answer. The error is in its log."));
    // A document that was deleted keeps its comments, and takes no more.
    asked
        .wiki
        .write(
            &asked.people[ANA].0,
            "Remove",
            true,
            &[written::Edit { action: "delete", path: "guides/Retries.md".to_owned(), new_path: None, content: None }],
        )
        .await;
    let refused = post(CAIO, json!({ "path": "guides/Retries.md", "text": "x" })).await;
    assert_eq!((refused.status, refused.error().as_str()), (409, "`guides/Retries.md` was deleted."));
    assert_eq!(asked.list(CAIO, "guides/Retries.md").await[0]["text"], "elsewhere");
    // The body of a resolution is read before the number, and the number as every number.
    let asked = &asked;
    let resolve = |who: usize, id: String, body: Value| async move {
        asked.ask(who, "POST", &format!("/api/comments/{id}/resolve"), Some(body)).await
    };
    let refused = resolve(CAIO, "x".to_owned(), json!({})).await;
    assert_eq!(refused.error(), "The request is not valid: Invalid input: expected boolean, received undefined");
    let refused = resolve(CAIO, first.to_string(), json!({ "resolved": "yes" })).await;
    assert_eq!(refused.error(), "The request is not valid: Invalid input: expected boolean, received string");
    for wrong in ["x", "0", "1.5", "2147483648"] {
        let refused = resolve(CAIO, wrong.to_owned(), json!({ "resolved": true })).await;
        assert_eq!((refused.status, refused.error()), (400, format!("`{wrong}` is not a number of the wiki.")));
        let refused = asked.ask(CAIO, "DELETE", &format!("/api/comments/{wrong}"), None).await;
        assert_eq!((refused.status, refused.error()), (400, format!("`{wrong}` is not a number of the wiki.")));
    }
    for (method, path, body) in
        [("POST", "/api/comments/999/resolve", Some(json!({ "resolved": true }))), ("DELETE", "/api/comments/999", None)]
    {
        let refused = asked.ask(CAIO, method, path, body).await;
        assert_eq!((refused.status, refused.error().as_str()), (404, "There is no comment 999."));
    }
}

#[tokio::test]
async fn lets_the_author_and_a_person_who_edits_resolve_and_the_author_and_the_owner_remove() {
    let asked = asked().await;
    let first = asked.comment(DAVI, json!({ "path": "Home.md", "text": "Why once?" })).await;
    let reply = asked.comment(AGENT, json!({ "path": "Home.md", "text": "The scheme says so.", "reply_to": first })).await;
    let asked = &asked;
    let resolve = |who: usize, id: i64, resolved: bool| async move {
        asked.ask(who, "POST", &format!("/api/comments/{id}/resolve"), Some(json!({ "resolved": resolved }))).await
    };
    // A reader, and an agent whatever its role, resolve only what they wrote.
    for who in [CAIO, AGENT, MUTE] {
        let refused = resolve(who, first, true).await;
        assert_eq!((refused.status, refused.error().as_str()), (403, "The author of the comment or an editor resolves it."));
    }
    let refused = resolve(ANA, reply, true).await;
    assert_eq!((refused.status, refused.error().as_str()), (400, "Resolve the first comment of the conversation."));
    assert_eq!(resolve(BIA, first, true).await.text(), "{}");
    let list = asked.list(CAIO, "Home.md").await;
    assert_eq!(list[0]["resolved_by"], "Bia Reis");
    assert!(list[0]["resolved_at"].as_str().unwrap().ends_with('Z'));
    // It opens again, by the author this time, and closes, and an answer opens it.
    assert_eq!(resolve(DAVI, first, false).await.status, 200);
    assert_eq!(
        json!([asked.list(CAIO, "Home.md").await[0]["resolved_by"], asked.list(CAIO, "Home.md").await[0]["resolved_at"]]),
        json!([null, null])
    );
    assert_eq!(resolve(DAVI, first, true).await.status, 200);
    assert_eq!(asked.list(CAIO, "Home.md").await[0]["resolved_by"], "Davi");
    let again = asked.comment(CAIO, json!({ "path": "Home.md", "text": "Still?", "reply_to": reply })).await;
    let list = asked.list(CAIO, "Home.md").await;
    assert_eq!(json!([list[0]["resolved_by"], list[2]["id"], list[2]["parent"]]), json!([null, again, first]));
    // Removing: not a comment with answers, not the comment of another, except for the owner.
    let remove = |who: usize, id: i64| async move { asked.ask(who, "DELETE", &format!("/api/comments/{id}"), None).await };
    let refused = remove(DAVI, first).await;
    assert_eq!((refused.status, refused.error().as_str()), (409, "The comment has answers. Resolve the conversation instead."));
    for who in [BIA, DAVI, CAIO, MUTE] {
        let refused = remove(who, reply).await;
        assert_eq!((refused.status, refused.error().as_str()), (403, "The author of the comment or the owner removes it."));
    }
    assert_eq!(remove(AGENT, reply).await.text(), "{}");
    assert_eq!(remove(ANA, again).await.status, 200);
    assert_eq!(remove(DAVI, first).await.status, 200);
    assert_eq!(remove(DAVI, first).await.status, 404);
    assert_eq!(asked.list(CAIO, "Home.md").await, json!([]));
}

#[tokio::test]
async fn keeps_the_comments_of_a_closed_folder_from_whoever_does_not_read_it() {
    let asked = asked().await;
    let secret = asked
        .comment(BIA, json!({ "path": "board/Plan.md", "text": "The board meets on Friday.", "passage": { "quote": "plan of the board" } }))
        .await;
    let mine = asked.comment(CAIO, json!({ "path": "board/Plan.md", "text": "What I asked before the folder closed." })).await;
    asked.kit.principals().close("board", &[asked.people[BIA].0.id], &[], Mode::Read).await.unwrap();
    // Davi proposes, Caio reads, the agent proposes: none of them reads the folder now.
    for who in [DAVI, CAIO, AGENT] {
        for (method, path, body) in [
            ("GET", "/api/comments?path=board/Plan.md".to_owned(), None),
            ("GET", "/api/comments?path=BOARD/plan".to_owned(), None),
            ("POST", "/api/comments".to_owned(), Some(json!({ "path": "board/Plan.md", "text": "x" }))),
            ("POST", "/api/comments".to_owned(), Some(json!({ "path": "board/Plan.md", "text": "x", "reply_to": secret }))),
            ("POST", "/api/comments".to_owned(), Some(json!({ "path": "board/Plan.md", "text": "x", "passage": { "quote": "secret" } }))),
        ] {
            let refused = asked.ask(who, method, &path, body).await;
            assert_eq!(refused.status, 404, "{method} {path}");
            assert!(refused.error().starts_with("There is no document at `"), "{}", refused.error());
            assert!(!refused.text().contains("Friday") && !refused.text().contains("secret"), "{}", refused.text());
        }
        // Not even their own comment there, and never by its number.
        for id in [secret, mine] {
            for (method, path, body) in [
                ("POST", format!("/api/comments/{id}/resolve"), Some(json!({ "resolved": true }))),
                ("DELETE", format!("/api/comments/{id}"), None),
            ] {
                let refused = asked.ask(who, method, &path, body).await;
                assert_eq!((refused.status, refused.error()), (404, format!("There is no comment {id}.")), "{method} {path}");
            }
        }
        // A comment of the folder is not answered from a document that they read.
        let refused = asked.ask(who, "POST", "/api/comments", Some(json!({ "path": "Home.md", "text": "x", "reply_to": secret }))).await;
        assert_eq!((refused.status, refused.error()), (404, format!("There is no comment {secret} on `Home.md`.")));
    }
    let kept: i64 = asked.kit.db().one("select count(*) from comments", &[]).await.unwrap().get(0);
    assert_eq!(kept, 2);
    // What `/api/upkeep` says of the comments that wait leaves the folder out too.
    assert_eq!(asked.ask(CAIO, "GET", "/api/upkeep", None).await.json()["comments"], json!([]));
    let open = asked.ask(BIA, "GET", "/api/upkeep", None).await.json()["comments"].clone();
    assert_eq!(open[1].as_object().unwrap().keys().collect::<Vec<_>>(), ["id", "path", "title", "author", "text", "created_at", "replies"]);
    assert_eq!(
        json!([
            open[0]["id"],
            open[0]["author"],
            open[1]["id"],
            open[1]["path"],
            open[1]["title"],
            open[1]["author"],
            open[1]["text"],
            open[1]["replies"]
        ]),
        json!([mine, "Caio Sá", secret, "board/Plan.md", "Plan", "Bia Reis", "The board meets on Friday.", 0])
    );
    // Bia reads it all, and so does the owner, from whom no folder closes. A visitor of a
    // public wiki is asked to sign in.
    for who in [BIA, ANA] {
        assert_eq!(asked.list(who, "board/Plan.md").await.as_array().unwrap().len(), 2);
    }
    asked.kit.principals().set_public(true).await.unwrap();
    for (method, path, body) in [
        ("GET", "/api/comments?path=Home.md".to_owned(), None),
        ("POST", "/api/comments".to_owned(), Some(json!({ "path": "Home.md", "text": "x" }))),
        ("POST", format!("/api/comments/{secret}/resolve"), Some(json!({ "resolved": true }))),
        ("DELETE", format!("/api/comments/{secret}"), None),
    ] {
        let refused = asked.kit.ask(method, &path, "", body).await;
        assert_eq!((refused.status, refused.error().as_str()), (401, "Sign in first."), "{method} {path}");
    }
    // The visitor is a person for the rule of who comments, and the guard stops it before.
    assert!(may_comment(&Principal::visitor()));
}

#[tokio::test]
async fn tells_the_notices_of_a_comment_made_through_its_address() {
    let asked = asked().await;
    // Ana wrote the page, so she follows it.
    let first = asked.comment(CAIO, json!({ "path": "Home.md", "text": "Why once, @Davi?" })).await;
    assert_eq!(asked.told(ANA).await, ["comment Home.md by Caio Sá"]);
    assert_eq!(asked.told(DAVI).await, ["mention Home.md by Caio Sá"]);
    assert!(asked.told(CAIO).await.is_empty());
    asked.comment(AGENT, json!({ "path": "Home.md", "text": "The scheme says so.", "reply_to": first })).await;
    assert_eq!(asked.told(CAIO).await, ["reply Home.md by claude"]);
    // `/api/upkeep` shows the first 300 characters of a long comment that waits.
    let long = asked.comment(DAVI, json!({ "path": "guides/Retries.md", "text": "é".repeat(400) })).await;
    let open = asked.ask(DAVI, "GET", "/api/upkeep", None).await.json()["comments"].clone();
    assert_eq!((&open[0]["id"], open[0]["text"].as_str().unwrap().chars().count(), &open[1]["replies"]), (&json!(long), 300, &json!(1)));
}
