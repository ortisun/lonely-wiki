// The inputs of the cases of `fixtures/server/`: what `fixtures.test.ts` gives the TypeScript of
// this server when it writes the files. Each list is made from a seed, so the same cases come
// out every time, and a change in a file is a change in what the server answers.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { kindOf } from "@lonely-wiki/core";

const EXAMPLES = join(import.meta.dirname, "../../../examples/payments");

/** Chance that repeats: mulberry32, 32 bits of state. */
export class Chance {
  private state: number;

  constructor(seed: number) {
    this.state = seed >>> 0;
  }

  /** A number from 0 up to and without 1. */
  next(): number {
    this.state = (this.state + 0x6d2b79f5) >>> 0;
    let t = this.state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  }

  /** A whole number from 0 up to and without `most`. */
  below(most: number): number {
    return Math.floor(this.next() * most);
  }

  between(least: number, most: number): number {
    return least + this.below(most - least + 1);
  }

  pick<T>(list: readonly T[]): T {
    return list[this.below(list.length)] as T;
  }

  is(odds: number): boolean {
    return this.next() < odds;
  }
}

/** Every file of the example wiki, by its path, in the order of the paths. */
export function examples(): { path: string; content: string }[] {
  return readdirSync(EXAMPLES, { recursive: true, withFileTypes: true })
    .filter((one) => one.isFile())
    .map((one) => join(one.parentPath, one.name))
    .sort()
    .map((file) => ({ path: file.slice(EXAMPLES.length + 1), content: readFileSync(file, "utf8") }));
}

/** Lines with their ends, as `merge.ts` cuts a text. */
export const cut = (text: string): string[] => text.match(/[^\n]*\n|[^\n]+$/g) ?? [];

// ---------------------------------------------------------------------------------------------
// merge

export interface MergeCase {
  base: string;
  ours: string;
  theirs: string;
}

const NEW_LINES = ["A new line.\n", "Another line, added later.\n", "\n", "- one more item\n", "  indented: true\n", "---\n", "The same line twice.\n"];

/** One edit of a text, near a line: lines removed, added, changed, repeated or moved. */
function edit(lines: string[], near: number, chance: Chance, pool: readonly string[]): string[] {
  const out = [...lines];
  const at = Math.max(0, Math.min(out.length, near + chance.between(-1, 1)));
  const written = (): string[] => Array.from({ length: chance.between(1, 3) }, () => (chance.is(0.5) ? chance.pick(pool) : chance.pick(NEW_LINES)));
  switch (chance.below(9)) {
    case 0: out.splice(at, chance.between(1, 3)); break;
    case 1: out.splice(at, 0, ...written()); break;
    case 2: out.splice(at, chance.between(1, 2), ...written()); break;
    case 3: if (at < out.length) out[at] = (out[at] as string).replace(/(\r?\n)?$/, " (changed)$1"); break;
    case 4: if (at < out.length) out.splice(at, 0, out[at] as string); break;
    case 5: { const moved = out.splice(at, chance.between(1, 2)); out.splice(Math.max(0, at - chance.between(1, 4)), 0, ...moved); break; }
    case 6: if (at + 1 < out.length) [out[at], out[at + 1]] = [out[at + 1] as string, out[at] as string]; break;
    case 7: out.push(chance.pick(NEW_LINES)); break;
    default: out.unshift(chance.pick(NEW_LINES)); break;
  }
  return out;
}

/**
 * Three texts for a merge: a base taken from the example wiki, or made of a few lines that
 * repeat, and two edits of it. The edits are far apart, side by side or at the same lines,
 * and some bases are empty, end without a new line or have the line ends of Windows.
 */
