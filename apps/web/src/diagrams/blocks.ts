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
