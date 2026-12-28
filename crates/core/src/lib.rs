//! What a document of lonely-wiki says, without reading a file, a database or a network: the
//! kinds of document, the path of one, the links between them, what the index knows of each,
//! the diagrams written in the text of a page, the passages that a comment or a highlight
//! keeps, the day of a review, and what a page could gain while it is written.
//!
//! This crate is the Rust spelling of `packages/core`, which the screens keep using in the
//! browser. The two must answer the same: the cases in `fixtures/core/` are read by the tests
//! of both, so one cannot change without the other.
//!
//! ```
//! use lonely_wiki_core::{Kind, check_path, extract, kind_of};
//!
//! let path = check_path("/payments/Cycle.md").unwrap();
//! assert_eq!(kind_of(&path), Some(Kind::Page));
//! let found = extract(Kind::Page, &path, "# The cycle\n\nIt starts in [[Authorization]].\n");
//! assert_eq!(found.title, "The cycle");
//! assert_eq!(found.links[0].target, "Authorization");
//! ```

pub mod blocks;
pub mod extract;
pub mod js;
pub mod kinds;
pub mod links;
pub mod passages;
pub mod paths;
pub mod review;
pub mod rewrite;
pub mod suggest;
mod xml;
mod yaml;

pub use blocks::{BLOCK_KINDS, DiagramBlock, block_kind, diagram_block, diagram_blocks};
pub use extract::{Extraction, SplitPage, extract, files_of_story, split_page, without_code};
pub use kinds::{
    FILE_TYPES, IMAGE_TYPES, KINDS, Kind, KindInfo, MAX_BYTES, MAX_CONTENT, UnknownKind, extension_of, file_type, folder_of, image_type,
    is_bytes, kind_of, name_of,
};
pub use links::{Former, Link, Resolvable, Resolver, Sought, WikiLink, fold, links_in_text, parse_wiki_link, unique_links};
pub use passages::{MOST_QUOTE, Marked, Passage, Placed, Popular, Stretch, locate, passage_at, popular, squeeze};
pub use paths::check_path;
pub use review::{FRONT_MATTER, is_day, with_review};
pub use rewrite::{ReferenceChange, ReferenceNotice, ReferenceRewrite, RewriteError, RewriteErrorKind, RewriteInput, rewrite_references};
pub use suggest::{Advice, AdviceKind, MOST_PARAGRAPH, MOST_SENTENCE, Mention, Named, advice, mentions, paragraph_at};
pub use yaml::Value;
