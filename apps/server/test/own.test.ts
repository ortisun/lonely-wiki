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

// What makes a wiki its people's: its name and logo, the menu of the owner, and the favorites
// of each person. Everything is asked through the addresses that a browser calls.
let app: ReturnType<typeof createApp>;
let principals: Principals;
let owner: string;
let eva: string;
let evaId: number;
let agent: string;
const base = "http://wiki.test";
const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

beforeEach(async () => {
  const db = await openDb({});
  const wiki = new Wiki(db, new Stories({ command: config.lonelyChart, cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  principals = new Principals(db);
  app = createApp({ wiki, principals, web: "/nowhere" });
  owner = (await principals.create({ name: "Ana", kind: "person", role: "owner" })).token;
  const second = await principals.create({ name: "Eva", kind: "person", role: "editor" });
  [eva, evaId] = [second.token, second.principal.id];
  agent = (await principals.create({ name: "bot", kind: "agent", role: "proposer" })).token;
});

const ask = async (token: string, path: string, body?: unknown, method = body ? "POST" : "GET") => {
  const response = await app.request(base + path, {
    method, headers: { ...(token ? { authorization: `Bearer ${token}` } : {}), "content-type": "application/json" }, ...(body ? { body: JSON.stringify(body) } : {}),
  });
  const bytes = Buffer.from(await response.arrayBuffer());
  return { status: response.status, headers: response.headers, bytes, text: bytes.toString("utf8"), json: () => JSON.parse(bytes.toString("utf8")) };
};
const publish = async (token: string, ...edits: EditInput[]) => ask(token, "/api/changes", { message: "x", publish: true, edits });
const write = (path: string, content: string, base_revision: number | null = null): EditInput => ({ action: "write", path, content, base_revision });
const read = async (path: string) => (await ask(owner, `/api/document?path=${encodeURIComponent(path)}`)).json();
const close = (folder: string, ...readers: number[]) => ask(owner, "/api/closed", { folder, readers });
const settings = (changes: Record<string, unknown>, token = owner) => ask(token, "/api/settings", { name: "", logo: null, menu: [], ...changes });
const wikiOf = async (token: string) => (await ask(token, "/api/me")).json().wiki;

describe("the name and the logo of the wiki", () => {
  beforeEach(async () => {
    await publish(owner, write("Home.md", "# Home"), write("brand/logo.png", PIXEL), write("staff/seal.png", PIXEL), write("staff/Pay.md", "salary"));
  });

  it("has no name and no logo until the owner gives them", async () => {
    expect((await ask("", "/api/sign-in")).json()).toMatchObject({ name: "", logo: null });
    expect(await wikiOf(owner)).toEqual({ name: "", logo: null, menu: [] });
    expect((await ask("", "/logo")).status).toBe(404);
  });

  it("shows the name to whoever is not signed in, and to everyone who is", async () => {
    expect((await settings({ name: "  Payments   handbook " })).status).toBe(200);
    expect((await ask("", "/api/sign-in")).json()).toMatchObject({ name: "Payments handbook", logo: null });
    expect(await wikiOf(eva)).toMatchObject({ name: "Payments handbook" });
    expect((await ask(owner, "/api/settings")).json()).toMatchObject({ name: "Payments handbook", logo: null, menu: [] });
  });

  it("lets only the owner change it", async () => {
    expect((await settings({ name: "Mine" }, eva)).status).toBe(403);
    expect((await ask(eva, "/api/settings")).status).toBe(403);
    expect((await settings({ name: "Mine" }, "")).status).toBe(401);
    expect((await ask("", "/api/settings")).status).toBe(401);
    expect((await ask("", "/api/sign-in")).json().name).toBe("");
  });

  it("refuses a name that is too long", async () => {
    const refused = await settings({ name: "x".repeat(61) });
    expect(refused.status).toBe(400);
    expect(refused.json().error).toMatch(/60 characters/);
    expect((await settings({ name: "x".repeat(60) })).status).toBe(200);
  });

  it("serves the logo, and only it, without a session", async () => {
    expect((await settings({ logo: "brand/logo.png" })).status).toBe(200);
    const { logo } = (await ask("", "/api/sign-in")).json();
    expect(logo).toMatch(/^\/logo\?v=\d+$/);
    expect((await wikiOf(eva)).logo).toBe(logo);
    const image = await ask("", logo);
    expect(image.status).toBe(200);
    expect(image.headers.get("content-type")).toBe("image/png");
    expect(image.headers.get("x-content-type-options")).toBe("nosniff");
    expect(image.headers.get("content-security-policy")).toBe("default-src 'none'; sandbox");
    expect(image.bytes.toString("base64")).toBe(PIXEL);
    // The address names no document, so it can give no other one.
    const other = (await read("staff/seal.png")).revision;
    expect((await ask("", `/logo?v=${other}`)).bytes.toString("base64")).toBe(PIXEL);
    expect((await ask("", `/raw/${other}`)).status).toBe(401);
    expect((await ask("", `/logo/${other}`)).headers.get("content-type")).not.toMatch(/image/);
  });

  it("answers that the logo did not change to a browser that has it", async () => {
    await settings({ logo: "brand/logo.png" });
    const first = await ask("", "/logo");
    const again = await app.request(`${base}/logo`, { headers: { "if-none-match": first.headers.get("etag") ?? "" } });
    expect(again.status).toBe(304);
  });

  it("takes only an image that the wiki holds", async () => {
    for (const [logo, reason] of [["Home.md", /not an image/], ["brand/none.png", /no document/], ["staff/Pay.md", /not an image/]] as const) {
      const refused = await settings({ logo });
      expect([logo, refused.status]).toEqual([logo, 400]);
      expect(refused.json().error).toMatch(reason);
    }
    expect((await ask("", "/logo")).status).toBe(404);
  });

  it("refuses a logo in a closed folder, and says why", async () => {
    await close("staff");
    const refused = await settings({ logo: "staff/seal.png" });
    expect(refused.status).toBe(400);
    expect(refused.json().error).toMatch(/closed folder.*sign-in page shows the logo to everyone/);
    expect((await ask(owner, "/api/settings")).json().images).toEqual([{ path: "brand/logo.png", closed: false }, { path: "staff/seal.png", closed: true }]);
  });

  it("shows no logo once its folder is closed, even to who reads the folder, and says why to the owner", async () => {
    await settings({ name: "Payments", logo: "staff/seal.png" });
    expect((await ask("", "/logo")).status).toBe(200);
    await close("staff", evaId);
    expect((await ask("", "/logo")).status).toBe(404);
    expect((await ask(eva, "/logo")).status).toBe(404);
    expect((await ask("", "/api/sign-in")).json()).toMatchObject({ name: "Payments", logo: null });
    expect((await wikiOf(eva)).logo).toBeNull();
    expect((await ask(owner, "/api/settings")).json().logo).toEqual({ path: "staff/seal.png", problem: "closed" });
  });

  it("shows no logo once the image is deleted, and follows it when it moves or changes", async () => {
    await settings({ logo: "brand/logo.png" });
    const before = await read("brand/logo.png");
    await publish(owner, { action: "write", path: "brand/logo.png", new_path: "pictures/mark.png", base_revision: before.revision });
    expect((await ask(owner, "/api/settings")).json().logo).toEqual({ path: "pictures/mark.png", problem: null });
    const moved = await read("pictures/mark.png");
    expect((await ask("", "/api/sign-in")).json().logo).toBe(`/logo?v=${moved.revision}`);
    expect((await ask("", "/logo")).status).toBe(200);
    await publish(owner, { action: "delete", path: "pictures/mark.png", base_revision: moved.revision });
    expect((await ask("", "/logo")).status).toBe(404);
    expect((await ask("", "/api/sign-in")).json().logo).toBeNull();
    expect((await ask(owner, "/api/settings")).json().logo).toEqual({ path: "pictures/mark.png", problem: "gone" });
  });

  it("takes the logo away", async () => {
    await settings({ logo: "brand/logo.png" });
    await settings({ logo: null });
    expect((await ask("", "/logo")).status).toBe(404);
    expect((await ask(owner, "/api/settings")).json().logo).toBeNull();
  });
});

describe("the menu of the owner", () => {
  beforeEach(async () => {
    await publish(owner, write("Home.md", "# Home"), write("guides/Start here.md", "# Start"), write("staff/Pay.md", "salary"), write("map.mmd", "flowchart LR\n  a --> b\n"));
    await close("staff");
  });
  const menu = [
    { label: "Start here", to: "guides/Start here.md" },
    { label: " Status ", to: " https://status.example.com/now?x=1 " },
    { label: "Pay", to: "staff/Pay.md" },
    { label: "The map", to: "map.mmd" },
  ];

  it("is shown in its order, each link to a document or to an outside address", async () => {
    expect((await settings({ menu })).status).toBe(200);
    expect((await wikiOf(owner)).menu).toEqual([
      { label: "Start here", path: "guides/Start here.md", kind: "page" },
      { label: "Status", url: "https://status.example.com/now?x=1" },
      { label: "Pay", path: "staff/Pay.md", kind: "page" },
      { label: "The map", path: "map.mmd", kind: "mermaid" },
    ]);
    expect((await ask(owner, "/api/settings")).json().menu).toEqual([
      { label: "Start here", to: "guides/Start here.md", missing: false },
      { label: "Status", to: "https://status.example.com/now?x=1", missing: false },
      { label: "Pay", to: "staff/Pay.md", missing: false },
      { label: "The map", to: "map.mmd", missing: false },
    ]);
    await settings({ menu: [menu[3], menu[0]] });
    expect((await wikiOf(eva)).menu.map((one: any) => one.label)).toEqual(["The map", "Start here"]);
  });

  it("hides a link to a document from whoever does not read it", async () => {
    await settings({ menu });
    expect((await wikiOf(eva)).menu.map((one: any) => one.label)).toEqual(["Start here", "Status", "The map"]);
    expect(JSON.stringify(await wikiOf(eva))).not.toMatch(/Pay|staff/);
    await ask(owner, "/api/visitors", { on: true });
    expect((await wikiOf("")).menu.map((one: any) => one.label)).toEqual(["Start here", "Status", "The map"]);
    await close("staff", evaId);
    expect((await wikiOf(eva)).menu.map((one: any) => one.label)).toEqual(["Start here", "Status", "Pay", "The map"]);
    // The sign-in page of a wiki that is not public gets the name and the logo, never the menu.
    expect((await ask("", "/api/sign-in")).json().menu).toBeUndefined();
  });

  it("follows a document that moves, and drops one that was deleted", async () => {
    await settings({ menu });
    const start = await read("guides/Start here.md");
    await publish(owner, { action: "write", path: start.path, new_path: "Begin.md", base_revision: start.revision });
    expect((await wikiOf(eva)).menu[0]).toEqual({ label: "Start here", path: "Begin.md", kind: "page" });
    const moved = await read("Begin.md");
    await publish(owner, { action: "delete", path: "Begin.md", base_revision: moved.revision });
    expect((await wikiOf(eva)).menu.map((one: any) => one.label)).toEqual(["Status", "The map"]);
    expect((await ask(owner, "/api/settings")).json().menu[0]).toEqual({ label: "Start here", to: "Begin.md", missing: true });
  });

  it("checks every value again", async () => {
    const refusals: [unknown[], RegExp][] = [
      [[{ label: "Old", to: "http://example.com" }], /Link 1, Old: an outside address starts with `https:\/\/`/],
      [[{ label: "Run", to: "javascript:alert(1)" }], /starts with `https:\/\/`/],
      [[{ label: "Data", to: "data:text/html,x" }], /starts with `https:\/\/`/],
      [[{ label: "Near", to: "//example.com/x" }], /no document/],
      [[{ label: "Bad", to: "https://" }], /not an address/],
      [[{ label: "Secret", to: "https://ana:pw@example.com/" }], /user or a password/],
      [[menu[0], { label: "   ", to: "Home.md" }], /Link 2 needs a label/],
      [[{ label: "x".repeat(41), to: "Home.md" }], /at most 40 characters/],
      [[{ label: "Nothing", to: "Nowhere.md" }], /Link 1, Nothing: there is no document at `Nowhere.md`/],
      [[{ label: "Empty", to: "  " }], /needs a document or an outside address/],
      [Array.from({ length: 13 }, (_, index) => ({ label: `Link ${index}`, to: "Home.md" })), /at most 12 links/],
    ];
    for (const [links, reason] of refusals) {
      const refused = await settings({ menu: links });
      expect([reason, refused.status]).toEqual([reason, 400]);
      expect(refused.json().error).toMatch(reason);
    }
    expect((await wikiOf(owner)).menu).toEqual([]);
    expect((await settings({ menu: Array.from({ length: 12 }, (_, index) => ({ label: `Link ${index}`, to: "Home.md" })) })).status).toBe(200);
  });
});

describe("a template", () => {
  it("is an ordinary document that upkeep does not ask anyone to link", async () => {
    await publish(owner, write("Home.md", "# Home"), write("Alone.md", "# Alone"), write("Templates/Decision.md", "**{{title}}.** By {{author}} on {{date}}."), write("notes/templates/Old.md", "old"));
    expect((await ask(eva, "/api/documents")).json().map((one: any) => one.path)).toContain("Templates/Decision.md");
    expect((await ask(eva, "/api/search?q=author")).json().map((one: any) => one.path)).toEqual(["Templates/Decision.md"]);
    expect((await ask(eva, "/api/upkeep")).json().unlinked.map((one: any) => one.path)).toEqual(["Alone.md", "Home.md", "notes/templates/Old.md"]);
  });
});

describe("favorites", () => {
  beforeEach(async () => {
    await publish(owner, write("Home.md", "# Home"), write("Clearing.md", "# Clearing"), write("staff/Pay.md", "salary"));
  });
  const mark = (token: string, path: string, on = true) => ask(token, "/api/favorite", { path, on });
  const ids = async (token: string) => (await ask(token, "/api/favorites")).json();

  it("belong to each person, on and off", async () => {
    const [home, clearing] = [await read("Home.md"), await read("Clearing.md")];
    expect(await ids(eva)).toEqual([]);
    expect((await mark(eva, "Home.md")).status).toBe(200);
    await mark(eva, "Clearing.md");
    await mark(eva, "Clearing.md");
    await mark(owner, "Clearing.md");
    expect((await ids(eva)).sort()).toEqual([home.id, clearing.id].sort());
    expect(await ids(owner)).toEqual([clearing.id]);
    await mark(eva, "Home.md", false);
    expect(await ids(eva)).toEqual([clearing.id]);
  });

  it("drop a deleted document, and one the person no longer reads", async () => {
    const [home, pay] = [await read("Home.md"), await read("staff/Pay.md")];
    await mark(eva, "Home.md");
    await mark(eva, "staff/Pay.md");
    expect((await ids(eva)).sort()).toEqual([home.id, pay.id].sort());
    await close("staff");
    expect(await ids(eva)).toEqual([home.id]);
    expect((await mark(eva, "staff/Pay.md")).status).toBe(404);
    await close("staff", evaId);
    expect((await ids(eva)).sort()).toEqual([home.id, pay.id].sort());
    await publish(owner, { action: "delete", path: "Home.md", base_revision: home.revision });
    expect(await ids(eva)).toEqual([pay.id]);
    expect((await mark(eva, "Home.md")).status).toBe(409);
    expect((await mark(eva, "Nowhere.md")).status).toBe(404);
  });

  it("are not for a visitor or an agent", async () => {
    await ask(owner, "/api/visitors", { on: true });
    expect((await ask("", "/api/favorites")).status).toBe(401);
    expect((await mark("", "Home.md")).status).toBe(401);
    expect((await ask(agent, "/api/favorites")).status).toBe(403);
    expect((await mark(agent, "Home.md")).status).toBe(403);
  });
});
