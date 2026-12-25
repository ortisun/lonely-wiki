//! The part of zod 4 that the layer for agents uses, written once more: what a value must be,
//! what zod says when it is not, and the JSON Schema that zod writes for a client.
//!
//! The SDK of the protocol checks every message, and the arguments of every tool, with zod,
//! and what zod says goes to the client word for word: as the message of an error of JSON-RPC
//! (`JSON.stringify(issues, null, 2)`), or as the text of a tool that failed. A [`Schema`]
//! says the same things in the same order, and writes the same JSON Schema, so each tool is
//! described once and not once to check and once more to list.
//!
//! Only what the layer uses is here, and `tests/mcp.rs` compares it with what the Node server
//! answered (`tests/node/mcp.json`): the lists of tools, byte for byte, and what each wrong
//! request is told.

use lonely_wiki_core::js::number;
use serde_json::{Map, Value, json};

use super::json::{Js, SAFE, is_safe_integer, number_value};

/// What a value must be.
#[derive(Debug, Clone)]
pub(super) struct Schema {
    kind: Kind,
    /// Whether an object may leave the key out: `.optional()`.
    optional: bool,
    /// `.describe(...)`, for the JSON Schema.
    about: Option<About>,
}

#[derive(Debug, Clone)]
struct About {
    words: &'static str,
    /// Whether the words were given after `.optional()` or `.nullable()`: zod then writes them
    /// before the type, and after it otherwise.
    first: bool,
}

#[derive(Debug, Clone)]
enum Kind {
    /// `z.string()`, with `.max(n)` counted in characters.
    Text { most: Option<usize> },
    /// `z.number()`, with `.int()`, `.min(n)` and `.max(n)`.
    Number { whole: bool, least: Option<i32>, most: Option<i32> },
    /// `z.boolean()`.
    Bool,
    /// `z.unknown()`.
    Unknown,
    /// `z.custom(...)` of the SDK: an object, or a list, which JavaScript also calls one.
    AnObject,
    /// `z.literal(...)` of a text.
    Literal(&'static str),
    /// `z.enum([...])`.
    OneOf(&'static [&'static str]),
    /// `z.array(...)`, with `.min(n)` and `.max(n)`.
    List { of: Box<Schema>, least: Option<usize>, most: Option<usize> },
    /// `z.object({...})`, and what it does with a key that it does not name.
    Object { keys: Vec<(&'static str, Schema)>, rest: Rest },
    /// `z.record(z.string(), ...)`.
    Record(Box<Schema>),
    /// `z.union([...])`.
    Any(Vec<Schema>),
    /// `z.intersection(a, b)`.
    Both(Box<Schema>, Box<Schema>),
    /// `.nullable()`.
    Nullable(Box<Schema>),
}

/// What an object does with a key that it does not name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rest {
    /// Leaves it out: `z.object`.
    Dropped,
    /// Keeps it: `z.looseObject`.
    Kept,
    /// Refuses it: `.strict()`.
    Refused,
}

const fn of(kind: Kind) -> Schema {
    Schema { kind, optional: false, about: None }
}

/// `z.string()`.
pub(super) const fn text() -> Schema {
    of(Kind::Text { most: None })
}

/// `z.number()`.
pub(super) const fn any_number() -> Schema {
    of(Kind::Number { whole: false, least: None, most: None })
}

/// `z.number().int()`.
pub(super) const fn int() -> Schema {
    of(Kind::Number { whole: true, least: None, most: None })
}

/// `z.boolean()`.
pub(super) const fn boolean() -> Schema {
    of(Kind::Bool)
}

/// `z.unknown()`.
pub(super) const fn unknown() -> Schema {
    of(Kind::Unknown)
}

/// `AssertObjectSchema` of the SDK.
pub(super) const fn an_object() -> Schema {
    of(Kind::AnObject)
}

/// `z.literal(text)`.
pub(super) const fn literal(text: &'static str) -> Schema {
    of(Kind::Literal(text))
}

/// `z.enum(values)`.
pub(super) const fn one_of(values: &'static [&'static str]) -> Schema {
    of(Kind::OneOf(values))
}

/// `z.array(of)`.
pub(super) fn list(of_each: Schema) -> Schema {
    of(Kind::List { of: Box::new(of_each), least: None, most: None })
}

