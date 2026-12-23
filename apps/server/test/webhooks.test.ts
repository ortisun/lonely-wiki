import { createHmac } from "node:crypto";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import { Comments } from "../src/comments.ts";
import { type Db, openDb } from "../src/db.ts";
import { type Principal, Principals } from "../src/principals.ts";
import { Stories } from "../src/stories.ts";
import { View } from "../src/view.ts";
import { Webhooks } from "../src/webhooks.ts";
import { type EditInput, Wiki } from "../src/wiki.ts";

interface Call {
  url: string;
  headers: Record<string, string>;
  body: string;
}

let db: Db;
let wiki: Wiki;
let principals: Principals;
let comments: Comments;
let hooks: Webhooks;
let ana: Principal;
let agent: Principal;
let calls: Call[];
/** What the other side answers, in order. The last answer repeats. */
let answers: (number | Error)[];

beforeEach(async () => {
  db = await openDb({});
  wiki = new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  principals = new Principals(db);
  comments = new Comments(db);
  calls = [];
  answers = [200];
  hooks = new Webhooks(db, {
    address: "https://wiki.test",
    waits: [0, 0],
    send: async (url, init) => {
      calls.push({ url: String(url), headers: Object.fromEntries(new Headers(init?.headers).entries()), body: String(init?.body) });
      const answer = answers.length > 1 ? answers.shift() : answers[0];
      if (answer instanceof Error) throw answer;
      return new Response("", { status: answer ?? 200 });
    },
  });
  ana = (await principals.create({ name: "Ana Lima", kind: "person", role: "owner" })).principal;
  agent = (await principals.create({ name: "claude", kind: "agent", role: "proposer" })).principal;
});

const write = (author: Principal, message: string, publish: boolean, ...edits: EditInput[]) => wiki.submit(author, { message, publish, edits });
const page = (path: string, content = "text"): EditInput => ({ action: "write", path, content });
const bodyOf = (call: Call | undefined) => JSON.parse(call?.body ?? "{}");

