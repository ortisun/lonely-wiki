//! A diagram written in the text of a page: a block of code named by its kind, which holds the
//! diagram in its own format, as text. One function reads the blocks of a page and one writes
//! a block. Ports `packages/core/src/blocks.ts`, which the screens use, so the browser and the
//! server agree on where a diagram is.
//!
//! The rule is smaller than the one of Markdown, on purpose: a block is a diagram when its
//! fence starts at the first column of a line, outside any other block of code. A block inside
//! a list or a quotation, or one with spaces before its fence, is code. This is what lets a
//! few lines find the same blocks that the parser of a page finds.

use serde::Serialize;

use crate::js::{Places, is_space, trim};
use crate::kinds::Kind;
use crate::review::FRONT_MATTER;

/// The kinds that a page can carry in its text. The name of the block is the name of the kind.
pub const BLOCK_KINDS: [Kind; 5] = [Kind::Mermaid, Kind::Excalidraw, Kind::Drawio, Kind::Bpmn, Kind::LonelyChart];

/// A diagram written in the text of a page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiagramBlock {
    /// What the diagram is.
    pub kind: Kind,
    /// The diagram, in the format of its kind: what is between the two fences.
    pub content: String,
    /// Where the block starts in the text of the page: the first character of its opening
    /// fence. In UTF-16 code units, as the screens count a place.
    pub start: usize,
    /// Where it ends: after its closing fence, before the end of that line. In UTF-16 code
    /// units.
    pub end: usize,
    /// The line of the opening fence, the first line of the page being 0.
    pub line: usize,
}

/// The kind that the words after a fence name, or nothing: `excalidraw`, in any case, alone
/// or before other words.
///
/// ```
/// use lonely_wiki_core::{Kind, block_kind};
/// assert_eq!(block_kind(" Excalidraw the flow "), Some(Kind::Excalidraw));
/// assert_eq!(block_kind("lonely-chart"), Some(Kind::LonelyChart));
/// // `lcl` names the language, so a block named so shows a story as code.
/// assert_eq!(block_kind("lcl"), None);
/// assert_eq!(block_kind("js"), None);
/// ```
#[must_use]
pub fn block_kind(info: &str) -> Option<Kind> {
    let info = trim(info);
    BLOCK_KINDS.into_iter().find(|kind| {
        let name = kind.as_str();
        info.get(..name.len()).is_some_and(|start| start.eq_ignore_ascii_case(name))
            && info[name.len()..].chars().next().is_none_or(is_space)
    })
}

/// The block of code that is open while a page is read: its mark, how long its fence is, and
/// the diagram that it is, with where it starts, its line, and where its content starts.
struct Open {
    mark: u8,
    length: usize,
    block: Option<(Kind, usize, usize, usize)>,
}

