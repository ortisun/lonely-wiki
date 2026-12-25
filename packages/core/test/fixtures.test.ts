// The cases that the TypeScript of this package and the Rust of `crates/core` must answer in
// the same way. They are in `fixtures/core/`, one file for each module, and the tests of both
// languages read them, so the two cannot come apart without a test failing.
//
// The TypeScript is the specification while both exist. After adding a case, or changing the
// TypeScript on purpose, write what it answers into the files with
// `UPDATE_FIXTURES=1 pnpm vitest run packages/core/test/fixtures.test.ts`, and read the difference.
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

import * as core from "../src/index.ts";

const folder = join(import.meta.dirname, "../../../fixtures/core");
const update = process.env.UPDATE_FIXTURES === "1";

interface Case {
  name: string;
  call: string;
  args: unknown[];
  expected?: unknown;
}

/** A resolver is made from its documents and asked one question, so that a case is one call. */
const resolve = (documents: core.Resolvable[], former: { path: string; id: number }[], target: string, source: string): number | null =>
  new core.Resolver(documents, former).resolve(target, source);

/** The values that the other language must hold equal, under the names that the cases use. */
const constants = (): Record<string, unknown> => ({
  KINDS: core.KINDS, MAX_CONTENT: core.MAX_CONTENT, MAX_BYTES: core.MAX_BYTES, IMAGE_TYPES: core.IMAGE_TYPES, FILE_TYPES: core.FILE_TYPES,
  BLOCK_KINDS: core.BLOCK_KINDS, MOST_QUOTE: core.MOST_QUOTE, MOST_SENTENCE: core.MOST_SENTENCE, MOST_PARAGRAPH: core.MOST_PARAGRAPH,
});

const CALLS: Readonly<Record<string, (...args: any[]) => unknown>> = {
  constants, resolve,
  extensionOf: core.extensionOf, kindOf: core.kindOf, nameOf: core.nameOf, folderOf: core.folderOf, isBytes: core.isBytes,
  checkPath: core.checkPath,
  parseWikiLink: core.parseWikiLink, linksInText: core.linksInText, uniqueLinks: core.uniqueLinks, fold: core.fold,
  isDay: core.isDay, withReview: core.withReview,
  squeeze: core.squeeze, passageAt: core.passageAt, locate: core.locate, popular: core.popular,
  extract: core.extract, splitPage: core.splitPage, withoutCode: core.withoutCode, filesOfStory: core.filesOfStory,
  mentions: core.mentions, advice: core.advice, paragraphAt: core.paragraphAt,
  blockKind: core.blockKind, diagramBlocks: core.diagramBlocks, diagramBlock: core.diagramBlock,
};

/**
 * What a library says about a text that it cannot read is not the same in two languages. A
 * problem that ends in `*` in a file is compared up to there, in both.
 */
function loosen(expected: unknown, answered: unknown): unknown {
  const isObject = (value: unknown): boolean => typeof value === "object" && value !== null && !Array.isArray(value);
  if (!isObject(expected) || !isObject(answered)) return answered;
  const [wanted, given] = [expected as Record<string, unknown>, answered as Record<string, unknown>];
  const one = (pattern: unknown, problem: unknown): unknown =>
    typeof pattern === "string" && pattern.endsWith("*") && typeof problem === "string" && problem.startsWith(pattern.slice(0, -1)) ? pattern : problem;
  const loose = { ...given };
  if (Array.isArray(wanted.problems) && Array.isArray(given.problems)) loose.problems = given.problems.map((problem, index) => one((wanted.problems as unknown[])[index], problem));
  if ("problem" in given) loose.problem = one(wanted.problem, given.problem);
  return loose;
}

/** As the other language reads it: through JSON, so `undefined` is absent. */
const plain = (value: unknown): unknown => (value === undefined ? null : JSON.parse(JSON.stringify(value)));

for (const file of readdirSync(folder).filter((name) => name.endsWith(".json")).sort()) {
  const fixture = JSON.parse(readFileSync(join(folder, file), "utf8")) as { about: string; cases: Case[] };
  describe(`fixtures/core/${file}`, () => {
    for (const one of fixture.cases) {
      it(`${one.call}: ${one.name}`, () => {
        const call = CALLS[one.call];
        expect(call, `no call named ${one.call}`).toBeDefined();
        const answered = plain(call?.(...one.args));
        if (update) one.expected = loosen(one.expected, answered);
        else expect(loosen(one.expected, answered)).toEqual(one.expected);
      });
    }
    if (update) it("is written again", () => writeFileSync(join(folder, file), `${JSON.stringify(fixture, null, 2)}\n`));
  });
}
