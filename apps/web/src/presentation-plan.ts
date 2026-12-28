/** One slide made from the already rendered, sanitized HTML of a page. */
export interface Slide {
  /** The heading rendered outside `html`. */
  title: string;
  /** Complete rendered blocks, without the heading that named the slide. */
  html: string;
  /** The id of the heading that named the slide. */
  anchor?: string;
  /** The page opening, with its introduction or an empty cover. */
  opening?: boolean;
  /** Another slide of the same section. */
  continued?: boolean;
}

interface RootNode {
  raw: string;
  name: string | null;
  inner: string;
  opening: string;
}

interface Section {
  title: string;
  anchor?: string;
  opening: boolean;
  emitted: boolean;
}

const MOST_WEIGHT = 1_400;
const VOID = new Set(["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"]);

/** Plans slides without measuring or changing the safe markup that the wiki rendered. */
export function planSlides(title: string, html: string): Slide[] {
  const slides: Slide[] = [];
  let section: Section = { title, opening: true, emitted: false };
  let held: RootNode[] = [];
  let sawContent = false;

  const flush = (forceOpening = false): void => {
    const chunks = chunksOf(held);
    held = [];
    if (chunks.length === 0) {
      if (forceOpening && slides.length === 0) {
        slides.push(slideOf(section, "", false));
        section.emitted = true;
      }
      return;
    }
    for (const [place, chunk] of chunks.entries()) {
      slides.push(slideOf(section, chunk, section.emitted || place > 0));
      section.emitted = true;
    }
  };

  for (const node of rootNodes(html)) {
    const heading = node.name === "h1" || node.name === "h2";
    if (heading) {
      const headingTitle = plainText(node.inner) || title;
      const duplicatePageTitle = !sawContent && node.name === "h1" && sameTitle(headingTitle, title);
      if (duplicatePageTitle) {
        section.anchor = attribute(node.opening, "id");
      } else {
        flush(slides.length === 0);
        section = { title: headingTitle, anchor: attribute(node.opening, "id"), opening: false, emitted: false };
      }
      continue;
    }
    if (node.name === "hr") {
      flush(slides.length === 0);
      continue;
    }
    held.push(node);
    if (hasContent(node)) sawContent = true;
  }
  flush(slides.length === 0);
  return slides;
}

function slideOf(section: Section, html: string, continued: boolean): Slide {
  const slide: Slide = { title: section.title, html };
  if (section.anchor && !continued) slide.anchor = section.anchor;
  if (section.opening && !continued) slide.opening = true;
  if (continued) slide.continued = true;
  return slide;
}

function chunksOf(nodes: RootNode[]): string[] {
  const chunks: string[] = [];
  let chunk = "";
  let weight = 0;
  let pending = "";
  for (const node of nodes) {
    if (!hasContent(node)) {
      pending += node.raw;
      continue;
    }
    const nextWeight = weightOf(node);
    if (chunk && weight + nextWeight > MOST_WEIGHT) {
      chunks.push(chunk.trim());
      chunk = "";
      weight = 0;
    }
    chunk += pending + node.raw;
    pending = "";
    weight += nextWeight;
  }
  if (chunk) chunks.push((chunk + pending).trim());
  return chunks.filter(Boolean);
}

function hasContent(node: RootNode): boolean {
  if (node.name === "#comment") return false;
  if (node.name) return true;
  return plainText(node.raw).length > 0;
}