/// The diagrams written in the text of a page, in their order. The properties at the top hold
/// none.
///
/// ```
/// use lonely_wiki_core::{Kind, diagram_blocks};
/// let page = "# Flow\n\n```mermaid\ngraph TD\n  a --> b\n```\n\nAfter.\n";
/// let blocks = diagram_blocks(page);
/// assert_eq!(blocks.len(), 1);
/// assert_eq!(blocks[0].kind, Kind::Mermaid);
/// assert_eq!(blocks[0].content, "graph TD\n  a --> b\n");
/// assert_eq!((blocks[0].start, blocks[0].end, blocks[0].line), (8, 41, 2));
/// // Inside a list the same lines are code.
/// assert!(diagram_blocks("- item\n\n  ```mermaid\n  graph TD\n  ```\n").is_empty());
/// ```
#[must_use]
pub fn diagram_blocks(text: &str) -> Vec<DiagramBlock> {
    let bytes = text.as_bytes();
    let mut at = FRONT_MATTER.first(text).map_or(0, |found| found.end());
    // A line ends with `\n`, with `\r\n` or with `\r` alone, as the parser of a page reads it.
    let mut line =
        (0..at).filter(|index| bytes[*index] == b'\n' || (bytes[*index] == b'\r' && bytes.get(index + 1) != Some(&b'\n'))).count();
    // The blocks as places in bytes, which are counted as the screens count them at the end.
    let mut found: Vec<(Kind, usize, usize, usize, usize, usize)> = Vec::new();
    let mut open: Option<Open> = None;
    while at < bytes.len() {
        let end = bytes[at..].iter().position(|byte| *byte == b'\n' || *byte == b'\r').map_or(bytes.len(), |length| at + length);
        let next = end + if bytes.get(end) == Some(&b'\r') && bytes.get(end + 1) == Some(&b'\n') { 2 } else { 1 };
        let written = &bytes[at..end];
        match &open {
            None => {
                let indent = written.iter().take(3).take_while(|byte| **byte == b' ').count();
                let mark = written.get(indent).copied().unwrap_or(0);
                let length = written[indent..].iter().take_while(|byte| **byte == mark).count();
                if (mark == b'`' || mark == b'~') && length >= 3 {
                    let info = &text[at + indent + length..end];
                    // The words after a fence of backticks hold no backtick: such a line is a span of code.
                    if !(mark == b'`' && info.contains('`')) {
                        let kind = if indent == 0 { block_kind(info) } else { None };
                        open = Some(Open { mark, length, block: kind.map(|kind| (kind, at, line, next.min(bytes.len()))) });
                    }
                }
            }
            Some(Open { mark, length, block }) if closes(written, *mark, *length) => {
                if let Some((kind, start, line, from)) = *block {
                    found.push((kind, start, end, line, from, at));
                }
                open = None;
            }
            Some(_) => {}
        }
        at = next;
        line += 1;
    }
    // A block that nothing closes goes to the end of the page.
    if let Some(Open { block: Some((kind, start, line, from)), .. }) = open {
        found.push((kind, start, bytes.len(), line, from, bytes.len()));
    }
    if found.is_empty() {
        return Vec::new();
    }
    let places = Places::of(text);
    found
        .into_iter()
        .map(|(kind, start, end, line, from, until)| DiagramBlock {
            kind,
            content: text[from..until].to_owned(),
            start: places.at(start),
            end: places.at(end),
            line,
        })
        .collect()
}

/// Whether a line closes a block: at most three spaces, the same mark at least as many times,
/// and nothing after it.
fn closes(line: &[u8], mark: u8, length: usize) -> bool {
    let indent = line.iter().take(3).take_while(|byte| **byte == b' ').count();
    let marks = line[indent..].iter().take_while(|byte| **byte == mark).count();
    marks >= length && line[indent + marks..].iter().all(|byte| *byte == b' ' || *byte == b'\t')
}

/// A diagram as a block of the text of a page, without the line break after it. The fence is
/// as long as it must be: longer than any run of backticks that starts a line of the diagram,
/// so that no line of the diagram closes the block.
///
/// ```
/// use lonely_wiki_core::{Kind, diagram_block, diagram_blocks};
/// assert_eq!(diagram_block(Kind::Mermaid, "graph TD"), "```mermaid\ngraph TD\n```");
/// let story = "text: |\n  ```\n  code\n  ```\n";
/// let block = diagram_block(Kind::LonelyChart, story);
/// assert_eq!(block, format!("````lonely-chart\n{story}````"));
/// assert_eq!(diagram_blocks(&block)[0].content, story);
/// ```
#[must_use]
pub fn diagram_block(kind: Kind, content: &str) -> String {
    let (mut longest, mut run) = (2, 0);
    // Whether only spaces and tabs came before on the line, and then only backticks.
    let mut leading = true;
    for mark in content.chars() {
        if mark == '\n' || mark == '\r' {
            (run, leading) = (0, true);
        } else if mark == '`' && leading {
            run += 1;
            longest = longest.max(run);
        } else if !((mark == ' ' || mark == '\t') && run == 0) {
            leading = false;
        }
    }
    let fence = "`".repeat(longest + 1);
    let line_break = if content.is_empty() || content.ends_with('\n') { "" } else { "\n" };
    format!("{fence}{kind}\n{content}{line_break}{fence}")
}
