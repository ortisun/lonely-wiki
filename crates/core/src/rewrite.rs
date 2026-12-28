//! Safe, pure rewrites of references when documents move.
//!
//! The server owns permissions, revisions and writes. This module only compares how a
//! document's references resolve before and after a proposed move and, when necessary,
//! returns another content. A failure returns no partial content.

use std::cmp::Reverse;
use std::io::Write;
use std::sync::LazyLock;

use flate2::Compression;
use flate2::write::DeflateEncoder;
use serde::Serialize;

use crate::blocks::diagram_blocks;
use crate::extract::{extract, inflate};
use crate::js::{Pattern, byte_at, encode_uri_component, stringify, trim};
use crate::kinds::{Kind, MAX_CONTENT, folder_of};
use crate::links::{Resolver, parse_wiki_link};
use crate::review::FRONT_MATTER;
use crate::xml;

static WIKI_LINKS: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(!?)\[\[([^[\]\n]+)\]\]", "g"));
static FENCED: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new(r"^( {0,3})(`{3,}|~{3,})[^\n]*\n[\s\S]*?(?:^ {0,3}\2[`~]*[ \t]*$|$(?![\s\S]))", "gm"));
static INLINE_CODE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(`+)(?!`)[\s\S]*?[^`]\1(?!`)", "g"));
static MERMAID_LINKS: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\s*%%(?!\{)(.*)$", "gm"));
static STORY_KEYS: LazyLock<Pattern> = LazyLock::new(|| {
    Pattern::new(r#"(?:^|[{,\s])(title|description|text|label|note|narration|caption):[ \t]*("(?:[^"\\]|\\.)*"|'[^']*'|[^\n,}]+)"#, "g")
});
static STORY_COMMENT: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\s*#(.*)$", "m"));
static FILE_NAMES: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new(r#"\b(?:source|image)(?:[ \t]*=[ \t]*|:[ \t]+)(?:"([^"\n]+)"|'([^'\n]+)'|([^\s"'{}[\],<>]+))"#, "g"));
static XML_START: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\uFEFF?\s*<", ""));
static DRAWIO_PAGE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r#"<diagram(?:\s[^>]*)?>([^<]+)</diagram\s*>"#, "gi"));

/// Everything needed to rewrite one document against a before and an after catalog.
#[derive(Debug, Clone, Copy)]
pub struct RewriteInput<'a> {
    /// The kind of the document.
    pub kind: Kind,
    /// Its complete current content.
    pub content: &'a str,
    /// Its path before all proposed moves.
    pub source_before: &'a str,
    /// Its path after all proposed moves.
    pub source_after: &'a str,
    /// Resolution against the current catalog.
    pub before: &'a Resolver,
    /// Resolution against the catalog with every proposed move applied.
    pub after: &'a Resolver,
}

/// A safe rewrite of one document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReferenceRewrite {
    /// The complete rewritten content, or nothing when no byte changes.
    pub content: Option<String>,
    /// References whose spelling changed so that they keep naming the same document.
    pub changes: Vec<ReferenceChange>,
    /// Resolution changes that cannot be corrected because the reference named nothing before.
    pub notices: Vec<ReferenceNotice>,
}

/// One reference whose spelling changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReferenceChange {
    /// The target as it was written.
    pub before: String,
    /// The target written after the move.
    pub after: String,
    /// The document that both spellings name.
    pub target_id: i32,
    /// Whether the document holding the reference moves too.
    pub source_moved: bool,
    /// Whether the document named by the reference moves.
    pub target_moved: bool,
}

/// A resolution change that a rewrite must show but must not guess how to undo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ReferenceNotice {
    /// A target that named nothing before names a document after the moves.
    BecameResolved {
        /// The target as written.
        target: String,
        /// The document it would begin to name.
        target_id: i32,
    },
}

/// The category of a refused rewrite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RewriteErrorKind {
    /// The content does not parse as its kind, is too large, or contains a NUL.
    InvalidContent,
    /// The format can be read but cannot be changed without re-encoding data owned by another tool.
    UnsafeFormat,
    /// No spelling available after the move can keep a reference on its former document.
    UnpreservableReference,
}

