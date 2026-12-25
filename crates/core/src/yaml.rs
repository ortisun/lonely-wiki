//! Reads the front matter of a page as `packages/core/src/extract.ts` reads it. The TypeScript
//! uses the `yaml` package 2.9.1 with its defaults, which are YAML 1.2 with the core schema,
//! and at most 20 uses of an alias. The `saphyr-parser` crate reads the syntax, and this file
//! gives each value the type that the `yaml` package gives it: what a plain scalar is, what a
//! key becomes, which keys are the same, and when the aliases are too many.

use std::collections::HashMap;
use std::sync::LazyLock;

use saphyr_parser::{Event, Parser, ScalarStyle, Tag};

use crate::js::{Pattern, number};

/// A value of the front matter of a page, as JavaScript holds it.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Nothing: `~`, `null`, or no value after a key.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number. Every number is a double, as in JavaScript.
    Number(f64),
    /// A text.
    Text(String),
    /// A list.
    List(Vec<Value>),
    /// A map, with its keys as texts, in the order in which JavaScript goes through them.
    Map(Vec<(String, Value)>),
}

impl Value {
    /// The value as JavaScript writes it in a text: `String(value)`.
    ///
    /// ```
    /// use lonely_wiki_core::Value;
    /// let list = Value::List(vec![Value::Number(1.0), Value::Null, Value::Text("a".into())]);
    /// assert_eq!(list.to_text(), "1,,a");
    /// assert_eq!(Value::Null.to_text(), "null");
    /// assert_eq!(Value::Map(Vec::new()).to_text(), "[object Object]");
    /// ```
    #[must_use]
    pub fn to_text(&self) -> String {
        match self {
            Self::Null => "null".to_owned(),
            Self::Bool(value) => value.to_string(),
            Self::Number(value) => number(*value),
            Self::Text(value) => value.clone(),
            Self::List(items) => items
                .iter()
                .map(|item| if matches!(item, Self::Null) { String::new() } else { item.to_text() })
                .collect::<Vec<_>>()
                .join(","),
            Self::Map(_) => "[object Object]".to_owned(),
        }
    }

    /// The value as JSON, as `JSON.stringify` writes it: a number that is not finite is `null`.
    ///
    /// ```
    /// use lonely_wiki_core::Value;
    /// let map = Value::Map(vec![("a".into(), Value::Number(1.0)), ("b".into(), Value::Number(f64::NAN))]);
    /// assert_eq!(map.to_json().to_string(), r#"{"a":1,"b":null}"#);
    /// ```
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            Self::Null => serde_json::Value::Null,
            Self::Bool(value) => serde_json::Value::Bool(*value),
            Self::Number(value) => {
                #[allow(clippy::cast_possible_truncation)]
                let whole = *value as i64;
                #[allow(clippy::cast_precision_loss)]
                if value.fract() == 0.0 && value.abs() < 9.0e15 && whole as f64 == *value {
                    serde_json::Value::from(whole)
                } else {
                    serde_json::Number::from_f64(*value).map_or(serde_json::Value::Null, serde_json::Value::Number)
                }
            }
            Self::Text(value) => serde_json::Value::String(value.clone()),
            Self::List(items) => serde_json::Value::Array(items.iter().map(Self::to_json).collect()),
            Self::Map(entries) => serde_json::Value::Object(entries.iter().map(|(key, value)| (key.clone(), value.to_json())).collect()),
        }
    }

    /// The value of a key of a map, or nothing when the value is not a map or has no such key.
    ///
    /// ```
    /// use lonely_wiki_core::Value;
    /// let map = Value::Map(vec![("title".into(), Value::Text("Fees".into()))]);
    /// assert_eq!(map.get("title"), Some(&Value::Text("Fees".into())));
    /// assert_eq!(map.get("tags"), None);
    /// ```
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Map(entries) => entries.iter().find(|(one, _)| one == key).map(|(_, value)| value),
            _ => None,
        }
    }
}

/// The most uses of one alias, as the TypeScript sets it.
const MAX_ALIASES: usize = 20;
/// The deepest list in a list. The JavaScript stops when its stack is full, which is deeper
/// than any front matter that a person writes.
const MAX_DEPTH: usize = 1000;

