//! One piece of a page between the text and the HTML, as `Token` of markdown-it 15.1.0 has it.
//! The parser writes a flat list of them, and the renderer reads the list.

/// What a rule keeps on a token for the renderer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum Meta {
    /// Nothing.
    #[default]
    None,
    /// A note: its number from zero, which of its references this is, and its label when it
    /// was written `[^label]`. A note written in the line has neither of the last two.
    Footnote { id: usize, sub_id: Option<usize>, label: Option<String> },
    /// The label of a note, on the token that opens its definition.
    FootnoteLabel(String),
    /// The box of a task, checked or not.
    Task { done: bool },
    /// A `[[link]]`: what it names, the heading after `#`, the words, and whether it embeds.
    Wikilink { target: String, heading: String, label: String, embed: bool },
    /// A block of code that is a diagram of the page: its kind, and which diagram of the page
    /// it is, counted from zero as `diagram_blocks` of the core counts them.
    Diagram { kind: lonely_wiki_core::Kind, block: usize },
}

/// One token. The fields have the names and the meaning of the JavaScript ones.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Token {
    /// The type, such as `paragraph_open`.
    pub kind: &'static str,
    /// The HTML tag, such as `p`.
    pub tag: &'static str,
    /// The attributes, in the order they were set. `None` is the `null` of the JavaScript.
    pub attrs: Option<Vec<(String, String)>>,
    /// 1 opens a tag, 0 closes itself, -1 closes a tag.
    pub nesting: i8,
    /// How deep the token is.
    pub level: i32,
    /// The tokens of an inline token or of an image. `None` is the `null` of the JavaScript.
    pub children: Option<Vec<Token>>,
    /// The text of the token.
    pub content: String,
    /// The marks that made it, such as `**`.
    pub markup: String,
    /// The words after the fence of a block of code, and `auto` for a link made from an address.
    pub info: String,
    /// What a rule keeps for the renderer.
    pub meta: Meta,
    /// Whether the token is of the level of blocks.
    pub block: bool,
    /// Whether the renderer skips it: the paragraph of an item of a tight list.
    pub hidden: bool,
    /// The line of the text where a block of code starts, counted from zero. The other tokens
    /// keep none: only a block of code is looked for in the text again.
    pub line: usize,
    /// What the interpreter drew for the token, a formula or a block of code, before the
    /// renderer runs. The renderer of JavaScript calls the library where this is read.
    pub drawn: Option<String>,
}

impl Token {
    /// `new Token(type, tag, nesting)`.
    pub(crate) fn new(kind: &'static str, tag: &'static str, nesting: i8) -> Self {
        Self { kind, tag, nesting, ..Self::default() }
    }

    /// `attrIndex`: where an attribute is, or nothing.
    pub(crate) fn attr_index(&self, name: &str) -> Option<usize> {
        self.attrs.as_ref()?.iter().position(|(key, _)| key == name)
    }

    /// `attrPush`.
    pub(crate) fn attr_push(&mut self, name: &str, value: String) {
        self.attrs.get_or_insert_with(Vec::new).push((name.to_owned(), value));
    }

    /// `attrSet`: replaces the value of an attribute, or adds it at the end.
    pub(crate) fn attr_set(&mut self, name: &str, value: String) {
        match (self.attr_index(name), self.attrs.as_mut()) {
            (Some(index), Some(attrs)) => attrs[index] = (name.to_owned(), value),
            _ => self.attr_push(name, value),
        }
    }

    /// `attrGet`.
    pub(crate) fn attr_get(&self, name: &str) -> Option<&str> {
        let index = self.attr_index(name)?;
        self.attrs.as_ref().map(|attrs| attrs[index].1.as_str())
    }

    /// `attrJoin`: adds a word to the value of an attribute, after a space.
    pub(crate) fn attr_join(&mut self, name: &str, value: &str) {
        match (self.attr_index(name), self.attrs.as_mut()) {
            (Some(index), Some(attrs)) => {
                attrs[index].1.push(' ');
                attrs[index].1.push_str(value);
            }
            _ => self.attr_push(name, value.to_owned()),
        }
    }
}
