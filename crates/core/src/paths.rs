//! The path of a document. Ports `packages/core/src/paths.ts`.

use std::sync::LazyLock;

use unicode_normalization::UnicodeNormalization;

use crate::js::{Pattern, len16, trim};
use crate::kinds::kind_of;

const MAX_PATH: usize = 400;

/// Characters that a link or a file system of some machine cannot hold.
static FORBIDDEN: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r#"[\u0000-\u001f\\:*?"<>|[\]#^]"#, ""));
static LEADING_SLASHES: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\/+", ""));

/// Checks the path of a document and gives it in its one spelling, or says what is wrong.
///
/// A path is relative, uses `/`, and never climbs out of the wiki, so it can be written to a
/// folder as it is.
///
/// # Errors
///
/// The problem, as a sentence for the person or the agent that sent the path.
///
/// ```
/// use lonely_wiki_core::check_path;
/// assert_eq!(check_path("/payments/Cycle.md"), Ok("payments/Cycle.md".to_owned()));
/// assert_eq!(check_path("../x.md").unwrap_err(), "The path `../x.md` has an empty part, or one that starts or ends with a dot or a space.");
/// ```
pub fn check_path(input: &str) -> Result<String, String> {
    let normal: String = input.nfc().collect();
    let path = LEADING_SLASHES.replace_first(trim(&normal), |_| String::new()).into_owned();
    if path.is_empty() {
        return Err("The path is empty.".to_owned());
    }
    if len16(&path) > MAX_PATH {
        return Err(format!("The path is longer than {MAX_PATH} characters."));
    }
    if FORBIDDEN.test(&path) {
        return Err(format!("The path `{path}` has a character that is not allowed: \\ : * ? \" < > | [ ] # ^"));
    }
    for part in path.split('/') {
        if part.is_empty() || part != trim(part) || part.starts_with('.') || part.ends_with('.') {
            return Err(format!("The path `{path}` has an empty part, or one that starts or ends with a dot or a space."));
        }
    }
    if kind_of(&path).is_none() {
        return Err(format!(
            "The path `{path}` needs an extension of a known kind, such as .md, .lcl, .excalidraw, .drawio, .bpmn or .mmd."
        ));
    }
    Ok(path)
}
