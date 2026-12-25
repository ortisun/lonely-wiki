//! The documents that some links can find, read for those links alone.
//!
//! A link finds its document by a path or by a name ([`lonely_wiki_core::Resolver`]). The
//! TypeScript reads every live document and every former path to answer any link. A change
//! names a few links, so this module asks the database for what those links can find, and
//! builds the same `Resolver` over those documents: it answers those links as the one over
//! the whole wiki does.
//!
//! The database cannot fold a text as [`fold`] does. It can give a shorter key of it, the
//! letters `a` to `z` and the digits of the folded text, which [`key`] gives here and
//! [`key_in_sql`] gives there. Two texts that fold to the same text have the same key, so
//! asking by the key brings every row that can match, with some that do not. What is brought
//! is then compared as `Resolver` compares it, so a row too many changes nothing. Migration
//! 14 has an index for each column that is asked by its key.
//!
//! The key of a text that has neither a letter of ASCII nor a digit is empty: in a wiki
//! written in another alphabet every text has the same key, and what is asked by it is the
//! whole table, as before.

use std::collections::BTreeSet;

use lonely_wiki_core::{Former, Resolvable, Resolver, Sought};

use super::super::LiveDocument;
use crate::db::Queries;
use crate::errors::Result;

/// The key of a column or a value, as a statement writes it. The text is the one of the
/// indexes of migration 14: PostgreSQL uses an index when the statement has its expression.
macro_rules! key_of {
    ($text:literal) => {
        concat!(
            "translate(regexp_replace(normalize(",
            $text,
            ", NFD), '[^abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789]', '', 'g'), 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz')"
        )
    };
}
pub(super) use key_of;

/// The key that PostgreSQL computes for a text, written around an expression of a statement:
/// the text in its decomposed form, without what is not a letter of ASCII or a digit, in
/// small letters. For every text it is [`key`] of the folded text, which
/// `crates/server/tests/writes.rs` asks of the database for every character.
///
/// ```
/// use lonely_wiki_server::wiki::key_in_sql;
/// assert!(key_in_sql("l.target").starts_with("translate(regexp_replace(normalize(l.target, NFD), "));
/// ```
#[must_use]
pub fn key_in_sql(text: &str) -> String {
    key_of!("\u{1}").replace('\u{1}', text)
}

/// The key of a text that is folded already: its letters of ASCII and its digits.
///
/// ```
/// use lonely_wiki_core::fold;
/// use lonely_wiki_server::wiki::key;
/// assert_eq!(key(&fold("Liquidação, 2ª via.md")), "liquidacao2viamd");
/// assert_eq!(key(&fold("日本語")), "");
/// ```
#[must_use]
pub fn key(folded: &str) -> String {
    folded.chars().filter(char::is_ascii_alphanumeric).collect()
}

/// What some links ask of the wiki: the paths where they look, and the names they are
/// compared with.
#[derive(Debug, Default)]
pub(super) struct Asked {
    paths: BTreeSet<String>,
    names: BTreeSet<String>,
}

