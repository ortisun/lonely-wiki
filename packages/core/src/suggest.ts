// What a page could gain while it is written, found in its text alone: the words that name
// another document and are not a link yet, and the places that a reader would stumble on.
// No model reads the text: each finding is a rule that a person can check. This file runs in
// the browser, at every pause of the person who writes, so it reads no file and parses no YAML.
import type { Kind } from "./kinds.ts";
import { Resolver, fold, parseWikiLink } from "./links.ts";
import { FRONT_MATTER } from "./review.ts";

/** A document as the suggestions know it. */
export interface Named {
  path: string;
  title: string;
  kind: Kind;
}

/** Words of the text that name a document, from `from` to `to`, and the link that would replace them. */
export interface Mention {
  from: number;
  to: number;
  words: string;
  path: string;
  title: string;
  link: string;
}

export type AdviceKind =
  | "same-title" | "no-opening" | "long-sentence" | "long-paragraph" | "repeated-word"
  | "left-for-later" | "heading-skips" | "picture-without-words" | "names-nothing";

/** A place of the text that could be better, and the words that show it. */
export interface Advice {
  kind: AdviceKind;
  from: number;
  to: number;
  words: string;
  /** The other document, when the advice is about one. */
  other?: string;
}

/** A name shorter than this is too often a common word. */
const LEAST_NAME = 4;
/** More words than this, and a reader loses the start of the sentence before its end. */
export const MOST_SENTENCE = 40;
/** More words than this, and a paragraph is a wall that nobody scans. */
export const MOST_PARAGRAPH = 150;

/** What stands in the place of text that is not prose: not a space, so two words around it do not become neighbors. */
const GONE = "\u0000";
const gone = (text: string): string => text.replace(/[^\n]/g, GONE);

/** The text with its properties and its code struck out, where `[[x]]` is an example and not a link. */
function withoutCode(content: string): string {
  return content.replace(FRONT_MATTER, gone)
    .replace(/^( {0,3})(`{3,}|~{3,})[^\n]*\n[\s\S]*?(?:^ {0,3}\2[`~]*[ \t]*$|$(?![\s\S]))/gm, gone)
    .replace(/(`+)(?!`)[\s\S]*?[^`]\1(?!`)/g, gone);
}

/**
 * The text with everything that is not prose struck out, each character in its place: the
 * properties, code, formulas, links, pictures, addresses, tags of HTML and the notes at the foot. With `headings`,
 * the headings too.
 */
function prose(content: string, headings: boolean): string {
  let text = withoutCode(content)
    // A note at the foot cites a work in the words of its authors: they are not the words of the page.
    .replace(/^\[\^[^\]\n]+\]:[^\n]*/gm, gone)
    .replace(/\[\^[^\]\n]+\]/g, gone)
    .replace(/\$\$[\s\S]*?\$\$/g, gone)
    .replace(/\$[^$\n]+\$/g, gone)
    .replace(/!?\[\[[^[\]\n]+\]\]/g, gone)
    .replace(/!?\[[^\]\n]*\]\([^)\n]*\)/g, gone)
    .replace(/<[^>\n]+>/g, gone)
    .replace(/\b(?:https?:\/\/|www\.)\S+/g, gone);
  if (headings) text = text.replace(/^ {0,3}#{1,6}[ \t][^\n]*/gm, gone);
  return text;
}

const isWord = (character: string | undefined): boolean => character !== undefined && /[\p{L}\p{N}_]/u.test(character);

/** A text without accents and in lower case, with the place of each of its characters in the original. */
function folded(text: string): { text: string; at: number[] } {
  let out = "";
  const at: number[] = [];
  for (let index = 0; index < text.length; index += 1) {
    const one = fold(text[index] as string);
    for (const character of one) {
      out += character;
      at.push(index);
    }
  }
  at.push(text.length);
  return { text: out, at };
}

const nameOfPath = (path: string): string => path.slice(path.lastIndexOf("/") + 1).replace(/\.md$/i, "");
const isTemplate = (path: string): boolean => fold(path).startsWith("templates/");

