// Writes `fixtures/engine/`: what the three libraries of `packages/engine` answer in Node for
// formulas, blocks of code and Mermaid diagrams, asked as the scripts of `packages/engine/src`
// ask them. The server runs the same libraries in an interpreter inside itself, and its tests
// (`crates/server/tests/engine.rs` and `mermaid.rs`) ask the interpreter the same and must get
// the same bytes. So the files say what another engine of JavaScript answers, and a test that
// fails shows where the interpreter differs from it.
//
//   node tools/fixtures/engine.mjs
//
// Run it after the version of a library changes in `packages/engine/package.json`, and read
// the difference. The diagrams of `docs/`, `examples/` and `agent-kit/` are cases, so the
// file of the diagrams also changes when one of them does.
//
// An answer of more than 20,000 characters, and every answer of a family made by rule, is kept
// as its SHA-256 and its length, so that the files stay small. The comparison is still byte
// for byte.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { code as samples, formulas, longFlowchart, longLabelledFlowchart, longSequence, longTypeScript, other, valid } from "./engine-cases.mjs";

const root = fileURLToPath(new URL("../../", import.meta.url));
const engine = createRequire(join(root, "packages/engine/package.json"));
const versionOf = (name, from = engine) => JSON.parse(readFileSync(from.resolve(`${name}/package.json`), "utf8")).version;

// --- The libraries, loaded and asked as the scripts of packages/engine/src load and ask them.
// The plugin is given something that only keeps its renderers (src/katex.js).
const katexPlugin = engine("@vscode/markdown-it-katex");
const rules = {};
const ruler = { after() {}, before() {}, push() {} };
(katexPlugin.default ?? katexPlugin)({ inline: { ruler }, block: { ruler }, core: { ruler }, renderer: { rules } }, { throwOnError: false, trust: false, strict: "ignore", maxExpand: 500, maxSize: 20 });
// The languages of highlight.js/lib/common, and nothing for a language it does not know (src/hljs.js).
const { default: highlighter } = await import(pathToFileURL(join(dirname(engine.resolve("highlight.js/package.json")), "es/common.js")).href);
const { default: mermaid } = await import(pathToFileURL(engine.resolve("mermaid")).href);

/** What stops a Mermaid diagram from being drawn, or null, in the words that the server says (crates/server/src/mermaid.rs). */
async function mermaidProblem(text) {
  try {
    await mermaid.parse(text);
    return null;
  } catch (error) {
    if (error?.code === "UNSUPPORTED_DIAGRAM") {
      return "Mermaid does not know this diagram. The first line names the kind of diagram, such as `flowchart LR`, `sequenceDiagram` or `stateDiagram-v2`.";
    }
    return error instanceof Error ? error.message : String(error);
  }
}

// An answer may hold half of a character: KaTeX quotes a formula cut at a number of UTF-16
// units. The fixtures hold U+FFFD for the half (`toWellFormed`), as the scripts of the
// interpreter answer it, since a text in Rust holds no half.
/** A formula as the renderer of the plugin writes it: what the server puts in the page. */
const formula = (tex, block) => (block ? rules.math_block : rules.math_inline)([{ content: tex }], 0).toWellFormed();
/** The colors of a block of code, or nothing for a language that highlight.js does not know. */
const color = (code, language) => (highlighter.getLanguage(language) ? highlighter.highlight(code, { language, ignoreIllegals: true }).value : "").toWellFormed();

const sha256 = (text) => createHash("sha256").update(text, "utf8").digest("hex");
const bytes = (text) => Buffer.byteLength(text, "utf8");
/** The answer in full, or its fingerprint when it is long or the family asks for it. */
const kept = (answer, short) => (short || answer.length > 20_000 ? { sha256: sha256(answer), bytes: bytes(answer) } : { html: answer });

