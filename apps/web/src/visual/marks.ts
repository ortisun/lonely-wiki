// What the wiki writes in a page that Markdown itself does not know: `[[links]]`, `![[embeds]]`,
// formulas between `$` and the properties at the top. Each matcher reads text and answers
// places, with the rules of the server (`crates/server/src/markdown/`), so the editor draws
// what the page will show. The grammar at the end gives them to the syntax tree of the
// editor, where code is already known: nothing inside code is a link or a formula.
import type { Text } from "@codemirror/state";
import { tags } from "@lezer/highlight";
import { type BlockContext, type Line, type MarkdownExtension, Strikethrough, Table, TaskList } from "@lezer/markdown";
import { parseWikiLink } from "@lonely-wiki/core/links";

export interface WikiLinkFound {
  /** Where the link ends in the text. */
  end: number;
  embed: boolean;
  target: string;
  heading: string;
  label: string;
  /** The stretch of the text that the page shows as the words of the link. */
  words: { from: number; to: number };
}

const WIKI_LINK = /^(!?)\[\[([^[\]\n]+)\]\]/;

/** The wiki link or the embed that starts at `at`: `[[target]]`, `[[target|words]]`, `![[target]]`. */
export function wikiLinkAt(text: string, at: number): WikiLinkFound | null {
  const match = WIKI_LINK.exec(text.slice(at, at + 1000));
  if (!match) return null;
  const inner = match[2] ?? "";
  const link = parseWikiLink(inner);
  if (!link) return null;
  const start = at + (match[1] ? 3 : 2);
  const bar = inner.indexOf("|");
  const beforeBar = bar < 0 ? inner.length : bar;
  const hash = inner.slice(0, beforeBar).indexOf("#");
  const part = (from: number, to: number): { from: number; to: number } => {
    const piece = inner.slice(from, to);
    const lead = piece.length - piece.trimStart().length;
    return { from: start + from + lead, to: start + from + lead + piece.trim().length };
  };
  const target = part(0, hash < 0 ? beforeBar : hash);
  const heading = hash < 0 ? null : part(hash + 1, beforeBar);
  const label = bar < 0 ? null : part(bar + 1, inner.length);
  const filled = (one: { from: number; to: number } | null) => (one && one.to > one.from ? one : null);
  return { end: at + match[0].length, embed: match[1] === "!", ...link, words: filled(label) ?? filled(target) ?? heading ?? target };
}

/** A link to a document of the wiki, with its words only when they say something else than the target. */
export function wikiLinkText(target: string, words: string): string {
  // A bracket or a line break would end the link before its words do.
  const said = words.replace(/[[\]\n]+/g, " ").replace(/\s+/g, " ").trim();
  return said && said !== target ? `[[${target}|${said}]]` : `[[${target}]]`;
}

/** A link to an outside address. What Markdown would read in the words or in the address is written so that it is not read. */
export function outsideLinkText(words: string, address: string): string {
  const to = address.trim().replace(/ /g, "%20").replace(/\(/g, "%28").replace(/\)/g, "%29");
  return `[${(words.trim() || address.trim()).replace(/[[\]]/g, "\\$&")}](${to})`;
}

/**
 * How a link names a document: a page by its title while no other document has it, and any
 * other by its path. It is the rule of the list that `[[` opens in the text.
 */
