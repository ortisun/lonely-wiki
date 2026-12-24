//! The tests of `packages/core/test/core.test.ts`, written again for the Rust of this crate:
//! paths, pages, diagrams, the resolver, links and the files of a story.

use std::io::Write;

use flate2::Compression;
use flate2::write::DeflateEncoder;
use lonely_wiki_core::{
    Former, Kind, Link, MAX_CONTENT, Resolvable, Resolver, check_path, extract, files_of_story, kind_of, links_in_text,
};

fn link(target: &str, relation: &str) -> Link {
    Link { target: target.to_owned(), relation: relation.to_owned() }
}

/// Bytes in base64, as `Buffer.toString("base64")` writes them.
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let three = [chunk[0], chunk.get(1).copied().unwrap_or(0), chunk.get(2).copied().unwrap_or(0)];
        let bits = u32::from_be_bytes([0, three[0], three[1], three[2]]);
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(char::from(LETTERS[((bits >> (18 - 6 * index)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// `encodeURIComponent` of JavaScript.
fn encode_uri_component(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `deflateRawSync` of Node, in base64.
fn packed(bytes: &[u8]) -> String {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).expect("the bytes are compressed");
    base64(&encoder.finish().expect("the bytes are compressed"))
}

#[test]
fn keeps_a_path_inside_the_wiki() {
    assert_eq!(check_path("/payments/Cycle.md"), Ok("payments/Cycle.md".to_owned()));
    for bad in ["", "../x.md", "a//b.md", "a/.git/x.md", "a\\b.md", "a/b", "a/b.exe", "a/b.md/../../c.md"] {
        assert!(check_path(bad).is_err(), "{bad}");
    }
}

#[test]
fn reads_the_title_the_tags_links_embeds_and_typed_relations() {
    let content = [
        "---",
        "title: Payment cycle",
        "tags: [payments, core]",
        "depends-on: \"[[Settlement]]\"",
        "part-of: [[Platform]]",
        "see:",
        "  - \"[[A]]\"",
        "  - \"[[B|the second]]\"",
        "---",
        "Starts in [[Authorization#Rules|the rules]].",
        "",
        "![[flow.bpmn]]",
        "",
        "`[[not a link]]`",
        "",
        "```",
        "[[nor this]]",
        "```",
        "",
    ]
    .join("\n");
    let found = extract(Kind::Page, "pay.md", &content);
    assert_eq!(found.problems, Vec::<String>::new());
    assert_eq!(found.title, "Payment cycle");
    assert_eq!(found.tags, ["payments", "core"]);
    assert_eq!(
        found.links,
        [
            link("Authorization", "links"),
            link("flow.bpmn", "embeds"),
            link("Settlement", "depends-on"),
            link("Platform", "part-of"),
            link("A", "see"),
            link("B", "see")
        ]
    );
}

#[test]
fn takes_the_first_heading_then_the_name_as_the_title() {
    assert_eq!(extract(Kind::Page, "a/b.md", "text\n# Real *title*\n").title, "Real *title*");
    assert_eq!(extract(Kind::Page, "a/b.md", "text").title, "b");
}

#[test]
fn reports_a_front_matter_that_does_not_parse() {
    assert!(extract(Kind::Page, "a.md", "---\na: [\n---\nx").problems[0].contains("front matter"));
}

#[test]
fn refuses_a_content_larger_than_the_limit_and_a_nul() {
    let large = "a".repeat(MAX_CONTENT + 1);
    assert_eq!(extract(Kind::Page, "a.md", &large).problems, ["The content is larger than 8 MiB."]);
    assert!(extract(Kind::Page, "a.md", &large[..MAX_CONTENT]).problems.is_empty());
    assert_eq!(extract(Kind::Page, "a.md", "a\0b").problems, ["The content holds a NUL character."]);
}

#[test]
fn reads_the_links_of_an_excalidraw_drawing_and_ignores_deleted_elements() {
    let drawing = r#"{"elements":[{"type":"text","text":"Gateway"},{"type":"rectangle","link":"[[Gateway page]]"},{"type":"text","text":"[[Old]]","isDeleted":true}]}"#;
    let found = extract(Kind::Excalidraw, "a.excalidraw", drawing);
    assert_eq!(found.text, "Gateway");
    assert_eq!(found.links, [link("Gateway page", "links")]);
    assert_eq!(extract(Kind::Excalidraw, "a.excalidraw", "{").problems.len(), 1);
}

#[test]
fn reads_a_drawio_diagram_plain_and_compressed() {
    let model = r#"<mxGraphModel><root><UserObject label="&lt;b&gt;Core&lt;/b&gt; bank" link="[[Core]]" id="1"><mxCell/></UserObject></root></mxGraphModel>"#;
    let compressed = packed(encode_uri_component(model).as_bytes());
    for inner in [model, compressed.as_str()] {
        let found = extract(Kind::Drawio, "a.drawio", &format!("<mxfile><diagram name=\"P1\">{inner}</diagram></mxfile>"));
        assert_eq!(found.problems, Vec::<String>::new());
        assert_eq!(found.text, "P1\nCore bank");
        assert_eq!(found.links, [link("Core", "links")]);
    }
}

#[test]
fn refuses_a_compressed_page_that_grows_without_end() {
    let bomb = packed(&vec![97_u8; 40 * 1024 * 1024]);
    let found = extract(Kind::Drawio, "a.drawio", &format!("<mxfile><diagram>{bomb}</diagram></mxfile>"));
    assert_eq!(found.problems, ["A compressed page of the diagram cannot be read."]);
}

#[test]
fn reads_the_names_and_the_documentation_of_a_bpmn_process() {
    let found = extract(
        Kind::Bpmn,
        "a.bpmn",
        "<?xml version=\"1.0\"?><bpmn:definitions xmlns:bpmn=\"x\"><bpmn:process id=\"p\" name=\"Pay\">\n      <bpmn:task id=\"t\" name=\"Authorize\"><bpmn:documentation>See [[Authorization]]</bpmn:documentation></bpmn:task></bpmn:process></bpmn:definitions>",
    );
    assert_eq!(found.title, "Pay");
    assert_eq!(found.links, [link("Authorization", "links")]);
}

#[test]
fn refuses_xml_with_an_entity() {
    assert!(extract(Kind::Bpmn, "a.bpmn", "<!DOCTYPE x [<!ENTITY a \"b\">]><definitions/>").problems[0].contains("refused"));
}

#[test]
fn reads_the_links_of_a_story_and_not_its_lists_of_points() {
    let content = [
        "lcl: 1.0",
        "document:",
        "  id: a",
        "  title: \"The flow\"",
        "# about [[Theme]]",
        "model:",
        "  entities:",
        "    - {id: gw, title: Gateway, description: \"Opens [[Gateway page]]\"}",
        "    points: [[0, 1], [2, 3]]",
    ]
    .join("\n");
    let found = extract(Kind::LonelyChart, "a.lcl", &content);
    assert_eq!(found.title, "The flow");
    assert_eq!(found.links.iter().map(|link| link.target.as_str()).collect::<Vec<_>>(), ["Theme", "Gateway page"]);
}

#[test]
fn checks_that_an_image_is_the_image_its_name_says() {
    let png = base64(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00]);
    assert_eq!(extract(Kind::Image, "a.png", &png).problems, Vec::<String>::new());
    assert_eq!(extract(Kind::Image, "a.jpg", &png).problems.len(), 1);
}

fn resolver() -> Resolver {
    let document = |id: i32, path: &str, title: &str| Resolvable { id, path: path.to_owned(), title: title.to_owned() };
    Resolver::new(
        &[
            document(1, "payments/Cycle.md", "Payment cycle"),
            document(2, "payments/flow.bpmn", "Flow"),
            document(3, "trade/Cycle.md", "Trade cycle"),
            document(4, "Liquidação.md", "Liquidação"),
        ],
        &[Former { path: "old/place.md".to_owned(), id: 4 }],
    )
}

#[test]
fn the_resolver_prefers_the_folder_of_the_source() {
    assert_eq!(resolver().resolve("Cycle", "trade/x.md"), Some(3));
    assert_eq!(resolver().resolve("flow.bpmn", "payments/x.md"), Some(2));
}

#[test]
fn the_resolver_does_not_guess_between_two_documents_of_one_name() {
    assert_eq!(resolver().resolve("Cycle", "x.md"), None);
    assert_eq!(resolver().resolve("payments/cycle", "x.md"), Some(1));
}

#[test]
fn the_resolver_ignores_case_and_accents_and_follows_a_former_path() {
    assert_eq!(resolver().resolve("liquidacao", "x.md"), Some(4));
    assert_eq!(resolver().resolve("trade CYCLE", "x.md"), Some(3));
    assert_eq!(resolver().resolve("old/place", "x.md"), Some(4));
}

#[test]
fn reads_the_three_forms_of_a_link() {
    assert_eq!(
        links_in_text("[[a]] ![[b.lcl]] [[c|d]] [[#here]]", "links"),
        [link("a", "links"), link("b.lcl", "embeds"), link("c", "links")]
    );
}

#[test]
fn finds_the_files_of_a_story_in_both_spellings_and_never_one_outside_the_folder() {
    assert_eq!(files_of_story("source: a.mmd\nviews: [{source: \"b c.bpmn\", image: 'd/e.png'}]"), ["a.mmd", "b c.bpmn", "d/e.png"]);
    assert_eq!(files_of_story("<bpmn id=\"v\" source=\"a &amp; b.bpmn\"/>"), ["a & b.bpmn"]);
    assert!(files_of_story("source: ../a.mmd\nsource: /etc/x.png\nsource: a/./b.mmd\nsource: page.md\nsource: none").is_empty());
}

#[test]
fn knows_the_two_extensions_of_a_story_and_mermaid() {
    assert_eq!(
        [kind_of("a/b.lcl.xml"), kind_of("b.lcl"), kind_of("b.xml"), kind_of("b.mmd")],
        [Some(Kind::LonelyChart), Some(Kind::LonelyChart), None, Some(Kind::Mermaid)]
    );
    assert_eq!(extract(Kind::Mermaid, "a.mmd", "flowchart LR\n %% [[Page]]\n a[[Shape]] --> b\n").links, [link("Page", "links")]);
}
