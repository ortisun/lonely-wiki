//! The tests of `packages/core/test/suggest.test.ts`, written again for the Rust of this crate.

use lonely_wiki_core::js::slice16;
use lonely_wiki_core::{Advice, AdviceKind, Kind, Named, advice, mentions, paragraph_at};

fn documents() -> Vec<Named> {
    let named = |path: &str, title: &str, kind: Kind| Named { path: path.to_owned(), title: title.to_owned(), kind };
    vec![
        named("concepts/Settlement.md", "Settlement", Kind::Page),
        named("concepts/Card network.md", "Card network", Kind::Page),
        named("concepts/Network.md", "Network", Kind::Page),
        named("concepts/Clearing.md", "Compensação", Kind::Page),
        named("diagrams/authorization.bpmn", "Authorize a payment", Kind::Bpmn),
        named("a/Fees.md", "Fees", Kind::Page),
        named("b/Fees.md", "Fees", Kind::Page),
        named("templates/Decision.md", "Decision", Kind::Page),
        named("Api.md", "API", Kind::Page),
    ]
}

fn found_in(content: &str, path: &str) -> Vec<(String, String)> {
    mentions(content, &documents(), path).into_iter().map(|mention| (mention.words, mention.link)).collect()
}

fn found(content: &str) -> Vec<(String, String)> {
    found_in(content, "notes/Today.md")
}

fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(one, other)| ((*one).to_owned(), (*other).to_owned())).collect()
}

#[test]
fn finds_the_first_place_of_each_as_the_person_wrote_it() {
    assert_eq!(found("The settlement comes a day later. Settlement is final."), pairs(&[("settlement", "[[Settlement|settlement]]")]));
    assert_eq!(found("Settlement is final."), pairs(&[("Settlement", "[[Settlement]]")]));
}

#[test]
fn gives_where_the_words_are_for_the_editor_to_replace_them() {
    let content = "---\ntitle: Today\n---\nAfter the settlement.\n";
    let all = mentions(content, &documents(), "notes/Today.md");
    assert_eq!(slice16(content, all[0].from, all[0].to), "settlement");
    assert_eq!((all[0].path.as_str(), all[0].title.as_str()), ("concepts/Settlement.md", "Settlement"));
}

#[test]
fn prefers_the_longer_name_and_reads_without_accents() {
    assert_eq!(found("The card network decides."), pairs(&[("card network", "[[Card network|card network]]")]));
    assert_eq!(found("Depois vem a compensacao."), pairs(&[("compensacao", "[[Compensação|compensacao]]")]));
}

#[test]
fn finds_a_name_by_the_file_as_well_as_by_the_title() {
    assert_eq!(found("See clearing."), pairs(&[("clearing", "[[Clearing|clearing]]")]));
    assert_eq!(
        found("We draw how to authorize a payment."),
        pairs(&[("authorize a payment", "[[Authorize a payment|authorize a payment]]")])
    );
}

#[test]
fn leaves_what_is_a_link_code_an_address_a_heading_or_the_properties() {
    for content in [
        "[[Settlement]] and then settlement again.",
        "See [the settlement](https://example.com/settlement).",
        "Run `settlement --now`.\n\n```\nsettlement\n```\n",
        "## Settlement\n\nText.",
        "---\ntitle: Settlement of today\n---\nText.",
        "https://example.com/settlement",
        "As was measured.[^lima2021]\n\n[^lima2021]: Ana Lima (2021). The settlement of cards. <https://doi.org/10.1000/a>\n",
    ] {
        assert_eq!(found(content), [], "{content}");
    }
}

#[test]
fn leaves_a_part_of_a_longer_word_a_name_that_two_documents_have_a_template_a_short_name_and_the_page_itself() {
    assert_eq!(found("The resettlements grew."), []);
    assert_eq!(found("The fees grew."), []);
    assert_eq!(found("The decision was made."), []);
    assert_eq!(found("The API answers."), []);
    assert_eq!(found_in("Settlement is this page.", "concepts/Settlement.md"), []);
}

#[test]
fn counts_the_places_of_a_mention_as_the_browser_does() {
    let content = "😀 Às vezes a compensação vem.";
    let all = mentions(content, &documents(), "notes/Today.md");
    assert_eq!((all[0].from, all[0].to), (14, 25));
    assert_eq!(slice16(content, all[0].from, all[0].to), "compensação");
}

fn told_in(content: &str, path: &str) -> Vec<(AdviceKind, String)> {
    advice(content, &documents(), path).into_iter().map(|advice| (advice.kind, advice.words)).collect()
}

