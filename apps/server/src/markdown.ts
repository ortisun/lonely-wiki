// Markdown to HTML. Raw HTML is shown as text, never run, so a page cannot carry a script.
import { type Kind, type WikiLink, extensionOf, parseWikiLink, splitPage } from "@lonely-wiki/core";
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

/**
 * The words that a page drawn for a reader without scripts needs from whoever draws it: the
 * name of a kind, under a diagram that only a script draws, and the word of the link that
 * saves a file.
 */
export interface Still {
  kindName: (kind: Kind) => string;
  download: string;
}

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
  const { find, still } = env as unknown as { find: Find; still?: Still };
  const { target, heading, label, embed } = tokens[index]?.meta as unknown as WikiLink & { embed: boolean };
  const anchor = heading ? `#${slug(heading)}` : "";
  if (!target) return `<a href="${escape(anchor)}">${escape(label)}</a>`;
  const found = find(target);
  // Writing the page that is missing needs the screens, so without a script the words link to nothing.
  if (!found) return still ? `<a class="missing">${escape(label)}</a>` : `<a class="missing" href="/new?path=${encodeURIComponent(target)}" title="No document has this name yet">${escape(label)}</a>`;
  if (embed) {
    if (still) return `<span class="embed">${embedded(found, still)}</span>`;
    return `<span class="embed" data-path="${escape(found.path)}" data-kind="${found.kind}" data-revision="${found.revision}" data-title="${escape(found.title)}"></span>`;
  }
  const text = label === target ? found.title : label;
  return `<a href="${escape(pageUrl(found.path) + anchor)}" data-kind="${found.kind}">${escape(text)}</a>`;
};

/**
 * What stands in the place of an embed when no script fills it, in the shapes that the screens
 * draw there: an image loads, a file is saved, and a diagram, which a script draws, is a link
 * to its document with its title.
 */
function embedded(found: Target, still: Still): string {
  const url = escape(pageUrl(found.path));
  const title = escape(found.title);
  if (found.kind === "page") return `<a class="embedded-page" href="${url}">${title}</a>`;
  if (found.kind === "image") return `<a href="${url}"><img class="picture" alt="${title}" src="/raw/${found.revision}"></a>`;
  if (found.kind === "file") {
    const name = escape(found.path.slice(found.path.lastIndexOf("/") + 1));
    return `<span class="file-card"><span class="file-words"><a href="${url}">${name}</a><span class="quiet">${escape(extensionOf(found.path).slice(1).toUpperCase())}</span></span>`
      + `<a class="button" href="/raw/${found.revision}" download="${name}">${escape(still.download)}</a></span>`;
  }
  return `<span class="figure"><span class="figure-line"><a href="${url}">${title}</a> <span class="quiet">${escape(still.kindName(found.kind))}</span></span></span>`;
}

// A block of code named `mermaid` is a diagram: the screens draw it where it is written.
const isMermaid = (token: { type: string; info: string }): boolean => token.type === "fence" && /^mermaid(\s|$)/i.test(token.info.trim());
const fence = markdown.renderer.rules.fence;
markdown.renderer.rules.fence = (tokens, index, options, env, self) => {
  const token = tokens[index];
  // Without a script nothing draws the diagram, so its text is shown as it was written.
  if (token && isMermaid(token) && (env as { still?: Still }).still) return `<div class="mermaid-block"><pre><code>${escape(token.content)}</code></pre></div>\n`;
  if (token && isMermaid(token)) return `<div class="mermaid-block" data-source="${escape(token.content)}"></div>\n`;
  return fence ? fence(tokens, index, options, env, self) : self.renderToken(tokens, index, options);
};

/** The Mermaid diagrams written in the text of a page, in their order. */
export function mermaidOf(content: string): string[] {
  return markdown.parse(splitPage(content).body, { find: () => null }).filter(isMermaid).map((token) => token.content);
}

/** An address as people write it in a sentence: without `https://` and without the last slash. */
const bare = (address: string): string => address.replace(/^https?:\/\//i, "").replace(/\/$/, "");
const openLink = markdown.renderer.rules.link_open;
markdown.renderer.rules.link_open = (tokens, index, options, env, self) => {
  const href = String(tokens[index]?.attrGet("href") ?? "");
  if (/^https?:/i.test(href)) {
    tokens[index]?.attrSet("rel", "noopener noreferrer");
    // A link whose words are its own address is marked, so that paper does not print the address twice.
    const [words, end] = [tokens[index + 1], tokens[index + 2]];
    if (words?.type === "text" && end?.type === "link_close" && bare(href) === bare(words.content)) tokens[index]?.attrJoin("class", "bare");
  }
  return openLink ? openLink(tokens, index, options, env, self) : self.renderToken(tokens, index, options);
};

/**
 * The start of the text of a page in plain words, for a description: what its paragraphs,
 * headings, lists and tables say, without code, formulas and what is embedded. A first heading
 * that is the title is left out, since the title is said beside it.
 */
export function wordsOf(content: string, find: Find, title: string, most = 200): string {
  const tokens = markdown.parse(splitPage(content).body, { find });
  let said = "";
  for (const [index, token] of tokens.entries()) {
    if (token.type !== "inline" || said.length > most + 40) continue;
    const words = (token.children ?? []).map((child) => {
      if (child.type === "text" || child.type === "code_inline" || child.type === "image") return child.content;
      if (child.type === "softbreak" || child.type === "hardbreak") return " ";
      if (child.type !== "wikilink") return "";
      const { target, label, embed } = child.meta as unknown as WikiLink & { embed: boolean };
      return embed ? "" : label === target ? (find(target)?.title ?? label) : label;
    }).join("");
    const first = tokens[index - 1];
    if (first?.type === "heading_open" && first.tag === "h1" && !said && words.trim() === title) continue;
    said += `${words} `;
  }
  said = said.replace(/\s+/g, " ").trim();
  if (said.length <= most) return said;
  const cut = said.slice(0, most + 1);
  return `${cut.slice(0, Math.max(cut.lastIndexOf(" "), 1)).replace(/[\s.,;:!?]+$/, "")}…`;
}

/**
 * The text of a page as HTML. `id` names this text among others on the same screen, a comment
 * under a page for one, so that the anchors of its notes are its own. With `still`, the text
 * is whole without a script: each embed and each diagram carries what stands for it.
 */
export function renderPage(content: string, find: Find, id?: string, still?: Still): { html: string; headings: Heading[] } {
  const env = { find, ...(id ? { docId: id } : {}), ...(still ? { still } : {}) };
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
