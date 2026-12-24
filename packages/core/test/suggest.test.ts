import { describe, expect, it } from "vitest";

import { type Named, advice, mentions, paragraphAt } from "../src/suggest.ts";

const documents: Named[] = [
  { path: "concepts/Settlement.md", title: "Settlement", kind: "page" },
  { path: "concepts/Card network.md", title: "Card network", kind: "page" },
  { path: "concepts/Network.md", title: "Network", kind: "page" },
  { path: "concepts/Clearing.md", title: "Compensação", kind: "page" },
  { path: "diagrams/authorization.bpmn", title: "Authorize a payment", kind: "bpmn" },
  { path: "a/Fees.md", title: "Fees", kind: "page" },
  { path: "b/Fees.md", title: "Fees", kind: "page" },
  { path: "templates/Decision.md", title: "Decision", kind: "page" },
  { path: "Api.md", title: "API", kind: "page" },
];
const found = (content: string, path = "notes/Today.md") => mentions(content, documents, path).map(({ words, link }) => [words, link]);

describe("the words of a page that name a document", () => {
  it("finds the first place of each, as the person wrote it", () => {
    expect(found("The settlement comes a day later. Settlement is final.")).toEqual([["settlement", "[[Settlement|settlement]]"]]);
    expect(found("Settlement is final.")).toEqual([["Settlement", "[[Settlement]]"]]);
  });

  it("gives where the words are, for the editor to replace them", () => {
    const content = "---\ntitle: Today\n---\nAfter the settlement.\n";
    const [one] = mentions(content, documents, "notes/Today.md");
    expect(content.slice(one?.from, one?.to)).toBe("settlement");
    expect(one).toMatchObject({ path: "concepts/Settlement.md", title: "Settlement" });
  });

  it("prefers the longer name, and reads without accents", () => {
    expect(found("The card network decides.")).toEqual([["card network", "[[Card network|card network]]"]]);
    expect(found("Depois vem a compensacao.")).toEqual([["compensacao", "[[Compensação|compensacao]]"]]);
  });

  it("finds a name by the file as well as by the title", () => {
    expect(found("See clearing.")).toEqual([["clearing", "[[Clearing|clearing]]"]]);
    expect(found("We draw how to authorize a payment.")).toEqual([["authorize a payment", "[[Authorize a payment|authorize a payment]]"]]);
  });

  it("leaves what is a link, code, an address, a heading or the properties", () => {
    expect(found("[[Settlement]] and then settlement again.")).toEqual([]);
    expect(found("See [the settlement](https://example.com/settlement).")).toEqual([]);
    expect(found("Run `settlement --now`.\n\n```\nsettlement\n```\n")).toEqual([]);
    expect(found("## Settlement\n\nText.")).toEqual([]);
    expect(found("---\ntitle: Settlement of today\n---\nText.")).toEqual([]);
    expect(found("https://example.com/settlement")).toEqual([]);
    expect(found("As was measured.[^lima2021]\n\n[^lima2021]: Ana Lima (2021). The settlement of cards. <https://doi.org/10.1000/a>\n")).toEqual([]);
  });

  it("leaves a part of a longer word, a name that two documents have, a template, a short name and the page itself", () => {
    expect(found("The resettlements grew.")).toEqual([]);
    expect(found("The fees grew.")).toEqual([]);
    expect(found("The decision was made.")).toEqual([]);
    expect(found("The API answers.")).toEqual([]);
    expect(found("Settlement is this page.", "concepts/Settlement.md")).toEqual([]);
  });
});

const told = (content: string, path = "notes/Today.md") => advice(content, documents, path).map(({ kind, words }) => [kind, words]);

describe("what a text could say better", () => {
  it("finds a sentence too long to follow, and a paragraph too long to scan", () => {
    const long = `${Array.from({ length: 41 }, (_, at) => `word${at}`).join(" ")}.`;
    expect(told(`Short one. ${long} Short two.`)).toEqual([["long-sentence", "word0 word1 word2 word3 word4 word5…"]]);
    const paragraph = Array.from({ length: 16 }, () => "Ten words are in this sentence that is quite short.").join(" ");
    expect(told(paragraph).map(([kind]) => kind)).toEqual(["long-paragraph"]);
    // A list and a table are scanned by their shape, whatever their length.
    expect(told(Array.from({ length: 60 }, (_, at) => `*   item number ${at} of the list`).join("\n"))).toEqual([]);
  });

  it("finds a word written twice, and what was left for later", () => {
    expect(told("The issuer answers in in two seconds.")).toEqual([["repeated-word", "in in"]]);
    expect(told("The fee is TODO percent. Who pays???")).toEqual([["left-for-later", "TODO"], ["left-for-later", "???"]]);
    expect(told("`in in` and [[in]] in.")).toEqual([["names-nothing", "in"]]);
  });

  it("finds a heading that skips a level, and a picture that says nothing to who cannot see it", () => {
    expect(told("Opening.\n\n## One\n\n#### Deep\n\n### Fine\n")).toEqual([["heading-skips", "#### Deep"]]);
    expect(told("![](https://example.com/a.png) and ![a chart](b.png)")).toEqual([["picture-without-words", "![](https://example.com/a.png)"]]);
  });

  it("asks for an opening before the sections", () => {
    expect(told("# Title\n\n## One\n\nText.\n\n## Two\n\nText.\n")).toEqual([["no-opening", "## One"]]);
    expect(told("# Title\n\nWhat this page is about.\n\n## One\n\nText.\n\n## Two\n\nText.\n")).toEqual([]);
    expect(told("## One\n\nText.\n")).toEqual([]);
  });

  it("finds a link to a document that nobody wrote, and a title that another page has", () => {
    expect(told("See [[Chargeback]] and [[Settlement]] and ![[missing.bpmn]].")).toEqual([["names-nothing", "Chargeback"], ["names-nothing", "missing.bpmn"]]);
    const same = advice("---\ntitle: settlement\n---\nText.", documents, "notes/Today.md");
    expect(same).toEqual([{ kind: "same-title", from: 0, to: 0, words: "settlement", other: "concepts/Settlement.md" }]);
    expect(told("---\ntitle: Settlement\n---\nText.", "concepts/Settlement.md")).toEqual([]);
  });

  it("gives each place in the text, in the order of the text", () => {
    const content = "Text text.\n\n```\nTODO in code\n```\n\nAnd TODO here.";
    const all = advice(content, documents, "notes/Today.md");
    expect(all.map(({ kind }) => kind)).toEqual(["repeated-word", "left-for-later"]);
    expect(content.slice(all[1]?.from, all[1]?.to)).toBe("TODO");
  });
});

describe("the paragraph where the person writes", () => {
  it("is the lines around the cursor, without the properties", () => {
    const content = "---\ntitle: A\n---\nFirst paragraph\nof two lines.\n\nSecond.\n";
    expect(paragraphAt(content, content.indexOf("two"))).toBe("First paragraph\nof two lines.");
    expect(paragraphAt(content, content.length)).toBe("Second.");
    expect(paragraphAt(content, 2)).toBe("First paragraph\nof two lines.");
  });
});
