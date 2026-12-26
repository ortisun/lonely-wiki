//! What a request sends, checked before the code reads it. Each body is checked with a
//! schema, and a wrong one answers 400 with the message of the first thing that is wrong. The
//! Node server checked with the package `zod`: the schemas here have the same rules and the
//! same messages as `zod` 4.6.7, so a program that sends a wrong body is refused with the words
//! that it was refused with before.
//!
//! A handler takes [`Input`], which holds the bytes, and reads them after the check of the
//! role, so that someone without the role gets 403 and not 400.
//!
//! ```
//! use lonely_wiki_server::input::{array, int, object, string};
//! let schema = object([("name", string().max(200)), ("members", array(int()).max(10_000))]);
//! let read = schema.check(&serde_json::json!({ "name": "People", "members": [1, 2.0], "other": true }));
//! assert_eq!(read.unwrap(), serde_json::json!({ "name": "People", "members": [1, 2] }));
//! let refused = schema.check(&serde_json::json!({ "name": "People" }));
//! assert_eq!(refused.unwrap_err(), "Invalid input: expected array, received undefined");
//! ```

use axum::body::Bytes;
use axum::extract::{FromRequest, Request};
use lonely_wiki_core::js::{len16, number as written};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::errors::{Error, LARGE, Result};

/// The most bytes of a body: 24 MiB.
pub const MOST_BYTES: usize = 24 * 1024 * 1024;

/// The largest whole number that JavaScript holds exactly.
const SAFE: f64 = 9_007_199_254_740_991.0;

