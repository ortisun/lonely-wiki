// Writes what the Node server answers for a corpus of pages, so that the Rust port of
// apps/server/src/markdown.ts can be asked the same and compared byte for byte.
//
//   node tools/fixtures/markdown.mjs            writes fixtures/markdown/pages-*.json
//   node tools/fixtures/markdown.mjs --full     the same, with every answer written whole
//   node tools/fixtures/markdown.mjs --soak <seed> <count> <file>   more generated pages, for a file that is not kept
//   node tools/fixtures/markdown.mjs --pages <list.json> <file>     the pages of a list of texts, the same way
//
// The answers come from `renderPage`, `wordsOf`, `mermaidOf`, `slug` and `pageUrl` of
// apps/server/src/markdown.ts itself. The pages are written by hand in tools/fixtures/pages/,
// read from the Markdown files of this repository, or made by a generator with a fixed seed, so
// two runs write the same bytes while those files do not change.
// `crates/server/tests/markdown.rs` reads the files.
import { mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { createRequire } from "node:module";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "../..");
const { renderPage, wordsOf, mermaidOf, slug, pageUrl } = await import(join(root, "apps/server/src/markdown.ts"));
const server = createRequire(join(root, "apps/server/package.json"));
const highlighter = server("highlight.js/lib/common");

// ---------------------------------------------------------------------------------------------
// The documents that a `[[link]]` finds. The Rust test reads them from each file.
const documents = {
  Clearing: { path: "finance/Clearing.md", kind: "page", title: "Clearing", revision: 3 },
  "finance/Clearing": { path: "finance/Clearing.md", kind: "page", title: "Clearing", revision: 3 },
  "Olá mundo": { path: "guides/Olá mundo.md", kind: "page", title: "Olá, mundo & <amigos>", revision: 12 },
  "logo.png": { path: 'art/logo "big" <1>.png', kind: "image", title: 'The <logo> & "mark"', revision: 7 },
  "report.pdf": { path: "files/Q3 report.final.pdf", kind: "file", title: "Q3 report", revision: 41 },
  noext: { path: "files/LICENSE", kind: "file", title: "License", revision: 5 },
  strasse: { path: "files/maß.straße", kind: "file", title: "Maß", revision: 6 },
  flow: { path: "diagrams/flow.mmd", kind: "mermaid", title: "Flow of <money>", revision: 2 },
  story: { path: "stories/dns.lcl", kind: "lonely-chart", title: "How DNS answers", revision: 9 },
  sketch: { path: "drawings/sketch.excalidraw", kind: "excalidraw", title: "Sketch", revision: 1 },
  net: { path: "drawings/net.drawio", kind: "drawio", title: "Network", revision: 8 },
  process: { path: "processes/pay.bpmn", kind: "bpmn", title: "Payment", revision: 4 },
  "https://example.com": { path: "odd/https:/example.com.md", kind: "page", title: "An address as a name", revision: 10 },
};
const known = new Map(Object.entries(documents));
const find = (target) => known.get(target) ?? null;
// The words of a page drawn without a script. The Rust test builds the same two.
const still = { kindName: (kind) => `A <${kind}> & more`, download: 'Save "it" <now>' };