/// `z.object(keys)`: a key that it does not name is left out.
pub(super) fn object<const N: usize>(keys: [(&'static str, Schema); N]) -> Schema {
    of(Kind::Object { keys: keys.into(), rest: Rest::Dropped })
}

/// `z.record(z.string(), of)`.
pub(super) fn record(of_each: Schema) -> Schema {
    of(Kind::Record(Box::new(of_each)))
}

/// `z.union(options)`.
pub(super) fn any<const N: usize>(options: [Schema; N]) -> Schema {
    of(Kind::Any(options.into()))
}

/// `z.intersection(left, right)`.
pub(super) fn both(left: Schema, right: Schema) -> Schema {
    of(Kind::Both(Box::new(left), Box::new(right)))
}

impl Schema {
    /// `.optional()`.
    pub(super) fn optional(mut self) -> Self {
        self.optional = true;
        self
    }

    /// `.nullable()`.
    pub(super) fn nullable(self) -> Self {
        of(Kind::Nullable(Box::new(self)))
    }

    /// `.describe(words)`.
    pub(super) fn describe(mut self, words: &'static str) -> Self {
        self.about = Some(About { words, first: self.optional || matches!(self.kind, Kind::Nullable(_)) });
        self
    }

    /// `.min(n)` of a number or of a list.
    pub(super) fn min(mut self, n: u8) -> Self {
        match &mut self.kind {
            Kind::Number { least, .. } => *least = Some(i32::from(n)),
            Kind::List { least, .. } => *least = Some(usize::from(n)),
            _ => {}
        }
        self
    }

    /// `.max(n)` of a number, of a list or of a text.
    pub(super) fn max(mut self, n: u16) -> Self {
        match &mut self.kind {
            Kind::Number { most, .. } => *most = Some(i32::from(n)),
            Kind::List { most, .. } => *most = Some(usize::from(n)),
            Kind::Text { most } => *most = Some(usize::from(n)),
            _ => {}
        }
        self
    }

    /// `.loose()`: the object keeps a key that it does not name.
    pub(super) fn loose(self) -> Self {
        self.rest(Rest::Kept)
    }

    /// `.strict()`: the object refuses a key that it does not name.
    pub(super) fn strict(self) -> Self {
        self.rest(Rest::Refused)
    }

    fn rest(mut self, with: Rest) -> Self {
        if let Kind::Object { rest, .. } = &mut self.kind {
            *rest = with;
        }
        self
    }

    /// Whether zod takes the value: `safeParse(value).success`. `None` is `undefined`.
    pub(super) fn takes(&self, input: Option<&Js>) -> bool {
        self.issues(input).is_empty()
    }

    /// What zod says of a value, in its order. Nothing when the value is what the schema asks.
    /// `None` is `undefined`: a key that the object does not have.
    pub(super) fn issues(&self, input: Option<&Js>) -> Vec<Issue> {
        let mut found = Vec::new();
        self.check(input, &mut Vec::new(), &mut found);
        found
    }

    fn check(&self, input: Option<&Js>, path: &mut Vec<Step>, found: &mut Vec<Issue>) {
        if input.is_none() && self.optional {
            return;
        }
        let wrong = |expected: &str, found: &mut Vec<Issue>, path: &[Step]| {
            let received = input.map_or_else(|| "undefined".to_owned(), Js::named);
            found.push(Issue::new(
                vec![("expected", json!(expected)), ("code", json!("invalid_type"))],
                path,
                format!("Invalid input: expected {expected}, received {received}"),
            ));
        };
        match &self.kind {
            Kind::Text { most } => match input {
                Some(Js::Text(text)) => {
                    // zod counts characters, and only when the units of UTF-16 are too many.
                    if let Some(most) = most.filter(|most| text.len() > *most && text.chars().count() > *most) {
                        found.push(Issue::new(
                            vec![
                                ("origin", json!("string")),
                                ("code", json!("too_big")),
                                ("maximum", json!(most)),
                                ("inclusive", json!(true)),
                            ],
                            path,
                            format!("Too big: expected string to have <={most} characters"),
                        ));
                    }
                }
                _ => wrong("string", found, path),
            },
            Kind::Number { whole, least, most } => match input {
                Some(Js::Number(value)) if value.is_finite() => check_number(*value, *whole, *least, *most, path, found),
                Some(Js::Number(value)) => {
                    let received = Js::Number(*value).named();
                    let message = format!("Invalid input: expected number, received {received}");
                    found.push(Issue::new(
                        vec![("expected", json!("number")), ("code", json!("invalid_type")), ("received", json!(received))],
                        path,
                        message,
                    ));
                }
                _ => wrong("number", found, path),
            },
            Kind::Bool => {
                if !matches!(input, Some(Js::Bool(_))) {
                    wrong("boolean", found, path);
                }
            }
            Kind::Unknown => {}
            Kind::AnObject => {
                if !matches!(input, Some(Js::Object(_) | Js::List(_))) {
                    found.push(Issue::new(vec![("code", json!("custom"))], path, "Invalid input".to_owned()));
                }
            }
            Kind::Literal(value) => {
                if input.and_then(Js::text) != Some(*value) {
                    found.push(Issue::new(
                        vec![("code", json!("invalid_value")), ("values", json!([value]))],
                        path,
                        format!("Invalid input: expected \"{value}\""),
                    ));
                }
            }
            Kind::OneOf(values) => {
                if !input.and_then(Js::text).is_some_and(|text| values.contains(&text)) {
                    let listed = values.iter().map(|value| format!("\"{value}\"")).collect::<Vec<_>>().join("|");
                    found.push(Issue::new(
                        vec![("code", json!("invalid_value")), ("values", json!(values))],
                        path,
                        format!("Invalid option: expected one of {listed}"),
                    ));
                }
            }
            Kind::List { of, least, most } => match input {
                Some(Js::List(items)) => {
                    // A list that is too long fails before any of its items is read.
                    if let Some(most) = most.filter(|most| items.len() > *most) {
                        found.push(sized("too_big", "maximum", "Too big", "<=", most, path));
                        return;
                    }
                    for (place, item) in items.iter().enumerate() {
                        path.push(Step::Place(place));
                        of.check(Some(item), path, found);
                        path.pop();
                    }
                    if let Some(least) = least.filter(|least| items.len() < *least) {
                        found.push(sized("too_small", "minimum", "Too small", ">=", least, path));
                    }
                }
                _ => wrong("array", found, path),
            },
            Kind::Object { keys, rest } => {
                let Some(input @ Js::Object(entries)) = input else { return wrong("object", found, path) };
                for (key, schema) in keys {
                    path.push(Step::Key((*key).to_owned()));
                    let value = input.get(key);
                    let before = found.len();
                    schema.check(value, path, found);
                    // A key that must be there and is not, of a schema that takes anything.
                    if value.is_none() && !schema.optional && found.len() == before {
                        let message = "Invalid input: expected nonoptional, received undefined".to_owned();
                        found.push(Issue::new(vec![("code", json!("invalid_type")), ("expected", json!("nonoptional"))], path, message));
                    }
                    path.pop();
                }
                if *rest == Rest::Refused {
                    let more: Vec<&str> =
                        entries.iter().map(|(key, _)| key.as_str()).filter(|key| !keys.iter().any(|(name, _)| name == key)).collect();
                    if !more.is_empty() {
                        let listed = more.iter().map(|key| format!("\"{key}\"")).collect::<Vec<_>>().join(", ");
                        let message = format!("Unrecognized key{}: {listed}", if more.len() > 1 { "s" } else { "" });
                        found.push(Issue::new(vec![("code", json!("unrecognized_keys")), ("keys", json!(more))], path, message));
                    }
                }
            }
            Kind::Record(of) => {
                let Some(Js::Object(entries)) = input else { return wrong("record", found, path) };
                for (key, value) in entries {
                    if key == "__proto__" {
                        continue;
                    }
                    path.push(Step::Key(key.clone()));
                    of.check(Some(value), path, found);
                    path.pop();
                }
            }
            Kind::Any(options) => {
                // Only whether a union takes a value is asked here: the SDK reads what a union
                // says in no place that this layer reaches, so its words are not written.
                if !options.iter().any(|option| option.takes(input)) {
                    found.push(Issue::new(vec![("code", json!("invalid_union"))], path, "Invalid input".to_owned()));
                }
            }
            Kind::Both(left, right) => {
                left.check(input, path, found);
                right.check(input, path, found);
            }
            Kind::Nullable(inner) => {
                if !matches!(input, Some(Js::Null)) {
                    inner.check(input, path, found);
                }
            }
        }
    }

    /// The value as zod gives it to a tool after it took it: the keys that the schema names,
    /// in the order of the schema, and no other. Call it only for a value that [`Schema::takes`].
    pub(super) fn parsed(&self, input: &Js) -> Value {
        match (&self.kind, input) {
            (Kind::Object { keys, rest }, Js::Object(entries)) => {
                let mut parsed = Map::new();
                for (key, schema) in keys {
                    if let Some(value) = input.get(key) {
                        parsed.insert((*key).to_owned(), schema.parsed(value));
                    }
                }
                if *rest == Rest::Kept {
                    for (key, value) in entries {
                        if key != "__proto__" && !parsed.contains_key(key) {
                            parsed.insert(key.clone(), value.value());
                        }
                    }
                }
                Value::Object(parsed)
            }
            (Kind::List { of, .. }, Js::List(items)) => Value::Array(items.iter().map(|item| of.parsed(item)).collect()),
            (Kind::Nullable(inner), value) if *value != Js::Null => inner.parsed(value),
            (Kind::Number { .. }, Js::Number(value)) => number_value(*value),
            (_, value) => value.value(),
        }
    }

    /// The JSON Schema of an object that a tool takes, as the SDK writes it from zod for
    /// `tools/list`: draft 7, the keys in the order of zod.
    pub(super) fn json_schema(&self) -> Value {
        let mut schema = Map::new();
        schema.insert("$schema".to_owned(), json!("http://json-schema.org/draft-07/schema#"));
        self.describe_into(&mut schema);
        Value::Object(schema)
    }

    fn described(&self) -> Value {
        let mut schema = Map::new();
        self.describe_into(&mut schema);
        Value::Object(schema)
    }

    fn describe_into(&self, schema: &mut Map<String, Value>) {
        let mut put = |key: &str, value: Value| {
            schema.insert(key.to_owned(), value);
        };
        if let Some(About { words, first: true }) = &self.about {
            put("description", json!(words));
        }
        match &self.kind {
            Kind::Text { most } => {
                put("type", json!("string"));
                if let Some(most) = most {
                    put("maxLength", json!(most));
                }
            }
            Kind::Number { whole, least, most } => {
                put("type", json!(if *whole { "integer" } else { "number" }));
                // A whole number without a bound has the bounds of the whole numbers of JavaScript.
                match (least, whole) {
                    (Some(least), _) => put("minimum", json!(least)),
                    (None, true) => put("minimum", number_value(-SAFE)),
                    (None, false) => {}
                }
                match (most, whole) {
                    (Some(most), _) => put("maximum", json!(most)),
                    (None, true) => put("maximum", number_value(SAFE)),
                    (None, false) => {}
                }
            }
            Kind::Bool => put("type", json!("boolean")),
            Kind::Literal(value) => {
                put("type", json!("string"));
                put("const", json!(value));
            }
            Kind::OneOf(values) => {
                put("type", json!("string"));
                put("enum", json!(values));
            }
            Kind::List { of, least, most } => {
                if let Some(least) = least {
                    put("minItems", json!(least));
                }
                if let Some(most) = most {
                    put("maxItems", json!(most));
                }
                put("type", json!("array"));
                put("items", of.described());
            }
            Kind::Object { keys, .. } => {
                put("type", json!("object"));
                put("properties", Value::Object(keys.iter().map(|(key, schema)| ((*key).to_owned(), schema.described())).collect()));
                let required: Vec<&str> = keys.iter().filter(|(_, schema)| !schema.optional).map(|(key, _)| *key).collect();
                if !required.is_empty() {
                    put("required", json!(required));
                }
            }
            Kind::Nullable(inner) => put("anyOf", json!([inner.described(), { "type": "null" }])),
            // No tool takes one of these, and zod would write more than this for them.
            Kind::Unknown | Kind::AnObject | Kind::Record(_) | Kind::Any(_) | Kind::Both(..) => {}
        }
        if let Some(About { words, first: false }) = &self.about {
            put("description", json!(words));
        }
    }
}

fn check_number(value: f64, whole: bool, least: Option<i32>, most: Option<i32>, path: &[Step], found: &mut Vec<Issue>) {
    let bound = |code: &str, key: &'static str, origin: &str, word: &str, sign: &str, limit: f64| {
        let fields = vec![("origin", json!(origin)), ("code", json!(code)), (key, number_value(limit)), ("inclusive", json!(true))];
        Issue::new(fields, path, format!("{word}: expected {origin} to be {sign}{}", number(limit)))
    };
    if whole {
        if value.fract() != 0.0 {
            let fields = vec![("expected", json!("int")), ("format", json!("safeint")), ("code", json!("invalid_type"))];
            // What is no whole number is not compared with the bounds.
            return found.push(Issue::new(fields, path, "Invalid input: expected int, received number".to_owned()));
        }
        if !is_safe_integer(value) {
            // zod tells the bound of the whole numbers, and then the bounds of the schema.
            found.push(if value > 0.0 {
                bound("too_big", "maximum", "int", "Too big", "<=", SAFE)
            } else {
                bound("too_small", "minimum", "int", "Too small", ">=", -SAFE)
            });
        }
    }
    if let Some(least) = least.filter(|least| value < f64::from(*least)) {
        found.push(bound("too_small", "minimum", "number", "Too small", ">=", f64::from(least)));
    }
    if let Some(most) = most.filter(|most| value > f64::from(*most)) {
        found.push(bound("too_big", "maximum", "number", "Too big", "<=", f64::from(most)));
    }
}

fn sized(code: &str, key: &'static str, word: &str, sign: &str, limit: usize, path: &[Step]) -> Issue {
    let fields = vec![("origin", json!("array")), ("code", json!(code)), (key, json!(limit)), ("inclusive", json!(true))];
    Issue::new(fields, path, format!("{word}: expected array to have {sign}{limit} items"))
}

/// A step of the path to a value: a key of an object, or a place of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Key(String),
    Place(usize),
}

