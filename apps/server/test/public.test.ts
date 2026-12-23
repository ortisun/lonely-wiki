// What a public wiki gives to whoever runs no script: each document drawn in the page of the
// screens, `robots.txt`, a sitemap and a feed. Every answer is what a visitor reads.
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { XMLParser, XMLValidator } from "fast-xml-parser";
import { beforeEach, describe, expect, it } from "vitest";

import { PT } from "../../web/src/words.pt.ts";
import { createApp } from "../src/app.ts";
import { openDb } from "../src/db.ts";
import { renderPage, wordsOf } from "../src/markdown.ts";
import { Principals } from "../src/principals.ts";
import { PORTUGUESE } from "../src/public.ts";
import { Stories } from "../src/stories.ts";
import { Wiki } from "../src/wiki.ts";

const base = "http://wiki.test";
const address = "https://wiki.example.com";
// The page of the screens as the repository writes it. The server finds two places in it.
const shell = readFileSync(join(import.meta.dirname, "../../web/index.html"), "utf8");
const png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const pdf = Buffer.from("%PDF-1.7\n%%EOF\n", "latin1").toString("base64");

let app: ReturnType<typeof createApp>;
let wiki: Wiki;
let principals: Principals;
let ownerToken: string;
let owner: string;

beforeEach(async () => {
  const db = await openDb({});
  principals = new Principals(db);
  const web = mkdtempSync(join(tmpdir(), "lw-web-"));
  writeFileSync(join(web, "index.html"), shell);
  wiki = new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  app = createApp({ wiki, principals, web, address });
  ownerToken = (await principals.ownerToken(false)) as string;
  owner = await enter(ownerToken);
});

const ask = (method: string, path: string, cookie = "", body?: unknown, headers: Record<string, string> = {}) =>
  app.request(base + path, {
    method, headers: { ...headers, ...(cookie ? { cookie } : {}), ...(method === "GET" ? {} : { "content-type": "application/json" }) },
    ...(method === "GET" ? {} : { body: JSON.stringify(body ?? {}) }),
  });
async function enter(token: string): Promise<string> {
  return ((await ask("POST", "/api/session", "", { token })).headers.get("set-cookie") ?? "").split(";")[0] ?? "";
}
const write = (path: string, content: string, base_revision?: number) => ({ action: "write", path, content, ...(base_revision ? { base_revision } : {}) });
const publish = async (cookie: string, message: string, ...edits: unknown[]) => {
  const response = await ask("POST", "/api/changes", cookie, { message, publish: true, edits });
  expect([message, response.status]).toEqual([message, 200]);
  return (await response.json()) as { id: number };
};
const revisionOf = async (path: string): Promise<number> => (await (await ask("GET", `/api/document?path=${encodeURIComponent(path)}`, owner)).json()).revision;
const open = () => ask("POST", "/api/visitors", owner, { on: true });
const close = (folder: string) => ask("POST", "/api/closed", owner, { folder, readers: [] });
const page = async (path: string, cookie = "", headers: Record<string, string> = {}) => {
  const response = await ask("GET", path, cookie, undefined, headers);
  return { status: response.status, headers: response.headers, html: await response.text() };
};
/** A page that carries no document: the page of the screens as it is, which no search engine keeps. */
const plain = async (path: string, cookie = "") => {
  const answer = await page(path, cookie);
  expect([path, answer.status, answer.html === shell]).toEqual([path, 200, true]);
  expect(answer.headers.get("x-robots-tag")).toBe("noindex");
};
const parse = (text: string) => {
  expect(XMLValidator.validate(text)).toBe(true);
  return new XMLParser({ ignoreAttributes: false, attributeNamePrefix: "@", isArray: (name) => ["entry", "url", "link"].includes(name) }).parse(text);
};

