// The cases of `notices` and `mail` for `fixtures/server/`: what `fixtures.test.ts` asks the
// TypeScript of this server when it writes `notices.json` and `mail.json`.
//
// Two kinds. A call takes values and gives values: the folder of a follow, and the words of a
// message, which the TypeScript makes from rows that this file gives it in the place of the
// database. A telling is a wiki that lives for a while: people follow, write, comment and
// decide, through `wiki.ts` and `comments.ts` as they are, and the file keeps the rows that
// those wrote, what `notices` was told, and what it answered. `crates/server/tests/notices.rs`
// puts the same rows in its database, tells the Rust `notices` the same, and must get the
// same answers.
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { Comments } from "../src/comments.ts";
import { type Db, openDb } from "../src/db.ts";
import { WikiError } from "../src/errors.ts";
import { Mail, type Message } from "../src/mail.ts";
import { type Notice, Notices } from "../src/notices.ts";
import { type Principal, Principals, type Role } from "../src/principals.ts";
import { Stories } from "../src/stories.ts";
import { View } from "../src/view.ts";
import { type EditInput, Wiki } from "../src/wiki.ts";
import { Chance } from "./fixtures.cases.ts";

// ---------------------------------------------------------------------------------------------
// The calls

const READER: Principal = { id: 1, name: "Reader", kind: "person", role: "reader", publish_under: [], protected: [] };
const sender = (sent: Message[]) => async (message: Message) => void sent.push(message);

/** The folder that a follow keeps, and its key, or why it is refused. */
async function folderOf(input: string): Promise<unknown> {
  let kept: unknown[] = [];
  const db = { query: async (_sql: string, params: unknown[]) => { kept = params; return []; } };
  try {
    await new Notices(db as never).follow(READER, { folder: input });
    return { folder: kept[1], key: kept[2] };
  } catch (error) {
    if (!(error instanceof WikiError)) throw error;
    return { refused: [error.status, error.message] };
  }
}

/** The message that gathers some notices, the oldest first, for a person of a language. */
async function digest(notices: Notice[], language: string, address: string): Promise<unknown> {
  const sent: Message[] = [];
  const db = {
    query: async (sql: string) => {
      if (sql.includes("from principals p")) return [{ ...READER, email: "reader@example.com", language }];
      if (sql.includes("coalesce(max(id), 0)")) return [{ last: Math.max(0, ...notices.map((one) => one.id)) }];
      // The database gives the newest first, and the mail turns them around.
      if (sql.includes("from notices n")) return [...notices].reverse();
      return [];
    },
  };
  const mail = new Mail(db as never, { hidden: async () => [] } as never, { send: sender(sent), address, wait: 0 });
  await mail.sync();
  if (mail.problem) throw new Error(mail.problem);
  return sent[0];
}

async function invitation(name: string, language: string, by: string, address: string, token: string): Promise<unknown> {
  const sent: Message[] = [];
  const principals = { reachable: async () => ({ name, email: "new@example.com", language }) };
  await new Mail({} as never, principals as never, { send: sender(sent), address }).invite(1, token, { ...READER, name: by });
  return sent[0];
}

async function forgotten(name: string, language: string, address: string, token: string): Promise<unknown> {
  const sent: Message[] = [];
  const principals = { reset: async () => ({ token, name, email: "lost@example.com", language }) };
  const mail = new Mail({} as never, principals as never, { send: sender(sent), address });
  await mail.forgot("lost@example.com");
  if (mail.problem) throw new Error(mail.problem);
  return sent[0];
}

export const NOTICE_CALLS: Readonly<Record<string, (...args: any[]) => unknown>> = { folderOf, digest, invitation, forgotten };

// ---------------------------------------------------------------------------------------------
// The inputs of the calls

const short = (text: string): string => JSON.stringify(text.length > 40 ? `${text.slice(0, 40)}…` : text);

