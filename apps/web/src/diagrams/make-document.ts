// A diagram written in the text of a page that becomes a document of its own: the block leaves
// the text, the embed of the document stands where it was, and the document is written with
// the page, in the same change. Until the page is saved the document waits in the editor, so
// that closing without saving leaves nothing behind. Nothing here touches the screen: the
// tests read every answer.
import { diagramBlock, diagramBlocks } from "@lonely-wiki/core/blocks";
import { KINDS, type Kind, folderOf, isBytes, kindOf, nameOf } from "@lonely-wiki/core/kinds";
import { checkPath } from "@lonely-wiki/core/paths";

import type { DocumentEntry, Edit } from "../api.ts";

/** The documents made of diagrams of a page, which wait to be saved with it: each diagram, as its text, at its path. */
export type Made = Readonly<Record<string, string>>;

/** A change of a text: what is between two places gives way to other words. */
export interface TextChange { from: number; to: number; insert: string }

/** The embed of a document, as a page writes it. */
export const embedOf = (path: string): string => `![[${path}]]`;

/**
 * The extension of the documents of a kind of diagram, or null for a kind that is no diagram.
 * A block of a page becomes a document only when its kind has one.
 */
export function documentExtension(kind: Kind): string | null {
  if (kind === "page" || isBytes(kind)) return null;
  return KINDS.find((info) => info.kind === kind)?.extensions[0] ?? null;
}

/** The documents that wait, with one more. */
export const madeFrom = (made: Made, path: string, content: string): Made => ({ ...made, [path]: content });

/**
 * The documents that wait, as the storage of the browser kept them: only what is the text of
 * a diagram at the path of a document of a diagram. Anything else in the storage is left out.
 */
export function madeOf(stored: string | null): Made {
  try {
    const found = JSON.parse(stored ?? "null") as unknown;
    if (!found || typeof found !== "object" || Array.isArray(found)) return {};
    return Object.fromEntries(Object.entries(found).filter((entry): entry is [string, string] => {
      const kind = kindOf(entry[0]);
      return typeof entry[1] === "string" && kind !== null && documentExtension(kind) !== null;
    }));
  } catch {
    return {};
  }
}

/** How the lines of a text end: with a carriage return when the page was written so. */
const lineEnd = (text: string): string => (text.includes("\r\n") ? "\r\n" : "\n");

/**
 * Some words in the place of others, on lines of their own with an empty line on each side:
 * what is added before and after them to make it so, and no more than that.
 */
function onOwnLines(text: string, from: number, to: number, words: string): TextChange {
  const [before, after, end] = [text.slice(0, from), text.slice(to), lineEnd(text)];
  const lead = before === "" || /(^|\n)\r?\n$/.test(before) ? "" : /\n$/.test(before) ? end : end + end;
  const trail = after === "" || /^\r?\n(\r?\n|$)/.test(after) ? "" : /^\r?\n/.test(after) ? end : end + end;
  return { from, to, insert: lead + words + trail };
}

/**
 * The change of the text of a page that takes a block out and writes the embed of its document
 * where it was. A block may stand against the lines around it, and an embed there would be a
 * word of their paragraph, so the embed gets an empty line on each side.
 */
export const embedForBlock = (text: string, block: { start: number; end: number }, path: string): TextChange =>
  onOwnLines(text, block.start, block.end, embedOf(path));

/** Where a text embeds a document, whatever the case of the letters of its path, or -1. */
function embedAt(text: string, path: string): number {
  const [lower, embed] = [text.toLowerCase(), embedOf(path).toLowerCase()];
  // A letter that changes its length in small letters would move every place after it.
  return lower.length === text.length ? lower.indexOf(embed) : text.indexOf(embedOf(path));
}

/**
 * The way back, while the document only waits: the change that writes the diagram as a block
 * where its embed stands. Null when the text has no such embed.
 */
export function blockForEmbed(text: string, path: string, kind: Kind, content: string): TextChange | null {
  const at = embedAt(text, path);
  return at < 0 ? null : onOwnLines(text, at, at + embedOf(path).length, diagramBlock(kind, content));
}

