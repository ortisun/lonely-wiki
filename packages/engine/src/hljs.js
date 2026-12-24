// The colors of a block of code, as apps/server/src/markdown.ts asks highlight.js for them:
// the languages of highlight.js/lib/common, and nothing for a language it does not know.
import highlighter from "highlight.js/lib/common";

globalThis.color = function color(code, language) {
  if (!highlighter.getLanguage(language)) return "";
  const result = highlighter.highlight(code, { language, ignoreIllegals: true });
  // highlight.js catches what goes wrong inside it and answers the code without colors. When
  // what went wrong is the memory limit of the interpreter, the server must know, so that
  // the answer is not kept as the colors of this code.
  if (outOfMemory(result.errorRaised)) throw null;
  // A rule of a language may end a color between the two halves of one character. Node
  // writes U+FFFD for each half when it sends the page, and so does this.
  return result.value.toWellFormed();
};

// After a call was stopped in the middle, a language may be left half prepared. Every
// language is made again from its definition, as it was when the script was loaded.
globalThis.restore = function restore() {
  for (const name of highlighter.listLanguages()) {
    const definition = highlighter.getLanguage(name)?.rawDefinition;
    if (definition) highlighter.registerLanguage(name, definition);
  }
};

function outOfMemory(error) {
  return error === null || (error instanceof Error && error.name === "InternalError" && error.message === "out of memory");
}
