import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import { createApp } from "../src/app.ts";
import { type Db, openDb } from "../src/db.ts";
import { type Principal, Principals, VISITOR } from "../src/principals.ts";
import { Reads } from "../src/reads.ts";
import { Stories } from "../src/stories.ts";
import { View } from "../src/view.ts";
import { type EditInput, Wiki } from "../src/wiki.ts";

let db: Db;
let wiki: Wiki;
let principals: Principals;
let reads: Reads;
let now: Date;
let ana: Principal;
let bia: Principal;
let agent: Principal;
let anaToken: string;

beforeEach(async () => {
  db = await openDb({});
  wiki = new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  principals = new Principals(db);
  now = new Date("2026-12-23T12:00:00Z");
  reads = new Reads(db, () => now);
  const owner = await principals.create({ name: "Ana", kind: "person", role: "owner" });
  [ana, anaToken] = [owner.principal, owner.token];
  bia = (await principals.create({ name: "Bia", kind: "person", role: "reader" })).principal;
  agent = (await principals.create({ name: "claude", kind: "agent", role: "proposer" })).principal;
});

const write = (message: string, ...edits: EditInput[]) => wiki.submit(ana, { message, publish: true, edits });
const page = (path: string, content = "text"): EditInput => ({ action: "write", path, content });
const view = async (person: Principal) => new View(wiki, person, await principals.hidden(person));
const later = (minutes: number) => { now = new Date(now.getTime() + minutes * 60_000); };
const aged = (path: string, days: number) => db.query(
  "update revisions set created_at = now() - make_interval(days => $2) where document_id = (select id from documents where path = $1)", [path, days],
);
const day = (offset: number) => new Date(Date.now() + offset * 86_400_000).toISOString().slice(0, 10);

describe("the day a page is reviewed by", () => {
  it("is kept with the document, and leaves with the key", async () => {
    await write("Start", page("Fees.md", "---\nreview: 2027-03-01\n---\nFees"));
    const fees = await wiki.read("Fees.md") as { revision: number; review_on: string | null };
    expect(fees.review_on).toBe("2027-03-01");
    await wiki.submit(ana, { message: "No review", publish: true, edits: [{ action: "write", path: "Fees.md", content: "Fees", base_revision: fees.revision }] });
    expect((await wiki.read("Fees.md") as { review_on: string | null }).review_on).toBeNull();
  });

  it("puts in the upkeep the pages whose day passed or comes within two weeks, the latest first", async () => {
    await write("Start", page("Late.md", `---\nreview: ${day(-40)}\n---\nx`), page("Soon.md", `---\nreview: ${day(10)}\n---\nx`), page("Far.md", `---\nreview: ${day(90)}\n---\nx`),
      page("Gone.md", `---\nreview: ${day(-5)}\n---\nx`), page("board/Plan.md", `---\nreview: ${day(-1)}\n---\nx`));
    const gone = await wiki.read("Gone.md") as { revision: number };
    await wiki.submit(ana, { message: "Remove", publish: true, edits: [{ action: "delete", path: "Gone.md", base_revision: gone.revision }] });
    expect((await wiki.upkeep()).review).toEqual([
      { path: "Late.md", title: "Late", review_on: day(-40), days: -40 }, { path: "board/Plan.md", title: "Plan", review_on: day(-1), days: -1 }, { path: "Soon.md", title: "Soon", review_on: day(10), days: 10 },
    ]);
    expect((await wiki.upkeep(["board/"])).review.map(({ path }) => path)).toEqual(["Late.md", "Soon.md"]);
  });

  it("puts in the upkeep what nobody changed in a year and has no day of review", async () => {
    await write("Start", page("Old.md"), page("Older.mmd", "flowchart LR\n  a --> b\n"), page("Kept.md", `---\nreview: ${day(200)}\n---\nx`), page("New.md"), page("board/Old.md"), page("templates/Decision.md"));
    for (const [path, days] of [["Old.md", 400], ["Older.mmd", 500], ["Kept.md", 600], ["New.md", 300], ["board/Old.md", 700], ["templates/Decision.md", 800]] as const) await aged(path, days);
    expect((await wiki.upkeep(["board/"])).old.map(({ path, days }) => [path, days])).toEqual([["Older.mmd", 500], ["Old.md", 400]]);
  });
});