describe("the text of a page, for whoever runs no script", () => {
  const find = (target: string) => {
    const kinds = { "b.md": "page", "a.png": "image", "Fees 2026.pdf": "file", "flow.mmd": "mermaid", "told.lcl": "lonely-chart" } as const;
    const kind = kinds[target as keyof typeof kinds];
    return kind ? { path: target, kind, title: `Title of ${target}`, revision: 7 } : null;
  };
  const still = { kindName: (kind: string) => `kind ${kind}`, download: "Download" };

  it("draws each embed as what works without one", () => {
    const draw = (text: string) => renderPage(text, find, undefined, still).html;
    expect(draw("![[b.md]]")).toContain('<span class="embed"><a class="embedded-page" href="/w/b.md">Title of b.md</a></span>');
    expect(draw("![[a.png]]")).toContain('<a href="/w/a.png"><img class="picture" alt="Title of a.png" src="/raw/7"></a>');
    expect(draw("![[Fees 2026.pdf]]")).toContain('<a href="/w/Fees%202026.pdf">Fees 2026.pdf</a><span class="quiet">PDF</span></span><a class="button" href="/raw/7" download="Fees 2026.pdf">Download</a>');
    // A diagram needs the script that draws it: without one it is a link to its document, with its title.
    for (const name of ["flow.mmd", "told.lcl"]) {
      expect(draw(`![[${name}]]`)).toContain(`<span class="figure"><span class="figure-line"><a href="/w/${name}">Title of ${name}</a> <span class="quiet">kind ${find(name)?.kind}</span></span></span>`);
    }
    expect(draw("[[b.md]] and [[nope]]")).toBe('<p><a href="/w/b.md" data-kind="page">Title of b.md</a> and <a class="missing">nope</a></p>\n');
    expect(draw("```mermaid\nflowchart LR\n  a[\"<b>\"] --> b\n```\n")).toBe('<div class="mermaid-block"><pre><code>flowchart LR\n  a[&quot;&lt;b&gt;&quot;] --&gt; b\n</code></pre></div>\n');
  });

  it("leaves the page of the screens as it was", () => {
    expect(renderPage("![[a.png]] [[nope]]", find).html).toBe('<p><span class="embed" data-path="a.png" data-kind="image" data-revision="7" data-title="Title of a.png"></span> <a class="missing" href="/new?path=nope" title="No document has this name yet">nope</a></p>\n');
  });

  it("marks a link whose words are its address, which paper does not print twice", () => {
    const { html } = renderPage("https://a.test/x <https://b.test> [https://c.test](https://c.test) [words](https://d.test) [[b.md]]", find);
    expect(html.match(/<a [^>]*>/g)).toEqual([
      '<a href="https://a.test/x" rel="noopener noreferrer" class="bare">', '<a href="https://b.test" rel="noopener noreferrer" class="bare">',
      '<a href="https://c.test" rel="noopener noreferrer" class="bare">', '<a href="https://d.test" rel="noopener noreferrer">', '<a href="/w/b.md" data-kind="page">',
    ]);
  });

  it("says the start of a page in plain words", () => {
    const text = "---\ntitle: Clearing\n---\n# Clearing\n\nThe **bank** sends `files` to [[b.md]] and [[b.md|the other]].\n![[a.png]]\n\n```js\nlet secret;\n```\n\n- one\n- two <b>\n\n| a | b |\n|---|---|\n| c | d |\n";
    expect(wordsOf(text, find, "Clearing")).toBe("The bank sends files to Title of b.md and the other. one two <b> a b c d");
    expect(wordsOf("# Another title\n\nText.", find, "Clearing")).toBe("Another title Text.");
    expect(wordsOf(`${"word ".repeat(100)}`, find, "x", 40)).toBe("word word word word word word word word…");
    expect(wordsOf("", find, "x")).toBe("");
  });
});

