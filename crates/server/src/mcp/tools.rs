//! The tools of the wiki, as `apps/server/src/mcp.ts` gives them to an agent: the same
//! operations as the screens, through the view of whoever asks.
//!
//! Each tool is described once: its name, its words, and the schema of what it takes. The
//! schema checks the arguments of a call and is also written as the JSON Schema that
//! `tools/list` shows, so the two never say different things. What does not change from one
//! agent to the next is built once, when the first agent asks: the list of an agent is then a
//! few texts put together. `tests/mcp.rs` compares the lists with those of the Node server.
//!
//! A tool reads and writes through the [`View`] of the agent and nothing else, so it sees and
//! changes what the agent may, and no more. What a document holds is given back as data: no
//! tool reads it to decide what to do.

use std::collections::HashSet;
use std::sync::LazyLock;

use lonely_wiki_core::js::{Pattern, len16, start16};
use lonely_wiki_core::{KINDS, Kind};
use serde_json::{Map, Value, json};

use super::json::{pretty, quoted};
use super::moment;
use super::zod::{self, Schema, boolean, object, one_of, text};
use crate::comments::{self, NewComment};
use crate::db::{int, row_to_json};
use crate::errors::{Error, Result};
use crate::guides::guide;
use crate::highlights::{self, Chosen};
use crate::principals::{Principal, Role, at_least};
use crate::state::AppState;
use crate::view::View;
use crate::wiki::{EditInput, Submit, may_publish};
use crate::{meaning, settings};

/// The most of the text of a document that one answer holds, in UTF-16 code units:
/// `MOST_TEXT` of `mcp.ts`.
const MOST_TEXT: usize = 200_000;

/// What a tool does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    About,
    Search,
    ListDocuments,
    ReadDocument,
    Neighbors,
    History,
    ReadRevision,
    RecentChanges,
    Highlighted,
    Upkeep,
    WritingGuide,
    Check,
    ProposeChange,
    Comment,
    GetChange,
}

/// A tool of the wiki.
#[derive(Debug)]
pub(super) struct Tool {
    /// The name that an agent calls.
    pub(super) name: &'static str,
    /// What its arguments must be: `z.object(input)` of the SDK.
    pub(super) input: Schema,
    which: Which,
    /// Whether only an agent that proposes, or more, has it.
    proposes: bool,
    /// `{"name":...,"description":` of its entry in `tools/list`.
    head: String,
    /// Its description as JSON, for the tools whose description is the same for every agent.
    description: String,
    /// What follows the description in its entry: the schema, and whether it writes.
    tail: String,
}

impl Tool {
    fn new(name: &'static str, description: &str, input: Schema, writes: bool, which: Which) -> Self {
        let proposes = matches!(which, Which::WritingGuide | Which::Check | Which::ProposeChange | Which::Comment | Which::GetChange);
        let tail = format!(
            ",\"inputSchema\":{},\"annotations\":{{\"readOnlyHint\":{},\"openWorldHint\":false}},\"execution\":{{\"taskSupport\":\"forbidden\"}}}}",
            input.json_schema(),
            !writes
        );
        Self {
            name,
            input,
            which,
            proposes,
            head: format!("{{\"name\":{},\"description\":", quoted(name)),
            description: quoted(description),
            tail,
        }
    }
}

const SEARCH: &str = "Search the text of every page and diagram. Words match in Portuguese and English forms; tag:name filters by tag.";
const SEARCH_BY_MEANING: &str =
    " Documents close in meaning come after those with the words, with found_by: meaning; they can be about something else.";