fn told(content: &str) -> Vec<(AdviceKind, String)> {
    told_in(content, "notes/Today.md")
}

fn kinds(pairs: &[(AdviceKind, &str)]) -> Vec<(AdviceKind, String)> {
    pairs.iter().map(|(kind, words)| (*kind, (*words).to_owned())).collect()
}

#[test]
fn finds_a_sentence_too_long_to_follow_and_a_paragraph_too_long_to_scan() {
    let long = format!("{}.", (0..41).map(|at| format!("word{at}")).collect::<Vec<_>>().join(" "));
    assert_eq!(
        told(&format!("Short one. {long} Short two.")),
        kinds(&[(AdviceKind::LongSentence, "word0 word1 word2 word3 word4 word5…")])
    );
    let paragraph = vec!["Ten words are in this sentence that is quite short."; 16].join(" ");
    assert_eq!(told(&paragraph).into_iter().map(|(kind, _)| kind).collect::<Vec<_>>(), [AdviceKind::LongParagraph]);
    // A list and a table are scanned by their shape, whatever their length.
    assert_eq!(told(&(0..60).map(|at| format!("*   item number {at} of the list")).collect::<Vec<_>>().join("\n")), []);
}

#[test]
fn finds_a_word_written_twice_and_what_was_left_for_later() {
    assert_eq!(told("The issuer answers in in two seconds."), kinds(&[(AdviceKind::RepeatedWord, "in in")]));
    assert_eq!(
        told("The fee is TODO percent. Who pays???"),
        kinds(&[(AdviceKind::LeftForLater, "TODO"), (AdviceKind::LeftForLater, "???")])
    );
    assert_eq!(told("`in in` and [[in]] in."), kinds(&[(AdviceKind::NamesNothing, "in")]));
}

#[test]
fn finds_a_heading_that_skips_a_level_and_a_picture_that_says_nothing_to_who_cannot_see_it() {
    assert_eq!(told("Opening.\n\n## One\n\n#### Deep\n\n### Fine\n"), kinds(&[(AdviceKind::HeadingSkips, "#### Deep")]));
    assert_eq!(
        told("![](https://example.com/a.png) and ![a chart](b.png)"),
        kinds(&[(AdviceKind::PictureWithoutWords, "![](https://example.com/a.png)")])
    );
}

#[test]
fn asks_for_an_opening_before_the_sections() {
    assert_eq!(told("# Title\n\n## One\n\nText.\n\n## Two\n\nText.\n"), kinds(&[(AdviceKind::NoOpening, "## One")]));
    assert_eq!(told("# Title\n\nWhat this page is about.\n\n## One\n\nText.\n\n## Two\n\nText.\n"), []);
    assert_eq!(told("## One\n\nText.\n"), []);
}

#[test]
fn finds_a_link_to_a_document_that_nobody_wrote_and_a_title_that_another_page_has() {
    assert_eq!(
        told("See [[Chargeback]] and [[Settlement]] and ![[missing.bpmn]]."),
        kinds(&[(AdviceKind::NamesNothing, "Chargeback"), (AdviceKind::NamesNothing, "missing.bpmn")])
    );
    let same = advice("---\ntitle: settlement\n---\nText.", &documents(), "notes/Today.md");
    assert_eq!(
        same,
        [Advice {
            kind: AdviceKind::SameTitle,
            from: 0,
            to: 0,
            words: "settlement".to_owned(),
            other: Some("concepts/Settlement.md".to_owned())
        }]
    );
    assert_eq!(told_in("---\ntitle: Settlement\n---\nText.", "concepts/Settlement.md"), []);
}

#[test]
fn gives_each_place_in_the_text_in_the_order_of_the_text() {
    let content = "Text text.\n\n```\nTODO in code\n```\n\nAnd TODO here.";
    let all = advice(content, &documents(), "notes/Today.md");
    assert_eq!(all.iter().map(|advice| advice.kind).collect::<Vec<_>>(), [AdviceKind::RepeatedWord, AdviceKind::LeftForLater]);
    assert_eq!(slice16(content, all[1].from, all[1].to), "TODO");
}

#[test]
fn the_paragraph_where_the_person_writes_is_the_lines_around_the_cursor_without_the_properties() {
    let content = "---\ntitle: A\n---\nFirst paragraph\nof two lines.\n\nSecond.\n";
    assert_eq!(paragraph_at(content, content.find("two").unwrap()), "First paragraph\nof two lines.");
    assert_eq!(paragraph_at(content, content.len()), "Second.");
    assert_eq!(paragraph_at(content, 2), "First paragraph\nof two lines.");
}
