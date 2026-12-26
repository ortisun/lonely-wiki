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
