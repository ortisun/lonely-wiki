//! The interpreter of JavaScript inside the server. Three things that a page needs have no
//! equal in Rust, so the libraries that the Node server used run here, in QuickJS, with no
//! Node: highlight.js colors a block of code, KaTeX draws a formula, and Mermaid says what is
//! wrong with a diagram (decision record 13, in `docs/decisions/`). Nothing else goes through
//! it: the Markdown of a page is read by `markdown`, in Rust.
//!
//! *   **One interpreter for each library, on a thread of its own.** A library is loaded the
//!     first time it is asked for and then kept, so a wiki that never checks a diagram never
//!     pays for Mermaid, which is the large one. Whoever asks waits for the answer without
//!     holding a worker of the server.
//! *   **Every call has a limit of time and every interpreter a limit of memory**
//!     ([`Limits`]). A call that passes one is stopped, and the answer is a plain one: the
//!     code without colors, the formula as KaTeX shows a wrong formula, and a problem that
//!     says that the diagram is too large to check.
//! *   **The answers are kept**, by the text that was asked, in caches bounded in bytes. An
//!     answer made because a limit was hit is kept for a minute only: a page that is read
//!     again does not keep the interpreter busy, and a formula that was unlucky on a busy
//!     machine is drawn again later.
//!
//! The scripts are built from `packages/engine` by `pnpm bundles`, and `build.rs` packs them
//! into the program. Nothing is read from the disk or the network when the server runs.
//!
//! ```no_run
//! # async fn show() {
//! use lonely_wiki_server::engine::Engine;
//!
//! let engine = Engine::new();
//! let colors = engine.color("let a = 1;", "js").await;
//! assert!(colors.contains("hljs-keyword"));
//! assert_eq!(engine.color("let a = 1;", "a language nobody knows").await, "");
//! assert!(engine.formula("a^2", false).await.starts_with("<span class=\"katex\">"));
//! assert_eq!(engine.diagram_problem("flowchart LR\n a --> b\n").await, None);
//! # }
//! ```

mod cache;
mod interpreter;

use std::collections::HashSet;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use cache::{Cache, key};
use interpreter::{Answer, Ask, Script, Worker};

use crate::state::{AppState, Part};

/// What stops a Mermaid diagram from being drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The code that Mermaid gives the error, `UNSUPPORTED_DIAGRAM` for one. A problem that
    /// the engine makes itself, for a diagram too large to check, has none.
    pub code: Option<String>,
    /// The message of the error.
    pub message: String,
}

/// The limits of one library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    /// How long one call may run before it is stopped. Loading the library is not counted.
    pub time: Duration,
    /// How many bytes the interpreter of the library may hold.
    pub memory: usize,
    /// How many bytes of answers are kept.
    pub kept: usize,
}

/// The limits of the engine. [`Limits::default`] has the ones of the server: they were chosen
/// from what the libraries need for the largest inputs that were measured, with room for a
/// machine several times slower (`docs/server-in-rust.md` has the figures).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// highlight.js: the colors of a block of code.
    pub code: Limit,
    /// KaTeX: a formula.
    pub formulas: Limit,
    /// Mermaid: the check of a diagram.
    pub diagrams: Limit,
    /// How long an answer that was made because a limit was hit is kept.
    pub again: Duration,
}

const MIB: usize = 1024 * 1024;

impl Default for Limits {
    fn default() -> Self {
        Self {
            code: Limit { time: Duration::from_secs(3), memory: 96 * MIB, kept: 8 * MIB },
            formulas: Limit { time: Duration::from_secs(2), memory: 64 * MIB, kept: 4 * MIB },
            diagrams: Limit { time: Duration::from_secs(3), memory: 128 * MIB, kept: MIB },
            again: Duration::from_secs(60),
        }
    }
}

/// One library: its interpreter and the answers that were kept.
struct Library<V> {
    worker: Worker,
    kept: Cache<V>,
}

impl<V: Clone + cache::Weigh> Library<V> {
    fn new(script: Script, limit: Limit) -> Self {
        Self { worker: Worker::new(script, limit.time, limit.memory), kept: Cache::new(limit.kept) }
    }
}

