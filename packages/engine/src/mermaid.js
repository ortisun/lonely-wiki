// The check of a diagram, as apps/server/src/mermaid.ts makes it: nothing when Mermaid reads
// the text, or the code and the message of what stops it.
import mermaid from "mermaid";

globalThis.problem = async function problem(text) {
  try {
    await mermaid.parse(text);
    return null;
  } catch (error) {
    // The memory limit of the interpreter is not a problem of the diagram: the server says so.
    if (error === null || (error instanceof Error && error.name === "InternalError" && error.message === "out of memory")) throw null;
    return { code: typeof error?.code === "string" ? error.code : null, message: (error instanceof Error ? error.message : String(error)).toWellFormed() };
  }
};
