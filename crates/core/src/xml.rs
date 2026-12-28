//! Reads XML as `packages/core/src/extract.ts` reads it. The TypeScript uses `fast-xml-parser`
//! 5.12.1 with its validation, the order of the elements kept, and the entities of HTML. A
//! draw.io diagram or a BPMN process that one of the two accepts, the other accepts too, with
//! the same words, so this file follows `validator.js`, `OrderedObjParser.js` and the decoder
//! of `@nodable/entities` step by step instead of using an XML library with rules of its own.
//!
//! Places are counted in characters here. A message gives a column, which the JavaScript
//! counts in UTF-16 code units, so the column is counted so too.

use std::sync::LazyLock;

use crate::js::{Pattern, is_space, trim, trim_start};

/// A piece of an element: text or another element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Node {
    /// Text, already without the white space around it and with its entities read.
    Text(String),
    /// An element, or a processing instruction, whose name starts with `?`.
    Element(Element),
}

/// An element with what it holds, in the order of the file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Element {
    /// The name as the file writes it, with its prefix.
    pub name: String,
    /// The attributes. A name appears once.
    pub attributes: Vec<(String, String)>,
    /// What is inside.
    pub children: Vec<Node>,
}

impl Element {
    /// The value of an attribute, or the empty text.
    pub(crate) fn attribute(&self, name: &str) -> &str {
        self.attributes.iter().find(|(one, _)| one == name).map_or("", |(_, value)| value.as_str())
    }

    /// The text that is directly inside the element.
    pub(crate) fn text(&self) -> String {
        self.children.iter().map(|child| if let Node::Text(text) = child { text.as_str() } else { "" }).collect()
    }
}

/// Reads a document, or says why it is not XML, in the words of `fast-xml-parser`.
pub(crate) fn parse(content: &str) -> Result<Vec<Node>, String> {
    let characters: Vec<char> = content.chars().collect();
    validate(&characters)?;
    Reader::new(content).read()
}

/// Reads the XML and HTML entities of an attribute or a piece of text.
pub(crate) fn decode(text: &str) -> String {
    Reader::new("").decode(text)
}

// The validation, after `validator.js`

fn at(text: &[char], place: usize) -> Option<char> {
    text.get(place).copied()
}

fn is_white(character: Option<char>) -> bool {
    matches!(character, Some(' ' | '\t' | '\n' | '\r'))
}

/// The line and the column of a place, as the message of an error gives them. A line ends at
/// `\n`, and the column counts the code units of UTF-16 since the last one.
fn position(text: &[char], place: usize) -> (usize, usize) {
    let before = &text[..place.min(text.len())];
    let line = before.iter().filter(|character| **character == '\n').count() + 1;
    let start = before.iter().rposition(|character| *character == '\n').map_or(0, |found| found + 1);
    let column = before[start..].iter().map(|character| character.len_utf16()).sum::<usize>() + 1;
    (line, column)
}

fn fail(message: &str, (line, column): (usize, usize)) -> String {
    format!("{message}:{line}:{column}")
}

fn is_name_start(character: char) -> bool {
    matches!(character,
        ':' | 'A'..='Z' | 'a'..='z' | '_'
        | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}' | '\u{370}'..='\u{37D}'
        | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}' | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}'
        | '\u{3001}'..='\u{D7FF}' | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}')
}