/// Why one document was not rewritten. No partial content accompanies this error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RewriteError {
    /// The category callers use for their report.
    pub kind: RewriteErrorKind,
    /// A sentence for the person reviewing the move.
    pub message: String,
}

impl std::fmt::Display for RewriteError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for RewriteError {}

#[derive(Debug)]
struct TextEdit {
    start: usize,
    end: usize,
    replacement: String,
}

struct Planner<'a> {
    source_before: &'a str,
    source_after: &'a str,
    before: &'a Resolver,
    after: &'a Resolver,
    changes: Vec<ReferenceChange>,
    notices: Vec<ReferenceNotice>,
}

impl<'a> Planner<'a> {
    fn new(input: RewriteInput<'a>) -> Self {
        Self {
            source_before: input.source_before,
            source_after: input.source_after,
            before: input.before,
            after: input.after,
            changes: Vec::new(),
            notices: Vec::new(),
        }
    }

    fn rewrite_kind(&mut self, kind: Kind, content: &str) -> Result<Option<String>, RewriteError> {
        match kind {
            Kind::Page => self.page(content),
            Kind::LonelyChart => self.story(content),
            Kind::Excalidraw => self.excalidraw(content),
            Kind::Drawio => self.drawio(content),
            Kind::Bpmn => self.xml(content, XmlKind::Bpmn),
            Kind::Mermaid => self.mermaid(content),
            Kind::Image | Kind::File => Ok(None),
        }
    }

    fn plan(&mut self, target: &str, local_file: bool) -> Result<Option<String>, RewriteError> {
        let target = trim(target);
        let before_id = self.before.resolve(target, self.source_before);
        let after_id = self.after.resolve(target, self.source_after);
        let Some(target_id) = before_id else {
            if let Some(target_id) = after_id {
                let notice = ReferenceNotice::BecameResolved { target: target.to_owned(), target_id };
                if !self.notices.contains(&notice) {
                    self.notices.push(notice);
                }
            }
            return Ok(None);
        };
        let source_moved = self.source_before != self.source_after;
        let target_moved = self.before.path(target_id) != self.after.path(target_id);
        if after_id == Some(target_id) && !target_moved {
            return Ok(None);
        }
        let replacement = self.spelling(target_id, local_file).ok_or_else(|| RewriteError {
            kind: RewriteErrorKind::UnpreservableReference,
            message: format!("The reference `{target}` in `{}` cannot keep naming its former document after the move.", self.source_before),
        })?;
        self.changes.push(ReferenceChange { before: target.to_owned(), after: replacement.clone(), target_id, source_moved, target_moved });
        Ok(Some(replacement))
    }

    fn spelling(&self, id: i32, local_file: bool) -> Option<String> {
        let document = self.after.document(id)?;
        let folder = folder_of(self.source_after);
        let relative = if folder.is_empty() {
            Some(document.path.as_str())
        } else {
            document.path.strip_prefix(folder).and_then(|rest| rest.strip_prefix('/'))
        };
        if local_file {
            return relative.filter(|candidate| self.after.resolve(candidate, self.source_after) == Some(id)).map(str::to_owned);
        }
        let file = document.path.rsplit('/').next().unwrap_or(document.path.as_str());
        let stem = file.strip_suffix(".md");
        relative
            .into_iter()
            .chain([document.path.as_str(), file])
            .chain(stem)
            .chain([document.title.as_str()])
            .find(|candidate| self.after.resolve(candidate, self.source_after) == Some(id))
            .map(str::to_owned)
    }