/// Every tool, in the order of `mcp.ts`, which is the order of `tools/list`.
static TOOLS: LazyLock<Vec<Tool>> = LazyLock::new(|| {
    let edits = || {
        zod::list(object([
            ("action", one_of(&["write", "delete"])),
            ("path", text().describe("Such as payments/authorization.md. The extension decides the kind")),
            ("content", text().optional().describe("The whole new content of the document")),
            ("new_path", text().optional().describe("Moves the document. Links to the old path keep working")),
            ("base_revision", zod::int().nullable().optional().describe("The revision you read. Leave out only for a new document")),
        ]))
        .min(1)
        .max(100)
    };
    let path = || text().describe("The path of the document, such as payments/authorization.md");
    vec![
        Tool::new(
            "about",
            "What this wiki is and what you may do in it: its name, your role, the folders where you publish without a review, the folders and pages that only some people change, the kinds of document, and whether the compiler of lonely-chart checks a story here.",
            object([]),
            false,
            Which::About,
        ),
        Tool::new("search", SEARCH, object([("query", text()), ("limit", zod::int().min(1).max(50).optional())]), false, Which::Search),
        Tool::new(
            "list_documents",
            "List the documents, or those under a folder.",
            object([("folder", text().optional())]),
            false,
            Which::ListDocuments,
        ),
        Tool::new(
            "read_document",
            "Read a document: its content, its revision, who created it and who changed it last, its links, what links to it, and its open comments.",
            object([("path", path())]),
            false,
            Which::ReadDocument,
        ),
        Tool::new(
            "neighbors",
            "The documents around one, through links in both directions, with the typed relations between them.",
            object([("path", path()), ("steps", zod::int().min(1).max(3).optional())]),
            false,
            Which::Neighbors,
        ),
        Tool::new(
            "history",
            "The revisions of a document: who wrote each, when and why.",
            object([("path", path())]),
            false,
            Which::History,
        ),
        Tool::new(
            "read_revision",
            "Read an earlier revision of a document, by the number that history gives.",
            object([("revision", zod::int())]),
            false,
            Which::ReadRevision,
        ),
        Tool::new(
            "recent_changes",
            "What was published lately, the newest first: who published, why, and which documents. With `since`, only what came after that moment: give the `at` of the newest change you already know, to follow the wiki without reading it all again.",
            object([
                ("since", text().optional().describe("A moment as ISO 8601, such as 2026-12-23T18:00:00Z")),
                ("limit", zod::int().min(1).max(100).optional()),
            ]),
            false,
            Which::RecentChanges,
        ),
        Tool::new(
            "highlighted",
            "The passages of a page that several readers highlighted, each with how many readers: what people found worth keeping. Not who they are, and not what they wrote about it. Keep such a passage true when you change the page.",
            object([("path", path())]),
            false,
            Which::Highlighted,
        ),
        Tool::new(
            "upkeep",
            "What needs work: links to documents that nobody wrote, documents that nothing links to, and comments that nobody resolved.",
            object([]),
            false,
            Which::Upkeep,
        ),
        Tool::new(
            "writing_guide",
            "How to write a kind of document, with a small valid example, and the templates of that kind that this wiki keeps: read one and start from it.",
            object([("kind", one_of(&["page", "lonely-chart", "excalidraw", "drawio", "bpmn", "mermaid", "image", "file"]))]),
            false,
            Which::WritingGuide,
        ),
        Tool::new(
            "check",
            "Check edits without saving: the problems that refuse them, such as the errors of the lonely-chart compiler, and warnings such as a link to nothing.",
            object([("edits", edits())]),
            false,
            Which::Check,
        ),
        Tool::new(
            "propose_change",
            // Its description names the folders of the agent: [`list`] writes it.
            "",
            object([
                ("message", text().describe("What changes and why, for the reviewer and the history")),
                ("edits", edits()),
                ("publish", boolean().optional()),
            ]),
            true,
            Which::ProposeChange,
        ),
        Tool::new(
            "comment",
            "Comment on a document, on some words of a page, or answer a comment. For a question or a doubt; to change the text, propose a change. `@` and the name of a person tells that person.",
            object([
                ("path", path()),
                ("text", text().describe("Markdown, with [[links]]")),
                ("reply_to", zod::int().optional().describe("The id of the comment it answers")),
                (
                    "quote",
                    text().max(2000).optional().describe(
                        "The exact words of the page that a new comment is about, as a reader sees them. The page shows them marked.",
                    ),
                ),
            ]),
            true,
            Which::Comment,
        ),
        Tool::new(
            "get_change",
            "The state of a change: waiting, published or rejected, with the note of the reviewer.",
            object([("id", zod::int())]),
            false,
            Which::GetChange,
        ),
    ]
});

