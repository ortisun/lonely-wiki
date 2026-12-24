//! What the index knows of a document: its title, the text to search, its links and what is
//! wrong with it. Every kind goes through here, so a node of a diagram that names `[[Page]]`
//! appears in the backlinks of that page as a link of the text does. Ports
//! `packages/core/src/extract.ts`.

use std::sync::LazyLock;

use flate2::{Decompress, FlushDecompress, Status};
use serde::Serialize;

use crate::js::{Pattern, slice16, trim};
use crate::kinds::{Kind, MAX_CONTENT, extension_of, file_type, image_type, kind_of, name_of};
use crate::links::{Link, links_in_text, unique_links};
use crate::review::{FRONT_MATTER, is_day};
use crate::xml::{self, Node};
use crate::yaml::{self, Value};

/// What a document says to the index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Extraction {
    /// The title: of the front matter, of the first heading, of the story, of the process, or
    /// else the name of the file.
    pub title: String,
    /// The text that the search reads.
    pub text: String,
    /// The links, each target and relation once.
    pub links: Vec<Link>,
    /// The tags of a page.
    pub tags: Vec<String>,
    /// The day by which someone reads a page again, as `2027-03-01`, when its front matter
    /// names one.
    pub review: Option<String>,
    /// Why the content is not a document of its kind. Any problem stops the publication.
    pub problems: Vec<String>,
}

/// The most a compressed page of draw.io may grow to, so a small file cannot fill the memory.
const MAX_INFLATED: usize = 16 * 1024 * 1024;
/// The most pages of draw.io inside one another. No diagram has two; the JavaScript stops when
/// its stack is full.
const MAX_PAGES_INSIDE: usize = 32;

static WHITE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\s+", "g"));

/// Reads a document of a kind: its title, its text, its links, its tags and its problems.
///
/// ```
/// use lonely_wiki_core::{Kind, extract};
/// let found = extract(Kind::Page, "payments/Cycle.md", "---\ntags: [money]\n---\n# The cycle\n\nSee [[Fees]].\n");
/// assert_eq!(found.title, "The cycle");
/// assert_eq!(found.tags, ["money"]);
/// assert_eq!(found.links[0].target, "Fees");
/// assert!(found.problems.is_empty());
/// ```
#[must_use]
pub fn extract(kind: Kind, path: &str, content: &str) -> Extraction {
    let mut found =
        Extraction { title: name_of(path), text: String::new(), links: Vec::new(), tags: Vec::new(), review: None, problems: Vec::new() };
    if content.len() > MAX_CONTENT {
        found.problems.push("The content is larger than 8 MiB.".to_owned());
        return found;
    }
    // PostgreSQL stores no NUL in a text.
    if content.contains('\0') {
        found.problems.push("The content holds a NUL character.".to_owned());
        return found;
    }
    let read = match kind {
        Kind::Page => {
            from_page(content, &mut found);
            Ok(())
        }
        Kind::LonelyChart => from_story(content, &mut found),
        Kind::Excalidraw => from_excalidraw(content, &mut found),
        Kind::Drawio => from_drawio(content, &mut found),
        Kind::Bpmn => from_bpmn(content, &mut found),
        Kind::Mermaid => from_mermaid(content, &mut found),
        Kind::Image => from_image(content, path),
        Kind::File => from_file(content, &mut found, path),
    };
    if let Err(problem) = read {
        found.problems.push(problem);
    }
    let title = slice16(trim(&WHITE.replace_all(&found.title, |_| " ".to_owned())), 0, 300);
    found.title = if title.is_empty() { name_of(path) } else { title };
    found.links = unique_links(&found.links);
    found
}

// Pages

/// A page in its two parts.
#[derive(Debug, Clone, PartialEq)]
pub struct SplitPage {
    /// The front matter, key by key. Empty when the page has none, or when it does not parse.
    pub data: Vec<(String, Value)>,
    /// The page after its front matter.
    pub body: String,
    /// Why the front matter is not read.
    pub problem: Option<String>,
}