    fn wiki_edits(
        &mut self,
        text: &str,
        base: usize,
        add_default_label: bool,
        allowed: impl Fn(usize, usize) -> bool,
    ) -> Result<Vec<TextEdit>, RewriteError> {
        let mut edits = Vec::new();
        for found in WIKI_LINKS.all(text) {
            let inner = found.group(2);
            let inner_start = offset(text, inner);
            if !allowed(found.start(), found.end()) {
                continue;
            }
            let Some(link) = parse_wiki_link(inner) else { continue };
            if link.target.is_empty() {
                continue;
            }
            let Some(replacement) = self.plan(&link.target, false)? else { continue };
            let target_end = inner.find(['#', '|']).unwrap_or(inner.len());
            let explicit_label = inner.contains('|');
            let label = if explicit_label || !add_default_label { String::new() } else { format!("|{}", trim(&inner[..target_end])) };
            edits.push(TextEdit { start: base + inner_start, end: base + inner_start + target_end, replacement });
            if !label.is_empty() {
                edits.push(TextEdit { start: base + inner_start + inner.len(), end: base + inner_start + inner.len(), replacement: label });
            }
        }
        Ok(edits)
    }

    fn wiki_string(&mut self, text: &str) -> Result<Option<String>, RewriteError> {
        let edits = self.wiki_edits(text, 0, true, |_, _| true)?;
        Ok(apply_edits(text, edits))
    }

    fn page(&mut self, content: &str) -> Result<Option<String>, RewriteError> {
        let front_end = FRONT_MATTER.first(content).map_or(0, |found| found.end());
        // An unquoted YAML `[[target]]` is parsed as nested lists. Extraction deliberately
        // reads their whole scalar as the target, so adding `|label` would change its meaning.
        let mut edits = self.wiki_edits(&content[..front_end], 0, false, |_, _| true)?;
        let body = &content[front_end..];
        let protected: Vec<(usize, usize)> =
            FENCED.all(body).into_iter().chain(INLINE_CODE.all(body)).map(|found| (found.start(), found.end())).collect();
        edits.extend(
            self.wiki_edits(body, front_end, true, |start, end| !protected.iter().any(|(from, until)| start < *until && end > *from))?,
        );
        for block in diagram_blocks(content) {
            let block_start = byte_at(content, block.start);
            let block_end = byte_at(content, block.end);
            let opening = &content[block_start..block_end];
            let Some(break_at) = opening.find(['\n', '\r']) else { continue };
            let break_len = if opening.as_bytes().get(break_at) == Some(&b'\r') && opening.as_bytes().get(break_at + 1) == Some(&b'\n') {
                2
            } else {
                1
            };
            let start = block_start + break_at + break_len;
            if let Some(replacement) = self.rewrite_kind(block.kind, &block.content)? {
                edits.push(TextEdit { start, end: start + block.content.len(), replacement });
            }
        }
        Ok(apply_edits(content, edits))
    }

    fn mermaid(&mut self, content: &str) -> Result<Option<String>, RewriteError> {
        if trim(content).is_empty() {
            return Err(invalid("The Mermaid diagram is empty."));
        }
        let mut edits = Vec::new();
        for comment in MERMAID_LINKS.all(content) {
            let said = comment.group(1);
            edits.extend(self.wiki_edits(said, offset(content, said), true, |_, _| true)?);
        }
        Ok(apply_edits(content, edits))
    }

    fn story(&mut self, content: &str) -> Result<Option<String>, RewriteError> {
        if XML_START.test(content) {
            return self.xml(content, XmlKind::Story);
        }
        let mut edits = Vec::new();
        for found in STORY_KEYS.all(content).into_iter().chain(STORY_COMMENT.all(content)) {
            let value = found.get(2).unwrap_or_else(|| found.group(1));
            edits.extend(self.wiki_edits(value, offset(content, value), true, |_, _| true)?);
        }
        edits.extend(self.story_file_edits(content, false)?);
        Ok(apply_edits(content, edits))
    }

    fn story_file_edits(&mut self, content: &str, xml: bool) -> Result<Vec<TextEdit>, RewriteError> {
        let mut edits = Vec::new();
        for found in FILE_NAMES.all(content) {
            let Some(raw) = found.get(1).or_else(|| found.get(2)).or_else(|| found.get(3)) else { continue };
            let target = if xml { xml::decode(raw) } else { raw.to_owned() };
            let Some(replacement) = self.plan(&target, true)? else { continue };
            edits.push(TextEdit {
                start: offset(content, raw),
                end: offset(content, raw) + raw.len(),
                replacement: if xml { escape_xml(&replacement, None) } else { replacement },
            });
        }
        Ok(edits)
    }

