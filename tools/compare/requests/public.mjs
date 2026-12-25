// What a public wiki gives to whoever runs no script: the page of each document drawn inside
// the page of the screens, robots.txt, the sitemap and the feed. The wiki has every kind of
// document, and titles, paths, names of people, a name of the wiki and messages made to break
// out of where the server writes them: `</title>`, `"><script>`, `</script>`, the two lines of
// JavaScript, the places of the byline and what a replacement reads. Each page is asked in
// English and in Portuguese, and compared whole. Then what the server refuses to show: a wiki
// that is not public, a closed folder, a document that was deleted, a proposal, a document
// that moves behind a wall, and a file of the screens asked as a page.
//
// Both servers read the built `apps/web/dist/index.html`. When it is absent, this file builds
// the screens first (`pnpm build`). A day is written in the time zone of the machine by Node
// and in UTC by Rust, so both servers start with the clock in UTC, as in a container.
//
// A title and a path that the wiki refuses are written in the database of the server that is
// asked, with tools/compare/kept.mjs: what `public` draws does not depend on what `wiki` lets in.
import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import { join, resolve } from "node:path";

import { kept } from "../kept.mjs";

export const env = { TZ: "UTC", WIKI_URL: "https://wiki.example.com/" };

const root = resolve(import.meta.dirname, "../../..");
const PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const PDF = Buffer.from("%PDF-1.7\n%%EOF\n", "latin1").toString("base64");
const base64 = (words) => Buffer.from(words).toString("base64");
const pageOf = (path) => `/w/${path.split("/").map(encodeURIComponent).join("/")}`;
// `fold` of packages/core: a text as it is compared, without accents and in lower case.
const fold = (text) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
const literal = (text) => `'${text.replaceAll("'", "''")}'`;

const STORY = "lcl: 1.0\ndocument: {id: t, title: \"Told </title> & <b>\", language: en}\nmodel: {entities: [{id: a, title: \"Issuer & <acquirer>\"}]}\nviews: [{id: v, kind: mermaid, source: flow.mmd, appearances: [{entity: a, node: issuer}]}]\nstories: [{id: main, scenes: [{id: s, view: v}]}]\n";
const DRAWING = JSON.stringify({ type: "excalidraw", version: 2, elements: [{ id: "a", type: "text", text: "Issuer <b>" }, { id: "b", type: "text", text: "Acquirer & \"co\"" }, { id: "c", type: "rectangle" }] });
const DRAWIO = "<mxfile><diagram name=\"Net &lt;work&gt;\"><mxGraphModel><root><mxCell id=\"0\"/><mxCell id=\"2\" value=\"Card &lt;b&gt;scheme&lt;/b&gt; &amp; bank\" vertex=\"1\"/></root></mxGraphModel></diagram></mxfile>";
const BPMN = "<?xml version=\"1.0\"?><bpmn:definitions xmlns:bpmn=\"http://www.omg.org/spec/BPMN/20100524/MODEL\"><bpmn:process id=\"p\" name=\"Pay &lt;out&gt;\"><bpmn:task id=\"t\" name=\"Authorize &amp; capture\"/></bpmn:process></bpmn:definitions>";
const CLEARING = "---\ntitle: Clearing & settlement\ntags: [money]\n---\n# Clearing & settlement\n\nThe bank sends the <b>files</b> at night. <script>alert(1)</script>\n\n![[card.png]]\n\n![[flow.mmd]]\n\n![[Fees.pdf]]\n\n![[told.lcl]]\n\n![[sketch.excalidraw]]\n\n![[net.drawio]]\n\n![[pay.bpmn]]\n\n![[Home]]\n\n![[nothing here]]\n\n## Later\n\nSee [[Home]] and [[staff/Pay]], and https://example.org/rules.\n\n```mermaid\nflowchart LR\n  x --> y\n```\n\n```js\nconst fee = 1 < 2; // why\n```\n\nThe fee is $f = p \\times 0.01$.[^1]\n\n| a | b |\n|---|---|\n| <i>c</i> | d |\n\n- [ ] one\n- [x] two\n\n[^1]: Of the sale.\n";

