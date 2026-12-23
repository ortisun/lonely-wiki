// A person named in a comment with `@` and their name. The names of the people of the wiki
// have spaces, so a mention is the longest name that fits after the `@`, whatever its case.

const WORD = /[\p{L}\p{N}]/u;
const escape = (text: string): string => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** Where each mention is in a text, with which of the names it is. */
function places(text: string, names: readonly string[]): { start: number; end: number; name: number }[] {
  const order = names.map((name, index) => ({ low: name.toLowerCase(), index })).filter(({ low }) => low).sort((a, b) => b.low.length - a.low.length);
  const low = text.toLowerCase();
  const found: { start: number; end: number; name: number }[] = [];
  for (let at = low.indexOf("@"); at !== -1; at = low.indexOf("@", at + 1)) {
    // `mail@example.com` names nobody.
    if (at > 0 && /[\p{L}\p{N}._@-]/u.test(low[at - 1] ?? "")) continue;
    const hit = order.find((one) => low.startsWith(one.low, at + 1) && !WORD.test(low[at + 1 + one.low.length] ?? ""));
    if (hit) found.push({ start: at, end: at + 1 + hit.low.length, name: hit.index });
  }
  return found;
}

/**
 * The people that a text names, each once, in the order of the text.
 *
 * ```ts
 * mentioned("@ana lima, see this", [{ name: "Ana" }, { name: "Ana Lima" }]); // [{ name: "Ana Lima" }]
 * ```
 */
export function mentioned<T extends { name: string }>(text: string, people: readonly T[]): T[] {
  // What is in a span of code is shown as it is written, and names nobody.
  const outside = text.replace(/(`+)[\s\S]*?\1/g, (code) => " ".repeat(code.length));
  const found = places(outside, people.map(({ name }) => name)).map(({ name }) => people[name] as T);
  return [...new Set(found)];
}

/** Mark each mention in the HTML of a comment, outside code and outside a link. */
export function markMentions(html: string, names: readonly string[]): string {
  const escaped = names.map(escape);
  let inside = 0;
  return html.split(/(<[^>]*>)/).map((part) => {
    if (part.startsWith("<")) {
      const tag = /^<(\/?)(a|code|pre)\b/i.exec(part);
      if (tag) inside = Math.max(0, inside + (tag[1] ? -1 : 1));
      return part;
    }
    if (inside || !part.includes("@")) return part;
    let out = "";
    let from = 0;
    for (const { start, end } of places(part, escaped)) {
      out += `${part.slice(from, start)}<span class="mention">${part.slice(start, end)}</span>`;
      from = end;
    }
    return out + part.slice(from);
  }).join("");
}
