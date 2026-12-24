//! The tests of `packages/core/test/review.test.ts`, written again for the Rust of this crate.

use lonely_wiki_core::{Extraction, Kind, extract, with_review};

fn review(front: &str) -> Extraction {
    extract(Kind::Page, "a.md", &format!("---\n{front}\n---\nText\n"))
}

#[test]
fn the_day_is_read_from_the_front_matter() {
    assert_eq!(review("review: 2027-03-01").review.as_deref(), Some("2027-03-01"));
    assert_eq!(review("review: \"2027-03-01\"").review.as_deref(), Some("2027-03-01"));
    assert_eq!(review("title: A").review, None);
    assert_eq!(extract(Kind::Page, "a.md", "Text").review, None);
    assert_eq!(extract(Kind::Mermaid, "a.mmd", "flowchart LR\n  a --> b\n").review, None);
}

#[test]
fn the_day_is_refused_when_it_is_not_a_day_of_the_calendar() {
    for bad in ["review: soon", "review: 2027-02-30", "review: 01/03/2027", "review: [2027-03-01]", "review: 2027-3-1"] {
        assert_eq!(
            review(bad).problems,
            ["`review` in the front matter is a day such as `2027-03-01`: the day by which someone reads the page again."],
            "{bad}"
        );
    }
}

#[test]
fn the_day_is_written_into_the_front_matter_and_taken_out_of_it() {
    assert_eq!(
        with_review("---\ntitle: A\nreview: 2026-01-01\ntags: [x]\n---\nText\n", Some("2027-03-01")),
        "---\ntitle: A\ntags: [x]\nreview: 2027-03-01\n---\nText\n"
    );
    assert_eq!(with_review("---\ntitle: A\n---\nText\n", Some("2027-03-01")), "---\ntitle: A\nreview: 2027-03-01\n---\nText\n");
    assert_eq!(with_review("# A\n\nText\n", Some("2027-03-01")), "---\nreview: 2027-03-01\n---\n# A\n\nText\n");
    assert_eq!(with_review("---\ntitle: A\nreview: 2026-01-01\n---\nText\n", None), "---\ntitle: A\n---\nText\n");
    assert_eq!(with_review("---\nreview: 2026-01-01\n---\nText\n", None), "Text\n");
    assert_eq!(with_review("Text\n", None), "Text\n");
    let found = extract(Kind::Page, "a.md", &with_review("---\ntitle: A\r\nreview: 2026-01-01\r\n---\r\nText", Some("2027-03-01")));
    assert_eq!((found.title.as_str(), found.review.as_deref(), found.problems.len()), ("A", Some("2027-03-01"), 0));
}
