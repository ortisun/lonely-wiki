//! Mermaid reads a diagram here only to say what is wrong with it. The browser draws it.
//!
//! This file is the place of `apps/server/src/mermaid.ts` in the Rust server. The parser of
//! Mermaid is JavaScript, so it runs in the interpreter of [`crate::engine`], the same
//! version of Mermaid that the screens draw with: what the server accepts, the browser draws.
//!
//! It has no address of its own. `wiki` asks it when a diagram or a page is saved.

use axum::Router;

use crate::engine::Engine;
use crate::state::AppState;

/// The addresses of this module: it has none.
pub fn routes() -> Router<AppState> {
    Router::new()
}

/// What Mermaid says of a text that names no kind of diagram it knows. Its own words name
/// packages of JavaScript, which mean nothing to whoever writes a diagram in the wiki.
const UNKNOWN: &str = "Mermaid does not know this diagram. The first line names the kind of diagram, such as `flowchart LR`, `sequenceDiagram` or `stateDiagram-v2`.";

/// What stops a Mermaid diagram from being drawn, or nothing. The library is loaded at the
/// first diagram, so a wiki without one never pays for it.
///
/// ```no_run
/// # async fn show() {
/// use lonely_wiki_server::engine::Engine;
/// use lonely_wiki_server::mermaid::mermaid_problem;
///
/// let engine = Engine::new();
/// assert_eq!(mermaid_problem(&engine, "flowchart LR\n a --> b\n").await, None);
/// let problem = mermaid_problem(&engine, "flowchart LR\n a --> \n").await.unwrap_or_default();
/// assert!(problem.contains("line 2, column 8"));
/// # }
/// ```
pub async fn mermaid_problem(engine: &Engine, text: &str) -> Option<String> {
    let problem = engine.diagram_problem(text).await?;
    Some(if problem.code.as_deref() == Some("UNSUPPORTED_DIAGRAM") { UNKNOWN.to_owned() } else { problem.message })
}
