//! The blocks of a page: `src/parser_block.ts`, `src/rules_block/` of markdown-it 15.1.0, the
//! definition of a note of markdown-it-footnote 4.1.0 and the block of a formula of
//! `@vscode/markdown-it-katex` 1.1.2, in the order in which the Node server gave the rules
//! to markdown-it.
//!
//! Each function is the JavaScript one, line for line, so that the two give the same tokens.
//! A place is a byte where the JavaScript has a UTF-16 unit: the rules look for ASCII
//! characters, and no byte of a longer character is one.

use lonely_wiki_core::js;

use super::common::{ascii_trim, byte, is_space, normalize_reference, parse_link_destination, parse_link_title};
use super::mdurl;
use super::token::{Meta, Token};

/// `MAX_LABEL_LENGTH` of `reference.ts`.
const MAX_LABEL_LENGTH: usize = 999;

/// `maxNesting` of the default options.
pub(crate) const MAX_NESTING: i32 = 100;

/// A link that a page defines apart, `[label]: address "title"`.
#[derive(Debug, Clone)]
pub(crate) struct Reference {
    pub title: String,
    pub href: String,
}

/// A note in the list of the notes of a page: `env.footnotes.list[n]`.
#[derive(Debug, Default)]
pub(crate) struct Note {
    /// The label, for a note written `[^label]`.
    pub label: Option<String>,
    /// How many references it has. A note written in the line has no count. When it takes
    /// the place of a note with a label, which happens when the first reference to that note
    /// is inside it, the JavaScript counts on from `undefined`, which gives no number: every
    /// later reference to the label is then written as the first.
    pub count: Option<usize>,
    /// The text of a note written in the line, `^[text]`.
    pub content: String,
    /// The tokens of a note written in the line.
    pub tokens: Option<Vec<Token>>,
}

/// The notes of a page: `env.footnotes`.
#[derive(Debug, Default)]
pub(crate) struct Footnotes {
    /// The number of each defined label, or -1 until something refers to it. The JavaScript
    /// keeps the label after `:`, which a map does not need.
    pub refs: Option<std::collections::HashMap<String, i64>>,
    /// The notes in the order of their first reference.
    pub list: Option<Vec<Note>>,
}

/// What the rules keep while they read one page: the `env` of the JavaScript.
#[derive(Debug, Default)]
pub(crate) struct Env {
    /// The links defined apart, by their label.
    pub references: Option<std::collections::HashMap<String, Reference>>,
    /// How many UTF-16 units of addresses and titles the links defined apart may still write.
    pub reference_budget: Option<usize>,
    /// How many empty cells the tables may still add.
    pub table_cell_budget: Option<usize>,
    /// The notes.
    pub footnotes: Option<Footnotes>,
    /// How many texts inside a text are being read: the description of an image inside the
    /// description of an image, a note inside a note. See `inline.rs`.
    pub depth: usize,
}

/// `state.parentType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Parent {
    Root,
    Table,
    Blockquote,
    List,
    Paragraph,
    Reference,
    Footnote,
}

/// The rules, in the order of the ruler after the plugins: `math_block` after `blockquote`,
/// `footnote_def` before `reference`. `html_block` is left out: with `html: false` it refuses
/// every line.
#[derive(Debug, Clone, Copy)]
enum Rule {
    Table,
    Code,
    Fence,
    Blockquote,
    MathBlock,
    Hr,
    List,
    FootnoteDef,
    Reference,
    Heading,
    Lheading,
    Paragraph,
}

/// `getRules("")`.
const ALL: [Rule; 12] = [
    Rule::Table,
    Rule::Code,
    Rule::Fence,
    Rule::Blockquote,
    Rule::MathBlock,
    Rule::Hr,
    Rule::List,
    Rule::FootnoteDef,
    Rule::Reference,
    Rule::Heading,
    Rule::Lheading,
    Rule::Paragraph,
];
/// `getRules("paragraph")` and `getRules("reference")`: the rules that end a paragraph, and a
/// link defined apart.
const ENDS_PARAGRAPH: [Rule; 8] =
    [Rule::Table, Rule::Fence, Rule::Blockquote, Rule::MathBlock, Rule::Hr, Rule::List, Rule::FootnoteDef, Rule::Heading];
/// `getRules("blockquote")`.
const ENDS_BLOCKQUOTE: [Rule; 6] = [Rule::Fence, Rule::Blockquote, Rule::MathBlock, Rule::Hr, Rule::List, Rule::Heading];
/// `getRules("list")`.
const ENDS_LIST: [Rule; 4] = [Rule::Fence, Rule::Blockquote, Rule::MathBlock, Rule::Hr];

/// `StateBlock`.
pub(crate) struct Block<'a> {
    src: &'a str,
    env: &'a mut Env,
    tokens: &'a mut Vec<Token>,
    /// Where each line starts and ends.
    b_marks: Vec<usize>,
    e_marks: Vec<usize>,
    /// How many bytes of white space start each line, and how many columns they are.
    t_shift: Vec<i32>,
    s_count: Vec<i32>,
    /// The columns before the line that a blockquote or a list took, for the tabs.
    bs_count: Vec<i32>,
    blk_indent: i32,
    line: usize,
    line_max: usize,
    tight: bool,
    list_indent: i32,
    parent_type: Parent,
    level: i32,
}