/// The names that every object of JavaScript has. The SDK keeps its tools in an object and
/// looks a name up in it, so it finds something for these, which is no tool.
const INHERITED: [&str; 12] = [
    "constructor",
    "__proto__",
    "toString",
    "hasOwnProperty",
    "valueOf",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
];

/// What the name of a tool is for an agent.
#[derive(Debug)]
pub(super) enum Found {
    /// A tool that the agent has.
    Tool(&'static Tool),
    /// One of [`INHERITED`]: the SDK says "disabled".
    Disabled,
    /// No tool, or one of a higher role: the SDK says "not found", the same for both.
    Missing,
}

/// The tools of an agent: all of them when it proposes, and those that only read when it
/// only reads.
fn of(agent: &Principal) -> impl Iterator<Item = &'static Tool> {
    let proposes = at_least(agent, Role::Proposer);
    TOOLS.iter().filter(move |tool| proposes || !tool.proposes)
}

/// The tool that a name calls. A tool that the role of the agent does not give is not there
/// for it, whether or not it was listed.
pub(super) fn find(agent: &Principal, name: &str) -> Found {
    match of(agent).find(|tool| tool.name == name) {
        Some(tool) => Found::Tool(tool),
        None if INHERITED.contains(&name) => Found::Disabled,
        None => Found::Missing,
    }
}

/// The result of `tools/list` for an agent, as JSON. `meaning` says whether the installation
/// has a model for the search by meaning.
pub(super) fn list(agent: &Principal, meaning: bool) -> String {
    let mut list = String::from("{\"tools\":[");
    for (place, tool) in of(agent).enumerate() {
        if place > 0 {
            list.push(',');
        }
        list.push_str(&tool.head);
        match tool.which {
            Which::Search if meaning => list.push_str(&quoted(&format!("{SEARCH}{SEARCH_BY_MEANING}"))),
            Which::ProposeChange => {
                list.push_str(&quoted(&format!("Propose one change of one or more documents. {}", where_it_publishes(agent))))
            }
            _ => list.push_str(&tool.description),
        }
        list.push_str(&tool.tail);
    }
    list.push_str("]}");
    list
}

/// Where the agent publishes without a review, for the description of `propose_change`.
fn where_it_publishes(agent: &Principal) -> String {
    if agent.publish_under.is_empty() {
        return "A person reviews it before anything changes.".to_owned();
    }
    let protected = if agent.protected.is_empty() {
        String::new()
    } else {
        format!(", and none is under {}, which only some people change", agent.protected.join(" or "))
    };
    format!("You may set publish to true when every path is under {}{protected}.", agent.publish_under.join(" or "))
}

/// The result of a call as the SDK writes it: one text, and whether the call failed.
pub(super) fn said(text: &str, failed: bool) -> String {
    format!("{{\"content\":[{{\"type\":\"text\",\"text\":{}}}],\"isError\":{failed}}}", quoted(text))
}

/// What the tools work on: the server, and the wiki as the agent sees it.
#[derive(Debug, Clone)]
pub(super) struct Layer {
    /// The server.
    pub(super) state: AppState,
    /// The wiki as the agent may see it. A tool reaches documents through it and no other way.
    pub(super) view: View,
}

/// What a tool says when the wiki fails: nothing of the inside of the server.
const FAILED: &str = "The wiki failed to answer. The error is in its log.";

