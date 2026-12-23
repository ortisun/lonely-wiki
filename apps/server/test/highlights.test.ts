import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import { Comments } from "../src/comments.ts";
import { type Db, openDb } from "../src/db.ts";
import { Highlights, textOf } from "../src/highlights.ts";
import { markMentions, mentioned } from "../src/mentions.ts";
import { Notices } from "../src/notices.ts";
import { type Principal, Principals, VISITOR } from "../src/principals.ts";
import { Stories } from "../src/stories.ts";
import { View } from "../src/view.ts";
import { type EditInput, Wiki } from "../src/wiki.ts";

let db: Db;
let wiki: Wiki;
let principals: Principals;
let notices: Notices;
let comments: Comments;
let highlights: Highlights;
let ana: Principal;
let bia: Principal;
let caio: Principal;
let davi: Principal;
let agent: Principal;

const RETRIES = `# Retries

The acquirer retries once. The issuer **never** retries.

After a refusal, the acquirer retries once more, a day later & no sooner.

![[flow.mmd]]

\`\`\`js
const retries = 1 < 2;
\`\`\`
`;

beforeEach(async () => {
  db = await openDb({});
  wiki = new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  principals = new Principals(db);
  notices = new Notices(db);
  comments = new Comments(db);
  highlights = new Highlights(db, 3);
  wiki.onChange = (id, what) => notices.changed(id, what);
  comments.onAdded = (id) => notices.commented(id);
  ana = (await principals.create({ name: "Ana Lima", kind: "person", role: "owner", email: "ana@example.com" })).principal;
  bia = (await principals.create({ name: "Bia Reis", kind: "person", role: "editor", email: "bia@example.com" })).principal;
  caio = (await principals.create({ name: "Caio Sá", kind: "person", role: "reader", email: "caio@example.com" })).principal;
  davi = (await principals.create({ name: "Davi", kind: "person", role: "proposer", email: "davi@example.com" })).principal;
  agent = (await principals.create({ name: "claude", kind: "agent", role: "proposer" })).principal;
  await write(ana, "Start", page("Retries.md", RETRIES), page("flow.mmd", "flowchart LR\n  a --> b\n"), page("board/Plan.md", "# Plan\n\nThe plan of the board is secret.\n"));
});

const write = (author: Principal, message: string, ...edits: EditInput[]) => wiki.submit(author, { message, publish: true, edits });
const page = (path: string, content: string): EditInput => ({ action: "write", path, content });
const view = async (person: Principal) => new View(wiki, person, await principals.hidden(person));
const mark = async (person: Principal, quote: string, note = "", path = "Retries.md") => highlights.add(await view(person), { path, quote, note });
const seen = async (person: Principal, path = "Retries.md") => highlights.of(await view(person), path);
const told = async (person: Principal) => (await notices.of(person, await principals.hidden(person))).map((one) => `${one.kind} ${one.path} by ${one.by}`);

describe("the text of a page", () => {
  it("is what a reader sees, without the marks of HTML", () => {
    expect(textOf("<h1 id=\"a\">Fees &amp; <em>taxes</em></h1>\n<p>1 &lt; 2,\n  &quot;so&quot; it&#39;s&nbsp;true &#x1F600;</p>")).toBe("Fees & taxes 1 < 2, \"so\" it's true 😀");
  });
});

