//! The text inside a block: `src/parser_inline.ts` and `src/rules_inline/` of markdown-it
//! 15.1.0, the notes of markdown-it-footnote 4.1.0, the formulas of
//! `@vscode/markdown-it-katex` 1.1.2 and the `[[link]]` of the wiki, in the order in which the
//! Node server gave the rules to markdown-it.
//!
//! Each function is the JavaScript one, line for line. A place is a byte where the JavaScript
//! has a UTF-16 unit; where the JavaScript counts units, the comment says how the same count
//! is kept.

use std::collections::HashMap;

use lonely_wiki_core::{js, parse_wiki_link};

use super::block::{Env, Footnotes, MAX_NESTING, Note};
use super::common::{
    byte, char_at, char_before, is_md_ascii_punct, is_punct_char, is_space, is_valid_entity_code, is_white_space, named_entity,
    normalize_reference, parse_link_destination, parse_link_title,
};
use super::token::{Meta, Token};
use super::{linkify, mdurl};

/// How many texts may be read inside one another: the description of an image inside the
/// description of an image, a note in a line inside a note in a line. The JavaScript has no
/// such number, and it never goes past 101: a text nested deeper is not found, since the
/// search for its end stops at the limit of nesting. The port reads the same way, and this
/// number is only what keeps its stack bounded if that reasoning has a hole.
const MAX_DEPTH: usize = 128;

/// One mark of emphasis or of strikethrough, waiting for its pair.
#[derive(Debug, Clone)]
struct Delimiter {
    marker: i32,
    /// How long the run of marks was. Zero for strikethrough.
    length: usize,
    /// The token of this mark.
    token: usize,
    /// The mark that closes this one, when it has one.
    end: Option<usize>,
    open: bool,
    close: bool,
}

/// What `scanDelims` answers.
struct Scanned {
    can_open: bool,
    can_close: bool,
    length: usize,
}

/// `StateInline`.
struct Inline<'a> {
    src: &'a str,
    env: &'a mut Env,
    tokens: &'a mut Vec<Token>,
    /// For each token, the list of marks that it opens: `tokens_meta[n].delimiters`.
    tokens_meta: Vec<Option<usize>>,
    pos: usize,
    pos_max: usize,
    level: i32,
    pending: String,
    pending_level: i32,
    /// Where each place leads when the token that starts there is skipped. Zero is unknown.
    cache: Vec<usize>,
    /// The last run of backticks of each length.
    backticks: Option<HashMap<usize, usize>>,
    link_level: i32,
    /// Every list of marks. The JavaScript shares the arrays, and here a list is its number.
    lists: Vec<Vec<Delimiter>>,
    /// The list of marks of the level being read: `state.delimiters`.
    delimiters: usize,
    /// `_prev_delimiters`.
    previous: Vec<usize>,
}

/// The rules, in the order of the ruler after the plugins.
#[derive(Debug, Clone, Copy)]
enum Rule {
    Text,
    Linkify,
    Newline,
    Escape,
    MathInlineBlock,
    MathInline,
    Backticks,
    Strikethrough,
    Emphasis,
    Wikilink,
    Link,
    Image,
    FootnoteInline,
    FootnoteRef,
    Autolink,
    Entity,
}

/// `getRules("")`. `html_inline` is left out: with `html: false` it refuses every tag.
const ALL: [Rule; 16] = [
    Rule::Text,
    Rule::Linkify,
    Rule::Newline,
    Rule::Escape,
    Rule::MathInlineBlock,
    Rule::MathInline,
    Rule::Backticks,
    Rule::Strikethrough,
    Rule::Emphasis,
    Rule::Wikilink,
    Rule::Link,
    Rule::Image,
    Rule::FootnoteInline,
    Rule::FootnoteRef,
    Rule::Autolink,
    Rule::Entity,
];

/// `ParserInline.parse`: the tokens of a text.
pub(crate) fn parse(src: &str, env: &mut Env, tokens: &mut Vec<Token>) {
    if src.is_empty() {
        return;
    }
    let mut state = Inline {
        src,
        env,
        tokens_meta: vec![None; tokens.len()],
        tokens,
        pos: 0,
        pos_max: src.len(),
        level: 0,
        pending: String::new(),
        pending_level: 0,
        cache: vec![0; src.len() + 1],
        backticks: None,
        link_level: 0,
        lists: vec![Vec::new()],
        delimiters: 0,
        previous: Vec::new(),
    };
    state.tokenize();
    state.link_pairs();
    state.strikethrough_post_process();
    state.emphasis_post_process();
    state.fragments_join();
}

/// `isTerminatorChar`: a character that may start something other than text.
fn is_terminator_char(code: i32) -> bool {
    matches!(
        code,
        0x0A | 0x21
            | 0x23
            | 0x24
            | 0x25
            | 0x26
            | 0x2A
            | 0x2B
            | 0x2D
            | 0x3A
            | 0x3C
            | 0x3D
            | 0x3E
            | 0x40
            | 0x5B
            | 0x5C
            | 0x5D
            | 0x5E
            | 0x5F
            | 0x60
            | 0x7B
            | 0x7D
            | 0x7E
    )
}

/// `isSchemeChar` of the inline rule `linkify`.
fn is_scheme_char(code: i32) -> bool {
    matches!(code, 0x41..=0x5A | 0x61..=0x7A | 0x30..=0x39 | 0x2B | 0x2D | 0x2E)
}

/// The characters that a backslash escapes: `ESCAPED`.
fn is_escaped(code: i32) -> bool {
    is_md_ascii_punct(code)
}

/// A word character of ASCII: `[\w\d]` of the formulas.
fn is_word(code: i32) -> bool {
    matches!(code, 0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A | 0x5F)
}

