// The documents as files: the path of a document is already the path of a file, and its content
// is already the file, apart from an image and a file, which the wiki holds in base64.
import { isBytes } from "@lonely-wiki/core";
import { type Zippable, zip } from "fflate";

import type { Wiki } from "./wiki.ts";

export function contentOf({ kind, content }: { kind: string; content: string }): Buffer {
  return Buffer.from(content, isBytes(kind) ? "base64" : "utf8");
}

/** Every document that a viewer may read, in one zip. */
export async function zipOf(documents: Awaited<ReturnType<Wiki["contents"]>>): Promise<Uint8Array<ArrayBuffer>> {
  const files: Zippable = {};
  for (const document of documents) {
    // An image is compressed already.
    files[document.path] = [contentOf(document), { mtime: document.updated_at, level: document.kind === "image" ? 0 : 6 }];
  }
  return new Promise((resolve, reject) => zip(files, (error, data) => (error ? reject(error) : resolve(data as Uint8Array<ArrayBuffer>))));
}