const FOLDERS = [
  "", "/", "///", "concepts", "concepts/", " /Concepts// ", "a/b/c/", "//a//b//", "/ a /", "a\\b", "a\u0000b", "Ação e reação/", "\u00a0people\u00a0", "\n", "a\tb", "..", "./x",
  "x".repeat(400), "x".repeat(401), ` /${"x".repeat(400)}/ `, "😀".repeat(200), "😀".repeat(201), `${"é".repeat(399)}/`, "İstanbul/Ǆ", "ﬁles/STRASSE/straße",
];
const PARTS = ["a", "B", "ç", "É", " ", "/", "//", "\\", ".", "-", "_", "😀", "\t", "concepts", "Regras", "\u0000", "ß", "\u00a0"];

function folders(count: number, seed = 31): string[] {
  const chance = new Chance(seed);
  return [...FOLDERS, ...Array.from({ length: count }, () => Array.from({ length: chance.between(0, 8) }, () => chance.pick(PARTS)).join(""))];
}

const KINDS = ["change", "review", "approved", "rejected", "comment", "reply", "mention"];
/** A kind that the wiki never writes still goes through the same code: its name is then the sentence. */
const OTHER_KINDS = ["", "unknown", "many", "why", "more", "more1", "reviewNew", "{by} did {title}", "invite"];
const TITLES = [null, "", "Home", "Clearing", "Compensação e liquidação", "{by}", "A & B <c>", "Título com “aspas”", "A title: with a colon", "  spaces  ", "😀 of two units"];
const PEOPLE = ["Ana Lima", "Bia Reis", "Caio Sá", "claude", "{title}", "O'Neil", "José \"Zé\" Dias", "owner", null];
const PATHS = [null, "", "Home.md", "concepts/Clearing.md", "regras/Compensação 2026.md", "a b/c#d?e&f=g+h%i.md", "x/😀.md", "/leading", "a//b", "~!*'().md", "ação/é;,@$.lcl"];
const TEXTS = [null, null, "", "Why?", "Is this the right start?\nA second line.", "@Ana Lima, see {link}", "ã".repeat(300)];
const MESSAGES = [null, "", "Start", "A message: with a colon.", "Compensação: corrige {count}"];
const NOTES = [null, "", "Not now", "Falta a fonte."];
const LANGUAGES = ["en", "pt"];
const ADDRESSES = ["https://wiki.example.com", "http://127.0.0.1:4780", "https://example.com/wiki"];
const AT = "2026-01-01T00:00:00.000Z";

const notice = (id: number, kind: string, more: Partial<Notice> = {}): Notice => ({
  id, kind: kind as Notice["kind"], created_at: AT, read: false, more: 0, change_id: 7, comment_id: null,
  path: "concepts/Clearing.md", title: "Clearing", message: "Say more", note: "", text: null, by: "Bia Reis", ...more,
});

interface Case {
  name: string;
  call: string;
  args: unknown[];
}

