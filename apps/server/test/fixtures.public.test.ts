// The cases that the TypeScript of this server and the Rust of `crates/server` must answer in
// the same way for `public`: what a public wiki gives to whoever runs no script. They are in
// `fixtures/server/public.json`, and `crates/server/tests/public.rs` reads the same file.
//
// Four lists. `texts` is a value and what `text` makes of it for HTML and XML. `languages` is
// the header `Accept-Language` of a browser and the language that `languageOf` reads in it.
// `days` is a moment and the day that Node writes for it in each language, in UTC. `steps` is a
// wiki that lives: people get access, write every kind of document through `wiki.ts` as it is,
// with titles, paths and names made to break out of the page, and then the file keeps the rows
// that the wiki wrote and, for every address that a crawler asks, the bytes that this server
// answered. The Rust puts the same rows in its database and must answer the same bytes.
//
// The page of the screens is `apps/web/index.html`, as `public.test.ts` uses it, and not the
// built `apps/web/dist/index.html`, whose names change with every build. The file holds it.
//
// A day is written in the time zone of the machine, so this file sets UTC before anything
// else, which is the clock of a server in a container. The moments of the wiki are written
// again after it lived, a few weeks apart and at every hour, so that the file does not change
// with the day it is written on.
//
// The TypeScript is the specification while both exist, and it writes the file. After a change
// to `public.ts` on purpose, write it again and read the difference:
//
//     UPDATE_FIXTURES=1 pnpm vitest run apps/server/test/fixtures.public.test.ts
//
// `SERVER_FIXTURES=/another/folder` writes and reads it somewhere else: the Rust tests read the
// same variable.
process.env.TZ = "UTC";

import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fold } from "@lonely-wiki/core";
import { describe, expect, it } from "vitest";

import { createApp } from "../src/app.ts";
import { type Db, openDb } from "../src/db.ts";
import { type Principal, Principals } from "../src/principals.ts";
import { languageOf, text } from "../src/public.ts";
import { Stories } from "../src/stories.ts";
import { type EditInput, Wiki } from "../src/wiki.ts";

const root = join(import.meta.dirname, "../../..");
const folder = process.env.SERVER_FIXTURES ?? join(root, "fixtures/server");
const file = join(folder, "public.json");
const update = process.env.UPDATE_FIXTURES === "1";
const utc = new Date(2026, 0, 1).getTimezoneOffset() === 0 && new Date(2026, 6, 1).getTimezoneOffset() === 0;

const BASE = "http://wiki.test";
const ADDRESS = "https://wiki.example.com";
const SHELL = readFileSync(join(root, "apps/web/index.html"), "utf8");
const PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const PDF = Buffer.from("%PDF-1.7\n%%EOF\n", "latin1").toString("base64");
const base64 = (words: string): string => Buffer.from(words).toString("base64");

interface Asked { path: string; accept: string | null; status: number; type: string | null; cache: string | null; vary: string | null; robots: string | null; body: string | null }
type Step =
  | { access: { name: string; kind: "person" | "agent"; role: string; email: string | null; publish_under: string[] }; id: number }
  | { rows: Record<string, unknown[]> }
  | { close: { folder: string; readers: number[] } }
  | { public: boolean }
  | { ask: Asked[] };
interface Fixture {
  about: string;
  shell: string;
  address: string;
  texts: { value: string; text: string }[];
  languages: { accept: string | null; language: string }[];
  days: { at: string; en: string; pt: string }[];
  steps: Step[];
}

// ---------------------------------------------------------------------------------------------
// The values, the headers and the days

