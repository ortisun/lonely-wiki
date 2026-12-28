// The two languages of the screens. The English sentence is the key: a screen writes
// `t("Recent changes")`, and `words.pt.ts` holds the Portuguese of each one. The language is
// decided once, when the page loads, and changing it loads the page again, so `t` is a plain
// function and no screen has to listen. The rules are in docs/design.md, "Two languages".
import { Fragment, type ReactNode, createElement } from "react";

import { PT } from "./words.pt.ts";

export type Language = "en" | "pt";

interface LanguageInfo {
  /** The name of the language in the language itself, for the switch. */
  name: string;
  /** What the page says it is written in. */
  tag: string;
  /** How dates and numbers are written. */
  locale: string;
  /** The sentences of the screens in this language. English has none: its sentences are the keys. */
  dictionary: Readonly<Record<string, string>> | null;
}

const LANGUAGES: Readonly<Record<Language, LanguageInfo>> = {
  en: { name: "English", tag: "en", locale: "en-US", dictionary: null },
  pt: { name: "Português", tag: "pt-BR", locale: "pt-BR", dictionary: PT },
};

const known = (value: string | null | undefined): value is Language => typeof value === "string" && Object.hasOwn(LANGUAGES, value);

const KEY = "lonely-wiki-language";

function chosen(): Language | null {
  try {
    const value = localStorage.getItem(KEY);
    return known(value) ? value : null;
  } catch {
    // A browser that refuses its storage still gets the language it asks for.
    return null;
  }
}

/** The first language the browser asks for, when the screens speak it: `pt-BR` and `pt-PT` are both `pt`. */
function asked(): Language {
  const first = (navigator.languages?.[0] ?? navigator.language ?? "").toLowerCase().split("-")[0];
  return known(first) ? first : "en";
}

/** The language of the screens: the one chosen here before, or else the first one the browser asks for. */
export const language: Language = chosen() ?? asked();

/** The locale of the dates and the numbers. */
export const locale: string = LANGUAGES[language].locale;

/** Every language of the screens, each with its own name, for the switch. */
export const languages: readonly { code: Language; name: string; tag: string }[] =
  (Object.keys(LANGUAGES) as Language[]).map((code) => ({ code, name: LANGUAGES[code].name, tag: LANGUAGES[code].tag }));

document.documentElement.lang = LANGUAGES[language].tag;

/** Keep the choice and load the page again in it. */
export function setLanguage(next: Language): void {
  if (next === language) return;
  try {
    localStorage.setItem(KEY, next);
  } catch {
    // Without storage the page would come back in the same language.
    return;
  }
  location.reload();
}

type Values = Readonly<Record<string, string | number>>;

/** What `rich` puts in a sentence: an element for `{name}`, or a function that wraps the words inside `<name>…</name>`. */
export type RichValues = Readonly<Record<string, ReactNode | ((inside: ReactNode) => ReactNode)>>;

/**
 * Two meanings of one English word get two keys: a note after a bar tells them apart, as in
 * `Change|verb`. The note is never shown.
 */
const NOTE = /\|[a-z][a-z ]*$/;

/** The sentence in the language of the screens, before its placeholders are filled. */
function sentence(english: string): string {
  const { dictionary } = LANGUAGES[language];
  return dictionary && Object.hasOwn(dictionary, english) ? (dictionary[english] as string) : english.replace(NOTE, "");
}

/**
 * A sentence in the language of the screens. `{name}` is filled from `values`:
 * `t("Loading {path}…", { path })`.
 */
export function t(english: string, values?: Values): string {
  const said = sentence(english);
  if (!values) return said;
  return said.replace(/\{(\w+)\}/g, (whole, name: string) => (Object.hasOwn(values, name) ? String(values[name]) : whole));
}

const rules = new Intl.PluralRules(locale);

/**
 * A sentence that counts. The language decides which numbers are one: in Portuguese zero is.
 * `{count}` is filled with the number: `plural(3, "{count} document", "{count} documents")`.
 */
export function plural(count: number, one: string, other: string, values?: Values): string {
  return t(rules.select(count) === "one" ? one : other, { ...values, count });
}

const PART = /\{(\w+)\}|<(\w+)>(.*?)<\/\2>/gs;

function parts(said: string, values: RichValues): ReactNode[] {
  const found: ReactNode[] = [];
  let from = 0;
  for (const match of said.matchAll(PART)) {
    const [whole, placeholder, tag, inside = ""] = match;
    if (match.index > from) found.push(said.slice(from, match.index));
    from = match.index + whole.length;
    if (placeholder) {
      const value = Object.hasOwn(values, placeholder) ? values[placeholder] : whole;
      found.push(typeof value === "function" ? value(null) : value);
    } else {
      const wrap = values[tag as string];
      const words = createElement(Fragment, null, ...parts(inside, values));
      found.push(typeof wrap === "function" ? wrap(words) : words);
    }
  }
  if (from < said.length) found.push(said.slice(from));
  return found;
}

/**
 * A sentence with an element inside, as one entry, so that each language orders it as it
 * needs. `{name}` takes an element, and `<name>words</name>` gives the words to a function:
 *
 *     rich("Nothing is at {path}.", { path: <code>{path}</code> })
 *     rich("The wiki is empty. <link>Write the first page</link>.", { link: (words) => <a href="/new">{words}</a> })
 */
export function rich(english: string, values: RichValues): ReactNode {
  return createElement(Fragment, null, ...parts(sentence(english), values));
}
