//! Join two edits of one text that started from the same version, as git does: when they touch
//! different lines, both stay. When they touch the same lines, or lines side by side, only a
//! person or the agent that wrote can say which one is right.
//!
//! The Node server compared the lines with `diffArrays` of the package `diff`, and which
//! lines an edit is said to replace decides whether two edits meet. Two programs that both
//! find a shortest difference do not always find the same one, so [`changes`] is that function
//! of `diff` 9.0.0, written again by hand: the same search of Myers, with the same choice
//! where two paths are as long. So two edits that were joined before are joined now, and the
//! screens, which compare with the same package, show the same lines.
//! `fixtures/server/merge.json` holds what the package answers for a thousand pairs of texts,
//! and the tests of this file and `tests/merge.rs` read it.
//!
//! It has no address of its own. `wiki` calls [`merge`] when a proposal is published over a
//! page that someone else changed.

use std::collections::HashMap;
use std::rc::Rc;

use axum::Router;

use crate::state::AppState;

/// The addresses of this module: none.
pub fn routes() -> Router<AppState> {
    Router::new()
}

/// The lines of the base that an edit replaces, and what it writes there.
#[derive(Debug, PartialEq, Eq)]
struct Region<'t> {
    /// The first line of the base that the edit replaces.
    start: usize,
    /// The line after the last one that it replaces.
    end: usize,
    lines: Vec<&'t str>,
}

/// The joined text, or `None` when the two edits meet.
///
/// ```
/// use lonely_wiki_server::merge::merge;
/// let base = "one\ntwo\nthree\nfour\nfive\n";
/// let joined = merge(base, "ONE\ntwo\nthree\nfour\nfive\n", "one\ntwo\nthree\nfour\nFIVE\n");
/// assert_eq!(joined.as_deref(), Some("ONE\ntwo\nthree\nfour\nFIVE\n"));
/// // The same line, and lines side by side, are for a person to join.
/// assert_eq!(merge(base, "one\n2\nthree\nfour\nfive\n", "one\nII\nthree\nfour\nfive\n"), None);
/// assert_eq!(merge(base, "one\n2\nthree\nfour\nfive\n", "one\ntwo\n3\nfour\nfive\n"), None);
/// ```
#[must_use]
pub fn merge(base: &str, ours: &str, theirs: &str) -> Option<String> {
    if ours == theirs || theirs == base {
        return Some(ours.to_owned());
    }
    if ours == base {
        return Some(theirs.to_owned());
    }
    let lines = cut(base);
    let (ours, theirs) = (cut(ours), cut(theirs));
    let left = regions(&lines, &ours);
    let right = regions(&lines, &theirs);
    let mut all: Vec<&Region> = left.iter().collect();
    for region in &right {
        // Two regions meet when they share a line of the base, or when one ends where the
        // other starts.
        let mut met = left.iter().filter(|one| one.start <= region.end && region.start <= one.end);
        match (met.next(), met.next()) {
            (None, _) => all.push(region),
            // Both made the same edit.
            (Some(one), None) if one == region => {}
            _ => return None,
        }
    }
    all.sort_by_key(|region| region.start);
    let mut result = String::with_capacity(base.len().max(ours.len()));
    let mut at = 0;
    for region in all {
        result.extend(lines.get(at..region.start).unwrap_or_default().iter().copied());
        result.extend(region.lines.iter().copied());
        at = region.end;
    }
    result.extend(lines.get(at..).unwrap_or_default().iter().copied());
    Some(result)
}

/// Lines with their ends, so that a missing last end of line is a change like any other.
fn cut(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

fn regions<'t>(base: &[&'t str], edited: &[&'t str]) -> Vec<Region<'t>> {
    let mut found: Vec<Region> = Vec::new();
    // Where the next change is, in the base and in the edited text.
    let (mut at, mut written) = (0, 0);
    let mut open = false;
    for Change { count, kind } in changes(base, edited) {
        if kind == Kind::Kept {
            at += count;
            written += count;
            open = false;
            continue;
        }
        if !open {
            found.push(Region { start: at, end: at, lines: Vec::new() });
            open = true;
        }
        let Some(region) = found.last_mut() else { continue };
        if kind == Kind::Added {
            region.lines.extend(edited.get(written..written + count).unwrap_or_default());
            written += count;
        } else {
            at += count;
            region.end = at;
        }
    }
    found
}

/// What happens to a run of lines between two texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The lines are in both texts.
    Kept,
    /// The lines are only in the new text.
    Added,
    /// The lines are only in the old text.
    Removed,
}

/// A run of lines that are kept, added or removed: a change object of `diff`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Change {
    count: usize,
    kind: Kind,
}