/// The three interpreters, each made at its first use and kept.
pub struct Engine {
    code: Library<String>,
    formulas: Library<String>,
    diagrams: Library<Option<Problem>>,
    again: Duration,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Engine").finish_non_exhaustive()
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Part for Engine {
    fn open(_state: &AppState) -> Self {
        Self::new()
    }
}

/// Every name and alias that highlight.js colors, in lower case, as `pnpm bundles` listed them.
static LANGUAGES: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| include_str!(concat!(env!("OUT_DIR"), "/languages.txt")).lines().filter(|line| !line.is_empty()).collect());

/// What a diagram's check says when it was stopped.
const TOO_LARGE_TO_CHECK: &str = "This diagram is too large to check. Divide it into smaller diagrams.";

/// What a formula that was stopped says, where KaTeX says what is wrong with a formula.
const TOO_LARGE_TO_DRAW: &str = "This formula is too large to draw.";

/// The engine of [`Engine::shared`].
static SHARED: LazyLock<Arc<Engine>> = LazyLock::new(|| Arc::new(Engine::new()));

impl Engine {
    /// An engine with the limits of the server. No interpreter is made until one is asked for.
    #[must_use]
    pub fn new() -> Self {
        Self::with_limits(Limits::default())
    }

    /// The one engine of the program, for whoever has no server to ask for its engine: a
    /// `Wiki` made without one, as a test makes it. The modules of JavaScript are loaded once
    /// for the whole program in the Node server, and this is the same.
    #[must_use]
    pub fn shared() -> Arc<Self> {
        Arc::clone(&SHARED)
    }

    /// An engine with other limits, as a test makes one to see a limit hit.
    #[must_use]
    pub fn with_limits(limits: Limits) -> Self {
        Self {
            code: Library::new(Script::Code, limits.code),
            formulas: Library::new(Script::Formulas, limits.formulas),
            diagrams: Library::new(Script::Diagrams, limits.diagrams),
            again: limits.again,
        }
    }

    /// The HTML of highlight.js for a block of code: the spans that color it. It is empty for
    /// a language that highlight.js does not know, and when the colors took too long or too
    /// much memory: the page then shows the code as it was written.
    pub async fn color(&self, code: &str, language: &str) -> String {
        // highlight.js looks for the name in lower case. A name that it does not know needs no
        // interpreter. A name with a letter outside ASCII is left for highlight.js to decide.
        if language.is_ascii() && !LANGUAGES.contains(language.to_ascii_lowercase().as_str()) {
            return String::new();
        }
        let key = key(&[language.as_bytes(), code.as_bytes()]);
        if let Some(kept) = self.code.kept.get(&key, Instant::now()) {
            return kept;
        }
        let asked = self.code.worker.ask(Ask::Color { code: code.to_owned(), language: language.to_owned() }).await;
        let (html, until) = match asked {
            Ok(Answer::Html(html)) => (html, None),
            _ => (String::new(), Some(Instant::now() + self.again)),
        };
        self.code.kept.put(key, html.clone(), until);
        html
    }

    /// The HTML of a formula, as the renderers of `@vscode/markdown-it-katex` write it: a
    /// formula in a line, or a block, `<p class="katex-block">`, with the line break after it.
    /// A formula that took too long or too much memory is shown as KaTeX shows a wrong one:
    /// its text in the color of an error, with the reason as its title.
    pub async fn formula(&self, tex: &str, block: bool) -> String {
        let key = key(&[&[u8::from(block)], tex.as_bytes()]);
        if let Some(kept) = self.formulas.kept.get(&key, Instant::now()) {
            return kept;
        }
        let asked = self.formulas.worker.ask(Ask::Formula { tex: tex.to_owned(), block }).await;
        let (html, until) = match asked {
            Ok(Answer::Html(html)) => (html, None),
            _ => (too_large_to_draw(tex, block), Some(Instant::now() + self.again)),
        };
        self.formulas.kept.put(key, html.clone(), until);
        html
    }

    /// What stops Mermaid from reading a diagram, or nothing. A diagram whose check took too
    /// long or too much memory has a problem that says so.
    pub async fn diagram_problem(&self, text: &str) -> Option<Problem> {
        let key = key(&[text.as_bytes()]);
        if let Some(kept) = self.diagrams.kept.get(&key, Instant::now()) {
            return kept;
        }
        let asked = self.diagrams.worker.ask(Ask::Problem { text: text.to_owned() }).await;
        let (problem, until) = match asked {
            Ok(Answer::Problem(problem)) => (problem, None),
            _ => (Some(Problem { code: None, message: TOO_LARGE_TO_CHECK.to_owned() }), Some(Instant::now() + self.again)),
        };
        self.diagrams.kept.put(key, problem.clone(), until);
        problem
    }
}

