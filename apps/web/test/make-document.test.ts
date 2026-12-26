// A diagram written in the text of a page that becomes a document of its own: the text of the
// page with the embed of the document where the block was, where the document goes, the edits
// that are sent with the page, and the way back while nothing is saved.
import { EditorState } from "@codemirror/state";
import { BLOCK_KINDS, diagramBlock, diagramBlocks } from "@lonely-wiki/core/blocks";
import { describe, expect, it } from "vitest";

import { blockForEmbed, checkPlace, documentExtension, editsOf, embedForBlock, embedOf, isEmbedded, madeFrom, madeOf, placeFor, stateOf, withWaiting } from "../src/diagrams/make-document.ts";
import { blocks, blocksOf, embedHeld, held, heldBlock, hold, offer, offered } from "../src/visual/blocks-field.ts";

const page = (...parts: string[]): string => `${parts.join("\n\n")}\n`;
const sketch = (label: string): string => `{\n  "type": "excalidraw",\n  "elements": [{"type": "text", "text": "${label}"}]\n}\n`;
const flow = "graph TD\n  a --> b\n";
const apply = (text: string, change: { from: number; to: number; insert: string }): string => text.slice(0, change.from) + change.insert + text.slice(change.to);
const blockOf = (text: string, index = 0) => diagramBlocks(text)[index] as ReturnType<typeof diagramBlocks>[0];

describe("the text of a page whose diagram becomes a document", () => {
  const text = page("# Refund", "Before.", diagramBlock("mermaid", flow), "Between.", diagramBlock("excalidraw", sketch("one")), "After.");

  it("has the embed of the document where the block was, and nothing else changes", () => {
    const made = apply(text, embedForBlock(text, blockOf(text, 1), "payments/Refund drawing.excalidraw"));
    expect(made).toBe(page("# Refund", "Before.", diagramBlock("mermaid", flow), "Between.", "![[payments/Refund drawing.excalidraw]]", "After."));
    expect(diagramBlocks(made).map((block) => block.kind)).toEqual(["mermaid"]);
    const first = apply(text, embedForBlock(text, blockOf(text, 0), "Refund diagram.mmd"));
    expect(first).toBe(page("# Refund", "Before.", "![[Refund diagram.mmd]]", "Between.", diagramBlock("excalidraw", sketch("one")), "After."));
  });

  it("puts the embed on lines of its own, so that it is a figure and not a word of a paragraph", () => {
    // A block may stand against the lines around it. An embed there would be a word of their paragraph.
    const tight = `Before.\n${diagramBlock("mermaid", flow)}\nAfter.\n`;
    expect(apply(tight, embedForBlock(tight, blockOf(tight), "a.mmd"))).toBe("Before.\n\n![[a.mmd]]\n\nAfter.\n");
    const above = `Before.\n${diagramBlock("mermaid", flow)}\n\nAfter.\n`;
    expect(apply(above, embedForBlock(above, blockOf(above), "a.mmd"))).toBe("Before.\n\n![[a.mmd]]\n\nAfter.\n");
    const below = `Before.\n\n${diagramBlock("mermaid", flow)}\nAfter.\n`;
    expect(apply(below, embedForBlock(below, blockOf(below), "a.mmd"))).toBe("Before.\n\n![[a.mmd]]\n\nAfter.\n");
  });

  it("works at the start and at the end of the page, and for a block that nothing closes", () => {
    const alone = diagramBlock("bpmn", "<x/>\n");
    expect(apply(alone, embedForBlock(alone, blockOf(alone), "a.bpmn"))).toBe("![[a.bpmn]]");
    const last = `Words.\n\n${diagramBlock("bpmn", "<x/>\n")}\n`;
    expect(apply(last, embedForBlock(last, blockOf(last), "a.bpmn"))).toBe("Words.\n\n![[a.bpmn]]\n");
    const open = "Words.\n\n```mermaid\ngraph TD\n  a --> b\n";
    expect(blockOf(open).content).toBe(flow);
    expect(apply(open, embedForBlock(open, blockOf(open), "a.mmd"))).toBe("Words.\n\n![[a.mmd]]");
    const properties = `---\ntags: [x]\n---\n${diagramBlock("mermaid", flow)}\n`;
    expect(apply(properties, embedForBlock(properties, blockOf(properties), "a.mmd"))).toBe("---\ntags: [x]\n---\n\n![[a.mmd]]\n");
  });

  it("keeps the line ends of a page written with a carriage return", () => {
    const windows = `Before.\r\n${diagramBlock("mermaid", flow).replaceAll("\n", "\r\n")}\r\nAfter.\r\n`;
    expect(blockOf(windows).kind).toBe("mermaid");
    expect(apply(windows, embedForBlock(windows, blockOf(windows), "a.mmd"))).toBe("Before.\r\n\r\n![[a.mmd]]\r\n\r\nAfter.\r\n");
  });

  it("writes the embed as the page reads it", () => {
    expect(embedOf("payments/Refund drawing.excalidraw")).toBe("![[payments/Refund drawing.excalidraw]]");
  });
});

