// The papers that a person may cite in a page, asked of Crossref: a public index of what was
// published with a DOI. The wiki asks only when the installation turned this on and a person
// pressed the button, and it sends the words of the question and nothing else: no name, no
// address of the wiki, no cookie. What comes back is read as plain words.
import { WikiError } from "./errors.ts";

/** A published work, as a page cites it. */
export interface Source {
  title: string;
  /** Each author as `Given Family`, in the order of the work. */
  authors: string[];
  year: number | null;
  /** The journal, the book or the proceedings it is in. */
  where: string;
  doi: string;
  url: string;
  /** The type that Crossref gives, such as `journal-article`. */
  kind: string;
}

export interface SourcesOptions {
  /** What sends the request: the `fetch` of the platform, unless a test gives another. */
  fetch?: (input: string | URL, init?: RequestInit) => Promise<Response>;
  /** How long the wiki waits for the answer, in milliseconds. */
  wait?: number;
}

const WORKS = "https://api.crossref.org/works";
/** The most of a question that is sent. */
const MOST_QUESTION = 300;
const DOI = /^10\.\d{4,9}\/[^\s"<>]+$/;

/** Words of an answer as plain text: no tag, no entity, and none of the marks that mean something in a page. */
function plain(value: unknown, most: number): string {
  if (typeof value !== "string") return "";
  return value.replace(/<[^>]*>/g, "")
    .replace(/&amp;/g, "&").replace(/&lt;/g, "").replace(/&gt;/g, "").replace(/&quot;/g, "\"").replace(/&#39;|&apos;/g, "'")
    .replace(/[[\]<>`|\\]/g, "").replace(/\s+/g, " ").trim().slice(0, most);
}

const first = (value: unknown): unknown => (Array.isArray(value) ? value[0] : undefined);

function read(item: unknown): Source | null {
  if (typeof item !== "object" || item === null) return null;
  const work = item as Record<string, unknown>;
  const doi = typeof work.DOI === "string" ? work.DOI.trim() : "";
  const title = plain(first(work.title), 300);
  if (!title || !DOI.test(doi)) return null;
  const authors = (Array.isArray(work.author) ? work.author : []).slice(0, 20).flatMap((one: unknown) => {
    if (typeof one !== "object" || one === null) return [];
    const { given, family, name } = one as Record<string, unknown>;
    const whole = [plain(given, 80), plain(family, 80)].filter(Boolean).join(" ") || plain(name, 160);
    return whole ? [whole] : [];
  });
  const year = Number(first(first((work.issued as Record<string, unknown> | undefined)?.["date-parts"])));
  return {
    title, authors, year: Number.isInteger(year) && year > 0 && year < 3000 ? year : null,
    where: plain(first(work["container-title"]), 200), doi, url: `https://doi.org/${encodeURI(doi)}`, kind: plain(work.type, 40),
  };
}

/**
 * Asks Crossref for the works that fit some words.
 *
 * # Errors
 *
 * 502 when Crossref cannot be reached, answers with an error, or answers something that is
 * not its list of works.
 */
export class Sources {
  private readonly fetch: NonNullable<SourcesOptions["fetch"]>;
  private readonly wait: number;

  constructor(options: SourcesOptions = {}) {
    this.fetch = options.fetch ?? ((input, init) => fetch(input, init));
    this.wait = options.wait ?? 8000;
  }

  /** The works that fit the words, the closest first, at most `most`. None for no words. */
  async search(words: string, most = 5): Promise<Source[]> {
    const question = words.replace(/\s+/g, " ").trim().slice(0, MOST_QUESTION).trim();
    if (!question) return [];
    const url = new URL(WORKS);
    url.searchParams.set("query.bibliographic", question);
    url.searchParams.set("rows", String(Math.min(Math.max(most, 1), 20)));
    url.searchParams.set("select", "DOI,title,author,issued,container-title,type");
    let response: Response;
    try {
      response = await this.fetch(url, { headers: { accept: "application/json", "user-agent": "lonely-wiki" }, redirect: "error", signal: AbortSignal.timeout(this.wait) });
    } catch {
      throw new WikiError(502, "Crossref could not be reached. Try again in a while.");
    }
    if (!response.ok) throw new WikiError(502, `Crossref did not answer (${response.status}). Try again in a while.`);
    let items: unknown;
    try {
      items = ((await response.json()) as { message?: { items?: unknown } }).message?.items;
    } catch {
      items = undefined;
    }
    if (!Array.isArray(items)) throw new WikiError(502, "Crossref answered something that is not a list of works.");
    return items.flatMap((item) => read(item) ?? []);
  }
}
