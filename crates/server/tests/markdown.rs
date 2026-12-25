//! The text of a page as HTML. `fixtures/markdown/pages-*.json` holds what `renderPage`,
//! `wordsOf` and `mermaidOf` of `apps/server/src/markdown.ts` answer for a few thousand pages,
//! written by `node tools/fixtures/markdown.mjs`, and this module must answer the same bytes.
//!
//! From `apps/server/test/wiki.test.ts`, "the pages", and from `http.test.ts` and
//! `public.test.ts`: what those tests ask of the Markdown itself, without a wiki around it.
//! The last tests ask `POST /api/preview` of a server with documents.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::LazyLock;

use kit::Kit;
use lonely_wiki_core::Kind;
use lonely_wiki_server::engine::Engine;
use lonely_wiki_server::markdown::{MOST_WORDS, Still, Target, mermaid_of, page_url, render_page, slug, words_of};
use lonely_wiki_server::principals::{Kind as Who, Role};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// One engine for every test, so that each library is loaded once.
static ENGINE: LazyLock<Engine> = LazyLock::new(Engine::new);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A document that a `[[link]]` of a fixture finds.
#[derive(Deserialize)]
struct Known {
    path: String,
    kind: Kind,
    title: String,
    revision: i32,
}

/// A page of a fixture and what the Node server answers for it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    name: String,
    content: String,
    id: Option<String>,
    #[serde(default)]
    still: bool,
    html: Option<String>,
    html_sha256: Option<String>,
    html_length: Option<usize>,
    headings: Vec<Value>,
    words: String,
    words_titled: String,
    words_short: String,
    mermaid: Vec<String>,
}

#[derive(Deserialize)]
struct Fixture {
    made: String,
    documents: HashMap<String, Known>,
    cases: Vec<Case>,
}

fn fixture(family: &str) -> Fixture {
    // A family whose name is a path is a file that is not kept, made for a longer comparison.
    let path = if family.contains('/') { PathBuf::from(family) } else { root().join(format!("fixtures/markdown/pages-{family}.json")) };
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{} is not read: {error}", path.display()));
    let fixture: Fixture = serde_json::from_str(&text).unwrap_or_else(|error| panic!("{} is not the fixture: {error}", path.display()));
    assert!(fixture.made.contains("node tools/fixtures/markdown.mjs"), "the fixture says how it was made");
    fixture
}

fn sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// The two answers from where they first differ, cut for a message.
fn difference(expected: &str, answer: &str) -> String {
    let same = expected.bytes().zip(answer.bytes()).take_while(|(one, other)| one == other).count();
    let mut start = same.saturating_sub(60);
    while !expected.is_char_boundary(start) {
        start -= 1;
    }
    let cut = |text: &str| text.get(start..).unwrap_or_default().chars().take(220).collect::<String>();
    format!("  at byte {same}\n  Node: {:?}\n  Rust: {:?}", cut(expected), cut(answer))
}

/// The words that the fixtures give a page drawn without scripts.
fn kind_name(kind: Kind) -> String {
    format!("A <{kind}> & more")
}

/// Compares every case of a family, and answers how many there are. Each kind of answer is
/// counted apart, so that a message says what differs.
async fn compare(family: &str) -> usize {
    let fixture = fixture(family);
    let documents = fixture.documents;
    let find = |target: &str| {
        documents.get(target).map(|known| Target {
            path: known.path.clone(),
            kind: known.kind,
            title: known.title.clone(),
            revision: known.revision,
        })
    };
    let still = Still { kind_name: &kind_name, download: "Save \"it\" <now>" };
    let mut wrong = Vec::new();
    for case in &fixture.cases {
        let page = render_page(&ENGINE, &case.content, &find, case.id.as_deref(), case.still.then_some(still)).await;
        match &case.html {
            Some(html) if *html != page.html => wrong.push(format!("{family}: {} (html)\n{}", case.name, difference(html, &page.html))),
            None if case.html_sha256.as_deref() != Some(&sha256(&page.html)) || case.html_length != Some(page.html.len()) => {
                wrong.push(format!(
                    "{family}: {} (html)\n  Node: {} bytes, kept as a fingerprint; `node tools/fixtures/markdown.mjs --full` writes them\n  Rust: {} bytes",
                    case.name,
                    case.html_length.unwrap_or_default(),
                    page.html.len()
                ));
            }
            _ => {}
        }
        let headings: Vec<Value> = page.headings.iter().map(|heading| serde_json::to_value(heading).unwrap()).collect();
        if headings != case.headings {
            wrong.push(format!("{family}: {} (headings)\n  Node: {:?}\n  Rust: {:?}", case.name, case.headings, headings));
        }
        let first = page.headings.first().map_or("Clearing", |heading| lonely_wiki_core::js::trim(&heading.text));
        for (what, expected, answer) in [
            ("words", &case.words, words_of(&case.content, &find, "", MOST_WORDS)),
            ("words with a title", &case.words_titled, words_of(&case.content, &find, first, MOST_WORDS)),
            ("words, short", &case.words_short, words_of(&case.content, &find, "", 30)),
        ] {
            if *expected != answer {
                wrong.push(format!("{family}: {} ({what})\n{}", case.name, difference(expected, &answer)));
            }
        }
        let diagrams = mermaid_of(&case.content);
        if diagrams != case.mermaid {
            wrong.push(format!("{family}: {} (diagrams)\n  Node: {:?}\n  Rust: {:?}", case.name, case.mermaid, diagrams));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} answers of the {} pages of `{family}` differ from Node. The first:\n{}",
        wrong.len(),
        fixture.cases.len(),
        wrong.iter().take(12).cloned().collect::<Vec<_>>().join("\n")
    );
    fixture.cases.len()
}

