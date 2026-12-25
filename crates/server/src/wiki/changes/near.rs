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

#[cfg(test)]
mod tests {
    use super::key_in_sql;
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
}
