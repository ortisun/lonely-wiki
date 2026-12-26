// The two languages of the screens: what `t`, `plural` and `rich` answer, how the language is
// chosen, and that every sentence the screens say has its Portuguese.
import { readFileSync, readdirSync } from "node:fs";
import { join, relative } from "node:path";

import { KINDS } from "@lonely-wiki/core/kinds";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";

import { PT } from "../src/words.pt.ts";

type Words = typeof import("../src/words.ts");

/** Every dictionary of the screens. A third language adds its own here, and is held to the same rules. */
const DICTIONARIES: Readonly<Record<string, Readonly<Record<string, string>>>> = { Portuguese: PT };

/** Load the module as a browser would, with a stored choice and the languages it asks for. */
async function load(options: { stored?: string | null; languages?: readonly string[]; storage?: "refuses" } = {}): Promise<{ words: Words; store: Map<string, string>; page: { lang: string }; reload: ReturnType<typeof vi.fn> }> {
  const store = new Map<string, string>();
  if (options.stored) store.set("lonely-wiki-language", options.stored);
  const page = { lang: "" };
  const reload = vi.fn();
  const refuse = (): never => { throw new Error("The storage is closed."); };
  vi.stubGlobal("localStorage", options.storage === "refuses" ? { getItem: refuse, setItem: refuse } : {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => void store.set(key, value),
  });
  vi.stubGlobal("navigator", { languages: options.languages ?? ["en-US"] });
  vi.stubGlobal("document", { documentElement: page });
  vi.stubGlobal("location", { reload });
  vi.resetModules();
  return { words: await import("../src/words.ts"), store, page, reload };
}

afterEach(() => vi.unstubAllGlobals());

describe("the language of the screens", () => {
  it("is the one the browser asks for first", async () => {
    expect((await load({ languages: ["pt-BR", "en"] })).words.language).toBe("pt");
    expect((await load({ languages: ["pt-PT"] })).words.language).toBe("pt");
    expect((await load({ languages: ["en-GB", "pt-BR"] })).words.language).toBe("en");
    expect((await load({ languages: ["de"] })).words.language).toBe("en");
    expect((await load({ languages: [] })).words.language).toBe("en");
    expect((await load({ languages: ["ptx"] })).words.language).toBe("en");
  });

  it("is the one chosen before, whatever the browser asks for", async () => {
    expect((await load({ stored: "en", languages: ["pt-BR"] })).words.language).toBe("en");
    expect((await load({ stored: "pt", languages: ["en-US"] })).words.language).toBe("pt");
    expect((await load({ stored: "klingon", languages: ["pt-BR"] })).words.language).toBe("pt");
  });

  it("tells the page and the dates", async () => {
    const portuguese = await load({ languages: ["pt-BR"] });
    expect(portuguese.page.lang).toBe("pt-BR");
    expect(portuguese.words.locale).toBe("pt-BR");
    const english = await load();
    expect(english.page.lang).toBe("en");
    expect(english.words.locale).toBe("en-US");
  });

  it("keeps the choice and loads the page again", async () => {
    const { words, store, reload } = await load();
    words.setLanguage("pt");
    expect(store.get("lonely-wiki-language")).toBe("pt");
    expect(reload).toHaveBeenCalledOnce();
    expect((await load({ stored: store.get("lonely-wiki-language") })).words.language).toBe("pt");
  });

  it("names each language in the language itself", async () => {
    expect((await load()).words.languages).toEqual([{ code: "en", name: "English", tag: "en" }, { code: "pt", name: "Português", tag: "pt-BR" }]);
  });

  it("does nothing when the language is already the one", async () => {
    const { words, store, reload } = await load();
    words.setLanguage("en");
    expect(store.size).toBe(0);
    expect(reload).not.toHaveBeenCalled();
  });

  it("follows the browser when the storage refuses", async () => {
    const { words, reload } = await load({ storage: "refuses", languages: ["pt-BR"] });
    expect(words.language).toBe("pt");
    words.setLanguage("en");
    expect(reload).not.toHaveBeenCalled();
  });
});