static NULL: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^(?:~|[Nn]ull|NULL)?$", ""));
static BOOL: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^(?:[Tt]rue|TRUE|[Ff]alse|FALSE)$", ""));
static OCTAL: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^0o[0-7]+$", ""));
static INTEGER: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^[-+]?[0-9]+$", ""));
static HEX: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^0x[0-9a-fA-F]+$", ""));
static NOT_FINITE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^(?:[-+]?\.(?:inf|Inf|INF)|\.nan|\.NaN|\.NAN)$", ""));
static EXPONENT: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^[-+]?(?:\.[0-9]+|[0-9]+(?:\.[0-9]*)?)[eE][-+]?[0-9]+$", ""));
static FLOAT: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^[-+]?(?:\.[0-9]+|[0-9]+\.[0-9]*)$", ""));

/// The types that a scalar may have, in the order in which the core schema tries them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Type {
    Null,
    Bool,
    Integer,
    Float,
}

fn digits(text: &str, radix: u32) -> f64 {
    text.chars().filter_map(|character| character.to_digit(radix)).fold(0.0, |value, digit| value * f64::from(radix) + f64::from(digit))
}

/// The value of a scalar when it has one of these types, or nothing when it is a text.
fn typed(text: &str, types: &[Type]) -> Option<Value> {
    let has = |one: Type| types.contains(&one);
    if has(Type::Null) && NULL.test(text) {
        Some(Value::Null)
    } else if has(Type::Bool) && BOOL.test(text) {
        Some(Value::Bool(text.starts_with(['t', 'T'])))
    } else if has(Type::Integer) && OCTAL.test(text) {
        Some(Value::Number(digits(&text[2..], 8)))
    } else if has(Type::Integer) && INTEGER.test(text) {
        Some(Value::Number(text.trim_start_matches('+').parse().unwrap_or(f64::NAN)))
    } else if has(Type::Integer) && HEX.test(text) {
        Some(Value::Number(digits(&text[2..], 16)))
    } else if has(Type::Float) && NOT_FINITE.test(text) {
        Some(Value::Number(if text.to_lowercase().ends_with("nan") {
            f64::NAN
        } else if text.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        }))
    } else if has(Type::Float) && (EXPONENT.test(text) || FLOAT.test(text)) {
        Some(Value::Number(text.trim_start_matches('+').parse().unwrap_or(f64::NAN)))
    } else {
        None
    }
}

fn scalar(text: &str, style: ScalarStyle, tag: Option<&Tag>) -> Value {
    let types: &[Type] = match tag {
        None if style == ScalarStyle::Plain => &[Type::Null, Type::Bool, Type::Integer, Type::Float],
        None => &[],
        Some(tag) if tag.handle == "tag:yaml.org,2002:" => match tag.suffix.as_str() {
            "null" => &[Type::Null],
            "bool" => &[Type::Bool],
            "int" => &[Type::Integer],
            "float" => &[Type::Float],
            _ => &[],
        },
        Some(_) => &[],
    };
    typed(text, types).unwrap_or_else(|| Value::Text(text.to_owned()))
}

enum Kind {
    Scalar(Value),
    List(Vec<usize>),
    Map(Vec<(usize, usize)>),
    Alias(usize),
}

struct Node {
    kind: Kind,
    /// The number of the anchor of the node, or 0 when it has none.
    anchor: usize,
}

/// What the aliases of one anchor cost, as the `yaml` package counts it.
struct Anchored {
    count: usize,
    alias_count: usize,
    value: Option<Value>,
}

struct Document<'input> {
    events: Parser<'input, saphyr_parser::StrInput<'input>>,
    nodes: Vec<Node>,
    /// The node of each anchor, by the number of the anchor.
    anchors: HashMap<usize, usize>,
    /// The cost of each node that has an anchor, by the number of the node.
    anchored: HashMap<usize, Anchored>,
}

/// Reads one document of YAML.
///
/// # Errors
///
/// What is wrong with the text. The words are not those of the TypeScript, whose library
/// writes its own.
pub(crate) fn parse(source: &str) -> Result<Value, String> {
    let mut document =
        Document { events: Parser::new_from_str(source), nodes: Vec::new(), anchors: HashMap::new(), anchored: HashMap::new() };
    let mut root = None;
    loop {
        match document.next()? {
            Event::StreamEnd => break,
            Event::DocumentStart(_) => {
                if root.is_some() {
                    return Err("Source contains multiple documents; please use YAML.parseAllDocuments()".to_owned());
                }
                let first = document.next()?;
                root = Some(document.compose(first, 0)?);
            }
            _ => {}
        }
    }
    root.map_or(Ok(Value::Null), |root| document.value(root, 0))
}

