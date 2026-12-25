// The cases that the TypeScript of this server and the Rust of `crates/server` must answer in
// the same way for `highlights`: the text of a page as a reader sees it, and where the words
// that a reader chose are in it. They are in `fixtures/server/highlights.json`, and
// `crates/server/tests/highlights.rs` reads the same file.
//
// Three lists. `texts` is some HTML and what `textOf` says of it. `pages` is the text of the
// pages of `fixtures/markdown/`, as `pageText` reads it: the page drawn, and then `textOf`. A
// long text is kept as its SHA-256 and its length. `passages` is a text, the words that a
// reader chose, and what `passageIn` answers or why it refuses.
//
// The TypeScript is the specification while both exist, and it writes the file. After a change
// to `highlights.ts` on purpose, write it again and read the difference:
//
//     UPDATE_FIXTURES=1 pnpm vitest run apps/server/test/fixtures.highlights.test.ts
//
// `SERVER_FIXTURES=/another/folder` writes and reads it somewhere else: the Rust tests read the
// same variable.
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { squeeze } from "@lonely-wiki/core";
import { describe, expect, it } from "vitest";

import { WikiError } from "../src/errors.ts";
import { passageIn, textOf } from "../src/highlights.ts";
import { type Target, renderPage } from "../src/markdown.ts";
import { Chance, proses } from "./fixtures.cases.ts";

const root = join(import.meta.dirname, "../../..");
const folder = process.env.SERVER_FIXTURES ?? join(root, "fixtures/server");
const file = join(folder, "highlights.json");
const update = process.env.UPDATE_FIXTURES === "1";

/** The families of `fixtures/markdown/` whose pages are read. The three made by a generator are left out. */
const FAMILIES = [
  "code", "commonmark", "emphasis", "entities", "files", "footnotes", "formulas", "headings", "hostile", "linkify", "mermaid", "odd", "strikethrough", "tables", "tasks", "wikilinks",
];
/** A text longer than this is kept as its fingerprint. */
const WHOLE = 240;

interface Text { html: string; text: string }
interface Page { family: string; name: string; text?: string; sha256?: string; length?: number }
interface Input { quote: string; prefix?: string; suffix?: string }
interface Passage { text: string; path: string; input: Input; found?: unknown; refused?: [number, string] }
interface Fixture { about: string; texts: Text[]; pages: Page[]; passages: Passage[] }

// ---------------------------------------------------------------------------------------------
// The inputs, for when the file is written again