describe("t", () => {
  it("answers the sentence itself in English", async () => {
    const { t } = (await load()).words;
    expect(t("Recent changes")).toBe("Recent changes");
    expect(t("Loading {path}…", { path: "payments/Refund.md" })).toBe("Loading payments/Refund.md…");
  });

  it("answers the entry of the dictionary in Portuguese", async () => {
    const { t } = (await load({ languages: ["pt-BR"] })).words;
    expect(t("Recent changes")).toBe("Mudanças recentes");
    expect(t("Loading {path}…", { path: "payments/Refund.md" })).toBe("Carregando payments/Refund.md…");
  });

  it("fills a placeholder each time it appears, and leaves one without a value", async () => {
    const { t } = (await load()).words;
    expect(t("{name} and {name}, {other}", { name: "Ana" })).toBe("Ana and Ana, {other}");
    expect(t("{count} waiting", { count: 0 })).toBe("0 waiting");
  });

  it("answers the English when a sentence has no entry, and knows no entry by inheritance", async () => {
    const { t } = (await load({ languages: ["pt-BR"] })).words;
    expect(t("A sentence nobody translated")).toBe("A sentence nobody translated");
    expect(t("constructor")).toBe("constructor");
    expect(t("toString")).toBe("toString");
  });

  it("never shows the note that tells two meanings apart", async () => {
    expect((await load()).words.t("Change|verb")).toBe("Change");
    const { t } = (await load({ languages: ["pt-BR"] })).words;
    expect(t("Change|verb")).toBe(PT["Change|verb"]);
    expect(t("Change")).toBe(PT.Change);
    expect(t("Change|verb")).not.toBe(t("Change"));
    expect(t("Unknown|note")).toBe("Unknown");
  });
});

describe("plural", () => {
  it("counts as English does", async () => {
    const { plural } = (await load()).words;
    const said = (count: number) => plural(count, "{count} document", "{count} documents");
    expect([0, 1, 2, 11].map(said)).toEqual(["0 documents", "1 document", "2 documents", "11 documents"]);
  });

  it("counts as Portuguese does, where zero is one", async () => {
    const { plural } = (await load({ languages: ["pt-BR"] })).words;
    const said = (count: number) => plural(count, "{count} document", "{count} documents");
    expect([0, 1, 2, 11].map(said)).toEqual(["0 documento", "1 documento", "2 documentos", "11 documentos"]);
  });

  it("fills the other values too", async () => {
    const { plural } = (await load()).words;
    expect(plural(1, "{count} page of {name}", "{count} pages of {name}", { name: "Ana" })).toBe("1 page of Ana");
    expect(plural(3, "{count} page of {name}", "{count} pages of {name}", { name: "Ana" })).toBe("3 pages of Ana");
  });
});

describe("rich", () => {
  const link = (words: unknown) => createElement("a", { href: "/new" }, words as string);

  it("puts an element where its name is", async () => {
    const { rich } = (await load()).words;
    expect(renderToStaticMarkup(rich("Nothing is at {path}.", { path: createElement("code", null, "a.md") }))).toBe("Nothing is at <code>a.md</code>.");
  });

  it("gives the words between two tags to a function", async () => {
    const { rich } = (await load()).words;
    expect(renderToStaticMarkup(rich("The wiki is empty. <link>Write the first page</link>.", { link })))
      .toBe('The wiki is empty. <a href="/new">Write the first page</a>.');
  });

  it("says the whole sentence in Portuguese, in the order of Portuguese", async () => {
    const { rich } = (await load({ languages: ["pt-BR"] })).words;
    expect(renderToStaticMarkup(rich("The wiki is empty. <link>Write the first page</link>.", { link })))
      .toBe(`${PT["The wiki is empty. <link>Write the first page</link>."]}`.replace("<link>", '<a href="/new">').replace("</link>", "</a>"));
    expect(renderToStaticMarkup(rich("Nothing is at {path}.", { path: createElement("code", null, "a.md") })))
      .toBe(`${PT["Nothing is at {path}."]}`.replace("{path}", "<code>a.md</code>"));
  });

  it("fills a name inside the tags, and text is never read as HTML", async () => {
    const { rich } = (await load()).words;
    const said = rich("<strong>{author} changed this,</strong> in {place}.", {
      author: "<Ana>", place: "the same place", strong: (words) => createElement("strong", null, words),
    });
    expect(renderToStaticMarkup(said)).toBe("<strong>&lt;Ana&gt; changed this,</strong> in the same place.");
  });

  it("leaves a name without a value as it is written", async () => {
    const { rich } = (await load()).words;
    expect(renderToStaticMarkup(rich("{who} wrote <b>this</b>", {}))).toBe("{who} wrote this");
  });
});

// What follows reads the source of the screens, so a sentence cannot arrive without its Portuguese.

const SOURCE = join(import.meta.dirname, "../src");
const OWN = new Set(["words.ts", "words.pt.ts"]);

function sourceFiles(folder: string = SOURCE): string[] {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) return sourceFiles(path);
    return /\.tsx?$/.test(entry.name) && !OWN.has(relative(SOURCE, path)) ? [path] : [];
  });
}