/** Whether the text still names a document in an embed or a link, whatever the case of its letters. */
export const isEmbedded = (text: string, path: string): boolean => text.toLowerCase().includes(`[[${path.toLowerCase()}`);

/**
 * What the editor says of a document that waits. It `waits` while the text embeds it. It is
 * `back` when the text has no embed of it and holds its diagram as a block again, as after an
 * undo: nothing is said, and it is not saved. Otherwise it is `loose`: nothing shows it, so it
 * is not saved, and the person is asked what to do with it.
 */
export function stateOf(text: string, path: string, content: string): "waits" | "back" | "loose" {
  if (isEmbedded(text, path)) return "waits";
  const kind = kindOf(path);
  return diagramBlocks(text).some((block) => block.kind === kind && block.content === content) ? "back" : "loose";
}

/**
 * The edits that are sent with the page, after its own: one that writes each document or file
 * that waits, as a document that nobody wrote yet. One whose embed was erased from the text is
 * not saved, since nothing would show it.
 */
export const editsOf = (waiting: Made, text: string): Edit[] => Object.entries(waiting)
  .filter(([path]) => isEmbedded(text, path))
  .map(([path, content]) => ({ action: "write" as const, path, content, base_revision: null }));

/**
 * Where the document of a diagram goes when the person says nothing else: the folder of the
 * page, the name that is given, the extension of the kind. A name that is taken gets a number.
 */
export function placeFor(page: string, kind: Kind, name: string, taken: (path: string) => boolean): string {
  const folder = folderOf(page);
  const at = (count: number): string => `${folder ? `${folder}/` : ""}${name}${count > 1 ? ` ${count}` : ""}${documentExtension(kind) ?? ""}`;
  for (let count = 1; count < 1000; count++) if (!taken(at(count))) return at(count);
  return at(1);
}

/** Why a path is refused for the document of a diagram, before anything is written. */
export type PlaceProblem =
  /** It is not a path of the wiki: `said` is what the rule of the paths says. */
  | { why: "path"; said: string }
  /** Its extension is of another kind than the diagram. */
  | { why: "kind"; path: string; extension: string }
  /** A document is there already, or one waits there to be saved with the page. */
  | { why: "exists" | "waits"; path: string };

/**
 * The path that a person wrote for the document of a diagram, in its one spelling, or why it
 * is refused. A path without an extension gets the one of the kind.
 */
export function checkPlace(input: string, kind: Kind, taken: { exists: (path: string) => boolean; waits: (path: string) => boolean }): { path: string } | { problem: PlaceProblem } {
  const written = input.trim();
  const extension = documentExtension(kind) ?? "";
  // The last part of the path has a name and no extension that the wiki knows: it gets its own.
  const whole = written !== "" && !written.endsWith("/") && kindOf(written) === null ? `${written}${extension}` : written;
  const checked = checkPath(whole);
  if ("problem" in checked) return { problem: { why: "path", said: checked.problem } };
  const { path } = checked;
  if (kindOf(path) !== kind) return { problem: { why: "kind", path, extension } };
  if (taken.exists(path)) return { problem: { why: "exists", path } };
  if (taken.waits(path)) return { problem: { why: "waits", path } };
  return { path };
}

/**
 * The documents of the wiki with the ones that wait to be saved with the page, for what reads
 * the text of the page as it will be: an embed of a document that waits is not a link to
 * nothing. A document that waits has no number yet, so it gets one below zero.
 */
export function withWaiting(documents: readonly DocumentEntry[], waiting: readonly string[]): readonly DocumentEntry[] {
  const known = new Set(documents.map((one) => one.path.toLowerCase()));
  const more = waiting.filter((path) => !known.has(path.toLowerCase())).flatMap((path, index) => {
    const kind = kindOf(path);
    return kind ? [{ id: -1 - index, path, kind, title: nameOf(path), tags: [], updated_at: "", author: "", current_revision_id: 0 }] : [];
  });
  return more.length ? [...documents, ...more] : documents;
}
