//! What an agent needs to write each kind of document. Each example is checked by a test.
//!
//! Ports `apps/server/src/guides.ts`. The texts are long and must be the same bytes in both
//! servers, so they are not typed again: `node tools/guides.mjs` writes `guides/texts.rs` from
//! the TypeScript, and `apps/server/test/fixtures.test.ts` fails when the two differ. A new
//! kind of document gets its guide in `guides.ts`, and then the script is run.
//!
//! It has no address of its own. `mcp` gives a guide to the agent that asks for one.

mod texts;

use axum::Router;
use lonely_wiki_core::Kind;
use serde::Serialize;

use crate::state::AppState;

/// The addresses of this module: none. `apps/server/src/guides.ts` has no address.
pub fn routes() -> Router<AppState> {
    Router::new()
}

/// How one kind of document is written, with a document of that kind that the wiki takes.
/// As JSON it is `{"how": ..., "example": ...}`, the keys in the order of the TypeScript.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Guide {
    /// The rules of the kind, in a few sentences.
    pub how: &'static str,
    /// The content of a valid document: text, or base64 for an image and a file.
    pub example: &'static str,
}

/// The guide of a kind: `GUIDES[kind]` of the TypeScript.
///
/// ```
/// use lonely_wiki_core::Kind;
/// use lonely_wiki_server::guides::guide;
/// assert!(guide(Kind::Mermaid).example.starts_with("flowchart LR\n"));
/// assert!(guide(Kind::Image).how.contains("base64"));
/// ```
#[must_use]
pub const fn guide(kind: Kind) -> Guide {
    texts::of(kind)
}

/// Every kind with its guide, in the order in which `guides.ts` lists them: what
/// `Object.entries(GUIDES)` gives.
///
/// ```
/// use lonely_wiki_server::guides::guides;
/// assert_eq!(guides().map(|(kind, _)| kind.as_str()).collect::<Vec<_>>().join(" "), "page lonely-chart excalidraw mermaid drawio bpmn image file");
/// ```
pub fn guides() -> impl Iterator<Item = (Kind, Guide)> {
    texts::ORDER.into_iter().map(|kind| (kind, guide(kind)))
}
