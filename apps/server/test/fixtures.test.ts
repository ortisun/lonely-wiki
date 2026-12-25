// The cases that the TypeScript of this server and the Rust of `crates/server` must answer in
// the same way, for the modules that take a text and give a text: `merge`, `related`,
// `mentions`, `files`, `stories` and `guides`, and for `notices` and `mail`, whose cases are in
// `fixtures.notices.ts`, and for the bytes of `together`, whose cases are in
// `fixtures.together.ts`. They are in `fixtures/server/`, one file for each
// module, and the tests of both languages read them (`crates/server/tests/` holds the other
// readers), so the two cannot come apart without a test failing.
//
// The TypeScript is the specification while both exist, and it writes the files. After a change
// to one of these modules on purpose, or to the inputs in `fixtures.cases.ts`, write the files
// again and read the difference:
//
//     TZ=UTC UPDATE_FIXTURES=1 pnpm vitest run apps/server/test/fixtures.test.ts
//
// `TZ=UTC` because a zip keeps the time of the clock on the wall, and the files hold the time
// of a server in UTC. `MERGE_CASES=20000` writes more merges than the 1,000 that are kept, and
// `SERVER_FIXTURES=/another/folder` writes and reads them somewhere else: the Rust tests read
// the same variable.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { inflateRawSync } from "node:zlib";
import { diffArrays } from "diff";
import { describe, expect, it } from "vitest";

import { contentOf, zipOf } from "../src/files.ts";
import { markMentions, mentioned } from "../src/mentions.ts";
import { merge } from "../src/merge.ts";
import { keywords } from "../src/related.ts";
import { Stories } from "../src/stories.ts";
import { Chance, type Leaf, archives, contents, cut, merges, proses, shown, spoken, tellings } from "./fixtures.cases.ts";
import { NOTICE_CALLS, type Telling, noticeInputs, tellingsOfNotices } from "./fixtures.notices.ts";
import { TOGETHER_CALLS, togetherInputs } from "./fixtures.together.ts";

const root = join(import.meta.dirname, "../../..");
const folder = process.env.SERVER_FIXTURES ?? join(root, "fixtures/server");
const update = process.env.UPDATE_FIXTURES === "1";
/** Whether the clock on the wall is the one of the files: a zip keeps no time zone. */
const utc = new Date(2026, 0, 1).getTimezoneOffset() === 0 && new Date(2026, 6, 1).getTimezoneOffset() === 0;

interface Case {
  name: string;
  call: string;
  args: unknown[];
  expected?: unknown;
}

/** As the other language reads it: through JSON, so `undefined` is absent. */
const plain = (value: unknown): unknown => (value === undefined ? null : JSON.parse(JSON.stringify(value)));
const short = (text: string): string => JSON.stringify(text.length > 60 ? `${text.slice(0, 60)}…` : text);

// ---------------------------------------------------------------------------------------------
// What each call answers

/** The entries of a zip as its central directory lists them, each with what its bytes hold. */
function entries(zip: Uint8Array): unknown[] {
  const bytes = Buffer.from(zip);
  const end = bytes.length - 22;
  if (bytes.readUInt32LE(end) !== 0x06054b50) throw new Error("The archive does not end with its directory.");
  const found: unknown[] = [];
  let at = bytes.readUInt32LE(end + 16);
  for (let left = bytes.readUInt16LE(end + 10); left > 0; left--) {
    if (bytes.readUInt32LE(at) !== 0x02014b50) throw new Error("The directory of the archive is not where it says.");
    const [flags, method, time, crc, packed, size] = [bytes.readUInt16LE(at + 8), bytes.readUInt16LE(at + 10), bytes.readUInt32LE(at + 12), bytes.readUInt32LE(at + 16), bytes.readUInt32LE(at + 20), bytes.readUInt32LE(at + 24)];
    const [nameLength, extra, comment, local] = [bytes.readUInt16LE(at + 28), bytes.readUInt16LE(at + 30), bytes.readUInt16LE(at + 32), bytes.readUInt32LE(at + 42)];
    const name = bytes.subarray(at + 46, at + 46 + nameLength).toString("utf8");
    const start = local + 30 + bytes.readUInt16LE(local + 26) + bytes.readUInt16LE(local + 28);
    const kept = bytes.subarray(start, start + packed);
    const content = method === 8 ? inflateRawSync(kept) : kept;
    if (content.length !== size) throw new Error(`${name} holds ${content.length} bytes and says ${size}.`);
    found.push({ name, flags, method, time, crc, size, sha256: createHash("sha256").update(content).digest("hex") });
    at += 46 + nameLength + extra + comment;
  }
  return found;
}

/** The second and the fraction of a second that the program of a story was last written at. */
const WRITTEN = 1_700_000_000.015625;

