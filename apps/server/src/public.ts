// What a public wiki gives to whoever runs no script: a search engine, a reader of feeds, a
// browser with scripts turned off. Each document is drawn inside the page of the screens, and
// the wiki has a `robots.txt`, a sitemap and a feed of its changes. Every answer here is what
// a visitor reads, whoever asks, so a cache between the wiki and a reader never keeps
// something private: nothing of a closed folder, of a proposal or of a wiki that is not public.
import { type Kind, KINDS, extensionOf, extract } from "@lonely-wiki/core";

import type { Row } from "./db.ts";
import { WikiError } from "./errors.ts";
import { type Still, pageUrl, renderPage, wordsOf } from "./markdown.ts";
import { type Principals, VISITOR } from "./principals.ts";
import { View } from "./view.ts";
import type { Wiki } from "./wiki.ts";

export type Language = "en" | "pt";

/**
 * The Portuguese of the few sentences that the server draws around a document. They are the
 * sentences of the screens, which draw the same place a moment later, and a test holds each
 * one equal to its entry in `apps/web/src/words.pt.ts`.
 */
export const PORTUGUESE: Readonly<Record<string, string>> = {
  "Created by {who}, {when}": "Criado por {who}, {when}",
  "Last edited by {who}, {when}": "Última edição por {who}, {when}",
  "(agent)": "(agente)",
  "Download": "Baixar",
  "Page": "Página",
  "lonely-chart story": "História do lonely-chart",
  "Excalidraw drawing": "Desenho do Excalidraw",
  "draw.io diagram": "Diagrama do draw.io",
  "BPMN process": "Processo BPMN",
  "Mermaid diagram": "Diagrama Mermaid",
  "Image": "Imagem",
  "File": "Arquivo",
  "This is the text of the page. The list of documents, the search and the diagrams need JavaScript.":
    "Este é o texto da página. A lista de documentos, a busca e os diagramas precisam de JavaScript.",
};

const say = (english: string, language: Language): string => (language === "pt" ? PORTUGUESE[english] : undefined) ?? english;

/** The language of the screens of a browser: Portuguese when it is the first one it asks for, as `words.ts` decides. */
export function languageOf(accept: string | undefined): Language {
  return /^\s*pt\b/i.test(accept ?? "") ? "pt" : "en";
}

/** The screens that are not a document. A crawler stays out: they need a sign-in, or a script. */
const SCREENS = ["/edit/", "/history/", "/changes/", "/new", "/search", "/recent", "/review", "/graph", "/notices", "/highlights", "/upkeep", "/files", "/account", "/access", "/settings", "/sign-in"];

/** The most addresses that one sitemap holds, by its protocol. */
const MOST_ADDRESSES = 50_000;

const ENTITIES: Readonly<Record<string, string>> = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };

/** A value as text inside HTML or XML. A character that XML refuses, such as a control character, is left out. */
export function text(value: string): string {
  return value.replace(/[^\t\n\r\u0020-\uD7FF\uE000-\uFFFD\u{10000}-\u{10FFFF}]/gu, "").replace(/[&<>"']/g, (one) => ENTITIES[one] as string);
}

// The mark of the wiki and the two shapes of a kind, as `icons.tsx` draws them.
const MARK = '<svg class="mark" width="22" height="22" viewBox="0 0 32 32" aria-hidden="true"><path d="M8 8v16h16" fill="none" stroke="currentColor" stroke-width="3"/><circle cx="8" cy="8" r="4.5" fill="currentColor"/><rect x="20" y="20" width="8" height="8" fill="currentColor"/></svg>';
const OF_PAGE = '<svg class="kind-mark of-page" width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><circle cx="5" cy="5" r="3.25"/></svg>';
const OF_DIAGRAM = '<svg class="kind-mark of-diagram" width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><rect x="1.5" y="1.5" width="7" height="7"/></svg>';

/** What the wiki is called when its owner gave it no name. */
const PRODUCT = "lonely-wiki";
const feedTitle = (name: string): string => `${name}: the last changes`;
/** The name that the owner gave the wiki and the address of its logo, as a visitor may see them. */
export type Brand = (open: View) => Promise<{ name: string; logo: string | null }>;
const isHome = (path: string): boolean => path.toLowerCase() === "home.md";

export class Public {
  private readonly wiki: Wiki;
  private readonly principals: Principals;
  /** The address of the wiki as a browser opens it, without a last slash. */
  private readonly address: string;
  private readonly brand: Brand;

  constructor(wiki: Wiki, principals: Principals, address: string, brand: Brand = async () => ({ name: "", logo: null })) {
    this.wiki = wiki;
    this.principals = principals;
    this.address = address;
    this.brand = brand;
  }

  /** The wiki as a visitor reads it, or null while the owner did not open it. */
  private async visitor(): Promise<View | null> {
    if (!(await this.principals.isPublic())) return null;
    return new View(this.wiki, VISITOR, await this.principals.hidden(VISITOR));
  }

  /** The first page is at the address of the wiki itself, so that it has one address and not two. */
  private urlOf(path: string): string {
    return isHome(path) ? `${this.address}/` : this.address + pageUrl(path);
  }

  /**
   * The page of the screens with a document drawn in it: `path` as the address names it, or
   * null for the first page. Null when there is nothing a visitor reads there, and then the
   * answer is the page of the screens as it is.
   */
  async page(index: string, path: string | null, language: Language): Promise<string | null> {
    const view = await this.visitor();
    if (!view) return null;
    let document: Row;
    try {
      const at = path ?? (await view.list()).find((one) => isHome(one.path))?.path;
      if (!at) return null;
      document = await view.read(at);
    } catch (error) {
      if (error instanceof WikiError && error.status === 404) return null;
      throw error;
    }
    const kind = document.kind as Kind;
    const title = document.title as string;
    const kindName = (one: Kind): string => say(KINDS.find((info) => info.kind === one)?.label ?? one, language);
    const still: Still = { kindName, download: say("Download", language) };
    const [origin, find] = await Promise.all([view.origin(document), kind === "page" ? view.finder(document.path) : null]);
    const body = find ? this.textOf(document, renderPage(document.content, find, undefined, still)) : this.wordsOf(document, still);
    const described = (find ? wordsOf(document.content, find, title) : extract(kind, document.path, document.content).text.replace(/\s+/g, " ").trim().slice(0, 200))
      || `${kindName(kind)}, ${document.path}`;
    const url = this.urlOf(document.path);
    // The name and the logo that the owner chose, which the sidebar of the screens shows too.
    const brand = await this.brand(view);
    const site = brand.name || PRODUCT;
    const picture = kind === "image" ? `/raw/${document.revision}` : /<img class="picture"[^>]* src="(\/raw\/\d+)"/.exec(body)?.[1];
    const head = [
      `<title>${text(title)} · ${text(site)}</title>`,
      `<meta name="description" content="${text(described)}">`,
      `<link rel="canonical" href="${text(url)}">`,
      '<meta property="og:type" content="article">',
      `<meta property="og:site_name" content="${text(site)}">`,
      `<meta property="og:title" content="${text(title)}">`,
      `<meta property="og:description" content="${text(described)}">`,
      `<meta property="og:url" content="${text(url)}">`,
      ...(picture ? [`<meta property="og:image" content="${text(this.address + picture)}">`] : []),
      `<link rel="alternate" type="application/atom+xml" title="${text(feedTitle(site))}" href="${text(this.address)}/feed.xml">`,
    ].join("\n    ");
    // The screens write the day as a piece of text of its own. The comment splits the text here in the same
    // place, so that the letters fall on the same pixels when the screens take over.
    const day = (value: unknown): string => `<!-- -->${text(new Intl.DateTimeFormat(language === "pt" ? "pt-BR" : "en-US", { dateStyle: "medium" }).format(new Date(value as string)))}`;
    const who = (name: string, mark = ""): string => `<strong>${text(name)}</strong>${mark}`;
    const created = say("Created by {who}, {when}", language)
      .replace("{who}", () => who(origin.created_by, origin.created_by_kind === "agent" ? ` ${say("(agent)", language)}` : "")).replace("{when}", () => day(origin.created_at));
    const edited = say("Last edited by {who}, {when}", language).replace("{who}", () => who(document.author)).replace("{when}", () => day(document.updated_at));
    const parts = (document.path as string).split("/");
    // The same elements and classes as the screen of a document, so that the screens take the
    // place of this without anything moving. The actions need a script: their line is empty.
    const drawn = `<div class="shell" data-prepared="${text(document.path)}">`
      + `<nav id="sidebar" aria-label="Wiki"><a class="brand" href="/">${brand.logo ? `<img class="logo" src="${text(brand.logo)}" alt="">` : MARK}<span class="brand-name">${text(site)}</span></a>`
      + `<noscript><p class="quiet">${say("This is the text of the page. The list of documents, the search and the diagrams need JavaScript.", language)}</p></noscript></nav>`
      + `<main class="screen document${kind === "page" ? "" : " wide"}"><article><header class="document-head">`
      + `<p class="where">${parts.map((part, index) => `<span class="${index === parts.length - 1 ? "file" : "folder"}">${text(part)}</span>`).join("")}</p><h1>${text(title)}</h1>`
      + `<p class="byline"><span class="kind">${kind === "page" ? OF_PAGE : OF_DIAGRAM}${text(kindName(kind))}</span><span>${created}</span><span>${edited}</span></p>`
      + `<div class="toolbar"></div></header>${body}</article></main></div>`;
    const [before, after, ...more] = index.split('<div id="app"></div>');
    // A page of the screens that is not as this expects is sent as it is, and the screens draw it.
    if (after === undefined || more.length || !/<title>[^<]*<\/title>/.test(before as string)) return null;
    return `${(before as string).replace(/<title>[^<]*<\/title>/, () => head)}<div id="app">${drawn}</div>${after}`;
  }

  /** The text of a page. One that opens with its own title shows it once, above, as the screen does. */
  private textOf(document: Row, { html, headings }: ReturnType<typeof renderPage>): string {
    const first = headings[0];
    return `<div class="prose">${first?.level === 1 && first.text === document.title ? html.replace(/^\s*<h1[^>]*>[\s\S]*?<\/h1>/, "") : html}</div>`;
  }

  /**
   * A document that is not a page, without the script that draws it: an image loads, a file is
   * saved, and a diagram gives the words that the search knows of it.
   */
  private wordsOf(document: Row, still: Still): string {
    const { kind, path, revision } = document as { kind: Kind; path: string; revision: number };
    if (kind === "image") return `<div class="sheet"><img class="picture" alt="${text(document.title)}" src="/raw/${revision}"></div>`;
    const words = extract(kind, path, document.content).text.slice(0, 20_000);
    const said = words.trim() ? `<p class="words">${text(words)}</p>` : "";
    if (kind !== "file") return `<div class="sheet">${said}</div>`;
    const name = text(path.slice(path.lastIndexOf("/") + 1));
    return `<div class="sheet"><span class="file-card"><span class="file-words"><strong>${name}</strong><span class="quiet">${text(extensionOf(path).slice(1).toUpperCase())}</span></span>`
      + `<a class="button" href="/raw/${revision}" download="${name}">${text(still.download)}</a></span>${said}</div>`;
  }

  /** A wiki that is not public tells every crawler to stay out. A public one opens its documents. */
  async robots(): Promise<string> {
    if (!(await this.principals.isPublic())) return "User-agent: *\nDisallow: /\n";
    return ["User-agent: *", "Allow: /", "Disallow: /api/", "Disallow: /mcp", "Disallow: /render/", ...SCREENS.map((screen) => `Disallow: ${screen}`), "", `Sitemap: ${this.address}/sitemap.xml`, ""].join("\n");
  }

  /** Every document that a visitor reads, with the day it last changed. Null while the wiki is not public. */
  async sitemap(): Promise<string | null> {
    const view = await this.visitor();
    if (!view) return null;
    const urls = (await view.list()).slice(0, MOST_ADDRESSES)
      .map(({ path, updated_at }) => `  <url><loc>${text(this.urlOf(path))}</loc><lastmod>${new Date(updated_at).toISOString().slice(0, 10)}</lastmod></url>`);
    return ['<?xml version="1.0" encoding="UTF-8"?>', '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">', ...urls, "</urlset>", ""].join("\n");
  }

  /**
   * The last 50 published changes as an Atom feed: what changed, who, when, with a link to the
   * page. A change that also touches a closed folder shows its open documents and not its
   * message, as a webhook does. Null while the wiki is not public.
   */
  async feed(): Promise<string | null> {
    const view = await this.visitor();
    if (!view) return null;
    const news = await view.news(50);
    const site = (await this.brand(view)).name || PRODUCT;
    const entries = news.map(({ id, message, at, author, documents }) => {
      const [first] = documents as [(typeof documents)[number]];
      const others = documents.length - 1;
      const title = `${first.title}${others === 0 ? "" : others === 1 ? " and 1 other document" : ` and ${others} other documents`}`;
      // The content is HTML, which the feed carries as text: every value is escaped for one and then for the other.
      const content = `${message === null ? "" : `<p>${text(message)}</p>`}<ul>${documents.map(({ path, title: name, created }) =>
        `<li><a href="${text(this.urlOf(path))}">${text(name)}</a>, ${created ? "new" : "changed"}</li>`).join("")}</ul>`;
      return [
        "  <entry>",
        `    <id>${text(this.address)}/feed.xml#change-${id}</id>`,
        `    <title>${text(title)}</title>`,
        `    <updated>${new Date(at).toISOString()}</updated>`,
        `    <author><name>${text(author)}</name></author>`,
        `    <link rel="alternate" type="text/html" href="${text(this.urlOf(first.path))}"/>`,
        ...(message === null ? [] : [`    <summary>${text(message)}</summary>`]),
        `    <content type="html">${text(content)}</content>`,
        "  </entry>",
      ].join("\n");
    });
    const [latest] = news;
    return [
      '<?xml version="1.0" encoding="UTF-8"?>',
      '<feed xmlns="http://www.w3.org/2005/Atom">',
      `  <id>${text(this.address)}/</id>`,
      `  <title>${text(feedTitle(site))}</title>`,
      `  <updated>${(latest ? new Date(latest.at) : new Date()).toISOString()}</updated>`,
      `  <link rel="self" type="application/atom+xml" href="${text(this.address)}/feed.xml"/>`,
      `  <link rel="alternate" type="text/html" href="${text(this.address)}/"/>`,
      "  <generator>lonely-wiki</generator>",
      ...entries,
      "</feed>",
      "",
    ].join("\n");
  }
}