// A child of this script draws the deep formulas with four times the stack, to know what a
// formula looks like when the stack is enough.
if (process.argv[2] === "--deep") {
  const asked = JSON.parse(readFileSync(0, "utf8"));
  // The script ends when the answers are written whole, and goes no further.
  await new Promise(() => process.stdout.write(JSON.stringify(asked.map(({ tex, block }) => formula(tex, block))), () => process.exit(0)));
}

const made = (what) =>
  `Made by \`node tools/fixtures/engine.mjs\` from ${what}, on Node ${process.version}. Do not edit: the tests of the server compare its interpreter with these answers, byte for byte.`;

/** Writes a fixture with one case on each line, so that a change shows as the lines it changes. */
function write(name, head, cases) {
  mkdirSync(join(root, "fixtures/engine"), { recursive: true });
  const fields = Object.entries(head).map(([key, value]) => `${JSON.stringify(key)}: ${JSON.stringify(value)},\n`).join("");
  const text = `{\n${fields}"cases": [\n${cases.map((one) => JSON.stringify(one)).join(",\n")}\n]\n}\n`;
  writeFileSync(join(root, `fixtures/engine/${name}.json`), text);
  console.log(`fixtures/engine/${name}.json: ${cases.length} cases, ${(text.length / 1024).toFixed(0)} kB`);
}

