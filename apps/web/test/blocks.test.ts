// A diagram written in the text of a page, as the screens handle it: the text of the page with
// one block replaced or removed, the block found again after the page changed, which place of
// the drawn page is which block, what is folded, and what the comparison of two versions shows.
import { EditorState } from "@codemirror/state";
import { diagramBlock, diagramBlocks } from "@lonely-wiki/core/blocks";
import { describe, expect, it } from "vitest";

import { blocks, blocksOf, held, heldBlock, hold } from "../src/visual/blocks-field.ts";
import { MOST_BYTES, blockAgain, changedDiagrams, isLong, isTooLarge, mermaidPlaces, removalOf, replaceBlock, sizeOf, withoutBlock, withoutDrawings } from "../src/diagrams/blocks.ts";

const page = (...parts: string[]): string => `${parts.join("\n\n")}\n`;
const sketch = (label: string): string => `{\n  "type": "excalidraw",\n  "elements": [{"type": "text", "text": "${label}"}]\n}\n`;

describe("the text of a page with one of its diagrams changed", () => {
  const text = page("# Flow", diagramBlock("mermaid", "graph TD\n  a --> b\n"), "Between.", diagramBlock("excalidraw", sketch("one")), "After.");
  const [first, second] = diagramBlocks(text) as [ReturnType<typeof diagramBlocks>[0], ReturnType<typeof diagramBlocks>[0]];

  it("replaces the block and nothing else", () => {
    expect(replaceBlock(text, second, sketch("two"))).toBe(text.replace('"one"', '"two"'));
    expect(replaceBlock(text, first, "graph LR\n  a --> c")).toBe(text.replace("graph TD\n  a --> b", "graph LR\n  a --> c"));
    // The fence grows when the new diagram holds one.
    const fenced = replaceBlock(text, first, "graph TD\n```\n");
    expect(diagramBlocks(fenced).map((block) => block.content)).toEqual(["graph TD\n```\n", sketch("one")]);
    expect(fenced.startsWith("# Flow\n\n````mermaid\n")).toBe(true);
  });

  it("removes the block with one of the empty lines around it", () => {
    expect(withoutBlock(text, second)).toBe(page("# Flow", diagramBlock("mermaid", "graph TD\n  a --> b\n"), "Between.", "After."));
    expect(withoutBlock(text, first)).toBe(page("# Flow", "Between.", diagramBlock("excalidraw", sketch("one")), "After."));
    const only = diagramBlock("bpmn", "<x/>");
    expect(withoutBlock(only, diagramBlocks(only)[0]!)).toBe("");
    expect(withoutBlock(`a\n${only}\nb\n`, diagramBlocks(`a\n${only}\nb\n`)[0]!)).toBe("a\nb\n");
    expect(withoutBlock(`a\n\n${only}`, diagramBlocks(`a\n\n${only}`)[0]!)).toBe("a\n");
  });

  it("finds the block again after the page changed around it", () => {
    const was = { kind: second.kind, content: second.content, index: 1 };
    expect(blockAgain(text, was)).toEqual(second);
    const moved = `New words.\n\n${text}`;
    expect(blockAgain(moved, was)?.start).toBe(second.start + 12);
    // Another diagram was written before it: the block is the one with the same drawing.
    const pushed = text.replace("Between.", `${diagramBlock("excalidraw", sketch("zero"))}\n\nBetween.`);
    expect(blockAgain(pushed, was)?.content).toBe(sketch("one"));
    // Someone changed the drawing: the block of the same place and kind is theirs.
    const theirs = text.replace('"one"', '"uno"');
    expect(blockAgain(theirs, was)).toBeNull();
    expect(diagramBlocks(theirs)[1]?.content).toBe(sketch("uno"));
    // Two blocks with the same drawing, and neither at the place of before: nobody knows which.
    const twice = page(diagramBlock("excalidraw", sketch("one")), diagramBlock("excalidraw", sketch("one")));
    expect(blockAgain(twice, { ...was, index: 5 })).toBeNull();
    expect(blockAgain(twice, { ...was, index: 1 })?.start).toBe(diagramBlocks(twice)[1]?.start);
    expect(blockAgain("No diagram.\n", was)).toBeNull();
  });
});

