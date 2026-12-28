//! What a public wiki gives to whoever runs no script: a search engine, a reader of feeds, a
//! browser with scripts turned off. Each document is drawn inside the page of the screens, and
//! the wiki has a `robots.txt`, a sitemap and a feed of its changes. Every answer here is what
//! a visitor reads, whoever asks, so a cache between the wiki and a reader never keeps
//! something private: nothing of a closed folder, of a proposal or of a wiki that is not public.
//!
//! The addresses that this module owns:
//!
//! | Address | Who | What |
//! |---|---|---|
//! | `GET /robots.txt` | anyone | What a crawler may open: nothing of a wiki that is not public, and the documents of one that is. |
//! | `GET /sitemap.xml` | anyone | Every document that a visitor reads, with the day it last changed. 404 while the wiki is not public. |
//! | `GET /feed.xml` | anyone | The last 50 published changes, as an Atom feed. 404 while the wiki is not public. |
//!
//! [`page`] is what [`crate::web`] sends for `/` and `/w/...` of a public wiki: the page of the
//! screens with the title, the description, the address and the text of the document in it.
//!
//! **Everything that a person wrote goes through [`text`]** before it is put in HTML or XML:
//! the title, the path, each part of it, the name of the wiki, the name of who wrote, the
//! words of a diagram, the message of a change. The text of a page is drawn by
//! [`render_page`], which keeps raw HTML as text.
//!
//! **A day is written in UTC**, where the Node server wrote it in the time zone of the
//! machine: a server in a container has its clock in UTC, and there the two wrote the same.
//! `docs/server-in-rust.md` lists the difference.
//!
//! Its tests: `crates/server/tests/public.rs`, and the cases of `fixtures/server/public.json`.

use std::sync::LazyLock;

use axum::Router;
use axum::extract::State;
use axum::http::HeaderValue;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use lonely_wiki_core::js::{Pattern, trim};
use lonely_wiki_core::{KINDS, Kind, extension_of, extract, squeeze};
use serde_json::Value;

use crate::db::Moment;
use crate::engine::Engine;
use crate::errors::{Error, Result};
use crate::highlights::target_of;
use crate::markdown::{MOST_WORDS, Page, Still, page_url, render_page, words_of};
use crate::principals::Principal;
use crate::state::AppState;
use crate::view::View;
use crate::{reply, settings, view};

/// The language of the few sentences that the server draws around a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// English.
    En,
    /// Portuguese.
    Pt,
}

impl Language {
    /// `en` or `pt`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Pt => "pt",
        }
    }
}

/// The Portuguese of the few sentences that the server draws around a document. They are the
/// sentences of the screens, which draw the same place a moment later, and a test holds each
/// one equal to its entry in `apps/web/src/words.pt.ts`.
pub const PORTUGUESE: [(&str, &str); 13] = [
    ("Created by {who}, {when}", "Criado por {who}, {when}"),
    ("Last edited by {who}, {when}", "Última edição por {who}, {when}"),
    ("(agent)", "(agente)"),
    ("Download", "Baixar"),
    ("Page", "Página"),
    ("lonely-chart story", "História do lonely-chart"),
    ("Excalidraw drawing", "Desenho do Excalidraw"),
    ("draw.io diagram", "Diagrama do draw.io"),
    ("BPMN process", "Processo BPMN"),
    ("Mermaid diagram", "Diagrama Mermaid"),
    ("Image", "Imagem"),
    ("File", "Arquivo"),
    (
        "This is the text of the page. The list of documents, the search and the diagrams need JavaScript.",
        "Este é o texto da página. A lista de documentos, a busca e os diagramas precisam de JavaScript.",
    ),
];

