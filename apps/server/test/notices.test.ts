import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import { Comments } from "../src/comments.ts";
import { type Db, openDb } from "../src/db.ts";
import { Mail, type Message } from "../src/mail.ts";
import { Notices } from "../src/notices.ts";
import { type Principal, Principals } from "../src/principals.ts";
import { Stories } from "../src/stories.ts";
import { View } from "../src/view.ts";
import { type EditInput, Wiki } from "../src/wiki.ts";

let db: Db;
let wiki: Wiki;
let principals: Principals;
let notices: Notices;
let comments: Comments;
let ana: Principal;
let bia: Principal;
let caio: Principal;
let agent: Principal;

beforeEach(async () => {
  db = await openDb({});
  wiki = new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  principals = new Principals(db);
  notices = new Notices(db);
  comments = new Comments(db);
  wiki.onChange = (id, what) => notices.changed(id, what);
  comments.onAdded = (id) => notices.commented(id);
  ana = (await principals.create({ name: "Ana Lima", kind: "person", role: "owner", email: "ana@example.com" })).principal;
  bia = (await principals.create({ name: "Bia Reis", kind: "person", role: "editor", email: "bia@example.com" })).principal;
  caio = (await principals.create({ name: "Caio Sá", kind: "person", role: "proposer", email: "caio@example.com" })).principal;
  agent = (await principals.create({ name: "claude", kind: "agent", role: "proposer" })).principal;
});

const write = (author: Principal, message: string, publish: boolean, ...edits: EditInput[]) => wiki.submit(author, { message, publish, edits });
const page = (path: string, content = "text"): EditInput => ({ action: "write", path, content });
const told = async (person: Principal) => (await notices.of(person, await principals.hidden(person))).map((one) => `${one.kind} ${one.path ?? "-"}${one.more ? ` +${one.more}` : ""} by ${one.by}`);
const view = async (person: Principal) => new View(wiki, person, await principals.hidden(person));