/// The result of a call that the wiki failed to answer.
pub(super) fn failed() -> String {
    said(FAILED, true)
}

/// Runs a tool and keeps the call: `handler` of `mcp.ts`. The answer is the result of
/// `tools/call`, as JSON. A refusal of the wiki is told in its words, and anything else goes
/// to the log of the server. `arguments` are those that the schema of the tool gave, so the
/// call that is kept holds no key that the tool does not take.
pub(super) async fn call(layer: &Layer, tool: &Tool, arguments: &Value) -> String {
    let (mut text, mut failed) = match run(layer, tool.which, arguments).await {
        Ok(result) => (pretty(&result, 1), false),
        Err(Error::Wiki { message, .. }) => (message, true),
        Err(error) => {
            eprintln!("{error}");
            (FAILED.to_owned(), true)
        }
    };
    if let Err(error) = layer.state.principals().log(layer.view.user(), tool.name, arguments, failed).await {
        // The call was not kept. The agent is told that the wiki failed, and not the words of
        // the database, which the TypeScript tells here.
        eprintln!("{error}");
        (text, failed) = (FAILED.to_owned(), true);
    }
    said(&text, failed)
}

/// The text of an argument that the schema says is there.
fn word<'a>(arguments: &'a Value, key: &str) -> &'a str {
    arguments[key].as_str().unwrap_or_default()
}

/// The whole number of an argument, when the call gives one.
fn whole(arguments: &Value, key: &str) -> Option<i64> {
    arguments[key].as_i64()
}

fn to_value(value: impl serde::Serialize) -> Result<Value> {
    Ok(serde_json::to_value(value)?)
}

/// `/(?:^|\s)tag:\S/`: a search that filters by a tag is not asked by meaning.
static TAG: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(?:^|\s)tag:\S", ""));