describe("how many times a document was opened", () => {
  beforeEach(async () => {
    await write("Start", page("Fees.md"), page("Rates.md"), page("board/Plan.md"));
  });
  const fees = async () => reads.of((await wiki.read("Fees.md") as { id: number }).id);

  it("counts each person once in half an hour, and never an agent", async () => {
    await reads.opened(await view(ana), "Fees.md");
    await reads.opened(await view(ana), "Fees.md");
    await reads.opened(await view(bia), "Fees.md");
    await reads.opened(await view(agent), "Fees.md");
    expect(await fees()).toBe(2);
    later(31);
    await reads.opened(await view(ana), "Fees.md");
    expect(await fees()).toBe(3);
  });

  it("counts every visitor, since one is not told from another", async () => {
    await reads.opened(new View(wiki, VISITOR, []), "Fees.md");
    await reads.opened(new View(wiki, VISITOR, []), "Fees.md");
    expect(await fees()).toBe(2);
  });

  it("counts the last thirty days, and forgets what is older than four hundred", async () => {
    await reads.opened(await view(ana), "Fees.md");
    later(29 * 24 * 60);
    await reads.opened(await view(ana), "Fees.md");
    expect(await fees()).toBe(2);
    later(2 * 24 * 60);
    expect(await fees()).toBe(1);
    later(400 * 24 * 60);
    await reads.opened(await view(ana), "Rates.md");
    expect((await db.query("select count(*)::int as rows from reads"))[0]).toEqual({ rows: 1 });
  });

  it("does not count a document that the reader does not read, or one that was deleted", async () => {
    await principals.close("board", []);
    await expect(reads.opened(await view(bia), "board/Plan.md")).rejects.toThrow("There is no document at `board/Plan.md`.");
    await expect(reads.opened(await view(bia), "Nothing.md")).rejects.toThrow("There is no document");
  });

  it("gives the upkeep the most opened in thirty days, without the folders that the reader does not read", async () => {
    for (const [person, path] of [[ana, "Fees.md"], [bia, "Fees.md"], [ana, "Rates.md"], [ana, "board/Plan.md"]] as const) await reads.opened(await view(person), path);
    later(60);
    await reads.opened(await view(ana), "board/Plan.md");
    await reads.opened(await view(bia), "board/Plan.md");
    expect((await reads.summary(await view(ana))).most).toEqual([
      { path: "board/Plan.md", title: "Plan", views: 3 }, { path: "Fees.md", title: "Fees", views: 2 }, { path: "Rates.md", title: "Rates", views: 1 },
    ]);
    await principals.close("board", []);
    expect((await reads.summary(await view(bia))).most.map(({ path }) => path)).toEqual(["Fees.md", "Rates.md"]);
  });

  it("lists what nobody opened in ninety days only after counting for ninety days", async () => {
    for (const path of ["Fees.md", "Rates.md", "board/Plan.md"]) await aged(path, 120);
    await reads.opened(await view(ana), "Fees.md");
    expect(await reads.summary(await view(ana))).toMatchObject({ since: "2026-12-23", unopened: null });
    later(91 * 24 * 60);
    await reads.opened(await view(ana), "Rates.md");
    expect((await reads.summary(await view(ana))).unopened?.map(({ path }) => path)).toEqual(["board/Plan.md", "Fees.md"]);
  });
});

describe("the addresses of reading", () => {
  const base = "http://wiki.test";
  const ask = async (path: string, init: { token?: string; body?: unknown } = {}) => {
    const app = createApp({ wiki, principals, web: "/nowhere" });
    const answer = await app.request(`${base}${path}`, {
      method: init.body ? "POST" : "GET", body: init.body ? JSON.stringify(init.body) : undefined,
      headers: { ...(init.token ? { authorization: `Bearer ${init.token}` } : {}), ...(init.body ? { "content-type": "application/json", origin: base, host: "wiki.test" } : {}) },
    });
    return { status: answer.status, json: await answer.json().catch(() => null) as Record<string, any> };
  };

  it("count a visitor of a public wiki, and nobody who did not sign in to a private one", async () => {
    await write("Start", page("Fees.md", `---\nreview: ${day(-3)}\n---\nFees`));
    expect((await ask("/api/read", { body: { path: "Fees.md" } })).status).toBe(401);
    await principals.setPublic(true);
    expect((await ask("/api/read", { body: { path: "Fees.md" } })).status).toBe(200);
    expect((await ask("/api/read", { token: anaToken, body: { path: "Fees.md" } })).status).toBe(200);
    // A visitor is not told how many people read a page.
    expect((await ask("/api/document?path=Fees.md")).json).toMatchObject({ views: null, review_on: day(-3) });
    expect((await ask("/api/document?path=Fees.md", { token: anaToken })).json).toMatchObject({ views: 2, review_on: day(-3) });
    const upkeep = (await ask("/api/upkeep", { token: anaToken })).json;
    expect(upkeep.review).toEqual([{ path: "Fees.md", title: "Fees", review_on: day(-3), days: -3 }]);
    expect(upkeep.reading.most).toEqual([{ path: "Fees.md", title: "Fees", views: 2 }]);
  });
});