fn say(english: &'static str, language: Language) -> &'static str {
    if language == Language::En {
        return english;
    }
    PORTUGUESE.iter().find(|(said, _)| *said == english).map_or(english, |(_, portuguese)| portuguese)
}

/// A sentence with its places filled, in one reading of the sentence: what fills a place is
/// written as it is and is never read for another place, so a person whose name is `{when}`
/// keeps that name, and the day is written where the sentence has its own `{when}`.
fn filled(sentence: &str, places: &[(&str, &str)]) -> String {
    let mut written = String::with_capacity(sentence.len());
    let mut rest = sentence;
    let next =
        |rest: &str| places.iter().filter_map(|(place, with)| Some((rest.find(place)?, place.len(), *with))).min_by_key(|found| found.0);
    while let Some((at, length, with)) = next(rest) {
        written.push_str(&rest[..at]);
        written.push_str(with);
        rest = &rest[at + length..];
    }
    written.push_str(rest);
    written
}

static PORTUGUESE_FIRST: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\s*pt\b", "i"));
static TITLE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"<title>[^<]*<\/title>", ""));
static FIRST_HEADING: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\s*<h1[^>]*>[\s\S]*?<\/h1>", ""));
static PICTURE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r#"<img class="picture"[^>]* src="(\/raw\/\d+)""#, ""));

/// The language of the screens of a browser: Portuguese when it is the first one it asks for,
/// as `words.ts` decides. `accept` is its header `Accept-Language`.
///
/// ```
/// use lonely_wiki_server::public::{Language, language_of};
/// assert_eq!(language_of(Some("pt-BR,pt;q=0.9,en;q=0.8")), Language::Pt);
/// assert_eq!(language_of(Some("en-GB,pt;q=0.9")), Language::En);
/// assert_eq!(language_of(None), Language::En);
/// ```
#[must_use]
pub fn language_of(accept: Option<&str>) -> Language {
    if PORTUGUESE_FIRST.test(accept.unwrap_or_default()) { Language::Pt } else { Language::En }
}

/// The screens that are not a document. A crawler stays out: they need a sign-in, or a script.
const SCREENS: [&str; 18] = [
    "/edit/",
    "/history/",
    "/changes/",
    "/new",
    "/search",
    "/recent",
    "/review",
    "/graph",
    "/notices",
    "/highlights",
    "/study",
    "/admin",
    "/upkeep",
    "/files",
    "/account",
    "/access",
    "/settings",
    "/sign-in",
];

/// The most addresses that one sitemap holds, by its protocol.
const MOST_ADDRESSES: usize = 50_000;

/// A value as text inside HTML or XML. A character that XML refuses, such as a control
/// character, is left out.
///
/// ```
/// use lonely_wiki_server::public::text;
/// assert_eq!(text("</title><script>alert(\"1\")</script>"), "&lt;/title&gt;&lt;script&gt;alert(&quot;1&quot;)&lt;/script&gt;");
/// assert_eq!(text("it's a\u{1}b & c"), "it&#39;s ab &amp; c");
/// ```
#[must_use]
pub fn text(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + value.len() / 8);
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            // What `[^\t\n\r\u0020-\uD7FF\uE000-\uFFFD\u{10000}-\u{10FFFF}]` takes away.
            '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            other => out.push(other),
        }
    }
    out
}

const MONTHS: [(&str, &str); 12] = [
    ("Jan", "jan."),
    ("Feb", "fev."),
    ("Mar", "mar."),
    ("Apr", "abr."),
    ("May", "mai."),
    ("Jun", "jun."),
    ("Jul", "jul."),
    ("Aug", "ago."),
    ("Sep", "set."),
    ("Oct", "out."),
    ("Nov", "nov."),
    ("Dec", "dez."),
];

/// The day of a moment as the screens write it: what `Intl.DateTimeFormat` of Node 26 gives
/// with `dateStyle: "medium"`, for `en-US` and for `pt-BR`. `at` is a moment as `toISOString`
/// writes it, and the day is the one of UTC. Nothing when `at` is not such a moment.
///
/// ```
/// use lonely_wiki_server::public::{Language, day};
/// assert_eq!(day("2026-12-24T12:00:00.000Z", Language::En).as_deref(), Some("Dec 24, 2026"));
/// assert_eq!(day("2026-12-04T23:59:59.999Z", Language::Pt).as_deref(), Some("4 de dez. de 2026"));
/// assert_eq!(day("soon", Language::En), None);
/// ```
#[must_use]
pub fn day(at: &str, language: Language) -> Option<String> {
    let mut parts = at.split('T').next()?.rsplitn(3, '-');
    let (day, month, year): (u32, usize, i64) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    let (english, portuguese) = MONTHS.get(month.checked_sub(1)?)?;
    Some(match language {
        Language::En => format!("{english} {day}, {year}"),
        Language::Pt => format!("{day} de {portuguese} de {year}"),
    })
}