impl SplitPage {
    /// The value of a key of the front matter.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.data.iter().find(|(one, _)| one == key).map(|(_, value)| value)
    }

    /// The page as JSON: `data`, `body`, and `problem` when there is one.
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        let mut out = serde_json::Map::new();
        out.insert("data".to_owned(), Value::Map(self.data.clone()).to_json());
        out.insert("body".to_owned(), serde_json::Value::String(self.body.clone()));
        if let Some(problem) = &self.problem {
            out.insert("problem".to_owned(), serde_json::Value::String(problem.clone()));
        }
        serde_json::Value::Object(out)
    }
}

/// Splits a page into its front matter and its body.
///
/// ```
/// use lonely_wiki_core::{Value, split_page};
/// let page = split_page("---\ntitle: Fees\n---\nText\n");
/// assert_eq!(page.get("title"), Some(&Value::Text("Fees".into())));
/// assert_eq!(page.body, "Text\n");
/// assert_eq!(split_page("No front matter").body, "No front matter");
/// ```
#[must_use]
pub fn split_page(content: &str) -> SplitPage {
    let Some(found) = FRONT_MATTER.first(content) else {
        return SplitPage { data: Vec::new(), body: content.to_owned(), problem: None };
    };
    let body = content[found.end()..].to_owned();
    match yaml::parse(found.group(1)) {
        Ok(Value::Null) => SplitPage { data: Vec::new(), body, problem: None },
        Ok(Value::Map(data)) => SplitPage { data, body, problem: None },
        Ok(_) => SplitPage { data: Vec::new(), body, problem: Some("The front matter is not a list of `key: value`.".to_owned()) },
        Err(reason) => {
            let reason = reason.split('\n').next().unwrap_or_default();
            SplitPage { data: Vec::new(), body, problem: Some(format!("The front matter does not parse: {reason}")) }
        }
    }
}

static FENCED: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new(r"^( {0,3})(`{3,}|~{3,})[^\n]*\n[\s\S]*?(?:^ {0,3}\2[`~]*[ \t]*$|$(?![\s\S]))", "gm"));
static INLINE_CODE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(`+)(?!`)[\s\S]*?[^`]\1(?!`)", "g"));
static HEADING: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^#[ \t]+(.+?)[ \t]*#*$", "m"));

/// The body without code, where `[[x]]` is an example and not a link.
///
/// ```
/// use lonely_wiki_core::without_code;
/// assert_eq!(without_code("See `[[x]]` and [[y]]."), "See  and [[y]].");
/// ```
#[must_use]
pub fn without_code(body: &str) -> String {
    let without = FENCED.replace_all(body, |_| String::new());
    INLINE_CODE.replace_all(&without, |_| String::new()).into_owned()
}

fn from_page(content: &str, found: &mut Extraction) {
    let page = split_page(content);
    if let Some(problem) = &page.problem {
        found.problems.push(problem.clone());
    }
    let prose = without_code(&page.body);
    match page.get("title") {
        Some(Value::Text(title)) if !trim(title).is_empty() => found.title.clone_from(title),
        _ => {
            if let Some(heading) = HEADING.first(&prose) {
                found.title = heading.group(1).to_owned();
            }
        }
    }
    found.links.extend(links_in_text(&prose, "links"));
    let tags: Vec<String> = match page.get("tags") {
        Some(Value::List(tags)) => tags.iter().map(Value::to_text).collect(),
        Some(Value::Text(tags)) => tags.split(',').map(str::to_owned).collect(),
        _ => Vec::new(),
    };
    for tag in tags {
        let tag = trim(&tag);
        let tag = tag.strip_prefix('#').unwrap_or(tag);
        if !tag.is_empty() && !found.tags.iter().any(|one| one == tag) {
            found.tags.push(tag.to_owned());
        }
    }
    match page.get("review") {
        None | Some(Value::Null) => {}
        Some(Value::Text(day)) if is_day(trim(day)) => found.review = Some(trim(day).to_owned()),
        Some(_) => found
            .problems
            .push("`review` in the front matter is a day such as `2027-03-01`: the day by which someone reads the page again.".to_owned()),
    }
    for (key, value) in &page.data {
        // `key: [[x]]` without quotes is a list in a list for YAML; read it as it was meant.
        let (values, unquoted): (Vec<&Value>, bool) = match value {
            Value::List(items) => (flat(items, 2), !items.is_empty() && items.iter().all(|item| matches!(item, Value::List(_)))),
            other => (vec![other], false),
        };
        for item in values {
            let Value::Text(item) = item else { continue };
            if unquoted {
                found.links.push(Link { target: item.clone(), relation: key.clone() });
            } else {
                found.links.extend(links_in_text(item, key));
            }
        }
    }
    found.text = page.body;
}