async fn run(layer: &Layer, which: Which, arguments: &Value) -> Result<Value> {
    let Layer { state, view } = layer;
    let agent = view.user();
    match which {
        Which::About => {
            // A wiki that its owner did not name is lonely-wiki, as its screens say.
            // How many documents the agent reads is counted in what the wiki keeps for its links.
            let settings = settings::of(state);
            let (brand, documents) = tokio::try_join!(settings.brand(view), view.count())?;
            let name = brand.name;
            Ok(json!({
                "wiki": if name.is_empty() { "lonely-wiki" } else { name.as_str() },
                "you": {
                    "name": agent.name,
                    "role": agent.role.as_str(),
                    "may": if at_least(agent, Role::Proposer) { "read, comment, and propose changes that a person reviews" } else { "read" },
                    "publishes_alone_under": agent.publish_under,
                    "only_some_change": agent.protected,
                },
                "documents": documents,
                "kinds": KINDS,
                "stories_checked": view.stories_checked(),
            }))
        }
        Which::Search => search(layer, word(arguments, "query"), whole(arguments, "limit")).await,
        Which::ListDocuments => {
            let folder = arguments["folder"].as_str().filter(|folder| !folder.is_empty());
            let under = folder.map(|folder| format!("{}/", folder.trim_start_matches('/').trim_end_matches('/')));
            // The rows outside the folder are left before a value of JSON is made of them.
            let mut documents = Vec::new();
            for row in &view.listed().await? {
                if under.as_ref().is_none_or(|under| row.try_get::<_, &str>("path").is_ok_and(|path| path.starts_with(under.as_str()))) {
                    documents.push(only(&row_to_json(row)?, &["path", "title", "kind", "tags", "updated_at"]));
                }
            }
            Ok(Value::Array(documents))
        }
        Which::ReadDocument => read_document(layer, word(arguments, "path")).await,
        Which::Neighbors => {
            let steps = whole(arguments, "steps").and_then(|steps| u32::try_from(steps).ok()).unwrap_or(1);
            to_value(view.neighbors(word(arguments, "path"), steps).await?)
        }
        Which::History => Ok(Value::Array(view.history(word(arguments, "path")).await?)),
        Which::ReadRevision => {
            let mut found = view.revision(int(whole(arguments, "revision").unwrap_or_default())?).await?;
            let content = match found["kind"].as_str() {
                Some("image") => "(an image)".to_owned(),
                Some("file") => "(a file)".to_owned(),
                _ => start16(found["content"].as_str().unwrap_or_default(), MOST_TEXT),
            };
            found["content"] = Value::String(content);
            Ok(found)
        }
        Which::RecentChanges => {
            let limit = whole(arguments, "limit").and_then(|limit| usize::try_from(limit).ok());
            let after = match arguments["since"].as_str() {
                Some(since) => Some(moment::parse(since).ok_or_else(|| {
                    Error::wiki(400, format!("`{}` is not a moment. Write it as 2026-12-23T18:00:00Z.", start16(since, 40)))
                })?),
                None => None,
            };
            // Enough of the newest to hold what came after `since`, and no more than the wiki tells at once.
            let news = view.news(Some(if after.is_none() { limit.unwrap_or(20) } else { 100 })).await?;
            let most = limit.unwrap_or(if after.is_none() { 20 } else { 100 });
            to_value(news.into_iter().filter(|one| after.is_none_or(|after| one.at.0 > after)).take(most).collect::<Vec<_>>())
        }
        Which::Highlighted => to_value(highlights::of(state).shared(view, word(arguments, "path")).await?),
        Which::Upkeep => {
            let upkeep = view.upkeep().await?;
            let open = comments::of(state).open(view).await?;
            let Value::Object(mut upkeep) = to_value(upkeep)? else { return Err(Error::internal("The upkeep is not an object.")) };
            upkeep.insert("comments".to_owned(), to_value(open)?);
            Ok(Value::Object(upkeep))
        }
        Which::WritingGuide => {
            let kind: Kind = word(arguments, "kind").parse().map_err(Error::internal)?;
            let mut templates = Vec::new();
            for row in &view.listed().await? {
                let (path, of): (&str, &str) = (row.try_get("path")?, row.try_get("kind")?);
                if of == kind.as_str() && path.to_lowercase().starts_with("templates/") {
                    templates.push(only(&row_to_json(row)?, &["path", "title"]));
                }
            }
            let Value::Object(mut guide) = to_value(guide(kind))? else { return Err(Error::internal("The guide is not an object.")) };
            guide.insert("templates".to_owned(), Value::Array(templates));
            Ok(Value::Object(guide))
        }
        Which::Check => to_value(view.check(edits_of(arguments)?).await?),
        Which::ProposeChange => {
            let edits = edits_of(arguments)?;
            let paths: Vec<String> =
                edits.iter().flat_map(|one| [one.path.clone(), one.new_path.clone().unwrap_or_else(|| one.path.clone())]).collect();
            let publish = arguments["publish"].as_bool().unwrap_or(false);
            let saved = view.submit(Submit { message: word(arguments, "message").to_owned(), edits, publish }).await?;
            let next = if saved.status == "proposed" {
                format!("A person reviews it at /changes/{}. Call get_change to see the decision.", saved.id)
            } else {
                "Published.".to_owned()
            };
            let Value::Object(mut result) = to_value(saved)? else { return Err(Error::internal("The change is not an object.")) };
            result.insert("could_publish".to_owned(), json!(may_publish(agent, &paths.iter().map(String::as_str).collect::<Vec<_>>())));
            result.insert("next".to_owned(), json!(next));
            Ok(Value::Object(result))
        }
        Which::Comment => {
            let quote = arguments["quote"].as_str().filter(|quote| !quote.is_empty());
            let input = NewComment {
                path: word(arguments, "path").to_owned(),
                text: word(arguments, "text").to_owned(),
                reply_to: whole(arguments, "reply_to"),
                passage: quote.map(|quote| Chosen { quote: quote.to_owned(), prefix: None, suffix: None }),
            };
            Ok(json!({ "id": comments::of(state).add(view, &input).await? }))
        }
        Which::GetChange => {
            let change = view.change(int(whole(arguments, "id").unwrap_or_default())?).await?;
            let edits: Vec<Value> = change
                .change
                .edits
                .iter()
                .map(|edit| json!({ "path": edit.new_path.as_ref().unwrap_or(&edit.path), "action": edit.action.as_str(), "problems": edit.problems }))
                .collect();
            let Value::Object(mut change) = to_value(change)? else { return Err(Error::internal("The change is not an object.")) };
            change.shift_remove("edits");
            change.insert("edits".to_owned(), Value::Array(edits));
            Ok(Value::Object(change))
        }
    }
}