describe("the document that a diagram of a page becomes", () => {
  it("holds the diagram as the block held it", () => {
    const text = page("# Refund", diagramBlock("excalidraw", sketch("one")), diagramBlock("mermaid", "graph TD\n```\n"));
    expect(madeFrom({}, "Refund drawing.excalidraw", blockOf(text, 0).content)).toEqual({ "Refund drawing.excalidraw": sketch("one") });
    // A fence inside the diagram is of the diagram: the longer fence of the block is not.
    expect(madeFrom({ "a.bpmn": "<x/>\n" }, "b.mmd", blockOf(text, 1).content)).toEqual({ "a.bpmn": "<x/>\n", "b.mmd": "graph TD\n```\n" });
  });

  it("is read again from what the browser kept, which holds nothing but diagrams as text", () => {
    const made = { "payments/Refund drawing.excalidraw": sketch("one"), "Refund diagram.mmd": flow };
    expect(madeOf(JSON.stringify(made))).toEqual(made);
    expect(madeOf(null)).toEqual({});
    expect(madeOf("not json")).toEqual({});
    expect(madeOf("[1, 2]")).toEqual({});
    // A page, a picture, a path of no kind and a content that is no text are not documents of a diagram.
    expect(madeOf(JSON.stringify({ "a.md": "# A", "a.png": "aGVsbG8=", "a": "x", "b.mmd": 3, "c.bpmn": "<x/>" }))).toEqual({ "c.bpmn": "<x/>" });
  });

  it("exists for every kind of diagram that a page can carry, Mermaid among them", () => {
    expect(BLOCK_KINDS.map(documentExtension)).toEqual([".mmd", ".excalidraw", ".drawio", ".bpmn", ".lcl"]);
    // What is not a diagram has no document that a block becomes.
    expect((["page", "image", "file"] as const).map(documentExtension)).toEqual([null, null, null]);
  });
});

describe("the edits that are sent with the page", () => {
  const made = { "payments/Refund drawing.excalidraw": sketch("one"), "payments/Refund diagram.mmd": flow };
  const text = page("# Refund", "![[payments/Refund drawing.excalidraw]]", "Between.", "![[payments/Refund diagram.mmd]]");

  it("write each document that the text embeds, as a document that nobody wrote yet", () => {
    expect(editsOf(made, text)).toEqual([
      { action: "write", path: "payments/Refund drawing.excalidraw", content: sketch("one"), base_revision: null },
      { action: "write", path: "payments/Refund diagram.mmd", content: flow, base_revision: null },
    ]);
  });

  it("leave out a document whose embed was erased from the text: nothing would show it", () => {
    const erased = text.replace("![[payments/Refund diagram.mmd]]", "Words.");
    expect(editsOf(made, erased).map((edit) => edit.path)).toEqual(["payments/Refund drawing.excalidraw"]);
    expect(editsOf(made, "# Refund\n")).toEqual([]);
    expect(editsOf({}, text)).toEqual([]);
  });

  it("find an embed whatever the case of its letters, with other words or a heading after the path", () => {
    expect(isEmbedded("![[PAYMENTS/refund diagram.MMD]]", "payments/Refund diagram.mmd")).toBe(true);
    expect(isEmbedded("![[a.mmd|The flow]]", "a.mmd")).toBe(true);
    expect(isEmbedded("See a.mmd.", "a.mmd")).toBe(false);
  });

  it("carry the files put in the page beside the documents made of its diagrams", () => {
    const both = { ...made, "payments/receipt.png": "aGVsbG8=" };
    expect(editsOf(both, `${text}\n![[payments/receipt.png]]\n`).map((edit) => edit.path))
      .toEqual(["payments/Refund drawing.excalidraw", "payments/Refund diagram.mmd", "payments/receipt.png"]);
  });
});

describe("the documents that the text of the page is read against", () => {
  const entry = (id: number, path: string, kind: "page" | "mermaid") => ({ id, path, kind, title: path, tags: [], updated_at: "2026-12-26", author: "Ana", current_revision_id: id });
  const documents = [entry(1, "Home.md", "page"), entry(2, "Flow.mmd", "mermaid")];

  it("are those of the wiki and those that wait, so an embed of one that waits names something", () => {
    const all = withWaiting(documents, ["payments/Refund drawing.excalidraw", "payments/receipt.png"]);
    expect(all.map((one) => [one.id, one.path, one.kind, one.title])).toEqual([
      [1, "Home.md", "page", "Home.md"], [2, "Flow.mmd", "mermaid", "Flow.mmd"],
      [-1, "payments/Refund drawing.excalidraw", "excalidraw", "Refund drawing"], [-2, "payments/receipt.png", "image", "receipt"],
    ]);
  });

  it("are the same list when nothing waits, and a path that the wiki has is not there twice", () => {
    expect(withWaiting(documents, [])).toBe(documents);
    expect(withWaiting(documents, ["FLOW.mmd", "no kind"])).toBe(documents);
  });
});