/// What a value must be.
#[derive(Debug, Clone, PartialEq)]
pub enum Schema {
    /// A text, with the most characters it may have.
    Text(Option<usize>),
    /// A number: whether it must be whole, and the least and the most it may be.
    Number(bool, Option<f64>, Option<f64>),
    /// `true` or `false`.
    Boolean,
    /// One of some texts.
    OneOf(Vec<&'static str>),
    /// A list of values of one schema, with the fewest and the most items it may have.
    List(Box<Schema>, Option<usize>, Option<usize>),
    /// An object with these keys, in this order. Other keys are dropped.
    Object(Vec<(&'static str, Schema)>),
    /// The value, or null.
    Nullable(Box<Schema>),
    /// The value, or no key at all.
    Optional(Box<Schema>),
    /// The value, or another when there is no key.
    Default(Box<Schema>, Value),
    /// The first of these that the value is.
    Union(Vec<Schema>),
}

/// A text: `z.string()`.
#[must_use]
pub fn string() -> Schema {
    Schema::Text(None)
}

/// A number: `z.number()`.
#[must_use]
pub fn number() -> Schema {
    Schema::Number(false, None, None)
}

/// A whole number: `z.number().int()`.
#[must_use]
pub fn int() -> Schema {
    Schema::Number(true, None, None)
}

/// `true` or `false`: `z.boolean()`.
#[must_use]
pub fn boolean() -> Schema {
    Schema::Boolean
}

/// One of some texts: `z.enum([...])`.
#[must_use]
pub fn one_of<const N: usize>(options: [&'static str; N]) -> Schema {
    Schema::OneOf(options.to_vec())
}

/// A list: `z.array(item)`.
#[must_use]
pub fn array(item: Schema) -> Schema {
    Schema::List(Box::new(item), None, None)
}

/// An object: `z.object({...})`. The keys are checked in this order.
#[must_use]
pub fn object<const N: usize>(fields: [(&'static str, Schema); N]) -> Schema {
    Schema::Object(fields.into_iter().collect())
}

/// The first schema that the value is: `z.union([...])`.
#[must_use]
pub fn union<const N: usize>(options: [Schema; N]) -> Schema {
    Schema::Union(options.into_iter().collect())
}

/// Something wrong with a value. `zod` stops at some and goes on after others, which decides
/// what a union says.
struct Issue {
    message: String,
    aborts: bool,
}

fn refuse(issues: &mut Vec<Issue>, message: String) {
    issues.push(Issue { message, aborts: true });
}

fn note(issues: &mut Vec<Issue>, message: String) {
    issues.push(Issue { message, aborts: false });
}

/// What `zod` calls the value that it got.
fn received(value: Option<&Value>) -> &'static str {
    match value {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

impl Schema {
    /// The most a text, a number or a list may be: `.max(n)`.
    #[must_use]
    pub fn max(self, most: usize) -> Self {
        #[allow(clippy::cast_precision_loss)]
        match self {
            Self::Text(_) => Self::Text(Some(most)),
            Self::Number(whole, least, _) => Self::Number(whole, least, Some(most as f64)),
            Self::List(item, fewest, _) => Self::List(item, fewest, Some(most)),
            other => other,
        }
    }

    /// The least a number or a list may be: `.min(n)`.
    #[must_use]
    pub fn min(self, least: usize) -> Self {
        #[allow(clippy::cast_precision_loss)]
        match self {
            Self::Number(whole, _, most) => Self::Number(whole, Some(least as f64), most),
            Self::List(item, _, most) => Self::List(item, Some(least), most),
            other => other,
        }
    }

    /// The value, or null: `.nullable()`.
    #[must_use]
    pub fn nullable(self) -> Self {
        Self::Nullable(Box::new(self))
    }

    /// The value, or no key at all: `.optional()`.
    #[must_use]
    pub fn optional(self) -> Self {
        Self::Optional(Box::new(self))
    }

    /// The value, or `value` when there is no key: `.default(value)`.
    #[must_use]
    pub fn default(self, value: Value) -> Self {
        Self::Default(Box::new(self), value)
    }

    /// The value as the code reads it: without the keys that the schema does not name, with
    /// the defaults, and each whole number as one.
    ///
    /// # Errors
    /// The message of the first thing that is wrong, as `zod` words it.
    pub fn check(&self, value: &Value) -> std::result::Result<Value, String> {
        let mut issues = Vec::new();
        let read = self.read(Some(value), &mut issues);
        match (issues.into_iter().next(), read) {
            (Some(issue), _) => Err(issue.message),
            (None, Some(read)) => Ok(read),
            (None, None) => Ok(Value::Null),
        }
    }

    /// The value that was read, or nothing for a key that stays out. What is wrong is added to
    /// `issues`, in the order of `zod`.
    fn read(&self, value: Option<&Value>, issues: &mut Vec<Issue>) -> Option<Value> {
        match self {
            Self::Text(most) => {
                let Some(Value::String(text)) = value else {
                    refuse(issues, format!("Invalid input: expected string, received {}", received(value)));
                    return None;
                };
                // Counted in code points, which are never more than the units of UTF-16.
                if let Some(most) = most
                    && len16(text) > *most
                    && text.chars().count() > *most
                {
                    note(issues, format!("Too big: expected string to have <={most} characters"));
                }
                Some(Value::String(text.clone()))
            }
            Self::Number(whole, least, most) => {
                let Some(found) = value.and_then(Value::as_f64) else {
                    refuse(issues, format!("Invalid input: expected number, received {}", received(value)));
                    return None;
                };
                if *whole && found.fract() != 0.0 {
                    refuse(issues, "Invalid input: expected int, received number".to_owned());
                    return None;
                }
                if *whole && found.abs() > SAFE {
                    note(
                        issues,
                        if found > 0.0 {
                            format!("Too big: expected int to be <={}", written(SAFE))
                        } else {
                            format!("Too small: expected int to be >={}", written(-SAFE))
                        },
                    );
                }
                if let Some(least) = least.filter(|least| found < *least) {
                    note(issues, format!("Too small: expected number to be >={}", written(least)));
                }
                if let Some(most) = most.filter(|most| found > *most) {
                    note(issues, format!("Too big: expected number to be <={}", written(most)));
                }
                #[allow(clippy::cast_possible_truncation)]
                if *whole && found.abs() <= SAFE { Some(Value::from(found as i64)) } else { value.cloned() }
            }
            Self::Boolean => {
                let Some(Value::Bool(found)) = value else {
                    refuse(issues, format!("Invalid input: expected boolean, received {}", received(value)));
                    return None;
                };
                Some(Value::Bool(*found))
            }
            Self::OneOf(options) => {
                if let Some(Value::String(text)) = value
                    && options.contains(&text.as_str())
                {
                    return Some(Value::String(text.clone()));
                }
                let quoted: Vec<String> = options.iter().map(|option| format!("\"{option}\"")).collect();
                refuse(
                    issues,
                    if let [only] = quoted.as_slice() {
                        format!("Invalid input: expected {only}")
                    } else {
                        format!("Invalid option: expected one of {}", quoted.join("|"))
                    },
                );
                None
            }
            Self::List(item, fewest, most) => {
                let Some(Value::Array(items)) = value else {
                    refuse(issues, format!("Invalid input: expected array, received {}", received(value)));
                    return None;
                };
                // A list of a wrong length is said so, and its items are not looked at.
                if let Some(fewest) = fewest.filter(|fewest| items.len() < *fewest) {
                    note(issues, format!("Too small: expected array to have >={fewest} items"));
                    return None;
                }
                if let Some(most) = most.filter(|most| items.len() > *most) {
                    note(issues, format!("Too big: expected array to have <={most} items"));
                    return None;
                }
                Some(Value::Array(items.iter().map(|one| item.read(Some(one), issues).unwrap_or(Value::Null)).collect()))
            }
            Self::Object(fields) => {
                let Some(Value::Object(found)) = value else {
                    refuse(issues, format!("Invalid input: expected object, received {}", received(value)));
                    return None;
                };
                let mut read = Map::with_capacity(fields.len());
                for (name, schema) in fields {
                    if let Some(value) = schema.read(found.get(*name), issues) {
                        read.insert((*name).to_owned(), value);
                    }
                }
                Some(Value::Object(read))
            }
            Self::Nullable(inner) => match value {
                Some(Value::Null) => Some(Value::Null),
                other => inner.read(other, issues),
            },
            Self::Optional(inner) => value.and_then(|value| inner.read(Some(value), issues)),
            Self::Default(inner, default) => match value {
                None => Some(default.clone()),
                Some(value) => inner.read(Some(value), issues),
            },
            Self::Union(options) => {
                let mut lasting: Vec<Vec<Issue>> = Vec::new();
                for option in options {
                    let mut found = Vec::new();
                    let read = option.read(value, &mut found);
                    if found.is_empty() {
                        return read;
                    }
                    if found.iter().all(|issue| !issue.aborts) {
                        lasting.push(found);
                    }
                }
                // One option that only has something too long, or too large, says what.
                match (lasting.pop(), lasting.is_empty()) {
                    (Some(only), true) => issues.extend(only),
                    _ => refuse(issues, "Invalid input".to_owned()),
                }
                None
            }
        }
    }
}

/// The body of a request, kept as it came until a handler reads it.
#[derive(Debug, Clone)]
pub struct Input(Bytes);

impl Input {
    /// The body of a test, or of a caller that already has the bytes.
    #[must_use]
    pub fn of(bytes: impl Into<Bytes>) -> Self {
        Self(bytes.into())
    }

    /// The body as a value of JSON: `await c.req.json()`.
    ///
    /// # Errors
    /// 400 `The request is not JSON.` when it is not.
    pub fn json(&self) -> Result<Value> {
        // Hono reads the body as text first, and Node drops up to two byte order marks at the
        // start of that text: measured with Node 26, where a third one is not JSON.
        const MARK: &[u8] = b"\xEF\xBB\xBF";
        let bytes = self.0.strip_prefix(MARK).unwrap_or(&self.0);
        let bytes = bytes.strip_prefix(MARK).unwrap_or(bytes);
        serde_json::from_slice(bytes).map_err(|_| Error::NotJson)
    }

    /// The body, checked by a schema and read into a type: `schema.parse(await c.req.json())`.
    ///
    /// # Errors
    /// 400 when the body is not JSON, or is not what the schema takes.
    pub fn read<T: DeserializeOwned>(&self, schema: &Schema) -> Result<T> {
        typed(schema, &self.json()?)
    }

    /// The same, for an address whose body may be left out: a body that is not JSON reads as
    /// `{}`, which is `c.req.json().catch(() => ({}))`.
    ///
    /// # Errors
    /// 400 when the body is JSON and is not what the schema takes.
    pub fn read_or_empty<T: DeserializeOwned>(&self, schema: &Schema) -> Result<T> {
        typed(schema, &self.json().unwrap_or_else(|_| Value::Object(Map::new())))
    }
}

fn typed<T: DeserializeOwned>(schema: &Schema, value: &Value) -> Result<T> {
    let checked = schema.check(value).map_err(Error::Invalid)?;
    // What the schema accepted and the type does not take is a whole number past what the
    // database holds, which the request is told, or a mistake of the code.
    serde_json::from_value(checked).map_err(|error| {
        if error.to_string().starts_with("invalid value: integer") {
            Error::wiki(400, LARGE)
        } else {
            Error::internal(format!("A request passed its schema and is not what the code reads: {error}"))
        }
    })
}

impl<S: Send + Sync> FromRequest<S> for Input {
    type Rejection = Error;

    async fn from_request(request: Request, _: &S) -> Result<Self> {
        axum::body::to_bytes(request.into_body(), MOST_BYTES).await.map(Self).map_err(|_| Error::TooLarge)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The first message that the schema says for a value, or the value that it reads.
    fn said(schema: &Schema, value: &Value) -> String {
        match schema.check(value) {
            Ok(read) => read.to_string(),
            Err(message) => message,
        }
    }

    // Every expected text below is what `zod` 4.6.7 answers for the same schema and value,
    // as `error.issues[0].message`. They were read from a run of it, not written by hand.

    #[test]
    fn says_what_zod_says_for_a_wrong_type() {
        for (value, name) in
            [(json!(5), "number"), (json!(null), "null"), (json!([]), "array"), (json!({}), "object"), (json!(true), "boolean")]
        {
            assert_eq!(said(&string(), &value), format!("Invalid input: expected string, received {name}"));
        }
        assert_eq!(said(&number(), &json!("5")), "Invalid input: expected number, received string");
        assert_eq!(said(&int(), &json!(null)), "Invalid input: expected number, received null");
        assert_eq!(said(&int(), &json!(1.5)), "Invalid input: expected int, received number");
        assert_eq!(said(&boolean(), &json!("true")), "Invalid input: expected boolean, received string");
        assert_eq!(said(&boolean(), &json!(0)), "Invalid input: expected boolean, received number");
        assert_eq!(said(&boolean(), &json!(null)), "Invalid input: expected boolean, received null");
        assert_eq!(said(&array(string()), &json!("x")), "Invalid input: expected array, received string");
        let shape = object([("a", string()), ("b", int().optional()), ("c", boolean())]);
        assert_eq!(said(&shape, &json!("x")), "Invalid input: expected object, received string");
        assert_eq!(said(&shape, &json!(null)), "Invalid input: expected object, received null");
        assert_eq!(said(&shape, &json!([])), "Invalid input: expected object, received array");
        assert_eq!(said(&shape, &json!({})), "Invalid input: expected string, received undefined");
        assert_eq!(said(&shape, &json!({ "a": "x", "b": "y" })), "Invalid input: expected number, received string");
        assert_eq!(said(&shape, &json!({ "a": "x", "c": true, "z": 1 })), r#"{"a":"x","c":true}"#);
    }

    #[test]
    fn says_what_zod_says_for_a_wrong_size() {
        assert_eq!(said(&string().max(3), &json!("abcd")), "Too big: expected string to have <=3 characters");
        // A text is counted in code points: an emoji is one, an accent that combines is another.
        assert_eq!(said(&string().max(1), &json!("😀")), "\"😀\"");
        assert_eq!(said(&string().max(1), &json!("😀😀")), "Too big: expected string to have <=1 characters");
        assert_eq!(said(&string().max(2), &json!("😀😀")), "\"😀😀\"");
        assert_eq!(said(&string().max(2), &json!("😀😀😀")), "Too big: expected string to have <=2 characters");
        assert_eq!(said(&string().max(1), &json!("e\u{301}")), "Too big: expected string to have <=1 characters");
        assert_eq!(said(&string().max(2), &json!("😀a")), "\"😀a\"");
        assert_eq!(said(&int(), &json!(1e20)), "Too big: expected int to be <=9007199254740991");
        assert_eq!(said(&int(), &json!(9_007_199_254_740_993_u64)), "Too big: expected int to be <=9007199254740991");
        assert_eq!(said(&int(), &json!(-1e20)), "Too small: expected int to be >=-9007199254740991");
        assert_eq!(said(&int().min(1).max(50), &json!(51)), "Too big: expected number to be <=50");
        assert_eq!(said(&int().min(1), &json!(0)), "Too small: expected number to be >=1");
        assert_eq!(said(&number().min(1), &json!(0.5)), "Too small: expected number to be >=1");
        assert_eq!(said(&array(int()).max(2), &json!([1, 2, 3])), "Too big: expected array to have <=2 items");
        assert_eq!(said(&array(string()).min(1), &json!([])), "Too small: expected array to have >=1 items");
        assert_eq!(said(&array(string()).min(2).max(3), &json!(["a"])), "Too small: expected array to have >=2 items");
        // A list that is too long says so before anything about its items.
        assert_eq!(said(&array(int()).max(1), &json!(["a", "b"])), "Too big: expected array to have <=1 items");
        assert_eq!(said(&array(int()), &json!([1, "x", 2.5])), "Invalid input: expected number, received string");
        assert_eq!(said(&array(string().max(1)).max(5), &json!(["yy", 3])), "Too big: expected string to have <=1 characters");
        assert_eq!(
            said(&object([("a", array(int()).max(1)), ("b", string())]), &json!({ "a": [1, 2], "b": 1 })),
            "Too big: expected array to have <=1 items"
        );
        assert_eq!(said(&int(), &json!(2.0)), "2");
        assert_eq!(said(&int(), &json!(-0.0)), "0");
    }

    #[test]
    fn says_what_zod_says_for_an_option_a_null_and_a_default() {
        assert_eq!(said(&one_of(["each", "off"]), &json!("x")), r#"Invalid option: expected one of "each"|"off""#);
        assert_eq!(said(&one_of(["each", "off"]), &json!(5)), r#"Invalid option: expected one of "each"|"off""#);
        assert_eq!(said(&one_of(["a", "b"]), &json!(null)), r#"Invalid option: expected one of "a"|"b""#);
        assert_eq!(said(&one_of(["a"]), &json!("x")), r#"Invalid input: expected "a""#);
        assert_eq!(
            said(&one_of(["reader", "proposer", "editor"]), &json!("owner")),
            r#"Invalid option: expected one of "reader"|"proposer"|"editor""#
        );
        assert_eq!(said(&object([("a", string().optional())]), &json!({ "a": null })), "Invalid input: expected string, received null");
        assert_eq!(said(&object([("a", string().optional())]), &json!({})), "{}");
        assert_eq!(said(&object([("a", string().nullable())]), &json!({ "a": null })), r#"{"a":null}"#);
        assert_eq!(said(&object([("a", string().nullable())]), &json!({})), "Invalid input: expected string, received undefined");
        assert_eq!(said(&string().max(1).nullable(), &json!(5)), "Invalid input: expected string, received number");
        assert_eq!(
            said(&object([("a", int().nullable().optional())]), &json!({ "a": "x" })),
            "Invalid input: expected number, received string"
        );
        assert_eq!(said(&object([("a", int().nullable().optional())]), &json!({})), "{}");
        let defaults = object([("a", array(string()).default(json!([]))), ("m", one_of(["read", "write"]).default(json!("read")))]);
        assert_eq!(said(&defaults, &json!({})), r#"{"a":[],"m":"read"}"#);
        assert_eq!(said(&defaults, &json!({ "a": null })), "Invalid input: expected array, received null");
        assert_eq!(said(&defaults, &json!({ "m": "x" })), r#"Invalid option: expected one of "read"|"write""#);
        assert_eq!(
            said(&object([("menu", array(object([("label", string()), ("to", string())])))]), &json!({ "menu": [{ "label": "a" }] })),
            "Invalid input: expected string, received undefined"
        );
    }

    #[test]
    fn says_what_zod_says_for_a_union() {
        let session = union([object([("token", string())]), object([("email", string().max(254)), ("password", string().max(1000))])]);
        for wrong in [json!({}), json!({ "token": 5 }), json!("x"), json!(null)] {
            assert_eq!(said(&session, &wrong), "Invalid input");
        }
        assert_eq!(said(&session, &json!({ "email": "a", "password": "b" })), r#"{"email":"a","password":"b"}"#);
        assert_eq!(said(&session, &json!({ "token": "t", "email": "a", "password": "b" })), r#"{"token":"t"}"#);
        // One option that is only too long says so. Two of them say nothing more than a wrong value.
        assert_eq!(
            said(&session, &json!({ "email": "a".repeat(255), "password": "b" })),
            "Too big: expected string to have <=254 characters"
        );
        let two = union([object([("a", string().max(1))]), object([("a", string().max(2))])]);
        assert_eq!(said(&two, &json!({ "a": "xxx" })), "Invalid input");
    }

    #[test]
    fn reads_a_body_when_a_handler_asks() {
        #[derive(serde::Deserialize, Debug, PartialEq)]
        struct Code {
            code: String,
        }
        let schema = object([("code", string().max(100))]);
        assert_eq!(Input::of(r#"{"code":"123456"}"#).read::<Code>(&schema).unwrap(), Code { code: "123456".to_owned() });
        assert_eq!(Input::of("").read::<Code>(&schema).unwrap_err().body(), json!({ "error": "The request is not JSON." }));
        // One byte order mark at the start is dropped, and a second one, as Node drops them. Not a third.
        assert_eq!(Input::of("\u{feff}{\"code\":\"1\"}").read::<Code>(&schema).unwrap(), Code { code: "1".to_owned() });
        assert_eq!(Input::of("\u{feff}\u{feff}{\"code\":\"1\"}").read::<Code>(&schema).unwrap(), Code { code: "1".to_owned() });
        assert_eq!(Input::of("\u{feff}\u{feff}\u{feff}{\"code\":\"1\"}").read::<Code>(&schema).unwrap_err().status(), 400);
        assert_eq!(Input::of("{\u{feff}\"code\":\"1\"}").read::<Code>(&schema).unwrap_err().status(), 400);
        assert_eq!(
            Input::of("{}").read::<Code>(&schema).unwrap_err().body(),
            json!({ "error": "The request is not valid: Invalid input: expected string, received undefined" })
        );
        assert_eq!(Input::of("not json").read_or_empty::<Value>(&object([("send", boolean().optional())])).unwrap(), json!({}));
    }
}