/// An object with only these keys of another, in this order. A key that the other does not
/// have is left out.
fn only(from: &Value, keys: &[&str]) -> Value {
    Value::Object(keys.iter().filter_map(|key| Some(((*key).to_owned(), from.get(key)?.clone()))).collect())
}

/// The edits of a call, which the schema already took.
fn edits_of(arguments: &Value) -> Result<Vec<EditInput>> {
    Ok(serde_json::from_value(arguments["edits"].clone())?)
}

async fn search(layer: &Layer, query: &str, limit: Option<i64>) -> Result<Value> {
    let Layer { state, view } = layer;
    let mut found = view.search(query, limit).await?;
    for one in &mut found {
        let Value::Object(one) = one else { continue };
        // The marks around a word that was found, which the screens turn into a tag.
        let snippet = match one.shift_remove("snippet") {
            Some(Value::String(snippet)) => snippet.replace(['\u{1}', '\u{2}'], "**"),
            Some(other) => other.to_string(),
            None => "undefined".to_owned(),
        };
        one.insert("snippet".to_owned(), Value::String(snippet));
    }
    let Some(meaning) = meaning::of(state).filter(|_| !TAG.test(query)) else { return Ok(Value::Array(found)) };
    let known: HashSet<String> = found.iter().filter_map(|one| one["path"].as_str().map(str::to_owned)).collect();
    // The words still answer when the model does not.
    let close = meaning.search(query, 10, view.hidden()).await.unwrap_or_default();
    for one in &mut found {
        if let Value::Object(one) = one {
            one.insert("found_by".to_owned(), json!("words"));
        }
    }
    for one in close.into_iter().filter(|one| !known.contains(&one.path)).take(5) {
        let Value::Object(mut one) = to_value(one)? else { continue };
        one.insert("found_by".to_owned(), json!("meaning"));
        found.push(Value::Object(one));
    }
    Ok(Value::Array(found))
}