export function merges(count: number, seed = 20261224): MergeCase[] {
  const chance = new Chance(seed);
  const files = examples().map(({ content }) => cut(content));
  const everyLine = files.flat();
  const cases: MergeCase[] = [];
  while (cases.length < count) {
    let base: string[];
    const shape = chance.next();
    if (shape < 0.3) base = [...chance.pick(files)];
    else if (shape < 0.55) { const file = chance.pick(files); const from = chance.below(file.length); base = file.slice(from, from + chance.between(1, 40)); }
    else if (shape < 0.7) base = Array.from({ length: chance.below(15) }, () => chance.pick(["a\n", "b\n", "c\n", "\n"]));
    else if (shape < 0.85) { const file = chance.pick(files); base = Array.from({ length: chance.between(2, 30) }, () => chance.pick(file)); }
    else if (shape < 0.9) base = [];
    else base = chance.pick(files).slice(0, chance.between(1, 3));
    // A line of the examples ends in `\n`. Some bases end without one, and some are of Windows.
    const ends = chance.next();
    if (ends < 0.12 && base.length) base[base.length - 1] = (base.at(-1) as string).replace(/\n$/, "");
    else if (ends < 0.24) base = base.map((line) => line.replace(/\n$/, "\r\n"));
    else if (ends < 0.3) base = base.map((line) => (chance.is(0.4) ? line.replace(/\n$/, "\r\n") : line));
    const pool = base.length ? base : everyLine;
    const one = chance.below(base.length + 1);
    const where = chance.next();
    const other = where < 0.25 ? one : where < 0.45 ? one + chance.pick([-2, -1, 1, 2]) : chance.below(base.length + 1);
    let ours = base;
    let theirs = base;
    const special = chance.next();
    if (special < 0.05) { ours = edit(base, one, chance, pool); theirs = ours; }
    else if (special < 0.09) theirs = edit(base, other, chance, pool);
    else if (special < 0.13) ours = edit(base, one, chance, pool);
    else {
      // Sometimes both make the same edit first, and then each one of its own.
      if (special < 0.22) { ours = edit(base, chance.below(base.length + 1), chance, pool); theirs = ours; }
      for (let times = chance.between(1, 3); times > 0; times--) ours = edit(ours, one + chance.between(-1, 1), chance, pool);
      for (let times = chance.between(1, 3); times > 0; times--) theirs = edit(theirs, other + chance.between(-1, 1), chance, pool);
    }
    cases.push({ base: base.join(""), ours: ours.join(""), theirs: theirs.join("") });
  }
  return cases;
}

// ---------------------------------------------------------------------------------------------
// related

const PROSE = [
  "The settlement is when the banks pay.", "A liquidação é quando os bancos pagam; não é a compensação.", "Στο τέλος ΟΔΟΣ ΟΔΟΥΣ οδός.",
  "İstanbul ISTANBUL istanbul ıstanbul.", "Straße STRASSE strasse.", "漢字 かな カナ 한국어.", "𝒜lgebra 𝒜lgebra and 𝔘nits.", "cafe\u0301 café CAFÉ.",
  "word2vec 2fast x1 a1b2c3.", "the the the of of and", "Mañana, ação e coração.", "naïve coöperate résumé", "It is. So?", "ﬁnance ﬂow Ǆ ǅ ǆ.",
  "o'neil's don't well-known under_score", "e\u0301\u0301e a\u0308b", "one\u2028two\u2029three\r\nfour\rfive", "\uFEFFbom start", "ǅungla DŽUNGLA",
];
const MARKS = [
  "`settle()`", "``a ` b``", "```\ncode in a fence\n```\n", "~~~js\nlet tilde = 1\n~~~\n", "   ```\nindented fence\n   ```\n", "```\nfence without an end",
  "https://example.com/x?y=z", "www.example.org/path", "xhttps://glued.example", "http://", "[[Clearing|the clearing]]", "[a link](https://e.com/a b)",
  "[text](<angle>)", "**cards**", "<span class=\"x\">tagged</span>", "<not a tag", "a < b > c", "](unclosed", "`unclosed code", "````\n```\ninner\n````\n",
  "    ```\nfour spaces are not a fence\n", "```a\nb\n``` c\nstill inside\n```\n", "` `` `", "\n", "\n\n", " ", "\t", ". ", ", ", "; ", ": ", "—", "…",
];