const VALUES = [
  "", "plain words", "Fees & taxes", "1 < 2 > 0", "\"double\" and 'single'", "&amp; &lt; &#39; &quot;", "</title><script>alert(1)</script>", "\"><script>alert(1)</script>",
  "</script><script>alert(1)</script>", "' onmouseover='alert(1)", "\" onfocus=\"alert(1)\" autofocus=\"", "<!-- a comment -->", "<![CDATA[ x ]]>", "]]>", "<?xml version=\"1.0\"?>", "&", "&&&", "<<<>>>",
  // What XML refuses is left out: the control characters, and the two that are no character.
  "a\u0000b", "a\u0001b\u0002c\u0008d", "tab\there", "line\nfeed", "carriage\rreturn", "a\u000bb\u000cc", "a\u000eb\u001fc", "a\u007fb", "a\u0080b\u009fc", "a\u0085b", "a\u00a0b",
  "a\u2028b\u2029c", "a\ufeffb", "a\ufffdb", "a\ufffeb\uffffc", "a\ud7ffb\ue000c", "\u{10000}\u{10ffff}", "\u{1f600} \u{1f468}\u200d\u{1f469}\u200d\u{1f467}", "\u{1fffe}\u{1ffff}", "é ç ã ñ ü İ ß", "日本語 العربية עברית",
  "{who} and {when}", "$& $1 $` $' $$", "\\ / : * ? | # ^ [ ]", "`code` and ~tilde~", "%3Cscript%3E", "javascript:alert(1)", " leading and trailing ", "\t\n\r", `${"<".repeat(300)}`, `${"&".repeat(300)}`, `${"\u0001".repeat(50)}x`,
];
const ACCEPTS: (string | null)[] = [
  null, "", "pt", "PT", "Pt-br", "pt-BR", "pt-PT,pt;q=0.9", "pt-BR,pt;q=0.9,en;q=0.8", " pt", "\tpt-BR", "  \t pt;q=0.5", "pt,en", "pt;q=0", "pt_BR", "ptx", "pt1", "pta-BR", "p", "t", "en", "en-US,en;q=0.9", "en-GB,pt;q=0.9",
  "en, pt", "*", "es-419,es;q=0.9,pt;q=0.8", ",pt", ";pt", "pt.", "pt-", "pt ", "pt\u00a0", "\u00a0pt", "ｐｔ", "pT-bR", "fr-CH, fr;q=0.9, pt;q=0.8", "x-pt", "ptpt", "pt*", "PT_", "pt/", "pt+en",
];

function days(): { at: string; en: string; pt: string }[] {
  const en = new Intl.DateTimeFormat("en-US", { dateStyle: "medium", timeZone: "UTC" });
  const pt = new Intl.DateTimeFormat("pt-BR", { dateStyle: "medium", timeZone: "UTC" });
  const found: { at: string; en: string; pt: string }[] = [];
  for (const year of [1970, 1999, 2000, 2024, 2026, 2027, 2100]) {
    for (let month = 0; month < 12; month++) {
      for (const [day, hour, minute] of [[1, 0, 0], [1, 23, 59], [9, 12, 0], [10, 3, 4], [28, 23, 59], [29, 0, 0], [30, 12, 30], [31, 23, 59]] as const) {
        const at = new Date(Date.UTC(year, month, day, hour, minute, 59, 999));
        // The 30th of February is a day of March, which the list has already.
        if (at.getUTCMonth() === month) found.push({ at: at.toISOString(), en: en.format(at), pt: pt.format(at) });
      }
    }
  }
  return found;
}

// ---------------------------------------------------------------------------------------------
// The wiki that lives

const TABLES: Readonly<Record<string, string>> = {
  changes: "select id, status, author_id, message, created_at, decided_by, decided_at, note from changes order by id",
  documents: "select id, path, path_key, kind, title, tags, deleted, current_revision_id from documents order by id",
  revisions: "select id, document_id, change_id, action, path, kind, title, content, created_at from revisions order by id",
  edits: "select id, change_id, action, path, new_path, content, base_revision_id, revision_id from edits order by id",
  settings: "select key, value from settings where key in ('name', 'logo', 'menu') order by key",
};

