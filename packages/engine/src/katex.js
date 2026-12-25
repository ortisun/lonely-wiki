// A formula, as apps/server/src/markdown.ts has it drawn: by the renderers of
// @vscode/markdown-it-katex, with the options of the server. The plugin is given something
// that only keeps the renderers, since the Rust server finds the formulas in the text itself.
import katex from "katex";
import plugin from "@vscode/markdown-it-katex";

// \message, \errmessage and \show write to the console, and the interpreter has none. What a
// formula says there is dropped.
globalThis.console ??= { log() {}, error() {}, warn() {} };

const OPTIONS = { throwOnError: false, trust: false, strict: "ignore", maxExpand: 500, maxSize: 20 };

const rules = {};
const ruler = { after() {}, before() {}, push() {} };
(plugin.default ?? plugin)({ inline: { ruler }, block: { ruler }, core: { ruler }, renderer: { rules } }, OPTIONS);

// The plugin catches whatever KaTeX throws and writes it as a wrong formula. When what was
// thrown is the memory limit of the interpreter, the server must know, so that the answer is
// not kept as the drawing of this formula.
let stopped = false;
const draw = katex.renderToString;
katex.renderToString = function renderToString(...parts) {
  try {
    return draw.apply(this, parts);
  } catch (error) {
    if (error === null || (error instanceof Error && error.name === "InternalError" && error.message === "out of memory")) stopped = true;
    throw error;
  }
};

globalThis.formula = function formula(tex, block) {
  stopped = false;
  const html = (block ? rules.math_block : rules.math_inline)([{ content: tex }], 0);
  if (stopped) throw null;
  // KaTeX quotes the formula in the message of an error, cut at a number of UTF-16 units,
  // which may leave half of a character. Node writes U+FFFD for the half when it sends the
  // page, and so does this.
  return html.toWellFormed();
};