describe("a Mermaid diagram of the drawn page", () => {
  const blocks = diagramBlocks(page(
    diagramBlock("mermaid", "graph TD\n"), diagramBlock("bpmn", "<x/>"), diagramBlock("mermaid", "graph LR\n"), diagramBlock("mermaid", "graph TD\n"),
  ));

  it("is the block of the same number when the page draws every block", () => {
    expect(mermaidPlaces(["graph TD\n", "graph LR\n", "graph TD\n"], blocks)).toEqual([0, 2, 3]);
  });

  it("is found by its text when the page also draws diagrams that are not blocks", () => {
    // A diagram inside a list is drawn by the page and is no block of the rule.
    expect(mermaidPlaces(["graph TD\n", "graph BT\n", "graph LR\n", "graph TD\n"], blocks)).toEqual([null, null, 2, null]);
    expect(mermaidPlaces(["graph LR\n"], blocks)).toEqual([2]);
    expect(mermaidPlaces(["graph TD\n"], blocks)).toEqual([null]);
    expect(mermaidPlaces([], blocks)).toEqual([]);
    expect(mermaidPlaces(["graph TD\n"], [])).toEqual([null]);
  });
});

describe("a long diagram in the Markdown of a page", () => {
  it("is folded above twenty lines or two thousand characters", () => {
    const lines = (count: number) => Array.from({ length: count }, (_, index) => `  n${index} --> n${index + 1}`).join("\n");
    expect(isLong(`${lines(20)}\n`)).toBe(false);
    expect(isLong(`${lines(21)}\n`)).toBe(true);
    expect(isLong(lines(21))).toBe(true);
    expect(isLong("x".repeat(2000))).toBe(false);
    expect(isLong("x".repeat(2001))).toBe(true);
    expect(isLong("")).toBe(false);
  });

  it("says its lines and its size", () => {
    expect(sizeOf("")).toEqual({ lines: 0, bytes: 0 });
    expect(sizeOf("a\nb\n")).toEqual({ lines: 2, bytes: 4 });
    expect(sizeOf("a\nb")).toEqual({ lines: 2, bytes: 3 });
    expect(sizeOf("é\n")).toEqual({ lines: 1, bytes: 3 });
  });

  it("is too large for a page above one mebibyte, counted in bytes", () => {
    expect(MOST_BYTES).toBe(1024 * 1024);
    expect(isTooLarge("x".repeat(MOST_BYTES))).toBe(false);
    expect(isTooLarge("x".repeat(MOST_BYTES + 1))).toBe(true);
    // A letter with an accent is two bytes, so half as many of them fill the room.
    expect(isTooLarge("é".repeat(MOST_BYTES / 2))).toBe(false);
    expect(isTooLarge(`${"é".repeat(MOST_BYTES / 2)}x`)).toBe(true);
  });
});

describe("two versions of a page with diagrams", () => {
  const before = page("# Flow", diagramBlock("excalidraw", sketch("one")), "Words.", diagramBlock("mermaid", "graph TD\n"), diagramBlock("bpmn", "<x/>\n"));
  const after = page("# Flow", diagramBlock("excalidraw", sketch("two")), "Other words.", diagramBlock("mermaid", "graph LR\n"), diagramBlock("bpmn", "<x/>\n"), diagramBlock("drawio", "<mxfile/>\n"));

  it("names each changed diagram with its two drawings", () => {
    expect(changedDiagrams(before, after)).toEqual([
      { kind: "excalidraw", before: sketch("one"), after: sketch("two") },
      { kind: "mermaid", before: "graph TD\n", after: "graph LR\n" },
      { kind: "drawio", before: null, after: "<mxfile/>\n" },
    ]);
    expect(changedDiagrams(after, before)).toEqual([
      { kind: "excalidraw", before: sketch("two"), after: sketch("one") },
      { kind: "mermaid", before: "graph LR\n", after: "graph TD\n" },
      { kind: "drawio", before: "<mxfile/>\n", after: null },
    ]);
    expect(changedDiagrams(before, before)).toEqual([]);
    // A diagram that only moved in the page did not change.
    const moved = page("# Flow", diagramBlock("bpmn", "<x/>\n"), diagramBlock("excalidraw", sketch("one")), "Words.", diagramBlock("mermaid", "graph TD\n"));
    expect(changedDiagrams(before, moved)).toEqual([]);
  });

  it("puts one line in the place of a drawing, so that the lines of the page are read", () => {
    const lines = withoutDrawings(before, after);
    const [was, now] = [lines.before.split("\n"), lines.after.split("\n")];
    // The JSON and the XML are gone, and the text of Mermaid stays, as the text that it is.
    expect(lines.before).not.toContain("elements");
    expect(lines.after).not.toContain("mxfile");
    expect(lines.before).toContain("```mermaid\ngraph TD\n```");
    // The six lines of the sketch and the three of the process are one line each.
    expect(was).toHaveLength(before.split("\n").length - 5 - 2);
    // The line of a drawing that changed differs, and the one of a drawing that stayed is the same.
    expect(was[2]).not.toBe(now[2]);
    expect(lines.drawing(was[2]!)).toEqual({ kind: "excalidraw", lines: 4 });
    expect(lines.drawing(now[2]!)).toEqual({ kind: "excalidraw", lines: 4 });
    expect(was.filter((line) => lines.drawing(line)?.kind === "bpmn")).toEqual(now.filter((line) => lines.drawing(line)?.kind === "bpmn"));
    expect(lines.drawing(now.at(-2)!)).toEqual({ kind: "drawio", lines: 1 });
    expect(lines.drawing("Words.")).toBeNull();
    expect(lines.drawing("")).toBeNull();
  });

  it("leaves a page without drawings as it is", () => {
    const text = page("# Flow", "```js\nlet a;\n```", diagramBlock("mermaid", "graph TD\n"));
    expect(withoutDrawings(text, `${text}More.\n`)).toMatchObject({ before: text, after: `${text}More.\n` });
  });
});