/** Texts for `keywords`: the pages of the example, the texts of `related.test.ts`, and pieces put together by chance. */
export function proses(count: number, seed = 7): string[] {
  const chance = new Chance(seed);
  const words = examples().flatMap(({ content }) => content.split(/\s+/)).filter(Boolean);
  const made = Array.from({ length: count }, () => {
    let text = "";
    for (let pieces = chance.between(1, 14); pieces > 0; pieces--) {
      const what = chance.next();
      if (what < 0.35) text += chance.pick(PROSE);
      else if (what < 0.6) text += chance.pick(MARKS);
      else text += Array.from({ length: chance.between(1, 9) }, () => chance.pick(words)).join(" ");
      text += chance.pick([" ", " ", "\n", "\n\n", "", "\r\n"]);
    }
    return text;
  });
  return [
    "The settlement is when the banks pay. A settlement is final, and the bank knows it.",
    "A liquidação é quando os bancos pagam; não é a compensação.",
    "See `settle()` at https://example.com/x and [[Clearing|the clearing]] of **cards**.",
    Array.from({ length: 30 }, (_, at) => `word${at}`).join(" "),
    "It is. So?", "", "When the bank pays the shop, the acquirer keeps its fee.", "the bank and the shop", "What the bank pays",
    ...PROSE, ...MARKS, ...examples().map(({ content }) => content), ...made,
  ];
}

// ---------------------------------------------------------------------------------------------
// mentions

const NAMES = ["Ana", "Ana Lima", "Caio Sá", "R&D", "İpek", "𝒜na", "O'Neil", "Li", "ana", "", "@x", "a @b", "b", "Zé", "<b>", "José \"Zé\" Dias", "ΣΟΦΟΣ", "Straße"];
const SAID = [
  "@ana lima", "@Caio Sá", "(@Ana)", "@Anabela", "mail@Ana.com", "`@Ana`", "``@Ana ` @Li``", "@ANA LIMA,", "@", "@@x", "@ @Ana", "@a @b", "@İpek", "@i̇pek", "@𝒜na",
  "𝒜@Ana", "@Ana𝒜", "@Ana Lima𝒜", "é@Ana", "_@Ana", "-@Ana", ".@Ana", "@Zé!", "@Zé1", "@R&D", "@R&amp;D", "@o'neil", "@Li@Li", "@li li", "nobody here, ana@example.com",
  "@σοφος", "@σοφοσ", "@STRASSE", "@straße", "İ@Ana @Li", "İİ @Ana Lima x", "@José \"Zé\" Dias", "@<b>", "see", "and", ",", ".", ":", "\n", " ", "`", "``",
];
const TAGS = [
  "<p>", "</p>", "<a href=\"/x\">", "</a>", "<code>", "</code>", "<pre>", "</pre>", "<A HREF='y'>", "</A>", "<abbr>", "</abbr>", "<a-b>", "<article>", "</article>",
  "<span class=\"mention\">", "</span>", "<a", "<", ">", "<code", "</code", "<br/>", "<a\n>", "</pre >", "< a>", "<ǎ>", "<PRE>", "<Code>", "<a>", "<p title=\"@Ana\">",
];

const some = <T>(chance: Chance, list: readonly T[], least: number, most: number): T[] => Array.from({ length: chance.between(least, most) }, () => chance.pick(list));

/** Texts and names for `mentioned`. */
export function spoken(count: number, seed = 11): { text: string; names: string[] }[] {
  const chance = new Chance(seed);
  return Array.from({ length: count }, () => ({
    text: some(chance, SAID, 1, 9).join(chance.pick([" ", " ", "", ", "])),
    names: chance.is(0.2) ? NAMES : some(chance, NAMES, 0, 6),
  }));
}

/** HTML and names for `markMentions`. A name goes in as the HTML writes it, escaped or not. */
export function shown(count: number, seed = 13): { html: string; names: string[] }[] {
  const chance = new Chance(seed);
  return Array.from({ length: count }, () => {
    let html = "";
    for (let pieces = chance.between(1, 12); pieces > 0; pieces--) html += chance.is(0.45) ? chance.pick(TAGS) : `${chance.pick(SAID)}${chance.pick([" ", "", " "])}`;
    return { html, names: chance.is(0.2) ? NAMES : some(chance, NAMES, 0, 6) };
  });
}

