// What a person highlights in the text of a page, as in a reader of books. A highlight and its
// note are for the person alone. What everyone sees is only how many people highlighted the
// same words, once they are enough, and never who.
import { MOST_QUOTE, type Passage, type Stretch, locate, passageAt, popular, squeeze } from "@lonely-wiki/core";

import type { Db } from "./db.ts";
import { WikiError } from "./errors.ts";
import { renderPage } from "./markdown.ts";
import { type Principal, VISITOR } from "./principals.ts";
import type { View } from "./view.ts";

export interface Highlight extends Passage {
  id: number;
  /** What the person wrote about the passage, or the empty text. */
  note: string;
  created_at: string;
  /** Whether the words are still in the page. */
  found: boolean;
}

export interface Highlighted {
  mine: Highlight[];
  /** The passages that at least `least` people highlighted, each with how many. */
  popular: (Passage & { people: number })[];
  least: number;
}

const MOST_NOTE = 2000;
const MOST_ON_A_PAGE = 500;
const ENTITIES: Readonly<Record<string, string>> = { amp: "&", lt: "<", gt: ">", quot: "\"", apos: "'", nbsp: " " };

/**
 * The text of some HTML that the wiki drew, as a reader sees it: without the marks, with each
 * run of white space as one space. The screens read the same text from the page they show, so
 * a passage chosen there is found here.
 *
 * ```ts
 * textOf("<p>Fees &amp; <em>taxes</em></p>"); // "Fees & taxes"
 * ```
 */
export function textOf(html: string): string {
  const plain = html.replace(/<[^>]*>/g, "").replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (whole, name: string) => {
    if (name[0] !== "#") return ENTITIES[name.toLowerCase()] ?? whole;
    const code = name[1]?.toLowerCase() === "x" ? Number.parseInt(name.slice(2), 16) : Number(name.slice(1));
    return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : whole;
  });
  return squeeze(plain).trim();
}

/**
 * The text of a page that the reader of a view may read, and its document.
 *
 * # Errors
 *
 * 404 when the reader does not read the document, 400 when it is not a page.
 */
export async function pageText(view: View, path: string) {
  const document = await view.read(path);
  if (document.kind !== "page") throw new WikiError(400, `Only the text of a page is highlighted, and \`${document.path}\` is not a page.`);
  return { document, text: textOf(renderPage(document.content, await view.finder(document.path)).html) };
}

/**
 * Where the words that a reader chose are in the text of a page, with the words around them.
 *
 * # Errors
 *
 * 400 when the passage is empty or too long, or when its words are not in the text.
 */
export function passageIn(text: string, path: string, input: { quote: string; prefix?: string | undefined; suffix?: string | undefined }): Passage & Stretch {
  const quote = squeeze(input.quote).trim();
  if (!quote) throw new WikiError(400, "Select the words to highlight.");
  if (quote.length > MOST_QUOTE) throw new WikiError(400, `A passage has up to ${MOST_QUOTE.toLocaleString("en")} characters.`);
  const at = locate(text, { quote, prefix: squeeze(input.prefix ?? ""), suffix: squeeze(input.suffix ?? "") });
  const passage = at && passageAt(text, at.start, at.end);
  if (!passage) throw new WikiError(400, `These words are not in the text of \`${path}\`. The page may have changed: open it again.`);
  return passage;
}

function person(user: Principal): void {
  if (user.id === VISITOR.id || user.kind !== "person") throw new WikiError(403, "Only a person who signed in highlights.");
}

export class Highlights {
  private readonly db: Db;
  private readonly least: number;

  /** `least` is how many people make a passage one that everyone sees underlined. */
  constructor(db: Db, least = 3) {
    this.db = db;
    // With one, the highlights of each person would be shown to all.
    this.least = Math.max(2, Math.floor(least) || 3);
  }

  /** The highlights of the reader in a page, and what enough people highlighted in it. */
  async of(view: View, path: string): Promise<Highlighted> {
    person(view.user);
    // A diagram has no text to highlight, and its screen asks all the same.
    if ((await view.read(path)).kind !== "page") return { mine: [], popular: [], least: this.least };
    const { document, text } = await pageText(view, path);
    const rows = await this.db.query<Highlight & { principal_id: number }>(
      `select h.id, h.principal_id, h.quote, h.prefix, h.suffix, h.note, h.created_at from highlights h join principals p on p.id = h.principal_id
       where h.document_id = $1 and p.revoked_at is null order by h.id`, [document.id],
    );
    const placed = rows.map((row) => ({ row, at: locate(text, row) }));
    const mine = placed.filter(({ row }) => row.principal_id === view.user.id)
      .sort((a, b) => (a.at?.start ?? Infinity) - (b.at?.start ?? Infinity) || a.row.id - b.row.id)
      .map(({ row: { principal_id: _, ...row }, at }) => ({ ...row, found: at !== null }));
    const marks = placed.flatMap(({ row, at }) => (at ? [{ person: row.principal_id, ...at }] : []));
    return {
      mine, least: this.least,
      popular: popular(marks, this.least).flatMap(({ start, end, people }) => {
        const passage = passageAt(text, start, end);
        return passage ? [{ quote: passage.quote, prefix: passage.prefix, suffix: passage.suffix, people }] : [];
      }),
    };
  }