// ---------------------------------------------------------------------------------------------
// Formulas
// ---------------------------------------------------------------------------------------------
{
  const cases = [];
  // What a formula writes to the console of Node. The interpreter of the server has no
  // console, so there it is dropped.
  const log = console.log;
  const error = console.error;
  let printed = [];
  console.log = console.error = (...parts) => printed.push(parts.map(String).join(" "));
  const add = (name, tex, block, short = false) => {
    printed = [];
    const html = formula(tex, block);
    cases.push({ name, tex, block, ...kept(html, short), ...(printed.length ? { printed } : {}) });
  };

  for (const [name, tex] of Object.entries(formulas)) {
    add(`${name} (in line)`, tex, false);
    add(`${name} (block)`, tex, true);
  }
  // What the renderers of the plugin do before KaTeX: the backticks, and the environments
  // that are drawn as a block even in a line.
  const plugin = {
    "backticks around": "`a + b`",
    "backticks and nothing": "``",
    "one letter in backticks": "`a`",
    "a backtick at the start only": "`a + b",
    "align in a line": "\\begin{align} a &= b \\end{align}",
    "ALIGN in capitals in a line": "\\BEGIN{ALIGN} a &= b \\END{ALIGN}",
    "equation in a line": "\\begin{equation} a = b \\end{equation}",
    "gather in a line": "\\begin{gather} a = b \\\\ c = d \\end{gather}",
    "cd in a line": "\\begin{CD} A @>a>> B \\\\ @VbVV @AAcA \\\\ C @= D \\end{CD}",
    "alignat in a line": "\\begin{alignat}{2} 10&x+ &3&y = 2 \\\\ 3&x+&13&y = 4 \\end{alignat}",
    "aligned, which stays in the line": "\\begin{aligned} a &= b \\end{aligned}",
    "several lines": "a +\nb +\n\nc",
    "a quote and a tag in a wrong formula": "\\frac{'\"<b>&}",
    "text outside ASCII": "\\text{日本語 مرحبا 😀 e\u0301} + é + ω",
    "a dollar inside": "\\text{\\$5} + \\$",
    "strict: a new line in a block": "a \\\\ b",
    "a tab and a carriage return": "a\t+\r\nb",
    "the character zero": "a \0 b",
    "a very long number": "1".repeat(3000),
  };
  for (const [name, tex] of Object.entries(plugin)) {
    add(`plugin: ${name} (in line)`, tex, false);
    add(`plugin: ${name} (block)`, tex, true);
  }
  add("long: 400 fractions (block)", Array.from({ length: 400 }, (_, i) => `\\frac{x_{${i}}}{${i + 1}}`).join(" + "), true);

  // How deep a formula nests is the stack of whoever runs KaTeX, not KaTeX. Node's own limit
  // moves from one run to the next (1056 to 1149 roots were measured in one process), and the
  // interpreter of the server has another (796 roots, 3822 braces, 682 fractions on an
  // Apple M3). So each case holds the two answers that exist, the formula drawn and the
  // formula stopped, and says which one the server must give. `either` is the stretch where
  // Node and the interpreter differ or the machine decides. `limit` is a formula that Node
  // gives up on in a quarter of a second, when its stack ends, and that the interpreter, which
  // is slower, is still reading when the limit of time of the server stops it: there the
  // server says that the formula is too large to draw.
  const nest = (open, close, depth) => open.repeat(depth) + "x" + close.repeat(depth);
  const escapeHtml = (text) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#039;");
  const depths = [
    ["roots", "\\sqrt{", "}", [[300, "drawn"], [900, "either"], [5000, "stopped"]]],
    ["braces", "{", "}", [[1000, "drawn"], [3400, "either"], [20000, "stopped"]]],
    ["fractions", "\\frac{1}{", "}", [[300, "drawn"], [660, "either"], [5000, "limit"]]],
  ];
  const deep = depths.flatMap(([kind, open, close, list]) => list.map(([depth, rust]) => ({ name: `deep: ${depth} nested ${kind}`, tex: nest(open, close, depth), block: false, rust })));
  const drawn = JSON.parse(execFileSync(process.execPath, ["--stack-size=3900", fileURLToPath(import.meta.url), "--deep"], { input: JSON.stringify(deep), maxBuffer: 1 << 28, encoding: "utf8" }));
  for (const [index, one] of deep.entries()) {
    const stopped = `<span class="katex-error" title="${escapeHtml(one.tex)}">RangeError: Maximum call stack size exceeded</span>`;
    const node = formula(one.tex, one.block);
    const deepDrew = !drawn[index].includes("katex-error");
    if (node !== stopped && node !== drawn[index]) throw new Error(`${one.name}: Node answered neither the formula drawn nor the formula stopped.`);
    const tooDeep = one.rust === "stopped" || one.rust === "limit";
    if (!tooDeep && !deepDrew) throw new Error(`${one.name}: even four times the stack did not draw it.`);
    if (tooDeep && (deepDrew || node !== stopped)) throw new Error(`${one.name}: it was meant to be too deep for everyone, and was drawn.`);
    if (one.rust === "drawn" && node !== drawn[index]) throw new Error(`${one.name}: it was meant to be drawn by everyone, and Node stopped.`);
    cases.push({
      name: one.name,
      tex: one.tex,
      block: one.block,
      rust: one.rust,
      ...(deepDrew ? { drawn: { sha256: sha256(drawn[index]), bytes: bytes(drawn[index]) } } : {}),
      stopped: { sha256: sha256(stopped), bytes: bytes(stopped) },
    });
  }

  // Every command and every environment that KaTeX names in its own text, in a few shapes.
  const source = readFileSync(createRequire(engine.resolve("@vscode/markdown-it-katex")).resolve("katex"), "utf8");
  const commands = [...new Set([...source.matchAll(/"(\\\\[a-zA-Z]+\*?)"/g)].map((match) => match[1].replace("\\\\", "\\")))].sort();
  const environments = [...new Set([...source.matchAll(/names: \[((?:"[a-zA-Z*]+",?\s*)+)\]/g)].flatMap((match) => [...match[1].matchAll(/"([a-zA-Z*]+)"/g)].map((name) => name[1])))].sort();
  if (commands.length < 500 || environments.length < 30) throw new Error(`Only ${commands.length} commands and ${environments.length} environments were found in the text of KaTeX.`);
  for (const command of commands) {
    add(`by rule: ${command} alone`, command, false, true);
    add(`by rule: ${command}{a}`, `${command}{a}`, false, true);
    add(`by rule: x ${command}{a}{b} y (block)`, `x ${command}{a}{b} y`, true, true);
    add(`by rule: a ${command} b^2_i (block)`, `a ${command} b^2_i`, true, true);
  }
  for (const environment of environments) {
    add(`by rule: environment ${environment} (block)`, `\\begin{${environment}} a & b \\\\ c & d \\end{${environment}}`, true, true);
    add(`by rule: environment ${environment} with an argument`, `\\begin{${environment}}{cc} a & b \\\\ c & d \\end{${environment}}`, false, true);
  }
  console.log = log;
  console.error = error;
  write("formulas", { made: made(`katex ${versionOf("katex", createRequire(engine.resolve("@vscode/markdown-it-katex")))} behind @vscode/markdown-it-katex ${versionOf("@vscode/markdown-it-katex")}`) }, cases);
}