/// A count of the JavaScript as the number that the port keeps for it.
fn int(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// A number that the rules never let go below zero, as a place.
fn place(value: i32) -> usize {
    usize::try_from(value).unwrap_or(0)
}

/// `ParserBlock.parse`.
pub(crate) fn parse(src: &str, env: &mut Env, tokens: &mut Vec<Token>) {
    if src.is_empty() {
        return;
    }
    let mut state = Block::new(src, env, tokens);
    let (line, line_max) = (state.line, state.line_max);
    state.tokenize(line, line_max);
}

impl<'a> Block<'a> {
    fn new(src: &'a str, env: &'a mut Env, tokens: &'a mut Vec<Token>) -> Self {
        let mut state = Self {
            src,
            env,
            tokens,
            b_marks: Vec::new(),
            e_marks: Vec::new(),
            t_shift: Vec::new(),
            s_count: Vec::new(),
            bs_count: Vec::new(),
            blk_indent: 0,
            line: 0,
            line_max: 0,
            tight: false,
            list_indent: -1,
            parent_type: Parent::Root,
            level: 0,
        };
        let bytes = src.as_bytes();
        let len = bytes.len();
        let (mut start, mut indent, mut offset, mut indent_found) = (0, 0, 0, false);
        let mut pos = 0;
        while pos < len {
            let ch = i32::from(bytes[pos]);
            if !indent_found {
                if is_space(ch) {
                    indent += 1;
                    if ch == 0x09 {
                        offset += 4 - offset % 4;
                    } else {
                        offset += 1;
                    }
                    pos += 1;
                    continue;
                }
                indent_found = true;
            }
            if ch == 0x0A || pos == len - 1 {
                if ch != 0x0A {
                    pos += 1;
                }
                state.b_marks.push(start);
                state.e_marks.push(pos);
                state.t_shift.push(indent);
                state.s_count.push(offset);
                state.bs_count.push(0);
                indent_found = false;
                indent = 0;
                offset = 0;
                start = pos + 1;
            }
            pos += 1;
        }
        // A fake line at the end, so that a rule may look one line past the last.
        state.b_marks.push(len);
        state.e_marks.push(len);
        state.t_shift.push(0);
        state.s_count.push(0);
        state.bs_count.push(0);
        state.line_max = state.b_marks.len() - 1;
        state
    }

    fn at(&self, pos: usize) -> i32 {
        byte(self.src, pos)
    }

    /// Where the text of a line starts, after its white space.
    fn start(&self, line: usize) -> usize {
        self.b_marks[line] + place(self.t_shift[line])
    }

    /// The text between two places, where the end may be one past the end of the page.
    fn slice(&self, start: usize, end: usize) -> &'a str {
        let end = end.min(self.src.len());
        self.src.get(start.min(end)..end).unwrap_or_default()
    }

    /// `state.push`.
    fn push(&mut self, kind: &'static str, tag: &'static str, nesting: i8) -> &mut Token {
        let mut token = Token::new(kind, tag, nesting);
        token.block = true;
        if nesting < 0 {
            self.level -= 1;
        }
        token.level = self.level;
        if nesting > 0 {
            self.level += 1;
        }
        self.tokens.push(token);
        let last = self.tokens.len() - 1;
        &mut self.tokens[last]
    }

    fn is_empty(&self, line: usize) -> bool {
        self.start(line) >= self.e_marks[line]
    }

    fn skip_empty_lines(&self, from: usize) -> usize {
        let mut from = from;
        while from < self.line_max {
            if self.start(from) < self.e_marks[from] {
                break;
            }
            from += 1;
        }
        from
    }

    fn skip_spaces(&self, pos: usize) -> usize {
        let mut pos = pos;
        while pos < self.src.len() && is_space(self.at(pos)) {
            pos += 1;
        }
        pos
    }

    fn skip_spaces_back(&self, pos: usize, min: usize) -> usize {
        let mut pos = pos;
        if pos <= min {
            return pos;
        }
        while pos > min {
            pos -= 1;
            if !is_space(self.at(pos)) {
                return pos + 1;
            }
        }
        pos
    }

    fn skip_chars(&self, pos: usize, code: i32) -> usize {
        let mut pos = pos;
        while pos < self.src.len() && self.at(pos) == code {
            pos += 1;
        }
        pos
    }

    fn skip_chars_back(&self, pos: usize, code: i32, min: usize) -> usize {
        let mut pos = pos;
        if pos <= min {
            return pos;
        }
        while pos > min {
            pos -= 1;
            if code != self.at(pos) {
                return pos + 1;
            }
        }
        pos
    }

    /// `getLines`: the lines from `begin` to `end`, without the first `indent` columns of each.
    fn get_lines(&self, begin: usize, end: usize, indent: i32, keep_last_lf: bool) -> String {
        if begin >= end {
            return String::new();
        }
        let mut out = String::new();
        for line in begin..end {
            let mut line_indent = 0;
            let line_start = self.b_marks[line];
            let mut first = line_start;
            let last = if line + 1 < end || keep_last_lf { self.e_marks[line] + 1 } else { self.e_marks[line] };
            while first < last && line_indent < indent {
                let ch = self.at(first);
                if is_space(ch) {
                    if ch == 0x09 {
                        line_indent += 4 - (line_indent + self.bs_count[line]) % 4;
                    } else {
                        line_indent += 1;
                    }
                } else if int(first - line_start) < self.t_shift[line] {
                    // The marks of a blockquote that this line is inside count as columns.
                    line_indent += 1;
                } else {
                    break;
                }
                first += 1;
            }
            if line_indent > indent {
                // A tab that goes past the indent leaves its last columns as spaces.
                out.extend(std::iter::repeat_n(' ', place(line_indent - indent)));
            }
            out.push_str(self.slice(first, last));
        }
        out
    }

    /// `ParserBlock.tokenize`.
    fn tokenize(&mut self, start_line: usize, end_line: usize) {
        let mut line = start_line;
        let mut has_empty_lines = false;
        while line < end_line {
            line = self.skip_empty_lines(line);
            self.line = line;
            if line >= end_line {
                break;
            }
            // The end of a nested block: a line that is indented less than the block.
            if self.s_count[line] < self.blk_indent {
                break;
            }
            if self.level >= MAX_NESTING {
                self.line = end_line;
                break;
            }
            for rule in ALL {
                if self.run(rule, line, end_line, false) {
                    break;
                }
            }
            // `paragraph` takes every line that no other rule took, so one rule always matched
            // and moved `self.line`.
            self.tight = !has_empty_lines;
            if self.line > 0 && self.is_empty(self.line - 1) {
                has_empty_lines = true;
            }
            line = self.line;
            if line < end_line && self.is_empty(line) {
                has_empty_lines = true;
                line += 1;
                self.line = line;
            }
        }
    }

    fn run(&mut self, rule: Rule, start_line: usize, end_line: usize, silent: bool) -> bool {
        match rule {
            Rule::Table => self.table(start_line, end_line, silent),
            Rule::Code => self.code(start_line, end_line),
            Rule::Fence => self.fence(start_line, end_line, silent),
            Rule::Blockquote => self.blockquote(start_line, end_line, silent),
            Rule::MathBlock => self.math_block(start_line, end_line, silent),
            Rule::Hr => self.hr(start_line, silent),
            Rule::List => self.list(start_line, end_line, silent),
            Rule::FootnoteDef => self.footnote_def(start_line, end_line, silent),
            Rule::Reference => self.reference(start_line, silent),
            Rule::Heading => self.heading(start_line, silent),
            Rule::Lheading => self.lheading(start_line, end_line),
            Rule::Paragraph => self.paragraph(start_line, end_line),
        }
    }

    /// Whether one of the rules of a list would start a block at a line.
    fn terminates(&mut self, rules: &[Rule], line: usize, end_line: usize) -> bool {
        rules.iter().any(|rule| self.run(*rule, line, end_line, true))
    }

    /// `getLine` of `table.ts`.
    fn line_text(&self, line: usize) -> &'a str {
        self.slice(self.start(line), self.e_marks[line])
    }

    /// `table`.
    fn table(&mut self, start_line: usize, end_line: usize, silent: bool) -> bool {
        // Two lines at least: the header and the line of dashes under it.
        if start_line + 2 > end_line {
            return false;
        }
        let mut next_line = start_line + 1;
        if self.s_count[next_line] < self.blk_indent {
            return false;
        }
        if self.s_count[next_line] - self.blk_indent >= 4 {
            return false;
        }
        let mut pos = self.start(next_line);
        if pos >= self.e_marks[next_line] {
            return false;
        }
        let first_ch = self.at(pos);
        pos += 1;
        if first_ch != 0x7C && first_ch != 0x2D && first_ch != 0x3A {
            return false;
        }
        if pos >= self.e_marks[next_line] {
            return false;
        }
        let second_ch = self.at(pos);
        pos += 1;
        if second_ch != 0x7C && second_ch != 0x2D && second_ch != 0x3A && !is_space(second_ch) {
            return false;
        }
        // A line that starts with `- ` is an item of a list.
        if first_ch == 0x2D && is_space(second_ch) {
            return false;
        }
        while pos < self.e_marks[next_line] {
            let ch = self.at(pos);
            if ch != 0x7C && ch != 0x2D && ch != 0x3A && !is_space(ch) {
                return false;
            }
            pos += 1;
        }
        let line_text = self.line_text(start_line + 1);
        let columns: Vec<&str> = line_text.split('|').collect();
        let mut aligns: Vec<&'static str> = Vec::new();
        for (index, column) in columns.iter().enumerate() {
            let cell = js::trim(column);
            if cell.is_empty() {
                // A pipe at the start or at the end of the line makes an empty column.
                if index == 0 || index == columns.len() - 1 {
                    continue;
                }
                return false;
            }
            if !is_align(cell) {
                return false;
            }
            if cell.ends_with(':') {
                aligns.push(if cell.starts_with(':') { "center" } else { "right" });
            } else if cell.starts_with(':') {
                aligns.push("left");
            } else {
                aligns.push("");
            }
        }
        let line_text = js::trim(self.line_text(start_line));
        if !line_text.contains('|') {
            return false;
        }
        if self.s_count[start_line] - self.blk_indent >= 4 {
            return false;
        }
        let columns = escaped_split(line_text);
        // The header must have as many columns as the line of dashes.
        let column_count = columns.len();
        if column_count == 0 || column_count != aligns.len() {
            return false;
        }
        if silent {
            return true;
        }
        self.env.table_cell_budget.get_or_insert(100_000);
        let old_parent_type = self.parent_type;
        // The type is `table` so that the rules of a paragraph that end it see no paragraph.
        self.parent_type = Parent::Table;
        self.push("table_open", "table", 1);
        self.push("thead_open", "thead", 1);
        self.push("tr_open", "tr", 1);
        for (index, column) in columns.iter().enumerate() {
            let token = self.push("th_open", "th", 1);
            if !aligns[index].is_empty() {
                token.attrs = Some(vec![("style".to_owned(), format!("text-align:{}", aligns[index]))]);
            }
            let token = self.push("inline", "", 0);
            token.content = js::trim(column).to_owned();
            token.children = Some(Vec::new());
            self.push("th_close", "th", -1);
        }
        self.push("tr_close", "tr", -1);
        self.push("thead_close", "thead", -1);
        let mut has_body = false;
        next_line = start_line + 2;
        while next_line < end_line {
            if self.s_count[next_line] < self.blk_indent {
                break;
            }
            if self.terminates(&ENDS_BLOCKQUOTE, next_line, end_line) {
                break;
            }
            let line_text = js::trim(self.line_text(next_line));
            if line_text.is_empty() {
                break;
            }
            if self.s_count[next_line] - self.blk_indent >= 4 {
                break;
            }
            let columns = escaped_split(line_text);
            // A row with few cells is filled, and a page may not ask for cells without end.
            let missing_cells = column_count.saturating_sub(columns.len());
            let budget = self.env.table_cell_budget.unwrap_or(0);
            if missing_cells > budget {
                break;
            }
            self.env.table_cell_budget = Some(budget - missing_cells);
            if next_line == start_line + 2 {
                self.push("tbody_open", "tbody", 1);
                has_body = true;
            }
            self.push("tr_open", "tr", 1);
            for (index, align) in aligns.iter().enumerate() {
                let token = self.push("td_open", "td", 1);
                if !align.is_empty() {
                    token.attrs = Some(vec![("style".to_owned(), format!("text-align:{align}"))]);
                }
                let token = self.push("inline", "", 0);
                token.content = columns.get(index).map_or_else(String::new, |column| js::trim(column).to_owned());
                token.children = Some(Vec::new());
                self.push("td_close", "td", -1);
            }
            self.push("tr_close", "tr", -1);
            next_line += 1;
        }
        if has_body {
            self.push("tbody_close", "tbody", -1);
        }
        self.push("table_close", "table", -1);
        self.parent_type = old_parent_type;
        self.line = next_line;
        true
    }

    /// `code`: a block of code that is indented by four columns.
    fn code(&mut self, start_line: usize, end_line: usize) -> bool {
        if self.s_count[start_line] - self.blk_indent < 4 {
            return false;
        }
        let mut next_line = start_line + 1;
        let mut last = next_line;
        while next_line < end_line {
            if self.is_empty(next_line) {
                next_line += 1;
                continue;
            }
            if self.s_count[next_line] - self.blk_indent >= 4 {
                next_line += 1;
                last = next_line;
                continue;
            }
            break;
        }
        self.line = last;
        let content = self.get_lines(start_line, last, 4 + self.blk_indent, false) + "\n";
        self.push("code_block", "code", 0).content = content;
        true
    }

    /// `fence`: a block of code between two lines of backticks or tildes.
    fn fence(&mut self, start_line: usize, end_line: usize, silent: bool) -> bool {
        let mut pos = self.start(start_line);
        let mut max = self.e_marks[start_line];
        if self.s_count[start_line] - self.blk_indent >= 4 {
            return false;
        }
        if pos + 3 > max {
            return false;
        }
        let marker = self.at(pos);
        if marker != 0x7E && marker != 0x60 {
            return false;
        }
        let mut mem = pos;
        pos = self.skip_chars(pos, marker);
        let len = pos - mem;
        if len < 3 {
            return false;
        }
        let markup = self.slice(mem, pos);
        let params = self.slice(pos, max);
        if marker == 0x60 && params.contains('`') {
            return false;
        }
        if silent {
            return true;
        }
        let mut next_line = start_line;
        let mut have_end_marker = false;
        loop {
            next_line += 1;
            if next_line >= end_line {
                // A fence that nothing closes takes the rest of the block.
                break;
            }
            mem = self.start(next_line);
            pos = mem;
            max = self.e_marks[next_line];
            if pos < max && self.s_count[next_line] < self.blk_indent {
                // A line that is not empty and is indented less ends the list that holds the fence.
                break;
            }
            if self.at(pos) != marker {
                continue;
            }
            if self.s_count[next_line] - self.blk_indent >= 4 {
                continue;
            }
            pos = self.skip_chars(pos, marker);
            if pos - mem < len {
                continue;
            }
            pos = self.skip_spaces(pos);
            if pos < max {
                continue;
            }
            have_end_marker = true;
            break;
        }
        let indent = self.s_count[start_line];
        self.line = next_line + usize::from(have_end_marker);
        let content = self.get_lines(start_line + 1, next_line, indent, true);
        let token = self.push("fence", "code", 0);
        token.info = params.to_owned();
        token.content = content;
        token.markup = markup.to_owned();
        token.line = start_line;
        true
    }

    /// `blockquote`.
    fn blockquote(&mut self, start_line: usize, end_line: usize, silent: bool) -> bool {
        let mut pos = self.start(start_line);
        let old_line_max = self.line_max;
        if self.s_count[start_line] - self.blk_indent >= 4 {
            return false;
        }
        if self.at(pos) != 0x3E {
            return false;
        }
        if silent {
            return true;
        }
        let mut old_b_marks = Vec::new();
        let mut old_bs_count = Vec::new();
        let mut old_s_count = Vec::new();
        let mut old_t_shift = Vec::new();
        let old_parent_type = self.parent_type;
        self.parent_type = Parent::Blockquote;
        let mut last_line_empty = false;
        let mut next_line = start_line;
        // The lines of the quote are found first, with their marks taken away, and read after.
        while next_line < end_line {
            // A line indented less than the block ends a quote that is inside a list, but not
            // a paragraph of the quote that goes on without its mark.
            let is_outdented = self.s_count[next_line] < self.blk_indent;
            pos = self.start(next_line);
            let max = self.e_marks[next_line];
            if pos >= max {
                break;
            }
            let ch = self.at(pos);
            pos += 1;
            if ch == 0x3E && !is_outdented {
                let mut initial = self.s_count[next_line] + 1;
                let space_after_marker;
                let adjust_tab;
                if self.at(pos) == 0x20 {
                    pos += 1;
                    initial += 1;
                    adjust_tab = false;
                    space_after_marker = true;
                } else if self.at(pos) == 0x09 {
                    space_after_marker = true;
                    if (self.bs_count[next_line] + initial) % 4 == 3 {
                        pos += 1;
                        initial += 1;
                        adjust_tab = false;
                    } else {
                        adjust_tab = true;
                    }
                } else {
                    space_after_marker = false;
                    adjust_tab = false;
                }
                let mut offset = initial;
                old_b_marks.push(self.b_marks[next_line]);
                self.b_marks[next_line] = pos;
                while pos < max {
                    let ch = self.at(pos);
                    if is_space(ch) {
                        if ch == 0x09 {
                            offset += 4 - (offset + self.bs_count[next_line] + i32::from(adjust_tab)) % 4;
                        } else {
                            offset += 1;
                        }
                    } else {
                        break;
                    }
                    pos += 1;
                }
                last_line_empty = pos >= max;
                old_bs_count.push(self.bs_count[next_line]);
                self.bs_count[next_line] = self.s_count[next_line] + 1 + i32::from(space_after_marker);
                old_s_count.push(self.s_count[next_line]);
                self.s_count[next_line] = offset - initial;
                old_t_shift.push(self.t_shift[next_line]);
                self.t_shift[next_line] = int(pos - self.b_marks[next_line]);
                next_line += 1;
                continue;
            }
            if last_line_empty {
                break;
            }
            if self.terminates(&ENDS_BLOCKQUOTE, next_line, end_line) {
                // What comes next is another block: the quote ends here, and the lines after
                // are hidden from what is read inside it.
                self.line_max = next_line;
                if self.blk_indent != 0 {
                    old_b_marks.push(self.b_marks[next_line]);
                    old_bs_count.push(self.bs_count[next_line]);
                    old_t_shift.push(self.t_shift[next_line]);
                    old_s_count.push(self.s_count[next_line]);
                    self.s_count[next_line] -= self.blk_indent;
                }
                break;
            }
            old_b_marks.push(self.b_marks[next_line]);
            old_bs_count.push(self.bs_count[next_line]);
            old_t_shift.push(self.t_shift[next_line]);
            old_s_count.push(self.s_count[next_line]);
            // A line of a paragraph that goes on without the mark: never the start of a block.
            self.s_count[next_line] = -1;
            next_line += 1;
        }
        let old_indent = self.blk_indent;
        self.blk_indent = 0;
        self.push("blockquote_open", "blockquote", 1).markup = ">".to_owned();
        self.tokenize(start_line, next_line);
        self.push("blockquote_close", "blockquote", -1).markup = ">".to_owned();
        self.line_max = old_line_max;
        self.parent_type = old_parent_type;
        for (index, old) in old_t_shift.iter().enumerate() {
            self.b_marks[index + start_line] = old_b_marks[index];
            self.t_shift[index + start_line] = *old;
            self.s_count[index + start_line] = old_s_count[index];
            self.bs_count[index + start_line] = old_bs_count[index];
        }
        self.blk_indent = old_indent;
        true
    }

    /// `hr`: a line of three or more `*`, `-` or `_`.
    fn hr(&mut self, start_line: usize, silent: bool) -> bool {
        let max = self.e_marks[start_line];
        if self.s_count[start_line] - self.blk_indent >= 4 {
            return false;
        }
        let mut pos = self.start(start_line);
        let marker = self.at(pos);
        pos += 1;
        if marker != 0x2A && marker != 0x2D && marker != 0x5F {
            return false;
        }
        let mut count = 1;
        while pos < max {
            let ch = self.at(pos);
            pos += 1;
            if ch != marker && !is_space(ch) {
                return false;
            }
            if ch == marker {
                count += 1;
            }
        }
        if count < 3 {
            return false;
        }
        if silent {
            return true;
        }
        self.line = start_line + 1;
        let markup = marker_text(marker).repeat(count);
        self.push("hr", "hr", 0).markup = markup;
        true
    }

    /// `skipBulletListMarker`: the place after the mark of an item, or nothing.
    fn skip_bullet_list_marker(&self, start_line: usize) -> Option<usize> {
        let max = self.e_marks[start_line];
        let mut pos = self.start(start_line);
        let marker = self.at(pos);
        pos += 1;
        if marker != 0x2A && marker != 0x2D && marker != 0x2B {
            return None;
        }
        if pos < max && !is_space(self.at(pos)) {
            // `-test` is not an item.
            return None;
        }
        Some(pos)
    }

    /// `skipOrderedListMarker`: the place after the number and its mark, or nothing.
    fn skip_ordered_list_marker(&self, start_line: usize) -> Option<usize> {
        let start = self.start(start_line);
        let max = self.e_marks[start_line];
        let mut pos = start;
        // A number and its mark are two characters at least.
        if pos + 1 >= max {
            return None;
        }
        let mut ch = self.at(pos);
        pos += 1;
        if !(0x30..=0x39).contains(&ch) {
            return None;
        }
        loop {
            if pos >= max {
                return None;
            }
            ch = self.at(pos);
            pos += 1;
            if (0x30..=0x39).contains(&ch) {
                // A number of an item has nine digits at most, as CommonMark says.
                if pos - start >= 10 {
                    return None;
                }
                continue;
            }
            if ch == 0x29 || ch == 0x2E {
                break;
            }
            return None;
        }
        if pos < max && !is_space(self.at(pos)) {
            // `1.test` is not an item.
            return None;
        }
        Some(pos)
    }

    /// `markTightParagraphs`: the paragraphs of the items of a tight list are not written.
    fn mark_tight_paragraphs(&mut self, index: usize) {
        let level = self.level + 2;
        let mut at = index + 2;
        while at + 2 < self.tokens.len() {
            if self.tokens[at].level == level && self.tokens[at].kind == "paragraph_open" {
                self.tokens[at + 2].hidden = true;
                self.tokens[at].hidden = true;
                at += 2;
            }
            at += 1;
        }
    }

    /// `list`.
    fn list(&mut self, start_line: usize, end_line: usize, silent: bool) -> bool {
        let mut next_line = start_line;
        let mut tight = true;
        if self.s_count[next_line] - self.blk_indent >= 4 {
            return false;
        }
        // An item indented much more than the list it would be in, which is not a sublist.
        if self.list_indent >= 0 && self.s_count[next_line] - self.list_indent >= 4 && self.s_count[next_line] < self.blk_indent {
            return false;
        }
        // A list ends a paragraph only when the item has text and, when numbered, starts at 1.
        let is_terminating_paragraph = silent && self.parent_type == Parent::Paragraph && self.s_count[next_line] >= self.blk_indent;
        let is_ordered;
        let mut marker_value = 0;
        let mut start = 0;
        let mut pos_after_marker;
        if let Some(pos) = self.skip_ordered_list_marker(next_line) {
            pos_after_marker = pos;
            is_ordered = true;
            start = self.start(next_line);
            // Nine digits at most, so the number fits.
            marker_value = self.slice(start, pos_after_marker - 1).parse::<u32>().unwrap_or(0);
            if is_terminating_paragraph && marker_value != 1 {
                return false;
            }
        } else if let Some(pos) = self.skip_bullet_list_marker(next_line) {
            pos_after_marker = pos;
            is_ordered = false;
        } else {
            return false;
        }
        if is_terminating_paragraph && self.skip_spaces(pos_after_marker) >= self.e_marks[next_line] {
            return false;
        }
        if silent {
            return true;
        }
        let marker_char_code = self.at(pos_after_marker - 1);
        let markup = marker_text(marker_char_code);
        let list_token_index = self.tokens.len();
        if is_ordered {
            let token = self.push("ordered_list_open", "ol", 1);
            if marker_value != 1 {
                token.attrs = Some(vec![("start".to_owned(), marker_value.to_string())]);
            }
        } else {
            self.push("bullet_list_open", "ul", 1);
        }
        self.tokens[list_token_index].markup = markup.clone();
        let mut prev_empty_end = false;
        let old_parent_type = self.parent_type;
        self.parent_type = Parent::List;
        while next_line < end_line {
            let mut pos = pos_after_marker;
            let max = self.e_marks[next_line];
            let initial = self.s_count[next_line] + int(pos_after_marker) - int(self.start(next_line));
            let mut offset = initial;
            while pos < max {
                let ch = self.at(pos);
                if ch == 0x09 {
                    offset += 4 - (offset + self.bs_count[next_line]) % 4;
                } else if ch == 0x20 {
                    offset += 1;
                } else {
                    break;
                }
                pos += 1;
            }
            let content_start = pos;
            // An item that starts with an empty line, or with code, is indented by one space.
            let mut indent_after_marker = if content_start >= max { 1 } else { offset - initial };
            if indent_after_marker > 4 {
                indent_after_marker = 1;
            }
            // The text of the item is indented by the mark and the spaces after it.
            let indent = initial + indent_after_marker;
            let number = if is_ordered { self.src[start..pos_after_marker - 1].to_owned() } else { String::new() };
            let token = self.push("list_item_open", "li", 1);
            token.markup = markup.clone();
            token.info = number;
            let old_tight = self.tight;
            let old_t_shift = self.t_shift[next_line];
            let old_s_count = self.s_count[next_line];
            let old_list_indent = self.list_indent;
            self.list_indent = self.blk_indent;
            self.blk_indent = indent;
            self.tight = true;
            self.t_shift[next_line] = int(content_start) - int(self.b_marks[next_line]);
            self.s_count[next_line] = offset;
            if content_start >= max && self.is_empty(next_line + 1) {
                // An item with nothing and an empty line after it: the list goes on, and what
                // comes next is not inside this item.
                self.line = (self.line + 2).min(end_line);
            } else {
                self.tokenize(next_line, end_line);
            }
            if !self.tight || prev_empty_end {
                tight = false;
            }
            // An item that ends with an empty line makes the list loose, if another item follows.
            prev_empty_end = self.line - next_line > 1 && self.is_empty(self.line - 1);
            self.blk_indent = self.list_indent;
            self.list_indent = old_list_indent;
            self.t_shift[next_line] = old_t_shift;
            self.s_count[next_line] = old_s_count;
            self.tight = old_tight;
            self.push("list_item_close", "li", -1).markup = markup.clone();
            next_line = self.line;
            if next_line >= end_line {
                break;
            }
            if self.s_count[next_line] < self.blk_indent {
                break;
            }
            if self.s_count[next_line] - self.blk_indent >= 4 {
                break;
            }
            if self.terminates(&ENDS_LIST, next_line, end_line) {
                break;
            }
            if is_ordered {
                let Some(pos) = self.skip_ordered_list_marker(next_line) else { break };
                pos_after_marker = pos;
                start = self.start(next_line);
            } else {
                let Some(pos) = self.skip_bullet_list_marker(next_line) else { break };
                pos_after_marker = pos;
            }
            // Another mark starts another list.
            if marker_char_code != self.at(pos_after_marker - 1) {
                break;
            }
        }
        if is_ordered {
            self.push("ordered_list_close", "ol", -1).markup = markup;
        } else {
            self.push("bullet_list_close", "ul", -1).markup = markup;
        }
        self.line = next_line;
        self.parent_type = old_parent_type;
        if tight {
            self.mark_tight_paragraphs(list_token_index);
        }
        true
    }

    /// `lineEnd` of `reference.ts`: the end of a line with its line break.
    fn line_end(&self, line: usize) -> usize {
        (self.e_marks[line] + 1).min(self.src.len())
    }

    /// `getNextLinePos`: where the next line of a link defined apart goes on, or nothing when
    /// the line is empty or starts another block.
    fn next_line_pos(&mut self, next_line: usize) -> Option<usize> {
        let end_line = self.line_max;
        if next_line >= end_line || self.is_empty(next_line) {
            return None;
        }
        // A line indented as code, or the line of a quote without its mark, goes on.
        let is_continuation = self.s_count[next_line] - self.blk_indent > 3 || self.s_count[next_line] < 0;
        if !is_continuation {
            let old_parent_type = self.parent_type;
            self.parent_type = Parent::Reference;
            let terminate = self.terminates(&ENDS_PARAGRAPH, next_line, end_line);
            self.parent_type = old_parent_type;
            if terminate {
                return None;
            }
        }
        Some(self.start(next_line))
    }

    /// `reference`: `[label]: address "title"`, which writes nothing where it stands.
    fn reference(&mut self, start_line: usize, silent: bool) -> bool {
        let src = self.src;
        let mut pos = self.start(start_line);
        let mut next_line = start_line + 1;
        if self.s_count[start_line] - self.blk_indent >= 4 {
            return false;
        }
        if self.at(pos) != 0x5B {
            return false;
        }
        let mut max = self.line_end(start_line);
        let mut raw_label = String::new();
        // How long the label is so far for the JavaScript, in UTF-16 units.
        let mut units = 0;
        let mut label_end = None;
        pos += 1;
        let mut segment_start = pos;
        while pos < max {
            let mut ch = self.at(pos);
            // The JavaScript counts at each unit. The count is the same at the start of each
            // character, and nothing is decided in the middle of one.
            if !is_continuation(ch) && units > MAX_LABEL_LENGTH * 2 {
                return false;
            }
            if ch == 0x5B {
                return false;
            }
            if ch == 0x5D {
                label_end = Some(pos);
                break;
            }
            if ch == 0x5C {
                units += 1;
                pos += 1;
                ch = self.at(pos);
            }
            if ch == 0x0A && pos < max {
                let Some(next_pos) = self.next_line_pos(next_line) else { return false };
                raw_label.push_str(self.slice(segment_start, max));
                units += 1;
                pos = next_pos;
                segment_start = next_pos;
                max = self.line_end(next_line);
                next_line += 1;
                continue;
            }
            units += unit_weight(ch);
            pos += 1;
        }
        let Some(label_end) = label_end else { return false };
        if self.at(label_end + 1) != 0x3A {
            return false;
        }
        raw_label.push_str(self.slice(segment_start, label_end));
        // `rawLabel.length > 999 && countCodePoints(rawLabel) > 999`: the second says both.
        if raw_label.chars().count() > MAX_LABEL_LENGTH {
            return false;
        }
        // The address may start in the next line.
        pos = label_end + 2;
        while pos < max {
            let ch = self.at(pos);
            if ch == 0x0A {
                let Some(next_pos) = self.next_line_pos(next_line) else { break };
                pos = next_pos;
                max = self.line_end(next_line);
                next_line += 1;
            } else if is_space(ch) {
                pos += 1;
            } else {
                break;
            }
        }
        let destination = parse_link_destination(src, pos, max);
        if !destination.ok {
            return false;
        }
        let href = mdurl::normalize_link(&destination.text);
        if !mdurl::validate_link(&href) {
            return false;
        }
        pos = destination.pos;
        // Where the address ends, to come back to when what follows is not a title.
        let dest_end_pos = pos;
        let dest_end_max = max;
        let dest_end_line_no = next_line;
        while pos < max {
            let ch = self.at(pos);
            if ch == 0x0A {
                let Some(next_pos) = self.next_line_pos(next_line) else { break };
                pos = next_pos;
                max = self.line_end(next_line);
                next_line += 1;
            } else if is_space(ch) {
                pos += 1;
            } else {
                break;
            }
        }
        let title_start = pos;
        let mut title_result = parse_link_title(src, pos, max, None);
        while title_result.can_continue {
            let Some(next_pos) = self.next_line_pos(next_line) else { break };
            pos = next_pos;
            max = self.line_end(next_line);
            next_line += 1;
            title_result = parse_link_title(src, pos, max, Some(&title_result));
        }
        let mut title;
        if title_start != dest_end_pos && title_result.ok {
            title = title_result.text;
            pos = title_result.pos;
        } else {
            title = String::new();
            pos = dest_end_pos;
            max = dest_end_max;
            next_line = dest_end_line_no;
        }
        while pos < max && is_space(self.at(pos)) {
            pos += 1;
        }
        if pos < max && self.at(pos) != 0x0A && !title.is_empty() {
            // Something follows the title in its line: then it was no title, and the address
            // must end its own line.
            title = String::new();
            pos = dest_end_pos;
            max = dest_end_max;
            next_line = dest_end_line_no;
            while pos < max && is_space(self.at(pos)) {
                pos += 1;
            }
        }
        if pos < max && self.at(pos) != 0x0A {
            return false;
        }
        let label = normalize_reference(&raw_label);
        if label.is_empty() {
            // CommonMark allows `[]: address`, which nothing can refer to.
            return false;
        }
        if silent {
            return true;
        }
        // The first definition of a label is the one that counts.
        self.env.references.get_or_insert_with(Default::default).entry(label).or_insert(Reference { title, href });
        self.push("reference_definition", "", 0).hidden = true;
        self.line = next_line;
        true
    }

    /// `heading`: `# Title`.
    fn heading(&mut self, start_line: usize, silent: bool) -> bool {
        let mut pos = self.start(start_line);
        let mut max = self.e_marks[start_line];
        if self.s_count[start_line] - self.blk_indent >= 4 {
            return false;
        }
        let mut ch = self.at(pos);
        if ch != 0x23 || pos >= max {
            return false;
        }
        let mut level = 1;
        pos += 1;
        ch = self.at(pos);
        while ch == 0x23 && pos < max && level <= 6 {
            level += 1;
            pos += 1;
            ch = self.at(pos);
        }
        if level > 6 || (pos < max && !is_space(ch)) {
            return false;
        }
        if silent {
            return true;
        }
        // `##  Title  ##` is the title without the marks at its end.
        max = self.skip_spaces_back(max, pos);
        let end = self.skip_chars_back(max, 0x23, pos);
        if end > pos && is_space(self.at(end - 1)) {
            max = end;
        }
        self.line = start_line + 1;
        let tag = HEADINGS[level - 1];
        let content = ascii_trim(self.slice(pos, max)).to_owned();
        self.push("heading_open", tag, 1).markup = "########"[..level].to_owned();
        let token = self.push("inline", "", 0);
        token.content = content;
        token.children = Some(Vec::new());
        self.push("heading_close", tag, -1).markup = "########"[..level].to_owned();
        true
    }

    /// `lheading`: a title with a line of `=` or `-` under it.
    fn lheading(&mut self, start_line: usize, end_line: usize) -> bool {
        if self.s_count[start_line] - self.blk_indent >= 4 {
            return false;
        }
        let old_parent_type = self.parent_type;
        // The rules that end a paragraph ask whether they are inside one.
        self.parent_type = Parent::Paragraph;
        let mut level = 0;
        let mut marker = 0;
        let mut next_line = start_line + 1;
        while next_line < end_line && !self.is_empty(next_line) {
            // A line indented as code goes on the paragraph.
            if self.s_count[next_line] - self.blk_indent > 3 {
                next_line += 1;
                continue;
            }
            if self.s_count[next_line] >= self.blk_indent {
                let mut pos = self.start(next_line);
                let max = self.e_marks[next_line];
                if pos < max {
                    marker = self.at(pos);
                    if marker == 0x2D || marker == 0x3D {
                        pos = self.skip_chars(pos, marker);
                        pos = self.skip_spaces(pos);
                        if pos >= max {
                            level = if marker == 0x3D { 1 } else { 2 };
                            break;
                        }
                    }
                }
            }
            // The line of a quote without its mark.
            if self.s_count[next_line] < 0 {
                next_line += 1;
                continue;
            }
            if self.terminates(&ENDS_PARAGRAPH, next_line, end_line) {
                break;
            }
            next_line += 1;
        }
        if level == 0 {
            // No line of marks: it is a paragraph, which the next rule reads.
            self.parent_type = old_parent_type;
            return false;
        }
        let content = ascii_trim(&self.get_lines(start_line, next_line, self.blk_indent, false)).to_owned();
        self.line = next_line + 1;
        let tag = HEADINGS[level - 1];
        self.push("heading_open", tag, 1).markup = marker_text(marker);
        let token = self.push("inline", "", 0);
        token.content = content;
        token.children = Some(Vec::new());
        self.push("heading_close", tag, -1).markup = marker_text(marker);
        self.parent_type = old_parent_type;
        true
    }

    /// `paragraph`: every line until an empty one or the start of another block.
    fn paragraph(&mut self, start_line: usize, end_line: usize) -> bool {
        let old_parent_type = self.parent_type;
        let mut next_line = start_line + 1;
        self.parent_type = Parent::Paragraph;
        while next_line < end_line && !self.is_empty(next_line) {
            // A line indented as code, or the line of a quote without its mark, goes on.
            if self.s_count[next_line] - self.blk_indent > 3 || self.s_count[next_line] < 0 {
                next_line += 1;
                continue;
            }
            if self.terminates(&ENDS_PARAGRAPH, next_line, end_line) {
                break;
            }
            next_line += 1;
        }
        let content = ascii_trim(&self.get_lines(start_line, next_line, self.blk_indent, false)).to_owned();
        self.line = next_line;
        self.push("paragraph_open", "p", 1);
        let token = self.push("inline", "", 0);
        token.content = content;
        token.children = Some(Vec::new());
        self.push("paragraph_close", "p", -1);
        self.parent_type = old_parent_type;
        true
    }

    /// `footnote_def` of markdown-it-footnote: `[^label]: text`, with the lines indented under it.
    fn footnote_def(&mut self, start_line: usize, end_line: usize, silent: bool) -> bool {
        let start = self.start(start_line);
        let max = self.e_marks[start_line];
        // `[^x]:` is five characters.
        if start + 4 > max {
            return false;
        }
        if self.at(start) != 0x5B || self.at(start + 1) != 0x5E {
            return false;
        }
        let mut pos = start + 2;
        while pos < max {
            if self.at(pos) == 0x20 {
                return false;
            }
            if self.at(pos) == 0x5D {
                break;
            }
            pos += 1;
        }
        // No note without a label.
        if pos == start + 2 {
            return false;
        }
        if pos + 1 >= max {
            return false;
        }
        pos += 1;
        if self.at(pos) != 0x3A {
            return false;
        }
        if silent {
            return true;
        }
        pos += 1;
        let label = self.src[start + 2..pos - 2].to_owned();
        let footnotes = self.env.footnotes.get_or_insert_with(Footnotes::default);
        footnotes.refs.get_or_insert_with(Default::default).insert(label.clone(), -1);
        let mut open = Token::new("footnote_reference_open", "", 1);
        open.meta = Meta::FootnoteLabel(label);
        open.level = self.level;
        self.level += 1;
        self.tokens.push(open);
        let old_b_mark = self.b_marks[start_line];
        let old_t_shift = self.t_shift[start_line];
        let old_s_count = self.s_count[start_line];
        let old_parent_type = self.parent_type;
        let pos_after_colon = pos;
        let initial = self.s_count[start_line] + int(pos) - int(self.start(start_line));
        let mut offset = initial;
        while pos < max {
            let ch = self.at(pos);
            if is_space(ch) {
                if ch == 0x09 {
                    offset += 4 - offset % 4;
                } else {
                    offset += 1;
                }
            } else {
                break;
            }
            pos += 1;
        }
        self.t_shift[start_line] = int(pos - pos_after_colon);
        self.s_count[start_line] = offset - initial;
        self.b_marks[start_line] = pos_after_colon;
        self.blk_indent += 4;
        self.parent_type = Parent::Footnote;
        if self.s_count[start_line] < self.blk_indent {
            self.s_count[start_line] += self.blk_indent;
        }
        self.tokenize(start_line, end_line);
        self.parent_type = old_parent_type;
        self.blk_indent -= 4;
        self.t_shift[start_line] = old_t_shift;
        self.s_count[start_line] = old_s_count;
        self.b_marks[start_line] = old_b_mark;
        let mut close = Token::new("footnote_reference_close", "", -1);
        self.level -= 1;
        close.level = self.level;
        self.tokens.push(close);
        true
    }

    /// `blockMath` of `@vscode/markdown-it-katex`: a formula between two `$$`, over one line
    /// or several.
    fn math_block(&mut self, start: usize, end: usize, silent: bool) -> bool {
        let src = self.src;
        let mut found = false;
        let mut pos = self.start(start);
        let mut max = self.e_marks[start];
        if pos + 2 > max {
            return false;
        }
        if self.slice(pos, pos + 2) != "$$" {
            return false;
        }
        pos += 2;
        let mut first_line = self.slice(pos, max);
        // `$$x$$` in one line is a block all the same.
        let ends: Vec<usize> = first_line.match_indices("$$").map(|(index, _)| index).collect();
        if ends.len() == 1 && ends[0] + 2 == first_line.len() {
            let trimmed = js::trim(first_line);
            first_line = &trimmed[..trimmed.len() - 2];
            found = true;
        } else if ends.len() > 1 {
            // Several `$$` in the first line: formulas in a line, which the inline rules read.
            return false;
        }
        if silent {
            return true;
        }
        let mut last_line: Option<&str> = None;
        let mut next = start;
        while !found {
            next += 1;
            if next >= end {
                break;
            }
            pos = self.start(next);
            max = self.e_marks[next];
            if pos < max && self.t_shift[next] < self.blk_indent {
                // A line that is not empty and is indented less ends the list that holds the block.
                break;
            }
            let line = js::trim(self.slice(pos, max));
            if line.ends_with("$$") {
                let last_pos = src[..max].rfind("$$").unwrap_or(0);
                last_line = Some(self.slice(pos, last_pos));
                found = true;
            } else if line.contains("$$") {
                // The plugin looks for `$$` in the page so far without the white space at its
                // ends, and uses the place it finds in the page as it is. The same is done
                // here: the place is counted in UTF-16 units of the trimmed text and then
                // read as a place of the page.
                let so_far = js::trim(&src[..max]);
                let found_at = so_far.find("$$").map_or(0, |at| js::len16(&so_far[..at]));
                let last_pos = js::byte_at(src, found_at);
                last_line = Some(self.slice(pos, last_pos));
                found = true;
            }
        }
        self.line = next + 1;
        let mut content = String::new();
        if !js::trim(first_line).is_empty() {
            content.push_str(first_line);
            content.push('\n');
        }
        content.push_str(&self.get_lines(start + 1, next, self.t_shift[start], true));
        if let Some(last_line) = last_line.filter(|line| !js::trim(line).is_empty()) {
            content.push_str(last_line);
        }
        let token = self.push("math_block", "math", 0);
        token.content = content;
        token.markup = "$$".to_owned();
        true
    }
}