const HTML = [
  "<h1 id=\"a\">Fees &amp; <em>taxes</em></h1>\n<p>1 &lt; 2,\n  &quot;so&quot; it&#39;s&nbsp;true &#x1F600;</p>",
  "", " ", "\n\t\r\n", "plain words", "  two  spaces  ", "<p></p>", "<p>a</p><p>b</p>", "<p>a</p>\n<p>b</p>", "a<br>b", "a <b >c</b > d",
  // A mark that never closes is text, and so is everything after it.
  "a < b", "a <b", "<", ">", "a > b", "<<p>>", "<p><", "x <a href=\"y>z\">w</a>", "<a title='>'>t</a>", "<!-- a > b -->c", "<p\n class=\"x\"\n>lines</p>",
  // The six names, in any case, and names that are not among them.
  "&amp;&lt;&gt;&quot;&apos;&nbsp;|", "&AMP;&Lt;&gT;&QUOT;&APOS;&NBSP;|", "&copy; &eacute; &hellip; &unknown; &a; &;", "&amp", "&amp ;", "& amp;", "&amp;amp;", "&amp;lt;b&amp;gt;",
  // A name that every object of JavaScript has.
  "&constructor;", "a &CONSTRUCTOR; b", "&Constructor;&constructor", "&tostring; &valueof; &hasownproperty; &__proto__; &prototype;",
  // Numbers, in tens and in sixteens, at each edge.
  "&#65;&#x41;&#X41;&#x4a;&#x4A;", "&#0;&#x0;&#00;&#x000;", "&#1;&#9;&#10;&#13;&#32;&#160;", "&#1114111;&#x10FFFF;&#x10ffff;", "&#1114112;&#x110000;", "&#99999999999999999999;&#xFFFFFFFFFFFFFFFFFFFF;",
  "&#0000065;&#x0000041;", "&#;&#x;&#xg;&#12a;&#x12g;", "&#65", "&# 65;", "&#-65;", "&#+65;", "&#6.5;", "&#1e2;", "&#x1e2;", "&#0x41;", "&#٣;", "&#x１;",
  // The two halves of a character, written apart, together, and alone.
  "&#xD83D;&#xDE00;", "&#55357;&#56832;", "&#xD83D;", "&#xDE00;", "a&#xD83D;b&#xDE00;c", "&#xD83D;<b></b>&#xDE00;", "&#xDE00;&#xD83D;", "&#xD83D;&#xD83D;&#xDE00;", "&#xD83D;\u{1F600}", "&#xD83D; &#xDE00;",
  "&#xD83D;&amp;&#xDE00;", "&#xD7FF;&#xE000;&#xFFFD;&#xFFFE;&#xFFFF;",
  // White space of every kind is one space, and none stays at the ends.
  "a\u00a0b", "a&nbsp;&nbsp;b", "a &nbsp; b", "\u00a0a\u00a0", "a\u2028b\u2029c", "a\u3000b\ufeffc", "a\u0085b\u200bc\u180ed", "a&#160;&#8195;&#12288;b", "&#32;a&#32;", "&#10;a&#9;b&#13;",
  "\u{1F600} \u{1F468}\u200d\u{1F469}\u200d\u{1F467} é ñ", "<p>İstanbul ß ǆ</p>", "<code>&lt;script&gt;alert(1)&lt;/script&gt;</code>", "<pre><code>a\n  b\n\n\tc\n</code></pre>",
  "<span class=\"katex\"><span class=\"mord\">x</span><span class=\"mbin\">+</span></span>", "<li><input type=\"checkbox\" disabled> done</li>", "&lt;&#x3C;&#60;<&gt;",
  "&amp;#65; &#38;amp; &#x26;#65;", `${"<p>word</p>\n".repeat(300)}`, `<p>${"&amp;".repeat(500)}</p>`, `${"<".repeat(200)}${">".repeat(200)}`, `${"&".repeat(100)};`,
];

const MARKS = ["<p>", "</p>", "<em>", "</em>", "<a href=\"/w/x.md\">", "</a>", "<br>", "<code>", "</code>", "<", ">", "<<", ">>", "<b", "/>", "<!--", "-->", "<p title=\"a>b\">"];
const NAMED = [
  "&amp;", "&lt;", "&gt;", "&quot;", "&apos;", "&nbsp;", "&AMP;", "&Nbsp;", "&copy;", "&constructor;", "&#39;", "&#x27;", "&#160;", "&#x1F600;", "&#128512;", "&#xD83D;", "&#xDE00;", "&#0;", "&#x110000;",
  "&#", "&#x", "&", ";", "&amp", "&#65", "&x;",
];
const SAID = ["The acquirer", "retries once", "a day later", "no sooner", "é", "ç", "\u{1F600}", "İ", "1 < 2", "a > b", "x", "", " ", "  ", "\n", "\t", "\u00a0", "\u2028", "\ufeff", "\u3000"];

function htmls(count: number, seed = 43): string[] {
  const chance = new Chance(seed);
  return [...HTML, ...Array.from({ length: count }, () => {
    let html = "";
    for (let pieces = chance.between(1, 16); pieces > 0; pieces--) {
      const what = chance.next();
      html += what < 0.3 ? chance.pick(MARKS) : what < 0.6 ? chance.pick(NAMED) : chance.pick(SAID);
    }
    return html;
  })];
}

const READ = [
  "The acquirer retries once. The issuer never retries. After a refusal, the acquirer retries once more, a day later & no sooner.",
  "one two one two one two one two", "aaaaaaaaaa", "a b a b a", "x", "", " ", "   ", "word",
  "Olá, mundo: a compensação é à noite, e a liquidação é de manhã. Olá, mundo outra vez.",
  "\u{1F600}\u{1F600}\u{1F600} smiles \u{1F600}\u{1F600} and \u{1F468}\u200d\u{1F469}\u200d\u{1F467} a family \u{1F600}",
  `${"\u{1F600}".repeat(40)} then words ${"\u{1F600}".repeat(40)}`, `${"é".repeat(50)} retries ${"ñ".repeat(50)} retries ${"ü".repeat(50)}`,
  `${"The same sentence, again. ".repeat(120)}`, `${"\u{1F600} ".repeat(1100)}`, `${"x".repeat(2500)} end`, `start ${"y ".repeat(1200)}`,
];