/// A test for a family of the fixtures, which holds at least so many pages.
macro_rules! family {
    ($test:ident, $family:literal, $least:literal) => {
        #[tokio::test]
        async fn $test() {
            let cases = compare($family).await;
            assert!(cases >= $least, "{cases} pages of `{}`", $family);
        }
    };
}

family!(reads_the_constructs_of_commonmark_as_node_does, "commonmark", 440);
family!(pairs_marks_of_emphasis_as_node_does, "emphasis", 400);
family!(reads_every_entity_as_node_does, "entities", 30);
family!(draws_tables_as_node_does, "tables", 45);
family!(strikes_text_as_node_does, "strikethrough", 20);
family!(shows_tasks_as_node_does, "tasks", 20);
family!(finds_addresses_in_the_text_as_node_does, "linkify", 45);
family!(numbers_notes_as_node_does, "footnotes", 90);
family!(follows_links_between_documents_as_node_does, "wikilinks", 90);
family!(finds_formulas_as_node_does, "formulas", 50);
family!(colors_code_as_node_does, "code", 130);
family!(marks_diagrams_as_node_does, "mermaid", 36);
family!(names_headings_as_node_does, "headings", 26);
family!(shows_hostile_text_as_node_does, "hostile", 76);
family!(reads_what_no_editor_writes_as_node_does, "odd", 37);
family!(draws_the_files_of_the_repository_as_node_does, "files", 30);
family!(draws_their_lines_in_another_order_as_node_does, "shuffled", 500);
family!(draws_generated_blocks_as_node_does, "mixed", 2000);
family!(draws_marks_in_any_order_as_node_does, "soup", 2500);

/// A longer comparison, with pages that are not kept in the repository:
///
/// ```text
/// node tools/fixtures/markdown.mjs --soak 1000 60000 /tmp/more.json
/// MARKDOWN_MORE=/tmp/more.json cargo test -p lonely-wiki-server --test markdown more
/// ```
#[tokio::test]
async fn draws_more_pages_as_node_does_when_a_file_of_them_is_named() {
    if let Ok(file) = std::env::var("MARKDOWN_MORE") {
        let cases = compare(&file).await;
        println!("{cases} pages of {file} are the same");
    }
}

#[test]
fn names_anchors_and_addresses_as_node_does() {
    let text = std::fs::read_to_string(root().join("fixtures/markdown/names.json")).unwrap();
    let fixture: Value = serde_json::from_str(&text).unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() >= 60, "{}", cases.len());
    for case in cases {
        let input = case["args"][0].as_str().unwrap();
        let answer = match case["call"].as_str().unwrap() {
            "slug" => slug(input),
            "pageUrl" => page_url(input),
            other => panic!("the fixture calls {other}"),
        };
        assert_eq!(answer, case["expected"].as_str().unwrap(), "{}", case["name"]);
    }
}

// ---------------------------------------------------------------------------------------------
// Raw HTML is shown as text, never run.

/// The tags that the Markdown itself writes, without the libraries of formulas and code.
const TAGS: &[&str] = &[
    "p",
    "a",
    "em",
    "strong",
    "s",
    "code",
    "pre",
    "blockquote",
    "ul",
    "ol",
    "li",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "br",
    "img",
    "table",
    "thead",
    "tbody",
    "tr",
    "th",
    "td",
    "sup",
    "section",
    "span",
    "div",
    "input",
];

/// The attributes that the Markdown itself writes.
const ATTRIBUTES: &[&str] = &[
    "href",
    "src",
    "alt",
    "title",
    "class",
    "id",
    "start",
    "style",
    "rel",
    "type",
    "disabled",
    "checked",
    "aria-label",
    "download",
    "data-source",
    "data-path",
    "data-kind",
    "data-revision",
    "data-title",
];

/// Every tag of a text of HTML, as its name and its attributes. The text between tags is
/// escaped by the renderer, so a `<` starts a tag and a `"` inside one ends a value.
fn tags(html: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut found = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        let name_end = rest.find(|character: char| !(character.is_ascii_alphanumeric() || character == '/')).unwrap_or(rest.len());
        let name = rest[..name_end].trim_start_matches('/').to_owned();
        rest = &rest[name_end..];
        let mut attributes = Vec::new();
        loop {
            rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix('>') {
                rest = after;
                break;
            }
            let end = rest.find(['=', ' ', '>']).unwrap_or_else(|| panic!("a tag is never closed in {html:?}"));
            let attribute = rest[..end].to_owned();
            rest = &rest[end..];
            let mut value = String::new();
            if let Some(after) = rest.strip_prefix("=\"") {
                let close = after.find('"').unwrap_or_else(|| panic!("a value is never closed in {html:?}"));
                value = after[..close].to_owned();
                rest = &after[close + 1..];
            } else {
                assert!(!rest.starts_with('='), "a value without quotes in {html:?}");
            }
            attributes.push((attribute, value));
        }
        found.push((name, attributes));
    }
    found
}

