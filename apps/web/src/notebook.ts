// The notebook of a reader: what is shown of everything they highlighted, and how much there is.
import type { HighlightedDocument } from "./api.ts";

/** What the notebook shows: every highlight, or only the ones with a note. */
export type Only = "all" | "notes";

/** The pages and highlights to show, and the counts of the whole notebook. */
export interface Notebook { shown: HighlightedDocument[]; highlights: number; notes: number; pages: number }

/** Words as they are compared: small letters, without accents. */
const plain = (words: string): string => words.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();

/**
 * The notebook as a person asked to see it. `find` is looked for in the passage, in the note
 * and in the title of the page. The counts are of everything, so that a filter never makes the
 * notebook look smaller than it is.
 */
export function notebookOf(all: HighlightedDocument[], only: Only, find: string): Notebook {
  const sought = plain(find.trim());
  const shown = all
    .map((document) => {
      const named = sought !== "" && plain(document.title).includes(sought);
      const highlights = document.highlights.filter((highlight) =>
        (only === "all" || highlight.note.trim() !== "")
        && (sought === "" || named || plain(highlight.quote).includes(sought) || plain(highlight.note).includes(sought)));
      return { ...document, highlights };
    })
    .filter((document) => document.highlights.length > 0);
  const every = all.flatMap((document) => document.highlights);
  return { shown, highlights: every.length, notes: every.filter((highlight) => highlight.note.trim() !== "").length, pages: all.length };
}

/** The notebook without the highlights that were removed and may still come back. */
export function withoutRemoved(all: HighlightedDocument[], removed: ReadonlySet<number>): HighlightedDocument[] {
  if (!removed.size) return all;
  return all
    .map((document) => ({ ...document, highlights: document.highlights.filter((highlight) => !removed.has(highlight.id)) }))
    .filter((document) => document.highlights.length > 0);
}

/** The words and addresses that the Markdown of a notebook is written with. */
export interface NotebookWords {
  /** The heading of the file. */
  title: string;
  /** The words of the link to a passage. */
  open: string;
  /** The whole address of a page, or of a highlight in it. */
  link: (path: string, highlight?: number) => string;
  /** The day of a highlight, as it is written. */
  day: (at: string) => string;
}

/** Text that Markdown reads as the same text: its marks inside a line, and at the start of one. */
const literal = (text: string): string => text
  .split("\n")
  .map((line) => line
    .replace(/[\\`*_[\]<]/g, "\\$&")
    .replace(/^(\s*)([#>+-])/, "$1\\$2")
    .replace(/^(\s*\d+)([.)])/, "$1\\$2"))
  .join("\n");

/**
 * The notebook as a Markdown file: a heading for each page, and for each highlight the passage
 * as a quotation, the note, and a link to its place with the day. What a person wrote is
 * written as text, so a note that begins with `#` is not a heading in the file.
 */
export function notebookMarkdown(shown: HighlightedDocument[], words: NotebookWords): string {
  const lines = [`# ${literal(words.title)}`, ""];
  for (const document of shown) {
    lines.push(`## [${literal(document.title)}](${words.link(document.path)})`, "");
    for (const highlight of document.highlights) {
      lines.push(literal(highlight.quote).split("\n").map((line) => `> ${line}`).join("\n"), "");
      if (highlight.note.trim()) lines.push(literal(highlight.note.trim()), "");
      lines.push(`[${literal(words.open)}](${words.link(document.path, highlight.id)}), ${words.day(highlight.created_at)}`, "");
    }
  }
  return lines.join("\n");
}