/**
 * The words of a page that name another document and are not a link: the first place of
 * each document, the longest name first. A document that the page already links to is left,
 * since the first mention is the one that carries the link. So are a name that two documents
 * have, a template, a name of fewer than four letters, and the page itself.
 */
export function mentions(content: string, documents: readonly Named[], path: string): Mention[] {
  const resolver = new Resolver(documents.map((one, id) => ({ id, path: one.path, title: one.title })));
  const self = fold(path);
  const linked = new Set<number>();
  for (const match of withoutCode(content).matchAll(/!?\[\[([^[\]\n]+)\]\]/g)) {
    const id = resolver.resolve(parseWikiLink(match[1] ?? "")?.target ?? "", path);
    if (id !== null) linked.add(id);
  }
  // Every name that finds one document, and only it.
  const names: { name: string; id: number }[] = [];
  documents.forEach((one, id) => {
    if (fold(one.path) === self || isTemplate(one.path) || linked.has(id)) return;
    for (const name of new Set([one.title, nameOfPath(one.path)])) {
      const key = fold(name).trim();
      if (key.length >= LEAST_NAME && /\p{L}/u.test(key) && resolver.resolve(name, path) === id) names.push({ name: key, id });
    }
  });
  names.sort((a, b) => b.name.length - a.name.length);

  const { text, at } = folded(prose(content, true));
  const taken: [number, number][] = [];
  const found = new Map<number, Mention>();
  for (const { name, id } of names) {
    if (found.has(id)) continue;
    for (let start = text.indexOf(name); start >= 0; start = text.indexOf(name, start + 1)) {
      const end = start + name.length;
      if (isWord(text[start - 1]) || isWord(text[end]) || taken.some(([from, to]) => start < to && end > from)) continue;
      const [from, to] = [at[start] as number, at[end] as number];
      const words = content.slice(from, to);
      const { title, path: target } = documents[id] as Named;
      // The shortest target that finds the document: its title, else the name of its file, else its path.
      const named = [title, nameOfPath(target)].find((candidate) => fold(candidate) === name && resolver.resolve(candidate, path) === id)
        ?? [title, nameOfPath(target)].find((candidate) => resolver.resolve(candidate, path) === id) ?? target;
      found.set(id, { from, to, words, path: target, title, link: words === named ? `[[${named}]]` : `[[${named}|${words}]]` });
      taken.push([start, end]);
      break;
    }
  }
  return [...found.values()].sort((a, b) => a.from - b.from);
}

