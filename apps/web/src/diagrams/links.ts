import type { OutgoingLink } from "../api.ts";
import { pageUrl } from "../router.tsx";

/** The address of the first `[[link]]` in a text, or null. The server already resolved them. */
export function addressIn(text: string | null | undefined, links: readonly OutgoingLink[]): string | null {
  const inner = /\[\[([^[\]\n]+)\]\]/.exec(text ?? "")?.[1];
  const target = inner?.split(/[#|]/)[0]?.trim();
  const path = links.find((link) => link.target === target)?.path;
  return path ? pageUrl(path) : null;
}
