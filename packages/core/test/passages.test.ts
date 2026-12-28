import { describe, expect, it } from "vitest";

import { locate, passageAt, popular, squeeze } from "../src/passages.ts";

const text = squeeze("The acquirer retries once.\n\nThe  issuer never retries. After a refusal, the acquirer retries once more, a day later.");

describe("a passage", () => {
  it("is kept with the words around it, without the spaces at its ends", () => {
    expect(passageAt(text, 3, 13)).toEqual({ quote: "acquirer", prefix: "The ", suffix: " retries once. The issuer never ", start: 4, end: 12 });
    expect(passageAt(text, 3, 4)).toBeNull();
  });

  it("is found again by its words", () => {
    expect(locate(text, { quote: "issuer never retries", prefix: "", suffix: "" })).toEqual({ start: 31, end: 51 });
    expect(locate(text, { quote: "the issuer always retries", prefix: "", suffix: "" })).toBeNull();
    expect(locate(text, { quote: "", prefix: "The ", suffix: "" })).toBeNull();
  });

  it("is told from the same words elsewhere by what is around it", () => {
    const second = text.lastIndexOf("the acquirer retries once") + 4;
    const kept = passageAt(text, second, second + 21);
    expect(kept?.quote).toBe("acquirer retries once");
    expect(locate(text, kept!)).toEqual({ start: second, end: second + 21 });
    // The first one, when nothing around it is known.
    expect(locate(text, { quote: "acquirer retries once", prefix: "", suffix: "" })).toEqual({ start: 4, end: 25 });
  });

  it("is found after the text before it and after it changed", () => {
    const kept = passageAt(text, 31, 51)!;
    const later = squeeze("A new opening sentence. The acquirer retries once. Then: the issuer never retries, whatever the reason.");
    expect(later.slice(locate(later, kept)!.start, locate(later, kept)!.end)).toBe("issuer never retries");
  });
});

describe("what many people marked", () => {
  const marks = [
    { person: 1, start: 0, end: 25 }, { person: 2, start: 4, end: 25 }, { person: 3, start: 13, end: 40 },
    // The same person twice counts once.
    { person: 3, start: 13, end: 20 }, { person: 4, start: 60, end: 70 },
  ];

  it("is the stretch under the marks of enough different people", () => {
    expect(popular(marks, 3)).toEqual([{ start: 13, end: 25, people: 3 }]);
    expect(popular(marks, 2)).toEqual([{ start: 4, end: 25, people: 3 }]);
    expect(popular(marks, 4)).toEqual([]);
  });

  it("is not two marks that only touch", () => {
    expect(popular([{ person: 1, start: 0, end: 11 }, { person: 2, start: 9, end: 30 }], 2)).toEqual([]);
  });
});
