import { fold } from "@lonely-wiki/core/links";

/** The documents that a typed text may mean: a title that starts with it first, then one that holds it, then a path that does. */
export function documentsFor<T extends { title: string; path: string }>(typed: string, documents: readonly T[], most = documents.length): T[] {
  const wanted = fold(typed.trim());
  if (!wanted) return [];
  const rank = (one: T): number => {
    const title = fold(one.title);
    if (title === wanted) return 0;
    if (title.startsWith(wanted)) return 1;
    if (title.includes(" " + wanted)) return 2;
    if (title.includes(wanted)) return 3;
    return fold(one.path).includes(wanted) ? 4 : 5;
  };
  return documents.map((one) => ({ one, rank: rank(one) })).filter((found) => found.rank < 5)
    .sort((a, b) => a.rank - b.rank || a.one.title.localeCompare(b.one.title)).slice(0, most).map((found) => found.one);
}