    fn excalidraw(&mut self, content: &str) -> Result<Option<String>, RewriteError> {
        let mut drawing: serde_json::Value = serde_json::from_str(content).map_err(|_| invalid("The Excalidraw drawing is not JSON."))?;
        let Some(serde_json::Value::Array(elements)) = drawing.as_object_mut().and_then(|drawing| drawing.get_mut("elements")) else {
            return Err(invalid("The Excalidraw drawing has no list `elements`."));
        };
        let mut changed = false;
        for element in elements {
            let fields = match element {
                serde_json::Value::Object(fields) => fields,
                serde_json::Value::Array(_) => continue,
                _ => return Err(invalid("An element of the Excalidraw drawing is not an object.")),
            };
            if fields.get("isDeleted").is_some_and(truthy) {
                continue;
            }
            for key in ["text", "link", "name"] {
                let Some(serde_json::Value::String(value)) = fields.get_mut(key) else { continue };
                if let Some(rewritten) = self.wiki_string(value)? {
                    *value = rewritten;
                    changed = true;
                }
            }
        }
        Ok(changed.then(|| stringify(&drawing)))
    }

    fn drawio(&mut self, content: &str) -> Result<Option<String>, RewriteError> {
        let mut packed_edits = Vec::new();
        for found in DRAWIO_PAGE.all(content) {
            let raw = found.group(1);
            let packed = trim(raw);
            if packed.is_empty() {
                continue;
            }
            let inflated = inflate(packed).map_err(|reason| invalid(&reason))?;
            if let Some(changed) = self.xml(&inflated, XmlKind::Drawio)? {
                let leading = raw.len() - raw.trim_start_matches(crate::js::is_space).len();
                let trailing = raw.len() - raw.trim_end_matches(crate::js::is_space).len();
                packed_edits.push(TextEdit {
                    start: offset(content, raw),
                    end: offset(content, raw) + raw.len(),
                    replacement: format!("{}{}{}", &raw[..leading], pack_drawio(&changed)?, &raw[raw.len() - trailing..]),
                });
            }
        }
        let packed = apply_edits(content, packed_edits);
        let base = packed.as_deref().unwrap_or(content);
        let outer = self.xml(base, XmlKind::Drawio)?;
        let rewritten = outer.or(packed);
        if let Some(rewritten) = &rewritten
            && let Some(problem) = extract(Kind::Drawio, self.source_after, rewritten).problems.first()
        {
            return Err(RewriteError {
                kind: RewriteErrorKind::UnsafeFormat,
                message: format!("The rewritten draw.io diagram could not be read back safely: {problem}"),
            });
        }
        Ok(rewritten)
    }

    fn xml(&mut self, content: &str, kind: XmlKind) -> Result<Option<String>, RewriteError> {
        if content.contains("<!DOCTYPE") || content.contains("<!ENTITY") {
            return Err(invalid("The XML declares a DOCTYPE or an entity, which is refused."));
        }
        xml::parse(content).map_err(|reason| invalid(&format!("The XML does not parse: {reason}")))?;
        let mut edits = Vec::new();
        for range in xml_ranges(content, kind)? {
            edits.extend(self.xml_wiki_edits(content, range.start, range.end, range.quote)?);
        }
        if kind == XmlKind::Story {
            edits.extend(self.story_file_edits(content, true)?);
        }
        Ok(apply_edits(content, edits))
    }

    fn xml_wiki_edits(&mut self, content: &str, start: usize, end: usize, quote: Option<u8>) -> Result<Vec<TextEdit>, RewriteError> {
        let text = &content[start..end];
        let mut edits = Vec::new();
        for found in WIKI_LINKS.all(text) {
            let inner = found.group(2);
            let target_end = inner.find(['#', '|']).unwrap_or(inner.len());
            let raw_target = &inner[..target_end];
            let decoded = xml::decode(raw_target);
            let Some(replacement) = self.plan(trim(&decoded), false)? else { continue };
            let inner_start = start + offset(text, inner);
            edits.push(TextEdit { start: inner_start, end: inner_start + target_end, replacement: escape_xml(&replacement, quote) });
            if !inner.contains('|') {
                edits.push(TextEdit {
                    start: inner_start + inner.len(),
                    end: inner_start + inner.len(),
                    replacement: format!("|{raw_target}"),
                });
            }
        }
        Ok(edits)
    }
}

