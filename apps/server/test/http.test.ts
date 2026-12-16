import { mkdtempSync } from "node:fs";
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

  it("gives a valid example of every kind", async () => {
    const paths = { page: "g.md", "lonely-chart": "g.lcl", excalidraw: "g.excalidraw", drawio: "g.drawio", bpmn: "g.bpmn" } as const;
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
    const built = await (await post("/api/story", { content: GUIDES["lonely-chart"].example })).json();
    expect(built.state).toBe("ready");
    const page = await app.request(`${base}/render/${built.hash}`, { headers: { cookie } });
    expect(page.headers.get("content-security-policy")).toMatch(/^sandbox allow-scripts/);
    expect(page.headers.get("content-security-policy")).not.toContain("allow-same-origin");
    const refused = await post("/api/changes", { message: "x", publish: true, edits: [{ action: "write", path: "s.lcl", content: "lcl: 1.0\nfoo" }] });
    expect(refused.status).toBe(422);
    expect((await refused.json()).error).toContain("LCL-P016");
  });
});