/// The items of a list, with the lists inside it opened, down to a depth: `flat` of JavaScript.
fn flat(items: &[Value], depth: usize) -> Vec<&Value> {
    let mut out = Vec::new();
    for item in items {
        match item {
            Value::List(inside) if depth > 0 => out.extend(flat(inside, depth - 1)),
            other => out.push(other),
        }
    }
    out
}

// lonely-chart. The compiler of lonely-chart says whether a story is valid; this only reads
// its words, line by line, because the compiler has no command that lists them.

static FILE_NAMES: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new(r#"\b(?:source|image)(?:[ \t]*=[ \t]*|:[ \t]+)(?:"([^"\n]+)"|'([^'\n]+)'|([^\s"'{}[\],<>]+))"#, "g"));

/// The files a story names, as it writes them: the source of a drawn view and the image of a
/// hook, in both spellings of LCL. The compiler refuses a path that leaves the folder.
///
/// ```
/// use lonely_wiki_core::files_of_story;
/// assert_eq!(files_of_story("view:\n  source: flows/pay.drawio\n  image: ../out.png\n"), ["flows/pay.drawio"]);
/// ```
#[must_use]
pub fn files_of_story(content: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for named in FILE_NAMES.all(content) {
        let path =
            named.get(1).or_else(|| named.get(2)).or_else(|| named.get(3)).unwrap_or_default().replace("&amp;", "&").replace("&#38;", "&");
        let inside = !path.starts_with('/') && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..");
        let drawn = kind_of(&path).is_some_and(|kind| kind != Kind::Page && kind != Kind::LonelyChart);
        if drawn && inside && !found.contains(&path) {
            found.push(path);
        }
    }
    found
}

static XML_START: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\uFEFF?\s*<", ""));
static STORY_KEYS: LazyLock<Pattern> = LazyLock::new(|| {
    Pattern::new(r#"(?:^|[{,\s])(title|description|text|label|note|narration|caption):[ \t]*("(?:[^"\\]|\\.)*"|'[^']*'|[^\n,}]+)"#, "g")
});
static STORY_COMMENT: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\s*#(.*)$", ""));
static STORY_TITLE: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new(r"^document:[^\n]*\n(?:[ \t]+[^\n]*\n|[ \t]*\n)*?[ \t]+title:[ \t]*([^\n]+)", "m"));
static QUOTED: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r#"^(["'])([\s\S]*)\1$"#, ""));
static XML_COMMENT: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"<!--([\s\S]*?)-->", "g"));

/// A value without the quotes around it.
fn unquoted(value: &str) -> String {
    let value = trim(value);
    QUOTED.first(value).map_or_else(|| value.to_owned(), |found| found.group(2).to_owned())
}

fn from_story(content: &str, found: &mut Extraction) -> Result<(), String> {
    found.links.extend(files_of_story(content).into_iter().map(|target| Link { target, relation: "draws".to_owned() }));
    if XML_START.test(content) {
        return from_xml_story(content, found);
    }
    let mut words: Vec<String> = Vec::new();
    for line in content.split('\n') {
        if let Some(comment) = STORY_COMMENT.first(line) {
            found.links.extend(links_in_text(comment.group(1), "links"));
            continue;
        }
        for said in STORY_KEYS.all(line) {
            let value = unquoted(said.group(2));
            found.links.extend(links_in_text(&value, "links"));
            words.push(value);
        }
    }
    if let Some(title) = STORY_TITLE.first(content) {
        found.title = unquoted(title.group(1));
    }
    found.text = words.join("\n");
    Ok(())
}