  /**
   * The passages of a page that enough people highlighted, each with how many: what an agent
   * is told, since it has no highlights of its own. Nothing of who highlighted, and no note.
   *
   * # Errors
   *
   * 404 when the reader does not read the document.
   */
  async shared(view: View, path: string): Promise<{ path: string; at_least: number; passages: { quote: string; readers: number }[] }> {
    const document = await view.read(path);
    // Only the text of a page is highlighted. A diagram has none, and says so with an empty list.
    if (document.kind !== "page") return { path: document.path as string, at_least: this.least, passages: [] };
    const text = textOf(renderPage(document.content, await view.finder(document.path)).html);
    const rows = await this.db.query<Passage & { principal_id: number }>(
      `select h.principal_id, h.quote, h.prefix, h.suffix from highlights h join principals p on p.id = h.principal_id
       where h.document_id = $1 and p.revoked_at is null order by h.id`, [document.id],
    );
    const marks = rows.flatMap((row) => { const at = locate(text, row); return at ? [{ person: row.principal_id, ...at }] : []; });
    return {
      path: document.path as string, at_least: this.least,
      passages: popular(marks, this.least).flatMap(({ start, end, people }) => {
        const passage = passageAt(text, start, end);
        return passage ? [{ quote: passage.quote, readers: people }] : [];
      }),
    };
  }

  /** The highlights of the reader in the whole wiki, the document highlighted last first. */
  async all(view: View) {
    person(view.user);
    const rows = await this.db.query<{ id: number; path: string; title: string; quote: string; note: string; created_at: string }>(
      `select h.id, d.path, d.title, h.quote, h.note, h.created_at from highlights h join documents d on d.id = h.document_id
       where h.principal_id = $1 and not d.deleted order by h.id`, [view.user.id],
    );
    const documents = new Map<string, { path: string; title: string; last: number; highlights: { id: number; quote: string; note: string; created_at: string }[] }>();
    for (const { path, title, ...highlight } of rows) {
      if (!view.sees(path)) continue;
      const document = documents.get(path) ?? { path, title, last: 0, highlights: [] };
      document.highlights.push(highlight);
      document.last = highlight.id;
      documents.set(path, document);
    }
    return [...documents.values()].sort((a, b) => b.last - a.last).map(({ last: _, ...document }) => document);
  }

  /**
   * Highlight a passage of a page, with a note or without one. A highlight that overlaps
   * others of the same person becomes one with them, and keeps every note.
   */
  async add(view: View, input: { path: string; quote: string; prefix?: string | undefined; suffix?: string | undefined; note?: string | undefined }): Promise<{ id: number }> {
    person(view.user);
    const note = checkNote(input.note ?? "");
    const { document, text } = await pageText(view, input.path);
    if (document.deleted) throw new WikiError(409, `\`${document.path}\` was deleted.`);
    let { start, end } = passageIn(text, document.path, input);
    return this.db.transaction(async (tx) => {
      const own = await tx.query<Passage & { id: number; note: string }>(
        "select id, quote, prefix, suffix, note from highlights where document_id = $1 and principal_id = $2 order by id", [document.id, view.user.id],
      );
      if (own.length >= MOST_ON_A_PAGE) throw new WikiError(409, `A person keeps up to ${MOST_ON_A_PAGE} highlights in one page. Remove some first.`);
      const joined = own.flatMap((one) => {
        const at = locate(text, one);
        return at && at.start <= end && at.end >= start ? [{ ...one, ...at }] : [];
      });
      for (const one of joined) [start, end] = [Math.min(start, one.start), Math.max(end, one.end)];
      const passage = passageAt(text, start, end);
      if (!passage) throw new WikiError(400, "Select the words to highlight.");
      await tx.query("delete from highlights where id = any($1::int[])", [joined.map(({ id }) => id)]);
      const [row] = await tx.query<{ id: number }>(
        "insert into highlights (document_id, principal_id, quote, prefix, suffix, note) values ($1, $2, $3, $4, $5, $6) returning id",
        [document.id, view.user.id, passage.quote, passage.prefix, passage.suffix, [...joined.map((one) => one.note), note].filter(Boolean).join("\n\n")],
      );
      return row as { id: number };
    });
  }

  /** Write the note of a highlight again. */
  async note(user: Principal, id: number, note: string): Promise<void> {
    const rows = await this.db.query("update highlights set note = $3 where id = $1 and principal_id = $2 returning id", [id, user.id, checkNote(note)]);
    if (!rows.length) throw new WikiError(404, `There is no highlight ${id}.`);
  }

  async remove(user: Principal, id: number): Promise<void> {
    const rows = await this.db.query("delete from highlights where id = $1 and principal_id = $2 returning id", [id, user.id]);
    if (!rows.length) throw new WikiError(404, `There is no highlight ${id}.`);
  }
}

function checkNote(input: string): string {
  const note = input.trim();
  if (note.length > MOST_NOTE) throw new WikiError(400, `A note has up to ${MOST_NOTE.toLocaleString("en")} characters.`);
  return note;
}