// ---------------------------------------------------------------------------------------------
// A generator of numbers with a fixed seed (mulberry32), so the cases are the same at each run.
function seeded(seed) {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const pick = (random, list) => list[Math.floor(random() * list.length)];
const between = (random, low, high) => low + Math.floor(random() * (high - low + 1));

// ---------------------------------------------------------------------------------------------
// The cases written by hand: `=== name` starts one, and its text follows. `→` is a tab and `␠`
// a space, so that the spaces at the end of a line survive every editor.
function written(family) {
  const text = readFileSync(join(root, "tools/fixtures/pages", `${family}.txt`), "utf8");
  const cases = [];
  for (const part of text.split(/^=== /m).slice(1)) {
    const end = part.indexOf("\n");
    const name = part.slice(0, end);
    const content = part.slice(end + 1).replace(/\n$/, "").replaceAll("→", "\t").replaceAll("␠", " ");
    cases.push({ name, content });
  }
  return cases;
}

/** Each case again with the words of a page without scripts, or with a name for its notes. */
const again = (cases, change, label) => cases.flatMap((one) => [one, { ...one, ...change, name: `${one.name} (${label})` }]);

// ---------------------------------------------------------------------------------------------
// The cases made by rule.

/** Every way two runs of marks stand around a word, a mark of punctuation or a space. */
function emphasisCases() {
  const cases = [];
  const runs = ["*", "**", "***", "_", "__", "___", "~~", "*_", "_*", "**_", "__*"];
  const around = ["", " ", "a", ".", "(", "é", "😀", "\u00a0", "£"];
  for (const open of runs) {
    for (const close of runs) {
      const lines = [];
      for (const before of around) {
        for (const after of around) lines.push(`${before}${open}x y${close}${after}`);
      }
      cases.push({ name: `${open} … ${close} between every pair of neighbors`, content: lines.join("\n\n") });
    }
  }
  const random = seeded(11);
  const bits = ["*", "**", "***", "_", "__", "~~", "a", "b", " ", " ", ".", "(", ")", "é", "\\", "`", "[", "]", "\n"];
  for (let index = 0; index < 300; index++) {
    const length = between(random, 4, 24);
    let content = "";
    for (let at = 0; at < length; at++) content += pick(random, bits);
    cases.push({ name: `runs of marks ${index}`, content });
  }
  return cases;
}

/** Every name of an entity that the Node server knows, and names near them. */
function entityCases() {
  // The names are those of the table of the HTML standard that end with a semicolon, in
  // tools/fixtures/pages/entity-names.json. The answers come from the Node server, so a name
  // that one of the two servers lacks shows as a difference.
  const names = JSON.parse(readFileSync(join(root, "tools/fixtures/pages/entity-names.json"), "utf8"));
  const cases = [];
  for (let at = 0; at < names.length; at += 150) {
    const some = names.slice(at, at + 150);
    cases.push({ name: `names ${at} to ${at + some.length - 1}`, content: some.map((name) => `&${name};`).join(" ") });
    cases.push({ name: `names ${at} to ${at + some.length - 1} without the semicolon`, content: some.map((name) => `&${name} x`).join(" ") });
  }
  cases.push({ name: "names in an address and a title", content: names.slice(0, 80).map((name) => `[a](/&${name}; "&${name};")`).join("\n") });
  const numbers = [0, 1, 8, 9, 10, 11, 12, 13, 31, 32, 127, 128, 129, 130, 150, 159, 160, 0xd7ff, 0xd800, 0xdfff, 0xe000, 0xfdd0, 0xfdef, 0xfffd, 0xfffe, 0xffff, 0x10000, 0x1fffe, 0x1ffff, 0x10fffe, 0x10ffff, 0x110000, 9999999];
  cases.push({ name: "numbers at every edge", content: numbers.map((code) => `&#${code}; &#x${code.toString(16)}; &#X${code.toString(16).toUpperCase()};`).join("\n") });
  cases.push({ name: "numbers at every edge in an address", content: numbers.map((code) => `[a](/x&#${code};y "t&#x${code.toString(16)};")`).join("\n") });
  cases.push({ name: "numbers too long for the text and read in an address", content: ["&#00000065;", "&#000000065;", "&#x0000041;", "&#x00000041;", "&#0000000128;", "&#99999999;", "&#999999999999;"].map((entity) => `${entity} [a](/x${entity} "${entity}")`).join("\n\n") });
  return cases;
}

/** A block of code for every language that the Node server colors, by each of its names. */
function languageCases() {
  const sample = [
    "// a comment, and # another",
    'const name = "text" + 42; /* more */',
    "function run(a, b) { return a < b && b > 0 ? 'yes' : null; }",
    "class Thing extends Other { }",
    "<tag attr=\"value\">text &amp; more</tag>",
    "SELECT * FROM table WHERE id = 1;",
    "key: value",
    "- item: [1, 2.5, true]",
    "def run(self): pass  # end",
    "@decorator $variable %hash ${inside}",
  ].join("\n");
  const cases = [];
  for (const language of highlighter.listLanguages()) {
    const names = [language, ...(highlighter.getLanguage(language).aliases ?? [])];
    for (const name of names) cases.push({ name: `the language ${name}`, content: `\`\`\`${name}\n${sample}\n\`\`\`` });
  }
  return cases;
}

/** Characters and lengths that no editor writes. */
function oddCases() {
  const cases = [
    { name: "line breaks of Windows", content: "# Title\r\n\r\nalpha\r\nbravo  \r\ncharlie\r\n\r\n- a\r\n- b\r\n\r\n```js\r\nconst a = 1;\r\n```\r\n" },
    { name: "line breaks of old Macs", content: "# Title\r\ralpha\rbravo\r\r- a\r- b\r" },
    { name: "line breaks mixed", content: "alpha\r\n\rbravo\n\r\ncharlie\r\r\ndelta" },
    { name: "the character zero", content: "alpha\0bravo\n\n# a\0b\n\n`c\0d`\n\n[e\0f](/g\0h)\n\n[[i\0j]]" },
    { name: "a mark of byte order", content: "\ufeff# Title\n\ntext" },
    { name: "a mark of byte order then front matter", content: "\ufeff---\ntitle: a\n---\n\n# Title" },
    { name: "control characters", content: "a\u0001b\u0007c\u0008d\u000be\u000cf\u001bg\u007fh\u0085i\u009fj" },
    { name: "a vertical tab and a form feed as white space", content: "#\u000bnot a heading\n\n#\u000calso not\n\n-\u000bnot a list\n\n*a\u000b*\n\n*\u000ca*" },
    { name: "spaces of Unicode", content: "#\u00a0not a heading\n\n-\u2003not a list\n\n*\u2003a\u2003*\n\n**\u3000a\u3000**\n\n_a\u1680_\n\n[a]:\u00a0/b\n\n[a]" },
    { name: "separators of lines of Unicode", content: "alpha\u2028bravo\u2029charlie\n\n# a\u2028b\n\n[[a\u2028b]]\n\n$a\u2028b$" },
    { name: "only white space", content: " \t \n\n  \n\t" },
    { name: "empty", content: "" },
    { name: "one line break", content: "\n" },
    { name: "one character", content: "*" },
    { name: "characters that change length in capitals in a reference", content: "[ǰ]: /a\n[ΐ]: /b\n[ﬃ]: /c\n[İ]: /d\n[ı]: /e\n[K]: /f\n[ς]: /g\n\n[J̌] [ǰ] [Ϊ́] [FFI] [ffi] [i̇] [I] [i] [k] [K] [Σ] [σ] [ς]" },
    { name: "a reference label at the limit of 999", content: `[${"a".repeat(999)}]: /ok\n\n[${"a".repeat(999)}]\n\n[${"b".repeat(1000)}]: /no\n\n[${"b".repeat(1000)}]` },
    { name: "a reference label of wide characters at the limit", content: `[${"😀".repeat(999)}]: /ok\n\n[${"😀".repeat(999)}]\n\n[${"😀".repeat(1000)}]: /no\n\n[${"😀".repeat(1000)}]` },
    { name: "a wikilink of a thousand units", content: `[[${"a".repeat(996)}]] and ![[${"b".repeat(995)}]]` },
    { name: "a wikilink of a thousand and one units", content: `[[${"a".repeat(997)}]] and ![[${"b".repeat(996)}]]` },
    { name: "a wikilink of wide characters at the limit", content: `[[${"😀".repeat(498)}]] and [[${"😀".repeat(499)}]] and [[a${"😀".repeat(498)}]] and ![[${"😀".repeat(498)}]]` },
    { name: "a wikilink after a thousand units of text", content: `${"x".repeat(1200)} [[Clearing]]` },
    { name: "a table with many cells", content: `|${" a |".repeat(300)}\n|${"---|".repeat(300)}\n${`|${" b |".repeat(300)}\n`.repeat(4)}` },
    { name: "a long line of marks", content: `${"*a ".repeat(400)}\n\n${"_a ".repeat(400)}\n\n${"**a".repeat(300)}\n\n${"a**".repeat(300)}\n\n${"~~a".repeat(300)}` },
    { name: "many backticks", content: `${"`a".repeat(500)}\n\n${"``".repeat(100)}a\n\n${Array.from({ length: 40 }, (_, n) => `${"`".repeat(n + 1)}a`).join(" ")}` },
    { name: "many brackets", content: `${"[".repeat(300)}a${"]".repeat(300)}\n\n${"[a](".repeat(120)}/u${")".repeat(120)}\n\n${"![".repeat(40)}a${"](/u)".repeat(40)}` },
    { name: "many links to one reference", content: `${"[a] ".repeat(600)}\n\n[a]: /${"u".repeat(300)} "${"t".repeat(300)}"` },
    { name: "quotes a hundred and fifty deep", content: `${"> ".repeat(150)}alpha` },
    { name: "lists a hundred and fifty deep", content: Array.from({ length: 150 }, (_, depth) => `${"  ".repeat(depth)}- a`).join("\n") },
    { name: "quotes and lists mixed deep", content: `${"> - ".repeat(60)}alpha` },
    { name: "emphasis two hundred deep", content: `${"*a **b ".repeat(100)}c${" b** a*".repeat(100)}` },
    { name: "links inside emphasis deep", content: `${"*[".repeat(120)}a${"](/u)*".repeat(120)}` },
    { name: "images thirty deep", content: `${"![a ".repeat(30)}b${" c](/u)".repeat(30)}` },
    { name: "notes in the line thirty deep", content: `a${"^[b ".repeat(30)}c${" d]".repeat(30)}` },
    { name: "a paragraph of a hundred thousand characters", content: "alpha bravo charlie delta ".repeat(4000) },
    { name: "a formula before a thousand dollars", content: `$a$ ${"$ ".repeat(1000)}` },
    { name: "many notes", content: `${Array.from({ length: 120 }, (_, n) => `a[^${n}]`).join(" ")}\n\n${Array.from({ length: 120 }, (_, n) => `[^${n}]: note ${n}`).join("\n")}` },
    { name: "many headings with the same words", content: Array.from({ length: 60 }, (_, n) => `${"#".repeat((n % 6) + 1)} Same`).join("\n\n") },
  ];
  return cases;
}

/** The Markdown files of this repository, as pages. */
function fileCases() {
  const cases = [];
  const walk = (folder) => {
    for (const name of readdirSync(folder).sort()) {
      const path = join(folder, name);
      if (statSync(path).isDirectory()) walk(path);
      else if (name.endsWith(".md")) cases.push({ name: relative(root, path), content: readFileSync(path, "utf8") });
    }
  };
  for (const folder of ["docs", "examples", "agent-kit"]) walk(join(root, folder));
  return cases;
}

/** Lines of the files of this repository in another order, which breaks every structure they had. */
function shuffledCases(files, seed = 23, count = 500) {
  const random = seeded(seed);
  const lines = files.flatMap((file) => file.content.split("\n"));
  const cases = [];
  for (let index = 0; index < count; index++) {
    const parts = [];
    const windows = between(random, 3, 12);
    for (let at = 0; at < windows; at++) {
      const start = between(random, 0, lines.length - 5);
      parts.push(lines.slice(start, start + between(random, 1, 4)).join("\n"));
    }
    cases.push({ name: `lines of the files ${index}`, content: parts.join(pick(random, ["\n", "\n", "\n\n"])), ...(index % 5 === 0 ? { still: true } : {}), ...(index % 7 === 0 ? { id: `c${index}` } : {}) });
  }
  return cases;
}

const inlines = [
  "alpha", "bravo charlie", "*em*", "**strong**", "***both***", "_em_", "__strong__", "~~gone~~", "`code`", "`` a ` b ``",
  "[link](/url)", '[link](/url "title")', "[ref][r]", "[r]", "[collapsed][]", "![img](/i.png)", "![img][r]", "<https://example.com>",
  "<a@b.co>", "https://example.com/a?b=c", "a@b.co", "[[Clearing]]", "[[Clearing|words]]", "[[Nothing#part]]", "![[logo.png]]",
  "![[report.pdf]]", "![[flow]]", "[[#part]]", "$a^2$", "$$b$$", "$5", "x[^1]", "x[^2]", "^[inline note]", "&amp;", "&copy;", "&#35;",
  "&nope;", "\\*", "\\\\", "<b>", "</b>", "<!-- c -->", "a  \nb", "a\\\nb", "a\nb", "😀", "é", "東京", "1 < 2", '"q"', "'s'", "[ ]", "[x]",
  "*", "**", "_", "`", "[", "]", "(", ")", "!", "|", "$", "~", "#", ">", "-", "+", "=", ":", "^", "\\",
];
const blocks = [
  (text) => text(),
  (text) => `# ${text()}`,
  (text) => `## ${text()} ##`,
  (text) => `${text()}\n===`,
  (text) => `${text()}\n---`,
  (text) => `- ${text()}\n- ${text()}`,
  (text) => `- [ ] ${text()}\n- [x] ${text()}`,
  (text) => `1. ${text()}\n2. ${text()}`,
  (text) => `7) ${text()}`,
  (text) => `> ${text()}`,
  (text) => `> ${text()}\n${text()}`,
  (text) => `    ${text()}`,
  (text) => `\`\`\`\n${text()}\n\`\`\``,
  (text) => `\`\`\`js\n${text()}\n\`\`\``,
  (text) => `~~~mermaid\n${text()}\n~~~`,
  (text) => `$$\n${text()}\n$$`,
  (text) => `| ${text()} | ${text()} |\n|---|:-:|\n| ${text()} | ${text()} |`,
  (text) => `${text()} | ${text()}\n--- | ---\n${text()}`,
  (text) => `[r]: /ref "${text()}"`,
  (text) => `[^1]: ${text()}`,
  (text) => `[^2]: ${text()}\n\n    ${text()}`,
  () => "---",
  () => "***",
  () => "<div>",
  () => "",
  (text) => `- ${text()}\n  - ${text()}\n    ${text()}`,
  (text) => `- ${text()}\n\n  ${text()}`,
  (text) => `* ${text()}\n\n* ${text()}`,
];
const prefixes = ["", "", "", "", "> ", "- ", "  ", "    ", "1. ", ">> ", "> - ", "   "];

/** Pages put together from blocks and from what goes inside them, in every order. */
function mixedCases(seed = 37, count = 2000) {
  const random = seeded(seed);
  const cases = [];
  const text = () => Array.from({ length: between(random, 1, 5) }, () => pick(random, inlines)).join(pick(random, [" ", " ", "", " ", "\n"]));
  for (let index = 0; index < count; index++) {
    const parts = [];
    const some = between(random, 1, 6);
    for (let at = 0; at < some; at++) {
      const prefix = pick(random, prefixes);
      const block = pick(random, blocks)(text);
      parts.push(block.split("\n").map((line, number) => (number === 0 || random() < 0.8 ? prefix : "") + line).join("\n"));
    }
    cases.push({ name: `blocks ${index}`, content: parts.join(pick(random, ["\n", "\n\n", "\n\n", "\n\n\n"])), ...(index % 4 === 0 ? { still: true } : {}), ...(index % 6 === 0 ? { id: `c${index}` } : {}) });
  }
  return cases;
}

const soup = [
  "*", "**", "_", "__", "`", "``", "```", "~~", "~", "~~~", "[", "]", "(", ")", "![", "[[", "]]", "![[", "|", "$", "$$", "\\", "<", ">", "&",
  "&amp;", "&#x41;", "#", "##", "-", "+", "1.", "2)", ">", ":", "//", "://", "http://a.co", "https://b.co/c?d=e", "@", "a@b.co", "^[", "[^1]",
  "[^1]:", "[r]:", '"', "'", " ", " ", " ", "  ", "\n", "\n", "\n\n", "\t", "    ", "a", "b", "bravo", "é", "😀", "東", "0", "5", "---",
  "===", "js", "mermaid", "Clearing", "Nothing", "/url", ":-", "-|-", "[ ]", "[x]", ".", ",", "!", "?", ";", "=", "{", "}", "%", "^",
  "\u00a0", "\\\n", "  \n",
];

/** Pages made of marks in any order, which no person writes and every parser must still read the same. */
function soupCases(seed = 53, count = 2500) {
  const random = seeded(seed);
  const cases = [];
  for (let index = 0; index < count; index++) {
    const length = between(random, 5, 90);
    let content = "";
    for (let at = 0; at < length; at++) content += pick(random, soup);
    cases.push({ name: `marks ${index}`, content, ...(index % 4 === 0 ? { still: true } : {}), ...(index % 6 === 0 ? { id: `c${index}` } : {}) });
  }
  return cases;
}

// ---------------------------------------------------------------------------------------------
// What the Node server answers for a case.

// `wordsOf` cuts its words at a number of UTF-16 units, and KaTeX cuts the formula it quotes in
// a message the same way. Either cut may fall between the two halves of one character.
// JavaScript keeps the half, and a text in Rust cannot: the Rust server writes U+FFFD there,
// which is also what Node writes when it sends the text as UTF-8. The fixture holds these
// texts as `toWellFormed` gives them, which is that.
let halves = 0;
function whole(text) {
  if (!text.isWellFormed()) halves += 1;
  return text.toWellFormed();
}
function answer(one) {
  const page = renderPage(one.content, find, one.id, one.still ? still : undefined);
  const first = page.headings[0];
  return {
    ...one,
    html: whole(page.html),
    headings: page.headings,
    // The words of the page: as the server asks for them, with the first heading as the
    // title, and with a short limit.
    words: whole(wordsOf(one.content, find, "")),
    wordsTitled: whole(wordsOf(one.content, find, first ? first.text.trim() : "Clearing")),
    wordsShort: whole(wordsOf(one.content, find, "", 30)),
    mermaid: mermaidOf(one.content),
  };
}

// The families made by a generator hold thousands of pages. A long answer of theirs is kept as
// its SHA-256 and its length, which compares the same bytes in a tenth of the room. `--full`
// writes every answer whole, to see where two answers differ.
const full = process.argv.includes("--full");
function short(family, one) {
  if (full || !["emphasis", "shuffled", "mixed", "soup"].includes(family) || one.html.length <= 300) return one;
  const { html, ...rest } = one;
  return { ...rest, htmlSha256: createHash("sha256").update(html).digest("hex"), htmlLength: Buffer.byteLength(html) };
}

function write(family, about, cases, file = join(root, "fixtures/markdown", `pages-${family}.json`)) {
  const names = new Set();
  for (const one of cases) {
    if (names.has(one.name)) throw new Error(`Two cases of ${family} are named "${one.name}".`);
    names.add(one.name);
  }
  const lines = cases.map((one) => `    ${JSON.stringify(short(family, answer(one)))}`);
  const head = {
    about: `${about} What apps/server/src/markdown.ts answers, for crates/server/src/markdown/ to answer the same.`,
    made: "Made by `node tools/fixtures/markdown.mjs`. Do not edit: change the script or tools/fixtures/pages/ and run it again.",
    documents,
    still: { kindName: "A <{kind}> & more", download: still.download },
  };
  const text = `${JSON.stringify(head, null, 2).replace(/\n}$/, "")},\n  "cases": [\n${lines.join(",\n")}\n  ]\n}\n`;
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, text);
  console.log(`${String(cases.length).padStart(5)} cases  ${(text.length / 1024).toFixed(0).padStart(6)} kB  ${relative(root, file)}`);
  return cases.length;
}

