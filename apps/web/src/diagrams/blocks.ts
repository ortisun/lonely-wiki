// A diagram written in the text of a page, in a block named by its kind, as the screens handle
// it. The rule that finds and writes a block is the one of `@lonely-wiki/core/blocks`, which
// the server uses too. Nothing here touches the screen: the tests read every answer.
import { type DiagramBlock, diagramBlock, diagramBlocks } from "@lonely-wiki/core/blocks";
import type { Kind } from "@lonely-wiki/core/kinds";

/** A block as someone started to edit it: its kind, its text, and which diagram of the page it was. */
export interface BlockRead { kind: Kind; content: string; index: number }

/** The text of the page with the diagram of one block replaced by another of the same kind. */
export const replaceBlock = (text: string, block: DiagramBlock, content: string): string =>
  text.slice(0, block.start) + diagramBlock(block.kind, content) + text.slice(block.end);

/**
 * What leaves the text when a block is removed: the block, and one of the empty lines that
 * stood around it. It is the exact place of the block and not the difference of two texts, so
 * that whoever writes the page with others sees this block go, and not a part of the next one
 * that happens to begin with the same words.
 */
export function removalOf(text: string, block: DiagramBlock): { from: number; to: number } {
  const line = (at: number): number => (text.startsWith("\r\n", at) ? 2 : text.startsWith("\n", at) ? 1 : 0);
  let from = block.start;
  let to = block.end + line(block.end);
  const before = text.slice(0, from);
  // An empty line on each side would leave two of them, and one at the end of the page leaves none.
  if (before === "" || /(^|\n)\r?\n$/.test(before)) to += line(to);
  if (to >= text.length) {
    const last = /(\r?\n)(\r?\n)$/.exec(before);
    if (last) from -= (last[2] as string).length;
  }
  return { from, to };
}

/** The text of the page without a block, and without one of the empty lines that stood around it. */
export function withoutBlock(text: string, block: DiagramBlock): string {
  const { from, to } = removalOf(text, block);
  return text.slice(0, from) + text.slice(to);
}

/**
 * The block that someone started to edit, in the text as it is now: the diagram of the same
 * number when it is still the same drawing, or the only block with that drawing when the page
 * changed around it. Null when the drawing changed or went away, or when nobody can say which
 * of two equal blocks it was.
 */
export function blockAgain(text: string, was: BlockRead): DiagramBlock | null {
  const blocks = diagramBlocks(text);
  const same = (block: DiagramBlock | undefined): block is DiagramBlock => block?.kind === was.kind && block.content === was.content;
  const there = blocks[was.index];
  if (same(there)) return there;
  const equal = blocks.filter(same);
  return equal.length === 1 ? equal[0] as DiagramBlock : null;
}

/**
 * Which block of the page each Mermaid diagram of the drawn page is. The server draws a
 * Mermaid diagram as it always did, without a number, and it also draws one that the rule of
 * the blocks does not find, such as a diagram inside a list. When the page draws exactly the
 * blocks of the rule, each place is the block of the same number. Otherwise a place is a block
 * only when its text is the text of one block and of one place, and the others get no number.
 */
export function mermaidPlaces(sources: readonly string[], blocks: readonly DiagramBlock[]): (number | null)[] {
  const mermaid = blocks.map((block, index) => ({ block, index })).filter(({ block }) => block.kind === "mermaid");
  if (mermaid.length === sources.length && mermaid.every(({ block }, at) => block.content === sources[at])) return mermaid.map(({ index }) => index);
  return sources.map((source) => {
    const found = mermaid.filter(({ block }) => block.content === source);
    return found.length === 1 && sources.filter((one) => one === source).length === 1 ? (found[0] as { index: number }).index : null;
  });
}

/** How many lines and how many bytes a diagram has. */
export function sizeOf(content: string): { lines: number; bytes: number } {
  const lines = content === "" ? 0 : content.split("\n").length - (content.endsWith("\n") ? 1 : 0);
  return { lines, bytes: new TextEncoder().encode(content).length };
}

/** The most lines and characters of a diagram that the Markdown of a page shows open. */
export const FOLD = { lines: 20, characters: 2000 } as const;