describe("where the document of a diagram goes", () => {
  const free = (): boolean => false;

  it("is the folder of the page, the name that is given and the extension of the kind", () => {
    expect(placeFor("payments/Refund.md", "excalidraw", "Refund drawing", free)).toBe("payments/Refund drawing.excalidraw");
    expect(placeFor("payments/cards/Refund.md", "mermaid", "Refund diagram", free)).toBe("payments/cards/Refund diagram.mmd");
    expect(placeFor("Refund.md", "lonely-chart", "Refund story", free)).toBe("Refund story.lcl");
    expect(placeFor("Refund.md", "bpmn", "Refund process", free)).toBe("Refund process.bpmn");
    expect(placeFor("Refund.md", "drawio", "Refund diagram", free)).toBe("Refund diagram.drawio");
  });

  it("gets a number when the name is taken", () => {
    const taken = new Set(["payments/refund drawing.excalidraw", "payments/refund drawing 2.excalidraw"]);
    expect(placeFor("payments/Refund.md", "excalidraw", "Refund drawing", (path) => taken.has(path.toLowerCase()))).toBe("payments/Refund drawing 3.excalidraw");
  });

  const none = { exists: free, waits: free };

  it("is what the person wrote, in its one spelling", () => {
    expect(checkPlace("  /payments/Flow.excalidraw ", "excalidraw", none)).toEqual({ path: "payments/Flow.excalidraw" });
    expect(checkPlace("Flow.mmd", "mermaid", none)).toEqual({ path: "Flow.mmd" });
    // The XML spelling of a story is a story too.
    expect(checkPlace("Flow.lcl.xml", "lonely-chart", none)).toEqual({ path: "Flow.lcl.xml" });
  });

  it("gets the extension of the kind when the person left it out", () => {
    expect(checkPlace("payments/Flow", "excalidraw", none)).toEqual({ path: "payments/Flow.excalidraw" });
    expect(checkPlace("payments/Flow v1.2", "bpmn", none)).toEqual({ path: "payments/Flow v1.2.bpmn" });
  });

  it("is refused with the extension of another kind", () => {
    expect(checkPlace("payments/Flow.md", "excalidraw", none)).toEqual({ problem: { why: "kind", path: "payments/Flow.md", extension: ".excalidraw" } });
    expect(checkPlace("Flow.bpmn", "drawio", none)).toEqual({ problem: { why: "kind", path: "Flow.bpmn", extension: ".drawio" } });
  });

  it("is refused when a document is there already, or waits there to be saved with the page", () => {
    const exists = (path: string): boolean => path.toLowerCase() === "payments/flow.excalidraw";
    expect(checkPlace("payments/FLOW.excalidraw", "excalidraw", { exists, waits: free })).toEqual({ problem: { why: "exists", path: "payments/FLOW.excalidraw" } });
    expect(checkPlace("payments/Flow", "excalidraw", { exists, waits: free })).toEqual({ problem: { why: "exists", path: "payments/Flow.excalidraw" } });
    expect(checkPlace("payments/Flow.excalidraw", "excalidraw", { exists: free, waits: exists })).toEqual({ problem: { why: "waits", path: "payments/Flow.excalidraw" } });
  });

  it("is refused when it is not a path of the wiki, with what the rule of the paths says", () => {
    expect(checkPlace("", "mermaid", none)).toEqual({ problem: { why: "path", said: "The path is empty." } });
    expect(checkPlace("payments/", "mermaid", none)).toMatchObject({ problem: { why: "path" } });
    expect(checkPlace("../Flow.mmd", "mermaid", none)).toMatchObject({ problem: { why: "path" } });
    expect(checkPlace("Flow#1.mmd", "mermaid", none)).toMatchObject({ problem: { why: "path" } });
  });
});