/** The anchors of headings and the addresses of documents. */
function names() {
  const texts = [
    "", " ", "a", "A b", "Olá, São Paulo!", "Ação e reação", "Über uns", "Ça va", "Ελληνικά", "Привет мир", "東京タワー", "مرحبا",
    "  spaces  around  ", "--dashes--", "-a-", "a--b", "a - b", "!!!", "😀", "a😀b", "C++ & C#", "100%", "snake_case", "a‿b", "a.b/c",
    "Cafe\u0301", "Caf\u00e9", "\ufb01ne", "\u212b", "\u00bd", "\u01c5", "\u0130stanbul", "\u00df", "\u1e9e", "\u0149", "\u2167", "\u2460",
    "\u0663", "a\u0300\u0301b", "\u0300", "a\u200db", "a\u00adb", "한글", "\u1100\u1161", "ǆ", "Ǆ", "ς Σ σ", "a\tb\nc", "１２３", "ＡＢＣ",
  ];
  const paths = [
    "", "a.md", "finance/Clearing.md", "guides/Olá mundo.md", "a b/c d.md", "a/b/c/d.md", "/a", "a/", "a//b", "100%.md", "a?b#c.md",
    "a&b=c.md", "a+b.md", "(a)[b]!*'.md", "~a_b-c.d", "😀.md", "東京/タワー.png", 'q"u<o>te.md', "a;b,c:d@e$f.md",
  ];
  const cases = [
    ...texts.map((text) => ({ name: `the anchor of ${JSON.stringify(text)}`, call: "slug", args: [text], expected: slug(text) })),
    ...paths.map((path) => ({ name: `the address of ${JSON.stringify(path)}`, call: "pageUrl", args: [path], expected: pageUrl(path) })),
  ];
  const text = `${JSON.stringify({ about: "The anchor of a heading and the address of a document: slug and pageUrl of apps/server/src/markdown.ts.", made: "Made by `node tools/fixtures/markdown.mjs`. Do not edit: change the script and run it again.", cases }, null, 2)}\n`;
  writeFileSync(join(root, "fixtures/markdown/names.json"), text);
  console.log(`${String(cases.length).padStart(5)} cases  ${(text.length / 1024).toFixed(0).padStart(6)} kB  names.json`);
  return cases.length;
}

