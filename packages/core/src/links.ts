// The links between documents: `[[target]]`, `[[target|label]]`, `[[target#heading]]`, and
// `![[target]]` to embed.

export interface Link {
  target: string;
  /** `links`, `embeds`, `draws` for a file that a story shows, or the name of a typed relation of the front matter. */
  relation: string;
}

export interface WikiLink {
  target: string;
  heading: string;
  label: string;
}

const INNER = /^([^[\]|#\n]*)(?:#([^[\]|\n]*))?(?:\|([^[\]\n]*))?$/;

/** Read what is between `[[` and `]]`, or null when it is not a link. */
export function parseWikiLink(inner: string): WikiLink | null {
  const match = INNER.exec(inner);
  if (!match) return null;
  const target = (match[1] ?? "").trim();
  const heading = (match[2] ?? "").trim();
  if (!target && !heading) return null;
  const label = (match[3] ?? "").trim();
  return { target, heading, label: label || target || heading };
}

/** Every `[[link]]` in a piece of text. */
export function linksInText(text: string, relation = "links"): Link[] {
  const links: Link[] = [];
  for (const match of text.matchAll(/(!?)\[\[([^[\]\n]+)\]\]/g)) {
    const link = parseWikiLink(match[2] ?? "");
    if (link?.target) links.push({ target: link.target, relation: match[1] ? "embeds" : relation });
  }
  return links;
}

/** One entry for each target and relation, in the order of the first appearance. */
export function uniqueLinks(links: readonly Link[]): Link[] {
  const seen = new Set<string>();
  return links.filter(({ target, relation }) => {
    const key = `${relation}\n${target}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

export interface Resolvable {
  id: number;
  path: string;
  title: string;
}

/** Text as it is compared: without accents, in lower case. */
export function fold(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/**
 * Finds the document a target names. In order: the path beside the source, the path from the
 * root, a former path, a name or title that only one document has. A name that two documents
 * share resolves to neither, because a guess would change when a third one arrives.
 */
export class Resolver {
  private readonly paths = new Map<string, number>();
  private readonly former = new Map<string, number>();
  private readonly names = new Map<string, Set<number>>();

  constructor(documents: readonly Resolvable[], former: readonly { path: string; id: number }[] = []) {
    for (const { id, path, title } of documents) {
      this.paths.set(fold(path), id);
      const name = path.slice(path.lastIndexOf("/") + 1);
      this.name(name, id);
      if (name.endsWith(".md")) this.name(name.slice(0, -3), id);
      this.name(title, id);
    }
    for (const { path, id } of former) this.former.set(fold(path), id);
  }

  private name(name: string, id: number): void {
    const key = fold(name);
    const ids = this.names.get(key);
    if (ids) ids.add(id);
    else this.names.set(key, new Set([id]));
  }

  resolve(target: string, sourcePath: string): number | null {
    const wanted = fold(target.trim().replace(/^\/+/, ""));
    if (!wanted) return null;
    const slash = sourcePath.lastIndexOf("/");
    const folder = slash < 0 ? "" : fold(sourcePath.slice(0, slash + 1));
    for (const places of [this.paths, this.former]) {
      for (const candidate of [folder + wanted, `${folder}${wanted}.md`, wanted, `${wanted}.md`]) {
        const id = places.get(candidate);
        if (id !== undefined) return id;
      }
    }
    const ids = this.names.get(wanted);
    return ids?.size === 1 ? (ids.values().next().value ?? null) : null;
  }
}
