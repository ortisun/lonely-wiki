import { describe, expect, it } from "vitest";

import { cite } from "../src/cite.ts";

const paper = {
  title: "Card payments & the cost of settlement", authors: ["Ana Lima", "Bia C. Reis", "The Payments Group"], year: 2021,
  where: "Journal of Payments", doi: "10.1000/Example.42", url: "https://doi.org/10.1000/Example.42", kind: "journal-article",
};

describe("a paper cited in a page", () => {
  it("is a note at the foot, named after its first author and its year", () => {
    expect(cite(paper, "Text.")).toEqual({
      mark: "[^lima2021]",
      note: "[^lima2021]: Ana Lima, Bia C. Reis and The Payments Group (2021). Card payments & the cost of settlement. *Journal of Payments*. <https://doi.org/10.1000/Example.42>",
    });
  });

  it("takes another name when the page has that note already, and the same when it is the same paper", () => {
    const other = "Text.[^lima2021]\n\n[^lima2021]: Ana Lima (2021). Another work. <https://doi.org/10.1000/other>\n";
    expect(cite(paper, other).mark).toBe("[^lima2021b]");
    const same = `Text.[^lima2021]\n\n${cite(paper, "").note}\n`;
    expect(cite(paper, same)).toEqual({ mark: "[^lima2021]", note: null });
  });

  it("says what it knows and no more", () => {
    const bare = { ...paper, authors: [], year: null, where: "" };
    expect(cite(bare, "")).toEqual({ mark: "[^card]", note: "[^card]: Card payments & the cost of settlement. <https://doi.org/10.1000/Example.42>" });
    expect(cite({ ...paper, authors: ["Ana Lima", "B", "C", "D"] }, "").note).toMatch(/^\[\^lima2021\]: Ana Lima and others \(2021\)\. /);
    expect(cite({ ...paper, authors: ["José Ávila-Sá"] }, "").mark).toBe("[^avilasa2021]");
  });

  it("writes a title so that its marks stay words", () => {
    expect(cite({ ...paper, title: "A *new* way_of paying" }, "").note).toContain("A \\*new\\* way\\_of paying.");
  });
});