/// Rewrites the references of one document so they keep their former meaning after moves.
///
/// # Errors
///
/// The whole document is refused when its format is invalid, when a required change is inside
/// an encoding that cannot be reproduced safely, or when no target spelling preserves the
/// former resolution.
pub fn rewrite_references(input: RewriteInput<'_>) -> Result<ReferenceRewrite, RewriteError> {
    if input.content.len() > MAX_CONTENT {
        return Err(invalid("The content is larger than 8 MiB."));
    }
    if input.content.contains('\0') {
        return Err(invalid("The content holds a NUL character."));
    }
    if let Some(problem) = extract(input.kind, input.source_before, input.content).problems.first() {
        return Err(invalid(problem));
    }
    let content = input.content;
    let mut planner = Planner::new(input);
    let rewritten = planner.rewrite_kind(input.kind, content)?;
    Ok(ReferenceRewrite { content: rewritten, changes: planner.changes, notices: planner.notices })
}

fn invalid(message: &str) -> RewriteError {
    RewriteError { kind: RewriteErrorKind::InvalidContent, message: message.to_owned() }
}

fn offset(whole: &str, part: &str) -> usize {
    part.as_ptr() as usize - whole.as_ptr() as usize
}

fn apply_edits(content: &str, mut edits: Vec<TextEdit>) -> Option<String> {
    if edits.is_empty() {
        return None;
    }
    edits.sort_by_key(|edit| Reverse((edit.start, edit.end)));
    let mut out = content.to_owned();
    let mut before = content.len();
    for edit in edits {
        if edit.end > before || edit.start > edit.end {
            continue;
        }
        out.replace_range(edit.start..edit.end, &edit.replacement);
        before = edit.start;
    }
    Some(out)
}

fn truthy(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Null => false,
        serde_json::Value::Bool(value) => *value,
        serde_json::Value::Number(value) => value.as_f64().is_some_and(|value| value != 0.0 && !value.is_nan()),
        serde_json::Value::String(value) => !value.is_empty(),
        serde_json::Value::Array(_) | serde_json::Value::Object(_) => true,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum XmlKind {
    Story,
    Bpmn,
    Drawio,
}

#[derive(Debug, Clone, Copy)]
struct XmlRange {
    start: usize,
    end: usize,
    quote: Option<u8>,
}

fn xml_ranges(content: &str, kind: XmlKind) -> Result<Vec<XmlRange>, RewriteError> {
    let bytes = content.as_bytes();
    let mut ranges = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let Some(relative) = content[at..].find('<') else {
            add_xml_text(&mut ranges, &stack, kind, at, bytes.len());
            break;
        };
        let open = at + relative;
        add_xml_text(&mut ranges, &stack, kind, at, open);
        if content[open..].starts_with("<!--") {
            let Some(close) = content[open + 4..].find("-->") else { return Err(invalid("The XML comment is not closed.")) };
            if kind == XmlKind::Story {
                ranges.push(XmlRange { start: open + 4, end: open + 4 + close, quote: None });
            }
            at = open + 4 + close + 3;
            continue;
        }
        if content[open..].starts_with("<![CDATA[") {
            let Some(close) = content[open + 9..].find("]]>") else { return Err(invalid("The XML CDATA section is not closed.")) };
            add_xml_text(&mut ranges, &stack, kind, open + 9, open + 9 + close);
            at = open + 9 + close + 3;
            continue;
        }
        let end = xml_tag_end(bytes, open).ok_or_else(|| invalid("An XML tag is not closed."))?;
        let tag = &content[open + 1..end];
        if tag.starts_with('?') || tag.starts_with('!') {
            at = end + 1;
            continue;
        }
        if let Some(closing) = tag.strip_prefix('/') {
            let name = closing.split_whitespace().next().unwrap_or_default();
            if stack.last().is_some_and(|open| open == name) {
                stack.pop();
            }
            at = end + 1;
            continue;
        }
        let alone = tag.trim_end().ends_with('/');
        let name = tag.split_whitespace().next().unwrap_or_default().trim_end_matches('/');
        xml_attribute_ranges(content, open + 1, end, kind, &mut ranges);
        if !alone {
            stack.push(name.to_owned());
        }
        at = end + 1;
    }
    Ok(ranges)
}

