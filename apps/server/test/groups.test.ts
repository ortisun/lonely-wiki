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

// Groups, a rule for one page, and a folder that only some people change. As in the tests of the
// closed folders, everything goes through the addresses that a browser calls.
let app: ReturnType<typeof createApp>;
let principals: Principals;
const token: Record<string, string> = {};
const id: Record<string, number> = {};
const base = "http://wiki.test";

beforeEach(async () => {
  const db = await openDb({});
  const wiki = new Wiki(db, new Stories({ command: config.lonelyChart, cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  principals = new Principals(db);
  app = createApp({ wiki, principals, web: "/nowhere" });
  for (const [name, role] of [["Ana", "owner"], ["Eva", "editor"], ["Bia", "editor"], ["Caio", "proposer"], ["Rui", "reader"]] as const) {
    const made = await principals.create({ name, kind: "person", role });
    [token[name], id[name]] = [made.token, made.principal.id];
  }
});

const ask = async (who: string, path: string, body?: unknown, method = body ? "POST" : "GET") => {
  const response = await app.request(base + path, {
    method, headers: { authorization: `Bearer ${token[who]}`, "content-type": "application/json", host: "wiki.test" }, ...(body ? { body: JSON.stringify(body) } : {}),
  });
  const text = await response.text();
  return { status: response.status, text, json: () => JSON.parse(text) };
};
const write = (path: string, content: string, base_revision: number | null = null): EditInput => ({ action: "write", path, content, base_revision });
const publish = (who: string, ...edits: EditInput[]) => ask(who, "/api/changes", { message: "x", publish: true, edits });
const propose = (who: string, ...edits: EditInput[]) => ask(who, "/api/changes", { message: "x", publish: false, edits });
const revisionOf = async (path: string): Promise<number> => (await ask("Ana", `/api/document?path=${encodeURIComponent(path)}`)).json().revision;
const group = async (name: string, ...members: string[]): Promise<number> =>
  (await ask("Ana", "/api/groups", { name, members: members.map((one) => id[one]) })).json().id;
const rules = async () => (await ask("Ana", "/api/access")).json().closed as { id: number; path: string; page: boolean; mode: string; readers: number[]; groups: number[] }[];

describe("a group", () => {
  it("is made, renamed, given other members and removed by the owner only", async () => {
    expect((await ask("Eva", "/api/groups", { name: "People team", members: [] })).status).toBe(403);
    const made = await ask("Ana", "/api/groups", { name: " People team ", members: [id.Eva, id.Caio, 9999] });
    expect(made.status).toBe(200);
    const number = made.json().id;
    expect((await ask("Ana", "/api/access")).json().groups).toEqual([{ id: number, name: "People team", members: [id.Eva, id.Caio] }]);

    expect((await ask("Ana", "/api/groups", { name: "people TEAM", members: [] })).status).toBe(409);
    expect((await ask("Ana", "/api/groups", { name: "  ", members: [] })).status).toBe(400);

    expect((await ask("Ana", `/api/groups/${number}`, { name: "People", members: [id.Bia] })).status).toBe(200);
    expect((await ask("Ana", "/api/access")).json().groups).toEqual([{ id: number, name: "People", members: [id.Bia] }]);

    expect((await ask("Eva", `/api/groups/${number}`, {}, "DELETE")).status).toBe(403);
    expect((await ask("Ana", `/api/groups/${number}`, {}, "DELETE")).status).toBe(200);
    expect((await ask("Ana", "/api/access")).json().groups).toEqual([]);
    expect((await ask("Ana", `/api/groups/${number}`, {}, "DELETE")).status).toBe(404);
  });

  it("reads a closed folder through its members, and stops when someone leaves it", async () => {
    await publish("Ana", write("People/Salaries.md", "# Salaries\n\nSECRET words.\n"));
    const team = await group("People team", "Eva");
    expect((await ask("Ana", "/api/closed", { folder: "people", readers: [id.Caio], groups: [team] })).status).toBe(200);
    expect(await rules()).toMatchObject([{ path: "people/", page: false, mode: "read", readers: [id.Caio], groups: [team] }]);

    expect((await ask("Eva", "/api/document?path=People/Salaries.md")).status).toBe(200);
    expect((await ask("Caio", "/api/document?path=People/Salaries.md")).status).toBe(200);
    expect((await ask("Bia", "/api/document?path=People/Salaries.md")).status).toBe(404);
    expect((await ask("Bia", "/api/search?q=secret")).text).not.toMatch(/Salaries/);

    await ask("Ana", `/api/groups/${team}`, { name: "People team", members: [id.Bia] });
    expect((await ask("Eva", "/api/document?path=People/Salaries.md")).status).toBe(404);
    expect((await ask("Bia", "/api/document?path=People/Salaries.md")).status).toBe(200);

    // Who follows the wiki is told of a change there only when they read it, by a group too.
    for (const who of ["Bia", "Rui"]) await ask(who, "/api/follow", { folder: "", on: true });
    await publish("Ana", write("People/Salaries.md", "# Salaries\n\nSECRET and new words.\n", await revisionOf("People/Salaries.md")));
    expect((await ask("Bia", "/api/notices")).json()).toMatchObject([{ path: "People/Salaries.md" }]);
    expect((await ask("Rui", "/api/notices")).json()).toEqual([]);

    // A group that is removed opens nothing: the folder stays closed to its members.
    await ask("Ana", `/api/groups/${team}`, {}, "DELETE");
    expect((await ask("Bia", "/api/document?path=People/Salaries.md")).status).toBe(404);
    expect(await rules()).toMatchObject([{ path: "people/", readers: [id.Caio], groups: [] }]);
  });
});

describe("a rule for one page", () => {
  beforeEach(async () => {
    await publish("Ana", write("open.md", "# Open\n\nSee [[Salaries]]."), write("People/Salaries.md", "# Salaries\n\nSECRET words.\n"), write("People/Salaries.md.md", "# Not it\n"), write("People/Team.md", "# Team\n"));
  });

  it("closes that page and no other, in every answer", async () => {
    expect((await ask("Ana", "/api/closed", { folder: "people/salaries.md", readers: [id.Bia] })).status).toBe(200);
    expect(await rules()).toMatchObject([{ path: "People/Salaries.md", page: true, mode: "read", readers: [id.Bia] }]);

    for (const path of ["/api/documents", "/api/document?path=open.md", "/api/search?q=secret", "/api/graph", "/api/export"]) {
      const { status, text } = await ask("Eva", path);
      expect(status, path).toBe(200);
      expect(text, path).not.toMatch(/SECRET|"title":"Salaries"/);
    }
    expect((await ask("Eva", "/api/document?path=People/Salaries.md")).status).toBe(404);
    expect((await ask("Eva", "/api/document?path=People/Team.md")).status).toBe(200);
    expect((await ask("Eva", "/api/document?path=People/Salaries.md.md")).status).toBe(200);
    expect((await ask("Bia", "/api/document?path=People/Salaries.md")).json()).toMatchObject({ path: "People/Salaries.md", limits: { read: true, write: false } });
    // A path that the wiki has is read as it was asked, even when the same path with `.md` exists too.
    expect((await ask("Ana", "/api/document?path=People/Salaries.md")).json().title).toBe("Salaries");
  });

  it("follows the page when it moves", async () => {
    await ask("Ana", "/api/closed", { folder: "People/Salaries.md", readers: [] });
    const moved = await publish("Ana", { action: "write", path: "People/Salaries.md", new_path: "Pay/What we pay.md", base_revision: await revisionOf("People/Salaries.md") });
    expect(moved.status, moved.text).toBe(200);
    expect(await rules()).toMatchObject([{ path: "Pay/What we pay.md", page: true }]);
    expect((await ask("Eva", "/api/document?path=Pay/What we pay.md")).status).toBe(404);
    expect((await ask("Eva", "/api/documents")).text).not.toMatch(/What we pay|Salaries\.md"/);
  });

  it("is refused for a page that the wiki does not have, and is one rule for each page", async () => {
    expect((await ask("Ana", "/api/closed", { folder: "People/Nothing.md", readers: [] })).status).toBe(404);
    await ask("Ana", "/api/closed", { folder: "People/Salaries.md", readers: [] });
    await ask("Ana", "/api/closed", { folder: "people/salaries.md", readers: [id.Eva], mode: "write" });
    expect(await rules()).toMatchObject([{ path: "People/Salaries.md", mode: "write", readers: [id.Eva] }]);
    const [rule] = await rules();
    expect((await ask("Ana", `/api/closed/${rule?.id}`, {}, "DELETE")).status).toBe(200);
    expect(await rules()).toEqual([]);
  });
});

describe("a folder that only some people change", () => {
  let team: number;
  beforeEach(async () => {
    await publish("Ana", write("Policies/Leave.md", "# Leave\n\nTwenty days.\n"), write("open.md", "# Open\n"));
    team = await group("People team", "Bia");
    await ask("Ana", "/api/closed", { folder: "policies", readers: [], groups: [team], mode: "write" });
  });

  it("is read by everyone", async () => {
    for (const who of ["Eva", "Bia", "Caio", "Rui"]) expect((await ask(who, "/api/document?path=Policies/Leave.md")).status, who).toBe(200);
    expect((await ask("Eva", "/api/search?q=twenty")).text).toMatch(/Leave/);
  });

  it("is changed by the owner and by whom the rule names, and proposed by the others", async () => {
    const revision = await revisionOf("Policies/Leave.md");
    const refused = await publish("Eva", write("Policies/Leave.md", "# Leave\n\nThirty days.\n", revision));
    expect(refused.status).toBe(403);
    expect(refused.text).toMatch(/Only some people change `Policies\/Leave.md`. Propose the change instead/);
    expect((await publish("Eva", write("Policies/New.md", "# New\n"))).status).toBe(403);
    expect((await publish("Eva", { action: "write", path: "open.md", new_path: "Policies/open.md", base_revision: await revisionOf("open.md") })).status).toBe(403);
    expect((await publish("Eva", { action: "delete", path: "Policies/Leave.md", base_revision: revision })).status).toBe(403);
    expect((await ask("Eva", `/api/revisions/${revision}/restore`, {})).status).not.toBe(200);

    expect((await ask("Eva", "/api/document?path=Policies/Leave.md")).json()).toMatchObject({ may_publish: false, limits: { read: false, write: true } });
    expect((await ask("Bia", "/api/document?path=Policies/Leave.md")).json()).toMatchObject({ may_publish: true, limits: { read: false, write: true } });
    expect((await ask("Eva", "/api/document?path=open.md")).json()).toMatchObject({ may_publish: true, limits: { read: false, write: false } });

    expect((await publish("Bia", write("Policies/Leave.md", "# Leave\n\nTwenty-two days.\n", revision))).status).toBe(200);
    expect((await publish("Ana", write("Policies/Leave.md", "# Leave\n\nTwenty-five days.\n", await revisionOf("Policies/Leave.md")))).status).toBe(200);
  });

  it("has its proposals decided by whom the rule names", async () => {
    const proposed = await propose("Eva", write("Policies/Leave.md", "# Leave\n\nThirty days.\n", await revisionOf("Policies/Leave.md")));
    expect(proposed.status).toBe(200);
    const change = proposed.json().id;
    for (const decision of ["approve", "reject"]) {
      const refused = await ask("Eva", `/api/changes/${change}/${decision}`, { note: "" });
      expect(refused.status, decision).toBe(403);
      expect(refused.text).toMatch(/Only some people change `Policies\/Leave.md`. One of them decides/);
    }
    expect((await ask("Bia", `/api/changes/${change}/approve`, { note: "" })).status).toBe(200);
    expect((await ask("Rui", "/api/document?path=Policies/Leave.md")).json().content).toMatch(/Thirty days/);
  });

  it("gives nobody more than their role", async () => {
    await ask("Ana", "/api/closed", { folder: "policies", readers: [id.Caio, id.Rui], groups: [], mode: "write" });
    const revision = await revisionOf("Policies/Leave.md");
    expect((await publish("Caio", write("Policies/Leave.md", "# Leave\n\nForty days.\n", revision))).status).toBe(403);
    expect((await propose("Caio", write("Policies/Leave.md", "# Leave\n\nForty days.\n", revision))).status).toBe(200);
    expect((await propose("Rui", write("Policies/Leave.md", "# Leave\n\nFifty days.\n", revision))).status).toBe(403);
  });

  it("tells an agent that it proposes there", async () => {
    const agent = await principals.create({ name: "Bot", kind: "agent", role: "proposer", publish_under: ["policies/", "notes/"] });
    token.Bot = agent.token;
    expect((await publish("Bot", write("notes/A.md", "# A\n"))).status).toBe(200);
    expect((await publish("Bot", write("Policies/B.md", "# B\n"))).status).toBe(403);
    expect((await propose("Bot", write("Policies/B.md", "# B\n"))).status).toBe(200);
  });
});