/// A formula that was not drawn, in the shape KaTeX gives a wrong formula.
fn too_large_to_draw(tex: &str, block: bool) -> String {
    let span = format!(r#"<span class="katex-error" title="{TOO_LARGE_TO_DRAW}" style="color:#cc0000">{}</span>"#, escape(tex));
    if block { format!("<p class=\"katex-block\">{span}</p>\n") } else { span }
}

/// The text of a formula as KaTeX escapes it.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#x27;"),
            other => escaped.push(other),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An engine whose formulas have 300 KiB of memory, where KaTeX does not even load, so
    /// that every formula hits a limit at once.
    fn starved(again: Duration) -> Engine {
        let mut limits = Limits { again, ..Limits::default() };
        limits.formulas.memory = 300 * 1024;
        Engine::with_limits(limits)
    }

    #[tokio::test]
    async fn keeps_an_answer_made_at_a_limit_for_a_short_time_only() {
        let engine = starved(Duration::from_secs(60));
        let stopped = engine.formula("a^2", false).await;
        assert_eq!(stopped, r#"<span class="katex-error" title="This formula is too large to draw." style="color:#cc0000">a^2</span>"#);
        let key = key(&[&[0], b"a^2"]);
        let now = Instant::now();
        assert_eq!(engine.formulas.kept.size().1, 1);
        assert_eq!(engine.formulas.kept.get(&key, now), Some(stopped));
        assert_eq!(engine.formulas.kept.get(&key, now + Duration::from_secs(61)), None);
        assert_eq!(engine.formulas.kept.size(), (0, 0));
    }

    #[tokio::test]
    async fn keeps_a_true_answer_for_as_long_as_there_is_room() {
        let engine = Engine::new();
        let drawn = engine.formula("a^2", true).await;
        assert!(drawn.starts_with(r#"<p class="katex-block"><span class="katex-display">"#), "{drawn}");
        let far = Instant::now() + Duration::from_secs(365 * 24 * 3600);
        assert_eq!(engine.formulas.kept.get(&key(&[&[1], b"a^2"]), far), Some(drawn));
        // In a line it is another answer, kept under another key.
        assert_eq!(engine.formulas.kept.get(&key(&[&[0], b"a^2"]), far), None);

        let colors = engine.color("let a = 1;", "js").await;
        assert_eq!(engine.code.kept.get(&key(&[b"js", b"let a = 1;"]), far), Some(colors));
        // A language that highlight.js does not know is answered without the interpreter, and nothing is kept.
        assert_eq!(engine.color("let a = 1;", "nothing-known").await, "");
        assert_eq!(engine.code.kept.size().1, 1);

        assert_eq!(engine.diagram_problem("flowchart LR\n a --> b\n").await, None);
        let wrong = engine.diagram_problem("flowchart LR\n a --> \n").await;
        assert!(
            wrong.as_ref().is_some_and(|problem| problem.code.as_deref() == Some("SYNTAX") && problem.message.contains("line 2, column 8")),
            "{wrong:?}"
        );
        assert_eq!(engine.diagrams.kept.get(&key(&[b"flowchart LR\n a --> \n"]), far), Some(wrong));
        assert_eq!(engine.diagrams.kept.size().1, 2);
    }

    #[tokio::test]
    async fn writes_a_formula_that_was_stopped_as_katex_writes_a_wrong_one() {
        let engine = starved(Duration::ZERO);
        assert_eq!(
            engine.formula("a < b & 'c' \"d\" > e", true).await,
            "<p class=\"katex-block\"><span class=\"katex-error\" title=\"This formula is too large to draw.\" style=\"color:#cc0000\">a &lt; b &amp; &#x27;c&#x27; &quot;d&quot; &gt; e</span></p>\n"
        );
    }

    #[test]
    fn is_shared_between_the_threads_of_the_server() {
        fn shared<T: Send + Sync + 'static>() {}
        shared::<Engine>();
    }

    #[test]
    fn knows_the_languages_of_highlight_js() {
        for name in ["js", "javascript", "ts", "rust", "c++", "html", "plaintext", "sh"] {
            assert!(LANGUAGES.contains(name), "{name}");
        }
        assert!(!LANGUAGES.contains("mermaid") && !LANGUAGES.contains(""));
        assert!(LANGUAGES.iter().all(|name| name.is_ascii() && name.to_ascii_lowercase() == *name));
    }
}