/// One step of a path through the two texts, with the steps before it. Many paths share
/// their first steps, so a step is counted and not copied.
struct Step {
    count: usize,
    kind: Kind,
    before: Option<Rc<Self>>,
}

impl Drop for Step {
    // A path of a long text has many steps. Each is dropped here in a loop: left to the
    // compiler, one step would drop the one before it from inside its own drop, as deep as
    // the path is long.
    fn drop(&mut self) {
        let mut before = self.before.take();
        while let Some(step) = before {
            before = match Rc::try_unwrap(step) {
                Ok(mut alone) => alone.before.take(),
                Err(_) => None,
            };
        }
    }
}

/// The best path found on one diagonal: how far it went in the old text, and its last step.
struct Path {
    /// The place in the old text of the last line that the path used, or -1 before any.
    old: isize,
    last: Option<Rc<Step>>,
}

impl Path {
    /// The path with one more line added or removed: `addToPath` of `diff`.
    fn with(&self, kind: Kind, moved: isize) -> Self {
        let step = match &self.last {
            Some(last) if last.kind == kind => Step { count: last.count + 1, kind, before: last.before.clone() },
            last => Step { count: 1, kind, before: last.clone() },
        };
        Self { old: self.old + moved, last: Some(Rc::new(step)) }
    }

    /// Follows the lines that are the same in both texts, on a diagonal: `extractCommon` of
    /// `diff`. Answers the place reached in the new text.
    fn follow(&mut self, old: &[u32], new: &[u32], diagonal: isize) -> isize {
        let mut at = self.old;
        let mut count = 0;
        while let (Some(one), Some(other)) = (line(old, at + 1), line(new, at + 1 - diagonal))
            && one == other
        {
            at += 1;
            count += 1;
        }
        if count > 0 {
            self.last = Some(Rc::new(Step { count, kind: Kind::Kept, before: self.last.take() }));
        }
        self.old = at;
        at - diagonal
    }

    /// The steps of the path from the first to the last: `buildValues` of `diff`.
    fn changes(self) -> Vec<Change> {
        let mut found = Vec::new();
        let mut step = self.last.as_ref();
        while let Some(one) = step {
            found.push(Change { count: one.count, kind: one.kind });
            step = one.before.as_ref();
        }
        found.reverse();
        found
    }
}

fn line(lines: &[u32], at: isize) -> Option<u32> {
    usize::try_from(at).ok().and_then(|at| lines.get(at)).copied()
}

/// What changes from one list of lines to another, as `diffArrays(old, new)` of the package
/// `diff` 9.0.0 answers it, without options. The search is the one of Myers: for each number
/// of edits, the path that goes farthest on each diagonal. Where a line may be removed or
/// added to get to a diagonal, `diff` takes the path that is farther in the old text, and the
/// removal when both are as far: the same is done here, in the same order, because another
/// choice gives another list that is also right, and then two edits meet in one server and
/// not in the other.
fn changes<'t>(old: &[&'t str], new: &[&'t str]) -> Vec<Change> {
    // A line is compared many times. Each one gets a number, and the numbers are compared.
    let mut numbers = HashMap::new();
    let (old, new) = (numbered(old, &mut numbers), numbered(new, &mut numbers));
    let (old_length, new_length) = (isize::try_from(old.len()).unwrap_or(isize::MAX), isize::try_from(new.len()).unwrap_or(isize::MAX));
    let ended = |path: &Path, reached: isize| path.old + 1 >= old_length && reached + 1 >= new_length;

    let mut first = Path { old: -1, last: None };
    let reached = first.follow(&old, &new, 0);
    if ended(&first, reached) {
        return first.changes();
    }
    // The best path of each diagonal, from the one most to the left to the one most to the
    // right. `diff` keeps them in an array that it also reads below zero.
    let most = old_length + new_length;
    let place = |diagonal: isize| usize::try_from(diagonal + most + 1).unwrap_or(0);
    let mut best: Vec<Option<Path>> = Vec::new();
    best.resize_with(place(most + 1) + 1, || None);
    best[place(0)] = Some(first);
    // Once a path reaches the end of one text, the diagonals beyond it lead nowhere shorter.
    let (mut least_diagonal, mut most_diagonal) = (isize::MIN, isize::MAX);
    for edits in 1..=most {
        let mut diagonal = least_diagonal.max(-edits);
        while diagonal <= most_diagonal.min(edits) {
            let removed = best[place(diagonal - 1)].take();
            let added = best[place(diagonal + 1)].as_ref();
            let can_add = added.is_some_and(|path| (0..new_length).contains(&(path.old - diagonal)));
            let can_remove = removed.as_ref().is_some_and(|path| path.old + 1 < old_length);
            let mut path = match (removed.as_ref(), added) {
                (Some(removed), Some(added)) if can_remove && can_add => {
                    if removed.old < added.old {
                        added.with(Kind::Added, 0)
                    } else {
                        removed.with(Kind::Removed, 1)
                    }
                }
                (Some(removed), _) if can_remove => removed.with(Kind::Removed, 1),
                (_, Some(added)) if can_add => added.with(Kind::Added, 0),
                _ => {
                    best[place(diagonal)] = None;
                    diagonal += 2;
                    continue;
                }
            };
            let reached = path.follow(&old, &new, diagonal);
            if ended(&path, reached) {
                return path.changes();
            }
            if path.old + 1 >= old_length {
                most_diagonal = most_diagonal.min(diagonal - 1);
            }
            if reached + 1 >= new_length {
                least_diagonal = least_diagonal.max(diagonal + 1);
            }
            best[place(diagonal)] = Some(path);
            diagonal += 2;
        }
    }
    // Every pair of texts is joined by removing all of one and adding all of the other, so
    // the search ends above. `diff` answers nothing here, and the caller then finds no change.
    Vec::new()
}

