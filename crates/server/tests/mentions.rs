//! A person named with `@` in a comment: the first two tests of "a mention" in
//! `apps/server/test/highlights.test.ts`, and the cases of `fixtures/server/mentions.json`.
//!
//! The file was made by running `mentioned` and `markMentions` of
//! `apps/server/src/mentions.ts` in Node on 300 texts and 300 pieces of HTML put together by
//! chance: names in every case, names inside others, the address of an email, spans of code,
//! links, tags that are not closed, and letters that are two units for JavaScript.
//! `apps/server/test/fixtures.test.ts` writes it and says how. The third test, which tells the
//! person named, waits for `notices` and `comments`, as `docs/server-in-rust.md` lists.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

use std::path::PathBuf;

use lonely_wiki_server::mentions::{mark_mentions, mentioned};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Fixture {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    call: String,
    args: (String, Vec<String>),
    expected: Value,
}

fn fixture() -> Fixture {
    let folder = std::env::var("SERVER_FIXTURES")
        .map_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/server"), PathBuf::from);
    serde_json::from_str(&std::fs::read_to_string(folder.join("mentions.json")).unwrap()).unwrap()
}

struct Person {
    id: i32,
    name: &'static str,
}

#[test]
fn is_the_longest_name_after_an_at_whatever_its_case() {
    let people = [Person { id: 1, name: "Ana" }, Person { id: 2, name: "Ana Lima" }, Person { id: 3, name: "Caio Sá" }];
    let ids = |text: &str| mentioned(text, &people, |person| person.name).iter().map(|person| person.id).collect::<Vec<_>>();
    assert_eq!(ids("@ana lima and @Caio Sá, see this. (@Ana) @Anabela mail@Ana.com `@Ana`"), [2, 3, 1]);
    assert!(ids("nobody here, ana@example.com").is_empty());
}

#[test]
fn is_marked_in_the_text_that_is_shown_outside_code_and_links() {
    assert_eq!(
        mark_mentions("<p>@Ana Lima: see <a href=\"/x\">@Ana</a> and <code>@Ana</code>, @Caio Sá.</p>", &["Ana", "Ana Lima", "Caio Sá"]),
        "<p><span class=\"mention\">@Ana Lima</span>: see <a href=\"/x\">@Ana</a> and <code>@Ana</code>, <span class=\"mention\">@Caio Sá</span>.</p>"
    );
    assert_eq!(mark_mentions("<p>@R&amp;D team</p>", &["R&D"]), "<p><span class=\"mention\">@R&amp;D</span> team</p>");
}

#[test]
fn finds_and_marks_every_case_as_the_typescript_does() {
    let cases = fixture().cases;
    assert!(cases.len() >= 600, "the file holds the cases");
    for Case { name, call, args: (text, names), expected } in &cases {
        let answered = match call.as_str() {
            // A person is known by their place in the list, since two may have one name.
            "mentioned" => {
                let people: Vec<(usize, &String)> = names.iter().enumerate().collect();
                json!(mentioned(text, &people, |(_, name)| name.as_str()).iter().map(|(at, _)| *at).collect::<Vec<_>>())
            }
            "markMentions" => json!(mark_mentions(text, names)),
            other => panic!("no call named {other}"),
        };
        assert_eq!(&answered, expected, "{call}: {name}: {text:?} with {names:?}");
    }
    println!("{} texts name and mark the same people as the TypeScript", cases.len());
}