/// Fails when the HTML of a page could run something: a tag or an attribute that the
/// Markdown does not write, an attribute of an event, or an address that a browser runs.
fn refuse_what_runs(name: &str, html: &str) {
    for (tag, attributes) in tags(html) {
        assert!(TAGS.contains(&tag.as_str()), "{name}: the tag <{tag}> in {html:?}");
        for (attribute, value) in attributes {
            assert!(ATTRIBUTES.contains(&attribute.as_str()), "{name}: the attribute {attribute} of <{tag}> in {html:?}");
            assert!(!attribute.to_ascii_lowercase().starts_with("on"), "{name}: an event in {html:?}");
            if attribute == "style" {
                assert!(matches!(tag.as_str(), "th" | "td") && value.starts_with("text-align:"), "{name}: the style {value:?}");
            }
            if attribute == "href" || attribute == "src" {
                // The address as a browser reads it: the entities decoded, and no white space
                // or control character, which a browser drops from a scheme.
                let plain: String = value
                    .replace("&amp;", "&")
                    .replace("&quot;", "\"")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .chars()
                    .filter(|character| !character.is_whitespace() && !character.is_control())
                    .collect::<String>()
                    .to_ascii_lowercase();
                for scheme in ["javascript:", "vbscript:", "file:"] {
                    assert!(!plain.starts_with(scheme), "{name}: the address {value:?} in {html:?}");
                }
                if plain.starts_with("data:") {
                    let image = ["data:image/gif;", "data:image/png;", "data:image/jpeg;", "data:image/webp;"]
                        .iter()
                        .any(|kind| plain.starts_with(kind));
                    assert!(image, "{name}: the address {value:?} in {html:?}");
                }
            }
        }
    }
}

#[tokio::test]
async fn shows_raw_html_as_text_and_runs_nothing() {
    // The pages of the family `hostile`, which the test above compares with Node byte for
    // byte, read again for what a browser would run. The formulas are left out here: KaTeX
    // writes its own tags, and `tests/engine.rs` compares those with Node.
    let fixture = fixture("hostile");
    let find = |_: &str| None;
    let mut seen = 0;
    for case in fixture.cases.iter().filter(|case| !case.content.contains('$')) {
        let html = &render_page(&ENGINE, &case.content, &find, None, None).await.html;
        assert!(case.html.is_some(), "the hostile pages are kept whole");
        refuse_what_runs(&case.name, html);
        refuse_what_runs(&case.name, case.html.as_deref().unwrap());
        seen += 1;
    }
    assert!(seen >= 60, "{seen}");

    // And a few by name, with what the page must show.
    let page = |content: &'static str| async move { render_page(&ENGINE, content, &|_| None, None, None).await.html };
    assert_eq!(page("<script>alert(1)</script>").await, "<p>&lt;script&gt;alert(1)&lt;/script&gt;</p>\n");
    assert_eq!(page("<img src=x onerror=alert(1)>").await, "<p>&lt;img src=x onerror=alert(1)&gt;</p>\n");
    assert_eq!(page("[a](javascript:alert(1))").await, "<p>[a](javascript:alert(1))</p>\n");
    assert_eq!(page("[a](JaVaScRiPt:alert(1))").await, "<p>[a](JaVaScRiPt:alert(1))</p>\n");
    assert_eq!(page("<javascript:alert(1)>").await, "<p>&lt;javascript:alert(1)&gt;</p>\n");
    assert_eq!(page("![a](javascript:alert(1))").await, "<p>![a](javascript:alert(1))</p>\n");
    assert_eq!(page("[a](data:text/html,x)").await, "<p>[a](data:text/html,x)</p>\n");
    assert_eq!(page("[a](/b \"c\\\" onclick=\\\"d\")").await, "<p><a href=\"/b\" title=\"c&quot; onclick=&quot;d\">a</a></p>\n");
    assert_eq!(page("```js\" onclick=\"x\na\n```").await, "<pre><code class=\"language-js&quot;\">a\n</code></pre>\n");
}

#[tokio::test]
async fn runs_nothing_in_any_generated_page() {
    // The same reading of every page of the generated families that holds no formula and no
    // block of code with a language, which are the two places where a library writes tags.
    let mut seen = 0;
    for family in ["soup", "mixed", "odd", "wikilinks", "linkify", "commonmark"] {
        let fixture = fixture(family);
        let documents = fixture.documents;
        let find = |target: &str| {
            documents.get(target).map(|known| Target {
                path: known.path.clone(),
                kind: known.kind,
                title: known.title.clone(),
                revision: known.revision,
            })
        };
        let still = Still { kind_name: &kind_name, download: "Save" };
        for case in fixture
            .cases
            .iter()
            .filter(|case| !case.content.contains('$') && !case.content.contains("```") && !case.content.contains("~~~"))
        {
            let html = &render_page(&ENGINE, &case.content, &find, None, case.still.then_some(still)).await.html;
            refuse_what_runs(&case.name, html);
            seen += 1;
        }
    }
    assert!(seen >= 1500, "{seen}");
}