function digests(count: number, seed = 37): Case[] {
  const chance = new Chance(seed);
  const about = (kind: string): Partial<Notice> => (["comment", "reply", "mention"].includes(kind) ? { change_id: null, comment_id: 3, message: null, note: null, text: "Why is this so?" } : {});
  const cases: Case[] = [];
  for (const language of LANGUAGES) {
    for (const kind of KINDS) cases.push({ name: `one notice of the kind ${kind}, in ${language}`, call: "digest", args: [[notice(1, kind, about(kind))], language, ADDRESSES[0]] });
    cases.push(
      { name: `a proposal of a document that does not exist yet, in ${language}`, call: "digest", args: [[notice(1, "review", { path: null, title: null })], language, ADDRESSES[0]] },
      { name: `a proposal that was refused with a note, in ${language}`, call: "digest", args: [[notice(1, "rejected", { path: null, title: null, message: "Another", note: "Not now" })], language, ADDRESSES[0]] },
      { name: `a change of two documents, in ${language}`, call: "digest", args: [[notice(1, "change", { more: 1 })], language, ADDRESSES[0]] },
      { name: `a change of many documents, in ${language}`, call: "digest", args: [[notice(1, "change", { more: 12 })], language, ADDRESSES[0]] },
      { name: `three notices, in ${language}`, call: "digest", args: [[notice(1, "change"), notice(2, "comment", about("comment")), notice(5, "approved", { more: 2 })], language, ADDRESSES[0]] },
    );
  }
  cases.push(
    { name: "a language that the wiki does not have", call: "digest", args: [[notice(1, "change"), notice(2, "review")], "fr", ADDRESSES[0]] },
    { name: "a path with what an address escapes", call: "digest", args: [[notice(1, "change", { path: "a b/c#d?e&f=g+h%i.md", title: "c#d" })], "en", ADDRESSES[1]] },
    { name: "a refusal with nothing of its change", call: "digest", args: [[notice(1, "rejected", { path: null, title: null, message: null, note: "Not now", change_id: null })], "en", ADDRESSES[0]] },
  );
  const one = (id: number): Notice => {
    const kind = chance.is(0.85) ? chance.pick(KINDS) : chance.pick(OTHER_KINDS);
    return {
      id, kind: kind as Notice["kind"], created_at: AT, read: chance.is(0.1), more: chance.pick([0, 0, 0, 1, 2, 7, 120]), change_id: chance.pick([null, 1, 42]), comment_id: chance.pick([null, 9]),
      path: chance.pick(PATHS), title: chance.pick(TITLES), message: chance.pick(MESSAGES), note: chance.pick(NOTES), text: chance.pick(TEXTS), by: chance.pick(PEOPLE) as string,
    };
  };
  for (let at = 0; at < count; at++) {
    const notices = Array.from({ length: chance.pick([1, 1, 1, 2, 3, 5]) }, (_, place) => one(place * 3 + 1));
    const language = chance.is(0.05) ? "fr" : chance.pick(LANGUAGES);
    cases.push({ name: `${notices.length} of ${notices.map(({ kind }) => kind || "no kind").join(", ")}, in ${language}, number ${at}`, call: "digest", args: [notices, language, chance.pick(ADDRESSES)] });
  }
  return cases;
}

function addresses(seed = 41): Case[] {
  const chance = new Chance(seed);
  const names = ["Davi Luz", "Bia Reis", "José \"Zé\" Dias", "{link}", "{address} {name}", "😀", ""];
  const cases: Case[] = [];
  for (const language of [...LANGUAGES, "fr"]) {
    for (const name of names) {
      const token = `lw_${Array.from({ length: 12 }, () => chance.pick([..."abcXYZ019-_"])).join("")}`;
      cases.push(
        { name: `the first address of ${short(name)}, in ${language}`, call: "invitation", args: [name, language, chance.pick(names), chance.pick(ADDRESSES), token] },
        { name: `an address for ${short(name)}, who forgot the password, in ${language}`, call: "forgotten", args: [name, language, chance.pick(ADDRESSES), token] },
      );
    }
  }
  return cases;
}

export function noticeInputs(): Record<string, { about: string; cases: Case[] }> {
  return {
    "mail.json": {
      about: "The words of the messages of the wiki: apps/server/src/mail.ts and crates/server/src/mail.rs. Written by apps/server/test/fixtures.test.ts. A digest takes notices, the oldest first, as the database gives them; the tokens are made up.",
      cases: [...digests(300), ...addresses()],
    },
    "follows.json": {
      about: "The folder that a person follows, as the wiki keeps it, and its key: folderOf of apps/server/src/notices.ts and folder_of of crates/server/src/notices.rs. Written by apps/server/test/fixtures.test.ts.",
      cases: folders(200).map((folder) => ({ name: `the folder ${short(folder)}`, call: "folderOf", args: [folder] })),
    },
  };
}

// ---------------------------------------------------------------------------------------------
// The tellings

type Step = Record<string, unknown>;

export interface Telling {
  name: string;
  steps: Step[];
}

