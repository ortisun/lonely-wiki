import { describe, expect, it } from "vitest";

import type { HighlightedDocument } from "../src/api.ts";
import { notebookOf } from "../src/notebook.ts";

const one = (id: number, quote: string, note = ""): HighlightedDocument["highlights"][number] => ({ id, quote, note, created_at: "2026-12-25T12:00:00Z" });
const all: HighlightedDocument[] = [
  { path: "concepts/Issuer.md", title: "Issuer", highlights: [one(3, "The bank that gave the card"), one(4, "It answers in two seconds", "Compare with the acquirer.")] },
  { path: "concepts/Settlement.md", title: "Settlement", highlights: [one(1, "The banks pay each other the net amounts")] },
  { path: "decisions/Retry.md", title: "One retry", highlights: [one(2, "A second attempt costs a fee", "  "), one(5, "Liquidação no dia seguinte", "Rever a tarifa de liquidação")] },
];

describe("the notebook of a reader", () => {
  it("counts every highlight, the ones with a note and the pages, whatever is shown", () => {
    const whole = notebookOf(all, "all", "");
    expect(whole).toMatchObject({ highlights: 5, notes: 2, pages: 3 });
    expect(whole.shown).toEqual(all);
    expect(notebookOf(all, "notes", "bank")).toMatchObject({ highlights: 5, notes: 2, pages: 3 });
    expect(notebookOf([], "all", "")).toEqual({ shown: [], highlights: 0, notes: 0, pages: 0 });
  });

  it("shows only what has a note when asked, and a note of spaces is no note", () => {
    const { shown } = notebookOf(all, "notes", "");
    expect(shown.map((document) => [document.path, document.highlights.map((highlight) => highlight.id)])).toEqual([
      ["concepts/Issuer.md", [4]], ["decisions/Retry.md", [5]],
    ]);
  });

  it("finds words in the passage, in the note and in the title of the page, without minding capitals or accents", () => {
    const ids = (find: string, only: "all" | "notes" = "all") => notebookOf(all, only, find).shown.flatMap((document) => document.highlights.map((highlight) => highlight.id));
    expect(ids("BANK")).toEqual([3, 1]);
    expect(ids("acquirer")).toEqual([4]);
    expect(ids("liquidacao")).toEqual([5]);
    expect(ids("  issuer ")).toEqual([3, 4]);
    expect(ids("issuer", "notes")).toEqual([4]);
    expect(ids("nothing of the kind")).toEqual([]);
  });

  it("keeps the order of the pages and of the highlights, and changes nothing it was given", () => {
    const before = JSON.stringify(all);
    notebookOf(all, "notes", "a");
    expect(JSON.stringify(all)).toBe(before);
  });
});
