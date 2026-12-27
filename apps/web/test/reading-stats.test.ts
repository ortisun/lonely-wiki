import { describe, expect, it } from "vitest";

import { readingPercent, secondsToRead, wordCount } from "../src/reading-stats.ts";

describe("reading a page", () => {
  it("counts words across languages and ignores punctuation and white space", () => {
    expect(wordCount("  … — ! \n")).toBe(0);
    expect(wordCount("Ação, café! São 12 páginas.\nIt's easy.")).toBe(7);
  });

  it("estimates at 200 words per minute and rounds a partial second up", () => {
    expect([0, 1, 100, 200, 201].map(secondsToRead)).toEqual([0, 1, 30, 60, 61]);
  });

  it("finishes when the end of the body comes into view and stays there through comments", () => {
    expect(readingPercent(0, 1800, 800)).toBe(0);
    expect(readingPercent(500, 1300, 800)).toBe(50);
    expect(readingPercent(999.5, 800.5, 800)).toBe(100);
    expect(readingPercent(2300, -500, 800)).toBe(100);
    expect(readingPercent(-50, 1850, 800)).toBe(0);
  });

  it("skips percentages on a page already in full view and responds to changes of height", () => {
    expect(readingPercent(0, 540, 800)).toBeNull();
    expect(readingPercent(30, 510, 800)).toBeNull();
    expect(readingPercent(30, 870, 800)).toBe(30);
    expect(readingPercent(30, 870, 900)).toBeNull();
  });
});
