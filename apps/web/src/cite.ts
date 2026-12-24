// A paper as a page cites it: a note at the foot, with a mark where the cursor is. One plain
// form, not a style of a journal: who, when, what, where, and the address that finds it.

/** A published work as the wiki gives it. */
export interface Source {
  title: string;
  authors: string[];
  year: number | null;
  where: string;
  doi: string;
  url: string;
  kind: string;
}

const letters = (text: string): string => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/[^a-z0-9]/g, "");
const words = (text: string): string => text.replace(/([*_])/g, "\\$1");

/** The authors as a sentence names them: one, two, three, or the first and the others. */
function who(authors: readonly string[]): string {
  if (authors.length > 3) return `${authors[0]} and others`;
  if (authors.length > 1) return `${authors.slice(0, -1).join(", ")} and ${authors.at(-1)}`;
  return authors[0] ?? "";
}

/**
 * The mark to put in the text and the note to put at the foot of `content`. The note is
 * named after the family name of the first author and the year, as `lima2021`. When the page
 * cites this work already, the mark is the one it has and `note` is null. When that name is
 * another work's, a letter follows it.
 */
export function cite(source: Source, content: string): { mark: string; note: string | null } {
  const family = letters(source.authors[0]?.split(/\s+/).at(-1) ?? "") || letters(source.title.split(/\s+/)[0] ?? "") || "source";
  const base = `${family}${source.year ?? ""}`;
  const address = `<${source.url}>`;
  const text = [
    [who(source.authors), source.year === null ? "" : `(${source.year})`].filter(Boolean).join(" "),
    words(source.title.replace(/[.\s]+$/, "")),
    source.where ? `*${words(source.where)}*` : "",
  ].filter(Boolean).map((part) => `${part}.`).join(" ");
  for (const suffix of ["", ..."bcdefghijklmnopqrstuvwxyz"]) {
    const name = `${base}${suffix}`;
    const known = new RegExp(`^\\[\\^${name}\\]:(.*)$`, "m").exec(content);
    if (!known) return { mark: `[^${name}]`, note: `[^${name}]: ${text} ${address}` };
    if (known[1]?.includes(address)) return { mark: `[^${name}]`, note: null };
  }
  // Twenty-six works of one author in one year: the moment names the next.
  const name = `${base}-${Date.now()}`;
  return { mark: `[^${name}]`, note: `[^${name}]: ${text} ${address}` };
}