// The mark of the wiki and the two shapes of a kind, as `icons.tsx` draws them.
const MARK: &str = r#"<svg class="mark" width="22" height="22" viewBox="0 0 32 32" aria-hidden="true"><path d="M8 8v16h16" fill="none" stroke="currentColor" stroke-width="3"/><circle cx="8" cy="8" r="4.5" fill="currentColor"/><rect x="20" y="20" width="8" height="8" fill="currentColor"/></svg>"#;
const OF_PAGE: &str = r#"<svg class="kind-mark of-page" width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><circle cx="5" cy="5" r="3.25"/></svg>"#;
const OF_DIAGRAM: &str = r#"<svg class="kind-mark of-diagram" width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><rect x="1.5" y="1.5" width="7" height="7"/></svg>"#;

/// What the wiki is called when its owner gave it no name.
const PRODUCT: &str = "lonely-wiki";
/// The place of the screens in their page.
const APP: &str = r#"<div id="app"></div>"#;

fn feed_title(name: &str) -> String {
    format!("{name}: the last changes")
}

fn is_home(path: &str) -> bool {
    path.to_lowercase() == "home.md"
}

/// The first `most` UTF-16 units of a text, as `slice(0, most)` gives them and [`text`] then
/// keeps them: half of a character at the end is left out.
fn start(words: &str, most: usize) -> &str {
    let mut units = 0;
    for (place, character) in words.char_indices() {
        units += character.len_utf16();
        if units > most {
            return &words[..place];
        }
    }
    words
}

/// A text of a row, or the empty text.
fn said<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or_default()
}

/// The number of the version of a document, as a template of JavaScript writes it.
fn revision_of(document: &Value) -> String {
    document["revision"].as_i64().map_or_else(|| "null".to_owned(), |revision| revision.to_string())
}

/// The name of a kind for a person, in a language.
fn kind_name(kind: Kind, language: Language) -> &'static str {
    KINDS.iter().find(|info| info.kind == kind).map_or(kind.as_str(), |info| say(info.label, language))
}

/// The page of the screens with a document of a public wiki drawn in it, for whoever runs no
/// script. `path` is nothing for the first page, and `accept_language` is the header of the
/// request. Nothing when there is nothing a visitor reads there, and [`crate::web`] then sends
/// the page of the screens alone.
///
/// # Errors
/// When the database does not answer.
pub async fn page(state: &AppState, index: &str, path: Option<&str>, accept_language: Option<&str>) -> Result<Option<String>> {
    of(state).page(index, path, language_of(accept_language)).await
}

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new().route("/robots.txt", get(robots)).route("/sitemap.xml", get(sitemap)).route("/feed.xml", get(feed))
}

/// What a public wiki gives to whoever runs no script, for the wiki of a server.
#[must_use]
pub fn of(state: &AppState) -> Public {
    Public { state: state.clone() }
}

fn no_cache(mut response: Response) -> Response {
    response.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
}

/// A body that the server wrote, with its type: `c.body(text, 200, { "Content-Type": type })`.
fn written(body: Option<String>, kind: &'static str) -> Response {
    match body {
        Some(body) => no_cache(([(CONTENT_TYPE, HeaderValue::from_static(kind))], body).into_response()),
        None => reply::text(404, "Not found"),
    }
}

async fn robots(State(state): State<AppState>) -> Result<Response> {
    Ok(no_cache(reply::text(200, of(&state).robots().await?)))
}

async fn sitemap(State(state): State<AppState>) -> Result<Response> {
    Ok(written(of(&state).sitemap().await?, "application/xml; charset=utf-8"))
}

async fn feed(State(state): State<AppState>) -> Result<Response> {
    Ok(written(of(&state).feed().await?, "application/atom+xml; charset=utf-8"))
}

/// What a public wiki gives to whoever runs no script.
#[derive(Debug, Clone)]
pub struct Public {
    state: AppState,
}

