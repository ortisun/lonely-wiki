import { describe, expect, it } from "vitest";

import { extract, withReview } from "../src/index.ts";

const review = (front: string) => extract("page", "a.md", `---\n${front}\n---\nText\n`);

describe("the day a page is reviewed by", () => {
  it("is read from the front matter", () => {
    expect(review("review: 2027-03-01").review).toBe("2027-03-01");
    expect(review("review: \"2027-03-01\"").review).toBe("2027-03-01");
    expect(review("title: A").review).toBeNull();
    expect(extract("page", "a.md", "Text").review).toBeNull();
    expect(extract("mermaid", "a.mmd", "flowchart LR\n  a --> b\n").review).toBeNull();
  });

  it("is refused when it is not a day of the calendar", () => {
    for (const bad of ["review: soon", "review: 2027-02-30", "review: 01/03/2027", "review: [2027-03-01]", "review: 2027-3-1"]) {
      expect(review(bad).problems, bad).toEqual(["`review` in the front matter is a day such as `2027-03-01`: the day by which someone reads the page again."]);
    }
  });

  it("is written into the front matter, and taken out of it", () => {
    expect(withReview("---\ntitle: A\nreview: 2026-01-01\ntags: [x]\n---\nText\n", "2027-03-01")).toBe("---\ntitle: A\ntags: [x]\nreview: 2027-03-01\n---\nText\n");
    expect(withReview("---\ntitle: A\n---\nText\n", "2027-03-01")).toBe("---\ntitle: A\nreview: 2027-03-01\n---\nText\n");
    expect(withReview("# A\n\nText\n", "2027-03-01")).toBe("---\nreview: 2027-03-01\n---\n# A\n\nText\n");
    expect(withReview("---\ntitle: A\nreview: 2026-01-01\n---\nText\n", null)).toBe("---\ntitle: A\n---\nText\n");
    expect(withReview("---\nreview: 2026-01-01\n---\nText\n", null)).toBe("Text\n");
    expect(withReview("Text\n", null)).toBe("Text\n");
    expect(extract("page", "a.md", withReview("---\ntitle: A\r\nreview: 2026-01-01\r\n---\r\nText", "2027-03-01"))).toMatchObject({ title: "A", review: "2027-03-01", problems: [] });
  });
});
