//! Moving a document rewrites references without changing their meaning or corrupting formats.

use std::io::Write;

use flate2::Compression;
use flate2::write::DeflateEncoder;
use lonely_wiki_core::{Kind, ReferenceNotice, Resolvable, Resolver, RewriteErrorKind, RewriteInput, extract, rewrite_references};

fn document(id: i32, path: &str, title: &str) -> Resolvable {
    Resolvable { id, path: path.to_owned(), title: title.to_owned() }
}

fn resolvers(before: &[Resolvable], after: &[Resolvable]) -> (Resolver, Resolver) {
    (Resolver::new(before, &[]), Resolver::new(after, &[]))
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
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

fn packed(text: &str) -> String {
    let encoded: String = text
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) { char::from(byte).to_string() } else { format!("%{byte:02X}") }
        })
        .collect();
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(encoded.as_bytes()).expect("the test page is compressed");
    base64(&encoder.finish().expect("the test page is compressed"))
}

fn rewrite(
    kind: Kind,
    content: &str,
    source_before: &str,
    source_after: &str,
    before: &Resolver,
    after: &Resolver,
) -> lonely_wiki_core::ReferenceRewrite {
    rewrite_references(RewriteInput { kind, content, source_before, source_after, before, after }).expect("the document can be rewritten")
}

#[test]
fn rewrites_page_links_embeds_relations_and_embedded_diagrams_but_not_code() {
    let before_docs = [document(1, "old/Target.md", "Target"), document(2, "refs/Page.md", "Page"), document(3, "refs/flow.bpmn", "Flow")];
    let after_docs = [document(1, "new/Target.md", "Target"), document(2, "refs/Page.md", "Page"), document(3, "refs/flow.bpmn", "Flow")];
    let (before, after) = resolvers(&before_docs, &after_docs);
    let content = concat!(
        "---\ndepends-on: \"[[Target]]\"\n---\n",
        "[[Target]] [[Target#Rules]] [[Target|the target]] ![[Target]]\n",
        "`[[Target]]`\n```text\n[[Target]]\n```\n",
        "```mermaid\nflowchart LR\n  %% [[Target|inside]]\n  a[[Target]] --> b\n```\n",
    );

    let result = rewrite(Kind::Page, content, "refs/Page.md", "refs/Page.md", &before, &after);
    let changed = result.content.expect("links changed");

    assert!(changed.contains("depends-on: \"[[new/Target.md]]\""));
    assert!(
        changed.contains("[[new/Target.md|Target]] [[new/Target.md#Rules|Target]] [[new/Target.md|the target]] ![[new/Target.md|Target]]")
    );
    assert!(changed.contains("`[[Target]]`\n```text\n[[Target]]\n```"));
    assert!(changed.contains("%% [[new/Target.md|inside]]"));
    assert!(changed.contains("a[[Target]] --> b"));
    assert_eq!(result.changes.len(), 6);
    assert!(result.changes.iter().all(|change| change.target_moved && !change.source_moved && change.target_id == 1));
}

#[test]
fn rewrites_links_when_moving_the_source_changes_their_resolution() {
    let before_docs =
        [document(1, "one/Rules.md", "One rules"), document(2, "two/Rules.md", "Two rules"), document(3, "one/Page.md", "Page")];
    let after_docs =
        [document(1, "one/Rules.md", "One rules"), document(2, "two/Rules.md", "Two rules"), document(3, "two/Page.md", "Page")];
    let (before, after) = resolvers(&before_docs, &after_docs);

    let result = rewrite(Kind::Page, "See [[Rules]].\n", "one/Page.md", "two/Page.md", &before, &after);

    assert_eq!(result.content.as_deref(), Some("See [[one/Rules.md|Rules]].\n"));
    assert_eq!(result.changes.len(), 1);
    assert!(result.changes[0].source_moved);
    assert!(!result.changes[0].target_moved);
    assert_eq!(result.changes[0].target_id, 1);
}