fn from_xml_story(content: &str, found: &mut Extraction) -> Result<(), String> {
    let mut words: Vec<String> = Vec::new();
    for comment in XML_COMMENT.all(content) {
        found.links.extend(links_in_text(comment.group(1), "links"));
    }
    let tree = parse_xml(content)?;
    visit(&tree, &mut |element: &xml::Element| {
        if element.name == "document" && !element.attribute("title").is_empty() {
            found.title = element.attribute("title").to_owned();
        }
        let text = element.text();
        for value in
            ["title", "description", "text", "label", "caption"].map(|key| element.attribute(key)).into_iter().chain([text.as_str()])
        {
            if trim(value).is_empty() {
                continue;
            }
            words.push(trim(value).to_owned());
            found.links.extend(links_in_text(value, "links"));
        }
        Ok(())
    })?;
    found.text = words.join("\n");
    Ok(())
}

// Mermaid. `[[ ]]` is a shape there, so a link to a page goes in a comment: `%% [[Page]]`.

static MERMAID_LINKS: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\s*%%(?!\{)(.*)$", "gm"));
static MERMAID_COMMENTS: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\s*%%.*$", "gm"));
static MERMAID_SIGNS: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"[-=.<>|[\](){}]+", "g"));

fn from_mermaid(content: &str, found: &mut Extraction) -> Result<(), String> {
    if trim(content).is_empty() {
        return Err("The diagram is empty.".to_owned());
    }
    for comment in MERMAID_LINKS.all(content) {
        found.links.extend(links_in_text(comment.group(1), "links"));
    }
    let without = MERMAID_COMMENTS.replace_all(content, |_| String::new());
    found.text = MERMAID_SIGNS.replace_all(&without, |_| " ".to_owned()).into_owned();
    Ok(())
}

// Excalidraw

/// Whether JavaScript takes a value of JSON as true in a condition.
fn truthy(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Null => false,
        serde_json::Value::Bool(value) => *value,
        serde_json::Value::Number(value) => value.as_f64().is_some_and(|value| value != 0.0 && !value.is_nan()),
        serde_json::Value::String(value) => !value.is_empty(),
        serde_json::Value::Array(_) | serde_json::Value::Object(_) => true,
    }
}

fn from_excalidraw(content: &str, found: &mut Extraction) -> Result<(), String> {
    let drawing: serde_json::Value = serde_json::from_str(content).map_err(|_| "The drawing is not JSON.".to_owned())?;
    let Some(serde_json::Value::Array(elements)) = drawing.as_object().and_then(|drawing| drawing.get("elements")) else {
        return Err("The drawing has no list `elements`.".to_owned());
    };
    let mut words: Vec<&str> = Vec::new();
    for element in elements {
        let fields = match element {
            serde_json::Value::Object(fields) => fields,
            // A list is an object for JavaScript, with none of the names that are read.
            serde_json::Value::Array(_) => continue,
            _ => return Err("An element of the drawing is not an object.".to_owned()),
        };
        if fields.get("isDeleted").is_some_and(truthy) {
            continue;
        }
        for key in ["text", "link", "name"] {
            let Some(serde_json::Value::String(value)) = fields.get(key) else { continue };
            if key != "link" {
                words.push(value);
            }
            found.links.extend(links_in_text(value, "links"));
        }
    }
    found.text = words.join("\n");
    Ok(())
}

// XML: draw.io and BPMN

static DECLARES: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"<!(?:DOCTYPE|ENTITY)", "i"));

fn parse_xml(content: &str) -> Result<Vec<Node>, String> {
    // No document of these kinds needs one, and an entity can expand without end.
    if DECLARES.test(content) {
        return Err("The XML declares a DOCTYPE or an entity, which is refused.".to_owned());
    }
    xml::parse(content)
}

/// Visits each element of a tree, in the order of the file, parents before children.
fn visit(nodes: &[Node], each: &mut dyn FnMut(&xml::Element) -> Result<(), String>) -> Result<(), String> {
    for node in nodes {
        if let Node::Element(element) = node {
            each(element)?;
            visit(&element.children, each)?;
        }
    }
    Ok(())
}

struct Drawio<'found> {
    found: &'found mut Extraction,
    words: Vec<String>,
    known: bool,
}

