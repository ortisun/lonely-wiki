//! The interpreter of JavaScript inside the server: the colors of code, formulas, and the
//! limits that stop a call. `fixtures/engine/` holds what the same libraries answer in Node,
//! written by `node tools/fixtures/engine.mjs`, and the interpreter must answer the same
//! bytes. The diagrams are in `tests/mermaid.rs`.
//!
//! `colors_code_and_draws_formulas_as_the_page_of_the_node_test_expects` is the part about code
//! and formulas of a test that the Node server had, "colors code, draws formulas, numbers the
//! notes and shows the tasks of a page". What it asked of the Markdown is in `tests/markdown.rs`.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use lonely_wiki_server::engine::{Engine, Limit, Limits};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// One engine for the tests that compare answers, so that each library is loaded once.
static ENGINE: LazyLock<Engine> = LazyLock::new(Engine::new);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn json(path: &str) -> Value {
    let text = std::fs::read_to_string(root().join(path)).unwrap_or_else(|error| panic!("{path} is not read: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{path} is not JSON: {error}"))
}

fn sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// A long text cut for a message.
fn short(text: &str) -> String {
    if text.chars().count() <= 300 {
        text.to_owned()
    } else {
        format!(
            "{}…{}",
            text.chars().take(200).collect::<String>(),
            text.chars().rev().take(80).collect::<String>().chars().rev().collect::<String>()
        )
    }
}

/// Whether an answer is the one a fixture kept, in full or as its fingerprint.
fn same(kept: &Value, answer: &str) -> bool {
    match kept.get("html").and_then(Value::as_str) {
        Some(html) => html == answer,
        None => kept["sha256"].as_str() == Some(&sha256(answer)) && kept["bytes"].as_u64() == Some(answer.len() as u64),
    }
}

/// What a fixture kept, for a message.
fn expected(kept: &Value) -> String {
    kept.get("html").and_then(Value::as_str).map_or_else(|| format!("{} bytes with the SHA-256 {}", kept["bytes"], kept["sha256"]), short)
}

fn fail(what: &str, all: usize, wrong: &[String]) {
    assert!(
        wrong.is_empty(),
        "{} of {all} {what} differ from Node. The first:\n{}",
        wrong.len(),
        wrong.iter().take(8).cloned().collect::<Vec<_>>().join("\n")
    );
}

#[tokio::test]
async fn draws_every_formula_as_katex_does_in_node() {
    let fixture = json("fixtures/engine/formulas.json");
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() > 4000, "{}", cases.len());
    let mut wrong = Vec::new();
    for case in cases {
        let (name, tex, block) = (case["name"].as_str().unwrap(), case["tex"].as_str().unwrap(), case["block"].as_bool().unwrap());
        let answer = ENGINE.formula(tex, block).await;
        // How deep a formula nests depends on the stack of whoever runs KaTeX. Such a case says
        // which of the answers that exist the interpreter must give: the formula drawn, the
        // formula stopped when the stack ends, either of the two where Node and the interpreter
        // differ, or the answer of the limit of time where the interpreter is too slow to
        // reach the end of its stack.
        let agrees = match case.get("rust").and_then(Value::as_str) {
            None => same(case, &answer),
            Some("drawn") => same(&case["drawn"], &answer),
            Some("stopped") => same(&case["stopped"], &answer),
            Some("limit") => answer.starts_with(TOO_LARGE_TO_DRAW),
            Some(_) => same(&case["drawn"], &answer) || same(&case["stopped"], &answer),
        };
        if !agrees {
            let node = if case.get("rust").is_some() {
                format!("drawn: {}, stopped: {}", expected(&case["drawn"]), expected(&case["stopped"]))
            } else {
                expected(case)
            };
            wrong.push(format!("{name}\n  node: {node}\n  rust: {}", short(&answer)));
        }
    }
    fail("formulas", cases.len(), &wrong);
}

#[tokio::test]
async fn colors_every_block_of_code_as_highlight_js_does_in_node() {
    let fixture = json("fixtures/engine/code.json");
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() > 1300, "{}", cases.len());
    let mut wrong = Vec::new();
    for case in cases {
        let code = case
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or_else(|| fixture["samples"][case["sample"].as_str().unwrap()].as_str().unwrap());
        let answer = ENGINE.color(code, case["language"].as_str().unwrap()).await;
        if !same(case, &answer) {
            wrong.push(format!("{}\n  node: {}\n  rust: {}", case["name"], expected(case), short(&answer)));
        }
    }
    fail("blocks of code", cases.len(), &wrong);
}

