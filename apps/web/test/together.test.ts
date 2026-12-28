import { describe, expect, it } from "vitest";
import * as Y from "yjs";

import { COLORS } from "../src/together-state.ts";
import { rewrite } from "../src/together.ts";

const text = (content: string): Y.Text => {
  const doc = new Y.Doc();
  doc.getText("text").insert(0, content);
  return doc.getText("text");
};

describe("writing a draft over the text of a session", () => {
  it("changes only what differs, so what others write around it stays", () => {
    const mine = text("One line.\nTwo lines.\nThree lines.\n");
    const theirs = new Y.Doc();
    Y.applyUpdate(theirs, Y.encodeStateAsUpdate(mine.doc as Y.Doc));
    // Someone else writes at the end while the draft changes the middle.
    theirs.getText("text").insert(theirs.getText("text").length, "Four lines.\n");
    rewrite(mine, mine.toString(), "One line.\nTwo short lines.\nThree lines.\n");
    Y.applyUpdate(mine.doc as Y.Doc, Y.encodeStateAsUpdate(theirs));
    Y.applyUpdate(theirs, Y.encodeStateAsUpdate(mine.doc as Y.Doc));
    expect(mine.toString()).toBe("One line.\nTwo short lines.\nThree lines.\nFour lines.\n");
    expect(theirs.getText("text").toString()).toBe(mine.toString());
  });

  it("writes nothing when the two are the same, and everything over an empty text", () => {
    const same = text("As it was.");
    let edits = 0;
    (same.doc as Y.Doc).on("update", () => { edits += 1; });
    rewrite(same, "As it was.", "As it was.");
    expect([same.toString(), edits]).toEqual(["As it was.", 0]);
    const empty = text("");
    rewrite(empty, "", "All new.");
    expect(empty.toString()).toBe("All new.");
  });

  it("never cuts a character of two units in half", () => {
    // The two faces share their first unit and differ in the second.
    const faces = text("a😀b");
    rewrite(faces, "a😀b", "a😁b");
    expect(faces.toString()).toBe("a😁b");
    const end = text("a😀");
    rewrite(end, "a😀", "a😀😀");
    expect(end.toString()).toBe("a😀😀");
  });
});

describe("the colors of the cursors", () => {
  const light = (color: string): number => {
    const [r, g, b] = [1, 3, 5].map((at) => parseInt(color.slice(at, at + 2), 16) / 255).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)) as [number, number, number];
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const contrast = (one: string, other: string): number => {
    const [high, low] = [light(one), light(other)].sort((a, b) => b - a) as [number, number];
    return (high + 0.05) / (low + 0.05);
  };

  it("carry a white name, and show on the light page and on the dark one", () => {
    expect(COLORS).toHaveLength(6);
    for (const color of COLORS) {
      expect(contrast(color, "#ffffff"), color).toBeGreaterThanOrEqual(4.5);
      expect(contrast(color, "#1e222a"), color).toBeGreaterThanOrEqual(3);
    }
  });
});
