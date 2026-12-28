import { expect, it } from "vitest";

import { documentsFor } from "../src/document-search.ts";

const docs = [
  { title: "One retry, by the acquirer", path: "retry.md" },
  { title: "Payments", path: "acquirer/flow.md" },
  { title: "Acquirer", path: "concepts/Acquirer.md" },
  { title: "Liquidação", path: "settlement.md" },
];

it("puts a title starting with what was typed before a word inside another title or path", () => {
  expect(documentsFor("ac", docs)).toEqual([docs[2], docs[0], docs[3], docs[1]]);
  expect(documentsFor(" AC ", docs, 1)).toEqual([docs[2]]);
  expect(documentsFor("liquidaca", docs)).toEqual([docs[3]]);
  expect(documentsFor("  ", docs)).toEqual([]);
});
