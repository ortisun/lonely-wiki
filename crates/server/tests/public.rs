//! What a public wiki gives to whoever runs no script: the sixteen tests of
//! `apps/server/test/public.test.ts` that ask the server, one test for one, the cases of
//! `fixtures/server/public.json`, and then what the TypeScript tests leave out. The four tests
//! of "the text of a page, for whoever runs no script" are in `tests/markdown.rs`.
//!
//! The page of the screens is `apps/web/index.html`, as in the TypeScript, and the revision
//! of a document is read from `/api/document`. The TypeScript reads a feed and a sitemap with
//! an XML parser, and the few lines at the end of this file read them the same way, and refuse
//! what is not XML.
//!
//! `public.json` holds a wiki that lived in Node, with titles, paths and names made to break
//! out of the page, and the bytes that the Node server answered for every address of it. The
//! test puts the same rows in its database and asks for the same bytes.
//!
//! After that, one test writes a title, a path, a name and a text that close a title, an
//! attribute and a script, and looks at each place where the server writes them.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;
mod written;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kit::{Answer, Kit};
use lonely_wiki_core::fold;
use lonely_wiki_core::js::{Pattern, encode_uri_component};
use lonely_wiki_server::db::{Moment, Queries as _};
use lonely_wiki_server::principals::{Kind, Mode, NewPrincipal, Role};
use lonely_wiki_server::public::{self, Language, PORTUGUESE, day, language_of, text};
use serde::Deserialize;
use serde_json::{Value, json};
use written::{Written, page_with};

const ADDRESS: &str = "https://wiki.example.com";
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The page of the screens as the repository writes it. The server finds two places in it.
fn shell() -> String {
    std::fs::read_to_string(root().join("apps/web/index.html")).unwrap()
}

fn pdf() -> String {
    STANDARD.encode("%PDF-1.7\n%%EOF\n")
}

fn found(pattern: &str, text: &str) -> bool {
    Pattern::new(pattern, "").test(text)
}

static FOLDERS: AtomicU32 = AtomicU32::new(0);

/// A wiki whose screens are one page, at the address of the tests of the TypeScript.
async fn kit_with(shell: &str) -> Kit {
    let web = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "public-web-{}-{}",
        std::process::id(),
        FOLDERS.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), shell).unwrap();
    Kit::with(move |config| {
        config.web = web;
        ADDRESS.clone_into(&mut config.address);
    })
    .await
}

/// What `beforeEach` of `public.test.ts` makes.
struct World {
    kit: Kit,
    wiki: Written,
    shell: String,
    owner_token: String,
    /// The cookie of the owner.
    owner: String,
}

async fn world() -> World {
    let shell = shell();
    let kit = kit_with(&shell).await;
    let owner_token = kit.owner_token().await;
    let owner = kit.enter(json!({ "token": owner_token })).await.cookie();
    World { wiki: Written::new(&kit), kit, shell, owner_token, owner }
}

fn write(path: &str, content: &str, base_revision: Option<i32>) -> Value {
    match base_revision {
        Some(base) => json!({ "action": "write", "path": path, "content": content, "base_revision": base }),
        None => json!({ "action": "write", "path": path, "content": content }),
    }
}

impl World {
    async fn ask(&self, method: &str, path: &str, cookie: &str, body: Option<Value>) -> Answer {
        self.kit.ask(method, path, cookie, body).await
    }

    async fn publish(&self, cookie: &str, message: &str, edits: Vec<Value>) -> i64 {
        let response = self.ask("POST", "/api/changes", cookie, Some(json!({ "message": message, "publish": true, "edits": edits }))).await;
        assert_eq!((message, response.status), (message, 200), "{}", response.text());
        response.json()["id"].as_i64().unwrap()
    }

    /// `revisionOf` of the TypeScript, which asks `/api/document` as the owner.
    async fn revision_of(&self, path: &str) -> i32 {
        let answer = self.ask("GET", &format!("/api/document?path={}", encode_uri_component(path)), &self.owner, None).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        i32::try_from(answer.json()["revision"].as_i64().unwrap()).unwrap()
    }

    async fn open(&self) {
        assert_eq!(self.ask("POST", "/api/visitors", &self.owner, Some(json!({ "on": true }))).await.status, 200);
    }

    async fn close(&self, folder: &str) {
        assert_eq!(self.ask("POST", "/api/closed", &self.owner, Some(json!({ "folder": folder, "readers": [] }))).await.status, 200);
    }

    async fn page(&self, path: &str, cookie: &str) -> Answer {
        self.ask("GET", path, cookie, None).await
    }

    async fn page_in(&self, path: &str, accept: &str) -> String {
        self.kit.ask_with("GET", path, "", None, &[("accept-language", accept)]).await.text()
    }

    async fn html(&self, path: &str) -> String {
        self.page(path, "").await.text()
    }

    /// A page that carries no document: the page of the screens as it is, which no search
    /// engine keeps.
    async fn plain(&self, path: &str, cookie: &str) {
        let answer = self.page(path, cookie).await;
        assert_eq!((path, answer.status, answer.text() == self.shell), (path, 200, true));
        assert_eq!(answer.header("x-robots-tag"), "noindex", "{path}");
    }

    /// `start` of "a public page".
    async fn start(&self) {
        let clearing = "---\ntitle: Clearing & settlement\ntags: [money]\n---\n# Clearing & settlement\n\nThe bank sends the <b>files</b> at night. <script>alert(1)</script>\n\n![[card.png]]\n\n![[flow.mmd]]\n\n![[Fees.pdf]]\n\n## Later\n\nSee [[Home]] and [[staff/Pay]], and https://example.org/rules.\n\n```mermaid\nflowchart LR\n  x --> y\n```\n";
        self.publish(
            &self.owner,
            "Start",
            vec![
                write("Home.md", "# The wiki of payments\n\nStart with [[Clearing]], or the page that [[nobody wrote]].\n", None),
                write("concepts/Clearing.md", clearing, None),
                write("concepts/card.png", PNG, None),
                write("concepts/flow.mmd", "flowchart LR\n  issuer[Issuer] --> acquirer[Acquirer]\n", None),
                write("concepts/Fees.pdf", &pdf(), None),
                write("staff/Pay.md", "# Pay\n\nThe salary of each one.\n", None),
                write("Gone.md", "# Gone\n\nIt was here.\n", None),
            ],
        )
        .await;
        self.publish(
            &self.owner,
            "Remove",
            vec![json!({ "action": "delete", "path": "Gone.md", "base_revision": self.revision_of("Gone.md").await })],
        )
        .await;
        self.close("staff").await;
    }

    async fn moved(&self, message: &str, path: &str, new_path: &str) {
        let edit = json!({ "action": "write", "path": path, "new_path": new_path, "base_revision": self.revision_of(path).await });
        self.publish(&self.owner, message, vec![edit]).await;
    }
}

// ---------------------------------------------------------------------------------------------
// a public page

