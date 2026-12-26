// The files put in a page while it is written. They wait in the editor, in one browser, and are
// saved with the page, in the same change. A file is bytes and may have megabytes, so the
// browser keeps none of it: it keeps the names of the files that wait, to say after a reload
// which ones are missing. Nothing here touches the screen: the tests read every answer.
import { isBytes, kindOf } from "@lonely-wiki/core/kinds";

import { isEmbedded } from "./diagrams/make-document.ts";

/** What waits to be saved with a page: each file or document, as its content, at its path. */
type Waiting = Readonly<Record<string, string>>;

/** Whether the text still shows one of the things that wait: only those are saved with the page. */
const shows = (waiting: Waiting, text: string): boolean => Object.keys(waiting).some((path) => isEmbedded(text, path));

/**
 * Whether the editor of a page holds work that is not saved, and what the button that closes
 * it says. `changed` is whether the text differs from the published one, `made` the documents
 * made of diagrams of the page, `attached` the files put in it, and `accompanied` whether
 * someone else writes the text too.
 *
 * A file or a document that waits is unsaved work even when the text is the published one:
 * someone else of the session may have published the text, with its embed, and what waits is
 * in this browser only. With others in the text, closing discards no text, since it stays
 * with them, and no document, since the browser keeps it. It does discard a file, which
 * nothing keeps, so the button says so.
 */
export function closing({ changed, text, made, attached, accompanied }: { changed: boolean; text: string; made: Waiting; attached: Waiting; accompanied: boolean }): { unsaved: boolean; word: "close" | "leave" | "discard" } {
  const files = shows(attached, text);
  const unsaved = changed || files || shows(made, text);
  return { unsaved, word: !unsaved ? "close" : accompanied && !files ? "leave" : "discard" };
}

const same = (one: string, other: string): boolean => one.toLowerCase() === other.toLowerCase();

/** The names that the browser keeps, with one more. A path is one name, whatever the case of its letters. */
export const namesWith = (names: readonly string[], path: string): readonly string[] => (names.some((name) => same(name, path)) ? names : [...names, path]);

/**
 * The names of the files that waited, as the storage of the browser kept them: only the paths
 * of pictures and of the other files that the wiki keeps. Anything else in the storage is left out.
 */
export function namesOf(stored: string | null): readonly string[] {
  try {
    const found = JSON.parse(stored ?? "null") as unknown;
    return Array.isArray(found) ? found.filter((name): name is string => typeof name === "string" && isBytes(kindOf(name))) : [];
  } catch {
    return [];
  }
}

/**
 * The files that waited in this browser and are not here any more, as after a reload, while
 * the text still embeds them and the wiki has nothing at their paths: the page would embed
 * nothing there, so the person is told to attach them again.
 */
export function lostOf(names: readonly string[], { text, attached, exists }: { text: string; attached: Waiting; exists: (path: string) => boolean }): readonly string[] {
  const held = Object.keys(attached);
  return names.filter((name) => isEmbedded(text, name) && !held.some((path) => same(path, name)) && !exists(name));
}