impl<'input> Document<'input> {
    fn next(&mut self) -> Result<Event<'input>, String> {
        match self.events.next() {
            Some(Ok((event, _))) => Ok(event),
            Some(Err(error)) => Err(error.info().to_owned()),
            None => Ok(Event::StreamEnd),
        }
    }

    fn add(&mut self, kind: Kind, anchor: usize) -> usize {
        self.nodes.push(Node { kind, anchor });
        let index = self.nodes.len() - 1;
        if anchor != 0 {
            self.anchors.insert(anchor, index);
        }
        index
    }

    fn compose(&mut self, event: Event<'input>, depth: usize) -> Result<usize, String> {
        if depth > MAX_DEPTH {
            return Err("Maximum call stack size exceeded".to_owned());
        }
        match event {
            Event::Scalar(text, style, anchor, tag) => Ok(self.add(Kind::Scalar(scalar(&text, style, tag.as_deref())), anchor)),
            Event::Alias(anchor) => Ok(self.add(Kind::Alias(anchor), 0)),
            Event::SequenceStart(anchor, _) => {
                let mut items = Vec::new();
                loop {
                    match self.next()? {
                        Event::SequenceEnd => break,
                        event => items.push(self.compose(event, depth + 1)?),
                    }
                }
                Ok(self.add(Kind::List(items), anchor))
            }
            Event::MappingStart(anchor, _) => {
                let mut pairs: Vec<(usize, usize)> = Vec::new();
                loop {
                    let key = match self.next()? {
                        Event::MappingEnd => break,
                        event => self.compose(event, depth + 1)?,
                    };
                    if let Kind::Scalar(new) = &self.nodes[key].kind {
                        let same = pairs.iter().any(|(other, _)| matches!(&self.nodes[*other].kind, Kind::Scalar(old) if old == new));
                        if same {
                            return Err("Map keys must be unique".to_owned());
                        }
                    }
                    let event = self.next()?;
                    let value = self.compose(event, depth + 1)?;
                    pairs.push((key, value));
                }
                Ok(self.add(Kind::Map(pairs), anchor))
            }
            _ => Err("The document ends where a value should be".to_owned()),
        }
    }

    /// What the aliases inside a node cost.
    fn alias_count(&self, node: usize) -> usize {
        match &self.nodes[node].kind {
            Kind::Alias(anchor) => self
                .anchors
                .get(anchor)
                .and_then(|source| self.anchored.get(source))
                .map_or(0, |anchored| anchored.count * anchored.alias_count),
            Kind::List(items) => items.iter().map(|item| self.alias_count(*item)).max().unwrap_or(0),
            Kind::Map(pairs) => pairs.iter().map(|(key, value)| self.alias_count(*key).max(self.alias_count(*value))).max().unwrap_or(0),
            Kind::Scalar(_) => 1,
        }
    }

    fn value(&mut self, node: usize, depth: usize) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return Err("Maximum call stack size exceeded".to_owned());
        }
        if let Kind::Alias(anchor) = self.nodes[node].kind {
            let Some(source) = self.anchors.get(&anchor).copied() else {
                return Err("Unresolved alias (the anchor must be set before the alias)".to_owned());
            };
            let Some(anchored) = self.anchored.get(&source) else {
                return Err("Unresolved alias (the anchor must be set before the alias)".to_owned());
            };
            let (count, mut alias_count) = (anchored.count + 1, anchored.alias_count);
            if alias_count == 0 {
                alias_count = self.alias_count(source);
            }
            let Some(anchored) = self.anchored.get_mut(&source) else { return Ok(Value::Null) };
            anchored.count = count;
            anchored.alias_count = alias_count;
            if count * alias_count > MAX_ALIASES {
                return Err("Excessive alias count indicates a resource exhaustion attack".to_owned());
            }
            // A list that holds itself has no value yet, and JSON could not write it.
            return Ok(anchored.value.clone().unwrap_or(Value::Null));
        }
        let anchor = self.nodes[node].anchor;
        if anchor != 0 {
            self.anchored.insert(node, Anchored { count: 1, alias_count: 0, value: None });
        }
        let value = match &self.nodes[node].kind {
            Kind::Scalar(value) => value.clone(),
            Kind::List(items) => {
                let items = items.clone();
                Value::List(items.into_iter().map(|item| self.value(item, depth + 1)).collect::<Result<_, _>>()?)
            }
            Kind::Map(pairs) => {
                let pairs = pairs.clone();
                let mut entries: Vec<(String, Value)> = Vec::new();
                for (key, value) in pairs {
                    let key = key_text(&self.value(key, depth + 1)?);
                    let value = self.value(value, depth + 1)?;
                    match entries.iter_mut().find(|(one, _)| *one == key) {
                        Some(same) => same.1 = value,
                        None => entries.push((key, value)),
                    }
                }
                Value::Map(in_order(entries))
            }
            Kind::Alias(_) => Value::Null,
        };
        if let Some(anchored) = self.anchored.get_mut(&node) {
            anchored.value = Some(value.clone());
        }
        Ok(value)
    }
}