impl Drawio<'_> {
    fn read(&mut self, nodes: &[Node], inside: usize) -> Result<(), String> {
        for node in nodes {
            let Node::Element(element) = node else { continue };
            if element.name == "mxfile" || element.name == "mxGraphModel" {
                self.known = true;
            }
            if element.name == "diagram" {
                if !element.attribute("name").is_empty() {
                    self.words.push(element.attribute("name").to_owned());
                }
                let text = element.text();
                if !trim(&text).is_empty() {
                    if inside >= MAX_PAGES_INSIDE {
                        return Err("Maximum call stack size exceeded".to_owned());
                    }
                    let page = parse_xml(&inflate(trim(&text))?)?;
                    self.read(&page, inside + 1)?;
                }
            }
            for key in ["value", "label", "tooltip", "link"] {
                let value = element.attribute(key);
                if value.is_empty() {
                    continue;
                }
                let plain = plain_text(value);
                self.found.links.extend(links_in_text(&plain, "links"));
                if key != "link" {
                    self.words.push(plain);
                }
            }
            self.read(&element.children, inside)?;
        }
        Ok(())
    }
}

fn from_drawio(content: &str, found: &mut Extraction) -> Result<(), String> {
    let tree = parse_xml(content)?;
    let mut drawio = Drawio { found, words: Vec::new(), known: false };
    drawio.read(&tree, 0)?;
    if !drawio.known {
        return Err("The diagram has no `mxfile` or `mxGraphModel`.".to_owned());
    }
    let words: Vec<String> = drawio.words.into_iter().filter(|word| !word.is_empty()).collect();
    found.text = words.join("\n");
    Ok(())
}

/// A compressed page of draw.io: base64, then deflate, then the escapes of an address.
fn inflate(text: &str) -> Result<String, String> {
    let unreadable = || "A compressed page of the diagram cannot be read.".to_owned();
    let bytes = base64(text, usize::MAX);
    let mut inflater = Decompress::new(false);
    let mut inflated: Vec<u8> = Vec::with_capacity((bytes.len() * 4).clamp(1024, MAX_INFLATED));
    loop {
        let read = usize::try_from(inflater.total_in()).map_err(|_| unreadable())?;
        let before = inflated.len();
        let status = inflater.decompress_vec(&bytes[read..], &mut inflated, FlushDecompress::None).map_err(|_| unreadable())?;
        if status == Status::StreamEnd {
            break;
        }
        if inflated.len() > MAX_INFLATED {
            return Err(unreadable());
        }
        let stuck = usize::try_from(inflater.total_in()).map_err(|_| unreadable())? == read && inflated.len() == before;
        if inflated.len() == inflated.capacity() {
            inflated.reserve(inflated.len().max(1024));
        } else if stuck {
            // The bytes end before the stream does.
            return Err(unreadable());
        }
    }
    if inflated.len() > MAX_INFLATED {
        return Err(unreadable());
    }
    decode_uri_component(&String::from_utf8_lossy(&inflated)).ok_or_else(unreadable)
}

/// `decodeURIComponent` of JavaScript: nothing when an escape is not one or does not give
/// UTF-8.
fn decode_uri_component(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut escaped: Vec<u8> = Vec::new();
    let mut place = 0;
    let digit = |byte: Option<&u8>| byte.and_then(|byte| char::from(*byte).to_digit(16)).and_then(|digit| u8::try_from(digit).ok());
    while place < bytes.len() {
        if bytes[place] == b'%' {
            let byte = digit(bytes.get(place + 1))? * 16 + digit(bytes.get(place + 2))?;
            escaped.push(byte);
            place += 3;
            continue;
        }
        if !escaped.is_empty() {
            out.extend(std::str::from_utf8(&escaped).ok()?.as_bytes());
            escaped.clear();
        }
        out.push(bytes[place]);
        place += 1;
    }
    out.extend(std::str::from_utf8(&escaped).ok()?.as_bytes());
    String::from_utf8(out).ok()
}

static TAGS: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"<[^>]*>", "g"));

/// The words of a label that may hold HTML. The result is indexed, never rendered.
fn plain_text(html: &str) -> String {
    let text =
        TAGS.replace_all(html, |_| " ".to_owned()).replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
    trim(&WHITE.replace_all(&text, |_| " ".to_owned())).to_owned()
}

