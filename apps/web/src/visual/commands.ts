// What the toolbar of a page writes. Each command reads the state of the editor and answers
// the change to make, on the stretch it concerns and nowhere else: the text may be shared
// with other people, so nothing here reads or replaces the whole of it. A command that has
// nothing to do answers null.
import { ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import { type ChangeSpec, EditorSelection, type EditorState, type Line, type SelectionRange, type TransactionSpec } from "@codemirror/state";
import type { SyntaxNode } from "@lezer/common";

import { frontMatterEnd, lineParts, outsideLinkText, wikiLinkAt, wikiLinkText } from "./marks.ts";

export type Inline = "bold" | "italic" | "strike" | "code";
export type Block = "bullets" | "numbers" | "tasks" | "quote";
export type Level = 0 | 1 | 2 | 3;

/** What the words at the caret are, for the buttons that show it. */
export interface Formats {
  bold: boolean;
  italic: boolean;
  strike: boolean;
  code: boolean;
  link: boolean;
  /** 0 for a line that is not a heading. */
  heading: number;
  bullets: boolean;
  numbers: boolean;
  tasks: boolean;
  quote: boolean;
  /** Inside a block of code, a formula or the properties at the top, where no format applies. */
  plain: boolean;
}

const INLINE: Readonly<Record<Inline, { node: string; mark: string }>> = {
  bold: { node: "StrongEmphasis", mark: "**" },
  italic: { node: "Emphasis", mark: "_" },
  strike: { node: "Strikethrough", mark: "~~" },
  code: { node: "InlineCode", mark: "`" },
};

/** Where Markdown is not read, so a mark written there would stay a mark. */
const PLAIN = ["FencedCode", "CodeBlock", "FormulaBlock", "Formula"];

const treeTo = (state: EditorState, upto: number) => ensureSyntaxTree(state, Math.min(state.doc.length, upto + 2000), 50) ?? syntaxTree(state);

/** The nearest node of one of these names that holds the whole stretch, seen from either side of its start. */
function around(state: EditorState, from: number, to: number, names: readonly string[]): SyntaxNode | null {
  const tree = treeTo(state, to);
  for (const side of [1, -1] as const) {
    for (let node: SyntaxNode | null = tree.resolveInner(from, side); node; node = node.parent) {
      if (names.includes(node.name) && node.from <= from && node.to >= to) return node;
    }
  }
  return null;
}

function plainAt(state: EditorState, pos: number): boolean {
  const properties = frontMatterEnd(state.doc);
  return (properties > 0 && pos <= properties) || around(state, pos, pos, PLAIN) !== null;
}

const plainIn = (state: EditorState, range: { from: number; to: number }): boolean => plainAt(state, range.from) || plainAt(state, range.to);

const isSpace = (char: string): boolean => /\s/.test(char);
const isWord = (char: string): boolean => /[\p{L}\p{N}]/u.test(char);

/** The lines that a stretch touches, in order. */
function linesOf(state: EditorState, range: { from: number; to: number }): Line[] {
  const lines: Line[] = [];
  const last = state.doc.lineAt(range.to).number;
  for (let number = state.doc.lineAt(range.from).number; number <= last; number++) lines.push(state.doc.line(number));
  return lines;
}

/** How long the mark of a line's block is, with what stands before it. */
const prefixOf = (text: string): number => {
  const parts = lineParts(text);
  return parts.indent.length + parts.quote.length + parts.inner.length + parts.mark.length;
};

/** The words of each line of a selection: after the mark of the block, and without the spaces at the ends. */
function segments(state: EditorState, from: number, to: number): { from: number; to: number }[] {
  const found: { from: number; to: number }[] = [];
  for (const line of linesOf(state, { from, to })) {
    let start = Math.max(from, line.from + prefixOf(line.text));
    let end = Math.min(to, line.to);
    while (start < end && isSpace(line.text[start - line.from] ?? "")) start++;
    while (end > start && isSpace(line.text[end - 1 - line.from] ?? "")) end--;
    if (start < end) found.push({ from: start, to: end });
  }
  return found;
}

/** The two marks of a format, which are its first and its last child. */
function marksOf(node: SyntaxNode): ChangeSpec[] {
  const [first, last] = [node.firstChild, node.lastChild];
  if (!first || !last || first.from === last.from || !first.name.endsWith("Mark") || !last.name.endsWith("Mark")) return [];
  return [{ from: first.from, to: first.to }, { from: last.from, to: last.to }];
}

interface Made { changes: ChangeSpec[]; range: SelectionRange }

function inline(state: EditorState, range: SelectionRange, kind: Inline): Made | null {
  const { node: name, mark } = INLINE[kind];
  const { from, to } = range;
  if (plainIn(state, range)) return null;
  // The marks alone, with the caret between them: applied again, they go.
  if (range.empty) {
    const pairs = kind === "italic" ? ["_", "*"] : [mark];
    for (const pair of pairs) {
      const size = pair.length;
      const alone = pair !== "*" || (state.sliceDoc(from - 2, from - 1) !== "*" && state.sliceDoc(from + 1, from + 2) !== "*");
      if (alone && state.sliceDoc(from - size, from) === pair && state.sliceDoc(from, from + size) === pair) {
        return { changes: [{ from: from - size, to: from + size }], range: EditorSelection.cursor(from - size) };
      }
    }
  }
  const mapped = (changes: ChangeSpec[]): Made => ({ changes, range: range.map(state.changes(changes)) });
  const holder = around(state, from, to, [name]);
  if (holder) {
    const marks = marksOf(holder);
    const [first, last] = [holder.firstChild, holder.lastChild];
    // Who asks for bold, writes, and asks again has finished the bold words: the caret leaves them, and they stay.
    if (range.empty && marks.length && first && last && from === last.from && from > first.to) return { changes: [], range: EditorSelection.cursor(holder.to) };
    return marks.length ? mapped(marks) : null;
  }
  if (range.empty) {
    const word = state.wordAt(from);
    if (!word || word.empty) return { changes: [{ from, insert: mark + mark }], range: EditorSelection.cursor(from + mark.length) };
    const changes = state.changes([{ from: word.from, insert: mark }, { from: word.to, insert: mark }]);
    return { changes: [{ from: word.from, insert: mark }, { from: word.to, insert: mark }], range: EditorSelection.cursor(changes.mapPos(from, from === word.from ? 1 : -1)) };
  }
  const parts = segments(state, from, to);
  if (!parts.length) return null;
  const holders = parts.map((part) => around(state, part.from, part.to, [name]));
  if (holders.every((one) => one !== null)) return mapped(holders.flatMap((one) => (one ? marksOf(one) : [])));
  // An underscore between two letters says nothing in Markdown, so italic inside a word takes an asterisk.
  const markOf = (part: { from: number; to: number }): string =>
    (kind === "italic" && (isWord(state.sliceDoc(part.from - 1, part.from)) || isWord(state.sliceDoc(part.to, part.to + 1))) ? "*" : mark);
  const specs = parts.flatMap((part, index) => (holders[index] ? [] : [{ from: part.from, insert: markOf(part) }, { from: part.to, insert: markOf(part) }]));
  const changes = state.changes(specs);
  const [first, last] = [parts[0] as { from: number }, parts[parts.length - 1] as { to: number }];
  const [start, end] = [changes.mapPos(first.from, 1), changes.mapPos(last.to, -1)];
  return { changes: specs, range: range.anchor <= range.head ? EditorSelection.range(start, end) : EditorSelection.range(end, start) };
}

/** Bold, italic, struck or code on the selection, on the word at the caret, or as two marks around the caret. Again, it goes. */
export function toggleInline(state: EditorState, kind: Inline): TransactionSpec | null {
  let did = false;
  const spec = state.changeByRange((range) => {
    const made = inline(state, range, kind);
    if (!made) return { range };
    did = true;
    return made;
  });
  return did ? { ...spec, scrollIntoView: true, userEvent: "input.format" } : null;
}

const FENCE = /^[ \t]*(?:`{3,}|~{3,})[ \t]*$/;

/** Code: words of a line between backticks, whole lines or an empty line as a block. Inside a block, the block goes. */
export function toggleCode(state: EditorState): TransactionSpec | null {
  const { main } = state.selection;
  const { doc } = state;
  const block = around(state, main.from, main.to, ["FencedCode"]);
  if (block) {
    const [first, last] = [doc.lineAt(block.from), doc.lineAt(block.to)];
    if (state.sliceDoc(first.from, block.from).trim()) return null;
    const specs: ChangeSpec[] = [{ from: first.from, to: Math.min(first.to + 1, doc.length) }];
    if (last.number > first.number && FENCE.test(last.text)) specs.push({ from: last.from - 1, to: last.to });
    return { changes: specs, selection: main.map(state.changes(specs)), scrollIntoView: true, userEvent: "delete.format" };
  }
  if (plainIn(state, main)) return null;
  const [first, last] = [doc.lineAt(main.from), doc.lineAt(main.to)];
  if (main.empty && !first.text.trim()) {
    return { changes: { from: first.from, to: first.to, insert: "```\n\n```" }, selection: { anchor: first.from + 4 }, scrollIntoView: true, userEvent: "input.format" };
  }
  if (first.number !== last.number) {
    const specs = [{ from: first.from, insert: "```\n" }, { from: last.to, insert: "\n```" }];
    const changes = state.changes(specs);
    const [start, end] = [changes.mapPos(main.from, 1), changes.mapPos(main.to, -1)];
    return {
      changes: specs, selection: main.anchor <= main.head ? EditorSelection.range(start, end) : EditorSelection.range(end, start),
      scrollIntoView: true, userEvent: "input.format",
    };
  }
  return toggleInline(state, "code");
}

/** The lines that a command of blocks changes: every line of the selection that has text, or the one line of the caret. */
function blockLines(state: EditorState): Line[] {
  const all = linesOf(state, state.selection.main);
  return all.length > 1 ? all.filter((line) => line.text.trim()) : all;
}

const changed = (state: EditorState, specs: ChangeSpec[]): TransactionSpec | null =>
  (specs.length ? { changes: specs, selection: state.selection.main.map(state.changes(specs), 1), scrollIntoView: true, userEvent: "input.format" } : null);

/** Make the lines of the selection headings of a level, or text again with 0. A heading takes the place of the mark of a list. */
export function setHeading(state: EditorState, level: Level): TransactionSpec | null {
  if (plainIn(state, state.selection.main)) return null;
  const specs: ChangeSpec[] = [];
  for (const line of blockLines(state)) {
    const parts = lineParts(line.text);
    if (level === 0 ? parts.kind !== "heading" : parts.kind === "heading" && parts.level === level) continue;
    // A heading does not stand indented, except inside the quotation that holds it.
    const kept = parts.quote ? parts.indent.length + parts.quote.length : 0;
    specs.push({ from: line.from + kept, to: line.from + prefixOf(line.text), insert: level ? `${"#".repeat(level)} ` : "" });
  }
  return changed(state, specs);
}

function toggleQuote(state: EditorState): TransactionSpec | null {
  const all = linesOf(state, state.selection.main);
  const written = all.filter((line) => line.text.trim());
  const specs: ChangeSpec[] = [];
  if (written.length && written.every((line) => lineParts(line.text).quote)) {
    for (const line of all) {
      const mark = /^([ \t]*)>[ \t]?/.exec(line.text);
      if (mark) specs.push({ from: line.from + (mark[1] ?? "").length, to: line.from + mark[0].length });
    }
  } else {
    // An empty line between two quoted ones is quoted too, or the quotation would be two.
    for (const line of all) specs.push({ from: line.from, insert: line.text.trim() || all.length === 1 ? "> " : ">" });
  }
  return changed(state, specs);
}

/** A bullet list, a numbered list, a list of tasks or a quotation on the lines of the selection. Again, it goes. */
export function toggleBlock(state: EditorState, kind: Block): TransactionSpec | null {
  if (plainIn(state, state.selection.main)) return null;
  if (kind === "quote") return toggleQuote(state);
  const lines = blockLines(state);
  const parts = lines.map((line) => lineParts(line.text));
  const on = parts.every((one) => one.kind === kind);
  const specs: ChangeSpec[] = [];
  // A numbered list goes on from the item right above it.
  const [first, start] = [lines[0], parts[0]];
  const above = first && first.number > 1 ? lineParts(state.doc.line(first.number - 1).text) : null;
  let number = above && start && above.kind === "numbers" && above.indent + above.quote + above.inner === start.indent + start.quote + start.inner ? (above.number ?? 0) + 1 : 1;
  lines.forEach((line, index) => {
    const one = parts[index] as ReturnType<typeof lineParts>;
    const before = one.indent.length + one.quote.length + one.inner.length;
    if (on) {
      const kept = one.quote ? one.indent.length + one.quote.length : 0;
      specs.push({ from: line.from + kept, to: line.from + before + one.mark.length });
    } else if (one.kind === kind) {
      if (kind === "numbers") number = (one.number ?? number) + 1;
    } else {
      const mark = kind === "bullets" ? "- " : kind === "tasks" ? "- [ ] " : `${number++}. `;
      specs.push({ from: line.from + before, to: line.from + before + one.mark.length, insert: mark });
    }
  });
  return changed(state, specs);
}

const TASK = /^([ \t]*(?:>[ \t]?)*[ \t]*(?:[-*+]|\d{1,9}[.)])[ \t]+\[)([ xX])\]/;

/** Check or clear the task of each line of the selection. */
export function toggleTask(state: EditorState): TransactionSpec | null {
  const specs: ChangeSpec[] = [];
  for (const line of linesOf(state, state.selection.main)) {
    const box = TASK.exec(line.text);
    const at = line.from + (box?.[1] ?? "").length;
    if (box && !plainAt(state, at)) specs.push({ from: at, to: at + 1, insert: box[2] === " " ? "x" : " " });
  }
  return specs.length ? { changes: specs, userEvent: "input.format" } : null;
}

/** Check or clear the task whose box `[ ]` starts at `pos`, wherever the caret is. */
export function toggleTaskAt(state: EditorState, pos: number): TransactionSpec | null {
  const box = /^\[([ xX])\]$/.exec(state.sliceDoc(pos, pos + 3));
  return box ? { changes: { from: pos + 1, to: pos + 2, insert: box[1] === " " ? "x" : " " }, userEvent: "input.format" } : null;
}

/**
 * Where a block goes: on lines of its own, with an empty line before and after it, after the
 * properties when the caret is in them. `start` is where the block begins in the new text and
 * `after` the start of the line that follows it.
 */
function place(state: EditorState, block: string): { change: ChangeSpec; start: number; after: number } {
  const { doc } = state;
  let at = state.selection.main.to;
  const properties = frontMatterEnd(doc);
  if (properties && at <= properties) at = Math.min(doc.length, properties + 1);
  const line = doc.lineAt(at);
  const empty = !line.text.trim();
  const above = line.number > 1 ? doc.line(line.number - 1).text.trim() : "";
  const below = line.number < doc.lines ? doc.line(line.number + 1) : null;
  const lead = empty ? (above ? "\n" : "") : "\n\n";
  // The line after stays empty, or the block would run into the text below it.
  const tail = below && !below.text.trim() ? "" : "\n";
  const from = empty ? line.from : line.to;
  const insert = lead + block + tail;
  return { change: { from, to: line.to, insert }, start: from + lead.length, after: from + insert.length + (tail ? 0 : 1) };
}

/** A horizontal rule on a line of its own, with the caret on the line after it. */
export function insertRule(state: EditorState): TransactionSpec {
  const { change, after } = place(state, "---");
  return { changes: change, selection: { anchor: after }, scrollIntoView: true, userEvent: "input.format" };
}

/** A table of two columns with a header row and two rows, with the words of its first column selected. */
export function insertTable(state: EditorState, columns: readonly [string, string]): TransactionSpec {
  const { change, start } = place(state, `| ${columns[0]} | ${columns[1]} |\n| --- | --- |\n|  |  |\n|  |  |`);
  return { changes: change, selection: { anchor: start + 2, head: start + 2 + columns[0].length }, scrollIntoView: true, userEvent: "input.format" };
}

/** A link in the text: its words, and the document of the wiki or the outside address that it leads to. */
export interface LinkFound { from: number; to: number; words: string; target?: string; address?: string }

/** The link that holds the caret or the selection. An embed and a note at the foot are not links. */
export function linkAt(state: EditorState): LinkFound | null {
  const { from, to } = state.selection.main;
  const node = around(state, from, to, ["WikiLink", "Link"]);
  if (!node) return null;
  if (node.name === "WikiLink") {
    const found = wikiLinkAt(state.sliceDoc(node.from, node.to), 0);
    return found && { from: node.from, to: node.to, words: found.label, target: found.target + (found.heading ? `#${found.heading}` : "") };
  }
  const [open, close] = node.getChildren("LinkMark");
  const address = node.getChild("URL");
  if (!open || !close || !address) return null;
  return { from: node.from, to: node.to, words: state.sliceDoc(open.to, close.from).replace(/\\([[\]])/g, "$1"), address: state.sliceDoc(address.from, address.to) };
}