describe("following", () => {
  it("tells who follows a document, its folder or the whole wiki, and never the author", async () => {
    await write(ana, "Start", true, page("concepts/Clearing.md"), page("Home.md"));
    const clearing = await wiki.read("concepts/Clearing.md") as { id: number; path: string; revision: number };
    // Who creates a document follows it.
    expect(await notices.follows(ana, clearing)).toEqual({ document: true, folder: null });
    await notices.follow(bia, { folder: "Concepts/" });
    await notices.follow(caio, { folder: "" });
    expect(await notices.follows(bia, clearing)).toEqual({ document: false, folder: "Concepts/" });
    await write(bia, "Say more", true, { ...page("concepts/Clearing.md", "more"), base_revision: clearing.revision });
    expect(await told(ana)).toEqual(["change concepts/Clearing.md by Bia Reis"]);
    expect(await told(caio)).toEqual(["change concepts/Clearing.md by Bia Reis"]);
    expect(await told(bia)).toEqual([]);
    await notices.unfollow(caio, { folder: "" });
    const home = await wiki.read("Home.md");
    await write(bia, "Home too", true, { ...page("Home.md", "more"), base_revision: home.revision });
    expect((await told(caio)).length).toBe(1);
    expect((await told(ana)).length).toBe(2);
  });

  it("gathers a change of many documents in one notice, and counts what was not read", async () => {
    await notices.follow(caio, { folder: "" });
    await write(ana, "Three pages", true, page("a.md"), page("b.md"), page("c.md"));
    expect(await told(caio)).toEqual(["change a.md +2 by Ana Lima"]);
    expect(await notices.unread(caio, [])).toBe(1);
    await notices.read(caio);
    expect(await notices.unread(caio, [])).toBe(0);
  });

  it("says nothing about a folder that the person does not read", async () => {
    await principals.close("staff", [bia.id]);
    await notices.follow(caio, { folder: "" });
    await notices.follow(bia, { folder: "" });
    await write(ana, "Pay", true, page("staff/Pay.md"));
    expect(await told(caio)).toEqual([]);
    expect(await told(bia)).toEqual(["change staff/Pay.md by Ana Lima"]);
    // A folder closed afterwards hides the notices that were already given.
    await principals.close("staff", []);
    expect(await told(bia)).toEqual([]);
  });

  it("tells the reviewers who follow that a proposal waits, and its author what was decided", async () => {
    await write(ana, "Start", true, page("Home.md"));
    await notices.follow(bia, { folder: "" });
    await notices.follow(caio, { folder: "" });
    const home = await wiki.read("Home.md");
    const first = await write(agent, "A proposal", false, { ...page("Home.md", "by the agent"), base_revision: home.revision });
    // Ana follows the page she created and Bia follows the wiki: both review. Caio does not.
    expect(await told(ana)).toEqual(["review Home.md by claude"]);
    expect(await told(bia)).toEqual(["review Home.md by claude"]);
    expect(await told(caio)).toEqual([]);
    await wiki.approve(bia, first.id);
    expect(await told(caio)).toEqual(["change Home.md by claude"]);
    expect((await told(bia)).length).toBe(1);
    const second = await write(caio, "Another", false, page("New.md"));
    await wiki.reject(ana, second.id, "Not now");
    expect((await told(caio))[0]).toBe("rejected - by Ana Lima");
    const third = await write(caio, "A third", false, page("Third.md"));
    await wiki.approve(ana, third.id);
    expect((await told(caio))[0]).toBe("approved Third.md by Ana Lima");
    // An agent is never told: it reads the wiki when it is asked to.
    expect(await told(agent)).toEqual([]);
  });

  it("tells about a comment, and about an answer to one's own comment", async () => {
    await write(ana, "Start", true, page("Home.md"));
    const { id } = await comments.add(await view(caio), { path: "Home.md", text: "Why?" });
    expect(await told(ana)).toEqual(["comment Home.md by Caio Sá"]);
    await comments.add(await view(bia), { path: "Home.md", text: "Because.", reply_to: id });
    expect(await told(caio)).toEqual(["reply Home.md by Bia Reis"]);
    expect((await told(ana)).length).toBe(2);
  });

  it("refuses a visitor, an agent and a document that the person does not read", async () => {
    await principals.close("staff", []);
    await write(ana, "Pay", true, page("staff/Pay.md"));
    await expect(notices.follow(agent, { folder: "" })).rejects.toThrow(/Only a person/);
    const pay = await wiki.read("staff/Pay.md");
    await notices.follow(caio, { document: pay.id });
    await notices.follow(caio, { document: pay.id });
    expect((await notices.followed(caio, await principals.hidden(caio))).documents).toEqual([]);
    expect((await notices.followed(caio, [])).documents.map((one) => one.path)).toEqual(["staff/Pay.md"]);
  });
});