/** The documents whose titles, paths and words are made to break out of where the server writes them. */
const ODD = [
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
  ["odd/One word.md", `# One word\n\n${"x".repeat(300)}\n`],
  ["odd/Control.md", "# Control\n\nA page with what XML refuses: \u0001 and \u0008 and \ufffe, and a description that has them.\n"],
  ["odd/Raw.md", "# Raw\n\n<div onclick=\"alert(1)\">raw</div>\n\n<img src=x onerror=alert(1)>\n\n[x](javascript:alert(1)) ![[card.png|\" onerror=\"alert(1)]] [[Home|<script>alert(1)</script>]]\n"],
  ["odd/Picture.md", "# Picture\n\nBefore.\n\n![[concepts/card.png]]\n\n![[odd/other.png]]\n"],
  ["odd/other.png", PNG],
  ["odd/empty.mmd", "flowchart LR\n  a --> b\n"],
  ["odd/hostile.mmd", "flowchart LR\n  a[\"</p></div><script>alert(7)</script>\"] --> b[\"<img src=x onerror=alert(7)> & 'q'\"]\n"],
  ["odd/big.csv", base64(`${"x".repeat(19_998)}é after the cut\n`)],
  ["odd/wide.csv", base64(`${"a ".repeat(99)}aé after two hundred\n`)],
  ["odd/hostile.csv", base64("name,note\n</p><script>alert(8)</script>,\"\"\"><img src=x onerror=alert(8)>\"\n")],
  ["odd/spaces.txt", base64("  \n\t  \n")],
  ["odd/Report (final) v1.2.ZIP", Buffer.from([0x50, 0x4b, 0x03, 0x04, ...new Array(26).fill(0)]).toString("base64")],
  ["odd/story.lcl.xml", "<story title=\"A story in XML\"><scene title=\"One &amp; two\"/></story>"],
];
const FORCED = "odd/\"><script>alert(4)</script></title> <b>.md";
// The values of Accept-Language that a header carries as it is.
const ACCEPTS = [
  "pt", "PT", "Pt-br", "pt-BR", "pt-PT,pt;q=0.9", "pt-BR,pt;q=0.9,en;q=0.8", "pt,en", "pt;q=0", "pt_BR", "ptx", "pt1", "pta-BR", "p", "t", "en", "en-US,en;q=0.9", "en-GB,pt;q=0.9", "en, pt", "*",
  "es-419,es;q=0.9,pt;q=0.8", ",pt", ";pt", "pt.", "pt-", "pT-bR", "fr-CH, fr;q=0.9, pt;q=0.8", "x-pt", "ptpt", "pt*", "PT_", "pt/", "pt+en", " pt", "pt ", "\tpt-BR",
];