describe("a public page", () => {
  const start = async () => {
    await publish(owner, "Start",
      write("Home.md", "# The wiki of payments\n\nStart with [[Clearing]], or the page that [[nobody wrote]].\n"),
      write("concepts/Clearing.md", "---\ntitle: Clearing & settlement\ntags: [money]\n---\n# Clearing & settlement\n\nThe bank sends the <b>files</b> at night. <script>alert(1)</script>\n\n![[card.png]]\n\n![[flow.mmd]]\n\n![[Fees.pdf]]\n\n## Later\n\nSee [[Home]] and [[staff/Pay]], and https://example.org/rules.\n\n```mermaid\nflowchart LR\n  x --> y\n```\n"),
      write("concepts/card.png", png), write("concepts/flow.mmd", "flowchart LR\n  issuer[Issuer] --> acquirer[Acquirer]\n"), write("concepts/Fees.pdf", pdf),
      write("staff/Pay.md", "# Pay\n\nThe salary of each one.\n"), write("Gone.md", "# Gone\n\nIt was here.\n"),
    );
    await publish(owner, "Remove", { action: "delete", path: "Gone.md", base_revision: await revisionOf("Gone.md") });
    await close("staff");
  };

  it("is the plain page of the screens until the owner opens the wiki", async () => {
    await start();
    for (const path of ["/", "/w/Home.md", "/w/concepts/Clearing.md", "/w/nothing.md", "/recent"]) {
      await plain(path);
      await plain(path, owner);
    }
    await open();
    expect((await page("/w/Home.md")).html).not.toBe(shell);
    await ask("POST", "/api/visitors", owner, { on: false });
    await plain("/w/Home.md");
  });

  it("carries the name and the logo that the owner gave the wiki, in the page and in the feed", async () => {
    await start();
    await open();
    const plain = (await page("/w/concepts/Clearing")).html;
    expect(plain).toContain('<span class="brand-name">lonely-wiki</span></a>');
    expect(plain).toContain('<svg class="mark"');
    const saved = await ask("POST", "/api/settings", owner, { name: "Payments & <cards>", logo: "concepts/card.png", menu: [] });
    expect(saved.status).toBe(200);
    const { html } = await page("/w/concepts/Clearing");
    expect(html).toContain("<title>Clearing &amp; settlement · Payments &amp; &lt;cards&gt;</title>");
    expect(html).toContain('<meta property="og:site_name" content="Payments &amp; &lt;cards&gt;">');
    expect(html).toContain('title="Payments &amp; &lt;cards&gt;: the last changes" href="https://wiki.example.com/feed.xml">');
    expect(html).toMatch(/<a class="brand" href="\/"><img class="logo" src="\/logo\?v=\d+" alt=""><span class="brand-name">Payments &amp; &lt;cards&gt;<\/span><\/a>/);
    expect(html).not.toContain('<svg class="mark"');
    expect(parse(await (await ask("GET", "/feed.xml")).text()).feed.title).toBe("Payments & <cards>: the last changes");
    // A logo in a folder that was closed afterwards is not shown, and the mark returns.
    await close("concepts/card.png");
    expect((await page("/w/concepts/Clearing")).html).toContain('<a class="brand" href="/"><svg class="mark"');
  });

  it("carries its title, its description, its address, Open Graph, the feed and its text", async () => {
    await start();
    await open();
    const { status, headers, html } = await page("/w/concepts/Clearing");
    expect(status).toBe(200);
    expect(headers.get("x-robots-tag")).toBeNull();
    expect(headers.get("cache-control")).toBe("no-cache");
    expect(headers.get("vary")).toBe("Accept-Language");
    expect(html).toContain("<title>Clearing &amp; settlement · lonely-wiki</title>");
    expect(html).toContain('<meta name="description" content="The bank sends the &lt;b&gt;files&lt;/b&gt; at night. &lt;script&gt;alert(1)&lt;/script&gt; Later See The wiki of payments and staff/Pay, and https://example.org/rules.">');
    expect(html).toContain('<link rel="canonical" href="https://wiki.example.com/w/concepts/Clearing.md">');
    expect(html).toContain('<meta property="og:title" content="Clearing &amp; settlement">');
    expect(html).toContain('<meta property="og:url" content="https://wiki.example.com/w/concepts/Clearing.md">');
    expect(html).toContain('<meta property="og:type" content="article">');
    expect(html).toContain('<meta property="og:site_name" content="lonely-wiki">');
    expect(html).toMatch(/<meta property="og:description" content="The bank sends the /);
    expect(html).toMatch(/<meta property="og:image" content="https:\/\/wiki\.example\.com\/raw\/\d+">/);
    expect(html).toContain('<link rel="alternate" type="application/atom+xml" title="lonely-wiki: the last changes" href="https://wiki.example.com/feed.xml">');
    // The rest of the page of the screens is as it was: its script, and the place that the screens take.
    const [before, after] = shell.split('<div id="app"></div>') as [string, string];
    expect(html.endsWith(after)).toBe(true);
    expect(html.startsWith(before.slice(0, before.indexOf("<title>")))).toBe(true);

    const text = html.slice(html.indexOf('<div id="app">'));
    expect(text).toContain('<div class="shell" data-prepared="concepts/Clearing.md">');
    expect(text).toContain('<p class="where"><span class="folder">concepts</span><span class="file">Clearing.md</span></p><h1>Clearing &amp; settlement</h1>');
    expect(text).toMatch(/<span class="kind"><svg [^>]*><circle [^>]*\/><\/svg>Page<\/span><span>Created by <strong>owner<\/strong>, <!-- -->[A-Z][a-z]{2} \d{1,2}, \d{4}<\/span><span>Last edited by <strong>owner<\/strong>, /);
    // The title is said once, above the text, as on the screen.
    expect(text.match(/<h1/g)).toHaveLength(1);
    expect(text).toContain('<h2 id="later">Later</h2>');
    expect(text).toContain('<a href="/w/Home.md" data-kind="page">The wiki of payments</a>');
    expect(text).toMatch(/<a href="\/w\/concepts\/card\.png"><img class="picture" alt="card" src="\/raw\/\d+"><\/a>/);
    expect(text).toContain('<a href="/w/concepts/flow.mmd">flow</a> <span class="quiet">Mermaid diagram</span>');
    expect(text).toMatch(/<a class="button" href="\/raw\/\d+" download="Fees\.pdf">Download<\/a>/);
    expect(text).toContain("<pre><code>flowchart LR\n  x --&gt; y\n</code></pre>");
    expect(text).toContain('<a href="https://example.org/rules" rel="noopener noreferrer" class="bare">');
    expect(text).toContain("<noscript>");
  });

  it("keeps raw HTML as text, adds no script and keeps the security policy", async () => {
    await start();
    await open();
    const { headers, html } = await page("/w/concepts/Clearing.md");
    expect(html).toContain("The bank sends the &lt;b&gt;files&lt;/b&gt; at night. &lt;script&gt;alert(1)&lt;/script&gt;");
    expect(html.match(/<script/g)).toEqual(shell.match(/<script/g));
    expect(html).not.toMatch(/ on[a-z]+=/);
    expect(headers.get("content-security-policy")).toContain("script-src 'self' 'wasm-unsafe-eval'");
    expect(headers.get("content-security-policy")).toBe((await page("/recent")).headers.get("content-security-policy"));
  });

  it("is what a visitor reads, whoever asks", async () => {
    await start();
    await open();
    const home = await revisionOf("Home.md");
    await ask("POST", "/api/changes", owner, { message: "Proposed", publish: false, edits: [write("Home.md", "# The wiki of payments\n\nNot decided yet.\n", home)] });
    for (const cookie of ["", owner]) {
      // A closed folder, a deleted page and a page nobody wrote answer the same.
      for (const path of ["/w/staff/Pay.md", "/w/staff/Pay", "/w/Gone.md", "/w/nothing.md", "/w/", "/search?q=salary", "/graph", "/history/Home.md"]) await plain(path, cookie);
      const { html } = await page("/w/concepts/Clearing.md", cookie);
      // The owner reads the closed page; the page that everyone gets links to nothing there.
      expect(html).toContain('<a class="missing">staff/Pay</a>');
      expect(html).not.toMatch(/salary|\/w\/staff/);
      const first = (await page("/", cookie)).html;
      expect(first).toContain("Start with");
      expect(first).not.toContain("Not decided yet");
      expect(first).toContain('<a class="missing">nobody wrote</a>');
      expect(first).not.toContain("/new?path=");
    }
    // A page that moves into a closed folder leaves the public at once, at both addresses.
    await publish(owner, "Move", { action: "write", path: "concepts/Clearing.md", new_path: "staff/Clearing.md", base_revision: await revisionOf("concepts/Clearing.md") });
    for (const path of ["/w/concepts/Clearing.md", "/w/staff/Clearing.md"]) await plain(path, owner);
  });

  it("is the first page at the address of the wiki, under one address", async () => {
    await start();
    await open();
    for (const path of ["/", "/w/Home.md", "/w/home"]) {
      const { html } = await page(path);
      expect(html).toContain("<title>The wiki of payments · lonely-wiki</title>");
      expect(html).toContain('<link rel="canonical" href="https://wiki.example.com/">');
      expect(html).toContain('data-prepared="Home.md"');
    }
    // Without a first page there is nothing to draw.
    await publish(owner, "Rename", { action: "write", path: "Home.md", new_path: "Start.md", base_revision: await revisionOf("Home.md") });
    await plain("/");
    // A page that moved answers at the address it had, and names the one it has.
    expect((await page("/w/Home.md")).html).toContain('<link rel="canonical" href="https://wiki.example.com/w/Start.md">');
  });

  it("gives the title and the words of a document that is not a page", async () => {
    await start();
    await open();
    const diagram = (await page("/w/concepts/flow.mmd")).html;
    expect(diagram).toContain("<title>flow · lonely-wiki</title>");
    expect(diagram).toContain('<meta name="description" content="flowchart LR issuer Issuer acquirer Acquirer">');
    expect(diagram).toContain('<main class="screen document wide">');
    expect(diagram).toMatch(/<svg [^>]*><rect [^>]*\/><\/svg>Mermaid diagram<\/span>/);
    expect(diagram).toMatch(/<p class="words">flowchart LR\s+issuer Issuer\s+acquirer Acquirer\s*<\/p>/);
    const image = (await page("/w/concepts/card.png")).html;
    expect(image).toMatch(/<div class="sheet"><img class="picture" alt="card" src="\/raw\/(\d+)"><\/div>/);
    expect(image).toMatch(/<meta property="og:image" content="https:\/\/wiki\.example\.com\/raw\/\d+">/);
    expect(image).toContain('<meta name="description" content="Image, concepts/card.png">');
    // The bytes of an image are not in the page: the browser asks for them.
    expect(image).not.toContain(png);
    const file = (await page("/w/concepts/Fees.pdf")).html;
    expect(file).toMatch(/<strong>Fees\.pdf<\/strong><span class="quiet">PDF<\/span><\/span><a class="button" href="\/raw\/\d+" download="Fees\.pdf">Download<\/a>/);
    expect(file).not.toContain(pdf);
    await publish(owner, "A table", write("rates.csv", Buffer.from("country,rate\nBrazil,<2%>\n").toString("base64")));
    expect((await page("/w/rates.csv")).html).toContain('<p class="words">country,rate\nBrazil,&lt;2%&gt;\n</p>');
  });

  it("speaks Portuguese to a browser that asks for it first, with the words of the screens", async () => {
    await start();
    await open();
    const { html } = await page("/w/concepts/Clearing.md", "", { "accept-language": "pt-BR,pt;q=0.9,en;q=0.8" });
    expect(html).toMatch(/Página<\/span><span>Criado por <strong>owner<\/strong>, <!-- -->\d{1,2} de [a-zç]{3}\. de \d{4}<\/span><span>Última edição por <strong>owner<\/strong>, /);
    expect(html).toContain('<span class="quiet">Diagrama Mermaid</span>');
    expect(html).toMatch(/download="Fees\.pdf">Baixar<\/a>/);
    expect((await page("/w/concepts/Clearing.md", "", { "accept-language": "en-GB,pt;q=0.9" })).html).toContain("Created by <strong>owner</strong>");
    // The two dictionaries say the same: what the server draws is what the screens draw after it.
    for (const [english, portuguese] of Object.entries(PORTUGUESE)) {
      if (Object.hasOwn(PT, english)) expect([english, portuguese]).toEqual([english, PT[english as keyof typeof PT]]);
    }
    for (const said of ["Created by {who}, {when}", "Last edited by {who}, {when}", "(agent)", "Page", "Mermaid diagram", "Download"]) expect(Object.keys(PORTUGUESE)).toContain(said);
  });

  it("names an agent as the screens do", async () => {
    const { principal: bot } = await principals.create({ name: "bot", kind: "agent", role: "proposer", publish_under: ["notes/"] });
    await wiki.submit(bot, { message: "A note", publish: true, edits: [{ action: "write", path: "notes/A.md", content: "# A <note>\n\nBy an agent.\n" }] });
    await open();
    const { html } = await page("/w/notes/A.md");
    expect(html).toContain("<h1>A &lt;note&gt;</h1>");
    expect(html).toContain("Created by <strong>bot</strong> (agent), ");
  });
});

describe("robots.txt and the sitemap", () => {
  it("tell every crawler to stay out of a wiki that is not public", async () => {
    const robots = await ask("GET", "/robots.txt");
    expect(robots.headers.get("content-type")).toMatch(/^text\/plain/);
    expect(await robots.text()).toBe("User-agent: *\nDisallow: /\n");
    expect((await ask("GET", "/sitemap.xml")).status).toBe(404);
    expect((await ask("GET", "/sitemap.xml", owner)).status).toBe(404);
  });

  it("allow the pages of a public one, and keep crawlers out of what needs a sign-in or a script", async () => {
    await open();
    const robots = await (await ask("GET", "/robots.txt")).text();
    const lines = robots.split("\n");
    expect(lines.slice(0, 2)).toEqual(["User-agent: *", "Allow: /"]);
    for (const path of ["/api/", "/mcp", "/edit/", "/history/", "/sign-in"]) expect(lines).toContain(`Disallow: ${path}`);
    expect(lines).toContain("Sitemap: https://wiki.example.com/sitemap.xml");
    expect(lines.some((line) => /^Disallow: \/(w|raw|assets)?\/?$/.test(line))).toBe(false);
    // Every screen but a document is closed to crawlers: a screen added later must be named here too.
    const screens = [...readFileSync(join(import.meta.dirname, "../../web/src/main.tsx"), "utf8").matchAll(/case "([a-z-]+)":/g)].map((match) => match[1] as string);
    expect(screens).toContain("upkeep");
    for (const screen of screens.filter((one) => one !== "w")) expect([screen, lines.some((line) => line === `Disallow: /${screen}` || line === `Disallow: /${screen}/`)]).toEqual([screen, true]);
  });

  it("list every document that a visitor reads, with the day it last changed", async () => {
    await publish(owner, "Start", write("Home.md", "# Home\n"), write("concepts/A & B.md", "# A & B\n"), write("concepts/card.png", png), write("staff/Pay.md", "# Pay\n"), write("Gone.md", "# Gone\n"));
    await publish(owner, "Remove", { action: "delete", path: "Gone.md", base_revision: await revisionOf("Gone.md") });
    await close("staff");
    await open();
    const response = await ask("GET", "/sitemap.xml", owner);
    expect(response.headers.get("content-type")).toBe("application/xml; charset=utf-8");
    expect(response.headers.get("cache-control")).toBe("no-cache");
    const text = await response.text();
    expect(text).toContain("<loc>https://wiki.example.com/w/concepts/A%20%26%20B.md</loc>");
    const { urlset } = parse(text);
    expect(urlset["@xmlns"]).toBe("http://www.sitemaps.org/schemas/sitemap/0.9");
    const today = new Date().toISOString().slice(0, 10);
    expect(urlset.url).toEqual([
      { loc: "https://wiki.example.com/w/concepts/A%20%26%20B.md", lastmod: today },
      { loc: "https://wiki.example.com/w/concepts/card.png", lastmod: today },
      { loc: "https://wiki.example.com/", lastmod: today },
    ]);
  });
});

describe("the feed", () => {
  it("does not exist while the wiki is not public", async () => {
    await publish(owner, "Start", write("Home.md", "# Home\n"));
    expect((await ask("GET", "/feed.xml")).status).toBe(404);
    expect((await ask("GET", "/feed.xml", owner)).status).toBe(404);
  });

  it("tells the last published changes: what changed, who, when, with a link to the page", async () => {
    const { token } = await principals.create({ name: "Bia <Reis> & co", kind: "person", role: "editor", email: "bia@x.test" });
    const bia = await enter(token);
    await publish(owner, "Start the wiki", write("Home.md", "# Home\n"), write("concepts/A & B.md", "# A & B\n"));
    await publish(bia, 'Say <b>more</b> & "quote" it\u0001', write("concepts/A & B.md", "# A & B\n\nMore.\n", await revisionOf("concepts/A & B.md")));
    await ask("POST", "/api/changes", bia, { message: "Only proposed", publish: false, edits: [write("Later.md", "# Later\n")] });
    await open();
    const response = await ask("GET", "/feed.xml");
    expect(response.status).toBe(200);
    expect(response.headers.get("content-type")).toBe("application/atom+xml; charset=utf-8");
    const text = await response.text();
    expect(text).not.toContain("\u0001");
    expect(text).not.toContain("Only proposed");
    const { feed } = parse(text);
    expect(feed["@xmlns"]).toBe("http://www.w3.org/2005/Atom");
    expect(feed.title).toBe("lonely-wiki: the last changes");
    expect(feed.id).toBe("https://wiki.example.com/");
    expect(feed.link).toEqual([
      { "@rel": "self", "@type": "application/atom+xml", "@href": "https://wiki.example.com/feed.xml" },
      { "@rel": "alternate", "@type": "text/html", "@href": "https://wiki.example.com/" },
    ]);
    expect(feed.entry).toHaveLength(2);
    const [last, first] = feed.entry;
    expect(feed.updated).toBe(last.updated);
    expect(last).toMatchObject({
      id: "https://wiki.example.com/feed.xml#change-2", title: "A & B", author: { name: "Bia <Reis> & co" },
      summary: 'Say <b>more</b> & "quote" it',
      link: [{ "@rel": "alternate", "@type": "text/html", "@href": "https://wiki.example.com/w/concepts/A%20%26%20B.md" }],
    });
    expect(last.updated).toMatch(/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/);
    expect(last.content).toMatchObject({ "@type": "html" });
    // The content is HTML inside XML: what the author of a change wrote is text in both.
    expect(last.content["#text"]).toBe('<p>Say &lt;b&gt;more&lt;/b&gt; &amp; &quot;quote&quot; it</p><ul><li><a href="https://wiki.example.com/w/concepts/A%20%26%20B.md">A &amp; B</a>, changed</li></ul>');
    expect(first).toMatchObject({
      title: "Home and 1 other document", author: { name: "owner" }, summary: "Start the wiki",
      link: [{ "@rel": "alternate", "@type": "text/html", "@href": "https://wiki.example.com/" }],
    });
    expect(first.content["#text"]).toContain('<li><a href="https://wiki.example.com/">Home</a>, new</li>');
  });

  it("shows of a change only what a visitor reads, and not its message when it touches a closed folder", async () => {
    await publish(owner, "Start", write("Home.md", "# Home\n"), write("Gone.md", "# Gone\n"));
    await publish(owner, "Raise the pay of Ana", write("Home.md", "# Home\n\nNews.\n", await revisionOf("Home.md")), write("staff/Pay.md", "# Pay\n"));
    await publish(owner, "Only the staff", write("staff/Pay.md", "# Pay\n\nMore.\n", await revisionOf("staff/Pay.md")));
    await publish(owner, "Remove what is old", { action: "delete", path: "Gone.md", base_revision: await revisionOf("Gone.md") });
    await publish(owner, "An old name", write("Draft.md", "# The secret name\n"));
    await publish(owner, "A new name", write("Draft.md", "# Public name\n", await revisionOf("Draft.md")));
    await close("staff");
    await open();
    const text = await (await ask("GET", "/feed.xml", owner)).text();
    expect(text).not.toMatch(/Pay|staff|Raise|Only the staff|Gone|Remove what is old|secret name/);
    const { feed } = parse(text);
    expect(feed.entry.map((entry: { title: string; summary?: string }) => [entry.title, entry.summary])).toEqual([
      ["Public name", "A new name"], ["Public name", "An old name"], ["Home", undefined], ["Home", "Start"],
    ]);
    expect(feed.entry[2].content["#text"]).toBe('<ul><li><a href="https://wiki.example.com/">Home</a>, changed</li></ul>');
    // A page that moves into a closed folder takes what was told about it.
    await publish(owner, "Hide it", { action: "write", path: "Draft.md", new_path: "staff/Draft.md", base_revision: await revisionOf("Draft.md") });
    const after = parse(await (await ask("GET", "/feed.xml")).text()).feed.entry;
    expect(after.map((entry: { title: string }) => entry.title)).toEqual(["Home", "Home"]);
  });

  it("stops at 50 changes, and is a valid feed with none", async () => {
    await open();
    const empty = parse(await (await ask("GET", "/feed.xml")).text()).feed;
    expect(empty.entry).toBeUndefined();
    expect(empty.updated).toMatch(/^\d{4}-/);
    let revision: number | undefined;
    for (let turn = 1; turn <= 53; turn++) {
      await wiki.submit((await principals.byToken(ownerToken))!, { message: `Turn ${turn}`, publish: true, edits: [{ action: "write", path: "Home.md", content: `# Home\n\n${turn}\n`, base_revision: revision }] });
      revision = (await wiki.read("Home.md")).revision as number;
    }
    const { feed } = parse(await (await ask("GET", "/feed.xml")).text());
    expect(feed.entry).toHaveLength(50);
    expect([feed.entry[0].summary, feed.entry[49].summary]).toEqual(["Turn 53", "Turn 4"]);
  });
});