/// The tags of the six levels of a heading.
const HEADINGS: [&str; 6] = ["h1", "h2", "h3", "h4", "h5", "h6"];

/// `String.fromCharCode` of a mark, which is always an ASCII character.
fn marker_text(marker: i32) -> String {
    u8::try_from(marker).map(|byte| char::from(byte).to_string()).unwrap_or_default()
}

/// Whether a byte goes on a character that started before it.
fn is_continuation(code: i32) -> bool {
    (0x80..0xC0).contains(&code)
}

/// How many UTF-16 units the character that a byte starts is: none for a byte that goes on a
/// character, two for the first byte of a character outside the first plane.
fn unit_weight(code: i32) -> usize {
    match code {
        0x80..0xC0 => 0,
        0xF0.. => 2,
        _ => 1,
    }
}

/// `/^:?-+:?$/`: a cell of the line under the header of a table.
fn is_align(cell: &str) -> bool {
    let cell = cell.strip_prefix(':').unwrap_or(cell);
    let cell = cell.strip_suffix(':').unwrap_or(cell);
    !cell.is_empty() && cell.bytes().all(|byte| byte == b'-')
}

/// `escapedSplit` and what follows it in `table.ts`: the cells of a row, where `\|` is a pipe
/// inside a cell, without the empty cell before the first pipe and after the last.
fn escaped_split(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut result = Vec::new();
    let mut is_escaped = false;
    let mut last_pos = 0;
    let mut current = String::new();
    for (pos, ch) in bytes.iter().enumerate() {
        if *ch == b'|' {
            if is_escaped {
                current.push_str(&text[last_pos..pos - 1]);
                last_pos = pos;
            } else {
                current.push_str(&text[last_pos..pos]);
                result.push(std::mem::take(&mut current));
                last_pos = pos + 1;
            }
        }
        is_escaped = *ch == b'\\';
    }
    current.push_str(&text[last_pos..]);
    result.push(current);
    if result.first().is_some_and(String::is_empty) {
        result.remove(0);
    }
    if result.last().is_some_and(String::is_empty) {
        result.pop();
    }
    result
}
