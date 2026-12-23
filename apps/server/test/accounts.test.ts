import { beforeEach, describe, expect, it } from "vitest";

import { createApp } from "../src/app.ts";
import { config } from "../src/config.ts";
import { openDb } from "../src/db.ts";
import { GUIDES } from "../src/guides.ts";
import { Mail, type Message } from "../src/mail.ts";
import { Brake, fingerprint, matches } from "../src/passwords.ts";
import { Principals } from "../src/principals.ts";
import { Stories } from "../src/stories.ts";
import { Wiki } from "../src/wiki.ts";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const base = "http://wiki.test";
const good = "correct horse battery";
let app: ReturnType<typeof createApp>;
let principals: Principals;
let ownerToken: string;

beforeEach(async () => {
  const db = await openDb({});
  principals = new Principals(db);
  app = createApp({ wiki: new Wiki(db, new Stories({ command: config.lonelyChart, cache: mkdtempSync(join(tmpdir(), "lw-test-")) })), principals, web: "/nowhere" });
  ownerToken = (await principals.ownerToken(false)) as string;
});

const ask = (method: string, path: string, cookie = "", body?: unknown) =>
  app.request(base + path, { method, headers: { ...(cookie ? { cookie } : {}), ...(method === "GET" ? {} : { "content-type": "application/json" }) }, ...(method === "GET" ? {} : { body: JSON.stringify(body ?? {}) }) });
const cookieOf = (response: Response) => (response.headers.get("set-cookie") ?? "").split(";")[0] ?? "";
const enter = async (body: unknown) => {
  const response = await ask("POST", "/api/session", "", body);
  return { status: response.status, cookie: cookieOf(response), body: await response.json() };
};

describe("passwords", () => {
  it("keeps a fingerprint with a salt, and matches only the same password", async () => {
    const [a, b] = await Promise.all([fingerprint(good), fingerprint(good)]);
    expect(a).not.toBe(b);
    expect(a).not.toContain(good);
    expect(await matches(good, a)).toBe(true);
    expect(await matches(`${good}x`, a)).toBe(false);
    expect(await matches("", null)).toBe(false);
    await expect(fingerprint("short")).rejects.toThrow(/12 to 200/);
  });

  it("stops guessing, and lets the person try again later", () => {
    let now = 0;
    const brake = new Brake(3, () => now);
    for (let i = 0; i < 3; i++) brake.take("ana@x.test");
    expect(() => brake.take("ana@x.test")).toThrow(/15 minutes/);
    brake.take("leo@x.test");
    now = 15 * 60_000 + 1;
    brake.take("ana@x.test");
  });
});

