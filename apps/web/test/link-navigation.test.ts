import { expect, it } from "vitest";

import { takesLink } from "../src/link-navigation.ts";

it("routes ordinary wiki links but leaves new tabs and downloads to the browser", () => {
  expect(takesLink("/w/Guide.md", null, false)).toBe(true);
  expect(takesLink("/w/Guide.md", "_self", false)).toBe(true);
  expect(takesLink("/w/Guide.md", "_blank", false)).toBe(false);
  expect(takesLink("/w/Guide.md", "notes", false)).toBe(false);
  expect(takesLink("/raw/3", null, true)).toBe(false);
});

it("does not claim external, protocol-relative or API links", () => {
  expect(takesLink("https://example.org", null, false)).toBe(false);
  expect(takesLink("//example.org", null, false)).toBe(false);
  expect(takesLink("/api/export", null, false)).toBe(false);
  expect(takesLink(null, null, false)).toBe(false);
});