describe("a highlight", () => {
  it("is kept with the words around it, and only its author sees it", async () => {
    const { id } = await mark(bia, "issuer never retries", "Is this still true for debit?");
    expect((await seen(bia)).mine).toEqual([expect.objectContaining({
      id, quote: "issuer never retries", prefix: " The acquirer retries once. The ", suffix: ". After a refusal, the acquirer ", note: "Is this still true for debit?", found: true,
    })]);
    expect(await seen(ana)).toEqual({ mine: [], popular: [], least: 3 });
  });

  it("takes words that cross the marks of the text, and words of a block of code", async () => {
    await mark(bia, "a day later & no sooner. const retries = 1 < 2;");
    expect((await seen(bia)).mine[0]?.found).toBe(true);
  });

  it("is told from the same words elsewhere by the words around it", async () => {
    await highlights.add(await view(bia), { path: "Retries.md", quote: "acquirer retries once", prefix: "After a refusal, the ", suffix: " more" });
    expect((await seen(bia)).mine[0]).toMatchObject({ prefix: "r retries. After a refusal, the ", suffix: " more, a day later & no sooner. " });
  });

  it("refuses words that are not in the page, an empty passage and a note that is too long", async () => {
    await expect(mark(bia, "the issuer always retries")).rejects.toThrow("These words are not in the text of `Retries.md`");
    await expect(mark(bia, "   ")).rejects.toThrow("Select the words to highlight.");
    await expect(mark(bia, "issuer", "x".repeat(2001))).rejects.toThrow("A note has up to 2,000 characters.");
    await expect(mark(bia, "a --> b", "", "flow.mmd")).rejects.toThrow("Only the text of a page is highlighted");
  });

  it("joins the highlights of one person that overlap, with their notes", async () => {
    await mark(bia, "acquirer retries once", "first");
    await mark(bia, "once. The issuer", "second");
    await mark(bia, "a day later");
    expect((await seen(bia)).mine.map(({ quote, note }) => [quote, note])).toEqual([["acquirer retries once. The issuer", "first\n\nsecond"], ["a day later", ""]]);
  });

  it("changes its note, and is removed, by its author only", async () => {
    const { id } = await mark(bia, "issuer never retries");
    await highlights.note(bia, id, "Checked with the scheme");
    expect((await seen(bia)).mine[0]?.note).toBe("Checked with the scheme");
    await expect(highlights.note(ana, id, "mine now")).rejects.toThrow(`There is no highlight ${id}.`);
    await expect(highlights.remove(ana, id)).rejects.toThrow(`There is no highlight ${id}.`);
    await highlights.remove(bia, id);
    expect((await seen(bia)).mine).toEqual([]);
  });

  it("is for a person who signed in, in a document that the person reads", async () => {
    await expect(mark(agent, "issuer")).rejects.toThrow("Only a person who signed in highlights.");
    await expect(highlights.add(new View(wiki, VISITOR, []), { path: "Retries.md", quote: "issuer" })).rejects.toThrow("Only a person who signed in highlights.");
    await principals.close("board", []);
    await expect(mark(bia, "plan of the board", "", "board/Plan.md")).rejects.toThrow("There is no document at `board/Plan.md`.");
  });

  it("stays when its words leave the page, and says so", async () => {
    await mark(bia, "issuer never retries", "keep");
    const { revision } = await wiki.read("Retries.md") as { revision: number };
    await wiki.submit(ana, { message: "The issuer may retry", publish: true, edits: [{ action: "write", path: "Retries.md", content: RETRIES.replace("**never** retries", "retries on a soft refusal"), base_revision: revision }] });
    expect((await seen(bia)).mine).toEqual([expect.objectContaining({ quote: "issuer never retries", note: "keep", found: false })]);
  });

  it("lists the highlights of a person in the whole wiki, newest document first, without what the person no longer reads", async () => {
    await mark(bia, "issuer never retries", "one");
    await mark(bia, "plan of the board", "two", "board/Plan.md");
    expect((await highlights.all(await view(bia))).map(({ path, title, highlights }) => [path, title, highlights.map(({ quote, note }) => `${quote}: ${note}`)])).toEqual([
      ["board/Plan.md", "Plan", ["plan of the board: two"]], ["Retries.md", "Retries", ["issuer never retries: one"]],
    ]);
    await principals.close("board", []);
    expect((await highlights.all(await view(bia))).map(({ path }) => path)).toEqual(["Retries.md"]);
  });
});

