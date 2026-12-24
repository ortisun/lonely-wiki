import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import { openDb } from "../src/db.ts";
import { Principals } from "../src/principals.ts";
import { keywords } from "../src/related.ts";
import { Stories } from "../src/stories.ts";
import { View } from "../src/view.ts";
import { Wiki } from "../src/wiki.ts";

describe("the words that carry the subject of a text", () => {
  it("are the ones that are not in every text, the most written first", () => {
    expect(keywords("The settlement is when the banks pay. A settlement is final, and the bank knows it.")).toEqual(["settlement", "banks", "pay", "final", "bank", "knows"]);
    expect(keywords("A liquidação é quando os bancos pagam; não é a compensação.")).toEqual(["liquidação", "bancos", "pagam", "compensação"]);
  });

  it("leave out code, addresses and the marks of Markdown, and stop at twelve", () => {
    expect(keywords("See `settle()` at https://example.com/x and [[Clearing|the clearing]] of **cards**.")).toEqual(["clearing", "cards"]);
    expect(keywords(Array.from({ length: 30 }, (_, at) => `word${at}`).join(" "))).toHaveLength(12);
    expect(keywords("It is. So?")).toEqual([]);
  });
});

describe("the documents close to what a person writes", () => {
  let wiki: Wiki;
  let view: View;
  beforeEach(async () => {
    const db = await openDb({});
    wiki = new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
    const owner = (await new Principals(db).create({ name: "Ana", kind: "person", role: "owner" })).principal;
    view = new View(wiki, owner, []);
    await wiki.submit(owner, { message: "x", publish: true, edits: [
      { action: "write", path: "concepts/Settlement.md", content: "# Settlement\n\nThe banks pay each other the net amounts. After this the acquirer pays the shop.\n" },
      { action: "write", path: "concepts/Clearing.md", content: "# Clearing\n\nThe card network adds up what each bank owes the others.\n" },
      { action: "write", path: "concepts/Refund.md", content: "# Refund\n\nThe shop gives the money back to the buyer.\n" },
      { action: "write", path: "people/Pay.md", content: "# Pay\n\nWhat each bank pays its people.\n" },
      { action: "write", path: "templates/Concept.md", content: "# A concept\n\nThe bank and the shop.\n" },
      { action: "write", path: "notes/Today.md", content: "# Today\n\nThe bank pays the shop.\n" },
    ] });
  });

  it("are found by any of its words, the closest first, without the page itself and the templates", async () => {
    const found = await view.related("When the bank pays the shop, the acquirer keeps its fee.", "notes/Today.md");
    expect(found.map((one) => one.path)).toEqual(["concepts/Settlement.md", "people/Pay.md", "concepts/Clearing.md", "concepts/Refund.md"]);
    expect(found[0]).toMatchObject({ title: "Settlement", kind: "page" });
    expect(found[0]?.snippet).toMatch(/\u0001/);
    // The passage is of the text: the properties of a page and the source of a drawing are not shown.
    await wiki.submit(view.user, { message: "x", publish: true, edits: [
      { action: "write", path: "concepts/Acquirer.md", content: "---\ntitle: Acquirer\ntags: [bank]\n---\nThe bank of the shop.\n" },
      { action: "write", path: "flow.mmd", content: "flowchart LR\n  bank --> shop\n" },
    ] });
    const again = await view.related("the bank and the shop", "notes/Today.md", 20);
    const passage = again.find((one) => one.path === "concepts/Acquirer.md")?.snippet ?? "";
    expect(passage).toContain("\u0001bank\u0002 of the \u0001shop\u0002");
    expect(passage).not.toMatch(/title|tags/);
    expect(again.find((one) => one.path === "flow.mmd")?.snippet).toBe("");
  });

  it("are none for a text that says nothing yet", async () => {
    expect(await view.related("It is.", "notes/Today.md")).toEqual([]);
    expect(await view.related("", "notes/Today.md")).toEqual([]);
  });

  it("leave out what the reader may not read", async () => {
    const closed = new View(wiki, view.user, ["people/"]);
    expect((await closed.related("What the bank pays", "notes/Today.md")).map((one) => one.path)).not.toContain("people/Pay.md");
  });
});
