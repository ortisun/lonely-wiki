import { describe, expect, it } from "vitest";

import { pieces } from "../src/passage-dom.ts";

describe("what is marked in a page", () => {
  it("is cut into stretches that do not overlap, each with everything marked on it", () => {
    expect(pieces([
      { kind: "mine", id: 7, start: 0, end: 10 }, { kind: "comment", id: 2, start: 5, end: 20 },
      { kind: "popular", index: 0, people: 3, start: 8, end: 12 }, { kind: "comment", id: 4, start: 30, end: 40 },
    ])).toEqual([
      { start: 0, end: 5, mine: 7, popular: null, people: 0, comments: [], opens: true },
      { start: 5, end: 8, mine: 7, popular: null, people: 0, comments: [2], opens: true },
      { start: 8, end: 10, mine: 7, popular: 0, people: 3, comments: [2], opens: true },
      { start: 10, end: 12, mine: null, popular: 0, people: 3, comments: [2], opens: false },
      { start: 12, end: 20, mine: null, popular: null, people: 0, comments: [2], opens: false },
      { start: 30, end: 40, mine: null, popular: null, people: 0, comments: [4], opens: true },
    ]);
    expect(pieces([])).toEqual([]);
  });
});