describe("what many people highlighted", () => {
  it("is shown to everyone who reads the page, with how many people and never who", async () => {
    await mark(ana, "The issuer never retries.");
    await mark(bia, "issuer never retries");
    expect((await seen(caio)).popular).toEqual([]);
    await mark(davi, "never retries. After a refusal", "private words");
    const { popular, mine } = await seen(caio);
    expect(popular).toEqual([{ quote: "never retries", prefix: "quirer retries once. The issuer ", suffix: ". After a refusal, the acquirer ", people: 3 }]);
    expect(mine).toEqual([]);
    expect(JSON.stringify(await seen(caio))).not.toContain("private words");
  });

  it("does not count a person twice, a person without access, or words that left the page", async () => {
    await mark(ana, "issuer never retries");
    await mark(bia, "issuer never retries");
    await mark(bia, "never");
    expect((await seen(caio)).popular).toEqual([]);
    await mark(davi, "issuer never retries");
    expect((await seen(caio)).popular).toHaveLength(1);
    await principals.revoke(davi.id);
    expect((await seen(caio)).popular).toEqual([]);
  });

  it("is not shown to a visitor", async () => {
    for (const person of [ana, bia, davi]) await mark(person, "issuer never retries");
    await expect(highlights.of(new View(wiki, VISITOR, []), "Retries.md")).rejects.toThrow("Only a person who signed in highlights.");
  });
});

describe("a comment on a passage", () => {
  it("keeps the passage, for the first comment of a conversation", async () => {
    const first = await comments.add(await view(bia), { path: "Retries.md", text: "Since when?", passage: { quote: "issuer never retries" } });
    await comments.add(await view(ana), { path: "Retries.md", text: "Since 2024.", reply_to: first.id });
    const list = await comments.of(await view(caio), "Retries.md");
    expect(list.map(({ text, passage }) => [text, passage])).toEqual([
      ["Since when?", { quote: "issuer never retries", prefix: " The acquirer retries once. The ", suffix: ". After a refusal, the acquirer " }], ["Since 2024.", null],
    ]);
  });

  it("refuses words that are not in the page", async () => {
    await expect(comments.add(await view(bia), { path: "Retries.md", text: "?", passage: { quote: "nothing like this" } })).rejects.toThrow("These words are not in the text of `Retries.md`");
    await expect(comments.add(await view(bia), { path: "flow.mmd", text: "?", passage: { quote: "a --> b" } })).rejects.toThrow("Only the text of a page");
  });
});

describe("a mention", () => {
  const people = [{ id: 1, name: "Ana" }, { id: 2, name: "Ana Lima" }, { id: 3, name: "Caio Sá" }];

  it("is the longest name after an @, whatever its case", () => {
    expect(mentioned("@ana lima and @Caio Sá, see this. (@Ana) @Anabela mail@Ana.com `@Ana`", people).map(({ id }) => id)).toEqual([2, 3, 1]);
    expect(mentioned("nobody here, ana@example.com", people)).toEqual([]);
  });

  it("is marked in the text that is shown, outside code and links", () => {
    expect(markMentions("<p>@Ana Lima: see <a href=\"/x\">@Ana</a> and <code>@Ana</code>, @Caio Sá.</p>", ["Ana", "Ana Lima", "Caio Sá"]))
      .toBe("<p><span class=\"mention\">@Ana Lima</span>: see <a href=\"/x\">@Ana</a> and <code>@Ana</code>, <span class=\"mention\">@Caio Sá</span>.</p>");
    expect(markMentions("<p>@R&amp;D team</p>", ["R&D"])).toBe("<p><span class=\"mention\">@R&amp;D</span> team</p>");
  });

  it("tells the person named, once, even one who does not follow the page", async () => {
    await notices.follow(caio, { document: (await wiki.read("Retries.md") as { id: number }).id });
    await comments.add(await view(bia), { path: "Retries.md", text: "@Davi and @caio sá, is this right? @Bia Reis @claude @Nobody" });
    expect(await told(davi)).toEqual(["mention Retries.md by Bia Reis"]);
    expect(await told(caio)).toEqual(["mention Retries.md by Bia Reis"]);
    // Ana created the page, so she follows it.
    expect(await told(ana)).toEqual(["comment Retries.md by Bia Reis"]);
    expect(await told(bia)).toEqual([]);
  });

  it("tells nobody about a folder that the person does not read", async () => {
    await principals.close("board", [bia.id]);
    await comments.add(await view(bia), { path: "board/Plan.md", text: "@Davi, look" });
    expect(await told(davi)).toEqual([]);
  });
});