async fn read_document(layer: &Layer, path: &str) -> Result<Value> {
    let Layer { state, view } = layer;
    let whole = view.read(path).await?;
    let id = int(whole["id"].as_i64().unwrap_or_default())?;
    let comments = comments::of(state);
    // The document was read through the view, so its comments are asked by its number: it is
    // not read a second time.
    let (links, linked_from, said, origin) =
        tokio::try_join!(view.outgoing(id), view.backlinks(id), comments.of_document(view, id), view.origin(&whole))?;
    let Value::Object(mut document) = whole else { return Err(Error::internal("The document is not an object.")) };
    document.shift_remove("id");
    let content = document.shift_remove("content");
    let content = content.as_ref().and_then(Value::as_str).unwrap_or_default();
    let kind = document.shift_remove("kind").unwrap_or(Value::Null);
    if let Value::Object(origin) = origin {
        document.extend(origin);
    }
    let shown = match kind.as_str() {
        Some("image") => "(an image, not shown here)".to_owned(),
        Some("file") => "(a file, not shown here)".to_owned(),
        _ => start16(content, MOST_TEXT),
    };
    document.insert("kind".to_owned(), kind);
    document.insert("content".to_owned(), Value::String(shown));
    document.insert("truncated".to_owned(), json!(len16(content) > MOST_TEXT));
    let links = links.iter().map(|link| {
        let mut shown = only(link, &["target", "relation"]);
        shown["path"] = link.get("path").cloned().unwrap_or(Value::Null);
        shown
    });
    document.insert("links".to_owned(), links.collect());
    document.insert("linked_from".to_owned(), Value::Array(linked_from));
    // The conversations that nobody resolved, each with its answers.
    let open: HashSet<i32> =
        said.iter().filter(|one| one.parent.is_none() && one.resolved_at.as_deref().is_none_or(str::is_empty)).map(|one| one.id).collect();
    let comments = said.iter().filter(|one| open.contains(&one.parent.unwrap_or(one.id))).map(|one| {
        let mut shown = Map::new();
        shown.insert("id".to_owned(), json!(one.id));
        shown.insert("reply_to".to_owned(), json!(one.parent));
        shown.insert("author".to_owned(), json!(one.author));
        shown.insert("text".to_owned(), json!(one.text));
        if let Some(passage) = &one.passage {
            shown.insert("quote".to_owned(), json!(passage.quote));
        }
        shown.insert("created_at".to_owned(), json!(one.created_at));
        Value::Object(shown)
    });
    document.insert("comments".to_owned(), comments.collect());
    Ok(Value::Object(document))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::principals::Kind as Who;

    fn agent(role: Role, publish_under: &[&str], protected: &[&str]) -> Principal {
        let owned = |list: &[&str]| list.iter().map(|one| (*one).to_owned()).collect();
        Principal {
            id: 1,
            name: "agent".to_owned(),
            kind: Who::Agent,
            role,
            publish_under: owned(publish_under),
            protected: owned(protected),
        }
    }

    fn names(list: &str) -> Vec<String> {
        let list: Value = serde_json::from_str(list).expect("the list is JSON");
        list["tools"].as_array().expect("it has tools").iter().map(|tool| tool["name"].as_str().unwrap_or_default().to_owned()).collect()
    }

    #[test]
    fn shows_a_reader_no_tool_that_writes() {
        let reader = names(&list(&agent(Role::Reader, &[], &[]), false));
        assert_eq!(
            reader,
            [
                "about",
                "search",
                "list_documents",
                "read_document",
                "neighbors",
                "history",
                "read_revision",
                "recent_changes",
                "highlighted",
                "upkeep"
            ]
        );
        let proposer = names(&list(&agent(Role::Proposer, &[], &[]), false));
        assert_eq!(proposer[10..], ["writing_guide", "check", "propose_change", "comment", "get_change"]);
    }

    #[test]
    fn finds_for_an_agent_only_the_tools_of_its_role() {
        let reader = agent(Role::Reader, &[], &[]);
        assert!(matches!(find(&reader, "search"), Found::Tool(_)));
        for name in ["writing_guide", "check", "propose_change", "comment", "get_change", "nope", "", "Search"] {
            assert!(matches!(find(&reader, name), Found::Missing), "{name}");
        }
        assert!(matches!(find(&reader, "constructor"), Found::Disabled));
        assert!(matches!(find(&agent(Role::Proposer, &[], &[]), "propose_change"), Found::Tool(_)));
    }

    #[test]
    fn says_where_an_agent_publishes_alone() {
        assert_eq!(where_it_publishes(&agent(Role::Proposer, &[], &["rules/"])), "A person reviews it before anything changes.");
        assert_eq!(
            where_it_publishes(&agent(Role::Proposer, &["drafts", "notes/"], &[])),
            "You may set publish to true when every path is under drafts or notes/."
        );
        assert_eq!(
            where_it_publishes(&agent(Role::Proposer, &["drafts/"], &["decisions/", "rules/"])),
            "You may set publish to true when every path is under drafts/, and none is under decisions/ or rules/, which only some people change."
        );
    }
}