// ---------------------------------------------------------------------------------------------
// The tests of the TypeScript, at the level of this module.

/// A page as the screens get it, with no document to find.
async fn draw(text: &str, id: Option<&str>) -> String {
    render_page(&ENGINE, text, &|_| None, id, None).await.html
}

/// How many times a text holds another.
fn times(text: &str, part: &str) -> usize {
    text.matches(part).count()
}

// From `http.test.ts`, "pages as HTML".
#[tokio::test]
async fn never_runs_what_a_page_writes() {
    let find = |target: &str| {
        (target == "b").then(|| Target { path: "x/b c.md".to_owned(), kind: Kind::Page, title: "B \"q\"".to_owned(), revision: 7 })
    };
    let text = "<script>alert(1)</script> [x](javascript:alert(1)) [[b|<img onerror=1>]] [[\" onclick=\"x]]";
    let html = render_page(&ENGINE, text, &find, None, None).await.html;
    for part in ["<script", "<img", "href=\"javascript", "\" onclick"] {
        assert!(!html.contains(part), "{part} in {html}");
    }
}

// From `http.test.ts`, "pages as HTML".
#[tokio::test]
async fn draws_links_embeds_missing_targets_and_headings() {
    let find = |target: &str| {
        (target == "b").then(|| Target { path: "x/b c.md".to_owned(), kind: Kind::Page, title: "B \"q\"".to_owned(), revision: 7 })
    };
    let page = render_page(&ENGINE, "# Olá [[b]]\n\n![[b]] [[nope]] [[b#A part]]\n\n# Olá b", &find, None, None).await;
    for part in ["href=\"/w/x/b%20c.md\"", "class=\"embed\" data-path=\"x/b c.md\"", "class=\"missing\" href=\"/new?path=nope\"", "#a-part"]
    {
        assert!(page.html.contains(part), "{part} in {}", page.html);
    }
    assert_eq!(page.headings.iter().map(|heading| heading.id.as_str()).collect::<Vec<_>>(), ["ola-b", "ola-b-1"]);
    assert_eq!(page.headings[0], lonely_wiki_server::markdown::Heading { level: 1, text: "Olá b".to_owned(), id: "ola-b".to_owned() });
}

// From `http.test.ts`, "colors code, draws formulas, numbers the notes and shows the tasks of
// a page". That the KaTeX of the server is the one whose styles the screens load is asked in
// `tests/engine.rs`, of the scripts that the interpreter runs.
#[tokio::test]
async fn colors_code_draws_formulas_numbers_the_notes_and_shows_the_tasks_of_a_page() {
    let code = draw("```ts\nconst a: string = \"<script>\"; // why\n```\n\n```nothing-known\n<b>plain</b>\n```\n", None).await;
    for part in [
        "<span class=\"hljs-keyword\">const</span>",
        "<span class=\"hljs-comment\">// why</span>",
        "&lt;script&gt;",
        "&lt;b&gt;plain&lt;/b&gt;",
    ] {
        assert!(code.contains(part), "{part} in {code}");
    }
    assert!(!code.contains("<script") && !code.contains("<b>"), "{code}");

    let math = draw("Area $a^2$ and price $5 and $10.\n\n$$\n\\frac{1}{2}\n$$\n", None).await;
    assert_eq!(times(&math, "class=\"katex\""), 2, "{math}");
    assert!(math.contains("class=\"katex-display\""), "{math}");
    assert!(math.contains("price $5 and $10."), "{math}");
    // A formula that is wrong, or that asks for a link or a script, is shown and does nothing.
    let hostile = draw("$\\href{javascript:alert(1)}{x}$ $\\frac{$ $\\htmlData{onclick=1}{x}$", None).await;
    for part in ["<a ", "<a\n", " href=", " onclick=", "data-", "<script"] {
        assert!(!hostile.contains(part), "{part} in {hostile}");
    }

    let notes = draw("The rule[^why] holds.\n\n[^why]: Because of the fee.\n", Some("c7")).await;
    for part in ["class=\"footnote-ref\"", "<section class=\"footnotes\">", "id=\"fn-c7-1\""] {
        assert!(notes.contains(part), "{part} in {notes}");
    }
    assert!(draw("The rule[^why] holds.\n\n[^why]: Because of the fee.\n", None).await.contains("id=\"fn1\""));
    // An empty name is no name.
    assert!(draw("The rule[^why] holds.\n\n[^why]: Because of the fee.\n", Some("")).await.contains("id=\"fn1\""));

    let tasks = draw("- [ ] Ask the issuer\n- [x] Read the rule\n- A plain item\n- [x]no space\n", None).await;
    for part in [
        "<li class=\"task\"><input type=\"checkbox\" disabled aria-label=\"To do\"> Ask the issuer</li>",
        "<li class=\"task\"><input type=\"checkbox\" disabled checked aria-label=\"Done\"> Read the rule</li>",
        "<li>A plain item</li>",
        "<li>[x]no space</li>",
    ] {
        assert!(tasks.contains(part), "{part} in {tasks}");
    }
}