describe("a document that waits, put back in the page", () => {
  const text = page("# Refund", "Before.", diagramBlock("excalidraw", sketch("one")), "After.");
  const path = "payments/Refund drawing.excalidraw";
  const made = apply(text, embedForBlock(text, blockOf(text), path));

  it("is the block again where its embed stands, so the page is as it was", () => {
    const change = blockForEmbed(made, path, "excalidraw", sketch("one"));
    expect(change && apply(made, change)).toBe(text);
  });

  it("stands on lines of its own, wherever the embed was moved to", () => {
    const moved = "Before, ![[payments/refund drawing.EXCALIDRAW]] and after.\n";
    const change = blockForEmbed(moved, path, "excalidraw", sketch("one"));
    expect(change && apply(moved, change)).toBe(`Before, \n\n${diagramBlock("excalidraw", sketch("one"))}\n\n and after.\n`);
    expect(diagramBlocks((change && apply(moved, change)) ?? "").map((block) => block.content)).toEqual([sketch("one")]);
  });

  it("waits while the text embeds it, is back after an undo, and is loose when nothing shows it", () => {
    expect(stateOf(made, path, sketch("one"))).toBe("waits");
    // Undo wrote the block again: the page is as it was, and nothing needs to be said.
    expect(stateOf(text, path, sketch("one"))).toBe("back");
    expect(stateOf(made.replace(`![[${path}]]`, "Words."), path, sketch("one"))).toBe("loose");
    // A block with another drawing, or of another kind, is not this document.
    expect(stateOf(text, path, sketch("two"))).toBe("loose");
    expect(stateOf(text, "payments/Refund diagram.mmd", sketch("one"))).toBe("loose");
  });

  it("has no place when the embed was erased", () => {
    expect(blockForEmbed("# Refund\n", path, "excalidraw", sketch("one"))).toBeNull();
    // A link is not an embed.
    expect(blockForEmbed(`See [[${path}]].\n`, path, "excalidraw", sketch("one"))).toBeNull();
  });
});

describe("the diagram of the editor of a page that becomes a document", () => {
  const first = "flowchart LR\n  a --> b\n";
  const text = page("Start.", diagramBlock("mermaid", first), "Middle.", diagramBlock("excalidraw", sketch("one")), "End.");
  const opened = (index: number): EditorState => {
    const state = EditorState.create({ doc: text, extensions: [blocks, held, offered] });
    return state.update({ effects: hold.of(blocksOf(state)[index]?.start ?? -1) }).state;
  };

  it("leaves the text for its embed, and the answer holds the diagram", () => {
    const moved = embedHeld(opened(1), "excalidraw", "Start drawing.excalidraw");
    expect(moved?.content).toBe(sketch("one"));
    const after = opened(1).update(moved?.spec ?? {}).state;
    expect(after.doc.toString()).toBe(page("Start.", diagramBlock("mermaid", first), "Middle.", "![[Start drawing.excalidraw]]", "End."));
    // The caret stands after the embed, and no block is held any more.
    expect(after.selection.main.head).toBe(after.doc.toString().indexOf("]]") + 2);
    expect(heldBlock(after, "excalidraw")).toEqual({ block: undefined, at: after.doc.length });
  });

  it("is followed through what is written before it while the form is open", () => {
    const pushed = opened(0).update({ changes: { from: 0, insert: "A line before.\n\n" } }).state;
    const moved = embedHeld(pushed, "mermaid", "a.mmd");
    expect(moved?.content).toBe(first);
    expect(pushed.update(moved?.spec ?? {}).state.doc.toString())
      .toBe(`A line before.\n\n${page("Start.", "![[a.mmd]]", "Middle.", diagramBlock("excalidraw", sketch("one")), "End.")}`);
  });

  it("is the diagram as the text has it now, when someone changed it meanwhile", () => {
    const at = text.indexOf("a --> b");
    const theirs = opened(0).update({ changes: { from: at, to: at + 1, insert: "theirs" } }).state;
    expect(embedHeld(theirs, "mermaid", "a.mmd")?.content).toBe("flowchart LR\n  theirs --> b\n");
  });

  it("is nothing when the block is gone, or when no block was opened", () => {
    const block = blocksOf(opened(0))[0] as ReturnType<typeof diagramBlocks>[0];
    const removed = opened(0).update({ changes: { from: block.start, to: block.end } }).state;
    expect(embedHeld(removed, "mermaid", "a.mmd")).toBeNull();
    expect(embedHeld(EditorState.create({ doc: text, extensions: [blocks, held] }), "mermaid", "a.mmd")).toBeNull();
    // The block that is held is of another kind than the one that was asked for.
    expect(embedHeld(opened(0), "bpmn", "a.bpmn")).toBeNull();
  });

  it("is offered only when the editor says so, as while nobody else writes the page", () => {
    const state = EditorState.create({ doc: text, extensions: [blocks, held, offered] });
    expect(state.field(offered)).toBe(false);
    const alone = state.update({ effects: offer.of(true) }).state;
    expect(alone.field(offered)).toBe(true);
    // What is written does not change the offer. Someone who arrives does.
    expect(alone.update({ changes: { from: 0, insert: "x" } }).state.field(offered)).toBe(true);
    expect(alone.update({ effects: offer.of(false) }).state.field(offered)).toBe(false);
  });
});