fn is_name(name: &[char]) -> bool {
    let Some((first, rest)) = name.split_first() else { return false };
    is_name_start(*first)
        && rest.iter().all(|character| {
            is_name_start(*character)
                || matches!(character, '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
        })
}

fn text_of(characters: &[char]) -> String {
    characters.iter().collect()
}

/// Skips a processing instruction. Gives the place of its end, or the error.
fn read_instruction(text: &[char], mut place: usize) -> Result<usize, String> {
    let start = place;
    while place < text.len() {
        if text[place] == '?' || text[place] == ' ' {
            if place > 5 && text[start..place] == ['x', 'm', 'l'] {
                return Err(fail("XML declaration allowed only at the start of the document.", position(text, place)));
            }
            if text[place] == '?' && at(text, place + 1) == Some('>') {
                place += 1;
                break;
            }
        }
        place += 1;
    }
    Ok(place)
}

fn follows(text: &[char], place: usize, word: &str) -> bool {
    word.chars().enumerate().all(|(index, character)| at(text, place + index) == Some(character))
}

/// Skips a comment, a DOCTYPE or a CDATA section, from its `!`.
fn read_comment_or_data(text: &[char], mut place: usize) -> usize {
    let length = text.len();
    if length > place + 5 && follows(text, place + 1, "--") {
        place += 3;
        while place < length {
            if follows(text, place, "-->") {
                place += 2;
                break;
            }
            place += 1;
        }
    } else if length > place + 8 && follows(text, place + 1, "DOCTYPE") {
        let mut open = 1;
        place += 8;
        while place < length {
            if text[place] == '<' {
                open += 1;
            } else if text[place] == '>' {
                open -= 1;
                if open == 0 {
                    break;
                }
            }
            place += 1;
        }
    } else if length > place + 9 && follows(text, place + 1, "[CDATA[") {
        place += 8;
        while place < length {
            if follows(text, place, "]]>") {
                place += 2;
                break;
            }
            place += 1;
        }
    }
    place
}

struct AttributeText {
    value: Vec<char>,
    index: usize,
    closed: bool,
}

/// Reads up to the `>` that ends a tag and is not inside a quoted value.
fn read_attribute_text(text: &[char], mut place: usize) -> Option<AttributeText> {
    let mut value = Vec::new();
    let mut quote: Option<char> = None;
    let mut closed = false;
    while place < text.len() {
        let character = text[place];
        if character == '"' || character == '\'' {
            match quote {
                None => quote = Some(character),
                Some(open) if open == character => quote = None,
                Some(_) => {}
            }
        } else if character == '>' && quote.is_none() {
            closed = true;
            break;
        }
        value.push(character);
        place += 1;
    }
    if quote.is_some() {
        return None;
    }
    Some(AttributeText { value, index: place, closed })
}

struct Token {
    start: usize,
    leading: usize,
    name: Vec<char>,
    equals: bool,
    quoted: bool,
}

fn scan_attributes(text: &[char]) -> Vec<Token> {
    let mut tokens = Vec::new();
    let length = text.len();
    let mut place = 0;
    while place < length {
        let start = place;
        while place < length && is_white(at(text, place)) {
            place += 1;
        }
        if place >= length {
            break;
        }
        if text[place] == '=' {
            place += 1;
            continue;
        }
        let leading = place - start;
        let name_start = place;
        while place < length && !is_white(at(text, place)) && text[place] != '=' {
            place += 1;
        }
        let name = text[name_start..place].to_vec();
        let mut equals = false;
        let mut ahead = place;
        while ahead < length && is_white(at(text, ahead)) {
            ahead += 1;
        }
        if ahead < length && text[ahead] == '=' {
            equals = true;
            place = ahead + 1;
        }
        let mut quoted = false;
        let mut ahead = place;
        while ahead < length && is_white(at(text, ahead)) {
            ahead += 1;
        }
        if ahead < length && (text[ahead] == '"' || text[ahead] == '\'') {
            let quote = text[ahead];
            if let Some(close) = text[ahead + 1..].iter().position(|character| *character == quote) {
                quoted = true;
                place = ahead + 1 + close + 1;
            }
        }
        tokens.push(Token { start, leading, name, equals, quoted });
    }
    tokens
}

/// Checks the attributes of a tag. An error is its message and its place in the text.
fn validate_attributes(text: &[char]) -> Result<(), (String, usize)> {
    let mut names: Vec<Vec<char>> = Vec::new();
    for token in scan_attributes(text) {
        let place = token.start + token.leading;
        let name = text_of(&token.name);
        if token.leading == 0 {
            return Err((format!("Attribute '{name}' has no space in starting."), place));
        } else if token.equals && !token.quoted {
            return Err((format!("Attribute '{name}' is without value."), place));
        } else if !token.equals {
            return Err((format!("boolean attribute '{name}' is not allowed."), place));
        }
        if !is_name(&token.name) {
            return Err((format!("Attribute '{name}' is an invalid name."), place));
        }
        if names.contains(&token.name) {
            return Err((format!("Attribute '{name}' is repeated."), place));
        }
        names.push(token.name);
    }
    Ok(())
}

/// The place of the `;` that ends a reference that starts at `&`, or nothing when it is not
/// a reference.
fn validate_ampersand(text: &[char], mut place: usize) -> Option<usize> {
    place += 1;
    if at(text, place) == Some(';') {
        return None;
    }
    if at(text, place) == Some('#') {
        place += 1;
        let mut hex = false;
        if at(text, place) == Some('x') {
            place += 1;
            hex = true;
        }
        while place < text.len() {
            let character = text[place];
            if character == ';' {
                return Some(place);
            }
            if !(character.is_ascii_digit() || hex && character.is_ascii_hexdigit()) {
                break;
            }
            place += 1;
        }
        return None;
    }
    let mut count = 0;
    while place < text.len() {
        let character = text[place];
        if (character.is_ascii_alphanumeric() || character == '_') && count < 20 {
            place += 1;
            count += 1;
            continue;
        }
        if character == ';' {
            break;
        }
        return None;
    }
    Some(place)
}

fn validate(all: &[char]) -> Result<(), String> {
    let text = if all.first() == Some(&'\u{FEFF}') { &all[1..] } else { all };
    let length = text.len();
    let mut tags: Vec<(Vec<char>, usize)> = Vec::new();
    let mut tag_found = false;
    let mut reached_root = false;
    let mut place = 0;
    while place < length {
        if text[place] == '<' && at(text, place + 1) == Some('?') {
            place = read_instruction(text, place + 2)?;
        } else if text[place] == '<' {
            let tag_start = place;
            place += 1;
            if at(text, place) == Some('!') {
                place = read_comment_or_data(text, place);
                place += 1;
                continue;
            }
            let mut closing = false;
            if at(text, place) == Some('/') {
                closing = true;
                place += 1;
            }
            let name_start = place;
            while place < length && !matches!(text[place], '>' | ' ' | '\t' | '\n' | '\r') {
                place += 1;
            }
            let mut name: Vec<char> = text[name_start..place].to_vec();
            // `trim` of JavaScript, which takes more kinds of space than the four above.
            while name.first().is_some_and(|character| is_space(*character)) {
                name.remove(0);
            }
            while name.last().is_some_and(|character| is_space(*character)) {
                name.pop();
            }
            if name.last() == Some(&'/') {
                name.pop();
                place -= 1;
            }
            if !is_name(&name) {
                let message = if name.iter().all(|character| is_space(*character)) {
                    "Invalid space after '<'.".to_owned()
                } else {
                    format!("Tag '{}' is an invalid name.", text_of(&name))
                };
                return Err(fail(&message, position(text, place)));
            }
            let name_text = text_of(&name);
            let Some(read) = read_attribute_text(text, place) else {
                return Err(fail(&format!("Attributes for '{name_text}' have open quote."), position(text, place)));
            };
            let mut attributes = read.value;
            place = read.index;
            if attributes.last() == Some(&'/') {
                let start = place - attributes.len();
                attributes.pop();
                match validate_attributes(&attributes) {
                    Ok(()) => tag_found = true,
                    Err((message, within)) => return Err(fail(&message, position(text, start + within))),
                }
            } else if closing {
                if !read.closed {
                    return Err(fail(&format!("Closing tag '{name_text}' doesn't have proper closing."), position(text, place)));
                } else if !attributes.iter().all(|character| is_space(*character)) {
                    return Err(fail(
                        &format!("Closing tag '{name_text}' can't have attributes or invalid starting."),
                        position(text, tag_start),
                    ));
                }
                let Some((open, open_start)) = tags.pop() else {
                    return Err(fail(&format!("Closing tag '{name_text}' has not been opened."), position(text, tag_start)));
                };
                if open != name {
                    let (line, column) = position(text, open_start);
                    return Err(fail(
                        &format!(
                            "Expected closing tag '{}' (opened in line {line}, col {column}) instead of closing tag '{name_text}'.",
                            text_of(&open)
                        ),
                        position(text, tag_start),
                    ));
                }
                if tags.is_empty() {
                    reached_root = true;
                }
            } else {
                if let Err((message, within)) = validate_attributes(&attributes) {
                    return Err(fail(&message, position(text, place - attributes.len() + within)));
                }
                if reached_root {
                    return Err(fail("Multiple possible root nodes found.", position(text, place)));
                }
                tags.push((name, tag_start));
                tag_found = true;
            }
            // The text after the tag, which may hold comments and CDATA.
            place += 1;
            while place < length {
                if text[place] == '<' {
                    if at(text, place + 1) == Some('!') {
                        place = read_comment_or_data(text, place + 1);
                    } else if at(text, place + 1) == Some('?') {
                        place = read_instruction(text, place + 1)?;
                    } else {
                        break;
                    }
                } else if text[place] == '&' {
                    let Some(after) = validate_ampersand(text, place) else {
                        return Err(fail("char '&' is not expected.", position(text, place)));
                    };
                    place = after;
                } else if reached_root && !is_white(at(text, place)) {
                    return Err(fail("Extra text at the end", position(text, place)));
                }
                place += 1;
            }
            if at(text, place) == Some('<') {
                place -= 1;
            }
        } else if !is_white(at(text, place)) {
            return Err(fail(&format!("char '{}' is not expected.", text[place]), position(text, place)));
        }
        place += 1;
    }
    if !tag_found {
        return Err("Start tag expected.:1:undefined".to_owned());
    }
    match tags.as_slice() {
        [] => Ok(()),
        [(name, start)] => Err(fail(&format!("Unclosed tag '{}'.", text_of(name)), position(text, *start))),
        many => {
            let names: Vec<String> = many.iter().map(|(name, _)| format!("    \"{}\"", text_of(name))).collect();
            Err(format!("Invalid '[{}]' found.:1:1", names.join(",")))
        }
    }
}

// The reading, after `OrderedObjParser.js`

static ATTRIBUTES: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r#"([^\s=]+)\s*(=\s*(?:"([^"]*)"|'([^']*)'))?"#, "gm"));

const MAX_NESTED: usize = 100;

/// Names that the JavaScript refuses, since they would change what an object is.
const CRITICAL: [&str; 3] = ["__proto__", "constructor", "prototype"];
/// Names that the JavaScript writes with `__` before them.
const DANGEROUS: [&str; 7] =
    ["hasOwnProperty", "toString", "valueOf", "__defineGetter__", "__defineSetter__", "__lookupGetter__", "__lookupSetter__"];

fn sanitize(name: &str) -> Result<String, String> {
    if CRITICAL.contains(&name) {
        return Err(format!("[SECURITY] Invalid name: \"{name}\" is a reserved JavaScript keyword that could cause prototype pollution"));
    }
    Ok(if DANGEROUS.contains(&name) { format!("__{name}") } else { name.to_owned() })
}

struct Reader {
    text: Vec<char>,
    stack: Vec<Element>,
    current: Element,
    /// Whether the document says that it is XML 1.1, which allows more characters by number.
    later_version: bool,
}

struct TagText {
    name: String,
    expression: String,
    close: usize,
}

impl Reader {
    fn new(content: &str) -> Self {
        let mut text: Vec<char> = Vec::with_capacity(content.len());
        let mut characters = content.chars().peekable();
        while let Some(character) = characters.next() {
            if character == '\r' {
                if characters.peek() == Some(&'\n') {
                    characters.next();
                }
                text.push('\n');
            } else {
                text.push(character);
            }
        }
        Self { text, stack: Vec::new(), current: Element { name: "!xml".to_owned(), ..Element::default() }, later_version: false }
    }

    fn find(&self, word: &str, from: usize) -> Option<usize> {
        let word: Vec<char> = word.chars().collect();
        let from = from.min(self.text.len());
        self.text[from..].windows(word.len()).position(|window| window == word.as_slice()).map(|found| from + found)
    }

    /// `substring` of JavaScript: the ends are kept inside the text and put in order.
    fn slice(&self, start: usize, end: usize) -> String {
        let length = self.text.len();
        let (start, end) = (start.min(length), end.min(length));
        let (start, end) = if start <= end { (start, end) } else { (end, start) };
        self.text[start..end].iter().collect()
    }

    /// The place of the last character of `word`, the first time it appears from `from`.
    fn closing(&self, word: &str, from: usize, problem: &str) -> Result<usize, String> {
        self.find(word, from).map(|found| found + word.chars().count() - 1).ok_or_else(|| problem.to_owned())
    }

    /// What is between `<` and the end of the tag, with each tab outside a value as a space.
    fn tag_text(&self, start: usize, end: &str) -> Option<TagText> {
        let end: Vec<char> = end.chars().collect();
        let mut data = String::new();
        let mut segment = start + 1;
        let mut index = start + 1;
        let mut close = None;
        while index < self.text.len() {
            let character = self.text[index];
            if character == '"' || character == '\'' {
                index = index + 1 + self.text[(index + 1).min(self.text.len())..].iter().position(|one| *one == character)?;
            } else if character == end[0] {
                if end.len() == 1 || at(&self.text, index + 1) == Some(end[1]) {
                    data.push_str(&self.slice(segment, index));
                    close = Some(index);
                    break;
                }
            } else if character == '\t' {
                data.push_str(&self.slice(segment, index));
                data.push(' ');
                segment = index + 1;
            }
            index += 1;
        }
        let close = close?;
        let (name, expression) = match data.char_indices().find(|(_, character)| is_space(*character)) {
            Some((separator, character)) => {
                (data[..separator].to_owned(), trim_start(&data[separator + character.len_utf8()..]).to_owned())
            }
            None => (data.clone(), data),
        };
        Some(TagText { name, expression, close })
    }

    fn attributes(&self, expression: &str) -> Result<Vec<(String, String)>, String> {
        let mut attributes: Vec<(String, String)> = Vec::new();
        for found in ATTRIBUTES.all(expression) {
            let Some(value) = found.get(3).or_else(|| found.get(4)) else { continue };
            let value = self.decode(trim(value));
            let name = sanitize(found.group(1))?;
            match attributes.iter_mut().find(|(one, _)| *one == name) {
                Some(same) => same.1 = value,
                None => attributes.push((name, value)),
            }
        }
        Ok(attributes)
    }

    /// Keeps the text that was read as a child of the element that is open.
    fn save_text(&mut self, text: &mut String) {
        let said = trim(text);
        if !said.is_empty() {
            let said = self.decode(said);
            if !said.is_empty() {
                self.current.children.push(Node::Text(said));
            }
        }
        text.clear();
    }

    fn read(mut self) -> Result<Vec<Node>, String> {
        let mut text = String::new();
        let length = self.text.len();
        let mut place = 0;
        while place < length {
            let character = self.text[place];
            if character != '<' {
                text.push(character);
                place += 1;
                continue;
            }
            let next = at(&self.text, place + 1);
            if next == Some('/') {
                let close = self.closing(">", place, "Closing Tag is not closed.")?;
                sanitize(trim(&self.slice(place + 2, close)))?;
                self.save_text(&mut text);
                if let Some(mut parent) = self.stack.pop() {
                    let closed = std::mem::take(&mut self.current);
                    parent.children.push(Node::Element(closed));
                    self.current = parent;
                }
                place = close;
            } else if next == Some('?') {
                let Some(tag) = self.tag_text(place, "?>") else { return Err("Pi Tag is not closed.".to_owned()) };
                self.save_text(&mut text);
                let attributes = self.attributes(&tag.expression)?;
                if !attributes.is_empty() {
                    let version = attributes.iter().find(|(name, _)| name == "version").map_or("", |(_, value)| value.as_str());
                    self.later_version = trim(version).parse::<f64>().is_ok_and(|version| (version - 1.1).abs() < f64::EPSILON);
                }
                let attributes = if tag.name == tag.expression { Vec::new() } else { attributes };
                self.current.children.push(Node::Element(Element {
                    name: tag.name,
                    attributes,
                    children: vec![Node::Text(String::new())],
                }));
                place = tag.close + 1;
            } else if next == Some('!') && at(&self.text, place + 2) == Some('-') && at(&self.text, place + 3) == Some('-') {
                place = self.closing("-->", place + 4, "Comment is not closed.")?;
            } else if next == Some('!') && at(&self.text, place + 2) == Some('D') {
                // The caller refuses a DOCTYPE before it reads, so this is something else.
                return Err("Invalid Tag instead of DOCTYPE".to_owned());
            } else if next == Some('!') && at(&self.text, place + 2) == Some('[') {
                let close = self.closing("]]>", place, "CDATA is not closed.")? - 2;
                let data = self.slice(place + 9, close);
                self.save_text(&mut text);
                self.current.children.push(Node::Text(data));
                place = close + 2;
            } else {
                let Some(tag) = self.tag_text(place, ">") else {
                    let units = |characters: &[char]| characters.iter().map(|character| character.len_utf16()).sum::<usize>();
                    let context = self.slice(
                        self.place_of_unit(units(&self.text[..place]).saturating_sub(50)),
                        self.place_of_unit(units(&self.text[..place]) + 50),
                    );
                    return Err(format!(
                        "readTagExp returned undefined at position {}. Context: \"{context}\"",
                        units(&self.text[..place])
                    ));
                };
                let mut name = sanitize(&tag.name)?;
                let mut expression = tag.expression;
                if name == "#text" {
                    return Err(format!("Invalid tag name: {name}"));
                }
                if !text.is_empty() && self.current.name != "!xml" {
                    self.save_text(&mut text);
                }
                let mut alone = false;
                let mut has_attributes = true;
                if expression.ends_with('/') {
                    alone = true;
                    if name.ends_with('/') {
                        name.pop();
                        expression = name.clone();
                    } else {
                        expression.pop();
                    }
                    has_attributes = name != expression;
                }
                let attributes = if name != expression && has_attributes { self.attributes(&expression)? } else { Vec::new() };
                if alone {
                    let name = sanitize(&name)?;
                    self.current.children.push(Node::Element(Element { name, attributes, children: Vec::new() }));
                } else {
                    if self.stack.len() > MAX_NESTED {
                        return Err("Maximum nested tags exceeded".to_owned());
                    }
                    let parent = std::mem::replace(&mut self.current, Element { name, attributes, children: Vec::new() });
                    self.stack.push(parent);
                }
                text.clear();
                place = tag.close;
            }
            place += 1;
        }
        // An element that never closes is still inside its parent.
        while let Some(mut parent) = self.stack.pop() {
            let open = std::mem::take(&mut self.current);
            parent.children.push(Node::Element(open));
            self.current = parent;
        }
        Ok(self.current.children)
    }

    /// The place of the character at a UTF-16 code unit.
    fn place_of_unit(&self, unit: usize) -> usize {
        let mut units = 0;
        for (place, character) in self.text.iter().enumerate() {
            if units >= unit {
                return place;
            }
            units += character.len_utf16();
        }
        self.text.len()
    }

    /// Reads the references of a text: `&amp;`, `&#10;`, `&nbsp;` and the like. A reference
    /// that names nothing stays as it is.
    fn decode(&self, text: &str) -> String {
        if !text.contains('&') {
            return text.to_owned();
        }
        let characters: Vec<char> = text.chars().collect();
        let length = characters.len();
        let mut out = String::with_capacity(text.len());
        let mut place = 0;
        while place < length {
            if characters[place] != '&' {
                out.push(characters[place]);
                place += 1;
                continue;
            }
            // The `;` is looked for within 32 code units of UTF-16.
            let mut end = place + 1;
            let mut distance = 1;
            while end < length && characters[end] != ';' && distance <= 32 {
                distance += characters[end].len_utf16();
                end += 1;
            }
            let token: String = if end < length && characters[end] == ';' && distance <= 33 {
                characters[place + 1..end].iter().collect()
            } else {
                String::new()
            };
            let replacement = if token.is_empty() {
                None
            } else if let Some(number) = token.strip_prefix('#') {
                self.by_number(number)
            } else {
                entity(&token).map(str::to_owned)
            };
            match replacement {
                Some(replacement) => {
                    out.push_str(&replacement);
                    place = end + 1;
                }
                None => {
                    out.push('&');
                    place += 1;
                }
            }
        }
        out
    }

    /// The character of a reference by number, the empty text for a character that XML does
    /// not allow, or nothing when the number is not one.
    fn by_number(&self, number: &str) -> Option<String> {
        let (digits, radix) = match number.strip_prefix(['x', 'X']) {
            Some(hex) => (hex, 16),
            None => (number, 10),
        };
        let point = parse_int(digits, radix)?;
        if !(0.0..=1_114_111.0).contains(&point) {
            return None;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let point = point as u32;
        let control = (0x01..=0x1F).contains(&point) && !matches!(point, 0x09 | 0x0A | 0x0D);
        if point == 0 || (0xD800..=0xDFFF).contains(&point) || control && !self.later_version {
            return Some(String::new());
        }
        char::from_u32(point).map(String::from)
    }
}

/// `parseInt` of JavaScript: the digits at the start of a text, after any space and a sign.
fn parse_int(text: &str, radix: u32) -> Option<f64> {
    let text = trim_start(text);
    let (negative, text) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let text = if radix == 16 { text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")).unwrap_or(text) } else { text };
    let mut value = 0.0_f64;
    let mut any = false;
    for character in text.chars() {
        let Some(digit) = character.to_digit(radix) else { break };
        value = value * f64::from(radix) + f64::from(digit);
        any = true;
    }
    any.then_some(if negative { -value } else { value })
}

/// The entities by name: those of XML, the common ones of HTML and the currencies, as the
/// option `htmlEntities` of `fast-xml-parser` gives them.
fn entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "apos" => "'",
        "gt" => ">",
        "lt" => "<",
        "quot" => "\"",
        "nbsp" => "\u{a0}",
        "copy" => "\u{a9}",
        "reg" => "\u{ae}",
        "trade" => "\u{2122}",
        "mdash" => "\u{2014}",
        "ndash" => "\u{2013}",
        "hellip" => "\u{2026}",
        "laquo" => "\u{ab}",
        "raquo" => "\u{bb}",
        "lsquo" => "\u{2018}",
        "rsquo" => "\u{2019}",
        "ldquo" => "\u{201c}",
        "rdquo" => "\u{201d}",
        "bull" => "\u{2022}",
        "para" => "\u{b6}",
        "sect" => "\u{a7}",
        "deg" => "\u{b0}",
        "frac12" => "\u{bd}",
        "frac14" => "\u{bc}",
        "frac34" => "\u{be}",
        "cent" => "\u{a2}",
        "pound" => "\u{a3}",
        "curren" => "\u{a4}",
        "yen" | "yuan" => "\u{a5}",
        "euro" => "\u{20ac}",
        "dollar" => "$",
        "fnof" => "\u{192}",
        "inr" => "\u{20b9}",
        "af" => "\u{60b}",
        "birr" => "\u{1265}\u{122d}",
        "peso" => "\u{20b1}",
        "rub" => "\u{20bd}",
        "won" => "\u{20a9}",
        "cedil" => "\u{b8}",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(nodes: &[Node]) -> Vec<String> {
        nodes.iter().filter_map(|node| if let Node::Element(element) = node { Some(element.name.clone()) } else { None }).collect()
    }

    #[test]
    fn reads_elements_attributes_and_text() {
        let nodes =
            parse("<?xml version=\"1.0\"?>\n<a b=\"1 &amp; 2\" c='&#65;&nbsp;&unknown;'> one <b/> two <![CDATA[ <raw&amp;> ]]></a>")
                .unwrap();
        assert_eq!(names(&nodes), ["?xml", "a"]);
        let Node::Element(a) = &nodes[1] else { panic!("not an element") };
        assert_eq!(a.attribute("b"), "1 & 2");
        assert_eq!(a.attribute("c"), "A\u{a0}&unknown;");
        assert_eq!(a.text(), "onetwo <raw&amp;> ");
    }

    #[test]
    fn says_what_is_wrong_as_the_node_server_does() {
        assert_eq!(parse("<a><b></a>").unwrap_err(), "Expected closing tag 'b' (opened in line 1, col 4) instead of closing tag 'a'.:1:7");
        assert_eq!(parse("text").unwrap_err(), "char 't' is not expected.:1:1");
        assert_eq!(parse("").unwrap_err(), "Start tag expected.:1:undefined");
        assert_eq!(parse("<a>").unwrap_err(), "Unclosed tag 'a'.:1:1");
        assert_eq!(parse("<a x=1></a>").unwrap_err(), "Attribute 'x' is without value.:1:4");
        assert_eq!(parse("<a></a><b></b>").unwrap_err(), "Multiple possible root nodes found.:1:10");
        assert_eq!(parse("<a>&;</a>").unwrap_err(), "char '&' is not expected.:1:4");
        assert!(parse("<constructor></constructor>").unwrap_err().starts_with("[SECURITY] Invalid name"));
    }

    #[test]
    fn takes_out_what_xml_does_not_allow_by_number() {
        let nodes = parse("<a b=\"x&#0;y&#x1;z&#xD800;&#x110000;&#10;\"/>").unwrap();
        let Node::Element(a) = &nodes[0] else { panic!("not an element") };
        assert_eq!(a.attribute("b"), "xyz&#x110000;\n");
    }
}