// From `http.test.ts`, "draws a Mermaid diagram written in a page, and warns when it is
// wrong": the part about the page. The warning of `wiki.check` waits for `wiki`.
#[tokio::test]
async fn draws_a_mermaid_diagram_written_in_a_page() {
    let text = "Before\n\n```mermaid\nflowchart LR\n  a[\"<b>\"] --> b\n```\n\n```js\nlet a;\n```\n";
    let html = draw(text, None).await;
    assert!(
        html.contains("<div class=\"mermaid-block\" data-source=\"flowchart LR\n  a[&quot;&lt;b&gt;&quot;] --&gt; b\n\"></div>"),
        "{html}"
    );
    assert!(html.contains("<pre><code class=\"language-js\">"), "{html}");
    assert_eq!(mermaid_of(text), ["flowchart LR\n  a[\"<b>\"] --> b\n"]);
    assert_eq!(mermaid_of("---\ntitle: a\n---\n```js\nlet a;\n```\n"), Vec::<String>::new());
}

// A diagram of any kind is written in the text of a page, in a block named by its kind
// (decision record 14). The server writes an empty place that carries the kind, the text and
// which diagram of the page it is, and the screens draw there.
#[tokio::test]
async fn draws_the_place_of_a_diagram_of_any_kind_written_in_a_page() {
    let drawing = r#"{"elements":[{"type":"text","text":"<b>"}]}"#;
    let text = format!(
        "---\ntitle: a\n---\nBefore\n\n```mermaid\ngraph TD\n```\n\n```excalidraw\n{drawing}\n```\n\n~~~BPMN the flow\n<x a=\"1\"/>\n~~~\n\n```drawio\n<mxfile/>\n```\n\n````lonely-chart\nlcl: 1.0\ntext: |\n  ```\n````\n\n```js\nlet a;\n```\n"
    );
    let html = draw(&text, None).await;
    for part in [
        // The Mermaid diagram is written as before, byte for byte.
        "<p>Before</p>\n<div class=\"mermaid-block\" data-source=\"graph TD\n\"></div>\n",
        "<div class=\"diagram-block\" data-kind=\"excalidraw\" data-block=\"1\" data-source=\"{&quot;elements&quot;:[{&quot;type&quot;:&quot;text&quot;,&quot;text&quot;:&quot;&lt;b&gt;&quot;}]}\n\"></div>\n",
        "<div class=\"diagram-block\" data-kind=\"bpmn\" data-block=\"2\" data-source=\"&lt;x a=&quot;1&quot;/&gt;\n\"></div>\n",
        "<div class=\"diagram-block\" data-kind=\"drawio\" data-block=\"3\" data-source=\"&lt;mxfile/&gt;\n\"></div>\n",
        "<div class=\"diagram-block\" data-kind=\"lonely-chart\" data-block=\"4\" data-source=\"lcl: 1.0\ntext: |\n  ```\n\"></div>\n",
        "<pre><code class=\"language-js\">",
    ] {
        assert!(html.contains(part), "{part} in {html}");
    }
    // Nothing of a diagram is text of the page: no tag and no word of it is outside an attribute.
    assert!(!html.contains("<x") && !html.contains("<b>") && !html.contains("<mxfile"), "{html}");
    assert_eq!(times(&html, "diagram-block"), 4);
    // The words that a reader marks and a search of the page reads are the prose alone.
    assert_eq!(lonely_wiki_server::highlights::text_of(&html), "Before let a;");
    // Lines that end with a return, as a page written on Windows has them, find the same places.
    let returns = draw(&text.replace('\n', "\r\n"), None).await;
    assert_eq!(returns, html);
}

// A page holds as many diagrams as its size allows, and any author writes it. The server finds
// the place of each in one pass over the page: looked up one by one from the start, the 60,000
// of this page took the square of that number, which is minutes for a page of the largest size.
#[tokio::test]
async fn finds_the_places_of_a_page_of_many_diagrams_in_one_pass() {
    let text = "```bpmn\n```\n".repeat(60_000);
    let started = std::time::Instant::now();
    let html = draw(&text, None).await;
    let took = started.elapsed();
    assert_eq!(times(&html, "diagram-block"), 60_000);
    assert!(html.ends_with("<div class=\"diagram-block\" data-kind=\"bpmn\" data-block=\"59999\" data-source=\"\"></div>\n"));
    assert!(took < std::time::Duration::from_secs(3), "the page took {took:?}");
}