export default async function publicPages({ ask, ownerToken }) {
  if (!existsSync(join(root, "apps/web/dist/index.html"))) execFileSync("pnpm", ["build"], { cwd: root, stdio: "ignore" });
  // An answer is compared up to its first 2000 letters. A longer one is said again, whole.
  const see = async (method, path, options = {}) => {
    const answer = await ask(method, path, options);
    if (answer.text.length > 1900) await ask("GET", "/health", { note: `the whole answer above: ${answer.text}` });
    return answer;
  };
  const BOTH = [undefined, "pt-BR,pt;q=0.9,en;q=0.8"];
  const pages = async (paths, accepts = [undefined], who = {}) => {
    for (const path of paths) for (const accept of accepts) await see("GET", path, { ...who, headers: { ...(who.headers ?? {}), ...(accept === undefined ? {} : { "accept-language": accept }) } });
  };
  const feeds = ["/robots.txt", "/sitemap.xml", "/feed.xml"];
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const access = async (name, kind, role, publish_under = []) => {
    const answer = await ask("POST", "/api/access", { ...owner, body: { name, kind, role, publish_under } });
    if (kind === "agent") return { headers: { authorization: `Bearer ${answer.json.token}` } };
    return { cookie: (await ask("POST", "/api/session", { body: { token: answer.json.token } })).cookie };
  };
  const write = (path, content, base_revision) => ({ action: "write", path, content, ...(base_revision === undefined ? {} : { base_revision }) });
  const submit = (who, message, publish, ...edits) => ask("POST", "/api/changes", { ...who, body: { message, publish, edits } });
  const at = async (path) => (await ask("GET", `/api/history?path=${encodeURIComponent(path)}`, owner)).json?.[0]?.id;

  // A wiki with nothing in it, which nobody opened.
  await pages(["/", "/w/Home.md", ...feeds]);
  await pages(["/", "/w/Home.md", ...feeds], [undefined], owner);
  await ask("POST", "/api/visitors", { ...owner, body: { on: true } });
  await pages(["/", "/w/Home.md", "/w/", ...feeds], BOTH);
  await ask("POST", "/api/visitors", { ...owner, body: { on: false } });

  const bia = await access("Bia <Reis> & \"co\"", "person", "editor");
  const bot = await access("bot", "agent", "proposer", ["notes/"]);
  const when = await access("{when} of {who}", "person", "editor");
  const script = await access("</strong><script>alert(5)</script>", "agent", "proposer", ["odd/"]);
  const replaced = await access("$& $1 $` $'", "person", "editor");
  const reader = await access("Rui", "person", "reader");

  await submit(
    owner, "Start", true,
    write("Home.md", "# The wiki of payments\n\nStart with [[Clearing]], or the page that [[nobody wrote]].\n"),
    write("concepts/Clearing.md", CLEARING), write("concepts/card.png", PNG), write("concepts/flow.mmd", "flowchart LR\n  issuer[Issuer] --> acquirer[\"Acquirer <b> & co\"]\n"),
    write("concepts/Fees.pdf", PDF), write("concepts/told.lcl", STORY), write("concepts/sketch.excalidraw", DRAWING), write("concepts/net.drawio", DRAWIO), write("concepts/pay.bpmn", BPMN),
    write("rates.csv", base64("country,rate\nBrazil,<2%>\n")), write("staff/Pay.md", "# Pay\n\nThe salary of each one.\n"), write("Gone.md", "# Gone\n\nIt was here.\n"), write("Moves.md", "# Moves\n\nIt moves later.\n"),
  );
  await submit(owner, "Remove what is old", true, { action: "delete", path: "Gone.md", base_revision: await at("Gone.md") });
  await submit(bot, "A note <by> an agent & \"co\"", true, write("notes/A.md", "# A <note>\n\nBy an agent.\n"));
  await submit(bia, "Say <b>more</b> & \"quote\" it\u0001", true, write("concepts/Clearing.md", `${CLEARING}\nMore, by Bia.\n`, await at("concepts/Clearing.md")));
  await submit(when, "The places of the byline", true, write("notes/When.md", "# When\n\nBy someone whose name is a place of the sentence.\n"));
  await submit(owner, "The odd ones </summary><script>alert(6)</script>", true, ...ODD.map(([path, content]) => write(path, content)));
  await submit(script, "By an agent whose name is a script", true, write("odd/By a script.md", "# By a script\n\nIts author is a script.\n"));
  await submit(replaced, "By a replacement", true, write("odd/By a replacement.md", "# By a replacement\n\nIts author is what a replacement reads.\n"), write("notes/When.md", "# When\n\nEdited by another.\n", await at("notes/When.md")));
  await submit(bia, "Not decided yet", false, write("Home.md", "# The wiki of payments\n\nNot decided yet.\n", await at("Home.md")));
  await submit(owner, "Move it", true, { action: "write", path: "Moves.md", new_path: "concepts/Moved here.md", base_revision: await at("Moves.md") });
  await submit(owner, "Raise the pay of Ana", true, write("staff/Pay.md", "# Pay\n\nMore.\n", await at("staff/Pay.md")), write("notes/A.md", "# A <note>\n\nBy an agent, and then by the owner.\n", await at("notes/A.md")));
  await submit(owner, "Only the staff", true, write("staff/Plan.md", "# Plan\n\nThe plan of the staff.\n"));
  // What the wiki refuses, written where it keeps it: a path that closes an attribute and a
  // title, a diagram that says nothing, and a title with what XML refuses.
  await kept(`update documents set path = ${literal(FORCED)}, path_key = ${literal(fold(FORCED))} where path = 'odd/Forced.md'`);
  await kept("update revisions set content = E' \\n\\t ' where path = 'odd/empty.mmd'");
  await kept("update documents set title = E'Only a title\\x01\\x08 with what XML refuses\\uFFFE' where path = 'odd/Only a title.md'");
  await ask("POST", "/api/settings", { ...owner, body: { name: "Payments & <cards> \"q\" </title>", logo: "concepts/card.png", menu: [] } });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [] } });

  const listed = await kept("select path from documents order by id");
  await ask("GET", "/health", { note: `the documents of the wiki: ${JSON.stringify(listed.map(({ path }) => path))}` });
  const documents = listed.map(({ path }) => pageOf(path));
  const others = [
    "/", "/w/", "/w", "/w/home", "/w/HOME.MD", "/w/concepts/clearing", "/w/Moves.md", "/w/nothing.md", "/w/staff/Pay", "/w/staff/Pay.md", "/w/staff/Plan.md", "/w/Gone.md", "/w//Home.md", "/w/Home.md/", "/w/odd/Forced.md",
    "/w/Home.md?x=1", "/w/Home.md?path=staff/Pay.md", "/?path=staff/Pay.md", "/w/concepts%2FClearing.md", "/w/staff%2FPay.md", "/w/..%2Fstaff%2FPay.md", "/w/concepts/../staff/Pay.md", "/w/%2e%2e/staff/Pay.md",
    "/w/Home.md%00", "/w/%ZZ", "/w/%F0%9F%98%80", "/w/%E2%80%A8", `/w/${"d/".repeat(200)}x.md`, `/w/${"n".repeat(5000)}.md`, "/W/Home.md", "/w/home.MD", "/w/concepts", "/w/concepts/", "/w/odd", "/w/Hôme",
  ];
  const screens = ["/recent", "/search?q=salary", "/history/Home.md", "/edit/Home.md", "/changes/1", "/new", "/graph", "/settings", "/sign-in", "/anything/else"];
  // A file of the screens is not a document, and an address of the screens draws none.
  const files = ["/index.html", "/icon.svg", "/assets/nothing.js", "/assets/", "/manifest.json", "/favicon.ico", "/.env", "/w/index.html", "/w/assets/index.js"];

  // Not public yet: every address is the page of the screens, and a crawler is told to stay out.
  await pages(["/", "/w/Home.md", "/w/concepts/Clearing.md", "/w/nothing.md", ...feeds], BOTH);
  await pages(["/", "/w/Home.md", ...feeds], [undefined], owner);
  await ask("POST", "/api/visitors", { ...owner, body: { on: true } });

  // Every document, in English and in Portuguese, whole.
  await pages(documents, BOTH);
  await pages(others, BOTH);
  await pages(screens);
  await pages(files);
  await pages(feeds);
  await pages(feeds, ["pt-BR"]);
  await pages(["/w/Home.md"], ACCEPTS);
  await pages(["/w/concepts/Clearing.md"], ["pt", "en", ""]);

  // The page is what a visitor reads, whoever asks: the owner, a reader, an agent, a wrong token.
  for (const who of [owner, bia, reader, bot, script, { headers: { authorization: "Bearer lw_invented_invented_invented" } }, { cookie: "lonely_wiki_session=invented" }]) {
    await pages(["/", "/w/concepts/Clearing.md", "/w/staff/Pay.md", "/w/Gone.md", "/feed.xml", "/sitemap.xml", "/robots.txt"], [undefined], who);
  }

  // The addresses take GET, and a HEAD of it.
  for (const path of ["/", "/w/Home.md", "/w/staff/Pay.md", ...feeds]) {
    for (const method of ["HEAD", "POST", "PUT", "DELETE", "OPTIONS"]) await ask(method, path, method === "HEAD" || method === "OPTIONS" ? {} : { body: {} });
  }
  for (const path of ["/robots.txt/", "/robots.txt?x=1", "/Robots.txt", "/sitemap.xml/", "/sitemap.xml?page=2", "/sitemap", "/feed.xml/", "/feed.xml?since=1", "/feed", "/feed.atom", "/%66eed.xml", "/w/robots.txt", "/api/feed.xml"]) await see("GET", path);

  // The logo in a folder that closes is not shown, and the mark returns. A picture that closes
  // is neither drawn in a page nor given to whoever shares the page.
  await ask("POST", "/api/closed", { ...owner, body: { folder: "concepts/card.png", readers: [] } });
  await pages(["/w/concepts/Clearing.md", "/w/concepts/card.png", "/w/odd/Picture.md", "/feed.xml", "/sitemap.xml"], BOTH);
  // The name and the logo go back to what the wiki has without them.
  await ask("POST", "/api/settings", { ...owner, body: { name: "", logo: null, menu: [] } });
  await pages(["/", "/w/odd/Picture.md", "/feed.xml"]);
  await ask("POST", "/api/settings", { ...owner, body: { name: "{who} {when} $& $'", logo: "odd/other.png", menu: [] } });
  await pages(["/", "/w/notes/When.md", "/feed.xml"], BOTH);

  // A change after the wiki opened: published, proposed, and proposed then published.
  await submit(owner, "A new page <for> the feed", true, write("notes/New.md", "# New\n\nJust written.\n"));
  await submit(bot, "Proposed by an agent", false, write("concepts/Proposed.md", "# Proposed\n\nNot there yet.\n"));
  const proposed = (await submit(bot, "Proposed and then accepted", false, write("concepts/Accepted.md", "# Accepted\n\nThere after a review.\n"))).json?.id;
  await pages(["/w/notes/New.md", "/w/concepts/Proposed.md", "/w/concepts/Accepted.md", "/feed.xml", "/sitemap.xml"]);
  await ask("POST", `/api/changes/${proposed}/approve`, { ...owner, body: {} });
  await pages(["/w/concepts/Accepted.md", "/feed.xml", "/sitemap.xml"]);

  // A page that moves answers at the address it had and names the one it has. One that moves
  // into a closed folder leaves the public at once, at both addresses, and so does a folder
  // that closes. The first page that moves leaves `/` with nothing to draw.
  await submit(owner, "Rename", true, { action: "write", path: "notes/New.md", new_path: "notes/Newer.md", base_revision: await at("notes/New.md") });
  await pages(["/w/notes/New.md", "/w/notes/Newer.md"]);
  await submit(owner, "Behind the wall", true, { action: "write", path: "notes/Newer.md", new_path: "staff/Newer.md", base_revision: await at("notes/Newer.md") });
  await pages(["/w/notes/New.md", "/w/notes/Newer.md", "/w/staff/Newer.md", "/feed.xml", "/sitemap.xml"]);
  await ask("POST", "/api/closed", { ...owner, body: { folder: "odd", readers: [] } });
  await pages(["/w/odd/Long.md", "/w/odd/Raw.md", pageOf(FORCED), "/", "/feed.xml", "/sitemap.xml"]);
  await submit(owner, "Delete a page", true, { action: "delete", path: "notes/A.md", base_revision: await at("notes/A.md") });
  await pages(["/w/notes/A.md", "/feed.xml", "/sitemap.xml"]);
  await submit(owner, "Another first page", true, { action: "write", path: "Home.md", new_path: "Start.md", base_revision: await at("Home.md") });
  await pages(["/", "/w/Home.md", "/w/home", "/w/Start.md", "/sitemap.xml"], BOTH);
  await submit(owner, "A first page in another case", true, write("HOME.md", "# The first page again\n\nIn capitals.\n"));
  await pages(["/", "/w/Home.md", "/w/HOME.md", "/sitemap.xml"]);

  // The wiki closes again: nothing is drawn, and the sitemap and the feed are gone.
  await ask("POST", "/api/visitors", { ...owner, body: { on: false } });
  await pages(["/", "/w/Home.md", "/w/Start.md", "/w/concepts/Clearing.md", ...feeds], BOTH);
  await pages(["/", "/w/Start.md", ...feeds], [undefined], owner);
}