#[tokio::test]
async fn is_the_plain_page_of_the_screens_until_the_owner_opens_the_wiki() {
    let world = world().await;
    world.start().await;
    for path in ["/", "/w/Home.md", "/w/concepts/Clearing.md", "/w/nothing.md", "/recent"] {
        world.plain(path, "").await;
        world.plain(path, &world.owner).await;
    }
    world.open().await;
    assert_ne!(world.html("/w/Home.md").await, world.shell);
    world.ask("POST", "/api/visitors", &world.owner, Some(json!({ "on": false }))).await;
    world.plain("/w/Home.md", "").await;
}

#[tokio::test]
async fn carries_the_name_and_the_logo_that_the_owner_gave_the_wiki_in_the_page_and_in_the_feed() {
    let world = world().await;
    world.start().await;
    world.open().await;
    let plain = world.html("/w/concepts/Clearing").await;
    assert!(plain.contains("<span class=\"brand-name\">lonely-wiki</span></a>"));
    assert!(plain.contains("<svg class=\"mark\""));
    let saved = world
        .ask("POST", "/api/settings", &world.owner, Some(json!({ "name": "Payments & <cards>", "logo": "concepts/card.png", "menu": [] })))
        .await;
    assert_eq!(saved.status, 200);
    let html = world.html("/w/concepts/Clearing").await;
    assert!(html.contains("<title>Clearing &amp; settlement · Payments &amp; &lt;cards&gt;</title>"));
    assert!(html.contains("<meta property=\"og:site_name\" content=\"Payments &amp; &lt;cards&gt;\">"));
    assert!(html.contains("title=\"Payments &amp; &lt;cards&gt;: the last changes\" href=\"https://wiki.example.com/feed.xml\">"));
    assert!(found(
        r#"<a class="brand" href="\/"><img class="logo" src="\/logo\?v=\d+" alt=""><span class="brand-name">Payments &amp; &lt;cards&gt;<\/span><\/a>"#,
        &html
    ));
    assert!(!html.contains("<svg class=\"mark\""));
    let feed = parse(&world.ask("GET", "/feed.xml", "", None).await.text());
    assert_eq!(feed.child("title").text, "Payments & <cards>: the last changes");
    // A logo in a folder that was closed afterwards is not shown, and the mark returns.
    world.close("concepts/card.png").await;
    assert!(world.html("/w/concepts/Clearing").await.contains("<a class=\"brand\" href=\"/\"><svg class=\"mark\""));
}