/** What `wiki.ts` and `comments.ts` write, and `notices` reads. The words of the search are left out. */
const TABLES: Readonly<Record<string, string>> = {
  changes: "select id, status, author_id, message, created_at, decided_by, decided_at, note from changes order by id",
  documents: "select id, path, path_key, kind, title, tags, deleted, current_revision_id from documents order by id",
  revisions: "select id, document_id, change_id, action, path, kind, title, content, created_at from revisions order by id",
  edits: "select id, change_id, action, path, new_path, content, base_revision_id, revision_id from edits order by id",
  comments: "select id, document_id, parent_id, author_id, text, created_at, resolved_at, resolved_by, quote, prefix, suffix from comments order by id",
};

/** As the other language reads it, with one moment in the place of every moment: a run has its own. */
const plain = (value: unknown): unknown =>
  JSON.parse(JSON.stringify(value ?? null), (_key, one: unknown) => (typeof one === "string" && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/.test(one) ? AT : one));

type Hidden = "own" | "none";

/** A wiki that lives for one telling, and keeps what happened in it. */
class Lived {
  readonly steps: Step[] = [];
  private readonly kept = new Map<string, string>();
  private readonly sent: Message[] = [];
  private readonly db: Db;
  private readonly wiki: Wiki;
  private readonly principals: Principals;
  private readonly notices: Notices;
  private readonly comments: Comments;
  private readonly mail: Mail;

  constructor(db: Db) {
    this.db = db;
    this.wiki = new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-fixture-")) }));
    this.principals = new Principals(db);
    this.notices = new Notices(db);
    this.comments = new Comments(db);
    this.mail = new Mail(db, this.principals, { send: sender(this.sent), address: ADDRESSES[0] as string, wait: 0 });
    this.wiki.onChange = async (id, what) => {
      this.steps.push({ rows: await this.rows(), changed: [id, what] });
      await this.notices.changed(id, what);
    };
    this.comments.onAdded = async (id) => {
      this.steps.push({ rows: await this.rows(), commented: id });
      await this.notices.commented(id);
    };
  }

  /** The rows that were written or changed since the last time, by table. */
  private async rows(): Promise<Record<string, unknown[]>> {
    const changed: Record<string, unknown[]> = {};
    for (const [table, sql] of Object.entries(TABLES)) {
      for (const row of plain(await this.db.query(sql)) as { id: number }[]) {
        const [key, written] = [`${table} ${row.id}`, JSON.stringify(row)];
        if (this.kept.get(key) === written) continue;
        this.kept.set(key, written);
        (changed[table] ??= []).push(row);
      }
    }
    return changed;
  }

  private hidden(who: Principal, hidden: Hidden): Promise<string[]> {
    return hidden === "own" ? this.principals.hidden(who) : Promise.resolve([]);
  }

  async access(name: string, kind: "person" | "agent", role: Role, email?: string): Promise<Principal> {
    const { principal } = await this.principals.create({ name, kind, role, email });
    this.steps.push({ access: { name, kind, role, email: email ?? null }, id: principal.id });
    return principal;
  }

  write(author: Principal, message: string, publish: boolean, ...edits: EditInput[]) {
    return this.wiki.submit(author, { message, publish, edits });
  }

  approve(person: Principal, id: number, note = ""): Promise<void> {
    return this.wiki.approve(person, id, note);
  }

  reject(person: Principal, id: number, note = ""): Promise<void> {
    return this.wiki.reject(person, id, note);
  }

  async at(path: string): Promise<{ id: number; path: string; revision: number }> {
    return await this.wiki.read(path) as { id: number; path: string; revision: number };
  }

  async comment(author: Principal, path: string, text: string, reply_to?: number): Promise<number> {
    return (await this.comments.add(new View(this.wiki, author, await this.principals.hidden(author)), { path, text, reply_to })).id;
  }

  /** Follow or stop following, as the module is asked, with what it refuses. */
  async follow(who: Principal, what: { document?: number; folder?: string }, on = true): Promise<void> {
    let refused: unknown = null;
    try {
      await (on ? this.notices.follow(who, what) : this.notices.unfollow(who, what));
    } catch (error) {
      if (!(error instanceof WikiError)) throw error;
      refused = [error.status, error.message];
    }
    this.steps.push({ follow: { who: who.id, ...what, on }, refused });
  }