// What the shared rule does not call a diagram stays code, as it was before: a block inside a
// list or a quotation, one with spaces before its fence, and a block named `lcl`.
#[tokio::test]
async fn leaves_as_code_a_block_that_the_rule_of_the_blocks_does_not_find() {
    for text in [
        "- item\n\n  ```bpmn\n  <x/>\n  ```\n",
        "> ```bpmn\n> <x/>\n> ```\n",
        " ```bpmn\n<x/>\n```\n",
        "```lcl\nlcl: 1.0\n```\n",
        "```excalidraws\n{}\n```\n",
        "$$\n```bpmn\n<x/>\n```\n$$\n",
    ] {
        let html = draw(text, None).await;
        assert!(!html.contains("diagram-block"), "{text}: {html}");
    }
    assert!(
        draw("- item\n\n  ```bpmn\n  <x/>\n  ```\n", None).await.contains("<pre><code class=\"language-bpmn\">&lt;x/&gt;\n</code></pre>")
    );
    // A block after a list at the first column is a diagram, and it is the first of the page.
    let after = draw("- item\n```bpmn\n<x/>\n```\n", None).await;
    assert!(after.contains("</ul>\n<div class=\"diagram-block\" data-kind=\"bpmn\" data-block=\"0\""), "{after}");
    // A diagram of the page keeps its number when a block before it is not drawn.
    let second = draw("```bpmn\n<a/>\n```\n\n- item\n\n  ```bpmn\n  <b/>\n  ```\n\n```bpmn\n<c/>\n```\n", None).await;
    assert!(
        second.contains("data-block=\"0\" data-source=\"&lt;a/&gt;") && second.contains("data-block=\"1\" data-source=\"&lt;c/&gt;"),
        "{second}"
    );
    // The text of a comment draws a Mermaid diagram, as before, and no other kind.
    let comment = draw("```mermaid\ngraph TD\n```\n\n```bpmn\n<x/>\n```\n", Some("c7")).await;
    assert_eq!(
        comment,
        "<div class=\"mermaid-block\" data-source=\"graph TD\n\"></div>\n<pre><code class=\"language-bpmn\">&lt;x/&gt;\n</code></pre>\n"
    );
}

// Without a script nothing draws a diagram: the page says which kind is drawn there, in the
// frame of a figure, and never shows its JSON or its XML.
#[tokio::test]
async fn says_the_kind_of_a_diagram_of_a_page_to_whoever_runs_no_script() {
    let name = |kind: Kind| format!("kind {kind}");
    let still = Still { kind_name: &name, download: "Download" };
    let html = render_page(
        &ENGINE,
        "Before\n\n```excalidraw\n{\"elements\":[]}\n```\n\n```lonely-chart\nlcl: 1.0\n```\n",
        &|_| None,
        None,
        Some(still),
    )
    .await
    .html;
    assert_eq!(
        html,
        "<p>Before</p>\n<div class=\"diagram-block\"><span class=\"figure\"><span class=\"figure-line\"><span class=\"quiet\">kind excalidraw</span></span></span></div>\n<div class=\"diagram-block\"><span class=\"figure\"><span class=\"figure-line\"><span class=\"quiet\">kind lonely-chart</span></span></span></div>\n"
    );
}

/// The documents of `public.test.ts`.
fn public_find(target: &str) -> Option<Target> {
    let kind = match target {
        "b.md" => Kind::Page,
        "a.png" => Kind::Image,
        "Fees 2026.pdf" => Kind::File,
        "flow.mmd" => Kind::Mermaid,
        "told.lcl" => Kind::LonelyChart,
        _ => return None,
    };
    Some(Target { path: target.to_owned(), kind, title: format!("Title of {target}"), revision: 7 })
}

// From `public.test.ts`, "the text of a page, for whoever runs no script".
#[tokio::test]
async fn draws_each_embed_as_what_works_without_a_script() {
    let name = |kind: Kind| format!("kind {kind}");
    let still = Still { kind_name: &name, download: "Download" };
    let draw = |text: &'static str| async move { render_page(&ENGINE, text, &public_find, None, Some(still)).await.html };
    assert!(draw("![[b.md]]").await.contains("<span class=\"embed\"><a class=\"embedded-page\" href=\"/w/b.md\">Title of b.md</a></span>"));
    assert!(draw("![[a.png]]").await.contains("<a href=\"/w/a.png\"><img class=\"picture\" alt=\"Title of a.png\" src=\"/raw/7\"></a>"));
    assert!(draw("![[Fees 2026.pdf]]").await.contains(
        "<a href=\"/w/Fees%202026.pdf\">Fees 2026.pdf</a><span class=\"quiet\">PDF</span></span><a class=\"button\" href=\"/raw/7\" download=\"Fees 2026.pdf\">Download</a>"
    ));
    // A diagram needs the script that draws it: without one it is a link to its document.
    assert!(draw("![[flow.mmd]]").await.contains(
        "<span class=\"figure\"><span class=\"figure-line\"><a href=\"/w/flow.mmd\">Title of flow.mmd</a> <span class=\"quiet\">kind mermaid</span></span></span>"
    ));
    assert!(draw("![[told.lcl]]").await.contains(
        "<span class=\"figure\"><span class=\"figure-line\"><a href=\"/w/told.lcl\">Title of told.lcl</a> <span class=\"quiet\">kind lonely-chart</span></span></span>"
    ));
    assert_eq!(
        draw("[[b.md]] and [[nope]]").await,
        "<p><a href=\"/w/b.md\" data-kind=\"page\">Title of b.md</a> and <a class=\"missing\">nope</a></p>\n"
    );
    assert_eq!(
        draw("```mermaid\nflowchart LR\n  a[\"<b>\"] --> b\n```\n").await,
        "<div class=\"mermaid-block\"><pre><code>flowchart LR\n  a[&quot;&lt;b&gt;&quot;] --&gt; b\n</code></pre></div>\n"
    );
}

// From `public.test.ts`.
#[tokio::test]
async fn leaves_the_page_of_the_screens_as_it_was() {
    assert_eq!(
        render_page(&ENGINE, "![[a.png]] [[nope]]", &public_find, None, None).await.html,
        "<p><span class=\"embed\" data-path=\"a.png\" data-kind=\"image\" data-revision=\"7\" data-title=\"Title of a.png\"></span> <a class=\"missing\" href=\"/new?path=nope\" title=\"No document has this name yet\">nope</a></p>\n"
    );
}