/** The places of a text where no character of two units is cut. */
function edges(text: string): number[] {
  const found = [0];
  for (const character of text) found.push((found.at(-1) as number) + character.length);
  return found;
}

function chosen(count: number, seed = 47): Omit<Passage, "found" | "refused">[] {
  const chance = new Chance(seed);
  const texts = [...READ, ...proses(40, 53).map((text) => squeeze(text).trim()).filter((text) => text.length > 20 && text.isWellFormed())];
  const path = (): string => chance.pick(["Retries.md", "regras/Compensação e liquidação.md", "a `b`.md", "😀.md"]);
  const cases: Omit<Passage, "found" | "refused">[] = [
    { text: READ[0] as string, path: "Retries.md", input: { quote: "issuer never retries" } },
    { text: READ[0] as string, path: "Retries.md", input: { quote: "acquirer retries once", prefix: "After a refusal, the ", suffix: " more" } },
    { text: READ[0] as string, path: "Retries.md", input: { quote: "the issuer always retries" } },
    { text: READ[0] as string, path: "Retries.md", input: { quote: "   " } },
    { text: READ[0] as string, path: "Retries.md", input: { quote: "" } },
    { text: READ[0] as string, path: "Retries.md", input: { quote: " \n issuer \t never\u00a0retries\u2028" } },
    { text: READ[0] as string, path: "Retries.md", input: { quote: "retries", prefix: "", suffix: "" } },
    { text: READ[0] as string, path: "Retries.md", input: { quote: "retries", prefix: "  the   issuer\nnever ", suffix: ".  After" } },
    { text: READ[0] as string, path: "Retries.md", input: { quote: "retries", prefix: "nothing like the text", suffix: "nor this" } },
    { text: READ[0] as string, path: "Retries.md", input: { quote: "retries", suffix: " once more" } },
    { text: READ[0] as string, path: "Retries.md", input: { quote: "RETRIES" } },
    { text: READ[0] as string, path: "Retries.md", input: { quote: READ[0] as string } },
    { text: "aaaaaaaaaa", path: "a.md", input: { quote: "aaa", prefix: "aaaa", suffix: "aaa" } },
    { text: "aaaaaaaaaa", path: "a.md", input: { quote: "aaa", prefix: "aaaaaaa" } },
    { text: "x".repeat(2500), path: "x.md", input: { quote: "x".repeat(2000) } },
    { text: "x".repeat(2500), path: "x.md", input: { quote: "x".repeat(2001) } },
    { text: "x".repeat(2500), path: "x.md", input: { quote: ` ${"x".repeat(2000)} ` } },
    { text: "\u{1F600}".repeat(1100), path: "😀.md", input: { quote: "\u{1F600}".repeat(1000) } },
    { text: "\u{1F600}".repeat(1100), path: "😀.md", input: { quote: "\u{1F600}".repeat(1001) } },
    { text: "", path: "empty.md", input: { quote: "x" } },
    { text: "a", path: "a.md", input: { quote: "a", prefix: "a", suffix: "a" } },
  ];
  for (let at = 0; at < count; at++) {
    const text = chance.pick(texts);
    const places = edges(text);
    const start = chance.pick(places);
    const end = Math.min(text.length, start + chance.pick([1, 2, 5, 12, 40, 200, 1999, 2000, 2001, 2300]));
    const cut = places.findLast((place) => place <= end) ?? text.length;
    let quote = text.slice(start, cut);
    const what = chance.next();
    // Mostly the words as they are; sometimes with other spaces, and sometimes other words.
    if (what < 0.15) quote = quote.replaceAll(" ", chance.pick(["  ", "\n", " \t ", "\u00a0"]));
    else if (what < 0.22) quote = `${quote}${chance.pick(["?", " not there", "\u{1F600}"])}`;
    else if (what < 0.3) quote = chance.pick([" ", "", "\n\n", ` ${quote} `]);
    const input: Input = { quote };
    const around = (from: number, to: number): string => text.slice(places.findLast((place) => place <= Math.max(0, from)) ?? 0, places.findLast((place) => place <= to) ?? text.length);
    if (chance.is(0.5)) input.prefix = chance.is(0.8) ? around(start - chance.pick([1, 5, 32, 60, 200]), start) : chance.pick(["", "elsewhere ", "  two  spaces  ", "\u{1F600}"]);
    if (chance.is(0.5)) input.suffix = chance.is(0.8) ? around(cut, cut + chance.pick([1, 5, 32, 60, 200])) : chance.pick(["", " elsewhere", "\n", "\u{1F600}"]);
    cases.push({ text, path: path(), input });
  }
  return cases;
}