#[tokio::test]
async fn colors_code_and_draws_formulas_as_the_page_of_the_node_test_expects() {
    // "colors code, draws formulas, numbers the notes and shows the tasks of a page".
    let code = ENGINE.color("const a: string = \"<script>\"; // why\n", "ts").await;
    assert!(code.contains(r#"<span class="hljs-keyword">const</span>"#), "{code}");
    assert!(code.contains(r#"<span class="hljs-comment">// why</span>"#), "{code}");
    assert!(code.contains("&lt;script&gt;") && !code.contains("<script"), "{code}");
    // A language that highlight.js does not know has no colors: the page shows the code as written.
    assert_eq!(ENGINE.color("<b>plain</b>\n", "nothing-known").await, "");
    assert_eq!(ENGINE.color("<b>plain</b>\n", "").await, "");

    assert!(ENGINE.formula("a^2", false).await.starts_with(r#"<span class="katex">"#));
    let block = ENGINE.formula("\\frac{1}{2}\n", true).await;
    assert!(block.starts_with(r#"<p class="katex-block"><span class="katex-display">"#) && block.ends_with("</p>\n"), "{block}");
    // A formula that is wrong, or that asks for a link or a script, is shown and does nothing.
    for tex in ["\\href{javascript:alert(1)}{x}", "\\frac{", "\\htmlData{onclick=1}{x}"] {
        let hostile = ENGINE.formula(tex, false).await;
        for refused in ["<a ", " href=", " onclick=", "data-", "<script"] {
            assert!(!hostile.contains(refused), "{tex}: {hostile}");
        }
    }
}

#[test]
fn runs_the_mermaid_and_the_katex_of_the_screens() {
    // The browser draws the diagram that the server checked, and styles the formula that the
    // server drew: the scripts inside the server hold the versions that the screens load.
    let inside = json("packages/engine/dist/versions.json");
    let version = |script: &str, name: &str| -> String {
        let found: Vec<&str> =
            inside[script].as_array().unwrap().iter().filter_map(|one| one.as_str()?.strip_prefix(&format!("{name}@"))).collect();
        assert_eq!(found.len(), 1, "the script {script} holds {name} {found:?}");
        found[0].to_owned()
    };
    let screens = json("apps/web/package.json");
    assert_eq!(
        version("mermaid", "mermaid"),
        screens["dependencies"]["mermaid"].as_str().unwrap(),
        "Mermaid in the server and in the screens"
    );
    assert_eq!(version("katex", "katex"), screens["dependencies"]["katex"].as_str().unwrap(), "KaTeX in the server and in the screens");
    // The fixtures are the answers of the same libraries: each file names the version that
    // `node tools/fixtures/engine.mjs` asked, which is the one inside the script.
    for (file, script, name) in [
        ("diagrams", "mermaid", "mermaid"),
        ("code", "hljs", "highlight.js"),
        ("formulas", "katex", "katex"),
        ("formulas", "katex", "@vscode/markdown-it-katex"),
    ] {
        let made = json(&format!("fixtures/engine/{file}.json"))["made"].as_str().unwrap().to_owned();
        let asked = format!("{name} {}", version(script, name));
        assert!(
            made.contains(&asked),
            "fixtures/engine/{file}.json was not made from {asked}. Run `node tools/fixtures/engine.mjs`: {made}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn answers_many_who_ask_at_once() {
    let engine = std::sync::Arc::new(Engine::new());
    let mut asked = Vec::new();
    for number in 0..60 {
        let engine = std::sync::Arc::clone(&engine);
        asked.push(tokio::spawn(async move {
            let formula = engine.formula(&format!("x_{{{number}}}^2"), number % 2 == 0).await;
            let code = engine.color(&format!("let a{number} = {number};"), "js").await;
            (formula, code)
        }));
    }
    for (number, one) in asked.into_iter().enumerate() {
        let (formula, code) = one.await.unwrap();
        assert_eq!(formula, ENGINE.formula(&format!("x_{{{number}}}^2"), number % 2 == 0).await);
        assert_eq!(code, format!(r#"<span class="hljs-keyword">let</span> a{number} = <span class="hljs-number">{number}</span>;"#));
    }
}

// ---------------------------------------------------------------------------------------------
// The limits. The Node server had none: a long block of code held the whole server.
// ---------------------------------------------------------------------------------------------

const MIB: usize = 1024 * 1024;

/// The limits of the server, with other ones for one library and nothing kept after a stop,
/// so that a test asks again at once.
fn limits(change: impl FnOnce(&mut Limits)) -> Engine {
    let mut limits = Limits { again: Duration::ZERO, ..Limits::default() };
    change(&mut limits);
    Engine::with_limits(limits)
}

/// A TypeScript file of many lines.
fn long_code(lines: usize) -> String {
    (0..lines).fold(String::new(), |mut code, line| {
        let _ = writeln!(code, "export const value{line}: Array<string | number> = [{line}, \"{line}\"]; // the line {line}");
        code
    })
}

fn fractions(count: usize) -> String {
    (0..count).map(|index| format!("\\frac{{x_{{{index}}}}}{{{}}}", index + 1)).collect::<Vec<_>>().join(" + ")
}

const TOO_LARGE_TO_DRAW: &str = r#"<span class="katex-error" title="This formula is too large to draw." style="color:#cc0000">"#;

#[tokio::test]
async fn stops_code_that_takes_too_long_and_shows_it_without_colors() {
    let engine = limits(|limits| limits.code.time = Duration::from_millis(250));
    let long = long_code(40_000);
    let started = Instant::now();
    assert_eq!(engine.color(&long, "typescript").await, "");
    assert!(started.elapsed() < Duration::from_secs(20), "stopped after {:?}", started.elapsed());
    // The interpreter answers again, and as a new one does. A machine that is busy with other
    // tests may stop a short call too, so the question is asked a few times, each with another text.
    let mut colored = false;
    for attempt in 0..8 {
        let code = format!("const a{attempt}: string = \"{attempt}\";\nlet b = a{attempt} ?? null;\n");
        let answer = engine.color(&code, "typescript").await;
        if !answer.is_empty() {
            assert_eq!(answer, ENGINE.color(&code, "typescript").await);
            colored = true;
            break;
        }
    }
    assert!(colored, "the interpreter did not color a short block after a long one was stopped");
}

#[tokio::test]
async fn stops_a_formula_that_takes_too_long_and_shows_it_as_a_wrong_formula() {
    let engine = limits(|limits| limits.formulas.time = Duration::from_millis(250));
    let long = fractions(12_000);
    let stopped = engine.formula(&long, false).await;
    assert!(stopped.starts_with(TOO_LARGE_TO_DRAW) && stopped.ends_with("</span>"), "{}", short(&stopped));
    let block = engine.formula("a <b> & 'c' \"d\" ".repeat(60_000).as_str(), true).await;
    assert!(
        block.starts_with(&format!("<p class=\"katex-block\">{TOO_LARGE_TO_DRAW}a &lt;b&gt; &amp; &#x27;c&#x27; &quot;d&quot; ")),
        "{}",
        short(&block)
    );
    assert!(block.ends_with("</span></p>\n"), "{}", short(&block));
    let mut drawn = false;
    for attempt in 0..8 {
        let tex = format!("\\sqrt{{x_{attempt}}} + \\frac{{1}}{{{attempt}}}");
        let answer = engine.formula(&tex, false).await;
        if !answer.contains("katex-error") {
            assert_eq!(answer, ENGINE.formula(&tex, false).await);
            drawn = true;
            break;
        }
    }
    assert!(drawn, "the interpreter did not draw a short formula after a long one was stopped");
}

#[tokio::test]
async fn stops_what_takes_too_much_memory_and_answers_again() {
    // The colors of 3 MiB of code do not fit in 8 MiB with highlight.js itself.
    let engine = limits(|limits| limits.code.memory = 8 * MIB);
    assert_eq!(engine.color(&long_code(40_000), "typescript").await, "");
    let code = "let a = 1;";
    assert_eq!(engine.color(code, "js").await, ENGINE.color(code, "js").await);
    assert!(!engine.color(code, "js").await.is_empty());

    // A formula of 12,000 fractions does not fit in 8 MiB with KaTeX itself.
    let engine = limits(|limits| limits.formulas.memory = 8 * MIB);
    let stopped = engine.formula(&fractions(12_000), false).await;
    assert!(stopped.starts_with(TOO_LARGE_TO_DRAW), "{}", short(&stopped));
    assert_eq!(engine.formula("a^2", false).await, ENGINE.formula("a^2", false).await);
}

#[tokio::test]
async fn answers_plainly_when_an_interpreter_cannot_start() {
    // With less memory than a library needs to load, nothing is colored or drawn, and nothing fails.
    let small = Limit { time: Duration::from_secs(5), memory: MIB / 2, kept: MIB };
    let engine = Engine::with_limits(Limits { code: small, formulas: small, diagrams: small, again: Duration::ZERO });
    for _ in 0..3 {
        assert_eq!(engine.color("let a = 1;", "js").await, "");
        assert_eq!(engine.formula("a", false).await, format!("{TOO_LARGE_TO_DRAW}a</span>"));
    }
}
