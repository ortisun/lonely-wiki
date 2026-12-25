// The pages that this server and the Rust one must draw in the same way. They are in
// `fixtures/markdown/pages-*.json`, written by `node tools/fixtures/markdown.mjs` from what
// `markdown.ts` answers, and `crates/server/tests/markdown.rs` asks the Rust server the same.
//
// This test asks `markdown.ts` again, so that the two cannot come apart without a test
// failing: after a change of `markdown.ts` or of a library it draws with, run the tool, read
// the difference, and make the same change in `crates/server/src/markdown/`.
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

import { type Target, mermaidOf, renderPage, wordsOf } from "../src/markdown.ts";

const folder = join(import.meta.dirname, "../../../fixtures/markdown");

interface Case {
  name: string;
  content: string;
  id?: string;
  still?: boolean;
  html?: string;
  htmlSha256?: string;
  htmlLength?: number;
  headings: unknown[];
  words: string;
  wordsTitled: string;
  wordsShort: string;
  mermaid: string[];
}

interface Fixture {
  documents: Record<string, Target>;
  still: { download: string };
  cases: Case[];
}

describe("the pages of fixtures/markdown", () => {
  const files = readdirSync(folder).filter((name) => name.startsWith("pages-") && name.endsWith(".json")).sort();

  it("are all there", () => {
    expect(files.length).toBeGreaterThanOrEqual(19);
  });

  it.each(files)("%s holds what markdown.ts answers", (file) => {
    const fixture = JSON.parse(readFileSync(join(folder, file), "utf8")) as Fixture;
    const known = new Map(Object.entries(fixture.documents));
    const find = (target: string): Target | null => known.get(target) ?? null;
    const still = { kindName: (kind: string) => `A <${kind}> & more`, download: fixture.still.download };
    const wrong: string[] = [];
    for (const one of fixture.cases) {
      const page = renderPage(one.content, find, one.id, one.still ? still : undefined);
      // A text cut between the two halves of one character is kept with U+FFFD in their place.
      const html = page.html.toWellFormed();
      const same = one.html === undefined
        ? one.htmlSha256 === createHash("sha256").update(html).digest("hex") && one.htmlLength === Buffer.byteLength(html)
        : one.html === html;
      const title = page.headings[0]?.text.trim() ?? "Clearing";
      const rest = JSON.stringify([page.headings, wordsOf(one.content, find, "").toWellFormed(), wordsOf(one.content, find, title).toWellFormed(), wordsOf(one.content, find, "", 30).toWellFormed(), mermaidOf(one.content)]);
      if (!same || rest !== JSON.stringify([one.headings, one.words, one.wordsTitled, one.wordsShort, one.mermaid])) wrong.push(one.name);
    }
    expect(wrong, "run `node tools/fixtures/markdown.mjs`, and make the same change in crates/server/src/markdown/").toEqual([]);
  });
});
