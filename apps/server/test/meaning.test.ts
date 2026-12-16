import { type Server, createServer } from "node:http";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, expect, it } from "vitest";

import { type Db, openDb } from "../src/db.ts";
import { Meaning, split } from "../src/meaning.ts";
import { type Principal, Principals } from "../src/principals.ts";
import { Stories } from "../src/stories.ts";
import { Wiki } from "../src/wiki.ts";

// A model that knows three subjects. It answers as the services do, in any order.
const SUBJECTS = [/money|payment|refund|cash/gi, /cat|dog|animal|pet/gi, /rain|sun|weather/gi];
let server: Server;
let asked: { model: string; input: string[]; key: string | undefined }[];
let broken: boolean;
let url: string;
let db: Db;
let wiki: Wiki;
let owner: Principal;

beforeEach(async () => {
  asked = [];
  broken = false;
  server = createServer(async (request, response) => {
    let body = "";
    for await (const piece of request) body += piece;
    const { model, input } = JSON.parse(body);
    asked.push({ model, input, key: request.headers.authorization });
    if (broken) { response.writeHead(500).end("no memory"); return; }
    const data = input.map((text: string, index: number) => ({ index, embedding: [...SUBJECTS.map((one) => (text.match(one) ?? []).length), 0.1] }));
    response.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ data: data.reverse() }));
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  url = `http://127.0.0.1:${(server.address() as { port: number }).port}/v1/`;
  db = await openDb({});
  wiki = new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  owner = (await new Principals(db).create({ name: "Ana", kind: "person", role: "owner" })).principal;
});
afterEach(() => server.close());

const publish = (path: string, content: string, base_revision: number | null = null) =>
  wiki.submit(owner, { message: "x", publish: true, edits: [{ action: "write", path, content, base_revision }] });
const paths = async (meaning: Meaning, question: string) => (await meaning.search(question, 10)).map((one) => one.path);

it("finds a document without its words, and reads only what is new", async () => {
  await publish("a.md", "# Refunds\n\nThe cash goes back.");
  await publish("b.md", "# Dogs\n\nA pet.");
  const meaning = new Meaning(db, { url, model: "m", key: "k" });
  await meaning.sync();
  expect(meaning.problem).toBe("");
  expect((await paths(meaning, "payment"))[0]).toBe("a.md");
  expect((await paths(meaning, "animal"))[0]).toBe("b.md");
  expect((await meaning.search("payment", 1, ["a.md"])).map((one) => one.path)).toEqual(["b.md"]);
  expect(asked[0]).toMatchObject({ model: "m", key: "Bearer k" });
  const before = asked.length;
  await meaning.sync();
  expect(asked.length).toBe(before);
  const { revision } = await wiki.read("b.md");
  await publish("b.md", "# Sun\n\nThe weather.", revision);
  await meaning.sync();
  expect(asked.length).toBe(before + 1);
  expect((await paths(meaning, "rain"))[0]).toBe("b.md");
  const now = await wiki.read("b.md");
  await wiki.submit(owner, { message: "x", publish: true, edits: [{ action: "delete", path: "b.md", base_revision: now.revision }] });
  await meaning.sync();
  expect(await paths(meaning, "rain")).toEqual(["a.md"]);
});

it("reads everything again for another model, and after the model was off", async () => {
  await publish("a.md", "# Refunds");
  broken = true;
  const first = new Meaning(db, { url, model: "one" });
  await first.sync();
  expect(first.problem).toMatch(/500: no memory/);
  await expect(first.search("payment", 5)).rejects.toThrow(/does not work/);
  broken = false;
  await first.sync();
  expect(first.problem).toBe("");
  const second = new Meaning(db, { url, model: "nomic-embed-text" });
  await second.sync();
  expect(asked.at(-1)?.input[0]).toMatch(/^search_document: Refunds/);
  expect(await paths(second, "payment")).toEqual(["a.md"]);
  expect(asked.at(-1)?.input[0]).toBe("search_query: payment");
});

it("splits at paragraphs, and never loses a word", () => {
  const words = Array.from({ length: 900 }, (_, index) => `w${index}`);
  const text = `${words.slice(0, 100).join(" ")}\n\n${words.slice(100, 200).join(" ")}\n\n${words.slice(200).join(" ")}`;
  const passages = split(text);
  expect(Math.max(...passages.map((one) => one.length))).toBeLessThanOrEqual(1202);
  expect(passages.join(" ").split(/\s+/)).toEqual(words);
  expect(split("  \n\n ")).toEqual([]);
});