function weightOf(node: RootNode): number {
  const text = plainText(node.raw).length;
  const raw = node.raw.toLowerCase();
  if (node.name === "table") return Math.max(900, text);
  if (node.name === "pre") return Math.max(700, text);
  if (node.name === "svg" || node.name === "img" || /class\s*=\s*["'][^"']*(?:diagram|embed|mermaid|picture)/i.test(raw)) return MOST_WEIGHT;
  if (raw.includes("katex") || raw.includes("<math")) return Math.max(500, text);
  if (node.name === "ul" || node.name === "ol" || node.name === "blockquote") return Math.max(400, text);
  return Math.max(120, text);
}

function rootNodes(html: string): RootNode[] {
  const nodes: RootNode[] = [];
  const stack: string[] = [];
  let at = 0;
  let rootStart = 0;
  let rootOpeningEnd = 0;
  let rootName = "";

  while (at < html.length) {
    const open = html.indexOf("<", at);
    if (open < 0) break;
    if (stack.length === 0 && open > at) nodes.push(textNode(html.slice(at, open)));
    if (html.startsWith("<!--", open)) {
      const close = html.indexOf("-->", open + 4);
      const end = close < 0 ? html.length : close + 3;
      if (stack.length === 0) nodes.push({ raw: html.slice(open, end), name: "#comment", inner: "", opening: "" });
      at = end;
      continue;
    }
    const end = tagEnd(html, open);
    if (end < 0) {
      if (stack.length === 0) nodes.push(textNode(html.slice(open)));
      at = html.length;
      break;
    }
    const opening = html.slice(open, end + 1);
    const closing = /^<\s*\//.test(opening);
    const name = tagName(opening);
    const alone = VOID.has(name) || /\/\s*>$/.test(opening) || opening.startsWith("<!") || opening.startsWith("<?");
    if (!closing && stack.length === 0) {
      rootStart = open;
      rootOpeningEnd = end + 1;
      rootName = name;
    }
    if (closing) {
      if (stack.length > 0) stack.pop();
      if (stack.length === 0) {
        nodes.push({ raw: html.slice(rootStart, end + 1), name: rootName, inner: html.slice(rootOpeningEnd, open), opening: html.slice(rootStart, rootOpeningEnd) });
      }
    } else if (alone) {
      if (stack.length === 0) nodes.push({ raw: opening, name, inner: "", opening });
    } else {
      stack.push(name);
    }
    at = end + 1;
  }
  if (at < html.length && stack.length === 0) nodes.push(textNode(html.slice(at)));
  // The input is rendered HTML and therefore balanced. Keeping a malformed tail as text is
  // still safer than dropping it if a caller supplies a partial fragment.
  if (stack.length > 0) nodes.push(textNode(html.slice(rootStart)));
  return nodes;
}

function textNode(raw: string): RootNode {
  return { raw, name: null, inner: raw, opening: "" };
}

function tagEnd(html: string, start: number): number {
  let quote = "";
  for (let at = start + 1; at < html.length; at += 1) {
    const character = html[at]!;
    if (character === '"' || character === "'") {
      if (quote === character) quote = "";
      else if (!quote) quote = character;
    } else if (character === ">" && !quote) return at;
  }
  return -1;
}

function tagName(tag: string): string {
  return /^<\s*\/?\s*([^\s/>]+)/.exec(tag)?.[1]?.toLowerCase() ?? "";
}

function attribute(tag: string, name: string): string | undefined {
  const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const found = new RegExp(`(?:^|\\s)${escaped}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`, "i").exec(tag);
  const value = found?.[1] ?? found?.[2] ?? found?.[3];
  return value ? decodeEntities(value) : undefined;
}

function sameTitle(left: string, right: string): boolean {
  const normal = (value: string): string => value.trim().replace(/\s+/g, " ");
  return normal(left) === normal(right);
}

function plainText(html: string): string {
  return decodeEntities(html.replace(/<!--[^]*?-->/g, "").replace(/<[^>]*>/g, " ")).replace(/\s+/g, " ").trim();
}

function decodeEntities(text: string): string {
  const named: Record<string, string> = { amp: "&", apos: "'", gt: ">", lt: "<", nbsp: " ", quot: '"' };
  return text.replace(/&(?:#(\d+)|#x([0-9a-f]+)|([a-z]+));/gi, (whole, decimal: string | undefined, hex: string | undefined, name: string | undefined) => {
    if (decimal || hex) {
      const point = Number.parseInt(decimal ?? hex ?? "", decimal ? 10 : 16);
      return Number.isSafeInteger(point) && point > 0 && point <= 0x10ffff ? String.fromCodePoint(point) : whole;
    }
    return named[name?.toLowerCase() ?? ""] ?? whole;
  });
}