/** Whether the Markdown of a page shows a diagram folded until someone opens it. */
export const isLong = (content: string): boolean => sizeOf(content).lines > FOLD.lines || content.length > FOLD.characters;

/**
 * The most bytes of a diagram that is drawn in a page. The people who write a page together
 * send each change in one message, of two mebibytes at most, and a drawing is put in the
 * text as one change. Past this size it is a document of its own, which takes eight.
 */
export const MOST_BYTES = 1024 * 1024;

/** Whether a diagram is too large to be written in the text of a page. */
export const isTooLarge = (content: string): boolean => sizeOf(content).bytes > MOST_BYTES;

/** A diagram that two versions of a page do not both have: changed, new (`before` null) or removed (`after` null). */
export interface ChangedDiagram { kind: Kind; before: string | null; after: string | null }

/**
 * The diagrams that changed between two versions of a page, in the order of the page. A
 * diagram that only moved did not change. Of the diagrams of one kind that one version alone
 * has, the first of before is paired with the first of after, and so on.
 */
export function changedDiagrams(before: string, after: string): ChangedDiagram[] {
  const [was, now] = [diagramBlocks(before), diagramBlocks(after)];
  const key = (block: DiagramBlock): string => `${block.kind}\n${block.content}`;
  const count = (blocks: readonly DiagramBlock[]) => {
    const counted = new Map<string, number>();
    for (const block of blocks) counted.set(key(block), (counted.get(key(block)) ?? 0) + 1);
    return counted;
  };
  // What one version has more times than the other is only its own.
  const only = (blocks: readonly DiagramBlock[], other: Map<string, number>): DiagramBlock[] => blocks.filter((block) => {
    const left = other.get(key(block)) ?? 0;
    if (left > 0) other.set(key(block), left - 1);
    return left === 0;
  });
  const gone = only(was, count(now));
  const changed: ChangedDiagram[] = [];
  for (const block of only(now, count(was))) {
    const pair = gone.findIndex((one) => one.kind === block.kind);
    changed.push({ kind: block.kind, before: pair < 0 ? null : (gone.splice(pair, 1)[0] as DiagramBlock).content, after: block.content });
  }
  // What was removed is told where the first changed diagram after it stands, or at the end.
  for (const block of gone) {
    const next = was.slice(was.indexOf(block) + 1).map((one) => changed.findIndex((entry) => entry.before === one.content && entry.kind === one.kind)).find((at) => at >= 0);
    changed.splice(next ?? changed.length, 0, { kind: block.kind, before: block.content, after: null });
  }
  return changed;
}

/** The kinds whose diagram is a structure in JSON or XML, which nobody reads line by line. */
const isDrawing = (kind: Kind): boolean => kind !== "mermaid" && kind !== "lonely-chart";

const MARK = "\u0001";

/**
 * Two versions of a page for a comparison of their lines: each drawing in JSON or XML becomes
 * one line, the same in both versions when the drawing is the same and another when it changed.
 * A Mermaid diagram and a story are text and stay. `drawing` reads such a line: the kind and
 * how many lines the drawing has, or null for a line of the page.
 */
export function withoutDrawings(before: string, after: string): { before: string; after: string; drawing: (line: string) => { kind: Kind; lines: number } | null } {
  // Each drawing gets a number, the same for the same drawing wherever it is.
  const numbers = new Map<string, number>();
  const one = (text: string): string => {
    let [out, at] = ["", 0];
    for (const block of diagramBlocks(text)) {
      if (!isDrawing(block.kind)) continue;
      const number = numbers.get(block.content) ?? numbers.size;
      numbers.set(block.content, number);
      out += `${text.slice(at, block.start)}${MARK}${block.kind}${MARK}${sizeOf(block.content).lines}${MARK}${number}`;
      at = block.end;
    }
    return out + text.slice(at);
  };
  return {
    before: one(before), after: one(after),
    drawing: (line) => {
      const [start, kind, lines] = line.split(MARK);
      return start === "" && kind && lines ? { kind: kind as Kind, lines: Number(lines) } : null;
    },
  };
}