#[tokio::test]
async fn carries_its_title_its_description_its_address_open_graph_the_feed_and_its_text() {
    let world = world().await;
    world.start().await;
    world.open().await;
    let answer = world.page("/w/concepts/Clearing", "").await;
    let html = answer.text();
    assert_eq!(answer.status, 200);
    assert!(answer.headers.get("x-robots-tag").is_none());
    assert_eq!(answer.header("cache-control"), "no-cache");
    assert_eq!(answer.header("vary"), "Accept-Language");
    for carried in [
        "<title>Clearing &amp; settlement · lonely-wiki</title>",
        "<meta name=\"description\" content=\"The bank sends the &lt;b&gt;files&lt;/b&gt; at night. &lt;script&gt;alert(1)&lt;/script&gt; Later See The wiki of payments and staff/Pay, and https://example.org/rules.\">",
        "<link rel=\"canonical\" href=\"https://wiki.example.com/w/concepts/Clearing.md\">",
        "<meta property=\"og:title\" content=\"Clearing &amp; settlement\">",
        "<meta property=\"og:url\" content=\"https://wiki.example.com/w/concepts/Clearing.md\">",
        "<meta property=\"og:type\" content=\"article\">",
        "<meta property=\"og:site_name\" content=\"lonely-wiki\">",
        "<link rel=\"alternate\" type=\"application/atom+xml\" title=\"lonely-wiki: the last changes\" href=\"https://wiki.example.com/feed.xml\">",
    ] {
        assert!(html.contains(carried), "{carried}");
    }
    assert!(found(r#"<meta property="og:description" content="The bank sends the "#, &html));
    assert!(found(r#"<meta property="og:image" content="https:\/\/wiki\.example\.com\/raw\/\d+">"#, &html));
    // The rest of the page of the screens is as it was: its script, and the place that the screens take.
    let (before, after) = world.shell.split_once("<div id=\"app\"></div>").unwrap();
    assert!(html.ends_with(after));
    assert!(html.starts_with(&before[..before.find("<title>").unwrap()]));

    let text = &html[html.find("<div id=\"app\">").unwrap()..];
    assert!(text.contains("<div class=\"shell\" data-prepared=\"concepts/Clearing.md\">"));
    assert!(text.contains(
        "<p class=\"where\"><span class=\"folder\">concepts</span><span class=\"file\">Clearing.md</span></p><h1>Clearing &amp; settlement</h1>"
    ));
    assert!(found(
        r#"<span class="kind"><svg [^>]*><circle [^>]*\/><\/svg>Page<\/span><span>Created by <strong>owner<\/strong>, <!-- -->[A-Z][a-z]{2} \d{1,2}, \d{4}<\/span><span>Last edited by <strong>owner<\/strong>, "#,
        text
    ));
    // The title is said once, above the text, as on the screen.
    assert_eq!(text.matches("<h1").count(), 1);
    assert!(text.contains("<h2 id=\"later\">Later</h2>"));
    assert!(text.contains("<a href=\"/w/Home.md\" data-kind=\"page\">The wiki of payments</a>"));
    assert!(found(r#"<a href="\/w\/concepts\/card\.png"><img class="picture" alt="card" src="\/raw\/\d+"><\/a>"#, text));
    assert!(text.contains("<a href=\"/w/concepts/flow.mmd\">flow</a> <span class=\"quiet\">Mermaid diagram</span>"));
    assert!(found(r#"<a class="button" href="\/raw\/\d+" download="Fees\.pdf">Download<\/a>"#, text));
    assert!(text.contains("<pre><code>flowchart LR\n  x --&gt; y\n</code></pre>"));
    assert!(text.contains("<a href=\"https://example.org/rules\" rel=\"noopener noreferrer\" class=\"bare\">"));
    assert!(text.contains("<noscript>"));
}

#[tokio::test]
async fn keeps_raw_html_as_text_adds_no_script_and_keeps_the_security_policy() {
    let world = world().await;
    world.start().await;
    world.open().await;
    let answer = world.page("/w/concepts/Clearing.md", "").await;
    let html = answer.text();
    assert!(html.contains("The bank sends the &lt;b&gt;files&lt;/b&gt; at night. &lt;script&gt;alert(1)&lt;/script&gt;"));
    assert_eq!(html.matches("<script").count(), world.shell.matches("<script").count());
    assert!(!found(r" on[a-z]+=", &html));
    assert!(answer.header("content-security-policy").contains("script-src 'self' 'wasm-unsafe-eval'"));
    assert_eq!(answer.header("content-security-policy"), world.page("/recent", "").await.header("content-security-policy"));
}

#[tokio::test]
async fn is_what_a_visitor_reads_whoever_asks() {
    let world = world().await;
    world.start().await;
    world.open().await;
    let home = world.revision_of("Home.md").await;
    let proposed = json!({ "message": "Proposed", "publish": false, "edits": [write("Home.md", "# The wiki of payments\n\nNot decided yet.\n", Some(home))] });
    world.ask("POST", "/api/changes", &world.owner, Some(proposed)).await;
    for cookie in ["", world.owner.as_str()] {
        // A closed folder, a deleted page and a page nobody wrote answer the same.
        for path in
            ["/w/staff/Pay.md", "/w/staff/Pay", "/w/Gone.md", "/w/nothing.md", "/w/", "/search?q=salary", "/graph", "/history/Home.md"]
        {
            world.plain(path, cookie).await;
        }
        let html = world.page("/w/concepts/Clearing.md", cookie).await.text();
        // The owner reads the closed page; the page that everyone gets links to nothing there.
        assert!(html.contains("<a class=\"missing\">staff/Pay</a>"));
        assert!(!found(r"salary|\/w\/staff", &html));
        let first = world.page("/", cookie).await.text();
        assert!(first.contains("Start with"));
        assert!(!first.contains("Not decided yet"));
        assert!(first.contains("<a class=\"missing\">nobody wrote</a>"));
        assert!(!first.contains("/new?path="));
    }
    // A page that moves into a closed folder leaves the public at once, at both addresses.
    world.moved("Move", "concepts/Clearing.md", "staff/Clearing.md").await;
    for path in ["/w/concepts/Clearing.md", "/w/staff/Clearing.md"] {
        world.plain(path, &world.owner).await;
    }
}

#[tokio::test]
async fn is_the_first_page_at_the_address_of_the_wiki_under_one_address() {
    let world = world().await;
    world.start().await;
    world.open().await;
    for path in ["/", "/w/Home.md", "/w/home"] {
        let html = world.html(path).await;
        assert!(html.contains("<title>The wiki of payments · lonely-wiki</title>"), "{path}");
        assert!(html.contains("<link rel=\"canonical\" href=\"https://wiki.example.com/\">"), "{path}");
        assert!(html.contains("data-prepared=\"Home.md\""), "{path}");
    }
    // Without a first page there is nothing to draw.
    world.moved("Rename", "Home.md", "Start.md").await;
    world.plain("/", "").await;
    // A page that moved answers at the address it had, and names the one it has.
    assert!(world.html("/w/Home.md").await.contains("<link rel=\"canonical\" href=\"https://wiki.example.com/w/Start.md\">"));
}

#[tokio::test]
async fn gives_the_title_and_the_words_of_a_document_that_is_not_a_page() {
    let world = world().await;
    world.start().await;
    world.open().await;
    let diagram = world.html("/w/concepts/flow.mmd").await;
    assert!(diagram.contains("<title>flow · lonely-wiki</title>"));
    assert!(diagram.contains("<meta name=\"description\" content=\"flowchart LR issuer Issuer acquirer Acquirer\">"));
    assert!(diagram.contains("<main class=\"screen document wide\">"));
    assert!(found(r"<svg [^>]*><rect [^>]*\/><\/svg>Mermaid diagram<\/span>", &diagram));
    assert!(found(r#"<p class="words">flowchart LR\s+issuer Issuer\s+acquirer Acquirer\s*<\/p>"#, &diagram));
    let image = world.html("/w/concepts/card.png").await;
    assert!(found(r#"<div class="sheet"><img class="picture" alt="card" src="\/raw\/(\d+)"><\/div>"#, &image));
    assert!(found(r#"<meta property="og:image" content="https:\/\/wiki\.example\.com\/raw\/\d+">"#, &image));
    assert!(image.contains("<meta name=\"description\" content=\"Image, concepts/card.png\">"));
    // The bytes of an image are not in the page: the browser asks for them.
    assert!(!image.contains(PNG));
    let file = world.html("/w/concepts/Fees.pdf").await;
    assert!(found(
        r#"<strong>Fees\.pdf<\/strong><span class="quiet">PDF<\/span><\/span><a class="button" href="\/raw\/\d+" download="Fees\.pdf">Download<\/a>"#,
        &file
    ));
    assert!(!file.contains(&pdf()));
    world.publish(&world.owner, "A table", vec![write("rates.csv", &STANDARD.encode("country,rate\nBrazil,<2%>\n"), None)]).await;
    assert!(world.html("/w/rates.csv").await.contains("<p class=\"words\">country,rate\nBrazil,&lt;2%&gt;\n</p>"));
}

#[tokio::test]
async fn speaks_portuguese_to_a_browser_that_asks_for_it_first_with_the_words_of_the_screens() {
    let world = world().await;
    world.start().await;
    world.open().await;
    let html = world.page_in("/w/concepts/Clearing.md", "pt-BR,pt;q=0.9,en;q=0.8").await;
    assert!(found(
        r"Página<\/span><span>Criado por <strong>owner<\/strong>, <!-- -->\d{1,2} de [a-zç]{3}\. de \d{4}<\/span><span>Última edição por <strong>owner<\/strong>, ",
        &html
    ));
    assert!(html.contains("<span class=\"quiet\">Diagrama Mermaid</span>"));
    assert!(found(r#"download="Fees\.pdf">Baixar<\/a>"#, &html));
    assert!(world.page_in("/w/concepts/Clearing.md", "en-GB,pt;q=0.9").await.contains("Created by <strong>owner</strong>"));
    // The two dictionaries say the same: what the server draws is what the screens draw after it.
    let screens = std::fs::read_to_string(root().join("apps/web/src/words.pt.ts")).unwrap();
    let mut shared = 0;
    for (english, portuguese) in PORTUGUESE {
        let key = format!("\n  {}: ", json!(english));
        if let Some(at) = screens.find(&key) {
            let line = screens[at + key.len()..].lines().next().unwrap();
            assert_eq!(line, format!("{},", json!(portuguese)), "{english}");
            shared += 1;
        }
    }
    assert!(shared >= 6, "the screens say {shared} of the sentences");
    for said in ["Created by {who}, {when}", "Last edited by {who}, {when}", "(agent)", "Page", "Mermaid diagram", "Download"] {
        assert!(PORTUGUESE.iter().any(|(english, _)| *english == said), "{said}");
    }
}

#[tokio::test]
async fn names_an_agent_as_the_screens_do() {
    let world = world().await;
    let bot = NewPrincipal {
        name: "bot".to_owned(),
        kind: Kind::Agent,
        role: Role::Proposer,
        publish_under: vec!["notes/".to_owned()],
        email: None,
    };
    let bot = world.kit.principals().create(&bot).await.unwrap().principal;
    world.wiki.write(&bot, "A note", true, &[page_with("notes/A.md", "# A <note>\n\nBy an agent.\n")]).await;
    world.open().await;
    let html = world.html("/w/notes/A.md").await;
    assert!(html.contains("<h1>A &lt;note&gt;</h1>"));
    assert!(html.contains("Created by <strong>bot</strong> (agent), "));
}

// ---------------------------------------------------------------------------------------------
// robots.txt and the sitemap

#[tokio::test]
async fn tell_every_crawler_to_stay_out_of_a_wiki_that_is_not_public() {
    let world = world().await;
    let robots = world.ask("GET", "/robots.txt", "", None).await;
    assert!(robots.header("content-type").starts_with("text/plain"));
    assert_eq!(robots.text(), "User-agent: *\nDisallow: /\n");
    assert_eq!(world.ask("GET", "/sitemap.xml", "", None).await.status, 404);
    assert_eq!(world.ask("GET", "/sitemap.xml", &world.owner, None).await.status, 404);
}

#[tokio::test]
async fn allow_the_pages_of_a_public_one_and_keep_crawlers_out_of_what_needs_a_sign_in_or_a_script() {
    let world = world().await;
    world.open().await;
    let robots = world.ask("GET", "/robots.txt", "", None).await.text();
    let lines: Vec<&str> = robots.split('\n').collect();
    assert_eq!(lines[..2], ["User-agent: *", "Allow: /"]);
    for path in ["/api/", "/mcp", "/edit/", "/history/", "/sign-in"] {
        assert!(lines.contains(&format!("Disallow: {path}").as_str()), "{path}");
    }
    assert!(lines.contains(&"Sitemap: https://wiki.example.com/sitemap.xml"));
    assert!(!lines.iter().any(|line| found(r"^Disallow: \/(w|raw|assets)?\/?$", line)));
    // Every screen but a document is closed to crawlers: a screen added later must be named here too.
    let main = std::fs::read_to_string(root().join("apps/web/src/main.tsx")).unwrap();
    let screens: Vec<&str> = Pattern::new(r#"case "([a-z-]+)":"#, "g").all(&main).iter().map(|one| one.group(1)).collect();
    assert!(screens.contains(&"upkeep"));
    for screen in screens.iter().filter(|screen| **screen != "w") {
        let closed = lines.iter().any(|line| *line == format!("Disallow: /{screen}") || *line == format!("Disallow: /{screen}/"));
        assert!(closed, "{screen}");
    }
}

#[tokio::test]
async fn list_every_document_that_a_visitor_reads_with_the_day_it_last_changed() {
    let world = world().await;
    let edits = vec![
        write("Home.md", "# Home\n", None),
        write("concepts/A & B.md", "# A & B\n", None),
        write("concepts/card.png", PNG, None),
        write("staff/Pay.md", "# Pay\n", None),
        write("Gone.md", "# Gone\n", None),
    ];
    world.publish(&world.owner, "Start", edits).await;
    world
        .publish(
            &world.owner,
            "Remove",
            vec![json!({ "action": "delete", "path": "Gone.md", "base_revision": world.revision_of("Gone.md").await })],
        )
        .await;
    world.close("staff").await;
    world.open().await;
    let response = world.ask("GET", "/sitemap.xml", &world.owner, None).await;
    assert_eq!(response.header("content-type"), "application/xml; charset=utf-8");
    assert_eq!(response.header("cache-control"), "no-cache");
    let text = response.text();
    assert!(text.contains("<loc>https://wiki.example.com/w/concepts/A%20%26%20B.md</loc>"));
    let urlset = parse(&text);
    assert_eq!(urlset.attribute("xmlns"), "http://www.sitemaps.org/schemas/sitemap/0.9");
    let today = &Moment::now().iso()[..10];
    let listed: Vec<(&str, &str)> =
        urlset.children("url").map(|url| (url.child("loc").text.as_str(), url.child("lastmod").text.as_str())).collect();
    assert_eq!(
        listed,
        [
            ("https://wiki.example.com/w/concepts/A%20%26%20B.md", today),
            ("https://wiki.example.com/w/concepts/card.png", today),
            ("https://wiki.example.com/", today)
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// the feed

#[tokio::test]
async fn does_not_exist_while_the_wiki_is_not_public() {
    let world = world().await;
    world.publish(&world.owner, "Start", vec![write("Home.md", "# Home\n", None)]).await;
    assert_eq!(world.ask("GET", "/feed.xml", "", None).await.status, 404);
    assert_eq!(world.ask("GET", "/feed.xml", &world.owner, None).await.status, 404);
}

#[tokio::test]
async fn tells_the_last_published_changes_what_changed_who_when_with_a_link_to_the_page() {
    let world = world().await;
    let (_, token) = world.kit.create("Bia <Reis> & co", Kind::Person, Role::Editor, Some("bia@x.test")).await;
    let bia = world.kit.enter(json!({ "token": token })).await.cookie();
    world
        .publish(&world.owner, "Start the wiki", vec![write("Home.md", "# Home\n", None), write("concepts/A & B.md", "# A & B\n", None)])
        .await;
    let more = write("concepts/A & B.md", "# A & B\n\nMore.\n", Some(world.revision_of("concepts/A & B.md").await));
    world.publish(&bia, "Say <b>more</b> & \"quote\" it\u{1}", vec![more]).await;
    world
        .ask(
            "POST",
            "/api/changes",
            &bia,
            Some(json!({ "message": "Only proposed", "publish": false, "edits": [write("Later.md", "# Later\n", None)] })),
        )
        .await;
    world.open().await;
    let response = world.ask("GET", "/feed.xml", "", None).await;
    assert_eq!(response.status, 200);
    assert_eq!(response.header("content-type"), "application/atom+xml; charset=utf-8");
    let text = response.text();
    assert!(!text.contains('\u{1}'));
    assert!(!text.contains("Only proposed"));
    let feed = parse(&text);
    assert_eq!(feed.attribute("xmlns"), "http://www.w3.org/2005/Atom");
    assert_eq!(feed.child("title").text, "lonely-wiki: the last changes");
    assert_eq!(feed.child("id").text, "https://wiki.example.com/");
    let links = |node: &Node| -> Vec<(String, String, String)> {
        node.children("link")
            .map(|link| (link.attribute("rel").to_owned(), link.attribute("type").to_owned(), link.attribute("href").to_owned()))
            .collect()
    };
    let link = |rel: &str, kind: &str, href: &str| (rel.to_owned(), kind.to_owned(), href.to_owned());
    assert_eq!(
        links(&feed),
        [
            link("self", "application/atom+xml", "https://wiki.example.com/feed.xml"),
            link("alternate", "text/html", "https://wiki.example.com/")
        ]
    );
    let entries: Vec<&Node> = feed.children("entry").collect();
    assert_eq!(entries.len(), 2);
    let (last, first) = (entries[0], entries[1]);
    assert_eq!(feed.child("updated").text, last.child("updated").text);
    assert_eq!(last.child("id").text, "https://wiki.example.com/feed.xml#change-2");
    assert_eq!(last.child("title").text, "A & B");
    assert_eq!(last.child("author").child("name").text, "Bia <Reis> & co");
    assert_eq!(last.child("summary").text, "Say <b>more</b> & \"quote\" it");
    assert_eq!(links(last), [link("alternate", "text/html", "https://wiki.example.com/w/concepts/A%20%26%20B.md")]);
    assert!(found(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$", &last.child("updated").text));
    assert_eq!(last.child("content").attribute("type"), "html");
    // The content is HTML inside XML: what the author of a change wrote is text in both.
    assert_eq!(
        last.child("content").text,
        "<p>Say &lt;b&gt;more&lt;/b&gt; &amp; &quot;quote&quot; it</p><ul><li><a href=\"https://wiki.example.com/w/concepts/A%20%26%20B.md\">A &amp; B</a>, changed</li></ul>"
    );
    assert_eq!(first.child("title").text, "Home and 1 other document");
    assert_eq!(first.child("author").child("name").text, "owner");
    assert_eq!(first.child("summary").text, "Start the wiki");
    assert_eq!(links(first), [link("alternate", "text/html", "https://wiki.example.com/")]);
    assert!(first.child("content").text.contains("<li><a href=\"https://wiki.example.com/\">Home</a>, new</li>"));
}

#[tokio::test]
async fn shows_of_a_change_only_what_a_visitor_reads_and_not_its_message_when_it_touches_a_closed_folder() {
    let world = world().await;
    let owner = &world.owner;
    world.publish(owner, "Start", vec![write("Home.md", "# Home\n", None), write("Gone.md", "# Gone\n", None)]).await;
    let news = write("Home.md", "# Home\n\nNews.\n", Some(world.revision_of("Home.md").await));
    world.publish(owner, "Raise the pay of Ana", vec![news, write("staff/Pay.md", "# Pay\n", None)]).await;
    world
        .publish(owner, "Only the staff", vec![write("staff/Pay.md", "# Pay\n\nMore.\n", Some(world.revision_of("staff/Pay.md").await))])
        .await;
    world
        .publish(
            owner,
            "Remove what is old",
            vec![json!({ "action": "delete", "path": "Gone.md", "base_revision": world.revision_of("Gone.md").await })],
        )
        .await;
    world.publish(owner, "An old name", vec![write("Draft.md", "# The secret name\n", None)]).await;
    world.publish(owner, "A new name", vec![write("Draft.md", "# Public name\n", Some(world.revision_of("Draft.md").await))]).await;
    world.close("staff").await;
    world.open().await;
    let text = world.ask("GET", "/feed.xml", owner, None).await.text();
    assert!(!found(r"Pay|staff|Raise|Only the staff|Gone|Remove what is old|secret name", &text));
    let feed = parse(&text);
    let told: Vec<(&str, Option<&str>)> = feed
        .children("entry")
        .map(|entry| (entry.child("title").text.as_str(), entry.find("summary").map(|summary| summary.text.as_str())))
        .collect();
    assert_eq!(told, [("Public name", Some("A new name")), ("Public name", Some("An old name")), ("Home", None), ("Home", Some("Start"))]);
    assert_eq!(
        feed.children("entry").nth(2).unwrap().child("content").text,
        "<ul><li><a href=\"https://wiki.example.com/\">Home</a>, changed</li></ul>"
    );
    // A page that moves into a closed folder takes what was told about it.
    world.moved("Hide it", "Draft.md", "staff/Draft.md").await;
    let after = parse(&world.ask("GET", "/feed.xml", "", None).await.text());
    assert_eq!(after.children("entry").map(|entry| entry.child("title").text.as_str()).collect::<Vec<_>>(), ["Home", "Home"]);
}

#[tokio::test]
async fn stops_at_50_changes_and_is_a_valid_feed_with_none() {
    let world = world().await;
    world.open().await;
    let before = Moment::now();
    let empty = parse(&world.ask("GET", "/feed.xml", "", None).await.text());
    assert!(empty.find("entry").is_none());
    assert!(found(r"^\d{4}-", &empty.child("updated").text));
    // With nothing to tell, the feed was updated now.
    assert!(*empty.child("updated").text >= *before.iso() && *empty.child("updated").text <= *Moment::now().iso());
    let owner = world.kit.principals().by_token(&world.owner_token).await.unwrap().unwrap();
    for turn in 1..=53 {
        world.wiki.write(&owner, &format!("Turn {turn}"), true, &[page_with("Home.md", &format!("# Home\n\n{turn}\n"))]).await;
    }
    let feed = parse(&world.ask("GET", "/feed.xml", "", None).await.text());
    let entries: Vec<&Node> = feed.children("entry").collect();
    assert_eq!(entries.len(), 50);
    assert_eq!((entries[0].child("summary").text.as_str(), entries[49].child("summary").text.as_str()), ("Turn 53", "Turn 4"));
}

// ---------------------------------------------------------------------------------------------
// The cases of `fixtures/server/public.json`, which the TypeScript wrote

#[derive(Deserialize)]
struct Escaped {
    value: String,
    text: String,
}

#[derive(Deserialize)]
struct Accepted {
    accept: Option<String>,
    language: String,
}

#[derive(Deserialize)]
struct Day {
    at: String,
    en: String,
    pt: String,
}

#[derive(Deserialize)]
struct Asked {
    path: String,
    accept: Option<String>,
    status: u16,
    #[serde(rename = "type")]
    kind: Option<String>,
    cache: Option<String>,
    vary: Option<String>,
    robots: Option<String>,
    body: Option<String>,
}

#[derive(Deserialize)]
struct Fixture {
    about: String,
    shell: String,
    address: String,
    texts: Vec<Escaped>,
    languages: Vec<Accepted>,
    days: Vec<Day>,
    steps: Vec<Value>,
}

fn fixture() -> Fixture {
    let fixture: Fixture = serde_json::from_str(&std::fs::read_to_string(written::fixtures().join("public.json")).unwrap()).unwrap();
    assert!(fixture.about.contains("apps/server/test/fixtures.public.test.ts"), "the fixture says how it was made");
    fixture
}

#[test]
fn writes_a_value_as_text_of_html_as_the_typescript_does() {
    let texts = fixture().texts;
    assert!(texts.len() >= 50);
    for one in &texts {
        assert_eq!(text(&one.value), one.text, "{:?}", one.value);
    }
}

#[test]
fn reads_the_language_of_a_browser_as_the_typescript_does() {
    let languages = fixture().languages;
    assert!(languages.len() >= 40);
    for one in &languages {
        assert_eq!(language_of(one.accept.as_deref()).as_str(), one.language, "{:?}", one.accept);
    }
}

#[test]
fn writes_a_day_as_node_does() {
    let days = fixture().days;
    assert!(days.len() >= 600);
    for one in &days {
        assert_eq!(day(&one.at, Language::En).as_deref(), Some(one.en.as_str()), "{}", one.at);
        assert_eq!(day(&one.at, Language::Pt).as_deref(), Some(one.pt.as_str()), "{}", one.at);
    }
    for wrong in ["", "soon", "2026-13-01T00:00:00.000Z", "2026-00-01T00:00:00.000Z", "2026-1x-01", "12-24"] {
        assert_eq!(day(wrong, Language::En), None, "{wrong}");
    }
}

/// The tables that the file keeps, in the order in which their rows go in, each with its
/// columns: `TABLES` of `apps/server/test/fixtures.public.test.ts`.
const TABLES: [(&str, &[&str]); 4] = [
    ("changes", &["id", "status", "author_id", "message", "created_at", "decided_by", "decided_at", "note"]),
    ("documents", &["id", "path", "path_key", "kind", "title", "tags", "deleted", "current_revision_id"]),
    ("revisions", &["id", "document_id", "change_id", "action", "path", "kind", "title", "content", "created_at"]),
    ("edits", &["id", "change_id", "action", "path", "new_path", "content", "base_revision_id", "revision_id"]),
];

/// Puts in the database the rows that the wiki of the TypeScript wrote, as they are.
async fn put(kit: &Kit, rows: &Value) {
    for (table, columns) in TABLES {
        let list = columns.join(", ");
        let sql = format!(
            "insert into {table} ({list}) overriding system value select {list} from json_populate_recordset(null::{table}, $1::json)"
        );
        kit.db().execute(&sql, &[&rows[table]]).await.unwrap();
    }
    let settings = "insert into settings (key, value) select key, value from json_populate_recordset(null::settings, $1::json)
                    on conflict (key) do update set value = excluded.value";
    kit.db().execute(settings, &[&rows["settings"]]).await.unwrap();
}

#[tokio::test]
async fn answers_every_address_of_a_wiki_that_lived_as_the_typescript_does() {
    let fixture = fixture();
    assert_eq!(fixture.shell, shell(), "the page of the screens changed: write the file again");
    assert_eq!(fixture.address, ADDRESS);
    let kit = kit_with(&fixture.shell).await;
    // The owner is the first access, as in the TypeScript.
    kit.owner_token().await;
    let (mut asked, mut drawn, mut wrong) = (0, 0, Vec::new());
    for step in &fixture.steps {
        if let Some(access) = step.get("access") {
            let made = kit.principals().create(&serde_json::from_value::<NewPrincipal>(access.clone()).unwrap()).await.unwrap();
            assert_eq!(json!(made.principal.id), step["id"], "the access has the number that the TypeScript gave it");
        } else if let Some(rows) = step.get("rows") {
            put(&kit, rows).await;
        } else if let Some(close) = step.get("close") {
            let readers: Vec<i32> = serde_json::from_value(close["readers"].clone()).unwrap();
            kit.principals().close(close["folder"].as_str().unwrap(), &readers, &[], Mode::Read).await.unwrap();
        } else if let Some(on) = step.get("public") {
            kit.principals().set_public(on.as_bool().unwrap()).await.unwrap();
        } else {
            for one in serde_json::from_value::<Vec<Asked>>(step["ask"].clone()).unwrap() {
                let headers: Vec<(&str, &str)> = one.accept.iter().map(|accept| ("accept-language", accept.as_str())).collect();
                let answer = kit.send("GET", &one.path, &headers, None).await;
                let header = |name: &str| answer.headers.get(name).map(|value| value.to_str().unwrap().to_owned());
                let said = (answer.status, header("content-type"), header("cache-control"), header("vary"), header("x-robots-tag"));
                let expected = (one.status, one.kind.clone(), one.cache.clone(), one.vary.clone(), one.robots.clone());
                let body = one.body.as_deref().unwrap_or(&fixture.shell);
                asked += 1;
                drawn += usize::from(one.body.as_ref().is_some_and(|body| body.contains("data-prepared")));
                if said != expected {
                    wrong.push(format!("{} for {:?}\n  Node: {expected:?}\n  Rust: {said:?}", one.path, one.accept));
                } else if answer.text() != body {
                    let text = answer.text();
                    let at = text
                        .bytes()
                        .zip(body.bytes())
                        .position(|(ours, theirs)| ours != theirs)
                        .unwrap_or_else(|| text.len().min(body.len()));
                    let from = (0..=at.saturating_sub(80))
                        .rev()
                        .find(|place| text.is_char_boundary(*place) && body.is_char_boundary(*place))
                        .unwrap_or(0);
                    let part = |whole: &str| whole[from..].chars().take(240).collect::<String>();
                    wrong.push(format!(
                        "{} for {:?}, at byte {at}\n  Node: {:?}\n  Rust: {:?}",
                        one.path,
                        one.accept,
                        part(body),
                        part(&text)
                    ));
                }
            }
        }
    }
    assert!(asked >= 150 && drawn >= 100, "{asked} addresses were asked, and {drawn} were a document drawn");
    assert!(wrong.is_empty(), "{} of {asked} answers differ:\n{}", wrong.len(), wrong.join("\n"));
}

// ---------------------------------------------------------------------------------------------
// What the TypeScript tests leave out

/// What closes a title, an attribute, a script and a line of JavaScript, and the two marks
/// that HTML reads.
const HOSTILE: &str = "</title></script>\"><script>alert(1)</script><img src=x onerror=alert(2)>'&\u{2028}\u{1}";
/// The same for the name of the wiki, which has at most 60 characters and whose spaces of any
/// kind the settings make one plain space.
const SITE: &str = "</title></script>\"><script>alert(1)</script>'&";

#[tokio::test]
async fn writes_a_title_a_path_a_name_and_a_text_made_to_break_out_as_text_in_every_place() {
    let world = world().await;
    let owner = world.kit.principals().by_token(&world.owner_token).await.unwrap().unwrap();
    let agent = NewPrincipal {
        name: HOSTILE.to_owned(),
        kind: Kind::Agent,
        role: Role::Proposer,
        publish_under: vec!["in/".to_owned()],
        email: None,
    };
    let agent = world.kit.principals().create(&agent).await.unwrap().principal;
    let pages = [
        page_with("in/Page.md", &format!("# Page\n\n{HOSTILE}\n\n![[card.png]]\n")),
        page_with("in/flow.mmd", &format!("flowchart LR\n  a[\"{}\"] --> b\n", HOSTILE.replace('"', "'"))),
        page_with("in/card.png", PNG),
        page_with("in/table.csv", &STANDARD.encode(HOSTILE)),
    ];
    world.wiki.write(&agent, HOSTILE, true, &pages).await;
    world.wiki.write(&owner, "A logo", true, &[page_with("logo.png", PNG)]).await;
    let saved = world.ask("POST", "/api/settings", &world.owner, Some(json!({ "name": SITE, "logo": "logo.png", "menu": [] }))).await;
    assert_eq!(saved.status, 200, "{}", saved.text());
    // The wiki refuses such a title and such a path, so they are written where it keeps them:
    // what this module writes does not depend on what another lets in.
    let db = world.kit.db();
    for (path, extension) in [("in/Page.md", ".md"), ("in/flow.mmd", ".mmd"), ("in/card.png", ".png"), ("in/table.csv", ".c\"s<v")] {
        let hostile = format!("{HOSTILE}/{HOSTILE}{extension}");
        db.execute(
            "update documents set path = $2, path_key = $3, title = $4 where path = $1",
            &[&path, &hostile, &fold(&hostile), &HOSTILE],
        )
        .await
        .unwrap();
    }
    world.open().await;
    let shell_scripts = world.shell.matches("<script").count();
    let escaped = text(HOSTILE);
    assert_eq!(
        escaped,
        "&lt;/title&gt;&lt;/script&gt;&quot;&gt;&lt;script&gt;alert(1)&lt;/script&gt;&lt;img src=x onerror=alert(2)&gt;&#39;&amp;\u{2028}"
    );
    let encoded = lonely_wiki_core::js::encode_uri_component(HOSTILE);
    for (extension, accept) in [(".md", "en"), (".md", "pt"), (".mmd", "en"), (".png", "pt"), (".c\"s<v", "en")] {
        let address = format!("/w/{encoded}/{encoded}{}", lonely_wiki_core::js::encode_uri_component(extension));
        let html = world.page_in(&address, accept).await;
        assert!(html.contains("data-prepared=\""), "{extension} is drawn: {}", &html[..html.len().min(300)]);
        // No tag but those of the server and of the page of the screens, and no attribute that
        // a person wrote.
        assert_eq!(html.matches("<script").count(), shell_scripts, "{extension}");
        assert_eq!(html.matches("</title>").count(), 1, "{extension}");
        assert_eq!(html.matches("<img src=x").count(), 0, "{extension}");
        let tags = tags(&html);
        assert!(tags.iter().all(|(_, attributes)| attributes.iter().all(|(name, _)| !name.starts_with("on"))), "{extension}");
        // A picture is the logo or the picture of the document, and nothing loads from elsewhere.
        for (name, attributes) in tags.iter().filter(|(name, _)| name == "img") {
            let of = |wanted: &str| attributes.iter().find(|(name, _)| name == wanted).map_or("", |(_, value)| value.as_str());
            assert!(
                ["logo", "picture"].contains(&of("class")) && (of("src").starts_with("/raw/") || of("src").starts_with("/logo?v=")),
                "{name} {attributes:?}"
            );
        }
        // The text of a page is the Markdown's, which keeps a control character as markdown-it
        // does. Around it, the server leaves out what XML refuses.
        assert!(!html.split("<div class=\"prose\">").next().unwrap().contains('\u{1}'), "{extension}");
        assert_eq!(html.contains('\u{1}'), extension == ".md", "{extension}");
        let escaped_extension = text(extension);
        // Each place where the server writes what a person wrote.
        let site = text(SITE);
        for place in [
            format!("<title>{escaped} · {site}</title>"),
            format!("<meta property=\"og:site_name\" content=\"{site}\">"),
            format!("<meta property=\"og:title\" content=\"{escaped}\">"),
            format!("title=\"{site}: the last changes\" href=\"https://wiki.example.com/feed.xml\">"),
            format!("<div class=\"shell\" data-prepared=\"{escaped}/{escaped}{escaped_extension}\">"),
            format!("<span class=\"brand-name\">{site}</span>"),
            "<span class=\"folder\">&lt;</span><span class=\"folder\">title&gt;&lt;</span>".to_owned(),
            format!("<h1>{escaped}</h1>"),
            format!("<strong>{escaped}</strong> ("),
            format!("<strong>{escaped}</strong>, <!-- -->"),
        ] {
            assert!(html.contains(&place), "{extension} has no {place}\n{html}");
        }
        // The address has every mark as an escape, and nothing else is an address of the page.
        let canonical = html.split("<link rel=\"canonical\" href=\"").nth(1).unwrap().split('"').next().unwrap();
        assert!(
            canonical.starts_with(
                "https://wiki.example.com/w/%3C/title%3E%3C/script%3E%22%3E%3Cscript%3Ealert(1)%3C/script%3E%3Cimg%20src%3Dx%20"
            ),
            "{canonical}"
        );
        assert!(
            canonical.contains("&#39;%26%E2%80%A8%01/%3C/title%3E") && !canonical.contains(['<', '>', '\'', ' ', '\u{2028}', '\u{1}']),
            "{canonical}"
        );
        assert!(html.contains(&format!("<meta property=\"og:url\" content=\"{canonical}\">")));
        let described = html.split("<meta name=\"description\" content=\"").nth(1).unwrap().split('"').next().unwrap();
        assert!(!described.contains(['<', '>']), "{described}");
        assert!(html.contains(&format!("<meta property=\"og:description\" content=\"{described}\">")));
        match extension {
            ".md" => assert!(html.contains(
                "<p>&lt;/title&gt;&lt;/script&gt;&quot;&gt;&lt;script&gt;alert(1)&lt;/script&gt;&lt;img src=x onerror=alert(2)&gt;'&amp;"
            )),
            ".mmd" => assert!(html.contains("<p class=\"words\">") && html.contains("&lt;script&gt;alert(1)&lt;/script&gt;")),
            ".png" => assert!(html.contains(&format!("<img class=\"picture\" alt=\"{escaped}\" src=\"/raw/"))),
            _ => {
                // The name of a file is what follows the last slash of its path.
                let name = format!("{}{escaped_extension}", text(HOSTILE.rsplit('/').next().unwrap()));
                assert!(html.contains(&format!("<strong>{name}</strong><span class=\"quiet\">C&quot;S&lt;V</span>")), "{html}");
                assert!(html.contains(&format!("download=\"{name}\">Download</a>")), "{html}");
            }
        }
    }
    // The sitemap and the feed are XML that a parser reads, with the same words in them.
    let sitemap = world.ask("GET", "/sitemap.xml", "", None).await.text();
    let places: Vec<String> = parse(&sitemap).children("url").map(|url| url.child("loc").text.clone()).collect();
    assert_eq!(places.len(), 5);
    assert!(places.iter().all(|place| !place.contains(['<', '>', '"', ' ', '\u{2028}', '\u{1}'])), "{places:?}");
    assert!(!sitemap.contains('\''), "an apostrophe is written as its entity");
    let feed_text = world.ask("GET", "/feed.xml", "", None).await.text();
    assert!(!feed_text.contains("<script") && !feed_text.contains('\u{1}'), "{feed_text}");
    let feed = parse(&feed_text);
    let told = HOSTILE.replace('\u{1}', "");
    assert_eq!(feed.child("title").text, format!("{SITE}: the last changes"));
    let entry = feed.children("entry").nth(1).unwrap();
    assert_eq!(entry.child("title").text, format!("{told} and 3 other documents"));
    // A parser gives a text without the spaces around it, and the separator of lines is one.
    assert_eq!(entry.child("author").child("name").text, told.trim());
    assert_eq!(entry.child("summary").text, told.trim());
    // The content is HTML that the feed carries as text: read as XML it is the HTML, in which
    // the words are text again.
    let content = &entry.child("content").text;
    assert!(content.starts_with(&format!("<p>{escaped}</p><ul><li><a href=\"https://wiki.example.com/w/%3C/title%3E")), "{content}");
    assert!(!content.contains("<script") && !content.contains("<img"), "{content}");
}

#[tokio::test]
async fn sends_the_page_of_the_screens_as_it_is_when_it_is_not_as_this_expects() {
    for odd in [
        "<!doctype html><title>wiki</title><div id=\"root\"></div>",
        "<!doctype html><title>wiki</title><div id=\"app\"></div><div id=\"app\"></div>",
        "<!doctype html><div id=\"app\"></div><title>wiki</title>",
        "<!doctype html><title>a<b></title><div id=\"app\"></div>",
        "<!doctype html><div id=\"app\"></div>",
    ] {
        let kit = kit_with(odd).await;
        let wiki = Written::new(&kit);
        kit.owner_token().await;
        let owner = kit.principals().by_token(&kit.principals().owner_token(true).await.unwrap().unwrap()).await.unwrap().unwrap();
        wiki.write(&owner, "Start", true, &[page_with("Home.md", "# Home\n\nWords.\n")]).await;
        kit.principals().set_public(true).await.unwrap();
        for path in ["/", "/w/Home.md"] {
            let answer = kit.send("GET", path, &[], None).await;
            assert_eq!((answer.status, answer.text().as_str(), answer.header("x-robots-tag")), (200, odd, "noindex"), "{path}");
        }
        // The module says so itself, whatever the language.
        assert_eq!(public::of(&kit.state).page(odd, Some("Home.md"), Language::Pt).await.unwrap(), None);
    }
    // A title and a place for the screens are all that it needs, and only the first title changes.
    let small = "<title></title><title>second</title>$&<div id=\"app\"></div>$'";
    let kit = kit_with(small).await;
    let wiki = Written::new(&kit);
    kit.owner_token().await;
    let owner = kit.principals().by_token(&kit.principals().owner_token(true).await.unwrap().unwrap()).await.unwrap().unwrap();
    wiki.write(&owner, "Start", true, &[page_with("Home.md", "# $& and '\n\nWords.\n")]).await;
    kit.principals().set_public(true).await.unwrap();
    let html = kit.send("GET", "/", &[], None).await.text();
    assert!(
        html.starts_with("<title>$&amp; and &#39; · lonely-wiki</title>\n    <meta name=\"description\" content=\"Words.\">"),
        "{html}"
    );
    assert!(
        html.contains("href=\"https://wiki.example.com/feed.xml\"><title>second</title>$&<div id=\"app\"><div class=\"shell\""),
        "{html}"
    );
    assert!(html.ends_with("</article></main></div></div>$'"), "{html}");
}

#[tokio::test]
async fn draws_nothing_of_what_a_visitor_does_not_read_whatever_the_address() {
    let world = world().await;
    world.start().await;
    world.open().await;
    let pages = public::of(&world.kit.state);
    // Asked of the module, with the path as an address names it and as nobody writes it.
    for path in [
        "staff/Pay.md",
        "/staff/Pay.md",
        "STAFF/pay",
        "staff/../staff/Pay.md",
        "Gone.md",
        "gone",
        "nothing.md",
        "",
        "/",
        "concepts",
        "concepts/",
    ] {
        assert_eq!(pages.page(&world.shell, Some(path), Language::En).await.unwrap(), None, "{path}");
    }
    // A file of the screens is not a document, and an address that only looks like one is none.
    for path in ["/index.html", "/w", "/W/Home.md", "/w/Home.md/", "/raw/1", "/w/..%2Fapi%2Fme"] {
        let answer = world.page(path, "").await;
        assert!(!answer.text().contains("data-prepared"), "{path}");
    }
    // A wiki that closes again draws nothing, and its sitemap and its feed are gone.
    world.ask("POST", "/api/visitors", &world.owner, Some(json!({ "on": false }))).await;
    assert_eq!(pages.page(&world.shell, None, Language::En).await.unwrap(), None);
    assert_eq!(pages.page(&world.shell, Some("Home.md"), Language::En).await.unwrap(), None);
    assert_eq!((pages.sitemap().await.unwrap(), pages.feed().await.unwrap()), (None, None));
    assert_eq!(pages.robots().await.unwrap(), "User-agent: *\nDisallow: /\n");
    for path in ["/sitemap.xml", "/feed.xml"] {
        let answer = world.ask("GET", path, &world.owner, None).await;
        assert_eq!((answer.status, answer.text().as_str(), answer.header("content-type")), (404, "Not found", "text/plain; charset=UTF-8"));
    }
}

/// The tags that open in some HTML, each with its attributes. A value is in double quotes, as
/// the server and the page of the screens write it, and one without them fails the test.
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

// ---------------------------------------------------------------------------------------------
// XML, as far as a feed and a sitemap write it

/// An element of XML: its name, its attributes, its elements, and its own text without the
/// spaces around it, which is how the parser of the TypeScript tests gives it.
#[derive(Debug, Default)]
struct Node {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<Node>,
    text: String,
}

impl Node {
    fn find(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    fn child(&self, name: &str) -> &Node {
        self.find(name).unwrap_or_else(|| panic!("<{}> has a <{name}>", self.name))
    }

    fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |child| child.name == name)
    }

    fn attribute(&self, name: &str) -> &str {
        self.attributes.iter().find(|(one, _)| one == name).map_or("", |(_, value)| value.as_str())
    }
}

/// A text of XML with its entities read. Any `<`, any `&` that starts no entity, and any
/// character that XML refuses fails the test.
fn plain(escaped: &str) -> String {
    let mut out = String::new();
    let mut rest = escaped;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let end = rest[at..].find(';').unwrap_or_else(|| panic!("an `&` that starts no entity in {escaped:?}"));
        out.push(match &rest[at + 1..at + end] {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            number => {
                let code = number.strip_prefix('#').unwrap_or_else(|| panic!("the entity &{number}; is not one of XML"));
                char::from_u32(code.strip_prefix('x').map_or_else(|| code.parse().unwrap(), |hex| u32::from_str_radix(hex, 16).unwrap()))
                    .unwrap()
            }
        });
        rest = &rest[at + end + 1..];
    }
    out.push_str(rest);
    assert!(!escaped.contains('<'), "a `<` in the text {escaped:?}");
    let allowed = |character: char| matches!(character, '\t' | '\n' | '\r' | ' '..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..);
    assert!(out.chars().all(allowed), "a character that XML refuses in {escaped:?}");
    out
}

/// Reads a document of XML, and fails the test when it is not well formed: what
/// `XMLValidator.validate` and `XMLParser.parse` do in the tests of the TypeScript.
fn parse(xml: &str) -> Node {
    let rest = xml.strip_prefix("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n").expect("the document starts with its declaration");
    let mut open: Vec<Node> = vec![Node::default()];
    let mut rest = rest;
    while let Some(at) = rest.find('<') {
        open.last_mut().unwrap().text.push_str(&plain(&rest[..at]));
        let end = rest[at..].find('>').expect("a tag closes");
        let tag = &rest[at + 1..at + end];
        rest = &rest[at + end + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            let mut closed = open.pop().unwrap();
            assert_eq!(closed.name, name, "</{name}> closes <{}>", closed.name);
            closed.text = closed.text.trim().to_owned();
            open.last_mut().expect("an element closes inside the document").children.push(closed);
            continue;
        }
        let (tag, empty) = tag.strip_suffix('/').map_or((tag, false), |tag| (tag, true));
        let (name, mut attributes) = tag.split_once(' ').unwrap_or((tag, ""));
        assert!(
            !name.is_empty() && name.chars().all(|character| character.is_ascii_alphanumeric() || character == ':'),
            "the name of <{tag}>"
        );
        let mut node = Node { name: name.to_owned(), ..Node::default() };
        while !attributes.trim().is_empty() {
            let (key, value) =
                attributes.trim_start().split_once("=\"").unwrap_or_else(|| panic!("an attribute of <{tag}> has no value in quotes"));
            let (value, after) = value.split_once('"').unwrap_or_else(|| panic!("a value of <{tag}> never closes"));
            node.attributes.push((key.to_owned(), plain(value)));
            attributes = after;
        }
        if empty {
            open.last_mut().unwrap().children.push(node);
        } else {
            open.push(node);
        }
    }
    assert!(rest.trim().is_empty(), "text after the document: {rest:?}");
    let mut document = open.pop().unwrap();
    assert!(open.is_empty() && document.name.is_empty(), "an element never closes");
    assert_eq!(document.children.len(), 1, "the document has one root");
    document.children.remove(0)
}