fn add_xml_text(ranges: &mut Vec<XmlRange>, stack: &[String], kind: XmlKind, start: usize, end: usize) {
    if start >= end {
        return;
    }
    let local = stack.last().map_or("", |name| name.rsplit(':').next().unwrap_or(name));
    if kind == XmlKind::Story || kind == XmlKind::Bpmn && (local == "documentation" || local == "text") {
        ranges.push(XmlRange { start, end, quote: None });
    }
}

fn xml_tag_end(bytes: &[u8], open: usize) -> Option<usize> {
    let mut quote = None;
    for (place, byte) in bytes.iter().copied().enumerate().skip(open + 1) {
        if matches!(byte, b'\'' | b'"') {
            if quote == Some(byte) {
                quote = None;
            } else if quote.is_none() {
                quote = Some(byte);
            }
        } else if byte == b'>' && quote.is_none() {
            return Some(place);
        }
    }
    None
}

fn xml_attribute_ranges(content: &str, start: usize, end: usize, kind: XmlKind, ranges: &mut Vec<XmlRange>) {
    let bytes = content.as_bytes();
    let mut at = start;
    while at < end && !bytes[at].is_ascii_whitespace() {
        at += 1;
    }
    while at < end {
        while at < end && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at >= end || bytes[at] == b'/' {
            break;
        }
        let name_start = at;
        while at < end && !bytes[at].is_ascii_whitespace() && bytes[at] != b'=' {
            at += 1;
        }
        let name = &content[name_start..at];
        while at < end && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at >= end || bytes[at] != b'=' {
            continue;
        }
        at += 1;
        while at < end && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let Some(quote @ (b'\'' | b'"')) = bytes.get(at).copied() else { continue };
        at += 1;
        let value_start = at;
        while at < end && bytes[at] != quote {
            at += 1;
        }
        let relevant = match kind {
            XmlKind::Story => ["title", "description", "text", "label", "caption"].contains(&name),
            XmlKind::Bpmn => name == "name",
            XmlKind::Drawio => ["value", "label", "tooltip", "link"].contains(&name),
        };
        if relevant {
            ranges.push(XmlRange { start: value_start, end: at, quote: Some(quote) });
        }
        at = at.saturating_add(1);
    }
}

fn escape_xml(value: &str, quote: Option<u8>) -> String {
    let mut escaped = value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    match quote {
        Some(b'"') => escaped = escaped.replace('"', "&quot;"),
        Some(b'\'') => escaped = escaped.replace('\'', "&apos;"),
        _ => {}
    }
    escaped
}

fn pack_drawio(content: &str) -> Result<String, RewriteError> {
    let encoded = encode_uri_component(content);
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(encoded.as_bytes())
        .map_err(|_| unsafe_format("A changed page of the draw.io diagram could not be compressed safely."))?;
    let bytes = encoder.finish().map_err(|_| unsafe_format("A changed page of the draw.io diagram could not be compressed safely."))?;
    Ok(base64(&bytes))
}

fn unsafe_format(message: &str) -> RewriteError {
    RewriteError { kind: RewriteErrorKind::UnsafeFormat, message: message.to_owned() }
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let three = [chunk[0], chunk.get(1).copied().unwrap_or(0), chunk.get(2).copied().unwrap_or(0)];
        let bits = u32::from_be_bytes([0, three[0], three[1], three[2]]);
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(char::from(LETTERS[((bits >> (18 - 6 * index)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}
