import { mkdtempSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StreamableHTTPClientTransport } from "@modelcontextprotocol/sdk/client/streamableHttp.js";
import { beforeEach, describe, expect, it } from "vitest";

import { createApp } from "../src/app.ts";
import { config } from "../src/config.ts";
import { openDb } from "../src/db.ts";
import { exampleEdits } from "../src/example.ts";
import { GUIDES } from "../src/guides.ts";
import { renderPage } from "../src/markdown.ts";
import { Principals } from "../src/principals.ts";
import { Sources } from "../src/sources.ts";
import { Stories } from "../src/stories.ts";
import { Wiki } from "../src/wiki.ts";

let app: ReturnType<typeof createApp>;
let wiki: Wiki;
let principals: Principals;
let cookie: string;
const base = "http://wiki.test";

beforeEach(async () => {
  const db = await openDb({});
  wiki = new Wiki(db, new Stories({ command: config.lonelyChart, cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  principals = new Principals(db);
  app = createApp({ wiki, principals, web: "/nowhere" });
  const token = await principals.ownerToken(false);
  const response = await app.request(`${base}/api/session`, {
    method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ token }),
  });
  cookie = (response.headers.get("set-cookie") ?? "").split(";")[0] ?? "";
});

const post = (path: string, body: unknown, headers: Record<string, string> = {}) =>
  app.request(base + path, { method: "POST", headers: { "content-type": "application/json", cookie, ...headers }, body: JSON.stringify(body) });

describe("the API", () => {
  it("asks for a session, and refuses a write from another site", async () => {
    expect((await app.request(`${base}/api/documents`)).status).toBe(401);
    expect((await app.request(`${base}/api/documents`, { headers: { cookie } })).status).toBe(200);
    const body = { message: "x", publish: true, edits: [{ action: "write", path: "a.md", content: "x" }] };
    expect((await post("/api/changes", body, { origin: "http://evil.test" })).status).toBe(403);
    expect((await post("/api/changes", body, { "content-type": "text/plain" })).status).toBe(403);
    expect((await post("/api/changes", body, { origin: base, host: "wiki.test" })).status).toBe(200);
  });

  it("gives the documents close to a text, and papers only where the installation asks for them", async () => {
    await post("/api/changes", { message: "x", publish: true, edits: [
      { action: "write", path: "Settlement.md", content: "# Settlement\n\nThe banks pay each other the net amounts.\n" },
      { action: "write", path: "Today.md", content: "# Today\n" },
    ] });
    const related = await post("/api/related", { path: "Today.md", text: "When do the banks pay?" });
    expect((await related.json()).map((one: { path: string }) => one.path)).toEqual(["Settlement.md"]);
    // A reader writes nothing, so the wiki searches nothing for them.
    const { token } = await principals.create({ name: "Eva", kind: "person", role: "reader" });
    const asReader = (path: string, init: RequestInit = {}) => app.request(base + path, { ...init, headers: { authorization: `Bearer ${token}`, "content-type": "application/json" } });
    expect((await asReader("/api/related", { method: "POST", body: JSON.stringify({ path: "Today.md", text: "banks" }) })).status).toBe(403);

    expect((await app.request(`${base}/api/sources?q=banks`, { headers: { cookie } })).status).toBe(404);
    expect((await (await app.request(`${base}/api/me`, { headers: { cookie } })).json()).sources).toBe(false);
    const asked: string[] = [];
    const sources = new Sources({ fetch: async (input) => {
      asked.push(new URL(String(input)).searchParams.get("query.bibliographic") ?? "");
      return new Response(JSON.stringify({ message: { items: [{ DOI: "10.1000/a", title: ["Netting"] }] } }));
    } });
    app = createApp({ wiki, principals, web: "/nowhere", sources });
    expect((await (await app.request(`${base}/api/me`, { headers: { cookie } })).json()).sources).toBe(true);
    const papers = await app.request(`${base}/api/sources?q=net%20settlement`, { headers: { cookie } });
    expect((await papers.json())[0]).toMatchObject({ title: "Netting", url: "https://doi.org/10.1000/a" });
    expect(asked).toEqual(["net settlement"]);
    expect((await asReader("/api/sources?q=banks")).status).toBe(403);
    expect(asked).toHaveLength(1);
  });

  it("answers a conflict with what is wrong", async () => {
    const body = { message: "x", publish: true, edits: [{ action: "write", path: "a.md", content: "x" }] };
    await post("/api/changes", body);
    expect((await post("/api/changes", body)).status).toBe(409);
    const response = await post("/api/changes", { ...body, edits: [{ action: "write", path: "a.md", content: "y" }] });
    expect(response.status).toBe(422);
    expect((await response.json()).details[0].problems[0]).toMatch(/exists/);
  });

  it("does not let an agent's token open the screens", async () => {
    const { token } = await principals.create({ name: "bot", kind: "agent", role: "proposer" });
    expect((await post("/api/session", { token })).status).toBe(401);
  });
});

describe("pages as HTML", () => {
  const find = (target: string) => (target === "b" ? { path: "x/b c.md", kind: "page" as const, title: 'B "q"', revision: 7 } : null);
  it("never runs what a page writes", () => {
    const { html } = renderPage('<script>alert(1)</script> [x](javascript:alert(1)) [[b|<img onerror=1>]] [[" onclick="x]]', find);
    expect(html).not.toMatch(/<script|<img|href="javascript|" onclick/);
  });
  it("draws links, embeds, missing targets and headings", () => {
    const { html, headings } = renderPage("# Olá [[b]]\n\n![[b]] [[nope]] [[b#A part]]\n\n# Olá b", find);
    expect(html).toContain('href="/w/x/b%20c.md"');
    expect(html).toContain('class="embed" data-path="x/b c.md"');
    expect(html).toContain('class="missing" href="/new?path=nope"');
    expect(html).toContain("#a-part");
    expect(headings.map((one) => one.id)).toEqual(["ola-b", "ola-b-1"]);
  });
});

describe("the layer for agents", () => {
  const connect = async (role: "reader" | "proposer") => {
    const { token } = await principals.create({ name: `bot-${role}`, kind: "agent", role });
    const client = new Client({ name: "test", version: "1" });
    await client.connect(new StreamableHTTPClientTransport(new URL(`${base}/mcp`), {
      requestInit: { headers: { authorization: `Bearer ${token}` } },
      fetch: async (input, init) => app.request(String(input), init as RequestInit),
    }));
    const call = async (name: string, args: Record<string, unknown> = {}) => {
      const result = (await client.callTool({ name, arguments: args })) as { isError?: boolean; content: { text: string }[] };
      const text = result.content[0]?.text ?? "";
      return { failed: result.isError === true, text, json: () => JSON.parse(text) };
    };
    return { client, call };
  };

  it("refuses a request without a token", async () => {
    expect((await app.request(`${base}/mcp`, { method: "POST", body: "{}" })).status).toBe(401);
  });

  it("shows a reader no tool that writes", async () => {
    const { client } = await connect("reader");
    const names = (await client.listTools()).tools.map((one) => one.name);
    expect(names).toContain("search");
    expect(names).not.toContain("propose_change");
  });

  it("searches, proposes, waits for a person, and reads the decision", async () => {
    const { call } = await connect("proposer");
    const proposed = await call("propose_change", { message: "Add it", edits: [{ action: "write", path: "pay.md", content: "# Pagamentos" }] });
    const { id, status } = proposed.json();
    expect(status).toBe("proposed");
    expect((await call("search", { query: "pagamento" })).json()).toEqual([]);
    expect((await post(`/api/changes/${id}/approve`, { note: "ok" })).status).toBe(200);
    expect((await call("get_change", { id })).json()).toMatchObject({ status: "published", note: "ok" });
    expect((await call("read_document", { path: "pay.md" })).json().title).toBe("Pagamentos");
    const refused = await call("propose_change", { message: "x", publish: true, edits: [{ action: "write", path: "z.md", content: "z" }] });
    expect(refused).toMatchObject({ failed: true });
    expect(refused.text).toMatch(/Propose the change instead/);
    expect((await principals.calls()).map((one) => one.tool)).toContain("propose_change");
  });

  it("says what the wiki is and what this agent may do in it", async () => {
    await post("/api/closed", { folder: "decisions/", readers: [], mode: "write" });
    const { token } = await principals.create({ name: "scribe", kind: "agent", role: "proposer", publish_under: ["drafts"] });
    const client = new Client({ name: "test", version: "1" });
    await client.connect(new StreamableHTTPClientTransport(new URL(`${base}/mcp`), {
      requestInit: { headers: { authorization: `Bearer ${token}` } }, fetch: async (input, init) => app.request(String(input), init as RequestInit),
    }));
    const about = JSON.parse(((await client.callTool({ name: "about", arguments: {} })) as { content: { text: string }[] }).content[0]?.text ?? "");
    expect(about).toMatchObject({
      wiki: "lonely-wiki", you: { name: "scribe", role: "proposer", publishes_alone_under: ["drafts/"], only_some_change: ["decisions/"] },
      documents: 0, stories_checked: Boolean(config.lonelyChart),
    });
    expect(about.kinds.map((one: { kind: string }) => one.kind)).toEqual(["page", "lonely-chart", "excalidraw", "drawio", "bpmn", "mermaid", "image", "file"]);
    // A reader is told that it writes nothing.
    const reader = await connect("reader");
    expect((await reader.call("about")).json().you).toMatchObject({ role: "reader", publishes_alone_under: [] });
  });

  it("tells what was published lately, the newest first, and nothing of a closed folder", async () => {
    const write = (path: string, content: string, message: string) => post("/api/changes", { message, publish: true, edits: [{ action: "write", path, content }] });
    await write("a.md", "# A", "First");
    await write("people/pay.md", "# Pay", "Closed");
    await write("b.md", "# B", "Second");
    await post("/api/closed", { folder: "people/", readers: [] });
    const { call } = await connect("reader");
    const all = (await call("recent_changes")).json();
    expect(all.map((one: { message: string }) => one.message)).toEqual(["Second", "First"]);
    expect(all[0]).toMatchObject({ author: "owner", documents: [{ path: "b.md", title: "B", kind: "page", created: true }] });
    const since = (await call("recent_changes", { since: all[1].at })).json();
    expect(since.map((one: { message: string }) => one.message)).toEqual(["Second"]);
    expect((await call("recent_changes", { limit: 1 })).json()).toHaveLength(1);
    expect((await call("recent_changes", { since: "yesterday" }))).toMatchObject({ failed: true });
  });

  it("gives the passages that several readers highlighted, and nothing of who or what they wrote", async () => {
    await post("/api/changes", { message: "x", publish: true, edits: [{ action: "write", path: "fees.md", content: "# Fees\n\nThe fee is one percent of the sale. It is charged at settlement.\n" }] });
    for (const name of ["Eva", "Bia", "Caio"]) {
      const { token } = await principals.create({ name, kind: "person", role: "reader" });
      const response = await app.request(`${base}/api/highlights`, {
        method: "POST", headers: { "content-type": "application/json", authorization: `Bearer ${token}` },
        body: JSON.stringify({ path: "fees.md", quote: "The fee is one percent of the sale.", note: `a private note of ${name}` }),
      });
      expect(response.status).toBe(200);
    }
    const { call } = await connect("reader");
    const answer = await call("highlighted", { path: "fees.md" });
    expect(answer.json()).toEqual({ path: "fees.md", at_least: 3, passages: [{ quote: "The fee is one percent of the sale.", readers: 3 }] });
    expect(answer.text).not.toMatch(/private note|Eva|Bia|Caio/);
    await post("/api/changes", { message: "x", publish: true, edits: [{ action: "write", path: "flow.mmd", content: "flowchart LR\n  a --> b\n" }] });
    expect((await call("highlighted", { path: "flow.mmd" })).json().passages).toEqual([]);
    expect(await call("highlighted", { path: "nothing.md" })).toMatchObject({ failed: true });
  });

  it("offers the templates of a kind with its guide, and says how an image and a file are sent", async () => {
    await post("/api/changes", { message: "x", publish: true, edits: [
      { action: "write", path: "templates/Decision.md", content: "---\ntitle: A decision\n---\n## Context\n" },
      { action: "write", path: "templates/Flow.mmd", content: "flowchart LR\n  a --> b\n" },
    ] });
    const { call } = await connect("proposer");
    const page = (await call("writing_guide", { kind: "page" })).json();
    expect(page.templates).toEqual([{ path: "templates/Decision.md", title: "A decision" }]);
    expect((await call("writing_guide", { kind: "bpmn" })).json().templates).toEqual([]);
    const image = (await call("writing_guide", { kind: "image" })).json();
    expect(image.how).toMatch(/base64/);
    const sent = await call("propose_change", { message: "A picture", edits: [{ action: "write", path: "pictures/dot.png", content: image.example }] });
    expect(sent.json().status).toBe("proposed");
    expect((await call("writing_guide", { kind: "file" })).json().how).toMatch(/base64/);
  });

  it("gives a valid example of every kind", async () => {
    const paths = { page: "g.md", "lonely-chart": "g.lcl", excalidraw: "g.excalidraw", drawio: "g.drawio", bpmn: "g.bpmn", mermaid: "g.mmd", image: "g.png", file: "g.csv" } as const;
    const reports = await wiki.check(Object.entries(GUIDES).map(([kind, { example }]) => ({
      action: "write" as const, path: paths[kind as keyof typeof paths], content: example,
    })));
    expect(reports.flatMap((one) => one.problems)).toEqual([]);
  });
});

it("ships an example without problems, with one page left to write", async () => {
  const reports = await wiki.check(exampleEdits());
  expect(reports.length).toBeGreaterThan(8);
  expect(reports.flatMap((one) => one.problems)).toEqual([]);
  expect(reports.flatMap((one) => one.warnings).filter((one) => one.includes("[["))).toEqual(["`[[Fraud score]]` names no document, or more than one."]);
});

describe.skipIf(!config.lonelyChart)("stories, with the compiler of lonely-chart", () => {
  it("plays a story in an origin of its own, and refuses one with an error", async () => {
    const built = await (await post("/api/story", { path: "g.lcl", content: GUIDES["lonely-chart"].example })).json();
    expect(built.state).toBe("ready");
    const page = await app.request(`${base}/render/${built.hash}`, { headers: { cookie } });
    expect(page.headers.get("content-security-policy")).toMatch(/^sandbox allow-scripts/);
    expect(page.headers.get("content-security-policy")).not.toContain("allow-same-origin");
    const refused = await post("/api/changes", { message: "x", publish: true, edits: [{ action: "write", path: "s.lcl", content: "lcl: 1.0\nfoo" }] });
    expect(refused.status).toBe(422);
    expect((await refused.json()).error).toContain("LCL-P016");
  });

  const told = (source: string) => `lcl: 1.0\ndocument: {id: t, title: Told, language: en}\nmodel: {entities: [{id: a, title: A}]}\nviews: [{id: v, kind: mermaid, source: ${source}, appearances: [{entity: a, node: a}]}]\nstories: [{id: main, scenes: [{id: s, view: v}]}]\n`;
  const save = (...edits: Record<string, unknown>[]) => post("/api/changes", { message: "x", publish: true, edits });
  const state = async (path: string) => {
    const { content } = await wiki.read(path);
    return (await wiki.story(path, content)).state;
  };

  it("draws the documents a story names, also from the same change and after they move", async () => {
    expect((await save({ action: "write", path: "d/s.lcl", content: told("flow.mmd") })).status).toBe(422);
    expect((await save({ action: "write", path: "d/s.lcl", content: told("flow.mmd") }, { action: "write", path: "d/flow.mmd", content: "flowchart LR\n a --> b\n" })).status).toBe(200);
    expect(await state("d/s.lcl")).toBe("ready");
    const story = await wiki.read("d/s.lcl");
    expect(await wiki.outgoing(story.id)).toMatchObject([{ path: "d/flow.mmd", relation: "draws" }]);
    const { revision } = await wiki.read("d/flow.mmd");
    expect((await save({ action: "write", path: "d/flow.mmd", new_path: "elsewhere/way.mmd", base_revision: revision })).status).toBe(200);
    expect(await state("d/s.lcl")).toBe("ready");
  });

  it("builds again when a drawing changes, and warns when the change stops a story", async () => {
    await save({ action: "write", path: "s.lcl", content: told("flow.mmd") }, { action: "write", path: "flow.mmd", content: "flowchart LR\n a --> b\n" });
    const { content } = await wiki.read("s.lcl");
    const before = await wiki.story("s.lcl", content);
    const { revision } = await wiki.read("flow.mmd");
    const write = (text: string) => ({ action: "write" as const, path: "flow.mmd", content: text, base_revision: revision });
    const [bad] = await wiki.check([write("flowchart LR\n z --> b\n")]);
    expect(bad?.problems).toEqual([]);
    expect(bad?.warnings.join()).toMatch(/`s\.lcl` shows this and would stop playing/);
    expect((await wiki.check([{ action: "delete", path: "flow.mmd", base_revision: revision }]))[0]?.warnings.join()).toMatch(/would stop playing/);
    expect((await wiki.check([write("flowchart LR\n a --> c\n")]))[0]?.warnings).toEqual([]);
    await save(write("flowchart LR\n a --> c\n"));
    const after = await wiki.story("s.lcl", content);
    expect(after.state).toBe("ready");
    expect(after.state === "ready" && before.state === "ready" && after.hash !== before.hash).toBe(true);
  });

  it("takes a Mermaid diagram of any kind, and says where a wrong one is wrong", async () => {
    const kinds = ["flowchart LR\n a --> b\n", "stateDiagram-v2\n [*] --> Authorized\n Authorized --> [*]\n", "classDiagram\n class Payment\n", "pie title Outcomes\n \"Approved\" : 92\n \"Declined\" : 8\n"];
    const reports = await wiki.check(kinds.map((content, index) => ({ action: "write" as const, path: `kinds/${index}.mmd`, content })));
    expect(reports.flatMap((one) => one.problems)).toEqual([]);
    const [wrong, unknown] = await wiki.check([
      { action: "write", path: "bad.mmd", content: "flowchart LR\n a --> \n" },
      { action: "write", path: "what.mmd", content: "a drawing of something\n" },
    ]);
    expect(wrong?.problems.join()).toMatch(/line 2, column 8: Expected a node id/);
    expect(unknown?.problems.join()).toMatch(/first line names the kind of diagram/);
    expect((await save({ action: "write", path: "bad.mmd", content: "flowchart LR\n a --> \n" })).status).toBe(422);
  });

  it("colors code, draws formulas, numbers the notes and shows the tasks of a page", () => {
    const draw = (text: string, id?: string) => renderPage(text, () => null, id).html;
    const code = draw("```ts\nconst a: string = \"<script>\"; // why\n```\n\n```nothing-known\n<b>plain</b>\n```\n");
    expect(code).toContain('<span class="hljs-keyword">const</span>');
    expect(code).toContain('<span class="hljs-comment">// why</span>');
    expect(code).toContain("&lt;script&gt;");
    expect(code).toContain("&lt;b&gt;plain&lt;/b&gt;");
    expect(code).not.toMatch(/<script|<b>/);

    const math = draw("Area $a^2$ and price $5 and $10.\n\n$$\n\\frac{1}{2}\n$$\n");
    expect(math.match(/class="katex"/g)).toHaveLength(2);
    expect(math).toContain('class="katex-display"');
    expect(math).toContain("price $5 and $10.");
    // The server draws with the KaTeX whose styles the screens load: another version names its classes differently.
    const versionOf = (from: string) => JSON.parse(readFileSync(createRequire(from).resolve("katex/package.json"), "utf8")).version;
    const plugin = createRequire(import.meta.url).resolve("@vscode/markdown-it-katex");
    expect(versionOf(plugin)).toBe(versionOf(join(import.meta.dirname, "../../web/package.json")));
    // A formula that is wrong, or that asks for a link or a script, is shown and does nothing.
    const hostile = draw("$\\href{javascript:alert(1)}{x}$ $\\frac{$ $\\htmlData{onclick=1}{x}$");
    expect(hostile).not.toMatch(/<a\s|\shref=|\sonclick=|data-|<script/);

    const notes = draw("The rule[^why] holds.\n\n[^why]: Because of the fee.\n", "c7");
    expect(notes).toContain('class="footnote-ref"');
    expect(notes).toContain('<section class="footnotes">');
    expect(notes).toContain('id="fn-c7-1"');
    expect(draw("The rule[^why] holds.\n\n[^why]: Because of the fee.\n")).toContain('id="fn1"');

    const tasks = draw("- [ ] Ask the issuer\n- [x] Read the rule\n- A plain item\n- [x]no space\n");
    expect(tasks).toContain('<li class="task"><input type="checkbox" disabled aria-label="To do"> Ask the issuer</li>');
    expect(tasks).toContain('<li class="task"><input type="checkbox" disabled checked aria-label="Done"> Read the rule</li>');
    expect(tasks).toContain("<li>A plain item</li>");
    expect(tasks).toContain("<li>[x]no space</li>");
  });

  it("draws a Mermaid diagram written in a page, and warns when it is wrong", async () => {
    const { html } = renderPage("Before\n\n```mermaid\nflowchart LR\n  a[\"<b>\"] --> b\n```\n\n```js\nlet a;\n```\n", () => null);
    expect(html).toContain('<div class="mermaid-block" data-source="flowchart LR\n  a[&quot;&lt;b&gt;&quot;] --&gt; b\n"></div>');
    expect(html).toContain('<pre><code class="language-js">');
    const [good, bad] = await wiki.check([
      { action: "write", path: "good.md", content: "```mermaid\nsequenceDiagram\n  Shop->>Acquirer: authorize\n```\n" },
      { action: "write", path: "bad.md", content: "Text\n\n```mermaid\nflowchart LR\n a --> \n```\n" },
    ]);
    expect(good).toMatchObject({ problems: [], warnings: [] });
    expect(bad?.problems).toEqual([]);
    expect(bad?.warnings.join()).toMatch(/A Mermaid diagram of this page cannot be drawn.*line 2, column 8/s);
  });

  it("plays a story written in XML", async () => {
    const xml = `<?xml version="1.0" encoding="UTF-8"?>
<lcl xmlns="https://github.com/ortisun/lonely-chart/lcl/1.0" version="1.0">
  <!-- [[flow.mmd]] -->
  <document id="x" title="In XML" language="en"/>
  <model><entities><entity id="a" title="A"/></entities></model>
  <views><mermaid id="v" source="flow.mmd"><appearances><appearance entity="a" node="a"/></appearances></mermaid></views>
  <stories><story id="main"><scenes><scene id="s" view="v"/></scenes></story></stories>
</lcl>
`;
    const saved = await save({ action: "write", path: "x.lcl.xml", content: xml }, { action: "write", path: "flow.mmd", content: "flowchart LR\n a --> b\n" });
    expect(await saved.json()).toMatchObject({ status: "published" });
    expect(await wiki.read("x.lcl.xml")).toMatchObject({ title: "In XML", kind: "lonely-chart" });
    expect(await state("x.lcl.xml")).toBe("ready");
  });
});