describe("following and email, over HTTP", () => {
  it("follows, lists the notices, and counts them for the sidebar", async () => {
    const owner = (await enter({ token: ownerToken })).cookie;
    const { token } = await (await ask("POST", "/api/access", owner, { name: "Bia Reis", kind: "person", role: "editor", email: "bia@x.test" })).json();
    const bia = (await enter({ token })).cookie;
    await ask("POST", "/api/changes", owner, { message: "Start", publish: true, edits: [{ action: "write", path: "concepts/Clearing.md", content: "a" }] });
    expect((await ask("POST", "/api/follow", bia, { folder: "concepts", on: true })).status).toBe(200);
    const read = async (cookie: string) => (await ask("GET", "/api/document?path=concepts/Clearing.md", cookie)).json();
    expect((await read(bia)).follows).toEqual({ document: false, folder: "concepts/" });
    expect((await read(owner)).follows).toEqual({ document: true, folder: null });
    await ask("POST", "/api/changes", owner, { message: "More", publish: true, edits: [{ action: "write", path: "concepts/Clearing.md", content: "b", base_revision: (await read(owner)).revision }] });
    expect(await (await ask("GET", "/api/me", bia)).json()).toMatchObject({ notices: 1, sends_mail: false, mail: "each", language: "en" });
    const [notice] = await (await ask("GET", "/api/notices", bia)).json();
    expect(notice).toMatchObject({ kind: "change", path: "concepts/Clearing.md", by: "owner", message: "More", read: false });
    await ask("POST", "/api/notices/read", bia, { ids: [notice.id] });
    expect((await (await ask("GET", "/api/me", bia)).json()).notices).toBe(0);
    expect(await (await ask("GET", "/api/following", bia)).json()).toEqual({ documents: [], folders: ["concepts/"] });
    await ask("POST", "/api/follow", bia, { path: "concepts/Clearing.md", on: true });
    await ask("POST", "/api/follow", bia, { folder: "concepts", on: false });
    expect((await read(bia)).follows).toEqual({ document: true, folder: null });
    await ask("POST", "/api/account/language", bia, { language: "pt" });
    await ask("POST", "/api/account/mail", bia, { mail: "off" });
    expect(await (await ask("GET", "/api/me", bia)).json()).toMatchObject({ mail: "off", language: "pt" });
    // A visitor has no account, so it follows nothing.
    await ask("POST", "/api/visitors", owner, { on: true });
    expect((await ask("POST", "/api/follow", "", { folder: "", on: true })).status).toBe(401);
  });

  it("says that it sends no email when the installation named no server", async () => {
    expect((await ask("POST", "/api/forgot", "", { email: "bia@x.test" })).status).toBe(404);
    expect(await (await ask("GET", "/api/sign-in")).json()).toMatchObject({ mail: false });
    const owner = (await enter({ token: ownerToken })).cookie;
    expect((await ask("POST", "/api/access", owner, { name: "Bia Reis", kind: "person", role: "editor", email: "bia@x.test", send: true })).status).toBe(409);
  });

  it("sends the address of a new person, and one for who forgot the password", async () => {
    const sent: Message[] = [];
    const db = await openDb({});
    principals = new Principals(db);
    let failing = false;
    const mail = new Mail(db, principals, {
      address: base, wait: 0,
      send: async (message) => { if (failing) throw new Error("The server of email refused the message."); sent.push(message); },
    });
    app = createApp({ wiki: new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) })), principals, web: "/nowhere", mail });
    const owner = (await enter({ token: (await principals.ownerToken(false)) as string })).cookie;
    const made = await (await ask("POST", "/api/access", owner, { name: "Bia Reis", kind: "person", role: "editor", email: "bia@x.test", send: true })).json();
    expect(made).toMatchObject({ sent: true });
    const first = /sign-in#(lw_\S+)/.exec(sent[0]?.text ?? "")?.[1];
    expect(first).toBe(made.token);
    const bia = (await enter({ token: first })).cookie;
    expect((await ask("POST", "/api/account", bia, { password: good })).status).toBe(200);
    expect((await enter({ token: first })).status).toBe(401);

    for (const email of ["bia@x.test", "nobody@x.test"]) expect(await (await ask("POST", "/api/forgot", "", { email })).json()).toEqual({});
    expect(sent).toHaveLength(2);
    const again = /sign-in#(lw_\S+)/.exec(sent[1]?.text ?? "")?.[1];
    const back = await enter({ token: again });
    expect(back.body).toMatchObject({ name: "Bia Reis" });
    expect(await (await ask("GET", "/api/me", back.cookie)).json()).toMatchObject({ has_password: false, sends_mail: true });
    expect((await enter({ token: again })).status).toBe(401);
    expect((await enter({ email: "bia@x.test", password: good })).status).toBe(401);

    // A message that fails leaves the address with the owner, who gives it another way.
    failing = true;
    const { principal } = made as { principal: { id: number } };
    const renewed = await (await ask("POST", `/api/access/${principal.id}/renew`, owner, { send: true })).json();
    expect(renewed).toMatchObject({ sent: false, mail_problem: "The server of email refused the message." });
    expect((await enter({ token: renewed.token })).body).toMatchObject({ name: "Bia Reis" });
  });
});

describe("webhooks, over HTTP", () => {
  it("lets only the owner name an address, and shows its secret once", async () => {
    const owner = (await enter({ token: ownerToken })).cookie;
    const { token } = await (await ask("POST", "/api/access", owner, { name: "Bia Reis", kind: "person", role: "editor", email: "bia@x.test" })).json();
    const bia = (await enter({ token })).cookie;
    expect((await ask("GET", "/api/webhooks", bia)).status).toBe(403);
    expect((await ask("POST", "/api/webhooks", bia, { url: "https://a.test/", events: ["published"] })).status).toBe(403);
    const made = await (await ask("POST", "/api/webhooks", owner, { url: "https://a.test/hook", events: ["published", "comment"] })).json();
    expect(made.secret).toMatch(/^lwh_/);
    const listed = await (await ask("GET", "/api/webhooks", owner)).json();
    expect(listed).toMatchObject({ webhooks: [{ id: made.id, url: "https://a.test/hook", events: ["published", "comment"] }], events: ["published", "proposed", "rejected", "comment"] });
    expect(JSON.stringify(listed)).not.toContain(made.secret);
    expect((await ask("POST", "/api/webhooks", owner, { url: "ftp://a.test/", events: ["published"] })).status).toBe(400);
    expect((await ask("DELETE", `/api/webhooks/${made.id}`, owner)).status).toBe(200);
    expect((await (await ask("GET", "/api/webhooks", owner)).json()).webhooks).toEqual([]);
  });
});