/** The first arguments of a call, as they are written, starting after its opening parenthesis. */
function writtenArguments(source: string, from: number, most: number): string[] {
  const found: string[] = [];
  let depth = 0;
  let start = from;
  for (let at = from; at < source.length && found.length < most; at++) {
    const char = source[at] as string;
    if (char === '"' || char === "'" || char === "`") {
      // A string: go to the quote that closes it. None of the first arguments holds `${`.
      for (at++; at < source.length && source[at] !== char; at++) if (source[at] === "\\") at++;
    } else if ("([{".includes(char)) depth++;
    else if (depth > 0 && ")]}".includes(char)) depth--;
    else if (depth === 0 && (char === "," || char === ")")) {
      found.push(source.slice(start, at).trim());
      if (char === ")") break;
      start = at + 1;
    }
  }
  return found;
}

interface Use { key: string; where: string }

/** Every sentence that the screens pass to `t`, `rich` and `plural`, and every argument that is not a plain sentence. */
function sentencesOfTheScreens(): { uses: Use[]; unreadable: string[] } {
  const uses: Use[] = [];
  const unreadable: string[] = [];
  for (const file of sourceFiles()) {
    const source = readFileSync(file, "utf8");
    for (const match of source.matchAll(/(?<![\w.$])(t|rich|plural)\(/g)) {
      const name = match[1] as string;
      const where = `${relative(SOURCE, file)}:${source.slice(0, match.index).split("\n").length}`;
      const written = writtenArguments(source, match.index + match[0].length, name === "plural" ? 3 : 1);
      for (const argument of name === "plural" ? written.slice(1) : written) {
        if (/^"(?:[^"\\]|\\.)*"$/.test(argument)) uses.push({ key: JSON.parse(argument) as string, where });
        else unreadable.push(`${where}: ${name}(… ${argument} …)`);
      }
      if (written.length < (name === "plural" ? 3 : 1)) unreadable.push(`${where}: ${name}() has too few arguments`);
    }
  }
  return { uses, unreadable };
}

/** The names a sentence leaves open: `{name}` and `<name>`. */
const names = (sentence: string): string[] => [...new Set([...sentence.matchAll(/\{\w+\}|<\w+>|<\/\w+>/g)].map((match) => match[0]))].sort();

describe("the sentences of the screens", () => {
  const { uses, unreadable } = sentencesOfTheScreens();
  const used = new Set(uses.map((use) => use.key));

  it("are found by this test", () => {
    expect(uses.length).toBeGreaterThan(300);
    expect(used).toContain("Recent changes");
    expect(used).toContain("{count} documents");
    expect(used).toContain("The wiki is empty. <link>Write the first page</link>.");
  });

  it("are written where they are said, between double quotes", () => {
    expect(unreadable).toEqual([]);
  });

  for (const [language, dictionary] of Object.entries(DICTIONARIES)) {
    it(`each have their ${language}`, () => {
      expect(uses.filter((use) => !Object.hasOwn(dictionary, use.key)).map((use) => `${use.where}: ${JSON.stringify(use.key)}`)).toEqual([]);
    });

    it(`are the only entries of the dictionary of ${language}`, () => {
      expect(Object.keys(dictionary).filter((key) => !used.has(key))).toEqual([]);
    });

    it(`leave open in ${language} the same names as in English`, () => {
      const different = Object.entries(dictionary).filter(([key, said]) => names(key).join() !== names(said).join());
      expect(different.map(([key, said]) => `${key} => ${said}`)).toEqual([]);
    });

    it(`say something in ${language}`, () => {
      expect(Object.entries(dictionary).filter(([, said]) => !said.trim()).map(([key]) => key)).toEqual([]);
    });
  }

  it("say one word for one thing in Portuguese: to embed is embutir", () => {
    const embeds = Object.entries(PT).filter(([key]) => /\bembed/i.test(key));
    expect(embeds.length).toBeGreaterThan(10);
    expect(embeds.filter(([, said]) => !/embut/i.test(said)).map(([key, said]) => `${key} => ${said}`)).toEqual([]);
    expect(Object.entries(PT).filter(([, said]) => /incorpor/i.test(said)).map(([key, said]) => `${key} => ${said}`)).toEqual([]);
  });

  it("include the name of every kind of document, as the core spells it", async () => {
    expect(KINDS.map((kind) => kind.label).filter((label) => !used.has(label))).toEqual([]);
    await load();
    const english = await import("../src/kind-names.ts");
    expect(KINDS.map((kind) => english.kindName(kind.kind))).toEqual(KINDS.map((kind) => kind.label));
    await load({ languages: ["pt-BR"] });
    const portuguese = await import("../src/kind-names.ts");
    expect(KINDS.map((kind) => portuguese.kindName(kind.kind))).toEqual(KINDS.map((kind) => PT[kind.label]));
    expect(["owner", "editor", "proposer", "reader", "someone"].map(portuguese.roleName)).toEqual(["dono", "editor", "proponente", "leitor", "someone"]);
    expect(["links", "embeds", "draws", "depends-on", "toString"].map(portuguese.relationName)).toEqual(["Aponta", "Embute", "Desenha", "Depends on", "ToString"]);
  });
});