export function linkTarget(document: { path: string; title: string; kind: string }, documents: readonly { title: string }[]): string {
  const title = document.title.toLowerCase();
  const alone = documents.filter((one) => one.title.toLowerCase() === title).length === 1;
  return document.kind === "page" && alone && !/[[\]|#\n]/.test(document.title) ? document.title : document.path;
}

export interface FormulaFound {
  end: number;
  /** Between two pairs of dollars a formula is a block of its own, also in the middle of a line. */
  display: boolean;
  /** The formula itself, without its dollars. */
  from: number;
  to: number;
}

const isWord = (char: string | undefined): boolean => char !== undefined && /[\w\d]/.test(char);

/** The first `mark` after `from` that no backslash escapes, or -1. */
function closing(text: string, mark: string, from: number): number {
  let at = from;
  while ((at = text.indexOf(mark, at)) !== -1) {
    let before = at - 1;
    while (text[before] === "\\") before--;
    if ((at - before) % 2 === 1) return at;
    at += mark.length;
  }
  return -1;
}

/**
 * The formula that starts at `at`, by the rules of the plugin that the server uses: `$5 and
 * $10` is not one, since a formula neither opens after a letter nor closes before one.
 */
export function formulaAt(text: string, at: number): FormulaFound | null {
  if (text[at] !== "$") return null;
  const before = text[at - 1];
  if (before === "$" || before === "\\") return null;
  if (text[at + 1] === "$") {
    if (text[at + 2] === "$") return null;
    const end = closing(text, "$$", at + 2);
    if (end <= at + 2 || text[end - 1] === "$" || text[end + 2] === "$") return null;
    return { end: end + 2, display: true, from: at + 2, to: end };
  }
  if (isWord(before)) return null;
  const end = closing(text, "$", at + 1);
  if (end <= at + 1 || text[end + 1] === "$" || isWord(text[end + 1])) return null;
  return { end: end + 1, display: false, from: at + 1, to: end };
}

/** Whether a line, read after its indentation, starts a block formula, and whether it also ends it. */
export function formulaLine(text: string): "open" | "whole" | null {
  if (!text.startsWith("$$")) return null;
  const rest = text.slice(2);
  const pairs = [...rest.matchAll(/\$\$/g)];
  if (pairs.length === 1 && pairs[0]?.index === rest.length - 2) return "whole";
  return pairs.length > 1 ? null : "open";
}

export interface LineParts {
  /** The white space before everything. */
  indent: string;
  /** The marks of the quotations that hold the line, such as `> > `. */
  quote: string;
  /** The white space between the quotation and the block. */
  inner: string;
  kind: "text" | "heading" | "bullets" | "numbers" | "tasks";
  /** The mark of the block with the space after it: `## `, `- `, `12. `, `- [ ] `. */
  mark: string;
  rest: string;
  level?: number;
  number?: number;
  done?: boolean;
}

const LINE = /^([ \t]*)((?:>[ \t]?)*)([ \t]*)(?:(#{1,6})(?:[ \t]+|$)|[-*+](?:[ \t]+|$)(?:\[([ xX])\](?:[ \t]+|$))?|(\d{1,9})[.)](?:[ \t]+|$))?(.*)$/;
const RULE = /^[ \t]*(?:>[ \t]?)*[ \t]*([-*_])[ \t]*(?:\1[ \t]*){2,}$/;

/** A line as the toolbar sees it: inside which quotations, which kind of block, and its text. */
export function lineParts(text: string): LineParts {
  const match = RULE.test(text) ? null : LINE.exec(text);
  const [indent, quote, inner] = [match?.[1] ?? "", match?.[2] ?? "", match?.[3] ?? ""];
  const rest = match?.[7] ?? text.slice(indent.length + quote.length + inner.length);
  const mark = text.slice(indent.length + quote.length + inner.length, text.length - rest.length);
  if (!match || !mark) return { indent, quote, inner, kind: "text", mark: "", rest };
  if (match[4]) return { indent, quote, inner, kind: "heading", mark, rest, level: match[4].length };
  if (match[6]) return { indent, quote, inner, kind: "numbers", mark, rest, number: Number(match[6]) };
  if (match[5]) return { indent, quote, inner, kind: "tasks", mark, rest, done: match[5] !== " " };
  return { indent, quote, inner, kind: "bullets", mark, rest };
}

const ends = new WeakMap<Text, number>();

/**
 * Where the properties at the top of a page end: the end of the second line of three dashes,
 * or 0 when the page has none. As the server reads them, at least one line stands between
 * the two.
 */
export function frontMatterEnd(doc: Text): number {
  const known = ends.get(doc);
  if (known !== undefined) return known;
  let end = 0;
  if (doc.lines >= 3 && /^---[ \t]*$/.test(doc.line(1).text)) {
    for (let number = 3; number <= doc.lines; number++) {
      const line = doc.line(number);
      if (/^---[ \t]*$/.test(line.text)) {
        end = line.to;
        break;
      }
    }
  }
  ends.set(doc, end);
  return end;
}

/** How many blocks hold a line. The parser counts it and does not declare it. */
const depthOf = (line: Line): number => (line as unknown as { depth?: number }).depth ?? Number.MAX_SAFE_INTEGER;

/** `$$` at the start of a line opens a formula that runs to the next line with `$$`, as the server reads it. */
function formulaBlock(cx: BlockContext, line: Line): boolean {
  if (line.next !== 36) return false;
  const kind = formulaLine(line.text.slice(line.pos));
  if (!kind) return false;
  const from = cx.lineStart + line.pos;
  const marks = [];
  if (kind === "whole") cx.nextLine();
  else {
    while (cx.nextLine()) {
      // The quotation or the item that held the formula ended before the formula did.
      if (depthOf(line) < cx.depth) break;
      marks.push(...line.markers);
      if (line.text.slice(line.pos).includes("$$")) {
        cx.nextLine();
        break;
      }
    }
  }
  cx.addElement(cx.elt("FormulaBlock", from, cx.prevLineEnd(), marks));
  return true;
}

/**
 * What the editor of a page knows beyond CommonMark: the tables, the tasks and the struck
 * text of GitHub, and the links, the embeds and the formulas of the wiki.
 */
export const pageGrammar: MarkdownExtension = [Table, TaskList, Strikethrough, {
  // A link keeps the look that the source had before the editor knew it: underlined.
  defineNodes: [{ name: "WikiLink", style: tags.link }, { name: "Embed", style: tags.link }, { name: "Formula" }, { name: "FormulaBlock", block: true }],
  parseInline: [
    {
      name: "WikiLink", before: "Link",
      parse(cx, next, pos) {
        if (next !== 91 && next !== 33) return -1;
        const found = wikiLinkAt(cx.text, pos - cx.offset);
        return found ? cx.addElement(cx.elt(found.embed ? "Embed" : "WikiLink", pos, cx.offset + found.end)) : -1;
      },
    },
    {
      name: "Formula", after: "Escape",
      parse(cx, next, pos) {
        if (next !== 36) return -1;
        const found = formulaAt(cx.text, pos - cx.offset);
        return found ? cx.addElement(cx.elt("Formula", pos, cx.offset + found.end)) : -1;
      },
    },
  ],
  parseBlock: [{
    name: "FormulaBlock", after: "Blockquote",
    parse: formulaBlock,
    // A formula may start right under a paragraph, with no empty line between.
    endLeaf: (_cx, line) => line.next === 36 && formulaLine(line.text.slice(line.pos)) !== null,
  }],
}];