// ---------------------------------------------------------------------------------------------
// What the TypeScript answers

const sha256 = (text: string): string => createHash("sha256").update(text).digest("hex");

/** The text of every page of a family of `fixtures/markdown/`, as `pageText` reads a page. */
function pagesOf(family: string): Page[] {
  const fixture = JSON.parse(readFileSync(join(root, "fixtures/markdown", `pages-${family}.json`), "utf8")) as { documents: Record<string, Target>; cases: { name: string; content: string }[] };
  const known = new Map(Object.entries(fixture.documents));
  return fixture.cases.map(({ name, content }) => {
    // Half of a character is kept as U+FFFD, which is what a text in Rust holds of it.
    const text = textOf(renderPage(content, (target) => known.get(target) ?? null).html).toWellFormed();
    return text.length <= WHOLE ? { family, name, text } : { family, name, sha256: sha256(text), length: Buffer.byteLength(text) };
  });
}

function placed(one: Omit<Passage, "found" | "refused">): Passage {
  try {
    const found = passageIn(one.text, one.path, one.input);
    return { ...one, found: { quote: found.quote.toWellFormed(), prefix: found.prefix.toWellFormed(), suffix: found.suffix.toWellFormed(), start: found.start, end: found.end } };
  } catch (error) {
    if (!(error instanceof WikiError)) throw error;
    return { ...one, refused: [error.status, error.message] };
  }
}

function written(): Fixture {
  return {
    about: "The text of a page as a reader sees it, and where the words that a reader chose are in it: textOf, pageText and passageIn of apps/server/src/highlights.ts, and text_of, page_text and passage_in of crates/server/src/highlights.rs. Written by apps/server/test/fixtures.highlights.test.ts. A page is a case of fixtures/markdown/pages-<family>.json, by its name, drawn without a name of its own and for the screens; a text of more than 240 units is kept as its SHA-256 and its length in bytes. Half of a character is written as U+FFFD.",
    texts: htmls(400).map((html) => ({ html, text: textOf(html).toWellFormed() })),
    pages: FAMILIES.flatMap(pagesOf),
    passages: chosen(500).map(placed),
  };
}

// ---------------------------------------------------------------------------------------------

describe("fixtures/server/highlights.json", () => {
  if (update) {
    it("is written again", () => {
      const { about, texts, pages, passages } = written();
      const rows = (list: unknown[]): string => list.map((one) => JSON.stringify(one)).join(",\n");
      writeFileSync(file, `{\n"about": ${JSON.stringify(about)},\n"texts": [\n${rows(texts)}\n],\n"pages": [\n${rows(pages)}\n],\n"passages": [\n${rows(passages)}\n]\n}\n`);
    });
    return;
  }
  const kept = JSON.parse(readFileSync(file, "utf8")) as Fixture;

  it(`textOf: reads the ${kept.texts.length} pieces of HTML as the file says`, () => {
    expect(kept.texts.length).toBeGreaterThanOrEqual(400);
    for (const [at, { html, text }] of kept.texts.entries()) expect(textOf(html).toWellFormed(), `text ${at}: ${JSON.stringify(html.slice(0, 80))}`).toBe(text);
  });

  it(`pageText: reads the ${kept.pages.length} pages of fixtures/markdown as the file says`, () => {
    expect(kept.pages.length).toBeGreaterThanOrEqual(1500);
    expect(FAMILIES.flatMap(pagesOf)).toEqual(kept.pages);
  });

  it(`passageIn: finds the ${kept.passages.length} passages as the file says`, () => {
    expect(kept.passages.length).toBeGreaterThanOrEqual(500);
    for (const [at, { found, refused, ...one }] of kept.passages.entries()) {
      expect(JSON.parse(JSON.stringify(placed(one))), `passage ${at}`).toEqual({ ...one, ...(found === undefined ? { refused } : { found }) });
    }
  });
});
