// A diagram written in the text of a page: a block of code named by its kind, which holds the
// diagram in its own format, as text. One function reads the blocks of a page and one writes a
// block, and the browser and the server both use them, so the two agree on where a diagram is.
//
// The rule is smaller than the one of Markdown, on purpose: a block is a diagram when its
// fence starts at the first column of a line, outside any other block of code. A block inside
// a list or a quotation, or one with spaces before its fence, is code. This is what lets a
// few lines find the same blocks that the parser of a page finds.
import type { Kind } from "./kinds.ts";
import { FRONT_MATTER } from "./review.ts";

/** The kinds that a page can carry in its text. The name of the block is the name of the kind. */
export const BLOCK_KINDS: readonly Kind[] = ["mermaid", "excalidraw", "drawio", "bpmn", "lonely-chart"];

export interface DiagramBlock {
  kind: Kind;
  /** The diagram, in the format of its kind: what is between the two fences. */
  content: string;
  /** Where the block starts in the text of the page: the first character of its opening fence. */
  start: number;
  /** Where it ends: after its closing fence, before the end of that line. */
  end: number;
  /** The line of the opening fence, the first line of the page being 0. */
  line: number;
}

const OPENS = /^( {0,3})(`{3,}|~{3,})([\s\S]*)$/;
const NAMED = new RegExp(`^(${BLOCK_KINDS.join("|")})(?:\\s|$)`, "i");

/** The kind that the words after a fence name, or null: `excalidraw`, in any case, alone or before other words. */
export function blockKind(info: string): Kind | null {
  const named = NAMED.exec(info.trim())?.[1]?.toLowerCase();
  return BLOCK_KINDS.find((kind) => kind === named) ?? null;
}

/** The diagrams written in the text of a page, in their order. The properties at the top hold none. */
export function diagramBlocks(text: string): DiagramBlock[] {
  const found: DiagramBlock[] = [];
  let at = FRONT_MATTER.exec(text)?.[0].length ?? 0;
  let line = 0;
  for (let index = 0; index < at; index++) {
    const code = text.charCodeAt(index);
    // A line ends with `\n`, with `\r\n` or with `\r` alone, as the parser of a page reads it.
    if (code === 10 || (code === 13 && text.charCodeAt(index + 1) !== 10)) line++;
  }
  // The block of code that is open: its mark, how long its fence is, and the diagram that it is.
  let open: { mark: string; length: number; block: { kind: Kind; start: number; line: number; from: number } | null } | null = null;
  while (at < text.length) {
    let end = at;
    while (end < text.length && text.charCodeAt(end) !== 10 && text.charCodeAt(end) !== 13) end++;
    const next = end + (text.charCodeAt(end) === 13 && text.charCodeAt(end + 1) === 10 ? 2 : 1);
    const written = text.slice(at, end);
    if (!open) {
      const fence = OPENS.exec(written);
      const [indent, marks, info] = [fence?.[1] ?? "", fence?.[2] ?? "", fence?.[3] ?? ""];
      // The words after a fence of backticks hold no backtick: such a line is a span of code.
      if (fence && !(marks[0] === "`" && info.includes("`"))) {
        const kind = indent ? null : blockKind(info);
        open = { mark: marks[0] ?? "`", length: marks.length, block: kind ? { kind, start: at, line, from: Math.min(next, text.length) } : null };
      }
    } else if (closes(written, open.mark, open.length)) {
      if (open.block) found.push({ kind: open.block.kind, content: text.slice(open.block.from, at), start: open.block.start, end, line: open.block.line });
      open = null;
    }
    at = next;
    line++;
  }
  // A block that nothing closes goes to the end of the page.
  if (open?.block) found.push({ kind: open.block.kind, content: text.slice(open.block.from), start: open.block.start, end: text.length, line: open.block.line });
  return found;
}

/** Whether a line closes a block: at most three spaces, the same mark at least as many times, and nothing after it. */
function closes(line: string, mark: string, length: number): boolean {
  let at = 0;
  while (at < 3 && line[at] === " ") at++;
  const from = at;
  while (line[at] === mark) at++;
  if (at - from < length) return false;
  while (line[at] === " " || line[at] === "\t") at++;
  return at === line.length;
}

/**
 * A diagram as a block of the text of a page, without the line break after it. The fence is
 * as long as it must be: longer than any run of backticks that starts a line of the diagram,
 * so that no line of the diagram closes the block.
 */
export function diagramBlock(kind: Kind, content: string): string {
  let longest = 2;
  let run = 0;
  // Whether only spaces and tabs came before on the line, and then only backticks.
  let leading = true;
  for (const mark of content) {
    if (mark === "\n" || mark === "\r") [run, leading] = [0, true];
    else if (mark === "`" && leading) longest = Math.max(longest, ++run);
    else if (!((mark === " " || mark === "\t") && run === 0)) leading = false;
  }
  const fence = "`".repeat(longest + 1);
  return `${fence}${kind}\n${content}${content === "" || content.endsWith("\n") ? "" : "\n"}${fence}`;
}