// ---------------------------------------------------------------------------------------------
// Code
// ---------------------------------------------------------------------------------------------
{
  const cases = [];
  const languages = highlighter.listLanguages();
  const missing = languages.filter((name) => !(name in samples));
  if (missing.length) throw new Error(`No sample for these languages of highlight.js/lib/common: ${missing.join(", ")}`);
  const add = (name, input, language, short = false) => cases.push({ name, ...input, language, ...kept(color(input.code ?? samples[input.sample], language), short) });

  for (const language of languages) add(`language: ${language}`, { sample: language }, language);
  for (const language of languages) for (const alias of highlighter.getLanguage(language).aliases ?? []) add(`alias: ${alias} of ${language}`, { sample: language }, alias, true);
  const names = {
    "upper case": ["rust", "RUST"],
    "mixed case": ["javascript", "JavaScript"],
    "unknown": ["plaintext", "brainfudge"],
    "empty": ["plaintext", ""],
    "a space before": ["javascript", " js"],
    "the word mermaid": ["plaintext", "mermaid"],
    "a name of every object": ["javascript", "constructor"],
    "the prototype": ["javascript", "__proto__"],
    "a method of every object": ["javascript", "toString"],
    "the Kelvin sign for a K": ["kotlin", "\u212Aotlin"],
    "a capital with a dot": ["ini", "İNİ"],
    "outside ASCII": ["plaintext", "日本語"],
  };
  for (const [name, [sample, language]] of Object.entries(names)) add(`name: ${name}`, { sample }, language);
  const texts = {
    "nothing": ["", "rust"],
    "only a line break": ["\n", "json"],
    "outside ASCII": [`const s = "Olá, São Paulo ✓ 日本語 😀 e\u0301"; // comentário\n`, "javascript"],
    "what the language refuses": ["<<<<<<< HEAD\n}}}} ]] @@ $$ `` ''' \"\n", "json"],
    "line breaks of Windows": ["let a = 1;\r\nlet b = 2;\r\n", "javascript"],
    "tabs": ["if (a) {\n\treturn\t1;\n}\n", "c"],
    "the character zero": ["a \0 b = 'x';\n", "python"],
    "HTML to escape": [`<a href="x">&amp; 'q'</a>`, "plaintext"],
    "a long line": [`const a = [${"1, ".repeat(3000)}1];\n`, "javascript"],
    "deep brackets": [`${"[".repeat(400)}1${"]".repeat(400)}\n`, "json"],
    "a string never closed": ['const a = "never closed\nlet b = `also ${open\n', "typescript"],
  };
  for (const [name, [code, language]] of Object.entries(texts)) add(`text: ${name}`, { code }, language);
  add("long: typescript 2000 lines", { code: longTypeScript(2000) }, "typescript");
  // Every sample colored as every other language: text that the language was not made for.
  for (const sample of languages) for (const language of languages) if (sample !== language) add(`by rule: ${sample} as ${language}`, { sample }, language, true);
  write("code", { made: made(`highlight.js ${versionOf("highlight.js")}, the languages of highlight.js/lib/common`), samples }, cases);
}