#[test]
fn reports_an_unresolved_reference_that_the_destination_reuses() {
    let before_docs = [document(1, "old/Target.md", "Target"), document(2, "Page.md", "Page")];
    let after_docs = [document(1, "Wanted.md", "Target"), document(2, "Page.md", "Page")];
    let (before, after) = resolvers(&before_docs, &after_docs);

    let result = rewrite(Kind::Page, "See [[Wanted.md]].\n", "Page.md", "Page.md", &before, &after);

    assert_eq!(result.content, None);
    assert_eq!(result.notices, [ReferenceNotice::BecameResolved { target: "Wanted.md".to_owned(), target_id: 1 }]);
}

#[test]
fn rewrites_lcl_links_and_local_sources_without_touching_array_literals() {
    let before_docs =
        [document(1, "stories/old/flow.bpmn", "Flow"), document(2, "old/Target.md", "Target"), document(3, "stories/show.lcl", "Show")];
    let after_docs =
        [document(1, "stories/new/flow.bpmn", "Flow"), document(2, "new/Target.md", "Target"), document(3, "stories/show.lcl", "Show")];
    let (before, after) = resolvers(&before_docs, &after_docs);
    let content = concat!(
        "lcl: 1.0\ndocument:\n  id: show\n  title: Show\n",
        "views:\n  - {id: v, source: old/flow.bpmn}\n",
        "model:\n  entities:\n    - {id: a, description: \"See [[Target]]\"}\n",
        "    points: [[0, 1], [2, 3]]\n# [[Target|comment]]\n",
    );

    let result = rewrite(Kind::LonelyChart, content, "stories/show.lcl", "stories/show.lcl", &before, &after);
    let changed = result.content.expect("references changed");

    assert!(changed.contains("source: new/flow.bpmn"));
    assert!(changed.contains("description: \"See [[new/Target.md|Target]]\""));
    assert!(changed.contains("points: [[0, 1], [2, 3]]"));
    assert!(changed.contains("# [[new/Target.md|comment]]"));
}