describe("an account", () => {
  it("starts from the address in the log, which then opens nothing", async () => {
    const first = await enter({ token: ownerToken });
    expect((await ask("POST", "/api/account", first.cookie, { password: good })).status).toBe(409);
    const chosen = await ask("POST", "/api/account", first.cookie, { email: "Ana@X.test", password: good });
    expect(chosen.status).toBe(200);
    expect((await ask("GET", "/api/me", cookieOf(chosen))).status).toBe(200);
    expect((await ask("GET", "/api/me", first.cookie)).status).toBe(401);
    expect((await enter({ token: ownerToken })).status).toBe(401);

    const again = await enter({ email: " ana@x.test", password: good });
    expect(again.status).toBe(200);
    expect(await (await ask("GET", "/api/me", again.cookie)).json()).toMatchObject({ role: "owner", email: "ana@x.test", has_password: true, visitor: false });
    expect((await ask("POST", "/api/account", again.cookie, { password: "another long password" })).status).toBe(403);
    expect((await ask("POST", "/api/account", again.cookie, { current: good, password: "another long password" })).status).toBe(200);
    expect((await enter({ email: "ana@x.test", password: good })).status).toBe(401);
  });

  it("starts again from the server when the owner loses the password", async () => {
    const session = await principals.setPassword((await principals.byToken(ownerToken))!, { email: "ana@x.test", password: good });
    expect(await principals.ownerToken(false)).toBeNull();
    const fresh = (await principals.ownerToken(true)) as string;
    expect(await principals.byToken(session)).toBeNull();
    expect((await enter({ email: "ana@x.test", password: good })).status).toBe(401);
    const { cookie } = await enter({ token: fresh });
    expect((await ask("POST", "/api/account", cookie, { password: "another long password" })).status).toBe(200);
  });

  it("says the same for a wrong password and for an unknown email", async () => {
    await principals.setPassword((await principals.byToken(ownerToken))!, { email: "ana@x.test", password: good });
    const [wrong, unknown] = [await enter({ email: "ana@x.test", password: "x" }), await enter({ email: "who@x.test", password: "x" })];
    expect([wrong.status, unknown.status]).toEqual([401, 401]);
    expect(wrong.body).toEqual(unknown.body);
    for (let i = 0; i < 9; i++) await enter({ email: "ana@x.test", password: "x" });
    expect((await enter({ email: "ana@x.test", password: good })).status).toBe(429);
  });

  it("lets a person choose a password but not an email, and the owner start it again", async () => {
    const owner = (await enter({ token: ownerToken })).cookie;
    const { principal, token } = await principals.create({ name: "Leo", kind: "person", role: "reader", email: "leo@x.test" });
    const leo = (await enter({ token })).cookie;
    await ask("POST", "/api/account", leo, { email: "boss@x.test", password: good });
    const inside = await enter({ email: "leo@x.test", password: good });
    expect(inside.status).toBe(200);
    expect((await ask("POST", `/api/access/${principal.id}/renew`, inside.cookie)).status).toBe(403);
    const renewed = await (await ask("POST", `/api/access/${principal.id}/renew`, owner)).json();
    expect((await ask("GET", "/api/me", inside.cookie)).status).toBe(401);
    expect((await enter({ email: "leo@x.test", password: good })).status).toBe(401);
    expect((await enter({ token: renewed.token })).status).toBe(200);
  });

  it("is never an agent's, and ends when it is revoked", async () => {
    const bot = await principals.create({ name: "bot", kind: "agent", role: "proposer" });
    await expect(principals.setPassword(bot.principal, { email: "bot@x.test", password: good })).rejects.toThrow(/Only a person/);
    const { principal } = await principals.create({ name: "Leo", kind: "person", role: "reader", email: "leo@x.test" });
    await principals.setPassword(principal, { password: good });
    await principals.revoke(principal.id);
    expect((await enter({ email: "leo@x.test", password: good })).status).toBe(401);
  });
});

