import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import { createApp } from "../src/app.ts";
import { config } from "../src/config.ts";
import { openDb } from "../src/db.ts";
import { Principals } from "../src/principals.ts";
import { Stories } from "../src/stories.ts";
import { type EditInput, Wiki } from "../src/wiki.ts";

// Everything here goes through the addresses that a browser calls: a closed folder has to be
// closed in each of them, not in a function that one of them could forget.
let app: ReturnType<typeof createApp>;
let principals: Principals;
let owner: string;
let eva: string;
let evaId: number;
const base = "http://wiki.test";

beforeEach(async () => {
  const db = await openDb({});
  const wiki = new Wiki(db, new Stories({ command: config.lonelyChart, cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  principals = new Principals(db);
  app = createApp({ wiki, principals, web: "/nowhere" });
  owner = (await principals.create({ name: "Ana", kind: "person", role: "owner" })).token;
  const second = await principals.create({ name: "Eva", kind: "person", role: "editor" });
  [eva, evaId] = [second.token, second.principal.id];
});

const ask = async (token: string, path: string, body?: unknown, method = body ? "POST" : "GET") => {
  const response = await app.request(base + path, {
    method, headers: { authorization: `Bearer ${token}`, "content-type": "application/json" }, ...(body ? { body: JSON.stringify(body) } : {}),
  });
  const text = await response.text();
  return { status: response.status, text, json: () => JSON.parse(text) };
};
const publish = async (token: string, ...edits: EditInput[]) => ask(token, "/api/changes", { message: "x", publish: true, edits });
const write = (path: string, content: string, base_revision: number | null = null): EditInput => ({ action: "write", path, content, base_revision });
const close = (folder: string, ...readers: number[]) => ask(owner, "/api/closed", { folder, readers });

describe("a closed folder", () => {
  beforeEach(async () => {
    await publish(owner, write("open.md", "# Open\n\nSee [[Salaries]] and [[Nothing]]."), write("People/Salaries.md", "# Salaries\n\nSECRET words. [[open]]\n"));
    await close("people");
  });

  it("is in no answer to whoever may not read it", async () => {
    const id = (await ask(owner, "/api/document?path=People/Salaries.md")).json().revision;
    for (const path of ["/api/documents", "/api/document?path=open.md", "/api/search?q=secret", "/api/graph", "/api/export", "/api/changes", "/api/changes/1", "/api/history?path=open.md"]) {
      const { status, text } = await ask(eva, path);
      expect(status, path).toBe(200);
      expect(text, path).not.toMatch(/SECRET|People\/|"title":"Salaries"/);
    }
    for (const path of ["/api/document?path=people/salaries", "/api/history?path=People/Salaries.md", `/api/revisions/${id}`, `/raw/${id}`]) {
      expect((await ask(eva, path)).status, path).toBe(404);
    }
    expect((await ask(eva, `/api/revisions/${id}/restore`, {})).status).toBe(404);
    expect((await ask(eva, "/api/changes/1")).json()).toMatchObject({ closed: 1, edits: [{ path: "open.md" }] });
    expect((await ask(eva, "/api/upkeep")).json().missing.map((one: { target: string }) => one.target).sort()).toEqual(["Nothing", "Salaries"]);
    expect((await ask(eva, "/api/upkeep")).json().unlinked).toMatchObject([{ path: "open.md" }]);
    expect((await ask(owner, "/api/search?q=secret")).json()).toHaveLength(1);
    expect((await ask(eva, "/api/preview", { path: "x.md", content: "[[Salaries]]" })).json().html).toContain("missing");
  });

  it("opens to a reader that the owner names, and to everyone", async () => {
    await close("People/", evaId);
    expect((await ask(eva, "/api/document?path=People/Salaries.md")).status).toBe(200);
    const [closed] = (await ask(owner, "/api/access")).json().closed;
    expect(closed).toMatchObject({ path: "people/", page: false, mode: "read", readers: [evaId], groups: [] });
    await close("people");
    expect((await ask(eva, "/api/document?path=People/Salaries.md")).status).toBe(404);
    expect((await ask(eva, `/api/closed/${closed.id}`, {}, "DELETE")).status).toBe(403);
    expect((await ask(owner, `/api/closed/${closed.id}`, {}, "DELETE")).status).toBe(200);
    expect((await ask(eva, "/api/document?path=People/Salaries.md")).status).toBe(200);
  });

  it("closes a folder inside another one to who reads only the outer", async () => {
    await close("people", evaId);
    await publish(owner, write("people/board/x.md", "DEEP"));
    await close("people/board");
    expect((await ask(eva, "/api/documents")).json().map((one: { path: string }) => one.path)).toEqual(["open.md", "People/Salaries.md"]);
  });

  it("takes no edit, says no more than that, and keeps old versions closed after a move", async () => {
    for (const edit of [write("people/new.md", "x"), write("People/Salaries.md", "x"), { ...write("open.md", "x", 1), new_path: "people/x.md" }]) {
      const refused = await ask(eva, "/api/check", { edits: [edit] });
      expect(refused.status).toBe(403);
      expect(refused.text).toMatch(/is in a folder that is closed to Eva/);
    }
    const [warned] = (await ask(eva, "/api/check", { edits: [write("new.md", "[[Salaries]]")] })).json();
    expect(warned.warnings.join()).toMatch(/names no document/);
    const { revision } = (await ask(owner, "/api/document?path=People/Salaries.md")).json();
    await publish(owner, { action: "write", path: "People/Salaries.md", new_path: "public.md", content: "# Clean", base_revision: revision });
    const history = (await ask(eva, "/api/history?path=public.md")).json();
    expect(history).toHaveLength(1);
    expect((await ask(eva, `/api/revisions/${revision}`)).status).toBe(404);
    expect((await ask(eva, `/api/changes/${history[0].change}`)).status).toBe(404);
  });

  it("takes the older versions of a page that moves in", async () => {
    const { revision } = (await ask(owner, "/api/document?path=open.md")).json();
    await publish(owner, { action: "write", path: "open.md", new_path: "people/open.md", base_revision: revision });
    expect((await ask(eva, `/api/revisions/${revision}`)).status).toBe(404);
    expect((await ask(eva, "/api/changes")).json()).toEqual([]);
    expect((await ask(eva, "/api/document?path=open.md")).text).not.toMatch(/people\/open/);
  });

  it("lets only who reads a whole proposal decide it", async () => {
    const { id } = (await ask(owner, "/api/changes", { message: "x", publish: false, edits: [write("a.md", "a"), write("people/b.md", "b")] })).json();
    for (const decision of ["approve", "reject"]) expect((await ask(eva, `/api/changes/${id}/${decision}`, { note: "" })).status).toBe(403);
    expect((await ask(owner, `/api/changes/${id}/approve`, { note: "" })).status).toBe(200);
  });

  it("lends no drawing to a story of whoever may not read it", async () => {
    if (!config.lonelyChart) return;
    await publish(owner, write("people/org.mmd", "flowchart LR\n boss --> ana\n"));
    const story = "lcl: 1.0\ndocument: {id: t, title: T, language: en}\nmodel: {entities: [{id: a, title: A}]}\nviews: [{id: v, kind: mermaid, source: org.mmd, appearances: [{entity: a, node: boss}]}]\nstories: [{id: main, scenes: [{id: s, view: v}]}]\n";
    expect((await ask(owner, "/api/story", { path: "s.lcl", content: story })).json().state).toBe("ready");
    const refused = (await ask(eva, "/api/story", { path: "s.lcl", content: story })).json();
    expect(refused.state).toBe("refused");
    expect(refused.diagnostics).toMatch(/no file/);
    expect((await publish(eva, write("s.lcl", story))).status).toBe(422);
  });
});

describe("who made a document", () => {
  it("is its first author, beside who changed it last and how many times it changed", async () => {
    await publish(owner, write("a.md", "# A\n"));
    const first = (await ask(owner, "/api/document?path=a.md")).json();
    expect(first).toMatchObject({ created_by: "Ana", author: "Ana", revisions: 1 });
    await publish(eva, write("a.md", "# A\n\nMore.\n", first.revision));
    const now = (await ask(eva, "/api/document?path=a.md")).json();
    expect(now).toMatchObject({ created_by: "Ana", created_by_kind: "person", created_at: first.updated_at, author: "Eva", revisions: 2 });
  });

  it("is told to a visitor, without the number of revisions", async () => {
    await publish(owner, write("a.md", "# A\n"));
    await ask(owner, "/api/visitors", { on: true });
    const response = await app.request(`${base}/api/document?path=a.md`);
    expect(await response.json()).toMatchObject({ created_by: "Ana", revisions: null });
  });

  it("counts only the versions that the reader may see", async () => {
    await publish(owner, write("people/a.md", "# A\n"));
    await close("people");
    const { revision } = (await ask(owner, "/api/document?path=people/a.md")).json();
    await publish(eva, write("b.md", "# B\n"));
    await publish(owner, { action: "write", path: "people/a.md", new_path: "a.md", base_revision: revision });
    expect((await ask(owner, "/api/document?path=a.md")).json()).toMatchObject({ revisions: 2 });
    expect((await ask(eva, "/api/document?path=a.md")).json()).toMatchObject({ created_by: "Ana", revisions: 1 });
  });
});