impl Public {
    /// The address of the wiki as a browser opens it, without a last slash.
    fn address(&self) -> &str {
        &self.state.config().address
    }

    /// The wiki as a visitor reads it, or nothing while the owner did not open it.
    async fn visitor(&self) -> Result<Option<View>> {
        // Whether the wiki is public and what is closed to a visitor are asked together.
        let principals = self.state.principals();
        let (public, view) = tokio::try_join!(principals.is_public(), view::of(&self.state, Principal::visitor()))?;
        Ok(public.then_some(view))
    }

    /// The first page is at the address of the wiki itself, so that it has one address and not two.
    fn url_of(&self, path: &str) -> String {
        if is_home(path) { format!("{}/", self.address()) } else { format!("{}{}", self.address(), page_url(path)) }
    }

    /// The page of the screens with a document drawn in it: `path` as the address names it,
    /// or nothing for the first page. Nothing when there is nothing a visitor reads there, and
    /// then the answer is the page of the screens as it is.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn page(&self, index: &str, path: Option<&str>, language: Language) -> Result<Option<String>> {
        let Some(view) = self.visitor().await? else { return Ok(None) };
        // The first page is found among the documents that the wiki keeps for its links: the
        // list of the documents is not read for it, and what finds it finds its links too.
        let mut found = None;
        let at = match path {
            Some(path) => path.to_owned(),
            None => match view.finder_where(is_home).await? {
                Some(finder) => {
                    let home = finder.path().to_owned();
                    found = Some(finder);
                    home
                }
                None => return Ok(None),
            },
        };
        if at.is_empty() {
            return Ok(None);
        }
        let document = match view.read(&at).await {
            Ok(document) => document,
            Err(refused @ Error::Wiki { .. }) if refused.status() == 404 => return Ok(None),
            Err(other) => return Err(other),
        };
        let (path, title, content) = (said(&document, "path"), said(&document, "title"), said(&document, "content"));
        let kind: Kind =
            said(&document, "kind").parse().map_err(|_| Error::internal(format!("`{path}` has a kind that the wiki does not know.")))?;
        let name_of = move |one: Kind| kind_name(one, language).to_owned();
        let still = Still { kind_name: &name_of, download: say("Download", language) };
        // Who made the document, what its links find, and the name and the logo that the
        // owner chose, which the sidebar of the screens shows too: asked together.
        let settings = settings::of(&self.state);
        let finder = async {
            match found.filter(|finder| finder.path() == path) {
                _ if kind != Kind::Page => Ok(None),
                Some(finder) => Ok(Some(finder)),
                None => view.finder(path).await.map(Some),
            }
        };
        let (origin, finder, brand) = tokio::try_join!(view.origin(&document), finder, settings.brand(&view))?;
        let (body, described) = if let Some(finder) = finder {
            let find = |target: &str| target_of(&finder, target);
            let drawn = render_page(&self.state.part::<Engine>(), content, &find, None, Some(still)).await;
            let mut described = words_of(content, &find, title, MOST_WORDS);
            // The words are cut by UTF-16 units, and what is kept of a character of two units
            // cut in half is not text for XML: the half is left out.
            if described == "\u{fffd}…" && words_of(content, &find, title, usize::MAX / 2).starts_with(|first: char| first.len_utf16() == 2)
            {
                "…".clone_into(&mut described);
            }
            (text_of(title, &drawn), described)
        } else {
            let words = squeeze(&extract(kind, path, content).text);
            (words_of_document(&document, kind, still), start(trim(&words), 200).to_owned())
        };
        let described = if described.is_empty() { format!("{}, {path}", kind_name(kind, language)) } else { described };
        let url = self.url_of(path);
        let site = if brand.name.is_empty() { PRODUCT } else { &brand.name };
        let picture = if kind == Kind::Image {
            Some(format!("/raw/{}", revision_of(&document)))
        } else {
            PICTURE.first(&body).map(|found| found.group(1).to_owned())
        };
        let address = self.address();
        let mut head = vec![
            format!("<title>{} · {}</title>", text(title), text(site)),
            format!("<meta name=\"description\" content=\"{}\">", text(&described)),
            format!("<link rel=\"canonical\" href=\"{}\">", text(&url)),
            "<meta property=\"og:type\" content=\"article\">".to_owned(),
            format!("<meta property=\"og:site_name\" content=\"{}\">", text(site)),
            format!("<meta property=\"og:title\" content=\"{}\">", text(title)),
            format!("<meta property=\"og:description\" content=\"{}\">", text(&described)),
            format!("<meta property=\"og:url\" content=\"{}\">", text(&url)),
        ];
        if let Some(picture) = picture {
            head.push(format!("<meta property=\"og:image\" content=\"{}\">", text(&format!("{address}{picture}"))));
        }
        head.push(format!(
            "<link rel=\"alternate\" type=\"application/atom+xml\" title=\"{}\" href=\"{}/feed.xml\">",
            text(&feed_title(site)),
            text(address)
        ));
        let head = head.join("\n    ");
        // The screens write the day as a piece of text of its own. The comment splits the text
        // here in the same place, so that the letters fall on the same pixels when the screens
        // take over.
        let written_on = |value: &Value| {
            let at = value.as_str().unwrap_or_default();
            day(at, language)
                .map(|day| format!("<!-- -->{}", text(&day)))
                .ok_or_else(|| Error::internal(format!("`{at}` is not a moment.")))
        };
        let who = |name: &str, mark: &str| format!("<strong>{}</strong>{mark}", text(name));
        let agent = if origin["created_by_kind"] == "agent" { format!(" {}", say("(agent)", language)) } else { String::new() };
        let created = filled(
            say("Created by {who}, {when}", language),
            &[("{who}", &who(said(&origin, "created_by"), &agent)), ("{when}", &written_on(&origin["created_at"])?)],
        );
        let edited = filled(
            say("Last edited by {who}, {when}", language),
            &[("{who}", &who(said(&document, "author"), "")), ("{when}", &written_on(&document["updated_at"])?)],
        );
        let parts: Vec<&str> = path.split('/').collect();
        let where_it_is: String = parts
            .iter()
            .enumerate()
            .map(|(index, part)| {
                format!("<span class=\"{}\">{}</span>", if index == parts.len() - 1 { "file" } else { "folder" }, text(part))
            })
            .collect();
        let logo =
            brand.logo.as_deref().map_or_else(|| MARK.to_owned(), |logo| format!("<img class=\"logo\" src=\"{}\" alt=\"\">", text(logo)));
        // The same elements and classes as the screen of a document, so that the screens take
        // the place of this without anything moving. The actions need a script: their line is
        // empty.
        let drawn = [
            format!("<div class=\"shell\" data-prepared=\"{}\">", text(path)),
            format!(
                "<nav id=\"sidebar\" aria-label=\"Wiki\"><a class=\"brand\" href=\"/\">{logo}<span class=\"brand-name\">{}</span></a>",
                text(site)
            ),
            format!(
                "<noscript><p class=\"quiet\">{}</p></noscript></nav>",
                say("This is the text of the page. The list of documents, the search and the diagrams need JavaScript.", language)
            ),
            format!(
                "<main class=\"screen document{}\"><article><header class=\"document-head\">",
                if kind == Kind::Page { "" } else { " wide" }
            ),
            format!("<p class=\"where\">{where_it_is}</p><h1>{}</h1>", text(title)),
            format!(
                "<p class=\"byline\"><span class=\"kind\">{}{}</span><span>{created}</span><span>{edited}</span></p>",
                if kind == Kind::Page { OF_PAGE } else { OF_DIAGRAM },
                text(kind_name(kind, language))
            ),
            format!("<div class=\"toolbar\"></div></header>{body}</article></main></div>"),
        ]
        .concat();
        let mut pieces = index.split(APP);
        let (before, after, more) = (pieces.next().unwrap_or_default(), pieces.next(), pieces.next());
        // A page of the screens that is not as this expects is sent as it is, and the screens draw it.
        let (Some(after), None, true) = (after, more, TITLE.test(before)) else { return Ok(None) };
        Ok(Some(format!("{}<div id=\"app\">{drawn}</div>{after}", TITLE.replace_first(before, |_| head.clone()))))
    }

    /// A wiki that is not public tells every crawler to stay out. A public one opens its
    /// documents.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn robots(&self) -> Result<String> {
        if !self.state.principals().is_public().await? {
            return Ok("User-agent: *\nDisallow: /\n".to_owned());
        }
        let mut lines: Vec<String> =
            ["User-agent: *", "Allow: /", "Disallow: /api/", "Disallow: /mcp", "Disallow: /render/"].map(str::to_owned).to_vec();
        lines.extend(SCREENS.iter().map(|screen| format!("Disallow: {screen}")));
        lines.extend([String::new(), format!("Sitemap: {}/sitemap.xml", self.address()), String::new()]);
        Ok(lines.join("\n"))
    }

    /// Every document that a visitor reads, with the day it last changed. Nothing while the
    /// wiki is not public.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn sitemap(&self) -> Result<Option<String>> {
        let Some(view) = self.visitor().await? else { return Ok(None) };
        let mut lines = vec![
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>".to_owned(),
            "<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">".to_owned(),
        ];
        // The list that the wiki keeps: no value of JSON is made of a document.
        for document in view.listed().await?.iter().take(MOST_ADDRESSES) {
            // The day of UTC, which is the first ten letters of the moment.
            let changed = document.updated_at().get(..10).unwrap_or_default();
            lines.push(format!("  <url><loc>{}</loc><lastmod>{changed}</lastmod></url>", text(&self.url_of(document.path()))));
        }
        lines.extend(["</urlset>".to_owned(), String::new()]);
        Ok(Some(lines.join("\n")))
    }

    /// The last 50 published changes as an Atom feed: what changed, who, when, with a link to
    /// the page. A change that also touches a closed folder shows its open documents and not
    /// its message, as a webhook does. Nothing while the wiki is not public.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn feed(&self) -> Result<Option<String>> {
        let Some(view) = self.visitor().await? else { return Ok(None) };
        let settings = settings::of(&self.state);
        let (news, brand) = tokio::try_join!(view.news(Some(50)), settings.brand(&view))?;
        let site = if brand.name.is_empty() { PRODUCT } else { &brand.name };
        let address = text(self.address());
        let mut lines = vec![
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>".to_owned(),
            "<feed xmlns=\"http://www.w3.org/2005/Atom\">".to_owned(),
            format!("  <id>{address}/</id>"),
            format!("  <title>{}</title>", text(&feed_title(site))),
            format!("  <updated>{}</updated>", news.first().map_or_else(Moment::now, |latest| latest.at).iso()),
            format!("  <link rel=\"self\" type=\"application/atom+xml\" href=\"{address}/feed.xml\"/>"),
            format!("  <link rel=\"alternate\" type=\"text/html\" href=\"{address}/\"/>"),
            "  <generator>lonely-wiki</generator>".to_owned(),
        ];
        for change in &news {
            // A change with no document to show is not news.
            let Some(first) = change.documents.first() else { continue };
            let title = match change.documents.len() - 1 {
                0 => first.title.clone(),
                1 => format!("{} and 1 other document", first.title),
                others => format!("{} and {others} other documents", first.title),
            };
            // The content is HTML, which the feed carries as text: every value is escaped for
            // one and then for the other.
            let listed: String = change
                .documents
                .iter()
                .map(|document| {
                    let what = if document.created { "new" } else { "changed" };
                    format!("<li><a href=\"{}\">{}</a>, {what}</li>", text(&self.url_of(&document.path)), text(&document.title))
                })
                .collect();
            let message = change.message.as_deref();
            let content = format!("{}<ul>{listed}</ul>", message.map(|message| format!("<p>{}</p>", text(message))).unwrap_or_default());
            lines.extend([
                "  <entry>".to_owned(),
                format!("    <id>{address}/feed.xml#change-{}</id>", change.id),
                format!("    <title>{}</title>", text(&title)),
                format!("    <updated>{}</updated>", change.at.iso()),
                format!("    <author><name>{}</name></author>", text(&change.author)),
                format!("    <link rel=\"alternate\" type=\"text/html\" href=\"{}\"/>", text(&self.url_of(&first.path))),
            ]);
            if let Some(message) = message {
                lines.push(format!("    <summary>{}</summary>", text(message)));
            }
            lines.extend([format!("    <content type=\"html\">{}</content>", text(&content)), "  </entry>".to_owned()]);
        }
        lines.extend(["</feed>".to_owned(), String::new()]);
        Ok(Some(lines.join("\n")))
    }
}