/// One thing that zod says of a value.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Issue {
    /// What zod writes before the path, in its order: the code and what it expected.
    fields: Vec<(&'static str, Value)>,
    path: Vec<Step>,
    /// The sentence, in the English of zod.
    pub(super) message: String,
}

impl Issue {
    fn new(fields: Vec<(&'static str, Value)>, path: &[Step], message: String) -> Self {
        Self { fields, path: path.to_vec(), message }
    }

    /// The issue as zod writes it in the message of its error.
    fn value(&self) -> Value {
        let mut issue = Map::new();
        for (key, value) in &self.fields {
            issue.insert((*key).to_owned(), value.clone());
        }
        let path = self.path.iter().map(|step| match step {
            Step::Key(key) => json!(key),
            Step::Place(place) => json!(place),
        });
        issue.insert("path".to_owned(), Value::Array(path.collect()));
        issue.insert("message".to_owned(), json!(self.message));
        Value::Object(issue)
    }

    /// The sentence and where it is about, as the SDK tells a tool's caller: `getParseErrorMessage`.
    fn told(&self) -> String {
        let mut steps = self.path.iter();
        let Some(first) = steps.next() else { return self.message.clone() };
        let mut place = match first {
            Step::Key(key) => key.clone(),
            Step::Place(place) => place.to_string(),
        };
        for step in steps {
            match step {
                Step::Key(key) => place.push_str(&format!(".{key}")),
                Step::Place(at) => place.push_str(&format!("[{at}]")),
            }
        }
        format!("{} at {place}", self.message)
    }
}

/// The message of the error of zod: `JSON.stringify(issues, null, 2)`.
pub(super) fn message_of(issues: &[Issue]) -> String {
    super::json::pretty(&Value::Array(issues.iter().map(Issue::value).collect()), 2)
}

/// What the SDK tells of the arguments of a tool that zod refused: one line for each issue.
pub(super) fn told(issues: &[Issue]) -> String {
    issues.iter().map(Issue::told).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails where it unwraps nothing")]

    use super::super::json::parse;
    use super::*;

    fn said(schema: &Schema, input: &str) -> String {
        told(&schema.issues(Some(&parse(input).unwrap())))
    }

    #[test]
    fn says_what_zod_says_of_a_number() {
        let schema = object([("limit", int().min(1).max(50).optional())]);
        assert_eq!(said(&schema, "{}"), "");
        assert_eq!(said(&schema, r#"{"limit":50}"#), "");
        assert_eq!(said(&schema, r#"{"limit":0}"#), "Too small: expected number to be >=1 at limit");
        assert_eq!(said(&schema, r#"{"limit":1.5}"#), "Invalid input: expected int, received number at limit");
        assert_eq!(said(&schema, r#"{"limit":1e400}"#), "Invalid input: expected number, received Infinity at limit");
        assert_eq!(said(&schema, r#"{"limit":null}"#), "Invalid input: expected number, received null at limit");
    }

    #[test]
    fn parses_what_a_tool_gets() {
        let schema = object([("b", text().optional()), ("a", int().nullable().optional()), ("c", list(object([("d", boolean())])))]);
        let input = parse(r#"{"x":1,"c":[{"e":2,"d":true}],"a":3.0}"#).unwrap();
        assert!(schema.takes(Some(&input)));
        assert_eq!(schema.parsed(&input).to_string(), r#"{"a":3,"c":[{"d":true}]}"#);
    }

    #[test]
    fn refuses_a_key_that_a_strict_object_does_not_name() {
        let schema = object([("a", text())]).strict();
        let issues = schema.issues(Some(&parse(r#"{"a":"x","b":1,"__proto__":2}"#).unwrap()));
        assert_eq!(issues[0].message, "Unrecognized keys: \"b\", \"__proto__\"");
        assert!(object([("a", text())]).loose().takes(Some(&parse(r#"{"a":"x","b":1}"#).unwrap())));
    }
}
