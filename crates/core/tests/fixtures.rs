//! The cases that the Rust of this crate and the TypeScript of `packages/core` must answer in
//! the same way. They are in `fixtures/core/`, one file for each module, and the tests of both
//! languages read them (`packages/core/test/fixtures.test.ts` is the other reader), so the two
//! cannot come apart without a test failing.
//!
//! The TypeScript writes the expected answers while both exist. This test only reads them.

use std::fs;
use std::path::PathBuf;

use lonely_wiki_core::{
    BLOCK_KINDS, FILE_TYPES, Former, IMAGE_TYPES, KINDS, Kind, Link, MAX_BYTES, MAX_CONTENT, MOST_PARAGRAPH, MOST_QUOTE, MOST_SENTENCE,
    Marked, Named, Passage, Resolvable, Resolver, advice, check_path, extension_of, extract, files_of_story, fold, folder_of, is_bytes,
    is_day, kind_of, links_in_text, locate, mentions, name_of, paragraph_at, parse_wiki_link, passage_at, popular, split_page, squeeze,
    unique_links, with_review, without_code,
};
use lonely_wiki_core::{block_kind, diagram_block, diagram_blocks};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/core")
}

/// One argument of a case, read as the type that the function takes.
fn argument<T: DeserializeOwned>(args: &[Value], index: usize) -> T {
    let value = args.get(index).cloned().unwrap_or(Value::Null);
    serde_json::from_value(value.clone())
        .unwrap_or_else(|error| panic!("the argument {index} is not of the type that the call takes: {error}: {value}"))
}