/// A key as the name of a property of a JavaScript object.
fn key_text(key: &Value) -> String {
    match key {
        Value::Null => String::new(),
        Value::List(_) | Value::Map(_) => flow(key),
        other => other.to_text(),
    }
}

/// A list or a map on one line, for a key that is one. The `yaml` package writes it so.
fn flow(value: &Value) -> String {
    match value {
        Value::List(items) if items.is_empty() => "[]".to_owned(),
        Value::List(items) => format!("[ {} ]", items.iter().map(flow).collect::<Vec<_>>().join(", ")),
        Value::Map(entries) if entries.is_empty() => "{}".to_owned(),
        Value::Map(entries) => {
            format!("{{ {} }}", entries.iter().map(|(key, value)| format!("{key}: {}", flow(value))).collect::<Vec<_>>().join(", "))
        }
        other => other.to_text(),
    }
}

/// The keys in the order of JavaScript: those that are the index of a list first, from the
/// smallest, then the others as they were written.
fn in_order(entries: Vec<(String, Value)>) -> Vec<(String, Value)> {
    let index = |key: &str| -> Option<u32> {
        let whole = key == "0" || (!key.starts_with('0') && !key.is_empty() && key.bytes().all(|byte| byte.is_ascii_digit()));
        key.parse::<u32>().ok().filter(|index| whole && *index < u32::MAX)
    };
    let (mut numbered, named): (Vec<_>, Vec<_>) = entries.into_iter().partition(|(key, _)| index(key).is_some());
    numbered.sort_by_key(|(key, _)| index(key));
    numbered.extend(named);
    numbered
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(source: &str) -> String {
        parse(source).map_or_else(|error| format!("error: {error}"), |value| value.to_json().to_string())
    }

    #[test]
    fn gives_each_plain_scalar_the_type_of_the_core_schema() {
        assert_eq!(
            json("a: 1\nb: 0x1F\nc: 0o17\nd: 1.50\ne: true\nf: ~\ng: 'true'\nh: .inf\ni: +3\nj: 1e3\nk: yes"),
            r#"{"a":1,"b":31,"c":15,"d":1.5,"e":true,"f":null,"g":"true","h":null,"i":3,"j":1000,"k":"yes"}"#
        );
    }

    #[test]
    fn writes_the_keys_as_javascript_does() {
        assert_eq!(json("b: 1\n2: x\n1: y\n~: z\ntrue: w\n1.5: v"), r#"{"1":"y","2":"x","b":1,"":"z","true":"w","1.5":"v"}"#);
    }

    #[test]
    fn refuses_a_key_twice_and_two_documents() {
        assert_eq!(json("a: 1\na: 2"), "error: Map keys must be unique");
        assert_eq!(json("a: 1\n'1': 2\n1: 3"), r#"{"1":3,"a":1}"#);
        assert!(json("a: 1\n---\nb: 2").starts_with("error: "));
    }

    #[test]
    fn counts_the_aliases_as_the_yaml_package_does() {
        let aliases = |count: usize| format!("base: &b x\nlist: [{}]", vec!["*b"; count].join(", "));
        assert!(!json(&aliases(19)).starts_with("error"));
        assert_eq!(json(&aliases(20)), "error: Excessive alias count indicates a resource exhaustion attack");
        assert!(!json(&format!("a: &x []\nb: [{}]", vec!["*x"; 22].join(", "))).starts_with("error"));
    }

    #[test]
    fn reads_nothing_as_null() {
        assert_eq!(json(""), "null");
        assert_eq!(json("# only a comment"), "null");
    }
}