#[test]
fn rewrites_excalidraw_fields_but_leaves_deleted_elements() {
    let before_docs = [document(1, "old/Target.md", "Target"), document(2, "drawing.excalidraw", "Drawing")];
    let after_docs = [document(1, "new/Target.md", "Target"), document(2, "drawing.excalidraw", "Drawing")];
    let (before, after) = resolvers(&before_docs, &after_docs);
    let content = r#"{"type":"excalidraw","elements":[{"type":"rectangle","link":"[[Target#Part|open]]"},{"type":"text","text":"[[Target]]","isDeleted":true}]}"#;

    let result = rewrite(Kind::Excalidraw, content, "drawing.excalidraw", "drawing.excalidraw", &before, &after);
    let changed = result.content.expect("the live link changed");

    assert!(changed.contains(r#""link":"[[new/Target.md#Part|open]]""#));
    assert!(changed.contains(r#""text":"[[Target]]","isDeleted":true"#));
    assert_eq!(result.changes.len(), 1);
}

#[test]
fn rewrites_bpmn_and_plain_drawio_without_reserializing_xml() {
    let before_docs = [document(1, "old/Target.md", "Target"), document(2, "process.bpmn", "Process"), document(3, "map.drawio", "Map")];
    let after_docs = [document(1, "new/Target.md", "Target"), document(2, "process.bpmn", "Process"), document(3, "map.drawio", "Map")];
    let (before, after) = resolvers(&before_docs, &after_docs);
    let bpmn = r#"<bpmn:definitions xmlns:bpmn="x"><bpmn:process id="p"><bpmn:task name="[[Target|Do]]"><bpmn:documentation>See [[Target]].</bpmn:documentation></bpmn:task></bpmn:process></bpmn:definitions>"#;
    let drawio = r#"<mxfile><diagram name="P"><mxGraphModel><root><mxCell value="Keep  two spaces" link="[[Target]]"/></root></mxGraphModel></diagram></mxfile>"#;

    let bpmn = rewrite(Kind::Bpmn, bpmn, "process.bpmn", "process.bpmn", &before, &after).content.expect("the BPMN links changed");
    let drawio = rewrite(Kind::Drawio, drawio, "map.drawio", "map.drawio", &before, &after).content.expect("the draw.io links changed");

    assert!(bpmn.contains("name=\"[[new/Target.md|Do]]\""));
    assert!(bpmn.contains(">See [[new/Target.md|Target]].</"));
    assert!(drawio.contains("value=\"Keep  two spaces\""));
    assert!(drawio.contains("link=\"[[new/Target.md|Target]]\""));
}

#[test]
fn refuses_invalid_structured_content_without_returning_a_partial_rewrite() {
    let before_docs = [document(1, "old/Target.md", "Target"), document(2, "drawing.excalidraw", "Drawing")];
    let after_docs = [document(1, "new/Target.md", "Target"), document(2, "drawing.excalidraw", "Drawing")];
    let (before, after) = resolvers(&before_docs, &after_docs);

    let error = rewrite_references(RewriteInput {
        kind: Kind::Excalidraw,
        content: r#"{"elements":[{"link":"[[Target]]"}"#,
        source_before: "drawing.excalidraw",
        source_after: "drawing.excalidraw",
        before: &before,
        after: &after,
    })
    .unwrap_err();

    assert_eq!(error.kind, RewriteErrorKind::InvalidContent);
}

#[test]
fn rewrites_and_reads_back_a_compressed_drawio_page() {
    let before_docs = [document(1, "old/Target.md", "Target"), document(2, "map.drawio", "Map")];
    let after_docs = [document(1, "new/Target.md", "Target"), document(2, "map.drawio", "Map")];
    let (before, after) = resolvers(&before_docs, &after_docs);
    let model = r#"<mxGraphModel><root><mxCell link="[[Target]]"/></root></mxGraphModel>"#;
    let content = format!("<mxfile><diagram name=\"P\">{}</diagram></mxfile>", packed(model));

    let result = rewrite_references(RewriteInput {
        kind: Kind::Drawio,
        content: &content,
        source_before: "map.drawio",
        source_after: "map.drawio",
        before: &before,
        after: &after,
    })
    .expect("the compressed page can be rewritten");
    let changed = result.content.expect("the compressed page changed");
    let extracted = extract(Kind::Drawio, "map.drawio", &changed);

    assert!(extracted.problems.is_empty());
    assert_eq!(extracted.links[0].target, "new/Target.md");
}

#[test]
fn keeps_an_unquoted_front_matter_relation_extractable() {
    let before_docs = [document(1, "old/Sibling.md", "Sibling"), document(2, "Page.md", "Page")];
    let after_docs = [document(1, "new/Sibling.md", "Sibling"), document(2, "Page.md", "Page")];
    let (before, after) = resolvers(&before_docs, &after_docs);
    let content = "---\ndepends-on: [[Sibling]]\n---\nText.\n";
    assert_eq!(extract(Kind::Page, "Page.md", content).links[0].target, "Sibling");

    let result = rewrite(Kind::Page, content, "Page.md", "Page.md", &before, &after);
    let changed = result.content.expect("the relation changed");
    let extracted = extract(Kind::Page, "Page.md", &changed);

    assert!(changed.contains("depends-on: [[new/Sibling.md]]"));
    assert_eq!(extracted.links[0].target, "new/Sibling.md");
    assert_eq!(after.resolve(&extracted.links[0].target, "Page.md"), Some(1));
}

#[test]
fn leaves_valid_structured_documents_byte_for_byte_when_no_reference_changes() {
    let documents = [document(1, "Target.md", "Target"), document(2, "drawing.excalidraw", "Drawing")];
    let (before, after) = resolvers(&documents, &documents);
    let content = "{\n  \"type\": \"excalidraw\",\n  \"elements\": [{\"link\": \"[[Target]]\"}]\n}\n";

    let result = rewrite(Kind::Excalidraw, content, "drawing.excalidraw", "drawing.excalidraw", &before, &after);

    assert_eq!(result.content, None);
    assert!(result.changes.is_empty());
    assert!(result.notices.is_empty());
}
