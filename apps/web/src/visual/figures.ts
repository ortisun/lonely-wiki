// What an embed of a page shows in the visual editor: the document that its name finds, as
// the page will find it, or what waits to be saved with the page: a file that the person just
// put in it, or a document made of one of its diagrams.
import { IMAGE_TYPES, extensionOf, isBytes, kindOf, nameOf } from "@lonely-wiki/core/kinds";
import { Resolver } from "@lonely-wiki/core/links";
import { useMemo } from "react";

import type { DocumentEntry } from "../api.ts";
import type { Pending } from "../body.tsx";
import type { Figures } from "./pieces.ts";

const fileName = (path: string): string => path.slice(path.lastIndexOf("/") + 1);

/**
 * Finds what `![[name]]` shows in the page at `page`. An image is asked from this wiki, at
 * the address the page itself uses, and a file that waits is drawn from its own bytes:
 * nothing comes from another server.
 */
export function figuresOf(page: string, documents: readonly DocumentEntry[], pending: Pending): Figures {
  const resolver = new Resolver(documents);
  const known = new Map(documents.map((one) => [one.id, one]));
  const waiting = new Map(Object.keys(pending).map((path) => [path.toLowerCase(), path]));
  return (target) => {
    const path = waiting.get(target.trim().toLowerCase());
    if (path !== undefined) {
      const kind = kindOf(path) ?? "file";
      // A file is known by its name with its extension. A document made of a diagram has the title it will have: its name.
      return { kind, title: isBytes(kind) ? fileName(path) : nameOf(path), path, src: kind === "image" ? `data:${IMAGE_TYPES[extensionOf(path)]};base64,${pending[path]}` : null };
    }
    const id = resolver.resolve(target, page);
    const found = id === null ? undefined : known.get(id);
    return found ? { kind: found.kind, title: found.title, path: found.path, src: found.kind === "image" ? `/raw/${found.current_revision_id}` : null } : null;
  };
}

/** The same finder while the page, the documents and the files that wait stay the same. */
export const useFigures = (page: string, documents: readonly DocumentEntry[], pending: Pending): Figures =>
  useMemo(() => figuresOf(page, documents, pending), [page, documents, pending]);
