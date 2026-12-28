//! The links between documents: `[[target]]`, `[[target|label]]`, `[[target#heading]]`, and
//! `![[target]]` to embed. Ports `packages/core/src/links.ts`.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::js::{Pattern, trim};

/// A link from a document, as its text writes it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Link {
    /// What the link names, before anything finds a document for it.
    pub target: String,
    /// `links`, `embeds`, `draws` for a file that a story shows, or the name of a typed
    /// relation of the front matter.
    pub relation: String,
}

/// What is between `[[` and `]]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WikiLink {
    /// The document that the link names. Empty for a link to a heading of the same page.
    pub target: String,
    /// The heading after `#`, or the empty text.
    pub heading: String,
    /// The words that show: after `|`, or else the target, or else the heading.
    pub label: String,
}

static INNER: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^([^[\]|#\n]*)(?:#([^[\]|\n]*))?(?:\|([^[\]\n]*))?$", ""));
static LINKS: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(!?)\[\[([^[\]\n]+)\]\]", "g"));
static LEADING_SLASHES: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\/+", ""));

/// Reads what is between `[[` and `]]`, or nothing when it is not a link.
///
/// ```
/// use lonely_wiki_core::parse_wiki_link;
/// let link = parse_wiki_link("Authorization#Rules|the rules").unwrap();
/// assert_eq!((link.target.as_str(), link.heading.as_str(), link.label.as_str()), ("Authorization", "Rules", "the rules"));
/// assert!(parse_wiki_link("|only a label").is_none());
/// ```
#[must_use]
pub fn parse_wiki_link(inner: &str) -> Option<WikiLink> {
    let found = INNER.first(inner)?;
    let target = trim(found.group(1));
    let heading = trim(found.group(2));
    if target.is_empty() && heading.is_empty() {
        return None;
    }
    let label = trim(found.group(3));
    let label = if !label.is_empty() {
        label
    } else if !target.is_empty() {
        target
    } else {
        heading
    };
    Some(WikiLink { target: target.to_owned(), heading: heading.to_owned(), label: label.to_owned() })
}

/// Every `[[link]]` in a piece of text. `relation` names a link that is not an embed: `links`
/// in the text of a document, or the key of the front matter that holds it.
///
/// ```
/// use lonely_wiki_core::links_in_text;
/// let links = links_in_text("[[a]] ![[b.lcl]] [[#here]]", "links");
/// assert_eq!(links.len(), 2);
/// assert_eq!((links[1].target.as_str(), links[1].relation.as_str()), ("b.lcl", "embeds"));
/// ```
#[must_use]
pub fn links_in_text(text: &str, relation: &str) -> Vec<Link> {
    let mut links = Vec::new();
    for found in LINKS.all(text) {
        let Some(link) = parse_wiki_link(found.group(2)) else { continue };
        if link.target.is_empty() {
            continue;
        }
        let relation = if found.group(1).is_empty() { relation } else { "embeds" };
        links.push(Link { target: link.target, relation: relation.to_owned() });
    }
    links
}

/// One entry for each target and relation, in the order of the first appearance.
///
/// ```
/// use lonely_wiki_core::{links_in_text, unique_links};
/// assert_eq!(unique_links(&links_in_text("[[a]] [[a]] ![[a]]", "links")).len(), 2);
/// ```
#[must_use]
pub fn unique_links(links: &[Link]) -> Vec<Link> {
    let mut seen = HashSet::new();
    links.iter().filter(|link| seen.insert((link.relation.as_str(), link.target.as_str()))).cloned().collect()
}

/// A document as a link finds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolvable {
    /// The number of the document.
    pub id: i32,
    /// Its path now.
    pub path: String,
    /// Its title.
    pub title: String,
}

impl Resolvable {
    /// The names that a link finds the document by when no path answers it, folded: the name
    /// of its file, that name without `.md`, and its title.
    ///
    /// ```
    /// use lonely_wiki_core::Resolvable;
    /// let document = Resolvable { id: 1, path: "trade/Ação.md".into(), title: "The cycle".into() };
    /// assert_eq!(document.names(), ["acao.md", "acao", "the cycle"]);
    /// ```
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        let name = self.path.rfind('/').map_or(self.path.as_str(), |slash| &self.path[slash + 1..]);
        let mut names = vec![fold(name)];
        if let Some(without) = name.strip_suffix(".md") {
            names.push(fold(without));
        }
        names.push(fold(&self.title));
        names
    }
}

/// A path that a document had before it moved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Former {
    /// The path of before.
    pub path: String,
    /// The number of the document that had it.
    pub id: i32,
}