describe("a visitor", () => {
  const write = (cookie: string, edits: unknown[]) => ask("POST", "/api/changes", cookie, { message: "x", publish: true, edits });
  const png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

  it("reads nothing until the owner opens the wiki, and nothing after it closes", async () => {
    const owner = (await enter({ token: ownerToken })).cookie;
    expect((await ask("GET", "/api/documents")).status).toBe(401);
    expect((await ask("POST", "/api/visitors", "", { on: true })).status).toBe(401);
    await ask("POST", "/api/visitors", owner, { on: true });
    expect(await (await ask("GET", "/api/me")).json()).toMatchObject({ visitor: true, role: "reader", email: null, can: { propose: false, publish: false, manage: false, comment: false } });
    await ask("POST", "/api/visitors", owner, { on: false });
    expect((await ask("GET", "/api/me")).status).toBe(401);
  });

  it("gives a file as a download, never as a page of the wiki", async () => {
    const owner = (await enter({ token: ownerToken })).cookie;
    const pdf = Buffer.from("%PDF-1.7\n%%EOF\n", "latin1").toString("base64");
    await write(owner, [{ action: "write", path: "rules/Fees 2026.pdf", content: pdf }]);
    const file = await (await ask("GET", `/api/document?path=${encodeURIComponent("rules/Fees 2026.pdf")}`, owner)).json();
    const raw = await ask("GET", `/raw/${file.revision}`, owner);
    expect(raw.status).toBe(200);
    expect(raw.headers.get("content-type")).toBe("application/pdf");
    expect(raw.headers.get("content-disposition")).toBe("attachment; filename*=UTF-8''Fees%202026.pdf");
    expect(raw.headers.get("x-content-type-options")).toBe("nosniff");
    expect(raw.headers.get("content-security-policy")).toBe("default-src 'none'; sandbox");
    expect(Buffer.from(await raw.arrayBuffer()).toString("latin1")).toBe("%PDF-1.7\n%%EOF\n");
    expect((await ask("GET", `/raw/${file.revision}`)).status).toBe(401);
  });

  it("reads what is published now, outside the closed folders, and only that", async () => {
    const owner = (await enter({ token: ownerToken })).cookie;
    await write(owner, [{ action: "write", path: "Home.md", content: "old secret" }, { action: "write", path: "staff/Pay.md", content: "salary" }, { action: "write", path: "Gone.md", content: "gone" }, { action: "write", path: "a.png", content: png }]);
    const read = async (path: string) => (await ask("GET", `/api/document?path=${path}`, owner)).json();
    const [home, gone, image] = [await read("Home.md"), await read("Gone.md"), await read("a.png")];
    await write(owner, [{ action: "write", path: "Home.md", content: "open, see [[staff/Pay]]", base_revision: home.revision }, { action: "delete", path: "Gone.md", base_revision: gone.revision }]);
    await ask("POST", "/api/closed", owner, { folder: "staff", readers: [] });
    await ask("POST", "/api/visitors", owner, { on: true });

    const shown = await (await ask("GET", "/api/document?path=Home.md")).json();
    expect(shown.content).toContain("open");
    expect(shown.links[0].path).toBeNull();
    expect((await (await ask("GET", "/api/documents")).json()).map((one: any) => one.path)).toEqual(["a.png", "Home.md"]);
    for (const path of ["staff/Pay.md", "Gone.md"]) expect((await ask("GET", `/api/document?path=${path}`)).status).toBe(404);
    expect(await (await ask("GET", "/api/search?q=salary")).json()).toEqual([]);
    expect((await ask("GET", `/raw/${image.revision}`)).status).toBe(200);
    const before = await read("a.png");
    await write(owner, [{ action: "delete", path: "a.png", base_revision: before.revision }]);
    expect((await ask("GET", `/raw/${image.revision}`)).status).toBe(404);

    for (const path of ["history?path=Home.md", `revisions/${home.revision}`, "changes", "comments?path=Home.md", "upkeep", "export", "access", "close?q=x"]) {
      expect([path, (await ask("GET", `/api/${path}`)).status]).toEqual([path, 401]);
    }
    for (const [path, body] of [["changes", {}], ["story", { path: "a.lcl", content: "x" }], ["preview", {}], ["comments", {}], ["account", { password: good }]] as const) {
      expect([path, (await ask("POST", `/api/${path}`, "", body)).status]).toEqual([path, 401]);
    }
    expect((await ask("POST", "/mcp")).status).toBe(401);
  });

  it("gets the published story without sending one", async () => {
    const owner = (await enter({ token: ownerToken })).cookie;
    await write(owner, [{ action: "write", path: "told.lcl", content: GUIDES["lonely-chart"].example }, { action: "write", path: "Home.md", content: "x" }]);
    await ask("POST", "/api/visitors", owner, { on: true });
    const response = await ask("GET", "/api/story?path=told.lcl");
    expect(response.status).toBe(200);
    const story = await response.json();
    if (config.lonelyChart) expect((await ask("GET", `/render/${story.hash}`)).status).toBe(200);
    expect((await ask("GET", "/api/story?path=Home.md")).status).toBe(404);
    // A Mermaid diagram is drawn by the browser from its text, so the server builds nothing for it.
    await write(owner, [{ action: "write", path: "flow.mmd", content: "flowchart LR\n  a[One] --> b[Two]\n" }]);
    expect((await ask("GET", "/api/story?path=flow.mmd")).status).toBe(404);
  });
});