  async read(who: Principal, ids?: number[]): Promise<void> {
    await this.notices.read(who, ids);
    this.steps.push({ read: { who: who.id, ids: ids ?? null } });
  }

  async close(folder: string, readers: Principal[], groups: number[] = []): Promise<void> {
    await this.principals.close(folder, readers.map(({ id }) => id), groups);
    this.steps.push({ close: { folder, readers: readers.map(({ id }) => id), groups } });
  }

  async group(name: string, members: Principal[]): Promise<number> {
    const { id } = await this.principals.keepGroup({ name, members: members.map((one) => one.id) });
    this.steps.push({ group: { name, members: members.map((one) => one.id) }, id });
    return id;
  }

  async revoke(who: Principal): Promise<void> {
    await this.principals.revoke(who.id);
    this.steps.push({ revoke: who.id });
  }

  async language(who: Principal, language: "en" | "pt"): Promise<void> {
    await this.principals.setLanguage(who, language);
    this.steps.push({ language: { who: who.id, language } });
  }

  async mailOf(who: Principal, mail: "each" | "off"): Promise<void> {
    await this.principals.setMail(who, mail);
    this.steps.push({ mail: { who: who.id, mail } });
  }

  // What the module answers

  async told(who: Principal, hidden: Hidden = "own"): Promise<void> {
    this.steps.push({ told: { who: who.id, hidden }, expected: plain(await this.notices.of(who, await this.hidden(who, hidden))) });
  }

  async unread(who: Principal, hidden: Hidden = "own"): Promise<void> {
    this.steps.push({ unread: { who: who.id, hidden }, expected: await this.notices.unread(who, await this.hidden(who, hidden)) });
  }

  async follows(who: Principal, path: string): Promise<void> {
    const { id } = await this.at(path);
    this.steps.push({ follows: { who: who.id, id, path }, expected: await this.notices.follows(who, { id, path }) });
  }

  async followed(who: Principal, hidden: Hidden = "own"): Promise<void> {
    this.steps.push({ followed: { who: who.id, hidden }, expected: plain(await this.notices.followed(who, await this.hidden(who, hidden))) });
  }

  /** What the email sends now, with no wait: how many messages, each of them, and what went wrong. */
  async sync(): Promise<void> {
    const before = this.sent.length;
    const sent = await this.mail.sync();
    this.steps.push({ sync: true, expected: { sent, messages: this.sent.slice(before), problem: this.mail.problem } });
  }
}

const page = (path: string, content = "text"): EditInput => ({ action: "write", path, content });

interface People {
  ana: Principal;
  bia: Principal;
  caio: Principal;
  agent: Principal;
}

/** The people of `notices.test.ts`, in its order. */
async function people(wiki: Lived): Promise<People> {
  return {
    ana: await wiki.access("Ana Lima", "person", "owner", "ana@example.com"),
    bia: await wiki.access("Bia Reis", "person", "editor", "bia@example.com"),
    caio: await wiki.access("Caio Sá", "person", "proposer", "caio@example.com"),
    agent: await wiki.access("claude", "agent", "proposer"),
  };
}