impl Inline<'_> {
    fn at(&self, pos: usize) -> i32 {
        byte(self.src, pos)
    }

    /// `pushPending`.
    fn push_pending(&mut self) {
        let mut token = Token::new("text", "", 0);
        token.content = std::mem::take(&mut self.pending);
        token.level = self.pending_level;
        self.tokens.push(token);
        self.tokens_meta.push(None);
    }

    /// `state.push`.
    fn push(&mut self, kind: &'static str, tag: &'static str, nesting: i8) -> &mut Token {
        if !self.pending.is_empty() {
            self.push_pending();
        }
        let mut token = Token::new(kind, tag, nesting);
        let mut token_meta = None;
        if nesting < 0 {
            // A closing tag: back to the marks of the level outside.
            self.level -= 1;
            self.delimiters = self.previous.pop().unwrap_or(0);
        }
        token.level = self.level;
        if nesting > 0 {
            // An opening tag: the marks inside it pair among themselves.
            self.level += 1;
            self.previous.push(self.delimiters);
            self.lists.push(Vec::new());
            self.delimiters = self.lists.len() - 1;
            token_meta = Some(self.delimiters);
        }
        self.pending_level = self.level;
        self.tokens.push(token);
        self.tokens_meta.push(token_meta);
        let last = self.tokens.len() - 1;
        &mut self.tokens[last]
    }

    /// `scanDelims`: how long a run of marks is, and whether it may open or close emphasis.
    /// The characters around the run are read whole, as the JavaScript puts the two halves of
    /// a character outside the first plane together.
    fn scan_delims(&self, start: usize, can_split_word: bool) -> Scanned {
        let max = self.pos_max;
        let marker = self.at(start);
        // The start and the end of the text count as white space.
        let last_char = char_before(self.src, start).unwrap_or(' ');
        let mut pos = start;
        while pos < max && self.at(pos) == marker {
            pos += 1;
        }
        let count = pos - start;
        let next_char = if pos < max { char_at(self.src, pos).unwrap_or(' ') } else { ' ' };
        let is_last_punct_char = is_punct_char(last_char);
        let is_next_punct_char = is_punct_char(next_char);
        let is_last_white_space = is_white_space(last_char);
        let is_next_white_space = is_white_space(next_char);
        let left_flanking = !is_next_white_space && (!is_next_punct_char || is_last_white_space || is_last_punct_char);
        let right_flanking = !is_last_white_space && (!is_last_punct_char || is_next_white_space || is_next_punct_char);
        Scanned {
            can_open: left_flanking && (can_split_word || !right_flanking || is_last_punct_char),
            can_close: right_flanking && (can_split_word || !left_flanking || is_next_punct_char),
            length: count,
        }
    }

    fn run(&mut self, rule: Rule, silent: bool) -> bool {
        match rule {
            Rule::Text => self.text(silent),
            Rule::Linkify => self.linkify(silent),
            Rule::Newline => self.newline(silent),
            Rule::Escape => self.escape(silent),
            Rule::MathInlineBlock => self.math_inline_block(silent),
            Rule::MathInline => self.math_inline(silent),
            Rule::Backticks => self.backtick(silent),
            Rule::Strikethrough => self.strikethrough(silent),
            Rule::Emphasis => self.emphasis(silent),
            Rule::Wikilink => self.wikilink(silent),
            Rule::Link => self.link(silent),
            Rule::Image => self.image(silent),
            Rule::FootnoteInline => self.footnote_inline(silent),
            Rule::FootnoteRef => self.footnote_ref(silent),
            Rule::Autolink => self.autolink(silent),
            Rule::Entity => self.entity(silent),
        }
    }

    /// `skipToken`: moves past the token that starts at the place, without writing it.
    fn skip_token(&mut self) {
        let pos = self.pos;
        if let Some(cached) = self.cache.get(pos).copied().filter(|cached| *cached != 0) {
            self.pos = cached;
            return;
        }
        let mut ok = false;
        if self.level < MAX_NESTING {
            for rule in ALL {
                // The level goes up so that a rule that nests stops at the limit of nesting.
                self.level += 1;
                ok = self.run(rule, true);
                self.level -= 1;
                if ok {
                    break;
                }
            }
        } else {
            // Too deep: the rest of the text is skipped. The JavaScript then adds one, as here.
            self.pos = self.pos_max;
        }
        if !ok {
            self.pos += 1;
        }
        if let Some(slot) = self.cache.get_mut(pos) {
            *slot = self.pos;
        }
    }

    /// `tokenize`: writes the tokens from the place to the end of the range.
    fn tokenize(&mut self) {
        let end = self.pos_max;
        while self.pos < end {
            let mut ok = false;
            if self.level < MAX_NESTING {
                for rule in ALL {
                    ok = self.run(rule, false);
                    if ok {
                        break;
                    }
                }
            }
            if ok {
                if self.pos >= end {
                    break;
                }
                continue;
            }
            // No rule took the character: it is text. The JavaScript takes one unit, and the
            // units of a character end in the same text one after the other.
            let character = char_at(self.src, self.pos).unwrap_or('\u{fffd}');
            self.pending.push(character);
            self.pos += character.len_utf8();
        }
        if !self.pending.is_empty() {
            self.push_pending();
        }
    }

    /// `text`: everything up to a character that may start something else.
    fn text(&mut self, silent: bool) -> bool {
        let mut pos = self.pos;
        while pos < self.pos_max && !is_terminator_char(self.at(pos)) {
            pos += 1;
        }
        if pos == self.pos {
            return false;
        }
        if !silent {
            self.pending.push_str(&self.src[self.pos..pos]);
        }
        self.pos = pos;
        true
    }

    /// `linkify`, the inline rule: an address with its scheme, found at `://`.
    fn linkify(&mut self, silent: bool) -> bool {
        if self.link_level > 0 {
            return false;
        }
        let pos = self.pos;
        let max = self.pos_max;
        if pos + 3 > max {
            return false;
        }
        if self.at(pos) != 0x3A || self.at(pos + 1) != 0x2F || self.at(pos + 2) != 0x2F {
            return false;
        }
        // The scheme is the end of the text that waits to be written. It is ASCII, so the
        // ten units that the JavaScript goes back at most are ten bytes.
        let proto_min = pos - 10.min(js::len16(&self.pending)).min(pos);
        let mut proto_start = pos;
        while proto_start > proto_min && is_scheme_char(self.at(proto_start - 1)) {
            proto_start -= 1;
        }
        if proto_start == pos || !matches!(self.at(proto_start), 0x41..=0x5A | 0x61..=0x7A) {
            return false;
        }
        let proto_length = pos - proto_start;
        // The JavaScript gives the linkifier the rest of the text. No address holds a space,
        // a line break or another control character of ASCII, and the linkifier reads the
        // end of the text and one of those the same way, so the text is given up to the
        // first one: a page with thousands of addresses is then not read thousands of times.
        let rest = &self.src[proto_start..];
        let end = rest.bytes().position(|byte| byte <= 0x20 || byte == 0x7F).unwrap_or(rest.len());
        let Some(link) = linkify::match_at_start(&rest[..end]) else { return false };
        debug_assert_eq!(Some(&link.url), linkify::match_at_start(rest).as_ref().map(|whole| &whole.url), "the cut changes no address");
        let mut url = link.url;
        if js::len16(&url) <= proto_length {
            return false;
        }
        // An address before the mark that closes emphasis: the stars are not part of it.
        let trimmed = url.trim_end_matches('*').len();
        url.truncate(trimmed);
        let full_url = mdurl::normalize_link(&url);
        if !mdurl::validate_link(&full_url) {
            return false;
        }
        if !silent {
            // The scheme is the end of the text that waits, one byte for each of its characters.
            let mut keep = self.pending.len().saturating_sub(proto_length);
            while !self.pending.is_char_boundary(keep) {
                keep -= 1;
            }
            self.pending.truncate(keep);
            let token = self.push("link_open", "a", 1);
            token.attrs = Some(vec![("href".to_owned(), full_url)]);
            token.markup = "linkify".to_owned();
            token.info = "auto".to_owned();
            self.push("text", "", 0).content = mdurl::normalize_link_text(&url);
            let token = self.push("link_close", "a", -1);
            token.markup = "linkify".to_owned();
            token.info = "auto".to_owned();
        }
        self.pos += url.len() - proto_length;
        true
    }

    /// `newline`: a line break, hard after two spaces.
    fn newline(&mut self, silent: bool) -> bool {
        let mut pos = self.pos;
        if self.at(pos) != 0x0A {
            return false;
        }
        let max = self.pos_max;
        if !silent {
            if self.pending.ends_with("  ") {
                // Every space at the end of the line is dropped.
                let keep = self.pending.trim_end_matches(' ').len();
                self.pending.truncate(keep);
                self.push("hardbreak", "br", 0);
            } else {
                if self.pending.ends_with(' ') {
                    self.pending.pop();
                }
                self.push("softbreak", "br", 0);
            }
        }
        pos += 1;
        // The spaces that start the next line are skipped.
        while pos < max && is_space(self.at(pos)) {
            pos += 1;
        }
        self.pos = pos;
        true
    }

    /// `escape`: a backslash before a mark, or at the end of a line.
    fn escape(&mut self, silent: bool) -> bool {
        let mut pos = self.pos;
        let max = self.pos_max;
        if self.at(pos) != 0x5C {
            return false;
        }
        pos += 1;
        // A backslash at the end of the text is itself.
        if pos >= max {
            return false;
        }
        let ch1 = self.at(pos);
        if ch1 == 0x0A {
            if !silent {
                self.push("hardbreak", "br", 0);
            }
            pos += 1;
            while pos < max && is_space(self.at(pos)) {
                pos += 1;
            }
            self.pos = pos;
            return true;
        }
        if ch1 == 0x20 {
            // The backslash stays, apart from the text before it, and the space is read next.
            if !silent {
                let token = self.push("text_special", "", 0);
                token.content = "\\".to_owned();
                token.markup = "\\".to_owned();
                token.info = "escape".to_owned();
            }
            self.pos = pos;
            return true;
        }
        let escaped = char_at(self.src, pos).unwrap_or('\u{fffd}');
        if !silent {
            let original = format!("\\{escaped}");
            let token = self.push("text_special", "", 0);
            token.content = if is_escaped(ch1) { escaped.to_string() } else { original.clone() };
            token.markup = original;
            token.info = "escape".to_owned();
        }
        self.pos = pos + escaped.len_utf8();
        true
    }

    /// `backtick`: code in a line, between runs of backticks of the same length.
    fn backtick(&mut self, silent: bool) -> bool {
        let start = self.pos;
        if self.at(start) != 0x60 {
            return false;
        }
        let max = self.pos_max;
        let mut pos = start + 1;
        while pos < max && self.at(pos) == 0x60 {
            pos += 1;
        }
        let marker = &self.src[start..pos];
        let opener_length = marker.len();
        let src = self.src;
        // The last run of each length, read once: a run that has no pair is known at once.
        let last_runs = self.backticks.get_or_insert_with(|| {
            let mut runs = HashMap::new();
            let mut at = 0;
            while let Some(found) = src[at..].find('`') {
                let run_start = at + found;
                at = run_start + 1;
                while byte(src, at) == 0x60 {
                    at += 1;
                }
                runs.insert(at - run_start, run_start);
            }
            runs
        });
        if last_runs.get(&opener_length).is_some_and(|last| *last >= pos) {
            let mut match_end = pos;
            while let Some(found) = self.src[match_end..].find('`') {
                let match_start = match_end + found;
                if match_start >= max {
                    break;
                }
                match_end = match_start + 1;
                while self.at(match_end) == 0x60 {
                    match_end += 1;
                }
                if match_end > max {
                    break;
                }
                if match_end - match_start == opener_length {
                    if !silent {
                        let mut content = self.src[pos..match_start].replace('\n', " ");
                        // One space at each end is dropped, unless the code is only spaces.
                        if content.starts_with(' ') && content.ends_with(' ') && content.bytes().any(|byte| byte != b' ') {
                            content = content[1..content.len() - 1].to_owned();
                        }
                        let marker = marker.to_owned();
                        let token = self.push("code_inline", "code", 0);
                        token.markup = marker;
                        token.content = content;
                    }
                    self.pos = match_end;
                    return true;
                }
            }
        }
        if !silent {
            self.pending.push_str(marker);
        }
        self.pos = pos;
        true
    }

    /// `strikethrough.tokenize`: a run of `~`, two by two.
    fn strikethrough(&mut self, silent: bool) -> bool {
        let start = self.pos;
        if silent || self.at(start) != 0x7E {
            return false;
        }
        let scanned = self.scan_delims(self.pos, true);
        let mut len = scanned.length;
        if len < 2 {
            return false;
        }
        if len % 2 == 1 {
            self.push("text", "", 0).content = "~".to_owned();
            len -= 1;
        }
        let mut index = 0;
        while index < len {
            self.push("text", "", 0).content = "~~".to_owned();
            let token = self.tokens.len() - 1;
            self.lists[self.delimiters].push(Delimiter {
                marker: 0x7E,
                length: 0,
                token,
                end: None,
                open: scanned.can_open,
                close: scanned.can_close,
            });
            index += 2;
        }
        self.pos += scanned.length;
        true
    }

    /// `emphasis.tokenize`: a run of `*` or `_`, one token for each mark.
    fn emphasis(&mut self, silent: bool) -> bool {
        let start = self.pos;
        let marker = self.at(start);
        if silent || (marker != 0x5F && marker != 0x2A) {
            return false;
        }
        let scanned = self.scan_delims(self.pos, marker == 0x2A);
        for _ in 0..scanned.length {
            self.push("text", "", 0).content = if marker == 0x2A { "*" } else { "_" }.to_owned();
            let token = self.tokens.len() - 1;
            self.lists[self.delimiters].push(Delimiter {
                marker,
                length: scanned.length,
                token,
                end: None,
                open: scanned.can_open,
                close: scanned.can_close,
            });
        }
        self.pos += scanned.length;
        true
    }

    /// `parseLinkLabel`: where the `]` that closes the `[` at `start` is.
    fn parse_link_label(&mut self, start: usize, disable_nested: bool) -> Option<usize> {
        let max = self.pos_max;
        let old_pos = self.pos;
        self.pos = start + 1;
        let mut level = 1;
        let mut found = false;
        while self.pos < max {
            let marker = self.at(self.pos);
            if marker == 0x5D {
                level -= 1;
                if level == 0 {
                    found = true;
                    break;
                }
            }
            let prev_pos = self.pos;
            self.skip_token();
            if marker == 0x5B {
                if prev_pos == self.pos - 1 {
                    // A `[` that starts nothing of its own nests.
                    level += 1;
                } else if disable_nested {
                    self.pos = old_pos;
                    return None;
                }
            }
        }
        let label_end = found.then_some(self.pos);
        self.pos = old_pos;
        label_end
    }

    /// The address and the title of a link that the page defines apart, for the label that
    /// follows the text of a link, or for the text itself. Nothing when the page defines none.
    fn reference(&mut self, pos: &mut usize, label_start: usize, label_end: usize, silent: bool) -> Option<(String, String)> {
        let max = self.pos_max;
        self.env.references.as_ref()?;
        let mut label = "";
        if *pos < max && self.at(*pos) == 0x5B {
            let start = *pos + 1;
            match self.parse_link_label(*pos, false) {
                Some(end) => {
                    label = &self.src[start..end];
                    *pos = end + 1;
                }
                None => *pos = label_end + 1,
            }
        } else {
            *pos = label_end + 1;
        }
        // `[text][]` and `[text]` look for the text itself.
        if label.is_empty() {
            label = &self.src[label_start..label_end];
        }
        let label = normalize_reference(label);
        let found = self.env.references.as_ref()?.get(&label)?.clone();
        if let Some(budget) = self.env.reference_budget {
            // What a page may write through links defined apart is bounded, in UTF-16 units.
            let cost = js::len16(&found.href) + js::len16(&found.title);
            if cost > budget {
                return None;
            }
            if !silent {
                self.env.reference_budget = Some(budget - cost);
            }
        }
        Some((found.href, found.title))
    }

    /// The white space and line breaks from a place.
    fn skip_blank(&self, pos: usize, max: usize) -> usize {
        let mut pos = pos;
        while pos < max {
            let code = self.at(pos);
            if !is_space(code) && code != 0x0A {
                break;
            }
            pos += 1;
        }
        pos
    }

    /// `link`: `[text](address "title")` and `[text][label]`.
    fn link(&mut self, silent: bool) -> bool {
        let mut href = String::new();
        let mut title = String::new();
        let mut parse_reference = true;
        if self.at(self.pos) != 0x5B {
            return false;
        }
        let old_pos = self.pos;
        let max = self.pos_max;
        let label_start = self.pos + 1;
        let Some(label_end) = self.parse_link_label(self.pos, true) else { return false };
        let mut pos = label_end + 1;
        if pos < max && self.at(pos) == 0x28 {
            // A link written in the line. It may still be one defined apart, `[text](not this)`.
            parse_reference = false;
            pos = self.skip_blank(pos + 1, max);
            if pos >= max {
                return false;
            }
            let destination = parse_link_destination(self.src, pos, self.pos_max);
            if destination.ok {
                href = mdurl::normalize_link(&destination.text);
                if mdurl::validate_link(&href) {
                    pos = destination.pos;
                } else {
                    href = String::new();
                }
                let start = pos;
                pos = self.skip_blank(pos, max);
                let found = parse_link_title(self.src, pos, self.pos_max, None);
                if pos < max && start != pos && found.ok {
                    title = found.text;
                    pos = self.skip_blank(found.pos, max);
                }
            }
            if pos >= max || self.at(pos) != 0x29 {
                parse_reference = true;
            }
            pos += 1;
        }
        if parse_reference {
            let Some(found) = self.reference(&mut pos, label_start, label_end, silent) else {
                self.pos = old_pos;
                return false;
            };
            (href, title) = found;
        }
        if !silent {
            self.pos = label_start;
            self.pos_max = label_end;
            let token = self.push("link_open", "a", 1);
            let mut attrs = vec![("href".to_owned(), href)];
            if !title.is_empty() {
                attrs.push(("title".to_owned(), title));
            }
            token.attrs = Some(attrs);
            self.link_level += 1;
            self.tokenize();
            self.link_level -= 1;
            self.push("link_close", "a", -1);
        }
        self.pos = pos;
        self.pos_max = max;
        true
    }

    /// `image`: `![description](address "title")` and `![description][label]`.
    fn image(&mut self, silent: bool) -> bool {
        let mut href = String::new();
        let mut title = String::new();
        let old_pos = self.pos;
        let max = self.pos_max;
        if self.at(self.pos) != 0x21 || self.at(self.pos + 1) != 0x5B {
            return false;
        }
        let label_start = self.pos + 2;
        let Some(label_end) = self.parse_link_label(self.pos + 1, false) else { return false };
        let mut pos = label_end + 1;
        if pos < max && self.at(pos) == 0x28 {
            pos = self.skip_blank(pos + 1, max);
            if pos >= max {
                return false;
            }
            let destination = parse_link_destination(self.src, pos, self.pos_max);
            if destination.ok {
                href = mdurl::normalize_link(&destination.text);
                if mdurl::validate_link(&href) {
                    pos = destination.pos;
                } else {
                    href = String::new();
                }
            }
            let start = pos;
            pos = self.skip_blank(pos, max);
            let found = parse_link_title(self.src, pos, self.pos_max, None);
            if pos < max && start != pos && found.ok {
                title = found.text;
                pos = self.skip_blank(found.pos, max);
            }
            if pos >= max || self.at(pos) != 0x29 {
                self.pos = old_pos;
                return false;
            }
            pos += 1;
        } else {
            // The JavaScript puts the place back only when the page defines links apart, and
            // nothing moved the place before, so both ways leave it where it was.
            let Some(found) = self.reference(&mut pos, label_start, label_end, silent) else {
                self.pos = old_pos;
                return false;
            };
            (href, title) = found;
        }
        if !silent {
            let content = &self.src[label_start..label_end];
            let mut tokens = Vec::new();
            if self.env.depth < MAX_DEPTH {
                self.env.depth += 1;
                parse(content, self.env, &mut tokens);
                self.env.depth -= 1;
            }
            let token = self.push("image", "img", 0);
            let mut attrs = vec![("src".to_owned(), href), ("alt".to_owned(), String::new())];
            if !title.is_empty() {
                attrs.push(("title".to_owned(), title));
            }
            token.attrs = Some(attrs);
            token.children = Some(tokens);
            token.content = content.to_owned();
        }
        self.pos = pos;
        self.pos_max = max;
        true
    }

    /// `autolink`: an address or an email address between `<` and `>`.
    fn autolink(&mut self, silent: bool) -> bool {
        let mut pos = self.pos;
        if self.at(pos) != 0x3C {
            return false;
        }
        let start = self.pos;
        let max = self.pos_max;
        loop {
            pos += 1;
            if pos >= max {
                return false;
            }
            let ch = self.at(pos);
            if ch == 0x3C {
                return false;
            }
            if ch == 0x3E {
                break;
            }
        }
        let url = &self.src[start + 1..pos];
        let full_url = if is_autolink(url) {
            mdurl::normalize_link(url)
        } else if is_email(url) {
            mdurl::normalize_link(&format!("mailto:{url}"))
        } else {
            return false;
        };
        if !mdurl::validate_link(&full_url) {
            return false;
        }
        if !silent {
            let token = self.push("link_open", "a", 1);
            token.attrs = Some(vec![("href".to_owned(), full_url)]);
            token.markup = "autolink".to_owned();
            token.info = "auto".to_owned();
            self.push("text", "", 0).content = mdurl::normalize_link_text(url);
            let token = self.push("link_close", "a", -1);
            token.markup = "autolink".to_owned();
            token.info = "auto".to_owned();
        }
        self.pos += url.len() + 2;
        true
    }

    /// `entity`: `&amp;`, `&#38;` and `&#x26;` are the character they name.
    fn entity(&mut self, silent: bool) -> bool {
        let pos = self.pos;
        let max = self.pos_max;
        if self.at(pos) != 0x26 || pos + 1 >= max {
            return false;
        }
        let bytes = self.src.as_bytes();
        if self.at(pos + 1) == 0x23 {
            // `DIGITAL_RE`: `x` and one to six hexadecimal digits, or one to seven digits.
            let hexadecimal = matches!(self.at(pos + 2), 0x78 | 0x58);
            let (radix, most, first) = if hexadecimal { (16, 6, pos + 3) } else { (10, 7, pos + 2) };
            let mut end = first;
            while end < bytes.len() && end - first < most && char::from(bytes[end]).is_digit(radix) {
                end += 1;
            }
            if end == first || bytes.get(end) != Some(&b';') {
                return false;
            }
            if !silent {
                let code = u32::from_str_radix(&self.src[first..end], radix).unwrap_or(u32::MAX);
                let character = char::from_u32(code).filter(|_| is_valid_entity_code(code)).unwrap_or('\u{fffd}');
                let markup = self.src[pos..=end].to_owned();
                let token = self.push("text_special", "", 0);
                token.content = character.to_string();
                token.markup = markup;
                token.info = "entity".to_owned();
            }
            self.pos = end + 1;
            return true;
        }
        // `NAMED_RE`: a letter, then one to thirty-one letters or digits, then `;`.
        if !bytes[pos + 1].is_ascii_alphabetic() {
            return false;
        }
        let mut end = pos + 2;
        while end < bytes.len() && end - (pos + 2) < 31 && bytes[end].is_ascii_alphanumeric() {
            end += 1;
        }
        if end == pos + 2 || bytes.get(end) != Some(&b';') {
            return false;
        }
        let Some(decoded) = named_entity(&self.src[pos..=end]) else { return false };
        if !silent {
            let markup = self.src[pos..=end].to_owned();
            let token = self.push("text_special", "", 0);
            token.content = decoded.to_owned();
            token.markup = markup;
            token.info = "entity".to_owned();
        }
        self.pos = end + 1;
        true
    }

    /// `footnote_inline` of markdown-it-footnote: `^[a note written where it is read]`.
    fn footnote_inline(&mut self, silent: bool) -> bool {
        let max = self.pos_max;
        let start = self.pos;
        if start + 2 >= max {
            return false;
        }
        if self.at(start) != 0x5E || self.at(start + 1) != 0x5B {
            return false;
        }
        let label_start = start + 2;
        let Some(label_end) = self.parse_link_label(start + 1, false) else { return false };
        if !silent {
            let content = &self.src[label_start..label_end];
            let footnotes = self.env.footnotes.get_or_insert_with(Footnotes::default);
            let footnote_id = footnotes.list.get_or_insert_with(Vec::new).len();
            let mut tokens = Vec::new();
            if self.env.depth < MAX_DEPTH {
                self.env.depth += 1;
                parse(content, self.env, &mut tokens);
                self.env.depth -= 1;
            }
            self.push("footnote_ref", "", 0).meta = Meta::Footnote { id: footnote_id, sub_id: None, label: None };
            // The number was taken before the text of the note was read. A note inside this
            // one took the same number, and this one takes its place, as in the JavaScript.
            let note = Note { label: None, count: None, content: content.to_owned(), tokens: Some(tokens) };
            if let Some(list) = self.env.footnotes.as_mut().and_then(|footnotes| footnotes.list.as_mut()) {
                if footnote_id < list.len() {
                    list[footnote_id] = note;
                } else {
                    list.push(note);
                }
            }
        }
        self.pos = label_end + 1;
        self.pos_max = max;
        true
    }

    /// `footnote_ref` of markdown-it-footnote: `[^label]`, when the page defines the label.
    fn footnote_ref(&mut self, silent: bool) -> bool {
        let max = self.pos_max;
        let start = self.pos;
        // `[^x]` is four characters.
        if start + 3 > max {
            return false;
        }
        if self.env.footnotes.as_ref().is_none_or(|footnotes| footnotes.refs.is_none()) {
            return false;
        }
        if self.at(start) != 0x5B || self.at(start + 1) != 0x5E {
            return false;
        }
        let mut pos = start + 2;
        while pos < max {
            let ch = self.at(pos);
            if ch == 0x20 || ch == 0x0A {
                return false;
            }
            if ch == 0x5D {
                break;
            }
            pos += 1;
        }
        // No note without a label.
        if pos == start + 2 || pos >= max {
            return false;
        }
        pos += 1;
        let label = &self.src[start + 2..pos - 1];
        let Some(footnotes) = self.env.footnotes.as_mut() else { return false };
        let Some(known) = footnotes.refs.as_ref().and_then(|refs| refs.get(label)).copied() else { return false };
        if !silent {
            let list = footnotes.list.get_or_insert_with(Vec::new);
            let footnote_id = match usize::try_from(known) {
                Ok(id) => id,
                Err(_) => {
                    // The first reference gives the note its number.
                    let id = list.len();
                    list.push(Note { label: Some(label.to_owned()), count: Some(0), ..Note::default() });
                    if let Some(refs) = footnotes.refs.as_mut() {
                        refs.insert(label.to_owned(), i64::try_from(id).unwrap_or(i64::MAX));
                    }
                    id
                }
            };
            let footnote_sub_id = list.get(footnote_id).and_then(|note| note.count);
            if let Some(count) = list.get_mut(footnote_id).and_then(|note| note.count.as_mut()) {
                *count += 1;
            }
            let label = label.to_owned();
            self.push("footnote_ref", "", 0).meta = Meta::Footnote { id: footnote_id, sub_id: footnote_sub_id, label: Some(label) };
        }
        self.pos = pos;
        self.pos_max = max;
        true
    }

    /// `isValidInlineDelim` of `@vscode/markdown-it-katex`: whether a `$` may open and may
    /// close a formula. The JavaScript looks at one UTF-16 unit on each side and asks whether
    /// it is a letter of ASCII, a digit or `_`; a byte answers the same.
    fn valid_inline_delim(&self, pos: usize) -> (bool, bool) {
        let prev = if pos == 0 { -1 } else { self.at(pos - 1) };
        let next = self.at(pos + 1);
        if self.at(pos) != 0x24 {
            return (false, false);
        }
        let can_open = prev != 0x24 && prev != 0x5C && !is_word(prev);
        let can_close = next != 0x24 && !is_word(next);
        (can_open, can_close)
    }

    /// `inlineMath`: `$a^2$`. The plugin reads to the end of the text, past the end of the
    /// link it may be inside, and the port does the same.
    fn math_inline(&mut self, silent: bool) -> bool {
        if self.at(self.pos) != 0x24 {
            return false;
        }
        let (can_open, _) = self.valid_inline_delim(self.pos);
        if !can_open {
            if !silent {
                self.pending.push('$');
            }
            self.pos += 1;
            return true;
        }
        let start = self.pos + 1;
        // The `$` that closes: the first one that an even number of backslashes comes before.
        let found = self.closing(start, "$");
        let Some(found) = found else {
            if !silent {
                self.pending.push('$');
            }
            self.pos = start;
            return true;
        };
        // `$$` is not a formula.
        if found == start {
            if !silent {
                self.pending.push_str("$$");
            }
            self.pos = start + 1;
            return true;
        }
        let (_, can_close) = self.valid_inline_delim(found);
        if !can_close {
            if !silent {
                self.pending.push('$');
            }
            self.pos = start;
            return true;
        }
        if !silent {
            let content = self.src[start..found].to_owned();
            let token = self.push("math_inline", "math", 0);
            token.markup = "$".to_owned();
            token.content = content;
        }
        self.pos = found + 1;
        true
    }

    /// The first `mark` from a place that is not escaped: an even number of backslashes comes
    /// before it. The JavaScript counts them from the place of the mark back.
    fn closing(&self, start: usize, mark: &str) -> Option<usize> {
        let mut from = start;
        loop {
            let found = from + self.src.get(from..)?.find(mark)?;
            let mut before = found;
            while before > 0 && self.at(before - 1) == 0x5C {
                before -= 1;
            }
            if (found - before).is_multiple_of(2) {
                return Some(found);
            }
            from = found + mark.len();
        }
    }

    /// `isValidBlockDelim` of `@vscode/markdown-it-katex`: whether a `$$` may open and close.
    fn valid_block_delim(&self, pos: usize) -> bool {
        let prev = if pos == 0 { -1 } else { self.at(pos - 1) };
        self.at(pos) == 0x24 && prev != 0x24 && prev != 0x5C && self.at(pos + 1) == 0x24 && self.at(pos + 2) != 0x24
    }

    /// `inlineMathBlock`: `$$a^2$$` inside a line of text, drawn as a block.
    fn math_inline_block(&mut self, silent: bool) -> bool {
        if self.src.get(self.pos..self.pos + 2) != Some("$$") {
            return false;
        }
        if !self.valid_block_delim(self.pos) {
            if !silent {
                self.pending.push_str("$$");
            }
            self.pos += 2;
            return true;
        }
        let start = self.pos + 2;
        let Some(found) = self.closing(start, "$$") else {
            if !silent {
                self.pending.push_str("$$");
            }
            self.pos = start;
            return true;
        };
        // `$$$$` is not a formula.
        if found == start {
            if !silent {
                self.pending.push_str("$$$$");
            }
            self.pos = start + 2;
            return true;
        }
        if !self.valid_block_delim(found) {
            if !silent {
                self.pending.push_str("$$");
            }
            self.pos = start;
            return true;
        }
        if !silent {
            let content = self.src[start..found].to_owned();
            let token = self.push("math_block", "math", 0);
            token.block = true;
            token.markup = "$$".to_owned();
            token.content = content;
        }
        self.pos = found + 2;
        true
    }

    /// The rule `wikilink` of the wiki: `[[target#heading|words]]`, and `![[target]]` to
    /// embed. The JavaScript looks at the next thousand UTF-16 units, so a link longer than
    /// that is not one.
    fn wikilink(&mut self, silent: bool) -> bool {
        let rest = &self.src[self.pos..];
        let embed = rest.starts_with('!');
        let Some(after) = rest[usize::from(embed)..].strip_prefix("[[") else { return false };
        let inner_len = after.find(['[', ']', '\n']).unwrap_or(after.len());
        if inner_len == 0 || !after[inner_len..].starts_with("]]") {
            return false;
        }
        let inner = &after[..inner_len];
        let whole = usize::from(embed) + 2 + inner_len + 2;
        if js::len16(&rest[..whole]) > 1000 {
            return false;
        }
        let Some(link) = parse_wiki_link(inner) else { return false };
        if !silent {
            self.push("wikilink", "", 0).meta = Meta::Wikilink { target: link.target, heading: link.heading, label: link.label, embed };
        }
        self.pos += whole;
        true
    }

    /// `processDelimiters` of `balance_pairs.ts`: gives each mark that closes the mark that
    /// opens it.
    fn process_delimiters(delimiters: &mut [Delimiter]) {
        // For each mark, kind of closer and length modulo three: the lowest opener to look at.
        let mut openers_bottom: HashMap<i32, [i64; 6]> = HashMap::new();
        let max = delimiters.len();
        if max == 0 {
            return;
        }
        // The first mark of the run that the closer is in.
        let mut header_index = 0;
        let mut last_token_index: i64 = -2;
        let mut jumps: Vec<usize> = Vec::with_capacity(max);
        for closer_index in 0..max {
            jumps.push(0);
            let (closer_marker, closer_token, closer_length, closer_close, closer_open) = {
                let closer = &delimiters[closer_index];
                (closer.marker, closer.token, closer.length, closer.close, closer.open)
            };
            // Marks of one run have tokens one after the other.
            if delimiters[header_index].marker != closer_marker || last_token_index != to_i64(closer_token) - 1 {
                header_index = closer_index;
            }
            last_token_index = to_i64(closer_token);
            if !closer_close {
                continue;
            }
            let bottoms = openers_bottom.entry(closer_marker).or_insert([-1; 6]);
            let slot = usize::from(closer_open) * 3 + closer_length % 3;
            let min_opener_index = bottoms[slot];
            let mut opener_index = to_i64(header_index) - to_i64(jumps[header_index]) - 1;
            let mut new_min_opener_index = opener_index;
            while opener_index > min_opener_index {
                let at = usize::try_from(opener_index).unwrap_or(0);
                let (opener_marker, opener_open, opener_end, opener_close, opener_length) = {
                    let opener = &delimiters[at];
                    (opener.marker, opener.open, opener.end, opener.close, opener.length)
                };
                if opener_marker == closer_marker && opener_open && opener_end.is_none() {
                    // The rule of three of CommonMark: when one of the two may both open and
                    // close, their lengths must not add to a multiple of three, unless both are.
                    let is_odd_match = (opener_close || closer_open)
                        && (opener_length + closer_length) % 3 == 0
                        && (opener_length % 3 != 0 || closer_length % 3 != 0);
                    if !is_odd_match {
                        // The marks between the two are jumped over by the next search.
                        let last_jump = if at > 0 && !delimiters[at - 1].open { jumps[at - 1] + 1 } else { 0 };
                        jumps[closer_index] = closer_index - at + last_jump;
                        jumps[at] = last_jump;
                        delimiters[closer_index].open = false;
                        delimiters[at].end = Some(closer_index);
                        delimiters[at].close = false;
                        new_min_opener_index = -1;
                        // The next mark starts a run of its own.
                        last_token_index = -2;
                        break;
                    }
                }
                opener_index -= to_i64(jumps[at]) + 1;
            }
            if new_min_opener_index != -1 {
                // No opener for this kind of closer below here: the next search stops sooner.
                bottoms[slot] = new_min_opener_index;
            }
        }
    }

    /// The lists of marks in the order of the JavaScript: the one of the text, then the one
    /// that each token opens.
    fn delimiter_lists(&self) -> Vec<usize> {
        std::iter::once(self.delimiters).chain(self.tokens_meta.iter().flatten().copied()).collect()
    }

    /// `link_pairs`.
    fn link_pairs(&mut self) {
        for list in self.delimiter_lists() {
            Self::process_delimiters(&mut self.lists[list]);
        }
    }

    /// `strikethrough.postProcess`.
    fn strikethrough_post_process(&mut self) {
        for list in self.delimiter_lists() {
            let delimiters = &self.lists[list];
            let mut lone_markers = Vec::new();
            for start_delim in delimiters {
                if start_delim.marker != 0x7E {
                    continue;
                }
                let Some(end) = start_delim.end else { continue };
                let end_token = delimiters[end].token;
                let token = &mut self.tokens[start_delim.token];
                token.kind = "s_open";
                token.tag = "s";
                token.nesting = 1;
                token.markup = "~~".to_owned();
                token.content = String::new();
                let token = &mut self.tokens[end_token];
                token.kind = "s_close";
                token.tag = "s";
                token.nesting = -1;
                token.markup = "~~".to_owned();
                token.content = String::new();
                if end_token > 0 && self.tokens[end_token - 1].kind == "text" && self.tokens[end_token - 1].content == "~" {
                    lone_markers.push(end_token - 1);
                }
            }
            // A lone `~` before the marks that close goes after them: `~~~a~~~` closes first.
            while let Some(index) = lone_markers.pop() {
                let mut after = index + 1;
                while after < self.tokens.len() && self.tokens[after].kind == "s_close" {
                    after += 1;
                }
                after -= 1;
                if index != after {
                    self.tokens.swap(index, after);
                }
            }
        }
    }

    /// `emphasis.postProcess`.
    fn emphasis_post_process(&mut self) {
        for list in self.delimiter_lists() {
            let delimiters = &self.lists[list];
            let mut index = delimiters.len();
            while index > 0 {
                index -= 1;
                let start_delim = &delimiters[index];
                if start_delim.marker != 0x5F && start_delim.marker != 0x2A {
                    continue;
                }
                let Some(end) = start_delim.end else { continue };
                let end_delim = &delimiters[end];
                // Two marks side by side on both ends are strong emphasis.
                let is_strong = index > 0
                    && delimiters[index - 1].end == Some(end + 1)
                    && delimiters[index - 1].marker == start_delim.marker
                    && delimiters[index - 1].token + 1 == start_delim.token
                    && delimiters.get(end + 1).is_some_and(|after| after.token == end_delim.token + 1);
                let mark = if start_delim.marker == 0x2A { "*" } else { "_" };
                let markup = if is_strong { mark.repeat(2) } else { mark.to_owned() };
                let token = &mut self.tokens[start_delim.token];
                token.kind = if is_strong { "strong_open" } else { "em_open" };
                token.tag = if is_strong { "strong" } else { "em" };
                token.nesting = 1;
                token.markup.clone_from(&markup);
                token.content = String::new();
                let token = &mut self.tokens[end_delim.token];
                token.kind = if is_strong { "strong_close" } else { "em_close" };
                token.tag = if is_strong { "strong" } else { "em" };
                token.nesting = -1;
                token.markup = markup;
                token.content = String::new();
                if is_strong {
                    self.tokens[delimiters[index - 1].token].content = String::new();
                    self.tokens[delimiters[end + 1].token].content = String::new();
                    index -= 1;
                }
            }
        }
    }

    /// `fragments_join`: the levels again after the marks became tags, and the texts that
    /// stand side by side as one.
    fn fragments_join(&mut self) {
        let mut level = 0;
        let tokens = std::mem::take(self.tokens);
        let mut joined: Vec<Token> = Vec::with_capacity(tokens.len());
        let mut waiting: Option<String> = None;
        let mut iter = tokens.into_iter().peekable();
        while let Some(mut token) = iter.next() {
            if token.nesting < 0 {
                level -= 1;
            }
            token.level = level;
            if token.nesting > 0 {
                level += 1;
            }
            if let Some(mut before) = waiting.take() {
                // The text that waits takes the next one at its end, so that a long run of texts
                // is copied once.
                before.push_str(&token.content);
                token.content = before;
            }
            if token.kind == "text" && iter.peek().is_some_and(|next| next.kind == "text") {
                // The text goes to the token after it, which keeps its own level.
                waiting = Some(token.content);
            } else {
                joined.push(token);
            }
        }
        *self.tokens = joined;
    }
}

fn to_i64(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// `AUTOLINK_RE`: a scheme of two to thirty-two characters, `:`, and no space, `<` or `>`.
fn is_autolink(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once(':') else { return false };
    let bytes = scheme.as_bytes();
    bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && (2..=32).contains(&bytes.len())
        && bytes[1..].iter().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'.' | b'-'))
        && !rest.bytes().any(|byte| byte <= 0x20 || byte == b'<' || byte == b'>')
}

/// `EMAIL_RE`: the address of an email as the HTML standard reads one.
fn is_email(url: &str) -> bool {
    let Some((name, host)) = url.split_once('@') else { return false };
    let label = |label: &str| {
        let bytes = label.as_bytes();
        (1..=63).contains(&bytes.len())
            && bytes[0].is_ascii_alphanumeric()
            && bytes[bytes.len() - 1].is_ascii_alphanumeric()
            && bytes.iter().all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
    };
    !name.is_empty()
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&byte))
        && host.split('.').all(label)
}