impl Asked {
    /// A link written in a document at `source`.
    pub(super) fn link(&mut self, target: &str, source: &str) {
        if let Some(Sought { wanted, candidates }) = Sought::of(target, source) {
            self.paths.extend(candidates);
            self.names.insert(wanted);
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.paths.is_empty() && self.names.is_empty()
    }
}

/// The live documents that some links can find, and the former paths that they can name.
#[derive(Debug, Default)]
pub(super) struct Near {
    /// The live documents at a path that is asked, or with a name or a title that is asked,
    /// and some more, in the order of their numbers.
    pub(super) documents: Vec<LiveDocument>,
    /// The paths that live documents had, among the ones that are asked and some more, the
    /// oldest first.
    pub(super) former: Vec<Former>,
    /// The live documents that had those paths, as they are now.
    pub(super) moved: Vec<LiveDocument>,
}

impl Near {
    /// Reads what `asked` can find, as the database or a transaction holds it now.
    pub(super) async fn read(db: &impl Queries, asked: &Asked) -> Result<Self> {
        if asked.is_empty() {
            return Ok(Self::default());
        }
        let paths: Vec<&str> = asked.paths.iter().map(String::as_str).collect();
        // A document is found by the name of its file, with or without `.md`, and by its title.
        let names: Vec<String> =
            asked.names.iter().flat_map(|name| [key(name), format!("{}md", key(name))]).collect::<BTreeSet<_>>().into_iter().collect();
        let places: Vec<String> = asked.paths.iter().map(|path| key(path)).collect::<BTreeSet<_>>().into_iter().collect();
        let documents = db
            .query(
                concat!(
                    "select id, path, title, kind, current_revision_id from documents where not deleted and (path_key = any($1) or ",
                    key_of!("title"),
                    " = any($2) or ",
                    key_of!("regexp_replace(path, '^.*/', '')"),
                    " = any($2)) order by id"
                ),
                &[&paths, &names],
            )
            .await?
            .iter()
            .map(|row| {
                Ok(LiveDocument {
                    id: row.try_get("id")?,
                    path: row.try_get("path")?,
                    title: row.try_get("title")?,
                    kind: row.try_get("kind")?,
                    current_revision_id: row.try_get("current_revision_id")?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        // The last version at a path decides whose former path it is, as in `former_paths`.
        let rows = db
            .query(
                concat!(
                    "select r.path as was_at, max(r.id) as last, d.id, d.path, d.title, d.kind, d.current_revision_id
           from revisions r join documents d on d.id = r.document_id where ",
                    key_of!("r.path"),
                    " = any($1) and not d.deleted and r.path <> d.path group by r.path, d.id order by last"
                ),
                &[&places],
            )
            .await?;
        let (mut former, mut moved): (Vec<Former>, Vec<LiveDocument>) = (Vec::with_capacity(rows.len()), Vec::new());
        for row in &rows {
            let id: i32 = row.try_get("id")?;
            former.push(Former { path: row.try_get("was_at")?, id });
            if moved.iter().all(|document| document.id != id) {
                moved.push(LiveDocument {
                    id,
                    path: row.try_get("path")?,
                    title: row.try_get("title")?,
                    kind: row.try_get("kind")?,
                    current_revision_id: row.try_get("current_revision_id")?,
                });
            }
        }
        Ok(Self { documents, former, moved })
    }

    /// What finds a document for the links that were asked: it answers them as the one that
    /// reads every document does.
    pub(super) fn resolver(&self) -> Resolver {
        let documents: Vec<Resolvable> = self
            .documents
            .iter()
            .map(|document| Resolvable { id: document.id, path: document.path.clone(), title: document.title.clone() })
            .collect();
        Resolver::new(&documents, &self.former)
    }
}

/// The targets, folded, of the links that can find another document when what a path names
/// changes: a link names a path whole, or its end after a folder, with or without `.md`.
pub(super) fn ends_of(path_key: &str, into: &mut BTreeSet<String>) {
    for whole in [Some(path_key), path_key.strip_suffix(".md")].into_iter().flatten() {
        into.insert(whole.to_owned());
        for (slash, _) in whole.match_indices('/') {
            into.insert(whole[slash + 1..].to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{ends_of, key_in_sql};
    use crate::migrations::MIGRATIONS;

    #[test]
    fn the_indexes_of_the_migration_have_the_key_that_the_statements_ask() {
        let statements: Vec<&str> = MIGRATIONS.iter().flat_map(|group| group.iter().copied()).collect();
        for (index, column) in [
            ("links_target_key", "target"),
            ("documents_title_key", "title"),
            ("documents_name_key", "regexp_replace(path, '^.*/', '')"),
            ("revisions_path_key", "path"),
        ] {
            let statement = statements.iter().find(|statement| statement.contains(index)).unwrap_or_else(|| panic!("no index {index}"));
            assert!(statement.contains(&key_in_sql(column)), "{statement}");
        }
    }

    #[test]
    fn a_path_is_named_whole_and_by_each_of_its_ends() {
        let mut ends = BTreeSet::new();
        ends_of("a/b/c.md", &mut ends);
        assert_eq!(ends.into_iter().collect::<Vec<_>>(), ["a/b/c", "a/b/c.md", "b/c", "b/c.md", "c", "c.md"]);
        let mut ends = BTreeSet::new();
        ends_of("plan.pdf", &mut ends);
        assert_eq!(ends.into_iter().collect::<Vec<_>>(), ["plan.pdf"]);
    }
}