// ---------------------------------------------------------------------------------------------
// files

const LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/-_";
const ODD = ["=", "==", " ", "\n", "\r\n", "*", ".", "é", "Ł", "ａ", "😀", "\u0000", "\u2028", ",", "%", "~"];

/** Contents for `contentOf`: base64 as the wiki keeps it, base64 that is cut or dirty, and plain text. */
export function contents(count: number, seed = 17): { kind: string; content: string }[] {
  const chance = new Chance(seed);
  const made = Array.from({ length: count }, () => {
    let content = "";
    for (let pieces = chance.between(0, 30); pieces > 0; pieces--) content += chance.is(0.85) ? chance.pick([...LETTERS]) : chance.pick(ODD);
    return { kind: chance.pick(["image", "file", "file", "image", "page", "mermaid", ""]), content };
  });
  const whole = ["", "a", "ab", "abc", "\u0000\u0001\u00ff", "bank;fee\nAcquirer Norte;0,8\n", "%PDF-1.7\n", "çã😀"].map((text) => Buffer.from(text, "latin1").toString("base64"));
  return [
    ...whole.flatMap((content) => [{ kind: "image", content }, { kind: "file", content }, { kind: "page", content }]),
    { kind: "image", content: "aGVsbG8" }, { kind: "file", content: "aGV=sbG8=" }, { kind: "file", content: "_-_-" }, { kind: "file", content: "ab==cd==" },
    { kind: "page", content: "# Página\n\nTexto com acentos: ação 😀\n" }, { kind: "lonely-chart", content: "lcl: 1.0\n" }, { kind: "", content: "aGVsbG8=" },
    { kind: "excalidraw", content: "{}" }, { kind: "drawio", content: "<mxfile/>" }, { kind: "bpmn", content: "<bpmn/>" }, { kind: "mermaid", content: "flowchart LR\n" },
    ...made,
  ];
}

export interface Leaf {
  path: string;
  kind: string;
  content: string;
  /** Milliseconds since 1970, which the test makes a `Date`. */
  updated_at: number;
}

const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/** Lists of documents for `zipOf`, as `wiki.contents()` gives them. */
export function archives(): { name: string; documents: Leaf[] }[] {
  const day = Date.UTC(2026, 11, 24, 15, 4, 5, 678);
  const example = examples().map(({ path, content }, at) => {
    const kind = kindOf(path) ?? "";
    return { path, kind, content: kind === "file" || kind === "image" ? Buffer.from(content).toString("base64") : content, updated_at: day + at * 61_000 };
  });
  return [
    { name: "the example wiki, with a picture", documents: [...example, { path: "pictures/dot.png", kind: "image", content: PIXEL, updated_at: day }] },
    { name: "no document", documents: [] },
    {
      name: "names outside ASCII, an empty page and a file",
      documents: [
        // A day inside the years of a zip wherever the clock on the wall is: the test also runs outside UTC.
        { path: "b é.md", kind: "page", content: "b", updated_at: Date.UTC(1980, 0, 2, 0, 0, 0) },
        { path: "conceitos/Liquidação.md", kind: "page", content: "", updated_at: Date.UTC(2099, 11, 30, 23, 59, 59, 999) },
        { path: "図/絵 😀.png", kind: "image", content: PIXEL, updated_at: Date.UTC(2027, 1, 28, 12, 0, 1) },
        { path: "rules/Fees 2026.pdf", kind: "file", content: Buffer.from("%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n", "latin1").toString("base64"), updated_at: day },
        { path: "long.md", kind: "page", content: "The same line, many times, so that it is worth compressing.\n".repeat(200), updated_at: day },
        { path: "empty.png", kind: "image", content: "", updated_at: day },
      ],
    },
    {
      name: "one path twice: the second content at the first place",
      documents: [
        { path: "a.md", kind: "page", content: "first", updated_at: day },
        { path: "b.md", kind: "page", content: "b", updated_at: day },
        { path: "a.md", kind: "page", content: "second", updated_at: day + 120_000 },
      ],
    },
    { name: "a day before 1980, which a zip cannot write", documents: [{ path: "old.md", kind: "page", content: "old", updated_at: Date.UTC(1979, 5, 1) }] },
    { name: "a day after 2099, which a zip cannot write", documents: [{ path: "far.md", kind: "page", content: "far", updated_at: Date.UTC(2100, 5, 1) }] },
  ];
}