const STORY = "lcl: 1.0\ndocument: {id: t, title: \"Told </title> & <b>\", language: en}\nmodel: {entities: [{id: a, title: \"Issuer & <acquirer>\"}]}\nviews: [{id: v, kind: mermaid, source: flow.mmd, appearances: [{entity: a, node: issuer}]}]\nstories: [{id: main, scenes: [{id: s, view: v}]}]\n";
const DRAWING = JSON.stringify({ type: "excalidraw", version: 2, elements: [{ id: "a", type: "text", text: "Issuer <b>" }, { id: "b", type: "text", text: "Acquirer & \"co\"" }, { id: "c", type: "rectangle" }] });
const DRAWIO = "<mxfile><diagram name=\"Net &lt;work&gt;\"><mxGraphModel><root><mxCell id=\"0\"/><mxCell id=\"2\" value=\"Card &lt;b&gt;scheme&lt;/b&gt; &amp; bank\" vertex=\"1\"/></root></mxGraphModel></diagram></mxfile>";
const BPMN = "<?xml version=\"1.0\"?><bpmn:definitions xmlns:bpmn=\"http://www.omg.org/spec/BPMN/20100524/MODEL\"><bpmn:process id=\"p\" name=\"Pay &lt;out&gt;\"><bpmn:task id=\"t\" name=\"Authorize &amp; capture\"/></bpmn:process></bpmn:definitions>";
const CLEARING = "---\ntitle: Clearing & settlement\ntags: [money]\n---\n# Clearing & settlement\n\nThe bank sends the <b>files</b> at night. <script>alert(1)</script>\n\n![[card.png]]\n\n![[flow.mmd]]\n\n![[Fees.pdf]]\n\n![[told.lcl]]\n\n![[sketch.excalidraw]]\n\n![[net.drawio]]\n\n![[pay.bpmn]]\n\n![[Home]]\n\n![[nothing here]]\n\n## Later\n\nSee [[Home]] and [[staff/Pay]], and https://example.org/rules.\n\n```mermaid\nflowchart LR\n  x --> y\n```\n\n```js\nconst fee = 1 < 2; // why\n```\n\nThe fee is $f = p \\times 0.01$.[^1]\n\n| a | b |\n|---|---|\n| <i>c</i> | d |\n\n- [ ] one\n- [x] two\n\n[^1]: Of the sale.\n";

const write = (path: string, content: string, base_revision?: number): EditInput => ({ action: "write", path, content, ...(base_revision ? { base_revision } : {}) });