// ---------------------------------------------------------------------------------------------
// Diagrams
// ---------------------------------------------------------------------------------------------
{
  const cases = [];
  const add = async (name, text) => cases.push({ name, text, problem: (await mermaidProblem(text))?.toWellFormed() ?? null });

  for (const [kind, text] of Object.entries(valid)) {
    await add(`kind: ${kind}`, text);
    if (cases.at(-1).problem !== null) throw new Error(`The diagram of kind ${kind} was meant to be right: ${cases.at(-1).problem}`);
  }
  for (const [name, text] of Object.entries(other)) await add(name, text);
  // The diagrams that the tests of the Node server asked about, when there was one.
  await add("test: wrong arrow", "flowchart LR\n a --> \n");
  await add("test: no kind", "a drawing of something\n");
  await add("test: pie", 'pie title Outcomes\n "Approved" : 92\n "Declined" : 8\n');
  await add("test: sequence", "sequenceDiagram\n  Shop->>Acquirer: authorize\n");

  // The diagrams of this repository: the documents `.mmd` and the blocks named `mermaid`.
  const files = [];
  const walk = (folder) => {
    for (const name of readdirSync(folder).sort()) {
      const path = join(folder, name);
      if (statSync(path).isDirectory()) walk(path);
      else if (/\.(md|mmd)$/.test(name)) files.push(path);
    }
  };
  for (const folder of ["docs", "examples", "agent-kit"]) walk(join(root, folder));
  for (const file of files) {
    const text = readFileSync(file, "utf8");
    const name = file.slice(root.length);
    if (file.endsWith(".mmd")) await add(`file: ${name}`, text);
    else for (const [index, match] of [...text.matchAll(/^```mermaid[^\n]*\n([\s\S]*?)^```/gm)].entries()) await add(`file: ${name}, diagram ${index + 1}`, match[1]);
  }

  await add("deep: json 200 levels", `json\n${"[".repeat(200)}1${"]".repeat(200)}\n`);
  await add("deep: json 300 levels", `json\n${"[".repeat(300)}1${"]".repeat(300)}\n`);
  await add("deep: 100 nested subgraphs", `flowchart TD\n${Array.from({ length: 100 }, (_, i) => `subgraph s${i}`).join("\n")}\nA --> B\n${"end\n".repeat(100)}`);
  await add("deep: 101 nested subgraphs", `flowchart TD\n${Array.from({ length: 101 }, (_, i) => `subgraph s${i}`).join("\n")}\nA --> B\n${"end\n".repeat(101)}`);
  await add("deep: 100 nested states", `stateDiagram-v2\n${Array.from({ length: 100 }, (_, i) => `state s${i} {`).join("\n")}\n[*] --> A\n${"}\n".repeat(100)}`);
  await add("deep: mindmap 100 levels", `mindmap\n${Array.from({ length: 100 }, (_, i) => " ".repeat(i) + `n${i}`).join("\n")}\n`);
  await add("long: flowchart 2000 nodes", longFlowchart(2000));
  await add("long: flowchart 2000 nodes with labels", longLabelledFlowchart(2000));
  await add("long: sequence 2000 messages", longSequence(2000));

  // Every right diagram made wrong by rule: cut short at every fifth character, each line
  // taken away, and one mark written as another.
  for (const [kind, text] of Object.entries(valid)) {
    for (let cut = 3; cut < text.length; cut += 5) await add(`by rule: ${kind} cut at ${cut}`, text.slice(0, cut));
    const lines = text.split("\n");
    for (let index = 1; index < lines.length - 1; index++) await add(`by rule: ${kind} without line ${index + 1}`, [...lines.slice(0, index), ...lines.slice(index + 1)].join("\n"));
    for (const [from, to] of [["-->", "->"], ['"', ""], [":", ";"], ["[", "("], ["{", ""], ["  ", "\t"], ["\n", "\r\n"], ["\n", " ; "]]) {
      if (text.includes(from)) await add(`by rule: ${kind} with ${JSON.stringify(from)} as ${JSON.stringify(to)}`, text.replaceAll(from, to));
    }
  }
  write("diagrams", { made: made(`mermaid ${versionOf("mermaid")}, through \`mermaid.parse\``) }, cases);
}