// ---------------------------------------------------------------------------------------------
// stories

export interface Told {
  name: string;
  /** A program that stands for the command line of lonely-chart: a script for `/bin/sh`. */
  script: string;
  content: string;
  /** Each file by the path the story gives it, with its bytes in base64. */
  files: [string, string][];
}

// The fourth argument is the story. `${4%/*}` is its folder and `${4##*/}` its name, written
// without a program: the wiki starts the command line with nothing in its environment.
const WRITES = "#!/bin/sh\nprintf '<!doctype html><title>%s</title>' \"${4##*/}\" > \"${4%/*}/story.html\"\n";

/** Stories for `Stories.build`, each with the program that builds it. */
export function tellings(): Told[] {
  return [
    { name: "a story that is built, with what the program said", script: `${WRITES}echo "Checked $4"\necho "Wrote \${4%/*}/story.html"\necho "warning: $4:3 has no title"\necho "  Wrote is not at the start" >&2\n`, content: "lcl: 1.0\n", files: [] },
    { name: "a story in XML, after a byte order mark and spaces", script: `${WRITES}echo "$1 $2 $3 \${4##*/}"\n`, content: "\uFEFF \n\t<lcl version=\"1.0\"/>\n", files: [] },
    { name: "a story that starts with a mark of YAML, not of XML", script: `${WRITES}echo "\${4##*/}"\n`, content: "# <lcl>\nlcl: 1.0\n", files: [] },
    { name: "a story that the program refuses", script: "#!/bin/sh\necho \"Checked $4\"\necho \"error[LCL-P016]: $4:2:1 expected a key\" >&2\nexit 1\n", content: "lcl: 1.0\nfoo", files: [] },
    { name: "a story that the program refuses without a word", script: "#!/bin/sh\nexit 3\n", content: "lcl: 1.0\n", files: [] },
    { name: "a program that ends well and writes no page", script: "#!/bin/sh\necho \"Wrote nothing\"\necho \"  kept\"\n", content: "lcl: 1.0\n", files: [] },
    { name: "a program that writes the page and fails", script: `${WRITES}echo "half"\nexit 1\n`, content: "lcl: 1.0\n", files: [] },
    { name: "a program that starts with nothing in its environment", script: `${WRITES}echo "home=\${HOME:-none} user=\${USER:-none} bin=\${LONELY_CHART_BIN:-none}"\n`, content: "lcl: 1.0\n", files: [] },
    {
      name: "the files a story names, at their paths, the same whatever their order",
      script: `${WRITES}while read -r line; do echo "flow: $line"; done < "\${4%/*}/flow.mmd"\nwhile read -r line; do echo "deep: $line"; done < "\${4%/*}/deep/er/Ação.mmd"\n`,
      content: "lcl: 1.0\nviews: [{source: flow.mmd}]\n",
      files: [["flow.mmd", Buffer.from("flowchart LR\n a --> b\n").toString("base64")], ["deep/er/Ação.mmd", Buffer.from("flowchart TD\n").toString("base64")], ["Z.png", PIXEL], ["a.png", PIXEL], ["é.png", ""], ["𝒜.png", ""], ["\uFB01.png", ""]],
    },
    { name: "a story with letters outside ASCII, whose length is counted as JavaScript counts", script: WRITES, content: "lcl: 1.0\ndocument: {title: \"Ação 😀 𝒜\"}\n", files: [] },
    { name: "what the program says at both ends and between the lines", script: `${WRITES}printf '\\n\\n  first\\r\\nWrote a\\rChecked b\\nlast  \\n\\n'\nprintf 'Wrote\\nChecked\\n Wrote x\\nWrote \\n' >&2\n`, content: "lcl: 1.0\n", files: [] },
  ];
}
