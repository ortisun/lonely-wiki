//! What an agent needs to write each kind of document. Each example is checked by a test.
//!
//! The texts are in `guides/texts.rs`, which people edit. A new kind of document gets its
//! guide there, with an example that the tests check.
//!
//! It has no address of its own. `mcp` gives a guide to the agent that asks for one.

mod texts;

use axum::Router;
use lonely_wiki_core::Kind;
use serde::Serialize;

use crate::state::AppState;

/// The addresses of this module: none. `mcp` gives the guides.
pub fn routes() -> Router<AppState> {
    Router::new()
}

/// How one kind of document is written, with a document of that kind that the wiki takes.
/// As JSON it is `{"how": ..., "example": ...}`, the keys in that order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Guide {
    /// The rules of the kind, in a few sentences.
    pub how: &'static str,
    /// The content of a valid document: text, or base64 for an image and a file.
    pub example: &'static str,
}

/// The guide of a kind.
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

/// Every kind with its guide, in the order of `guides/texts.rs`.
///
/// ```
/// use lonely_wiki_server::guides::guides;
/// assert_eq!(guides().map(|(kind, _)| kind.as_str()).collect::<Vec<_>>().join(" "), "page lonely-chart excalidraw mermaid drawio bpmn image file");
/// ```
pub fn guides() -> impl Iterator<Item = (Kind, Guide)> {
    texts::ORDER.into_iter().map(|kind| (kind, guide(kind)))
}
