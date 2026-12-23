// The kinds of document of the wiki. The extension of the path decides the kind, so that a
// folder of exported files opens in any other tool. This module runs in the browser too.

export type Kind = "page" | "lonely-chart" | "excalidraw" | "drawio" | "bpmn" | "mermaid" | "image" | "file";

export interface KindInfo {
  kind: Kind;
  /** The extensions, the preferred one first. */
  extensions: readonly string[];
  label: string;
}

export const KINDS: readonly KindInfo[] = [
  { kind: "page", extensions: [".md"], label: "Page" },
  { kind: "lonely-chart", extensions: [".lcl", ".lcl.xml"], label: "lonely-chart story" },
  { kind: "excalidraw", extensions: [".excalidraw"], label: "Excalidraw drawing" },
  { kind: "drawio", extensions: [".drawio"], label: "draw.io diagram" },
  { kind: "bpmn", extensions: [".bpmn"], label: "BPMN process" },
  { kind: "mermaid", extensions: [".mmd"], label: "Mermaid diagram" },
  { kind: "image", extensions: [".png", ".jpg", ".jpeg", ".gif", ".webp"], label: "Image" },
  { kind: "file", extensions: [".pdf", ".docx", ".xlsx", ".pptx", ".odt", ".ods", ".odp", ".csv", ".txt", ".zip"], label: "File" },
];

/** The most a document holds, in bytes of its content. An image or a file counts as its base64. */
export const MAX_CONTENT = 8 * 1024 * 1024;

/** The largest image or file, in its own bytes: base64 writes three bytes as four letters. */
export const MAX_BYTES = (MAX_CONTENT / 4) * 3;

/** An image and a file are bytes, which the wiki holds in base64. Every other kind is text. */
export const isBytes = (kind: string | null): boolean => kind === "image" || kind === "file";

export const IMAGE_TYPES: Readonly<Record<string, string>> = {
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".gif": "image/gif",
  ".webp": "image/webp",
};

/** What a file is, for the program that opens it after the download. */
export const FILE_TYPES: Readonly<Record<string, string>> = {
  ".pdf": "application/pdf",
  ".docx": "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
  ".xlsx": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
  ".pptx": "application/vnd.openxmlformats-officedocument.presentationml.presentation",
  ".odt": "application/vnd.oasis.opendocument.text",
  ".ods": "application/vnd.oasis.opendocument.spreadsheet",
  ".odp": "application/vnd.oasis.opendocument.presentation",
  ".csv": "text/csv",
  ".txt": "text/plain",
  ".zip": "application/zip",
};

export function extensionOf(path: string): string {
  const name = path.slice(path.lastIndexOf("/") + 1);
  // The XML spelling of a story has an extension of two parts.
  if (name.length > ".lcl.xml".length && name.toLowerCase().endsWith(".lcl.xml")) return ".lcl.xml";
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot).toLowerCase() : "";
}

/** The kind of a path, or null when no kind has its extension. */
export function kindOf(path: string): Kind | null {
  const extension = extensionOf(path);
  return KINDS.find((info) => info.extensions.includes(extension))?.kind ?? null;
}

/** The name of a path without its folder and its extension. */
export function nameOf(path: string): string {
  const name = path.slice(path.lastIndexOf("/") + 1);
  const extension = extensionOf(path);
  return extension ? name.slice(0, -extension.length) : name;
}

export function folderOf(path: string): string {
  const slash = path.lastIndexOf("/");
  return slash < 0 ? "" : path.slice(0, slash);
}
