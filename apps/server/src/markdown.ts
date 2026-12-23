// Markdown to HTML. Raw HTML is shown as text, never run, so a page cannot carry a script.
import { type Kind, type WikiLink, parseWikiLink, splitPage } from "@lonely-wiki/core";
import katex from "@vscode/markdown-it-katex";
import highlighter from "highlight.js/lib/common";
import MarkdownIt from "markdown-it";
import footnote from "markdown-it-footnote";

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

const markdown = new MarkdownIt({
  html: false,
  linkify: true,
  // A block of code that names its language is colored. One that names none, or one the wiki
  // does not know, stays as it was written: guessing the language colors plain text wrongly.
  highlight: (code, language) => (highlighter.getLanguage(language) ? highlighter.highlight(code, { language, ignoreIllegals: true }).value : ""),
});
const escape = markdown.utils.escapeHtml;

markdown.use(footnote);
// `$a^2$` in a line and `$$ … $$` in a block are formulas, drawn here by KaTeX so that a page
// arrives drawn. A wrong formula is shown in the color of an error, and `\href`, `\url` and
// the commands that write HTML are refused, since KaTeX trusts no input unless told to.
// The package is written for `require`, so Node gives its exports whole and the plugin is inside.
markdown.use((katex as unknown as { default?: typeof katex }).default ?? katex, { throwOnError: false, trust: false, strict: "ignore", maxExpand: 500, maxSize: 20 });

// `- [ ] to do` and `- [x] done` are tasks: an item of a list with a box that cannot be changed
// on the page, since the page changes only by a new version.
markdown.core.ruler.after("inline", "tasks", (state) => {
  const { tokens } = state;
  for (let index = 2; index < tokens.length; index++) {
    const [item, paragraph, inline] = [tokens[index - 2], tokens[index - 1], tokens[index]];
    const first = inline?.children?.[0];
    if (item?.type !== "list_item_open" || paragraph?.type !== "paragraph_open" || inline?.type !== "inline" || first?.type !== "text") continue;
    const match = /^\[([ xX])\] /.exec(first.content);
    if (!match) continue;
    item.attrJoin("class", "task");
    first.content = first.content.slice(match[0].length - 1);
    const box = new state.Token("task_box", "", 0);
    box.meta = { done: match[1] !== " " };
    inline.children?.unshift(box);
  }
});
markdown.renderer.rules.task_box = (tokens, index) =>
  (tokens[index]?.meta as { done: boolean }).done ? '<input type="checkbox" disabled checked aria-label="Done">' : '<input type="checkbox" disabled aria-label="To do">';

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

/**
 * The text of a page as HTML. `id` names this text among others on the same screen, a comment
 * under a page for one, so that the anchors of its notes are its own.
 */
export function renderPage(content: string, find: Find, id?: string): { html: string; headings: Heading[] } {
  const env = { find, ...(id ? { docId: id } : {}) };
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