/** The pages whose titles and paths are made to break out of where the server writes them. */
const ODD: [string, string][] = [
  ["odd/Title that closes.md", "---\ntitle: \"</title><script>alert(1)</script>\"\n---\nThe title closes the title.\n"],
  ["odd/Title that opens.md", "---\ntitle: '\"><script>alert(2)</script>'\n---\nThe title closes an attribute.\n"],
  ["odd/Title of script.md", "# </script><script>alert(3)</script>\n\nThe title closes a script.\n"],
  ["odd/Title of lines.md", "---\ntitle: \"a\\u2028b\\u2029c\"\n---\nThe title has the two lines of JavaScript.\n"],
  ["odd/Title of quotes.md", "# 'single' & \"double\" <b>bold</b> &amp; `code`\n\nThe title has every mark.\n"],
  ["odd/Title of marks.md", "# **Bold** and [[Home|a link]] and $x^2$\n\nThe heading is drawn, and the title is its words.\n"],
  ["odd/it's & co.md", "# It's & co\n\nThe path has a quote and an ampersand.\n"],
  ["odd/line\u2028sep.md", "The path has a line of JavaScript, and the page has no title of its own.\n"],
  ["odd/😀 emoji é ção.md", "# 😀 emoji é ção\n\nThe path has what an address escapes.\n"],
  ["odd/100% sure;$&+,=@.md", "# 100%\n\nThe path has what an address keeps.\n"],
  ["odd/{who} {when}.md", "# {who} and {when}\n\nThe title has the places of the byline.\n"],
  ["odd/$& $1 $` $'.md", "# $& $1 $` $' $$\n\nThe title has what a replacement reads.\n"],
  ["odd/Forced.md", "# Forced\n\nIts path is written in the database, since the wiki refuses it.\n"],
  ["odd/Empty.md", ""],
  ["odd/Only a title.md", "# Only a title\n"],
  ["odd/Another title.md", "---\ntitle: The title of the front matter\n---\n\n\n# The heading of the page\n\nThe heading is not the title, so it stays.\n"],
  ["odd/Words first.md", "Words before the heading.\n\n# Words first\n\nThe heading is not the first thing.\n"],
  ["odd/Long.md", `# Long\n\n${"The acquirer retries once, and no more. ".repeat(40)}\n`],
  ["odd/No space.md", `${"😀".repeat(150)}\n`],
  ["odd/One word.md", `# One word\n\n${"x".repeat(300)}\n`],
  ["odd/Raw.md", "# Raw\n\n<div onclick=\"alert(1)\">raw</div>\n\n<img src=x onerror=alert(1)>\n\n[x](javascript:alert(1)) ![[card.png|\" onerror=\"alert(1)]] [[Home|<script>alert(1)</script>]]\n"],
  ["odd/Picture.md", "# Picture\n\nBefore.\n\n![[concepts/card.png]]\n\n![[odd/other.png]]\n"],
  ["odd/other.png", PNG],
  ["odd/empty.mmd", "flowchart LR\n  a --> b\n"],
  ["odd/big.csv", base64(`${"x".repeat(19_999)}😀 after the cut\n`)],
  ["odd/wide.csv", base64(`${"a ".repeat(99)}a😀 after two hundred\n`)],
  ["odd/spaces.txt", base64("  \n\t  \n")],
  ["odd/Report (final) v1.2.ZIP", Buffer.from([0x50, 0x4b, 0x03, 0x04, ...new Array<number>(26).fill(0)]).toString("base64")],
  ["odd/story.lcl.xml", "<story title=\"A story in XML\"><scene title=\"One &amp; two\"/></story>"],
];

class Lived {
  readonly steps: Step[] = [];
  private readonly db: Db;
  private readonly wiki: Wiki;
  private readonly principals: Principals;
  private readonly app: ReturnType<typeof createApp>;

  private constructor(db: Db) {
    this.db = db;
    this.principals = new Principals(db);
    const web = mkdtempSync(join(tmpdir(), "lw-web-"));
    writeFileSync(join(web, "index.html"), SHELL);
    this.wiki = new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
    this.app = createApp({ wiki: this.wiki, principals: this.principals, web, address: ADDRESS });
  }

  static async open(): Promise<Lived> {
    return new Lived(await openDb({}));
  }

  /** The owner, and the token that the wiki gives once. */
  async owner(): Promise<[Principal, string]> {
    const token = (await this.principals.ownerToken(false)) as string;
    return [(await this.principals.byToken(token)) as Principal, token];
  }

  /** The name, the logo and the menu, saved by the owner through the address of the settings. */
  async settings(token: string, input: { name: string; logo: string | null; menu: unknown[] }): Promise<void> {
    const saved = await this.app.request(`${BASE}/api/settings`, { method: "POST", headers: { "content-type": "application/json", authorization: `Bearer ${token}` }, body: JSON.stringify(input) });
    expect([saved.status, await saved.text()]).toEqual([200, "{}"]);
  }

  async access(name: string, kind: "person" | "agent", role: Principal["role"], email: string | null, publish_under: string[] = []): Promise<Principal> {
    const { principal } = await this.principals.create({ name, kind, role, publish_under, ...(email ? { email } : {}) });
    this.steps.push({ access: { name, kind, role, email, publish_under }, id: principal.id });
    return principal;
  }

  async submit(author: Principal, message: string, publish: boolean, ...edits: EditInput[]): Promise<void> {
    await this.wiki.submit(author, { message, publish, edits });
  }