/** Builds a story twice with a program made for the case, and reads the page that was kept. */
async function build(script: string, content: string, files: [string, string][]): Promise<unknown> {
  const home = mkdtempSync(join(tmpdir(), "lw-fixture-"));
  try {
    const command = join(home, "lonely-chart");
    writeFileSync(command, script);
    chmodSync(command, 0o755);
    utimesSync(command, WRITTEN, WRITTEN);
    const stories = new Stories({ command, cache: join(home, "cache") });
    const given = files.map(([path, bytes]) => [path, Buffer.from(bytes, "base64")] as const);
    const first = await stories.build(content, new Map(given));
    const page = first.state === "ready" ? await stories.page(first.hash) : null;
    // The second time the files come in another order, which names the same page.
    const again = await stories.build(content, new Map([...given].reverse()));
    return { first, page, again };
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
}

async function without(command: string | null): Promise<unknown> {
  const home = mkdtempSync(join(tmpdir(), "lw-fixture-"));
  try {
    const stories = new Stories({ command: command ?? undefined, cache: join(home, "cache") });
    return { available: stories.available, built: await stories.build("lcl: 1.0\n") };
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
}

async function page(hash: string): Promise<unknown> {
  const home = mkdtempSync(join(tmpdir(), "lw-fixture-"));
  try {
    writeFileSync(join(home, `${"ab".repeat(32)}.html`), "<p>kept</p>");
    return await new Stories({ cache: home }).page(hash);
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
}

const CALLS: Readonly<Record<string, (...args: any[]) => unknown>> = {
  keywords,
  // A person is known by their place in the list, since two may have one name.
  mentioned: (text: string, names: string[]) => mentioned(text, names.map((name, at) => ({ name, at }))).map(({ at }) => at),
  markMentions,
  contentOf: (kind: string, content: string) => contentOf({ kind, content }).toString("base64"),
  zipOf: async (documents: Leaf[]) => {
    try {
      return entries(await zipOf(documents.map((one) => ({ ...one, updated_at: new Date(one.updated_at) })) as never));
    } catch (error) {
      return { refused: (error as Error).message };
    }
  },
  build, without, page,
  // What Node gives as `mtimeMs` for a file, written as the name of a built story has it.
  mtimeMs: (seconds: number, nanoseconds: number) => String(seconds * 1e3 + nanoseconds / 1e6),
  ...NOTICE_CALLS,
  ...TOGETHER_CALLS,
};

// ---------------------------------------------------------------------------------------------
// The inputs, for when the files are written again

function inputs(): Record<string, { about: string; cases: Case[] }> {
  const chance = new Chance(23);
  return {
    "related.json": {
      about: "The words that carry the subject of a text: apps/server/src/related.ts and crates/server/src/related.rs. Written by apps/server/test/fixtures.test.ts.",
      cases: proses(300).map((text) => ({ name: `the words of ${short(text)}`, call: "keywords", args: [text] })),
    },
    "mentions.json": {
      about: "A person named with @ in a comment: apps/server/src/mentions.ts and crates/server/src/mentions.rs. Written by apps/server/test/fixtures.test.ts.",
      cases: [
        { name: "the longest name after an @, whatever its case", call: "mentioned", args: ["@ana lima and @Caio Sá, see this. (@Ana) @Anabela mail@Ana.com `@Ana`", ["Ana", "Ana Lima", "Caio Sá"]] },
        { name: "nobody, in the address of an email", call: "mentioned", args: ["nobody here, ana@example.com", ["Ana", "Ana Lima", "Caio Sá"]] },
        ...spoken(300).map(({ text, names }) => ({ name: `who ${short(text)} names`, call: "mentioned", args: [text, names] })),
        { name: "marked outside code and links", call: "markMentions", args: ["<p>@Ana Lima: see <a href=\"/x\">@Ana</a> and <code>@Ana</code>, @Caio Sá.</p>", ["Ana", "Ana Lima", "Caio Sá"]] },
        { name: "a name that the HTML escapes", call: "markMentions", args: ["<p>@R&amp;D team</p>", ["R&D"]] },
        ...shown(300).map(({ html, names }) => ({ name: `the marks in ${short(html)}`, call: "markMentions", args: [html, names] })),
      ],
    },
    "files.json": {
      about: "The documents as files and as one zip: apps/server/src/files.ts and crates/server/src/files.rs. Written by apps/server/test/fixtures.test.ts with TZ=UTC. An entry is what the directory of the zip of fflate says, with the SHA-256 of its bytes.",
      cases: [
        ...contents(200).map(({ kind, content }) => ({ name: `the bytes of ${short(content)} as ${kind || "no kind"}`, call: "contentOf", args: [kind, content] })),
        ...archives().map(({ name, documents }) => ({ name: `a zip of ${name}`, call: "zipOf", args: [documents] })),
      ],
    },
    "stories.json": {
      about: "The stories of lonely-chart: apps/server/src/stories.ts and crates/server/src/stories.rs. Written by apps/server/test/fixtures.test.ts. The program of a case is a script for /bin/sh, written 1700000000.015625 seconds after 1970, so the name of its page is the same everywhere.",
      cases: [
        ...tellings().map(({ name, script, content, files }) => ({ name, call: "build", args: [script, content, files] })),
        { name: "no program named", call: "without", args: [null] },
        { name: "a program that is not there", call: "without", args: ["/nowhere/lonely-chart"] },
        ...["ab".repeat(32), "cd".repeat(32), "AB".repeat(32), `${"ab".repeat(32)}\n`, "ab", "", `../${"ab".repeat(31)}`, "ab".repeat(33)].map((hash) => ({ name: `the page named ${JSON.stringify(hash)}`, call: "page", args: [hash] })),
        ...Array.from({ length: 24 }, (_, at) => [at < 4 ? [0, 1_700_000_000, 1_766_591_234, 4_102_444_800][at] as number : chance.between(1, 4_102_444_800), at % 5 === 0 ? 0 : chance.below(1_000_000_000)] as const)
          .map(([seconds, nanoseconds]) => ({ name: `the milliseconds of ${seconds} s and ${nanoseconds} ns`, call: "mtimeMs", args: [seconds, nanoseconds] })),
      ],
    },
    ...noticeInputs(),
    ...togetherInputs(),
  };
}

// ---------------------------------------------------------------------------------------------
// The cases of four modules, one call each

const FILES = ["files.json", "follows.json", "mail.json", "mentions.json", "related.json", "stories.json", "together.json"];
const read = (file: string): { about: string; cases: Case[] } => JSON.parse(readFileSync(join(folder, file), "utf8")) as { about: string; cases: Case[] };
/** The time of an entry is compared only where the clock on the wall is the one of the files. */
const timeless = (value: unknown): unknown => (utc || !Array.isArray(value) ? value : value.map((one: Record<string, unknown>) => ({ ...one, time: 0 })));

if (update) mkdirSync(folder, { recursive: true });

for (const file of FILES) {
  const fixture = update ? (inputs()[file] as { about: string; cases: Case[] }) : read(file);
  describe(`fixtures/server/${file}`, () => {
    for (const one of fixture.cases) {
      it(`${one.call}: ${one.name}`, async () => {
        const call = CALLS[one.call];
        expect(call, `no call named ${one.call}`).toBeDefined();
        const answered = plain(await call?.(...one.args));
        if (update) one.expected = answered;
        else expect(timeless(answered)).toEqual(timeless(one.expected));
      });
    }
    if (update) {
      it("is written again", () => {
        expect(utc, "write the files with TZ=UTC").toBe(true);
        writeFileSync(join(folder, file), `${JSON.stringify(fixture, null, 2)}\n`);
      });
    }
  });
}

// ---------------------------------------------------------------------------------------------
// merge: many cases, so a text is a list of numbers of lines, and each line is written once

interface Merges {
  about: string;
  /** Every line of every text, with its end. A text is the lines of its numbers, joined. */
  lines: string[];
  /** The base, ours, theirs, the merge or null, and what `diffArrays` of the package `diff` says from the base to ours and to theirs: how many lines, and 1 for added, -1 for removed, 0 for kept. */
  cases: [number[], number[], number[], number[] | null, [number, number][], [number, number][]][];
}

const changes = (from: string[], to: string[]): [number, number][] => diffArrays(from, to).map(({ count, added, removed }) => [count, added ? 1 : removed ? -1 : 0]);

function written(): Merges {
  const table = new Map<string, number>();
  const lines: string[] = [];
  const numbers = (text: string): number[] => cut(text).map((line) => table.get(line) ?? (table.set(line, lines.push(line) - 1), lines.length - 1));
  const base = "one\ntwo\nthree\nfour\nfive\n";
  const both = base.replace("two", "2");
  // The merges of `wiki.test.ts` come first, then the ones made by chance.
  const known = [
    [base, base.replace("one", "ONE"), base.replace("five", "FIVE")], [base, `zero\n${base}`, `${base}six`], [base, base.replace("two\n", ""), base.replace("four", "4")],
    [base, base.replace("two", "2"), base.replace("two", "II")], [base, base.replace("two", "2"), base.replace("three", "3")], [base, `${base}a\n`, `${base}b\n`],
    [base, both, both.replace("five", "5")], ["a", "a\nb", "a"], ["", "", ""], ["", "a\n", "b\n"], ["", "a\n", "a\n"], ["a\r\nb\r\n", "a\r\nB\r\n", "A\r\nb\r\n"], ["a\nb\nc\n", "A\nb\nc\n", "a\nb\nC\n"],
  ].map(([base, ours, theirs]) => ({ base: base as string, ours: ours as string, theirs: theirs as string }));
  const cases = [...known, ...merges(Number(process.env.MERGE_CASES ?? 1000))].map(({ base, ours, theirs }): Merges["cases"][number] => {
    const merged = merge(base, ours, theirs);
    return [numbers(base), numbers(ours), numbers(theirs), merged === null ? null : numbers(merged), changes(cut(base), cut(ours)), changes(cut(base), cut(theirs))];
  });
  return {
    about: "Two edits of one text, joined: apps/server/src/merge.ts and crates/server/src/merge.rs. Written by apps/server/test/fixtures.test.ts. A text is the lines of its numbers, joined. A case is the base, ours, theirs, the merge or null, and what diffArrays of the package diff says from the base to ours and from the base to theirs: [how many lines, 1 for added, -1 for removed, 0 for kept].",
    lines, cases,
  };
}

describe("fixtures/server/merge.json", () => {
  const file = join(folder, "merge.json");
  if (update) {
    it("is written again", () => {
      const { about, lines, cases } = written();
      const rows = (list: unknown[]): string => list.map((one) => JSON.stringify(one)).join(",\n");
      writeFileSync(file, `{\n"about": ${JSON.stringify(about)},\n"lines": [\n${rows(lines)}\n],\n"cases": [\n${rows(cases)}\n]\n}\n`);
    });
    return;
  }
  const { lines, cases } = JSON.parse(readFileSync(file, "utf8")) as Merges;
  const text = (numbers: number[]): string => numbers.map((number) => lines[number]).join("");

  it(`merge: joins the ${cases.length} cases as the file says`, () => {
    expect(cases.length).toBeGreaterThanOrEqual(500);
    for (const [at, [base, ours, theirs, merged]] of cases.entries()) {
      expect(merge(text(base), text(ours), text(theirs)), `case ${at}`).toBe(merged === null ? null : text(merged));
    }
  });

  it("diffArrays: the package `diff` compares the lines as the file says", () => {
    for (const [at, [base, ours, theirs, , toOurs, toTheirs]] of cases.entries()) {
      expect(changes(cut(text(base)), cut(text(ours))), `case ${at}, ours`).toEqual(toOurs);
      expect(changes(cut(text(base)), cut(text(theirs))), `case ${at}, theirs`).toEqual(toTheirs);
    }
  });
});

// ---------------------------------------------------------------------------------------------
// notices: a wiki that lives for a while, with the rows that it wrote and what `notices` answered

describe("fixtures/server/notices.json", () => {
  const file = join(folder, "notices.json");
  const about = "Who is told what: apps/server/src/notices.ts and crates/server/src/notices.rs, with the email that gathers it. Written by apps/server/test/fixtures.test.ts, which lives each telling through wiki.ts and comments.ts. A step is an access that is given, the rows that a change or a comment wrote with what notices is then told, something a person does, or a question with what the TypeScript answered. Every moment is written as the first one of 2026.";
  if (update) {
    it("is written again", async () => {
      const lines = (await tellingsOfNotices()).map(({ name, steps }) => `{"name": ${JSON.stringify(name)}, "steps": [\n${steps.map((step) => JSON.stringify(step)).join(",\n")}\n]}`);
      writeFileSync(file, `{\n"about": ${JSON.stringify(about)},\n"tellings": [\n${lines.join(",\n")}\n]\n}\n`);
    }, 300_000);
    return;
  }
  const { tellings: kept } = JSON.parse(readFileSync(file, "utf8")) as { tellings: Telling[] };

  it(`notices: lives the ${kept.length} tellings as the file says`, async () => {
    const lived = await tellingsOfNotices();
    expect(lived.map(({ name }) => name)).toEqual(kept.map(({ name }) => name));
    for (const [at, { name, steps }] of lived.entries()) {
      for (const [place, step] of steps.entries()) expect(JSON.parse(JSON.stringify(step)), `${name}, step ${place}`).toEqual(kept[at]?.steps[place]);
      expect(steps.length, name).toBe(kept[at]?.steps.length);
    }
  }, 300_000);
});

// ---------------------------------------------------------------------------------------------
// guides: the texts are written once, here, and the Rust file is made from them

describe("crates/server/src/guides/texts.rs", () => {
  it("holds the guides of guides.ts, byte for byte", () => {
    // `node tools/guides.mjs` writes the file again.
    expect(() => execFileSync(process.execPath, [join(root, "tools/guides.mjs"), "--check"], { stdio: "pipe" })).not.toThrow();
  });
});