describe("webhooks", () => {
  it("tells an address what was published, signed with the secret it was given once", async () => {
    const { id, secret } = await hooks.create({ url: "https://chat.test/hooks/wiki", events: ["published"] });
    expect(secret).toMatch(/^lwh_[\w-]{30,}$/);
    expect(await hooks.list()).toEqual([expect.objectContaining({ id, url: "https://chat.test/hooks/wiki", events: ["published"], last_status: null })]);
    expect(JSON.stringify(await hooks.list())).not.toContain(secret);

    const change = await write(ana, "Start", true, page("Home.md", "# Welcome"), page("concepts/Clearing.md"));
    await hooks.changed(change.id, "published");
    expect(calls).toHaveLength(1);
    const [call] = calls;
    expect(call?.url).toBe("https://chat.test/hooks/wiki");
    expect(call?.headers).toMatchObject({ "content-type": "application/json", "x-lonely-wiki-event": "published", "user-agent": "lonely-wiki" });
    expect(call?.headers["x-lonely-wiki-signature"]).toBe(`sha256=${createHmac("sha256", secret).update(call?.body ?? "").digest("hex")}`);
    expect(bodyOf(call)).toMatchObject({
      event: "published", wiki: "https://wiki.test",
      change: { id: change.id, message: "Start", author: "Ana Lima", url: `https://wiki.test/changes/${change.id}` },
      documents: [
        { path: "Home.md", title: "Welcome", action: "write", url: "https://wiki.test/w/Home.md" },
        { path: "concepts/Clearing.md", action: "write", url: "https://wiki.test/w/concepts/Clearing.md" },
      ],
    });
    expect((await hooks.list())[0]).toMatchObject({ last_status: 200, last_error: null });
  });

  it("sends only the events that the address asked for", async () => {
    await hooks.create({ url: "https://a.test/", events: ["proposed", "rejected", "comment"] });
    const published = await write(ana, "Start", true, page("Home.md"));
    await hooks.changed(published.id, "published");
    expect(calls).toHaveLength(0);

    const proposed = await write(agent, "A new page", false, page("New.md"));
    await hooks.changed(proposed.id, "proposed");
    expect(bodyOf(calls[0])).toMatchObject({ event: "proposed", change: { author: "claude" }, documents: [{ path: "New.md", action: "write" }] });
    await wiki.reject(ana, proposed.id, "Not now");
    await hooks.changed(proposed.id, "rejected");
    expect(bodyOf(calls[1])).toMatchObject({ event: "rejected", change: { decided_by: "Ana Lima", note: "Not now" } });

    const { id } = await comments.add(new View(wiki, ana, []), { path: "Home.md", text: "Is this right?" });
    await hooks.commented(id);
    expect(bodyOf(calls[2])).toMatchObject({ event: "comment", comment: { id, author: "Ana Lima", text: "Is this right?" }, documents: [{ path: "Home.md", url: "https://wiki.test/w/Home.md" }] });
  });

  it("says nothing of a closed folder", async () => {
    await hooks.create({ url: "https://a.test/", events: ["published", "comment"] });
    await principals.close("board", [ana.id]);
    const secret = await write(ana, "The plan of the board", true, page("board/Plan.md"));
    await hooks.changed(secret.id, "published");
    const { id } = await comments.add(new View(wiki, ana, []), { path: "board/Plan.md", text: "Only for us" });
    await hooks.commented(id);
    expect(calls).toHaveLength(0);

    const { revision } = await wiki.read("board/Plan.md");
    const mixed = await write(ana, "The plan and the home", true, { ...page("board/Plan.md", "more"), base_revision: revision as number }, page("Home.md"));
    await hooks.changed(mixed.id, "published");
    expect(calls).toHaveLength(1);
    expect(calls[0]?.body).not.toMatch(/board|plan/i);
    expect(bodyOf(calls[0])).toMatchObject({ change: { id: mixed.id, message: null }, documents: [{ path: "Home.md" }] });
  });

  it("tries again when the other side fails, and keeps what it answered last", async () => {
    await hooks.create({ url: "https://a.test/", events: ["published"] });
    const change = await write(ana, "Start", true, page("Home.md"));
    answers = [new Error("connect ECONNREFUSED"), 503, 200];
    await hooks.changed(change.id, "published");
    expect(calls).toHaveLength(3);
    expect(new Set(calls.map((call) => call.headers["x-lonely-wiki-delivery"])).size).toBe(1);
    expect((await hooks.list())[0]).toMatchObject({ last_status: 200, last_error: null });

    answers = [500];
    await hooks.changed(change.id, "published");
    expect(calls).toHaveLength(6);
    expect((await hooks.list())[0]).toMatchObject({ last_status: 500, last_error: "The address answered 500." });
    answers = [new Error("getaddrinfo ENOTFOUND a.test")];
    await hooks.changed(change.id, "published");
    expect((await hooks.list())[0]).toMatchObject({ last_status: null, last_error: "getaddrinfo ENOTFOUND a.test" });
  });

  it("tests an address when asked, and forgets one that was removed", async () => {
    const { id } = await hooks.create({ url: "https://a.test/", events: ["published"] });
    expect(await hooks.test(id)).toEqual({ status: 200, error: null });
    expect(bodyOf(calls[0])).toMatchObject({ event: "ping", wiki: "https://wiki.test" });
    expect(calls).toHaveLength(1);
    answers = [404];
    expect(await hooks.test(id)).toEqual({ status: 404, error: "The address answered 404." });
    expect(calls).toHaveLength(2);
    await hooks.remove(id);
    expect(await hooks.list()).toEqual([]);
    await expect(hooks.test(id)).rejects.toThrow(/no webhook/);
  });

  it("refuses an address that is not of the web, or that carries a password", async () => {
    for (const url of ["ftp://a.test/", "file:///etc/passwd", "not an address", "https://user:secret@a.test/", `https://a.test/${"x".repeat(2000)}`]) {
      await expect(hooks.create({ url, events: ["published"] })).rejects.toThrow(/address/);
    }
    await expect(hooks.create({ url: "https://a.test/", events: [] })).rejects.toThrow(/event/);
    for (let i = 0; i < 20; i++) await hooks.create({ url: `https://a.test/${i}`, events: ["published"] });
    await expect(hooks.create({ url: "https://a.test/21", events: ["published"] })).rejects.toThrow(/20/);
  });
});