/// A place of a text, which a case may give below zero or beyond what a number of Rust holds.
fn place(args: &[Value], index: usize) -> usize {
    let number = args.get(index).and_then(Value::as_f64).unwrap_or(0.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = number.clamp(0.0, 1.0e15) as usize;
    whole
}

fn text(args: &[Value], index: usize) -> String {
    argument(args, index)
}

fn to_json<T: serde::Serialize>(value: T) -> Value {
    serde_json::to_value(value).expect("the answer is written as JSON")
}

fn table(pairs: &[(&str, &str)]) -> Value {
    Value::Object(pairs.iter().map(|(key, value)| ((*key).to_owned(), json!(value))).collect())
}

/// Answers a case as the TypeScript does, through JSON.
fn call(name: &str, args: &[Value]) -> Value {
    match name {
        "constants" => json!({
            "KINDS": KINDS,
            "MAX_CONTENT": MAX_CONTENT,
            "MAX_BYTES": MAX_BYTES,
            "IMAGE_TYPES": table(&IMAGE_TYPES),
            "FILE_TYPES": table(&FILE_TYPES),
            "BLOCK_KINDS": BLOCK_KINDS,
            "MOST_QUOTE": MOST_QUOTE,
            "MOST_SENTENCE": MOST_SENTENCE,
            "MOST_PARAGRAPH": MOST_PARAGRAPH,
        }),
        "resolve" => {
            let resolver = Resolver::new(&argument::<Vec<Resolvable>>(args, 0), &argument::<Vec<Former>>(args, 1));
            to_json(resolver.resolve(&text(args, 2), &text(args, 3)))
        }
        "extensionOf" => json!(extension_of(&text(args, 0))),
        "kindOf" => to_json(kind_of(&text(args, 0))),
        "nameOf" => json!(name_of(&text(args, 0))),
        "folderOf" => json!(folder_of(&text(args, 0))),
        // The TypeScript takes any text here, and only two of them are bytes.
        "isBytes" => json!(is_bytes(args.first().and_then(Value::as_str).and_then(|kind| kind.parse::<Kind>().ok()))),
        "checkPath" => match check_path(&text(args, 0)) {
            Ok(path) => json!({ "path": path }),
            Err(problem) => json!({ "problem": problem }),
        },
        "parseWikiLink" => to_json(parse_wiki_link(&text(args, 0))),
        "linksInText" => to_json(links_in_text(&text(args, 0), &argument::<Option<String>>(args, 1).unwrap_or_else(|| "links".to_owned()))),
        "uniqueLinks" => to_json(unique_links(&argument::<Vec<Link>>(args, 0))),
        "fold" => json!(fold(&text(args, 0))),
        "isDay" => json!(is_day(&text(args, 0))),
        "withReview" => json!(with_review(&text(args, 0), argument::<Option<String>>(args, 1).as_deref())),
        "squeeze" => json!(squeeze(&text(args, 0))),
        "passageAt" => to_json(passage_at(&text(args, 0), place(args, 1), place(args, 2))),
        "locate" => to_json(locate(&text(args, 0), &argument::<Passage>(args, 1))),
        "popular" => to_json(popular(&argument::<Vec<Marked>>(args, 0), place(args, 1))),
        "extract" => to_json(extract(argument::<Kind>(args, 0), &text(args, 1), &text(args, 2))),
        "splitPage" => split_page(&text(args, 0)).to_json(),
        "withoutCode" => json!(without_code(&text(args, 0))),
        "filesOfStory" => json!(files_of_story(&text(args, 0))),
        "mentions" => to_json(mentions(&text(args, 0), &argument::<Vec<Named>>(args, 1), &text(args, 2))),
        "advice" => to_json(advice(&text(args, 0), &argument::<Vec<Named>>(args, 1), &text(args, 2))),
        "paragraphAt" => json!(paragraph_at(&text(args, 0), place(args, 1))),
        "blockKind" => to_json(block_kind(&text(args, 0))),
        "diagramBlocks" => to_json(diagram_blocks(&text(args, 0))),
        "diagramBlock" => json!(diagram_block(argument::<Kind>(args, 0), &text(args, 1))),
        other => panic!("no call named {other}"),
    }
}

/// Whether two values of JSON are the same for JavaScript, where every number is a double.
fn same(expected: &Value, answered: &Value) -> bool {
    match (expected, answered) {
        (Value::Number(one), Value::Number(other)) => one.as_f64() == other.as_f64(),
        (Value::Array(one), Value::Array(other)) => one.len() == other.len() && one.iter().zip(other).all(|(one, other)| same(one, other)),
        (Value::Object(one), Value::Object(other)) => {
            one.len() == other.len() && one.iter().all(|(key, value)| other.get(key).is_some_and(|other| same(value, other)))
        }
        (one, other) => one == other,
    }
}

/// What a library says about a text that it cannot read is not the same in two languages. A
/// problem that ends in `*` in a file is compared up to there.
fn loosen(expected: &Value, mut answered: Value) -> Value {
    let one = |pattern: Option<&Value>, problem: &Value| -> Value {
        match (pattern.and_then(Value::as_str), problem.as_str()) {
            (Some(pattern), Some(problem)) if pattern.ends_with('*') && problem.starts_with(&pattern[..pattern.len() - 1]) => {
                json!(pattern)
            }
            _ => problem.clone(),
        }
    };
    let (Value::Object(wanted), Value::Object(given)) = (expected, &mut answered) else { return answered };
    if let (Some(Value::Array(patterns)), Some(Value::Array(problems))) = (wanted.get("problems"), given.get_mut("problems")) {
        for (index, problem) in problems.iter_mut().enumerate() {
            *problem = one(patterns.get(index), problem);
        }
    }
    if let Some(problem) = given.get_mut("problem") {
        *problem = one(wanted.get("problem"), problem);
    }
    answered
}

#[test]
fn answers_every_case_as_the_typescript_does() {
    let mut files: Vec<PathBuf> =
        fs::read_dir(folder()).expect("fixtures/core is there").filter_map(|entry| entry.ok().map(|entry| entry.path())).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "json"));
    files.sort();
    assert!(files.len() >= 8, "fixtures/core holds a file for each module");
    let mut wrong: Vec<String> = Vec::new();
    let mut cases = 0;
    for file in files {
        let fixture: Value = serde_json::from_str(&fs::read_to_string(&file).expect("a fixture is read")).expect("a fixture is JSON");
        for case in fixture["cases"].as_array().expect("a fixture has cases") {
            cases += 1;
            let (name, called) = (case["name"].as_str().unwrap_or_default(), case["call"].as_str().unwrap_or_default());
            let args = case["args"].as_array().cloned().unwrap_or_default();
            let answered = loosen(&case["expected"], call(called, &args));
            if !same(&case["expected"], &answered) {
                wrong.push(format!(
                    "{}: {called}: {name}\n  expected {}\n  answered {answered}",
                    file.file_name().unwrap_or_default().to_string_lossy(),
                    case["expected"]
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {cases} cases differ from the TypeScript:\n{}", wrong.len(), wrong.join("\n"));
    assert!(cases >= 500, "the fixtures hold the cases of every module");
}