/// Each line as a number: the same line, the same number.
fn numbered<'t>(lines: &[&'t str], numbers: &mut HashMap<&'t str, u32>) -> Vec<u32> {
    lines
        .iter()
        .map(|line| {
            let next = u32::try_from(numbers.len()).unwrap_or(u32::MAX);
            *numbers.entry(line).or_insert(next)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde::Deserialize;

    use super::*;

    /// `fixtures/server/merge.json`, which the Node server wrote. `tests/merge.rs` says how.
    #[derive(Deserialize)]
    struct Fixture {
        lines: Vec<String>,
        cases: Vec<Case>,
    }

    /// The base, ours, theirs, the merge, and what `diffArrays` says to ours and to theirs.
    type Case = (Vec<usize>, Vec<usize>, Vec<usize>, Option<Vec<usize>>, Vec<(usize, i8)>, Vec<(usize, i8)>);

    fn fixture() -> Fixture {
        let folder = std::env::var("SERVER_FIXTURES")
            .map_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/server"), PathBuf::from);
        serde_json::from_str(&std::fs::read_to_string(folder.join("merge.json")).unwrap()).unwrap()
    }

    fn said(old: &[&str], new: &[&str]) -> Vec<(usize, i8)> {
        changes(old, new)
            .into_iter()
            .map(|Change { count, kind }| {
                (
                    count,
                    match kind {
                        Kind::Kept => 0,
                        Kind::Added => 1,
                        Kind::Removed => -1,
                    },
                )
            })
            .collect()
    }

    /// The cases were made by running `diffArrays` of the package `diff` 9.0.0 in Node, on
    /// the lines of each base and of each edit of `fixtures/server/merge.json`.
    #[test]
    fn compares_the_lines_as_the_package_diff_does() {
        let Fixture { lines, cases } = fixture();
        assert!(cases.len() >= 500, "the file holds at least 500 cases");
        let text = |numbers: &[usize]| numbers.iter().map(|number| lines[*number].as_str()).collect::<String>();
        let mut compared = 0;
        for (at, (base, ours, theirs, _, to_ours, to_theirs)) in cases.iter().enumerate() {
            let (base, ours, theirs) = (text(base), text(ours), text(theirs));
            assert_eq!(&said(&cut(&base), &cut(&ours)), to_ours, "case {at}, from the base to ours");
            assert_eq!(&said(&cut(&base), &cut(&theirs)), to_theirs, "case {at}, from the base to theirs");
            compared += 2;
        }
        println!("{compared} comparisons of lines agree with the package diff");
    }

    #[test]
    fn cuts_a_text_into_lines_with_their_ends() {
        assert_eq!(cut("a\nb"), ["a\n", "b"]);
        assert_eq!(cut("a\r\n\nb\n"), ["a\r\n", "\n", "b\n"]);
        assert!(cut("").is_empty());
    }

    #[test]
    fn compares_a_long_text_and_drops_a_long_path() {
        // One line of 20,000 changes: the lines before and after it are followed at once.
        let old: Vec<String> = (0..20_000).map(|at| format!("line {at}\n")).collect();
        let old: Vec<&str> = old.iter().map(String::as_str).collect();
        let mut edited = old.clone();
        edited[10_000] = "changed\n";
        assert_eq!(said(&old, &edited), [(10_000, 0), (1, -1), (1, 1), (9_999, 0)]);
        // A path of a million steps is dropped in a loop, not one step inside the other.
        let mut last = None;
        for at in 0..1_000_000 {
            last = Some(Rc::new(Step { count: 1, kind: if at % 2 == 0 { Kind::Kept } else { Kind::Added }, before: last }));
        }
        drop(last);
    }
}
