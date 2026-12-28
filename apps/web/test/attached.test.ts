// The files put in a page while it is written, which wait in one browser to be saved with it:
// that they are unsaved work, what the button that closes the editor says, and what the browser
// keeps of them, which is their names and never their bytes.
import { describe, expect, it } from "vitest";

import { closing, lostOf, namesOf, namesWith } from "../src/attached.ts";

const picture = "iVBORw0KGgo=";
const text = "# Refund\n\nThe receipt:\n\n![[payments/receipt.pdf]]\n";

describe("a file that waits to be saved with the page", () => {
  it("is unsaved work, even when the text is the one that is published", () => {
    // Someone else of the session published the text, with the embed, and not the file: it is in this browser only.
    const waits = closing({ changed: false, text, made: {}, attached: { "payments/receipt.pdf": picture }, accompanied: false });
    expect(waits).toEqual({ unsaved: true, word: "discard" });
    expect(closing({ changed: false, text, made: {}, attached: {}, accompanied: false })).toEqual({ unsaved: false, word: "close" });
  });

  it("is not unsaved work once its embed was erased from the text, since it is not saved", () => {
    expect(closing({ changed: false, text: "# Refund\n", made: {}, attached: { "payments/receipt.pdf": picture }, accompanied: false }))
      .toEqual({ unsaved: false, word: "close" });
  });

  it("is discarded by closing the editor even while others are in the text, and the button says so", () => {
    // The text stays with the others, so closing only leaves. A file is in no text: closing loses it.
    expect(closing({ changed: true, text, made: {}, attached: {}, accompanied: true })).toEqual({ unsaved: true, word: "leave" });
    expect(closing({ changed: true, text, made: {}, attached: { "payments/receipt.pdf": picture }, accompanied: true })).toEqual({ unsaved: true, word: "discard" });
    expect(closing({ changed: false, text, made: {}, attached: { "payments/receipt.pdf": picture }, accompanied: true })).toEqual({ unsaved: true, word: "discard" });
  });

  it("leaves a document made of a diagram as it was: unsaved work that the browser keeps", () => {
    const made = { "payments/receipt.pdf": "kept apart" };
    expect(closing({ changed: false, text, made, attached: {}, accompanied: false })).toEqual({ unsaved: true, word: "discard" });
    expect(closing({ changed: false, text, made, attached: {}, accompanied: true })).toEqual({ unsaved: true, word: "leave" });
    expect(closing({ changed: true, text, made: {}, attached: {}, accompanied: false })).toEqual({ unsaved: true, word: "discard" });
  });
});

describe("what the browser keeps of the files that wait", () => {
  it("is their names, read back as they were kept", () => {
    const kept = JSON.stringify(namesWith([], "payments/receipt.pdf"));
    expect(kept).toBe('["payments/receipt.pdf"]');
    expect(kept).not.toContain(picture);
    expect(namesOf(kept)).toEqual(["payments/receipt.pdf"]);
    expect(namesWith(namesOf(kept), "payments/Receipt.PDF")).toEqual(["payments/receipt.pdf"]);
    expect(namesWith(namesOf(kept), "payments/photo.png")).toEqual(["payments/receipt.pdf", "payments/photo.png"]);
  });

  it("is nothing when the storage holds something else", () => {
    for (const stored of [null, "", "{", "null", "7", '"a.png"', '{"a.png":"bytes"}']) expect(namesOf(stored)).toEqual([]);
    // Only the path of a picture or of another file that the wiki keeps is a name.
    expect(namesOf('["a.png", 7, null, "Home.md", "flow.mmd", "b.pdf", "", "no extension"]')).toEqual(["a.png", "b.pdf"]);
  });
});

describe("a file that waited and that the browser did not keep", () => {
  const nothing = { attached: {}, exists: () => false };

  it("is named while the text still embeds it and nothing is at its path", () => {
    expect(lostOf(["payments/receipt.pdf"], { ...nothing, text })).toEqual(["payments/receipt.pdf"]);
    expect(lostOf(["payments/receipt.pdf", "payments/photo.png"], { ...nothing, text })).toEqual(["payments/receipt.pdf"]);
    expect(lostOf([], { ...nothing, text })).toEqual([]);
  });

  it("is not named when it is here again, when it was saved, or when its embed is gone", () => {
    expect(lostOf(["payments/receipt.pdf"], { text, attached: { "payments/receipt.pdf": picture }, exists: () => false })).toEqual([]);
    expect(lostOf(["payments/receipt.pdf"], { text, attached: { "Payments/Receipt.pdf": picture }, exists: () => false })).toEqual([]);
    expect(lostOf(["payments/receipt.pdf"], { text, attached: {}, exists: (path) => path === "payments/receipt.pdf" })).toEqual([]);
    expect(lostOf(["payments/receipt.pdf"], { ...nothing, text: "# Refund\n" })).toEqual([]);
  });
});
