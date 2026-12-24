//! The tests of `packages/core/test/passages.test.ts`, written again for the Rust of this crate.

use lonely_wiki_core::{Marked, Passage, Popular, Stretch, locate, passage_at, popular, squeeze};

fn text() -> String {
    squeeze("The acquirer retries once.\n\nThe  issuer never retries. After a refusal, the acquirer retries once more, a day later.")
}

fn passage(quote: &str, prefix: &str, suffix: &str) -> Passage {
    Passage { quote: quote.to_owned(), prefix: prefix.to_owned(), suffix: suffix.to_owned() }
}

#[test]
fn a_passage_is_kept_with_the_words_around_it_without_the_spaces_at_its_ends() {
    let kept = passage_at(&text(), 3, 13).unwrap();
    assert_eq!(kept.passage, passage("acquirer", "The ", " retries once. The issuer never "));
    assert_eq!(kept.stretch, Stretch { start: 4, end: 12 });
    assert_eq!(passage_at(&text(), 3, 4), None);
}

#[test]
fn a_passage_is_found_again_by_its_words() {
    assert_eq!(locate(&text(), &passage("issuer never retries", "", "")), Some(Stretch { start: 31, end: 51 }));
    assert_eq!(locate(&text(), &passage("the issuer always retries", "", "")), None);
    assert_eq!(locate(&text(), &passage("", "The ", "")), None);
}

#[test]
fn a_passage_is_told_from_the_same_words_elsewhere_by_what_is_around_it() {
    let text = text();
    let second = text.rfind("the acquirer retries once").unwrap() + 4;
    let kept = passage_at(&text, second, second + 21).unwrap();
    assert_eq!(kept.passage.quote, "acquirer retries once");
    assert_eq!(locate(&text, &kept.passage), Some(Stretch { start: second, end: second + 21 }));
    // The first one, when nothing around it is known.
    assert_eq!(locate(&text, &passage("acquirer retries once", "", "")), Some(Stretch { start: 4, end: 25 }));
}

#[test]
fn a_passage_is_found_after_the_text_before_it_and_after_it_changed() {
    let kept = passage_at(&text(), 31, 51).unwrap();
    let later = squeeze("A new opening sentence. The acquirer retries once. Then: the issuer never retries, whatever the reason.");
    let found = locate(&later, &kept.passage).unwrap();
    assert_eq!(&later[found.start..found.end], "issuer never retries");
}

#[test]
fn a_passage_counts_its_places_as_the_browser_does() {
    // Each of the two faces is two code units of UTF-16, and the accent is one.
    let text = "😀 é 😀 retries";
    let kept = passage_at(text, 5, 8).unwrap();
    assert_eq!(kept.passage.quote, "😀");
    assert_eq!(locate(text, &passage("retries", "", "")), Some(Stretch { start: 8, end: 15 }));
}

fn marks() -> Vec<Marked> {
    let mark = |person: i32, start: usize, end: usize| Marked { person, start, end };
    // The same person twice counts once.
    vec![mark(1, 0, 25), mark(2, 4, 25), mark(3, 13, 40), mark(3, 13, 20), mark(4, 60, 70)]
}

#[test]
fn what_many_people_marked_is_the_stretch_under_the_marks_of_enough_different_people() {
    assert_eq!(popular(&marks(), 3), [Popular { start: 13, end: 25, people: 3 }]);
    assert_eq!(popular(&marks(), 2), [Popular { start: 4, end: 25, people: 3 }]);
    assert_eq!(popular(&marks(), 4), []);
}

#[test]
fn what_many_people_marked_is_not_two_marks_that_only_touch() {
    assert_eq!(popular(&[Marked { person: 1, start: 0, end: 11 }, Marked { person: 2, start: 9, end: 30 }], 2), []);
}
