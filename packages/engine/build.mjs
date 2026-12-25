// Builds the three scripts that the Rust server runs inside itself (decision 13): one for the
// colors of code, one for formulas, one for the check of a Mermaid diagram. Each is one file
// with no `import`, no `require` and nothing that asks the network, so the interpreter needs
// no loader. They are written to `dist/`, which git ignores, and `crates/server/build.rs`
// puts them inside the program.
//
//   pnpm bundles          at the root of the repository
//
// Besides the scripts it writes what the server and its tests read:
//   dist/languages.txt    every name and alias that highlight.js colors, in lower case
//   dist/versions.json    the version of every package inside each script
//   dist/NOTICES.txt      the license of every package inside the scripts
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { rolldown } from "rolldown";

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const require = createRequire(import.meta.url);

// Each library is the file that Node gives for the same words, so the script holds what
// `tools/fixtures/engine.mjs` runs in Node. KaTeX is the one that the plugin asks for with
// `require`.
const plugin = require.resolve("@vscode/markdown-it-katex");
const bundles = [
  { name: "hljs", alias: { "highlight.js/lib/common": fileURLToPath(import.meta.resolve("highlight.js/lib/common")) } },
  { name: "katex", alias: { "@vscode/markdown-it-katex": plugin, katex: createRequire(plugin).resolve("katex") } },
  { name: "mermaid", alias: { mermaid: fileURLToPath(import.meta.resolve("mermaid")) } },
];

/** The licenses that `deny.toml` allows a crate, which are the ones a package here may have. */
const allowed = new Set([...readFileSync(here("../../deny.toml"), "utf8").match(/^allow = \[([^\]]*)\]/m)[1].matchAll(/"([^"]+)"/g)].map((match) => match[1]));

/** Whether an SPDX expression can be met with the allowed licenses alone. */
function permissive(expression) {
  const words = String(expression).replace(/[()]/g, " ").trim();
  return words.split(/\s+OR\s+/i).some((choice) => choice.split(/\s+AND\s+/i).every((license) => allowed.has(license.trim())));
}

/** The package that a file belongs to: the nearest `package.json` that has a name and a version. */
function packageOf(file) {
  for (let folder = dirname(file); folder !== dirname(folder); folder = dirname(folder)) {
    const manifest = join(folder, "package.json");
    if (!existsSync(manifest)) continue;
    const { name, version, license, licenses } = JSON.parse(readFileSync(manifest, "utf8"));
    if (!name || !version) continue;
    const said = typeof license === "string" ? license : (license?.type ?? licenses?.map((one) => one.type).join(" OR ") ?? "");
    return { name, version, license: said, folder };
  }
  return null;
}

/** The text of the license of a package, and of what the package says it carries inside. */
function licenseText(folder) {
  const files = readdirSync(folder).filter((file) => /^(licen[cs]e|copying|notice|third[-_]party)/i.test(file)).sort();
  return files.map((file) => readFileSync(join(folder, file), "utf8").replace(/\r\n?/g, "\n").trim()).join("\n\n");
}

/** Writes a file only when what it holds changes, so that cargo does not build the server again for nothing. */
function write(name, content) {
  const file = here(`dist/${name}`);
  if (existsSync(file) && readFileSync(file, "utf8") === content) return false;
  writeFileSync(file, content);
  return true;
}

mkdirSync(here("dist"), { recursive: true });
const versions = {};
const packages = new Map();
const refused = [];
for (const { name, alias } of bundles) {
  const started = performance.now();
  const build = await rolldown({ input: here(`src/${name}.js`), resolve: { alias }, platform: "neutral", logLevel: "warn" });
  // Every `import()` of Mermaid is put in the one file.
  const { output } = await build.generate({ format: "iife", codeSplitting: false, minify: true });
  await build.close();
  if (output.length !== 1) throw new Error(`${name}: the build made ${output.length} files and the server loads one.`);
  const [{ code, modules }] = output;
  const left = code.match(/\b(?:require|import)\s*\(\s*["'`][^"'`]*["'`]\s*\)/);
  if (left) throw new Error(`${name}: the script still asks for a module: ${left[0]}`);

  const inside = new Map();
  for (const id of Object.keys(modules)) {
    if (!id.startsWith("/") || id.startsWith(here("src/"))) continue;
    const found = packageOf(id);
    if (!found) throw new Error(`${name}: no package was found for ${id}`);
    const key = `${found.name}@${found.version}`;
    inside.set(key, found);
    packages.set(key, found);
    if (!permissive(found.license)) refused.push(`${key}: ${found.license || "no license named"}`);
  }
  const list = [...inside.keys()].sort();
  versions[name] = list;
  // Two versions of KaTeX in one script would mean that the plugin draws with another KaTeX
  // than the one the screens style.
  if (name === "katex" && list.filter((key) => key.startsWith("katex@")).length !== 1) throw new Error(`katex: the script holds ${list.join(", ")}`);

  // Minifying takes the license comments away, so the notices go back in front of the script,
  // as comments, and travel inside the program with it.
  const comment = `The licenses of what this script holds.\n\n${notices(list.map((key) => inside.get(key)))}`.replace(/[\u2028\u2029]/g, " ").split("\n").map((line) => `// ${line}`.trimEnd()).join("\n");
  const changed = write(`${name}.js`, `${comment}\n${code}`);
  console.log(`${name}: ${list.length} packages, ${code.length} characters of script, ${comment.length} of notices, in ${(performance.now() - started).toFixed(0)} ms${changed ? "" : " (unchanged)"}`);
}
if (refused.length) throw new Error(`These packages are inside a script and their license is not one that deny.toml allows:\n${refused.join("\n")}`);

/**
 * The notices of some packages. Packages that carry the same text, as the parts of Mermaid
 * do, are named together above one copy of it.
 */
function notices(list) {
  const groups = new Map();
  for (const { name, version, license, folder } of list) {
    const text = licenseText(folder) || "The package carries no license file.";
    const key = `${license}\n${text}`;
    const group = groups.get(key) ?? groups.set(key, { license, text, names: [] }).get(key);
    group.names.push(`${name} ${version}`);
  }
  const line = "=".repeat(78);
  return [...groups.values()].map(({ license, text, names }) => `${line}\n${names.join("\n")}\nLicense: ${license}\n${line}\n${text}`).join("\n\n");
}

// The names that highlight.js colors, so that the server answers for an unknown name, which
// is most of what people write after the three backticks, without loading the library.
const { default: highlighter } = await import(import.meta.resolve("highlight.js/lib/common"));
const names = new Set();
for (const name of highlighter.listLanguages()) {
  names.add(name.toLowerCase());
  for (const other of highlighter.getLanguage(name).aliases ?? []) names.add(other.toLowerCase());
}
write("languages.txt", `${[...names].sort().join("\n")}\n`);
write("versions.json", `${JSON.stringify(versions, null, 1)}\n`);
const all = [...packages.keys()].sort();
write("NOTICES.txt", `lonely-wiki runs these JavaScript packages inside its server, to color code, draw formulas and check Mermaid diagrams.\nEach is under the license shown with it.\n\n${notices(all.map((key) => packages.get(key)))}\n`);
console.log(`notices: ${all.length} packages; languages: ${names.size} names`);