const TOLD: Readonly<Record<string, (wiki: Lived, people: People) => Promise<void>>> = {
  // The tests of `notices.test.ts`, each with every answer of the module whole.
  "tells who follows a document, its folder or the whole wiki, and never the author": async (wiki, { ana, bia, caio }) => {
    await wiki.write(ana, "Start", true, page("concepts/Clearing.md"), page("Home.md"));
    const clearing = await wiki.at("concepts/Clearing.md");
    await wiki.follows(ana, "concepts/Clearing.md");
    await wiki.follow(bia, { folder: "Concepts/" });
    await wiki.follow(caio, { folder: "" });
    await wiki.follows(bia, "concepts/Clearing.md");
    await wiki.follows(caio, "concepts/Clearing.md");
    await wiki.write(bia, "Say more", true, { ...page("concepts/Clearing.md", "more"), base_revision: clearing.revision });
    for (const one of [ana, caio, bia]) await wiki.told(one);
    await wiki.follow(caio, { folder: "" }, false);
    await wiki.write(bia, "Home too", true, { ...page("Home.md", "more"), base_revision: (await wiki.at("Home.md")).revision });
    for (const one of [ana, caio, bia]) await wiki.told(one);
    for (const one of [ana, caio, bia]) await wiki.followed(one);
  },
  "gathers a change of many documents in one notice, and counts what was not read": async (wiki, { ana, caio }) => {
    await wiki.follow(caio, { folder: "" });
    await wiki.write(ana, "Three pages", true, page("a.md"), page("b.md"), page("c.md"));
    await wiki.told(caio);
    await wiki.unread(caio, "none");
    await wiki.read(caio);
    await wiki.unread(caio, "none");
    await wiki.told(caio);
    // Only the ones that are named.
    await wiki.write(ana, "One more", true, page("d.md"));
    await wiki.write(ana, "And another", true, page("e.md"));
    await wiki.read(caio, [3, 999]);
    await wiki.told(caio);
    await wiki.unread(caio);
    await wiki.read(caio, []);
    await wiki.unread(caio);
  },
  "says nothing about a folder that the person does not read": async (wiki, { ana, bia, caio }) => {
    await wiki.close("staff", [bia]);
    await wiki.follow(caio, { folder: "" });
    await wiki.follow(bia, { folder: "" });
    await wiki.write(ana, "Pay", true, page("staff/Pay.md"));
    await wiki.told(caio);
    await wiki.told(bia);
    // A folder closed afterwards hides the notices that were already given.
    await wiki.close("staff", []);
    await wiki.told(bia);
    await wiki.told(bia, "none");
    await wiki.unread(bia);
  },
  "tells the reviewers who follow that a proposal waits, and its author what was decided": async (wiki, { ana, bia, caio, agent }) => {
    await wiki.write(ana, "Start", true, page("Home.md"));
    await wiki.follow(bia, { folder: "" });
    await wiki.follow(caio, { folder: "" });
    const first = await wiki.write(agent, "A proposal", false, { ...page("Home.md", "by the agent"), base_revision: (await wiki.at("Home.md")).revision });
    for (const one of [ana, bia, caio]) await wiki.told(one);
    await wiki.approve(bia, first.id);
    for (const one of [ana, bia, caio]) await wiki.told(one);
    const second = await wiki.write(caio, "Another", false, page("New.md"));
    await wiki.reject(ana, second.id, "Not now");
    await wiki.told(caio);
    const third = await wiki.write(caio, "A third", false, page("Third.md"));
    await wiki.approve(ana, third.id);
    for (const one of [ana, bia, caio, agent]) await wiki.told(one);
    for (const one of [ana, bia, caio, agent]) await wiki.followed(one);
  },
  "tells about a comment, and about an answer to one's own comment": async (wiki, { ana, bia, caio }) => {
    await wiki.write(ana, "Start", true, page("Home.md"));
    const id = await wiki.comment(caio, "Home.md", "Why?");
    await wiki.told(ana);
    await wiki.comment(bia, "Home.md", "Because.", id);
    for (const one of [ana, bia, caio]) await wiki.told(one);
  },
  "refuses a visitor, an agent and a document that the person does not read": async (wiki, { ana, caio, agent }) => {
    await wiki.close("staff", []);
    await wiki.write(ana, "Pay", true, page("staff/Pay.md"));
    await wiki.follow(agent, { folder: "" });
    await wiki.follow({ id: 0, name: "Visitor", kind: "person", role: "reader", publish_under: [], protected: [] }, { folder: "" });
    const pay = await wiki.at("staff/Pay.md");
    await wiki.follow(caio, { document: pay.id });
    await wiki.follow(caio, { document: pay.id });
    await wiki.follow(caio, { document: 999 });
    await wiki.followed(caio);
    await wiki.followed(caio, "none");
    await wiki.follow(caio, { document: pay.id }, false);
    await wiki.followed(caio, "none");
  },
  // The email of `notices.test.ts`.
  "sends one message with what gathered, in the language of the person, and nothing that was read": async (wiki, { ana, bia, caio }) => {
    await wiki.follow(caio, { folder: "" });
    await wiki.follow(bia, { folder: "" });
    await wiki.language(caio, "pt");
    await wiki.write(ana, "Start", true, page("Home.md"), page("concepts/Clearing.md"));
    await wiki.write(ana, "Fees", true, page("Fees.md"));
    await wiki.read(bia);
    await wiki.sync();
    await wiki.sync();
    await wiki.mailOf(caio, "off");
    await wiki.write(ana, "More", true, page("More.md"));
    // Caio turned the messages off. Bia follows the wiki too, and read only what came before.
    await wiki.sync();
    await wiki.mailOf(caio, "each");
    await wiki.write(ana, "Still more", true, page("Still more.md"));
    await wiki.sync();
  },
  "sends a comment with its words, and what a person no longer reads to nobody": async (wiki, { ana, bia, caio }) => {
    await wiki.follow(bia, { folder: "" });
    await wiki.follow(caio, { folder: "" });
    await wiki.write(ana, "Start", true, page("Home.md"), page("staff/Pay.md", "# Pay of the staff\n"));
    await wiki.comment(ana, "Home.md", "Is this the right start?");
    const proposal = await wiki.write(caio, "A proposal: say more", false, { ...page("Home.md", "more"), base_revision: (await wiki.at("Home.md")).revision }, page("New.md"));
    await wiki.close("staff", [bia]);
    await wiki.sync();
    await wiki.reject(bia, proposal.id, "Not now, {name}");
    await wiki.comment(bia, "staff/Pay.md", "@Ana Lima, is this right?");
    await wiki.sync();
    await wiki.sync();
  },
  // The mentions of `highlights.test.ts`.
  "tells the person named, once, even one who does not follow the page": async (wiki, { ana, bia, caio, agent }) => {
    const davi = await wiki.access("Davi", "person", "proposer", "davi@example.com");
    await wiki.write(ana, "Start", true, page("Retries.md", "# Retries\n\nA payment is tried again.\n"), page("board/Plan.md", "# Plan\n\nThe plan of the board is secret.\n"));
    await wiki.follow(caio, { document: (await wiki.at("Retries.md")).id });
    await wiki.comment(bia, "Retries.md", "@Davi and @caio sá, is this right? @Bia Reis @claude @Nobody");
    for (const one of [davi, caio, ana, bia, agent]) await wiki.told(one);
    await wiki.close("board", [bia]);
    await wiki.comment(bia, "board/Plan.md", "@Davi, look");
    for (const one of [davi, ana]) await wiki.told(one);
  },
  // What no test of the TypeScript asks.
  "follows a document where it goes, and tells of a move, a deletion and a document that comes back": async (wiki, { ana, bia, caio }) => {
    await wiki.write(ana, "Start", true, page("drafts/Plan.md", "# The plan\n"), page("drafts/Other.md"));
    await wiki.follow(bia, { document: (await wiki.at("drafts/Plan.md")).id });
    await wiki.follow(caio, { folder: "DRAFTS" });
    await wiki.follow(caio, { folder: "drafts/deep/" });
    const plan = await wiki.at("drafts/Plan.md");
    await wiki.write(ana, "Move it", true, { action: "write", path: "drafts/Plan.md", new_path: "plans/Plan of the year.md", base_revision: plan.revision });
    for (const one of [bia, caio]) await wiki.told(one);
    await wiki.follows(bia, "plans/Plan of the year.md");
    await wiki.follows(caio, "plans/Plan of the year.md");
    await wiki.follows(caio, "drafts/Other.md");
    const moved = await wiki.at("plans/Plan of the year.md");
    await wiki.write(ana, "Remove it", true, { action: "delete", path: "plans/Plan of the year.md", base_revision: moved.revision });
    for (const one of [bia, caio]) await wiki.told(one);
    for (const one of [ana, bia, caio]) await wiki.followed(one);
    // The same path again continues the same document, which Bia still follows.
    const back = await wiki.write(caio, "Bring it back", false, page("plans/Plan of the year.md", "# The plan, again\n"), { ...page("drafts/Other.md", "more"), base_revision: (await wiki.at("drafts/Other.md")).revision });
    for (const one of [ana, bia, caio]) await wiki.told(one);
    await wiki.approve(ana, back.id, "Fine");
    for (const one of [ana, bia, caio]) await wiki.told(one);
    for (const one of [ana, bia, caio]) await wiki.followed(one);
  },
  "reads a closed page and a closed folder through a group, and tells nobody who lost access": async (wiki, { ana, bia, caio, agent }) => {
    const davi = await wiki.access("Davi", "person", "editor", "davi@example.com");
    const board = await wiki.group("Board", [bia, davi]);
    await wiki.write(ana, "Start", true, page("board/Plan.md"), page("Pay.md"), page("Home.md"));
    for (const one of [bia, caio, davi]) await wiki.follow(one, { folder: "" });
    await wiki.close("board", [], [board]);
    await wiki.close("Pay.md", [caio]);
    await wiki.write(ana, "Both", true, { ...page("board/Plan.md", "more"), base_revision: (await wiki.at("board/Plan.md")).revision }, { ...page("Pay.md", "more"), base_revision: (await wiki.at("Pay.md")).revision });
    for (const one of [bia, caio, davi]) await wiki.told(one);
    // A proposal of an agent is told to who reviews and reads it, and its refusal to nobody.
    const proposal = await wiki.write(agent, "By the agent", false, { ...page("board/Plan.md", "again"), base_revision: (await wiki.at("board/Plan.md")).revision }, page("board/New.md"));
    for (const one of [ana, bia, caio, davi]) await wiki.told(one);
    await wiki.reject(davi, proposal.id, "No");
    await wiki.told(agent);
    // Someone whose access ended is told nothing more, and an answer to their comment tells nobody.
    const asked = await wiki.comment(bia, "Home.md", "Who keeps this page?");
    await wiki.revoke(bia);
    await wiki.comment(davi, "Home.md", "@Bia Reis kept it. @Caio Sá keeps it now.", asked);
    await wiki.write(ana, "After", true, { ...page("Home.md", "after"), base_revision: (await wiki.at("Home.md")).revision });
    for (const one of [ana, bia, caio, davi]) await wiki.told(one);
    for (const one of [ana, bia, caio, davi]) await wiki.unread(one);
    for (const one of [bia, caio, davi]) await wiki.followed(one);
  },
  "follows what a person creates, but not an import of many documents": async (wiki, { ana, bia, caio }) => {
    await wiki.follow(bia, { folder: "" });
    await wiki.write(ana, "Twenty", true, ...Array.from({ length: 20 }, (_, at) => page(`twenty/${String(at).padStart(2, "0")}.md`)));
    const many = await wiki.write(caio, "Twenty-one", false, ...Array.from({ length: 21 }, (_, at) => page(`import/${String(at).padStart(2, "0")}.md`)));
    await wiki.told(bia);
    await wiki.approve(ana, many.id);
    await wiki.followed(ana);
    await wiki.followed(caio);
    for (const one of [ana, bia, caio]) await wiki.told(one);
    await wiki.sync();
  },
};

/** Every telling, lived again by the TypeScript. */
export async function tellingsOfNotices(): Promise<Telling[]> {
  const tellings: Telling[] = [];
  for (const [name, live] of Object.entries(TOLD)) {
    const db = await openDb({});
    try {
      const wiki = new Lived(db);
      await live(wiki, await people(wiki));
      tellings.push({ name, steps: wiki.steps });
    } finally {
      await db.close();
    }
  }
  return tellings;
}
