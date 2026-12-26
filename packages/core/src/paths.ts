import { kindOf } from "./kinds.ts";

const MAX_PATH = 400;

// The bytes that one name of a path has at most, between two `/`. A disk holds a name of 255
// bytes, and the mirror writes each document as a file, sometimes with a dot before its name.
const MAX_NAME = 250;
const bytes = new TextEncoder();

/**
 * Check the path of a document and return it in its one spelling, or say what is wrong.
 * A path is relative, uses `/`, and never climbs out of the wiki, so it can be written to a
 * folder as it is.
 */
export function checkPath(input: string): { path: string } | { problem: string } {
  const path = input.normalize("NFC").trim().replace(/^\/+/, "");
  if (!path) return { problem: "The path is empty." };
  if (path.length > MAX_PATH) return { problem: `The path is longer than ${MAX_PATH} characters.` };
  // Characters that a link or a file system of some machine cannot hold.
  if (/[\u0000-\u001f\\:*?"<>|[\]#^]/.test(path)) {
    return { problem: `The path \`${path}\` has a character that is not allowed: \\ : * ? " < > | [ ] # ^` };
  }
  for (const part of path.split("/")) {
    if (!part || part !== part.trim() || part.startsWith(".") || part.endsWith(".")) {
      return { problem: `The path \`${path}\` has an empty part, or one that starts or ends with a dot or a space.` };
    }
  }
  if (path.split("/").some((part) => bytes.encode(part).length > MAX_NAME)) {
    return { problem: `A name of the path, between two \`/\`, is longer than ${MAX_NAME} bytes, and a disk holds no file with such a name.` };
  }
  if (!kindOf(path)) {
    return { problem: `The path \`${path}\` needs an extension of a known kind, such as .md, .lcl, .excalidraw, .drawio, .bpmn or .mmd.` };
  }
  return { path };
}