/// The text of a page. One that opens with its own title shows it once, above, as the screen
/// does.
fn text_of(title: &str, page: &Page) -> String {
    let opens_with_title = page.headings.first().is_some_and(|first| first.level == 1 && first.text == title);
    let html = if opens_with_title { FIRST_HEADING.replace_first(&page.html, |_| String::new()) } else { page.html.as_str().into() };
    format!("<div class=\"prose\">{html}</div>")
}

/// A document that is not a page, without the script that draws it: an image loads, a file is
/// saved, and a diagram gives the words that the search knows of it.
fn words_of_document(document: &Value, kind: Kind, still: Still<'_>) -> String {
    let (path, revision) = (said(document, "path"), revision_of(document));
    if kind == Kind::Image {
        return format!(
            "<div class=\"sheet\"><img class=\"picture\" alt=\"{}\" src=\"/raw/{revision}\"></div>",
            text(said(document, "title"))
        );
    }
    let extracted = extract(kind, path, said(document, "content")).text;
    let words = start(&extracted, 20_000);
    let told = if trim(words).is_empty() { String::new() } else { format!("<p class=\"words\">{}</p>", text(words)) };
    if kind != Kind::File {
        return format!("<div class=\"sheet\">{told}</div>");
    }
    let name = text(path.rsplit('/').next().unwrap_or_default());
    let extension = extension_of(path);
    let extension = extension.strip_prefix('.').unwrap_or_default().to_uppercase();
    format!(
        "<div class=\"sheet\"><span class=\"file-card\"><span class=\"file-words\"><strong>{name}</strong><span class=\"quiet\">{}</span></span><a class=\"button\" href=\"/raw/{revision}\" download=\"{name}\">{}</a></span>{told}</div>",
        text(&extension),
        text(still.download)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_a_text_by_units_and_leaves_out_half_a_character() {
        assert_eq!(start("abc", 2), "ab");
        assert_eq!(start("abc", 9), "abc");
        assert_eq!(start("a😀b", 2), "a");
        assert_eq!(start("a😀b", 3), "a😀");
        assert_eq!(start("😀", 1), "");
        assert_eq!(start("", 0), "");
    }

    #[test]
    fn fills_each_place_of_a_sentence_with_what_it_is_given_and_reads_none_of_it() {
        let sentence = "Created by {who}, {when}";
        assert_eq!(filled(sentence, &[("{who}", "Ana"), ("{when}", "Apr 28, 2026")]), "Created by Ana, Apr 28, 2026");
        // A name is not a sentence: its `{when}` and its `{who}` stay as the person wrote them.
        assert_eq!(
            filled(sentence, &[("{who}", "{when} of {who}"), ("{when}", "Apr 28, 2026")]),
            "Created by {when} of {who}, Apr 28, 2026"
        );
        assert_eq!(filled("{when}: {who}", &[("{who}", "{when}"), ("{when}", "{who}")]), "{who}: {when}");
        assert_eq!(filled("Página", &[("{who}", "Ana")]), "Página");
        assert_eq!(filled("{who}{who} {what}", &[("{who}", "é")]), "éé {what}");
    }

    #[test]
    fn says_the_few_sentences_in_both_languages() {
        assert_eq!(say("Download", Language::En), "Download");
        assert_eq!(say("Download", Language::Pt), "Baixar");
        assert_eq!(say("Not in the dictionary", Language::Pt), "Not in the dictionary");
        assert_eq!(kind_name(Kind::Mermaid, Language::Pt), "Diagrama Mermaid");
        // Every kind has its name in Portuguese.
        for info in KINDS {
            assert_ne!(kind_name(info.kind, Language::Pt), info.label, "{}", info.label);
        }
    }

    #[test]
    fn knows_the_first_page_by_its_name_in_any_case() {
        assert!(is_home("Home.md") && is_home("HOME.MD") && is_home("home.md"));
        assert!(!is_home("concepts/Home.md") && !is_home("Home") && !is_home("home.mdx"));
    }
}
