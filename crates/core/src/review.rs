//! The day by which someone reads a page again, in its front matter as `review: 2027-03-01`.
//! Ports `packages/core/src/review.ts`.

use std::sync::LazyLock;

use crate::js::{Pattern, trim};

/// The front matter of a page: what is between two lines of `---` at its start. The first
/// group is what is between them.
pub static FRONT_MATTER: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new(r"^\uFEFF?---[ \t]*\r?\n([\s\S]*?)(?:^|\r?\n)---[ \t]*(?:\r?\n|$)", ""));
static DAY: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^(\d{4})-(\d{2})-(\d{2})$", ""));
static LINE_END: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\r?\n", "g"));
static REVIEW_LINE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^review[ \t]*:", ""));

/// Whether a text is a day of the calendar, written as `2027-03-01`.
///
/// ```
/// use lonely_wiki_core::is_day;
/// assert!(is_day("2024-02-29"));
/// assert!(!is_day("2027-02-30"));
/// assert!(!is_day("2027-3-1"));
/// ```
#[must_use]
pub fn is_day(text: &str) -> bool {
    let Some(found) = DAY.first(text) else { return false };
    let number = |group: usize| found.group(group).parse::<u32>().unwrap_or(0);
    let (year, month, day) = (number(1), number(2), number(3));
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&day)
}

/// The text of a page with the day of its next review written in its front matter, or taken
/// out of it when there is none. The rest of the page stays as it is.
///
/// ```
/// use lonely_wiki_core::with_review;
/// assert_eq!(with_review("# Fees\n", Some("2027-03-01")), "---\nreview: 2027-03-01\n---\n# Fees\n");
/// assert_eq!(with_review("---\nreview: 2026-01-01\n---\nText\n", None), "Text\n");
/// ```
#[must_use]
pub fn with_review(content: &str, day: Option<&str>) -> String {
    let day = day.filter(|day| !day.is_empty());
    let Some(found) = FRONT_MATTER.first(content) else {
        return day.map_or_else(|| content.to_owned(), |day| format!("---\nreview: {day}\n---\n{content}"));
    };
    let mut lines: Vec<String> = split(&LINE_END, found.group(1))
        .into_iter()
        .filter(|line| !trim(line).is_empty() && !REVIEW_LINE.test(line))
        .map(str::to_owned)
        .collect();
    if let Some(day) = day {
        lines.push(format!("review: {day}"));
    }
    let body = &content[found.end()..];
    if lines.is_empty() { body.to_owned() } else { format!("---\n{}\n---\n{body}", lines.join("\n")) }
}

/// The pieces of a text between the matches of a pattern, as `split` gives them.
pub(crate) fn split<'t>(pattern: &Pattern, text: &'t str) -> Vec<&'t str> {
    let mut pieces = Vec::new();
    let mut last = 0;
    for found in pattern.all(text) {
        pieces.push(&text[last..found.start()]);
        last = found.end();
    }
    pieces.push(&text[last..]);
    pieces
}
