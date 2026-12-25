// What the visual mode draws over the text of a page, for a given caret: what it hides, what
// it draws in the place of some characters, and how it dresses a line or some words. Nothing
// here touches the text or the screen. `live.ts` turns these pieces into decorations of the
// editor, and the tests read them as they are.
//
// One rule decides what is hidden: a mark is shown while the caret or the selection touches
// what it belongs to, and hidden otherwise. So the caret never stands beside a character
// that is not on the screen.
import { ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import type { EditorState } from "@codemirror/state";
import type { SyntaxNode, SyntaxNodeRef } from "@lezer/common";
import type { Kind } from "@lonely-wiki/core/kinds";

import { blocksOf } from "./blocks-field.ts";
import { frontMatterEnd, wikiLinkAt } from "./marks.ts";

/** What an embed shows: the document it found, and the address of its picture when it is an image. */
export interface Figure { kind: Kind; title: string; path: string; src: string | null }

/** Finds the document that an embed names, as the page will. */
export type Figures = (target: string) => Figure | null;

/** Some words of a cell of a table, with how they are drawn. */
export interface Run { text: string; strong?: boolean; em?: boolean; strike?: boolean; code?: boolean; link?: boolean; formula?: boolean }

/** A cell, and where its text starts, counted from the start of the table. */
export interface Cell { at: number; runs: Run[] }

export interface TableModel { head: Cell[]; rows: Cell[][]; align: ("left" | "center" | "right" | null)[] }

/** What is drawn in the place of some characters. */
export type Drawn =
  | { type: "check"; done: boolean }
  | { type: "rule" }
  | { type: "formula"; source: string; display: boolean }
  | { type: "table"; table: TableModel }
  | { type: "figure"; target: string; figure: Figure | null }
  /** A diagram written in the page, in a block named by its kind. */
  | { type: "diagram"; kind: Kind; content: string };

export type Piece =
  /** Characters that are in the text and not on the screen. */
  | { kind: "hide"; from: number; to: number }
  /** Words drawn in a certain way: `strong`, `em`, `strike`, `code`, `link`, and so on. */
  | { kind: "mark"; from: number; to: number; name: string }
  /** A line drawn in a certain way. `depth` is how deep an item of a list is. */
  | { kind: "line"; from: number; to: number; name: string; depth?: number }
  /** Something drawn in the place of the characters. A block takes whole lines. */
  | { kind: "widget"; from: number; to: number; block: boolean; widget: Drawn }
  /** Something drawn after a place, with the characters still there. */
  | { kind: "after"; from: number; to: number; widget: Drawn };

const HEADING = /^ATXHeading([1-6])$/;
const SETEXT = /^SetextHeading([12])$/;
const WORDS: Readonly<Record<string, string>> = { Emphasis: "em", StrongEmphasis: "strong", Strikethrough: "strike", InlineCode: "code" };

/** The words of a cell, each with its format, as the tree of the page has them. */
function runsOf(state: EditorState, node: SyntaxNode, from: number, to: number, style: Omit<Run, "text">, out: Run[]): void {
  let at = from;
  const plain = (upto: number) => {
    if (upto > at) out.push({ ...style, text: state.sliceDoc(at, upto) });
  };
  const inner = (child: SyntaxNode, extra: Omit<Run, "text">) => {
    const [first, last] = [child.firstChild, child.lastChild];
    if (first && last && first.from !== last.from) runsOf(state, child, first.to, last.from, { ...style, ...extra }, out);
    else out.push({ ...style, text: state.sliceDoc(child.from, child.to) });
  };
  for (let child = node.firstChild; child; child = child.nextSibling) {
    if (child.from < from || child.to > to) continue;
    plain(child.from);
    const text = state.sliceDoc(child.from, child.to);
    if (child.name === "StrongEmphasis") inner(child, { strong: true });
    else if (child.name === "Emphasis") inner(child, { em: true });
    else if (child.name === "Strikethrough") inner(child, { strike: true });
    else if (child.name === "InlineCode") out.push({ ...style, code: true, text: text.replace(/^`+ ?| ?`+$/g, "") });
    else if (child.name === "Link" && child.getChild("URL")) {
      const [open, close] = child.getChildren("LinkMark");
      if (open && close) runsOf(state, child, open.to, close.from, { ...style, link: true }, out);
    } else if (child.name === "WikiLink") out.push({ ...style, link: true, text: wikiLinkAt(text, 0)?.label ?? text });
    else if (child.name === "Formula") out.push({ ...style, formula: true, text: text.replace(/^\$+|\$+$/g, "") });
    else if (child.name === "Escape") out.push({ ...style, text: text.slice(1) });
    else if (!child.name.endsWith("Mark")) out.push({ ...style, text });
    at = child.to;
  }
  plain(to);
}

/** A table as its cells, read from the tree: a row may leave a cell empty, and may do without its outer bars. */
function tableOf(state: EditorState, table: SyntaxNode): TableModel {
  const cellsOf = (row: SyntaxNode): Cell[] => {
    const bars = row.getChildren("TableDelimiter");
    const cells = row.getChildren("TableCell");
    const bounds = [row.from, ...bars.flatMap((bar) => [bar.from, bar.to]), row.to];
    const found: Cell[] = [];
    for (let index = 0; index < bounds.length; index += 2) {
      const [from, to] = [bounds[index] as number, bounds[index + 1] as number];
      const cell = cells.find((one) => one.from >= from && one.to <= to);
      // Before the first bar and after the last one there is a cell only when something is written there.
      if (!cell && (index === 0 || index === bounds.length - 2)) continue;
      const runs: Run[] = [];
      if (cell) runsOf(state, cell, cell.from, cell.to, {}, runs);
      found.push({ at: (cell?.from ?? Math.min(from + 1, to)) - table.from, runs });
    }
    return found;
  };
  const head = table.getChild("TableHeader");
  const line = table.getChild("TableDelimiter");
  const align = (line ? state.sliceDoc(line.from, line.to) : "").split("|").map((one) => one.trim()).filter(Boolean)
    .map((one) => (/^:-+:$/.test(one) ? "center" : /^-+:$/.test(one) ? "right" : /^:-+$/.test(one) ? "left" : null));
  return { head: head ? cellsOf(head) : [], rows: table.getChildren("TableRow").map(cellsOf), align };
}

/** The formula of a block, without the two pairs of dollars around it. */
function blockFormula(text: string): string {
  const end = text.lastIndexOf("$$");
  return text.slice(2, end > 1 ? end : undefined).replace(/^[ \t]*>[ \t]?/gm, "").trim();
}

/** Everything the visual mode draws over the text of this state. */
export function pieces(state: EditorState, figures: Figures): Piece[] {
  const { doc } = state;
  const found: Piece[] = [];
  const lines = new Map<number, { names: string[]; depth?: number }>();
  const touches = (from: number, to: number): boolean => state.selection.ranges.some((range) => range.from <= to && range.to >= from);
  const onLine = (pos: number): boolean => {
    const line = doc.lineAt(pos);
    return touches(line.from, line.to);
  };
  const dress = (pos: number, names: readonly string[], depth?: number) => {
    const at = doc.lineAt(pos).from;
    const line = lines.get(at) ?? { names: [] };
    for (const name of names) if (!line.names.includes(name)) line.names.push(name);
    if (depth !== undefined) line.depth = depth;
    lines.set(at, line);
  };
  /** Dress every line of a stretch, the first and the last also as such when `ends` asks. */
  const dressAll = (from: number, to: number, name: string, ends = false) => {
    const [first, last] = [doc.lineAt(from).number, doc.lineAt(to).number];
    for (let number = first; number <= last; number++) {
      dress(doc.line(number).from, [name, ...(ends && number === first ? ["first"] : []), ...(ends && number === last ? ["last"] : [])]);
    }
  };
  const hide = (from: number, to: number) => {
    if (to > from) found.push({ kind: "hide", from, to });
  };
  const mark = (from: number, to: number, name: string) => {
    if (to > from) found.push({ kind: "mark", from, to, name });
  };
  const wholeLines = (node: SyntaxNodeRef): boolean => doc.lineAt(node.from).from === node.from && doc.lineAt(node.to).to === node.to;
  const spaceAfter = (pos: number): number => (state.sliceDoc(pos, pos + 1) === " " ? pos + 1 : pos);

  // The properties at the top are not Markdown: they stay as they are written, as one quiet block.
  const properties = frontMatterEnd(doc);
  if (properties) dressAll(0, properties, "front", true);

  // A block named by a kind of diagram is a diagram of the page, by the rule that the server uses too.
  const diagrams = new Map(blocksOf(state).map((block) => [block.start, block]));

  // Inside what is kept as its source, only the marks of a quotation and the fences of code are still read.
  let source = 0;
  const tree = ensureSyntaxTree(state, doc.length, 25) ?? syntaxTree(state);
  tree.iterate({
    enter(node) {
      const { name, from, to } = node;
      if (name === "Document") return undefined;
      if (properties && from < properties) return false;
      if (name === "QuoteMark") {
        if (!onLine(from)) hide(from, spaceAfter(to));
        return undefined;
      }
      if (from < source) {
        if ((name === "CodeMark" || name === "CodeInfo") && node.node.parent?.name === "FencedCode") mark(from, to, "fence");
        return undefined;
      }
      const heading = HEADING.exec(name);
      if (heading) dress(from, [`h${heading[1]}`]);
      else if (SETEXT.test(name)) {
        const under = node.node.getChild("HeaderMark");
        dressAll(from, under ? Math.max(from, under.from - 1) : to, `h${SETEXT.exec(name)?.[1]}`);
        if (under) mark(under.from, under.to, "quiet");
      } else if (name === "HeaderMark") {
        const parent = node.node.parent;
        if (parent && HEADING.test(parent.name) && !onLine(from)) {
          if (from === parent.from) hide(from, spaceAfter(to));
          else hide(from - (state.sliceDoc(parent.from, from).length - state.sliceDoc(parent.from, from).trimEnd().length), to);
        }
      } else if (name === "Blockquote") dressAll(from, to, "quote");
      else if (name === "ListMark") {
        const item = node.node.parent;
        const line = doc.lineAt(from);
        let depth = 0;
        for (let up: SyntaxNode | null = item; up; up = up.parent) if (up.name === "ListItem") depth++;
        const task = item?.getChild("Task")?.getChild("TaskMarker") ?? null;
        dress(from, [task ? "task" : "item"], depth);
        let start = from;
        while (start > line.from && /[ \t]/.test(line.text[start - 1 - line.from] ?? "")) start--;
        // The white space and the mark before the words of an item are one box, so that the words of every line start at the same place.
        mark(start, Math.min(line.to, spaceAfter(task ? task.to : to)), "prefix");
        mark(from, to, item?.parent?.name === "OrderedList" ? "number" : task ? "nobullet" : "bullet");
      } else if (name === "TaskMarker") {
        if (!touches(from, to)) found.push({ kind: "widget", from, to, block: false, widget: { type: "check", done: /[xX]/.test(state.sliceDoc(from, to)) } });
      } else if (WORDS[name]) mark(from, to, WORDS[name]);
      else if (name === "EmphasisMark" || name === "StrikethroughMark" || name === "CodeMark") {
        const parent = node.node.parent;
        if (parent && WORDS[parent.name] && !touches(parent.from, parent.to)) hide(from, to);
      } else if (name === "Link") {
        const [open, close] = node.node.getChildren("LinkMark");
        if (open && close && node.node.getChild("URL")) {
          mark(open.to, close.from, "link");
          if (!touches(from, to)) {
            hide(from, open.to);
            hide(close.from, to);
          }
        }
      } else if (name === "Image") return false;
      else if (name === "WikiLink" || name === "Embed") {
        const link = wikiLinkAt(state.sliceDoc(from, to), 0);
        if (!link) return false;
        if (name === "Embed") {
          if (!touches(from, to)) hide(from, to);
          found.push({ kind: "after", from: to, to, widget: { type: "figure", target: link.target, figure: figures(link.target) } });
        } else {
          mark(from + link.words.from, from + link.words.to, "link");
          if (!touches(from, to)) {
            hide(from, from + link.words.from);
            hide(from + link.words.to, to);
          }
        }
      } else if (name === "Formula") {
        const text = state.sliceDoc(from, to);
        const display = text.startsWith("$$");
        if (touches(from, to)) mark(from, to, "source");
        else found.push({ kind: "widget", from, to, block: false, widget: { type: "formula", source: text.slice(display ? 2 : 1, display ? -2 : -1), display } });
      } else if (name === "FormulaBlock" || name === "Table") {
        // A block is drawn in the place of whole lines. Inside a quotation or a list it stays as its source.
        if (wholeLines(node) && !touches(from, to)) {
          const widget: Drawn = name === "Table" ? { type: "table", table: tableOf(state, node.node) } : { type: "formula", source: blockFormula(state.sliceDoc(from, to)), display: true };
          found.push({ kind: "widget", from, to, block: true, widget });
          return false;
        }
        dressAll(from, to, "source");
        source = to;
      } else if (name === "HorizontalRule") {
        if (!onLine(from)) found.push({ kind: "widget", from, to, block: false, widget: { type: "rule" } });
      } else if (name === "FencedCode" || name === "CodeBlock") {
        // A diagram is its figure wherever the caret is: its source is edited in the editor of its kind.
        const diagram = name === "FencedCode" ? diagrams.get(from) : undefined;
        if (diagram && diagram.end > from) {
          found.push({ kind: "widget", from, to: diagram.end, block: true, widget: { type: "diagram", kind: diagram.kind, content: diagram.content } });
          source = Math.max(to, diagram.end);
          return false;
        }
        dressAll(from, to, "code", true);
        source = to;
      }
      return undefined;
    },
  });
  for (const [from, line] of lines) found.push({ kind: "line", from, to: from, name: line.names.join(" "), ...(line.depth === undefined ? {} : { depth: line.depth }) });
  return found;
}