/// Text as it is compared: without accents, in lower case.
///
/// ```
/// use lonely_wiki_core::fold;
/// assert_eq!(fold("Liquidação"), "liquidacao");
/// ```
#[must_use]
pub fn fold(text: &str) -> String {
    text.nfd().filter(|character| !is_combining_mark(*character)).collect::<String>().to_lowercase()
}

/// Where a link looks for its document: the paths it tries, in their order, and the name it
/// is compared with when no document is at any of them. [`Resolver::resolve`] reads the
/// documents with it, and whoever reads only some documents of a wiki asks for these.
///
/// ```
/// use lonely_wiki_core::Sought;
/// let sought = Sought::of(" /Ação ", "trade/x.md").unwrap();
/// assert_eq!(sought.wanted, "acao");
/// assert_eq!(sought.candidates, ["trade/acao", "trade/acao.md", "acao", "acao.md"]);
/// assert!(Sought::of(" // ", "x.md").is_none());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sought {
    /// The target as it is compared: without the spaces around it and the slashes before
    /// it, folded. A document is found by it when only one has it as its name or its title.
    pub wanted: String,
    /// The folded paths that are tried: beside the source, there with `.md`, from the root,
    /// and from the root with `.md`.
    pub candidates: [String; 4],
}

impl Sought {
    /// What a link written in `source_path` looks for, or nothing when its target is empty.
    #[must_use]
    pub fn of(target: &str, source_path: &str) -> Option<Self> {
        let wanted = fold(&LEADING_SLASHES.replace_first(trim(target), |_| String::new()));
        if wanted.is_empty() {
            return None;
        }
        let folder = source_path.rfind('/').map_or_else(String::new, |slash| fold(&source_path[..=slash]));
        let candidates = [format!("{folder}{wanted}"), format!("{folder}{wanted}.md"), wanted.clone(), format!("{wanted}.md")];
        Some(Self { wanted, candidates })
    }
}

/// Finds the document a target names. In order: the path beside the source, the path from the
/// root, a former path, a name or title that only one document has. A name that two documents
/// share resolves to neither, because a guess would change when a third one arrives.
///
/// ```
/// use lonely_wiki_core::{Former, Resolvable, Resolver};
/// let documents = [
///     Resolvable { id: 1, path: "payments/Cycle.md".into(), title: "Payment cycle".into() },
///     Resolvable { id: 3, path: "trade/Cycle.md".into(), title: "Trade cycle".into() },
/// ];
/// let resolver = Resolver::new(&documents, &[Former { path: "old/place.md".into(), id: 3 }]);
/// assert_eq!(resolver.resolve("Cycle", "trade/x.md"), Some(3));
/// assert_eq!(resolver.resolve("Cycle", "x.md"), None);
/// assert_eq!(resolver.resolve("old/place", "x.md"), Some(3));
/// ```
#[derive(Debug, Default)]
pub struct Resolver {
    paths: HashMap<String, i32>,
    former: HashMap<String, i32>,
    names: HashMap<String, Vec<i32>>,
    documents: HashMap<i32, Resolvable>,
}

impl Resolver {
    /// Reads the documents that links may find, and the paths that they had before.
    #[must_use]
    pub fn new(documents: &[Resolvable], former: &[Former]) -> Self {
        let mut resolver = Self::default();
        for document in documents {
            resolver.paths.insert(fold(&document.path), document.id);
            for name in document.names() {
                let ids = resolver.names.entry(name).or_default();
                if !ids.contains(&document.id) {
                    ids.push(document.id);
                }
            }
            resolver.documents.insert(document.id, document.clone());
        }
        for Former { path, id } in former {
            resolver.former.insert(fold(path), *id);
        }
        resolver
    }

    /// The number of the document that `target` names for a link written in `source_path`.
    #[must_use]
    pub fn resolve(&self, target: &str, source_path: &str) -> Option<i32> {
        let Sought { wanted, candidates } = Sought::of(target, source_path)?;
        for places in [&self.paths, &self.former] {
            for candidate in &candidates {
                if let Some(id) = places.get(candidate) {
                    return Some(*id);
                }
            }
        }
        match self.names.get(&wanted).map(Vec::as_slice) {
            Some([only]) => Some(*only),
            _ => None,
        }
    }

    /// The document with this number among the documents that this resolver reads.
    #[must_use]
    pub fn document(&self, id: i32) -> Option<&Resolvable> {
        self.documents.get(&id)
    }

    /// The current path of the document with this number.
    #[must_use]
    pub fn path(&self, id: i32) -> Option<&str> {
        self.document(id).map(|document| document.path.as_str())
    }
}