const flag = (name) => (process.argv.includes(name) ? process.argv.slice(process.argv.indexOf(name) + 1) : null);
if (flag("--soak")) {
  // More pages of the three generators, with another seed, for a longer comparison that is
  // not kept: `MARKDOWN_MORE=<file> cargo test -p lonely-wiki-server --test markdown more`.
  const [seed, count, file] = flag("--soak");
  const each = Math.ceil(Number(count) / 3);
  write("soak", `Generated pages with the seed ${seed}.`, [...mixedCases(Number(seed), each), ...soupCases(Number(seed) + 1, each), ...shuffledCases(fileCases(), Number(seed) + 2, each)], file);
} else if (flag("--pages")) {
  // The pages of a JSON file, a list of texts, for a comparison that is not kept.
  const [from, file] = flag("--pages");
  write("more", `The pages of ${from}.`, JSON.parse(readFileSync(from, "utf8")).map((content, index) => ({ name: `page ${index}`, content })), file);
} else {
  let total = 0;
  total += write("commonmark", "The constructs of CommonMark, section by section, in cases written for this project.", written("commonmark"));
  total += write("emphasis", "Runs of marks of emphasis beside every kind of neighbor.", emphasisCases());
  total += write("entities", "Every name and number of an entity.", entityCases());
  total += write("tables", "Tables.", written("tables"));
  total += write("strikethrough", "Strikethrough.", written("strikethrough"));
  total += write("tasks", "The items of a list with a box.", written("tasks"));
  total += write("linkify", "Addresses written in the text, and links to other sites.", written("linkify"));
  total += write("footnotes", "Notes, with and without a name for the text they are in.", again(written("footnotes"), { id: "c7" }, "named"));
  total += write("wikilinks", "Links between documents, on the screens and in a page without scripts.", again(written("wikilinks"), { still: true }, "still"));
  total += write("formulas", "Formulas in every position that is one or is not.", written("formulas"));
  total += write("code", "Blocks of code.", [...written("code"), ...languageCases()]);
  total += write("mermaid", "Diagrams written in a page, on the screens and in a page without scripts.", again(written("mermaid"), { still: true }, "still"));
  total += write("headings", "Headings, their anchors, and the words of a page.", written("headings"));
  total += write("hostile", "Text that tries to carry a script.", again(written("hostile"), { still: true, id: "c7" }, "still and named"));
  total += write("odd", "Characters, lengths and depths that no editor writes.", oddCases());
  const files = fileCases();
  total += write("files", "Every Markdown file under docs/, examples/ and agent-kit/ on the day the script ran.", files);
  total += write("shuffled", "Lines of those files in another order.", shuffledCases(files));
  total += write("mixed", "Blocks and what goes inside them, put together by a generator with a fixed seed.", mixedCases());
  total += write("soup", "Marks in any order, by a generator with a fixed seed.", soupCases());
  total += names();
  console.log(`${String(total).padStart(5)} cases in all`);
  console.log(`${String(halves).padStart(5)} answers hold half of a character, written here as U+FFFD`);
}
