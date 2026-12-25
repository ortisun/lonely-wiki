//! The words that carry the subject of a text: what the wiki searches for, to show the
//! documents close to what a person writes. No model reads the text. The words that are in
//! every text are left out, and the ones written most come first.
//!
//! Ports `apps/server/src/related.ts`. [`keywords`] is built, and `wiki` searches with it.
//!
//! The address that this module owns, as `apps/server/src/app.ts` declares it:
//!
//! *   `POST /api/related`, for a proposer: the documents close to a text that is being written
//!     at a path, among those that who asks may read. It is a POST because a paragraph does not
//!     fit in an address. The path is at most 1,000 characters and the text 20,000.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use axum::Router;
use axum::response::Response;
use axum::routing::post;
use lonely_wiki_core::fold;
use lonely_wiki_core::js::{Pattern, len16};
use serde::Deserialize;

use crate::db::json_answer;
use crate::errors::Result;
use crate::input::{Input, object, string};
use crate::principals::{Role, require_role};
use crate::state::AppState;
use crate::view::View;

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new().route("/api/related", post(related))
}

#[derive(Deserialize)]
struct Written {
    path: String,
    text: String,
}

/// `POST /api/related`: what the wiki has that is close to a text being written.
async fn related(view: View, input: Input) -> Result<Response> {
    require_role(view.user(), Role::Proposer)?;
    let Written { path, text } = input.read(&object([("path", string().max(1000)), ("text", string().max(20_000))]))?;
    Ok(json_answer(&view.related(&text, &path, None).await?))
}

/// How many words are asked for: more would find every document of a small wiki.
pub const MOST_KEYWORDS: usize = 12;

// The words of English and of Portuguese that say nothing of a subject. A short list on
// purpose: the search engine drops the rest by itself, and a word wrongly here is a subject
// that nobody finds.
static COMMON: LazyLock<HashSet<String>> = LazyLock::new(|| {
    "
a about after all also an and any are as at be because been before but by can could did do does each for from had has have he her
here his how if in into is it its may more most must no not of on one only or other our out see she should so some such than that
the their them then there these they this those to under up was we were what when where which who why will with would you your
à ao aos as às com como da das de dela dele do dos e é ela ele em entre era essa esse esta está estão este eu foi há isso isto já
la lhe mais mas me mesmo na nas não nem no nos nós o os ou para pela pelas pelo pelos por porque quando que quem se sem ser seu
seus são só sua suas também tem têm ter um uma umas uns você
"
    .split_whitespace()
    .map(fold)
    .collect()
});

// What is not prose: a fence of code, a span of code, an address, the target of a link, a tag.
static FENCE: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new(r"^( {0,3})(`{3,}|~{3,})[^\n]*\n[\s\S]*?(?:^ {0,3}\2[`~]*[ \t]*$|$(?![\s\S]))", "gm"));
static CODE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(`+)(?!`)[\s\S]*?[^`]\1(?!`)", "g"));
static ADDRESS: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\b(?:https?:\/\/|www\.)\S+", "g"));
static TARGET: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\]\([^)\n]*\)", "g"));
static TAG: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"<[^>\n]+>", "g"));
static WORD: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\p{L}[\p{L}\p{N}]*", "gu"));

/// A word of a text, as it was first written, with how many times and where.
struct Counted {
    word: String,
    count: usize,
    first: usize,
}

/// The words of a text that carry its subject, the most written first and then in the order
/// of the text, at most [`MOST_KEYWORDS`]. Code, addresses and the marks of Markdown are
/// not words. Each word is letters and digits only, so it is safe inside a search.
///
/// ```
/// use lonely_wiki_server::related::keywords;
/// let text = "The settlement is when the banks pay. A settlement is final, and the bank knows it.";
/// assert_eq!(keywords(text), ["settlement", "banks", "pay", "final", "bank", "knows"]);
/// assert_eq!(keywords("See `settle()` at https://example.com/x and [[Clearing|the clearing]] of **cards**."), ["clearing", "cards"]);
/// ```
#[must_use]
pub fn keywords(text: &str) -> Vec<String> {
    let space = |_: &_| " ".to_owned();
    let prose = FENCE.replace_all(text, space);
    let prose = CODE.replace_all(&prose, space);
    let prose = ADDRESS.replace_all(&prose, space);
    let prose = TARGET.replace_all(&prose, space);
    let prose = TAG.replace_all(&prose, space);
    // The words in the order in which each was first written, and where each is in that list.
    let mut counts: Vec<Counted> = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    for (at, found) in WORD.all(&prose).iter().enumerate() {
        let word = found.whole();
        let key = fold(word);
        // A word is as long as JavaScript counts it.
        if len16(&key) < 3 || COMMON.contains(&key) {
            continue;
        }
        if let Some(place) = known.get(&key) {
            counts[*place].count += 1;
        } else {
            known.insert(key, counts.len());
            counts.push(Counted { word: word.to_lowercase(), count: 1, first: at + 1 });
        }
    }
    counts.sort_by(|one, other| other.count.cmp(&one.count).then(one.first.cmp(&other.first)));
    counts.truncate(MOST_KEYWORDS);
    counts.into_iter().map(|counted| counted.word).collect()
}