const WORD = /\p{L}[\p{L}\p{N}'’-]*/gu;
const count = (text: string): number => text.match(WORD)?.length ?? 0;
const start = (text: string, most: number): string => {
  const words = text.match(WORD) ?? [];
  return words.length > most ? `${words.slice(0, most).join(" ")}…` : text.trim();
};

/** The title that a page gives itself: in its properties, else its first heading. */
function titleOf(content: string): string {
  const properties = FRONT_MATTER.exec(content)?.[1] ?? "";
  const named = /^title:[ \t]*(.+?)[ \t]*$/m.exec(properties)?.[1]?.replace(/^(["'])(.*)\1$/, "$2").trim();
  return named || (/^#[ \t]+(.+?)[ \t]*#*$/m.exec(prose(content, false))?.[1] ?? "").trim();
}

/**
 * The places of a page that a reader would stumble on, in the order of the text. Each one is
 * a rule with a number or a fact behind it, never a taste:
 *
 * *   `same-title`: another document has the title of this page, so two pages hold one subject.
 * *   `no-opening`: the page has sections and no words before the first, so a reader who
 *     arrives from a search does not learn what the page is about.
 * *   `long-sentence` and `long-paragraph`: more than {@link MOST_SENTENCE} words in a
 *     sentence, or {@link MOST_PARAGRAPH} in a paragraph.
 * *   `repeated-word`: a word written twice in a row.
 * *   `left-for-later`: `TODO`, `TBD`, `FIXME` or `???` left in the text.
 * *   `heading-skips`: a heading two levels below the one before it.
 * *   `picture-without-words`: a picture with no description for who cannot see it.
 * *   `names-nothing`: a link to a document that nobody wrote.
 */
export function advice(content: string, documents: readonly Named[], path: string): Advice[] {
  const found: Advice[] = [];
  const add = (kind: AdviceKind, from: number, to: number, words: string, other?: string): void => {
    found.push({ kind, from, to, words, ...(other === undefined ? {} : { other }) });
  };
  const self = fold(path);
  const title = titleOf(content);
  if (title) {
    const twin = documents.find((one) => fold(one.path) !== self && !isTemplate(one.path) && one.kind === "page" && fold(one.title) === fold(title));
    if (twin) add("same-title", 0, 0, title, twin.path);
  }

  const kept = prose(content, false);
  const text = prose(content, true);

  // Headings: an opening before the first section, and no level skipped.
  const headings = [...kept.matchAll(/^ {0,3}(#{1,6})[ \t]+[^\n]*/gm)].map((match) => ({ level: (match[1] as string).length, from: match.index, words: match[0].trim() }));
  const sections = headings.filter(({ level }) => level === 2);
  const first = sections[0];
  if (first && sections.length >= 2 && count(text.slice(0, first.from)) === 0) add("no-opening", first.from, first.from + first.words.length, first.words);
  headings.forEach(({ level, from, words }, index) => {
    const before = headings[index - 1];
    if (before && level > before.level + 1) add("heading-skips", from, from + words.length, words);
  });

  // Paragraphs and their sentences. A list, a table and a quotation are scanned by their shape.
  for (const block of text.matchAll(/[^\n]+(?:\n[^\n]+)*/g)) {
    const paragraph = block[0];
    if (/^\s*(?:[-*+]|\d+[.)]|\||>)\s?/m.test(paragraph) && paragraph.split("\n").every((line) => /^\s*(?:[-*+]|\d+[.)]|\||>| {2,})/.test(line))) continue;
    if (count(paragraph) > MOST_PARAGRAPH) add("long-paragraph", block.index, block.index + paragraph.length, start(paragraph, 6));
    for (const sentence of paragraph.matchAll(/[^.!?]+(?:[.!?]+(?=\s|$)|$)|[.!?]+/g)) {
      if (count(sentence[0]) > MOST_SENTENCE) {
        const lead = sentence[0].length - sentence[0].trimStart().length;
        add("long-sentence", block.index + sentence.index + lead, block.index + sentence.index + sentence[0].length, start(sentence[0], 6));
      }
    }
  }

  for (const match of text.matchAll(/(?<![\p{L}\p{N}])(\p{L}{2,})[ \t]+\1(?![\p{L}\p{N}])/giu)) add("repeated-word", match.index, match.index + match[0].length, match[0]);
  for (const match of text.matchAll(/\b(?:TODO|TBD|FIXME)\b|\?{3,}/g)) add("left-for-later", match.index, match.index + match[0].length, match[0]);

  // A picture and a link are not prose, so they are read in the text without code.
  const noCode = withoutCode(content);
  for (const match of noCode.matchAll(/!\[\s*\]\([^)\n]*\)/g)) add("picture-without-words", match.index, match.index + match[0].length, match[0]);
  const resolver = new Resolver(documents.map((one, id) => ({ id, path: one.path, title: one.title })));
  for (const match of noCode.matchAll(/!?\[\[([^[\]\n]+)\]\]/g)) {
    const target = parseWikiLink(match[1] ?? "")?.target;
    if (target && resolver.resolve(target, path) === null) add("names-nothing", match.index, match.index + match[0].length, target);
  }
  return found.sort((a, b) => a.from - b.from);
}

/**
 * The paragraph where the cursor is, without the properties of the page: what the person
 * writes now. With the cursor between two paragraphs, the one before it; with the cursor in
 * the properties, the first.
 */
export function paragraphAt(content: string, cursor: number): string {
  const top = FRONT_MATTER.exec(content)?.[0].length ?? 0;
  const body = content.slice(top);
  const at = Math.max(0, Math.min(cursor, content.length) - top);
  let last = "";
  for (const block of body.matchAll(/[^\n]+(?:\n[^\n]+)*/g)) {
    if (block.index > at) return last || block[0];
    last = block[0];
    if (at <= block.index + block[0].length) return last;
  }
  return last;
}
