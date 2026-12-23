// Markdown to HTML. Raw HTML is shown as text, never run, so a page cannot carry a script.
import { type Kind, type WikiLink, parseWikiLink, splitPage } from "@lonely-wiki/core";
import MarkdownIt from "markdown-it";

export interface Target {
  path: string;
  kind: Kind;
  title: string;
  revision: number;
}

export interface Heading {
  level: number;
  text: string;
  id: string;
}

export type Find = (target: string) => Target | null;

const markdown = new MarkdownIt({ html: false, linkify: true });
const escape = markdown.utils.escapeHtml;

export const pageUrl = (path: string): string => `/w/${path.split("/").map(encodeURIComponent).join("/")}`;

export function slug(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "-").replace(/^-|-$/g, "");
}

markdown.inline.ruler.before("link", "wikilink", (state, silent) => {
  const match = /^(!?)\[\[([^[\]\n]+)\]\]/.exec(state.src.slice(state.pos, state.pos + 1000));
  if (!match) return false;
  const link = parseWikiLink(match[2] ?? "");
  if (!link) return false;
  if (!silent) state.push("wikilink", "", 0).meta = { ...link, embed: match[1] === "!" };
  state.pos += match[0].length;
  return true;
});
markdown.renderer.rules.wikilink = (tokens, index, _options, env) => {
  const { find } = env as unknown as { find: Find };
  const { target, heading, label, embed } = tokens[index]?.meta as unknown as WikiLink & { embed: boolean };
  const anchor = heading ? `#${slug(heading)}` : "";
  if (!target) return `<a href="${escape(anchor)}">${escape(label)}</a>`;
  const found = find(target);
  if (!found) return `<a class="missing" href="/new?path=${encodeURIComponent(target)}" title="No document has this name yet">${escape(label)}</a>`;
  if (embed) {
    return `<span class="embed" data-path="${escape(found.path)}" data-kind="${found.kind}" data-revision="${found.revision}" data-title="${escape(found.title)}"></span>`;
  }
  const text = label === target ? found.title : label;
  return `<a href="${escape(pageUrl(found.path) + anchor)}" data-kind="${found.kind}">${escape(text)}</a>`;
};

// A block of code named `mermaid` is a diagram: the screens draw it where it is written.
const isMermaid = (token: { type: string; info: string }): boolean => token.type === "fence" && /^mermaid(\s|$)/i.test(token.info.trim());
const fence = markdown.renderer.rules.fence;
markdown.renderer.rules.fence = (tokens, index, options, env, self) => {
  const token = tokens[index];
  if (token && isMermaid(token)) return `<div class="mermaid-block" data-source="${escape(token.content)}"></div>\n`;
  return fence ? fence(tokens, index, options, env, self) : self.renderToken(tokens, index, options);
};

/** The Mermaid diagrams written in the text of a page, in their order. */
export function mermaidOf(content: string): string[] {
  return markdown.parse(splitPage(content).body, { find: () => null }).filter(isMermaid).map((token) => token.content);
}

const openLink = markdown.renderer.rules.link_open;
markdown.renderer.rules.link_open = (tokens, index, options, env, self) => {
  if (/^https?:/i.test(String(tokens[index]?.attrGet("href") ?? ""))) tokens[index]?.attrSet("rel", "noopener noreferrer");
  return openLink ? openLink(tokens, index, options, env, self) : self.renderToken(tokens, index, options);
};

export function renderPage(content: string, find: Find): { html: string; headings: Heading[] } {
  const env = { find };
  const tokens = markdown.parse(splitPage(content).body, env);
  const headings: Heading[] = [];
  const used = new Map<string, number>();
  for (const [index, token] of tokens.entries()) {
    if (token.type !== "heading_open") continue;
    const text = (tokens[index + 1]?.children ?? [])
      .map((child) => (child.type === "wikilink" ? (child.meta as unknown as WikiLink).label : child.content)).join("");
    const base = slug(text) || "section";
    const count = used.get(base) ?? 0;
    used.set(base, count + 1);
    const id = count ? `${base}-${count}` : base;
    token.attrSet("id", id);
    headings.push({ level: Number(token.tag.slice(1)), text, id });
  }
  return { html: markdown.renderer.render(tokens, markdown.options, env), headings };
}