  async revision(path: string): Promise<number> {
    return (await this.wiki.read(path)).revision as number;
  }

  async sql(statement: string, values: unknown[] = []): Promise<void> {
    await this.db.query(statement, values);
  }

  async close(folder: string, readers: number[] = []): Promise<void> {
    await this.principals.close(folder, readers);
    this.steps.push({ close: { folder, readers } });
  }

  async public(on: boolean): Promise<void> {
    await this.principals.setPublic(on);
    this.steps.push({ public: on });
  }

  /** The rows that the wiki wrote, whole. */
  async rows(): Promise<void> {
    const rows: Record<string, unknown[]> = {};
    for (const [table, sql] of Object.entries(TABLES)) rows[table] = JSON.parse(JSON.stringify(await this.db.query(sql)));
    this.steps.push({ rows });
  }

  /** Every document of the wiki, the deleted ones too, by its number. */
  async paths(): Promise<string[]> {
    return (await this.db.query<{ path: string }>("select path from documents order by id")).map(({ path }) => path);
  }

  async ask(paths: string[], accepts: (string | null)[] = [null]): Promise<void> {
    const asked: Asked[] = [];
    for (const path of paths) {
      for (const accept of accepts) {
        const response = await this.app.request(BASE + path, { headers: accept === null ? {} : { "accept-language": accept } });
        const body = await response.text();
        const header = (name: string): string | null => response.headers.get(name);
        asked.push({ path, accept, status: response.status, type: header("content-type"), cache: header("cache-control"), vary: header("vary"), robots: header("x-robots-tag"), body: body === SHELL ? null : body });
      }
    }
    this.steps.push({ ask: asked });
  }
}

const pageOf = (path: string): string => `/w/${path.split("/").map(encodeURIComponent).join("/")}`;
const BOTH = [null, "pt-BR,pt;q=0.9,en;q=0.8"];
const FORCED = "odd/\"><script>alert(4)</script></title> <b>.md";