// From `public.test.ts`.
#[tokio::test]
async fn marks_a_link_whose_words_are_its_address() {
    let text = "https://a.test/x <https://b.test> [https://c.test](https://c.test) [words](https://d.test) [[b.md]]";
    let html = render_page(&ENGINE, text, &public_find, None, None).await.html;
    let links: Vec<&str> = html.match_indices("<a ").map(|(start, _)| &html[start..=start + html[start..].find('>').unwrap()]).collect();
    assert_eq!(
        links,
        [
            "<a href=\"https://a.test/x\" rel=\"noopener noreferrer\" class=\"bare\">",
            "<a href=\"https://b.test\" rel=\"noopener noreferrer\" class=\"bare\">",
            "<a href=\"https://c.test\" rel=\"noopener noreferrer\" class=\"bare\">",
            "<a href=\"https://d.test\" rel=\"noopener noreferrer\">",
            "<a href=\"/w/b.md\" data-kind=\"page\">",
        ]
    );
}

// From `public.test.ts`.
#[test]
fn says_the_start_of_a_page_in_plain_words() {
    let text = "---\ntitle: Clearing\n---\n# Clearing\n\nThe **bank** sends `files` to [[b.md]] and [[b.md|the other]].\n![[a.png]]\n\n```js\nlet secret;\n```\n\n- one\n- two <b>\n\n| a | b |\n|---|---|\n| c | d |\n";
    assert_eq!(
        words_of(text, &public_find, "Clearing", MOST_WORDS),
        "The bank sends files to Title of b.md and the other. one two <b> a b c d"
    );
    assert_eq!(words_of("# Another title\n\nText.", &public_find, "Clearing", MOST_WORDS), "Another title Text.");
    assert_eq!(words_of(&"word ".repeat(100), &public_find, "x", 40), "word word word word word word word word…");
    assert_eq!(words_of("", &public_find, "x", MOST_WORDS), "");
}

// ---------------------------------------------------------------------------------------------
// What the port must hold that the JavaScript gets from its engine.

/// The stack of a thread of the server that answers requests: tokio gives each 2 MiB.
const STACK: usize = 2 * 1024 * 1024;

#[test]
fn reads_the_deepest_page_on_the_stack_of_a_thread_of_the_server() {
    // The pages of the fixtures that nest the most, and deeper ones, read on a thread with
    // half the stack of a thread of the server. The parser goes no deeper than a hundred
    // levels of anything, as markdown-it does, so the page is read and the process lives.
    let deep = |open: &str, middle: &str, close: &str, levels: usize| format!("{}{middle}{}", open.repeat(levels), close.repeat(levels));
    let mut pages = Vec::new();
    for levels in [99, 100, 101, 150, 1000, 5000] {
        pages.push(deep("![a ", "b", " c](/u)", levels));
        pages.push(deep("^[a ", "b", " c]", levels));
        pages.push(deep("^[![", "b", "](/u)]", levels));
        pages.push(deep("[", "b", "](/u)", levels));
        pages.push(deep("[[", "b", "]]", levels));
        pages.push(deep("*a **b ", "c", " b** a*", levels));
        pages.push(deep("> ", "b", "", levels));
        pages.push(deep("- ", "b", "", levels));
        pages.push(deep("> - ", "b", "", levels));
        pages.push((0..levels).map(|depth| format!("{}- a", "  ".repeat(depth))).collect::<Vec<_>>().join("\n"));
    }
    let thread = std::thread::Builder::new().stack_size(STACK / 2).spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        runtime.block_on(async {
            let mut bytes = 0;
            for page in &pages {
                bytes += render_page(&ENGINE, page, &|_| None, None, None).await.html.len();
                bytes += words_of(page, &|_| None, "", MOST_WORDS).len();
                bytes += mermaid_of(page).len();
            }
            bytes
        })
    });
    assert!(thread.unwrap().join().unwrap() > 100_000);
}

#[tokio::test]
async fn draws_a_page_from_many_threads_at_once() {
    // A page is drawn while others are: the interpreter is one thread, asked by many.
    let text = "# Title\n\n$a^2$ and `code`\n\n```js\nconst a = 1;\n```\n\n$$\n\\frac{1}{2}\n$$\n";
    let expected = draw(text, None).await;
    let tasks: Vec<_> =
        (0..32).map(|_| tokio::spawn(async move { render_page(&ENGINE, text, &|_| None, None, None).await.html })).collect();
    for task in tasks {
        assert_eq!(task.await.unwrap(), expected);
    }
}

// ---------------------------------------------------------------------------------------------
// `POST /api/preview`