/** Write a link over the link at the caret, or over the selection. The caret goes after it. */
export function writeLink(state: EditorState, link: { words: string } & ({ target: string } | { address: string })): TransactionSpec {
  const { from, to } = linkAt(state) ?? state.selection.main;
  const insert = "target" in link ? wikiLinkText(link.target, link.words) : outsideLinkText(link.words, link.address);
  return { changes: { from, to, insert }, selection: { anchor: from + insert.length }, scrollIntoView: true, userEvent: "input.format" };
}

/** Take the link at the caret away and leave its words. */
export function removeLink(state: EditorState): TransactionSpec | null {
  const link = linkAt(state);
  if (!link) return null;
  return { changes: { from: link.from, to: link.to, insert: link.words }, selection: { anchor: link.from + link.words.length }, scrollIntoView: true, userEvent: "delete.format" };
}

/** What the words at the caret are, and what kind of block its line is. */
export function formatsAt(state: EditorState): Formats {
  const { from, to } = state.selection.main;
  const inside = (...names: string[]): boolean => around(state, from, to, names) !== null;
  const none = { bold: false, italic: false, strike: false, code: false, link: false, heading: 0, bullets: false, numbers: false, tasks: false, quote: false };
  if (plainIn(state, { from, to })) return { ...none, code: inside("FencedCode", "CodeBlock"), plain: true };
  const parts = lineParts(state.doc.lineAt(from).text);
  return {
    bold: inside("StrongEmphasis"), italic: inside("Emphasis"), strike: inside("Strikethrough"), code: inside("InlineCode"), link: linkAt(state) !== null,
    heading: parts.kind === "heading" ? (parts.level ?? 0) : 0, bullets: parts.kind === "bullets", numbers: parts.kind === "numbers", tasks: parts.kind === "tasks",
    quote: parts.quote !== "", plain: false,
  };
}