describe("mail", () => {
  let sent: Message[];
  let mail: Mail;
  beforeEach(() => {
    sent = [];
    mail = new Mail(db, principals, { send: async (message) => { sent.push(message); }, address: "https://wiki.example.com", wait: 0 });
  });

  it("sends in the next message what happened while one was going out", async () => {
    await notices.follow(bia, { folder: "" });
    let during: Promise<unknown> | null = null;
    mail = new Mail(db, principals, {
      address: "https://wiki.example.com", wait: 0,
      send: async (message) => {
        // While the first message leaves, someone publishes again and the wiki is asked to look.
        if (!sent.length) {
          await write(ana, "Fees", true, page("Fees.md"));
          during = mail.sync();
        }
        sent.push(message);
      },
    });
    await write(ana, "Start", true, page("Home.md"));
    expect(await mail.sync()).toBe(2);
    await during;
    expect(sent.map((one) => one.subject)).toEqual(["Ana Lima changed Home", "Ana Lima changed Fees"]);
    // A comment goes with its words.
    await comments.add(await view(ana), { path: "Home.md", text: "Is this the right start?" });
    expect(await mail.sync()).toBe(1);
    expect(sent.at(-1)).toMatchObject({ subject: "Ana Lima commented on Home" });
    expect(sent.at(-1)?.text).toContain("Ana Lima commented on Home: Is this the right start?");
    expect(await mail.sync()).toBe(0);
  });

  it("sends one message with what gathered, in the language of the person, and nothing that was read", async () => {
    await notices.follow(caio, { folder: "" });
    await notices.follow(bia, { folder: "" });
    await principals.setLanguage(caio, "pt");
    await write(ana, "Start", true, page("Home.md"), page("concepts/Clearing.md"));
    await write(ana, "Fees", true, page("Fees.md"));
    await notices.read(bia);
    expect(await mail.sync()).toBe(1);
    expect(sent).toHaveLength(1);
    expect(sent[0]).toMatchObject({ to: "caio@example.com", subject: "2 avisos da wiki" });
    expect(sent[0]?.text).toContain("Ana Lima mudou Home e mais 1 documento: Start");
    expect(sent[0]?.text).toContain("https://wiki.example.com/w/Fees.md");
    expect(sent[0]?.text).toContain("https://wiki.example.com/notices");
    expect(await mail.sync()).toBe(0);
    await principals.setMail(caio, "off");
    await write(ana, "More", true, page("More.md"));
    // Caio turned the messages off. Bia follows the wiki too, and read only what came before.
    expect(await mail.sync()).toBe(1);
    expect(sent.at(-1)).toMatchObject({ to: "bia@example.com", subject: "Ana Lima changed More" });
  });

  it("keeps what could not be sent, says why, and sends it at the next turn", async () => {
    await notices.follow(caio, { folder: "" });
    await write(ana, "Start", true, page("Home.md"));
    const failing = new Mail(db, principals, { send: async () => { throw new Error("The server refused the message."); }, address: "https://wiki.example.com", wait: 0 });
    expect(await failing.sync()).toBe(0);
    expect(failing.problem).toMatch(/refused/);
    expect(await mail.sync()).toBe(1);
    expect(sent[0]?.subject).toBe("Ana Lima changed Home");
  });

  it("sends an address that signs in once, and answers the same for an email nobody has", async () => {
    await principals.setPassword(caio, { password: "a long password of caio" });
    expect(await mail.forgot("nobody@example.com")).toBeUndefined();
    expect(await mail.forgot("  CAIO@example.com ")).toBeUndefined();
    expect(sent).toHaveLength(1);
    const token = /sign-in#(lw_\S+)/.exec(sent[0]?.text ?? "")?.[1] ?? "";
    // Asking for the address changes nothing: the password still opens the wiki.
    expect(await principals.signInWithPassword({ email: "caio@example.com", password: "a long password of caio" })).toEqual({ session: expect.stringMatching(/^lw_/) });
    const entry = await principals.useReset(token);
    expect((await principals.byToken(entry && "session" in entry ? entry.session : ""))?.name).toBe("Caio Sá");
    expect(await principals.useReset(token)).toBeNull();
    await expect(principals.signInWithPassword({ email: "caio@example.com", password: "a long password of caio" })).rejects.toThrow(/wrong/);
    // No more than three in a quarter of an hour for one email.
    for (let turn = 0; turn < 5; turn++) await mail.forgot("caio@example.com");
    expect(sent).toHaveLength(3);
  });

  it("sends the first address to a new person", async () => {
    const { principal, token } = await principals.create({ name: "Davi Luz", kind: "person", role: "reader", email: "davi@example.com" });
    await mail.invite(principal.id, token, ana);
    expect(sent[0]).toMatchObject({ to: "davi@example.com", subject: "Ana Lima gave you access to the wiki" });
    expect(sent[0]?.text).toContain(`https://wiki.example.com/sign-in#${token}`);
  });
});