async function lived(): Promise<Step[]> {
  const wiki = await Lived.open();
  const [owner, token] = await wiki.owner();
  const bia = await wiki.access("Bia <Reis> & \"co\"", "person", "editor", "bia@example.com");
  const bot = await wiki.access("bot", "agent", "proposer", null, ["notes/"]);
  const when = await wiki.access("{when} of {who}", "person", "editor", "when@example.com");
  const script = await wiki.access("</strong><script>alert(5)</script>", "agent", "proposer", null, ["odd/"]);
  const replaced = await wiki.access("$& $1 $` $'", "person", "editor", "replaced@example.com");

  await wiki.submit(owner, "Start", true,
    write("Home.md", "# The wiki of payments\n\nStart with [[Clearing]], or the page that [[nobody wrote]].\n"),
    write("concepts/Clearing.md", CLEARING), write("concepts/card.png", PNG), write("concepts/flow.mmd", "flowchart LR\n  issuer[Issuer] --> acquirer[\"Acquirer <b> & co\"]\n"),
    write("concepts/Fees.pdf", PDF), write("concepts/told.lcl", STORY), write("concepts/sketch.excalidraw", DRAWING), write("concepts/net.drawio", DRAWIO), write("concepts/pay.bpmn", BPMN),
    write("rates.csv", base64("country,rate\nBrazil,<2%>\n")), write("staff/Pay.md", "# Pay\n\nThe salary of each one.\n"), write("Gone.md", "# Gone\n\nIt was here.\n"), write("Moves.md", "# Moves\n\nIt moves later.\n"),
  );
  await wiki.submit(owner, "Remove what is old", true, { action: "delete", path: "Gone.md", base_revision: await wiki.revision("Gone.md") });
  await wiki.submit(bot, "A note <by> an agent & \"co\"", true, write("notes/A.md", "# A <note>\n\nBy an agent.\n"));
  await wiki.submit(bia, "Say <b>more</b> & \"quote\" it\u0001", true, write("concepts/Clearing.md", `${CLEARING}\nMore, by Bia.\n`, await wiki.revision("concepts/Clearing.md")));
  await wiki.submit(when, "The places of the byline", true, write("notes/When.md", "# When\n\nBy someone whose name is a place of the sentence.\n"));
  await wiki.submit(owner, "The odd ones </summary><script>alert(6)</script>", true, ...ODD.map(([path, content]) => write(path, content)));
  await wiki.submit(script, "By an agent whose name is a script", true, write("odd/By a script.md", "# By a script\n\nIts author is a script.\n"));
  await wiki.submit(replaced, "By a replacement", true, write("odd/By a replacement.md", "# By a replacement\n\nIts author is what a replacement reads.\n"), write("notes/When.md", "# When\n\nEdited by another.\n", await wiki.revision("notes/When.md")));
  await wiki.submit(bia, "Not decided yet", false, write("Home.md", "# The wiki of payments\n\nNot decided yet.\n", await wiki.revision("Home.md")));
  await wiki.submit(owner, "Move it", true, { action: "write", path: "Moves.md", new_path: "concepts/Moved here.md", base_revision: await wiki.revision("Moves.md") });
  await wiki.submit(owner, "Raise the pay of Ana", true, write("staff/Pay.md", "# Pay\n\nMore.\n", await wiki.revision("staff/Pay.md")), write("notes/A.md", "# A <note>\n\nBy an agent, and then by the owner.\n", await wiki.revision("notes/A.md")));
  await wiki.submit(owner, "Only the staff", true, write("staff/Plan.md", "# Plan\n\nThe plan of the staff.\n"));
  // A path that the wiki refuses, written where the wiki keeps it: what `public` draws does not
  // depend on what `wiki` lets in.
  await wiki.sql("update documents set path = $1, path_key = $2 where path = 'odd/Forced.md'", [FORCED, fold(FORCED)]);
  // A diagram that says nothing, which the wiki refuses too.
  await wiki.sql("update revisions set content = E' \\n\\t ' where path = 'odd/empty.mmd'");
  await wiki.sql("update documents set title = $1 where path = 'odd/Only a title.md'", ["Only a title\u0001\u0008 with what XML refuses\ufffe"]);
  // Every moment again: a change each 29 days and 7 hours from the first minutes of 2026.
  await wiki.sql("update changes set created_at = timestamptz '2026-01-01T00:10:00.123Z' + (id - 1) * interval '29 days 7 hours'");
  await wiki.sql("update changes set decided_at = created_at + interval '50 minutes' where decided_at is not null");
  await wiki.sql("update revisions r set created_at = (select coalesce(c.decided_at, c.created_at) from changes c where c.id = r.change_id)");

  await wiki.settings(token, { name: "Payments & <cards> \"q\" </title>", logo: "concepts/card.png", menu: [] });
  await wiki.rows();
  await wiki.close("staff");

  const documents = (await wiki.paths()).map(pageOf);
  const others = ["/", "/w/", "/w/home", "/w/HOME.MD", "/w/concepts/clearing", "/w/Moves.md", "/w/nothing.md", "/w/staff/Pay", "/w//Home.md", "/w/odd/Forced.md", "/recent", "/search?q=salary", "/history/Home.md", "/w/Home.md?x=1"];
  const feeds = ["/robots.txt", "/sitemap.xml", "/feed.xml"];
  // Not public yet: every address is the page of the screens, and a crawler is told to stay out.
  await wiki.ask(["/", "/w/Home.md", "/w/concepts/Clearing.md", "/w/nothing.md", ...feeds]);
  await wiki.public(true);
  await wiki.ask([...documents, ...others], BOTH);
  await wiki.ask(feeds);
  // What a header carries as it is: the other values are asked of `languageOf` alone.
  await wiki.ask(["/w/Home.md"], ACCEPTS.filter((accept) => accept !== null && /^[!-~]([ -~]*[!-~])?$/.test(accept)));
  // The logo in a folder that closes is not shown, and the mark returns.
  await wiki.close("concepts/card.png");
  await wiki.ask(["/w/concepts/Clearing.md", "/w/concepts/card.png", "/w/odd/Picture.md", "/feed.xml", "/sitemap.xml"], BOTH);
  // A page that moves into a closed folder leaves the public at once.
  await wiki.close("odd");
  await wiki.ask(["/w/odd/Long.md", "/w/odd/Raw.md", "/", "/feed.xml", "/sitemap.xml"]);
  await wiki.public(false);
  await wiki.ask(["/", "/w/Home.md", ...feeds]);
  return wiki.steps;
}

