// Mermaid reads a diagram here only to say what is wrong with it. The browser draws it.
let library: Promise<typeof import("mermaid")> | undefined;

/**
 * What stops a Mermaid diagram from being drawn, or null. The library is loaded at the first
 * diagram, so a wiki without one never pays for it.
 */
export async function mermaidProblem(text: string): Promise<string | null> {
  const { default: mermaid } = await (library ??= import("mermaid"));
  try {
    await mermaid.parse(text);
    return null;
  } catch (error) {
    if ((error as { code?: string }).code === "UNSUPPORTED_DIAGRAM") {
      return "Mermaid does not know this diagram. The first line names the kind of diagram, such as `flowchart LR`, `sequenceDiagram` or `stateDiagram-v2`.";
    }
    return error instanceof Error ? error.message : String(error);
  }
}