/// What the screens ask while a page is written: the same HTML and headings as the page will
/// have, with the links that whoever asks may follow.
#[tokio::test]
async fn draws_a_text_that_is_being_written_for_whoever_asks() {
    let kit = Kit::new().await;
    let owner = kit.owner_token().await;
    let (_, reader) = kit.create("Rui", Who::Person, Role::Reader, None).await;
    let edits = json!([
        { "action": "write", "path": "concepts/Clearing.md", "content": "# Clearing\n" },
        { "action": "write", "path": "staff/Salaries.md", "content": "# Salaries\n" },
        { "action": "write", "path": "concepts/flow.mmd", "content": "flowchart LR\n a --> b\n" },
    ]);
    let saved = kit.bearer(&owner, "/api/changes", Some(json!({ "message": "x", "publish": true, "edits": edits }))).await;
    assert_eq!(saved.status, 200, "{}", saved.text());
    let closed = kit.bearer(&owner, "/api/closed", Some(json!({ "folder": "staff", "readers": [] }))).await;
    assert_eq!(closed.status, 200, "{}", closed.text());
    let revision = |path: &'static str| {
        let (kit, owner) = (&kit, &owner);
        async move { kit.bearer(owner, &format!("/api/history?path={path}"), None).await.json()[0]["id"].as_i64().unwrap() }
    };
    let (clearing, flow) = (revision("concepts/Clearing.md").await, revision("concepts/flow.mmd").await);

    let text = "# Título de hoje\n\n[[Clearing]], [[Salaries]] and [[Nothing]]\n\n![[flow.mmd]]\n\n## Part\n\n```js\nlet a;\n```\n\n$a^2$ <script>alert(1)</script>\n";
    let body = json!({ "path": "concepts/New.md", "content": text });
    let seen = kit.bearer(&owner, "/api/preview", Some(body.clone())).await;
    assert_eq!(seen.status, 200, "{}", seen.text());
    assert_eq!(seen.header("content-type"), "application/json");
    let page = seen.json();
    assert_eq!(page.as_object().unwrap().keys().collect::<Vec<_>>(), ["html", "headings"]);
    assert_eq!(
        page["headings"],
        json!([{ "level": 1, "text": "Título de hoje", "id": "titulo-de-hoje" }, { "level": 2, "text": "Part", "id": "part" }])
    );
    let html = page["html"].as_str().unwrap();
    for part in [
        "<a href=\"/w/concepts/Clearing.md\" data-kind=\"page\">Clearing</a>".to_owned(),
        "<a href=\"/w/staff/Salaries.md\" data-kind=\"page\">Salaries</a>".to_owned(),
        "<a class=\"missing\" href=\"/new?path=Nothing\" title=\"No document has this name yet\">Nothing</a>".to_owned(),
        format!(
            "<span class=\"embed\" data-path=\"concepts/flow.mmd\" data-kind=\"mermaid\" data-revision=\"{flow}\" data-title=\"flow\"></span>"
        ),
        "<span class=\"hljs-keyword\">let</span>".to_owned(),
        "class=\"katex\"".to_owned(),
        "&lt;script&gt;alert(1)&lt;/script&gt;".to_owned(),
    ] {
        assert!(html.contains(&part), "{part}\n{html}");
    }
    assert!(clearing > 0 && !html.contains("<script"));

    // The same text is the same bytes as the module gives, with what the view of the owner finds.
    let known: HashMap<&str, (&str, Kind, &str, i64)> = HashMap::from([
        ("Clearing", ("concepts/Clearing.md", Kind::Page, "Clearing", clearing)),
        ("Salaries", ("staff/Salaries.md", Kind::Page, "Salaries", revision("staff/Salaries.md").await)),
        ("flow.mmd", ("concepts/flow.mmd", Kind::Mermaid, "flow", flow)),
    ]);
    let find = |target: &str| {
        let (path, kind, title, revision) = known.get(target)?;
        Some(Target { path: (*path).to_owned(), kind: *kind, title: (*title).to_owned(), revision: i32::try_from(*revision).unwrap() })
    };
    let alone = render_page(&ENGINE, text, &find, None, None).await;
    assert_eq!(page, serde_json::to_value(&alone).unwrap());

    // A reader does not see the closed folder, so a link to it is one to a page that nobody wrote.
    let hidden = kit.bearer(&reader, "/api/preview", Some(body.clone())).await.json();
    let html = hidden["html"].as_str().unwrap();
    assert!(html.contains("<a class=\"missing\" href=\"/new?path=Salaries\""), "{html}");
    assert!(html.contains("<a href=\"/w/concepts/Clearing.md\""), "{html}");
    assert!(!html.contains("staff/"), "{html}");

    // Whoever has no access is refused before anything is drawn, and a body is read as zod reads it.
    assert_eq!(kit.ask("POST", "/api/preview", "", Some(body)).await.status, 401);
    for (wrong, words) in [
        (json!({}), "The request is not valid: Invalid input: expected string, received undefined"),
        (json!({ "path": "a.md" }), "The request is not valid: Invalid input: expected string, received undefined"),
        (json!({ "path": 1, "content": "x" }), "The request is not valid: Invalid input: expected string, received number"),
    ] {
        let refused = kit.bearer(&owner, "/api/preview", Some(wrong.clone())).await;
        assert_eq!((refused.status, refused.error().as_str()), (400, words), "{wrong}");
    }
    // A text of any length that the server takes is drawn, and an empty one is an empty page.
    let empty = kit.bearer(&owner, "/api/preview", Some(json!({ "path": "", "content": "" }))).await;
    assert_eq!((empty.status, empty.json()), (200, json!({ "html": "", "headings": [] })));
}