fn from_bpmn(content: &str, found: &mut Extraction) -> Result<(), String> {
    let mut words: Vec<String> = Vec::new();
    let mut definitions = false;
    let mut process = String::new();
    let tree = parse_xml(content)?;
    visit(&tree, &mut |element: &xml::Element| {
        let name = element.name.find(':').map_or(element.name.as_str(), |colon| &element.name[colon + 1..]);
        if name == "definitions" {
            definitions = true;
        }
        let named = element.attribute("name");
        if (name == "process" || name == "collaboration") && !named.is_empty() && process.is_empty() {
            named.clone_into(&mut process);
        }
        let text = if name == "documentation" || name == "text" { element.text() } else { String::new() };
        for value in [named, text.as_str()] {
            if trim(value).is_empty() {
                continue;
            }
            words.push(trim(value).to_owned());
            found.links.extend(links_in_text(value, "links"));
        }
        Ok(())
    })?;
    if !definitions {
        return Err("The process has no `definitions` element of BPMN 2.0.".to_owned());
    }
    if !process.is_empty() {
        found.title = process;
    }
    found.text = words.join("\n");
    Ok(())
}

// Images and files, held as base64

/// The bytes of a text in base64, as `Buffer.from(text, "base64")` of Node reads it: a
/// character that is not of base64 is passed over, both alphabets are read, and the first `=`
/// ends it. It stops after `most` bytes.
fn base64(text: &str, most: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len().min(most.saturating_add(3)) / 4 * 3 + 3);
    let mut bits: u32 = 0;
    let mut held = 0;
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
            if out.len() >= most {
                break;
            }
        }
    }
    out
}

fn is_image(kind: &str, bytes: &[u8]) -> bool {
    match kind {
        "image/png" => bytes.starts_with(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
        "image/jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "image/gif" => bytes.starts_with(b"GIF8"),
        "image/webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP".as_slice()),
        _ => false,
    }
}

fn from_image(content: &str, path: &str) -> Result<(), String> {
    let kind = image_type(&extension_of(path)).unwrap_or_default();
    if is_image(kind, &base64(content, 12)) { Ok(()) } else { Err(format!("The content is not an image of the type {kind}, in base64.")) }
}

static STRICT_BASE64: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^[A-Za-z0-9+/]*={0,2}$", ""));

/// Text is whatever reads as UTF-8 and has no byte that only a program writes.
fn readable(bytes: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(bytes).ok()?;
    Some(text.strip_prefix('\u{FEFF}').unwrap_or(text))
}

/// A file is what its name says, by the first bytes that each format always has. The wiki does
/// not open it. A table or a text is also read, so that the search finds its words.
fn from_file(content: &str, found: &mut Extraction, path: &str) -> Result<(), String> {
    if !content.len().is_multiple_of(4) || !STRICT_BASE64.test(content) {
        return Err("The content of a file is its bytes, in base64.".to_owned());
    }
    let extension = extension_of(path);
    let text = extension == ".csv" || extension == ".txt";
    let bytes = base64(content, if text { usize::MAX } else { 8 });
    let is = match extension.as_str() {
        ".pdf" => bytes.starts_with(b"%PDF-"),
        ".docx" | ".xlsx" | ".pptx" | ".odt" | ".ods" | ".odp" | ".zip" => bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04]),
        ".csv" | ".txt" => !bytes.contains(&0) && readable(&bytes).is_some(),
        _ => false,
    };
    if !is {
        return Err(format!("The content is not a file of the type {}.", file_type(&extension).unwrap_or("undefined")));
    }
    if text {
        found.text = readable(&bytes).unwrap_or_default().to_owned();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_base64_as_node_does() {
        assert_eq!(base64("aGVsbG8=", usize::MAX), b"hello");
        assert_eq!(base64("aGV sbG8", usize::MAX), b"hello");
        assert_eq!(base64("aGVs=bG8=", usize::MAX), b"hel");
        assert_eq!(base64("_-8", usize::MAX), [0xff, 0xef]);
        assert_eq!(base64("a", usize::MAX), b"");
    }

    #[test]
    fn reads_the_escapes_of_an_address() {
        assert_eq!(decode_uri_component("a%20b%C3%A7"), Some("a bç".to_owned()));
        assert_eq!(decode_uri_component("%"), None);
        assert_eq!(decode_uri_component("%C3"), None);
        assert_eq!(decode_uri_component("%zz"), None);
    }
}