// ---------------------------------------------------------------------------------------------

async function written(): Promise<Fixture> {
  return {
    about: "What a public wiki gives to whoever runs no script: text, languageOf and Public of apps/server/src/public.ts, and text, language_of and Public of crates/server/src/public.rs. Written by apps/server/test/fixtures.public.test.ts, with the clock in UTC. The page of the screens is apps/web/index.html, kept here as `shell`. The steps are a wiki that lived through wiki.ts: the people who got access, the rows that the wiki wrote, the folders that closed, and for each address that was asked the whole answer of this server. A body that is the page of the screens as it is, is null.",
    shell: SHELL,
    address: ADDRESS,
    texts: VALUES.map((value) => ({ value, text: text(value) })),
    languages: ACCEPTS.map((accept) => ({ accept, language: languageOf(accept ?? undefined) })),
    days: days(),
    steps: await lived(),
  };
}

describe("fixtures/server/public.json", () => {
  it("is written and read with the clock in UTC", () => {
    expect(utc).toBe(true);
  });

  if (update) {
    it("is written again", async () => {
      const { steps, texts, languages, days: written_days, ...rest } = await written();
      const rows = (list: unknown[]): string => list.map((one) => JSON.stringify(one)).join(",\n");
      const head = Object.entries(rest).map(([key, value]) => `${JSON.stringify(key)}: ${JSON.stringify(value)}`).join(",\n");
      writeFileSync(file, `{\n${head},\n"texts": [\n${rows(texts)}\n],\n"languages": [\n${rows(languages)}\n],\n"days": [\n${rows(written_days)}\n],\n"steps": [\n${rows(steps)}\n]\n}\n`);
    }, 120_000);
    return;
  }
  const kept = JSON.parse(readFileSync(file, "utf8")) as Fixture;

  it(`text: writes the ${kept.texts.length} values as the file says`, () => {
    expect(kept.texts.length).toBeGreaterThanOrEqual(50);
    for (const { value, text: expected } of kept.texts) expect(text(value), JSON.stringify(value)).toBe(expected);
  });

  it(`languageOf: reads the ${kept.languages.length} headers as the file says`, () => {
    for (const { accept, language } of kept.languages) expect(languageOf(accept ?? undefined), JSON.stringify(accept)).toBe(language);
  });

  it("writes a day as the file says", () => {
    expect(days()).toEqual(kept.days);
  });

  it("answers every address of the wiki that lived as the file says", async () => {
    expect(SHELL, "the page of the screens changed: write the file again").toBe(kept.shell);
    const steps = await lived();
    expect(steps.length).toBe(kept.steps.length);
    for (const [at, step] of steps.entries()) {
      const before = kept.steps[at] as Step;
      if (!("ask" in step) || !("ask" in before)) {
        expect(JSON.parse(JSON.stringify(step)), `step ${at}`).toEqual(before);
        continue;
      }
      expect(step.ask.length).toBe(before.ask.length);
      for (const [index, asked] of step.ask.entries()) expect(asked, `step ${at}, ${asked.path} for ${asked.accept}`).toEqual(before.ask[index]);
    }
  }, 120_000);
});