describe("the diagram that someone edits while others write the page", () => {
  const first = "flowchart LR\n  a --> b\n";
  const second = "flowchart LR\n  c --> d\n";
  const text = page("Before.", diagramBlock("mermaid", first), diagramBlock("mermaid", second), "After.");
  const opened = (): EditorState => {
    const state = EditorState.create({ doc: text, extensions: [blocks, held] });
    return state.update({ effects: hold.of(blocksOf(state)[0]?.start ?? -1) }).state;
  };
  const start = text.indexOf("```mermaid");

  it("follows the block when someone writes before it, and sees what they wrote inside it", () => {
    const moved = opened().update({ changes: { from: 0, insert: "A new first line.\n\n" } }).state;
    expect(heldBlock(moved, "mermaid").block?.content).toBe(first);
    const inside = moved.update({ changes: { from: moved.doc.toString().indexOf("  a --> b"), insert: "  a --> z\n" } }).state;
    expect(heldBlock(inside, "mermaid").block?.content).toBe(`flowchart LR\n  a --> z\n  a --> b\n`);
  });

  it("finds the drawing that someone else put in the place of the block", () => {
    const end = start + diagramBlock("mermaid", first).length;
    const theirs = opened().update({ changes: { from: start, to: end, insert: diagramBlock("mermaid", "flowchart LR\n  theirs --> b\n") } }).state;
    expect(heldBlock(theirs, "mermaid").block?.content).toBe("flowchart LR\n  theirs --> b\n");
  });

  it("does not take the next diagram for a block that someone removed", () => {
    // The first block goes with the blank line after it, so the second one starts where it stood.
    const end = text.indexOf("```mermaid", start + 1);
    const removed = opened().update({ changes: { from: start, to: end } }).state;
    expect(blocksOf(removed)[0]).toMatchObject({ start, content: second });
    expect(heldBlock(removed, "mermaid")).toEqual({ block: undefined, at: start });
    // What is written afterwards does not bring it back.
    const later = removed.update({ changes: { from: 0, insert: "Up.\n" } }).state;
    expect(heldBlock(later, "mermaid")).toEqual({ block: undefined, at: start + 4 });
  });

  it("sees a block go when it is removed beside one that begins with the same words", () => {
    const state = opened();
    const [one] = blocksOf(state);
    const change = removalOf(text, one as never);
    expect(text.slice(0, change.from) + text.slice(change.to)).toBe(withoutBlock(text, one as never));
    expect(change.from).toBe(start);
    expect(heldBlock(state.update({ changes: change }).state, "mermaid").block).toBeUndefined();
  });

  it("holds nothing before a diagram is opened, and after it is let go", () => {
    const state = EditorState.create({ doc: text, extensions: [blocks, held] });
    expect(heldBlock(state, "mermaid")).toEqual({ block: undefined, at: text.length });
    expect(heldBlock(opened().update({ effects: hold.of(null) }).state, "mermaid")).toEqual({ block: undefined, at: text.length });
  });
});
