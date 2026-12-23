import { mkdtempSync } from "node:fs";
import { type Server, createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { unzipSync } from "fflate";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { type Db, openDb } from "../src/db.ts";
import { zipOf } from "../src/files.ts";
import { type Principal, Principals } from "../src/principals.ts";
import { Stories } from "../src/stories.ts";
import { Files, s3 } from "../src/store.ts";
import { type EditInput, Wiki } from "../src/wiki.ts";

const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const PDF = Buffer.from("%PDF-1.7\n%%EOF\n", "latin1").toString("base64");

/** A bucket in memory that answers as S3 does, and refuses a request that is not signed. */
let bucket: Map<string, Buffer>;
let asked: string[];
let server: Server;
let db: Db;
let wiki: Wiki;
let owner: Principal;
let agent: Principal;
const stories = () => new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) });
const storage = () => s3({ url: `http://127.0.0.1:${(server.address() as AddressInfo).port}/wiki/files`, region: "auto", keyId: "key-of-the-wiki", secret: "hush" });

beforeEach(async () => {
  bucket = new Map();
  asked = [];
  server = createServer((request, response) => {
    const chunks: Buffer[] = [];
    request.on("data", (chunk: Buffer) => chunks.push(chunk));
    request.on("end", () => {
      const signed = /^AWS4-HMAC-SHA256 Credential=key-of-the-wiki\/\d{8}\/auto\/s3\/aws4_request, SignedHeaders=[\w;-]+, Signature=[0-9a-f]{64}$/.test(request.headers.authorization ?? "");
      asked.push(`${request.method} ${request.url}`);
      if (!signed || !request.headers["x-amz-content-sha256"]) return response.writeHead(403).end("<Error><Code>SignatureDoesNotMatch</Code></Error>");
      if (request.method === "PUT") {
        bucket.set(request.url ?? "", Buffer.concat(chunks));
        return response.writeHead(200).end();
      }
      const found = bucket.get(request.url ?? "");
      return found ? response.writeHead(200).end(found) : response.writeHead(404).end("<Error><Code>NoSuchKey</Code></Error>");
    });
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  db = await openDb({});
  wiki = new Wiki(db, stories(), new Files(storage()));
  const principals = new Principals(db);
  owner = (await principals.create({ name: "Ana Lima", kind: "person", role: "owner" })).principal;
  agent = (await principals.create({ name: "claude", kind: "agent", role: "proposer" })).principal;
});
afterEach(() => new Promise((resolve) => server.close(resolve)));

const publish = (message: string, ...edits: EditInput[]) => wiki.submit(owner, { message, publish: true, edits });
const inDatabase = async (path: string) => (await db.query<{ content: string }>("select r.content from revisions r where r.path = $1 order by r.id", [path])).map((one) => one.content);

describe("a storage of files outside the database", () => {
  it("holds the bytes of an image and of a file, and the database only their name", async () => {
    await publish("Fill", { action: "write", path: "a.png", content: PIXEL }, { action: "write", path: "rules/Fees.pdf", content: PDF }, { action: "write", path: "Home.md", content: "blob:sha256:" + "0".repeat(64) });
    expect(await inDatabase("a.png")).toEqual([expect.stringMatching(/^blob:sha256:[0-9a-f]{64}$/)]);
    expect([...bucket.keys()].every((key) => /^\/wiki\/files\/sha256\/[0-9a-f]{2}\/[0-9a-f]{64}$/.test(key))).toBe(true);
    expect([...bucket.values()].map((bytes) => bytes.toString("base64")).sort()).toEqual([PDF, PIXEL].sort());
    // A page is text, whatever it says, and stays in the database.
    expect((await wiki.read("Home.md")).content).toBe("blob:sha256:" + "0".repeat(64));
  });

  it("gives the bytes back wherever the wiki reads them", async () => {
    await publish("Fill", { action: "write", path: "a.png", content: PIXEL }, { action: "write", path: "rules/Fees.pdf", content: PDF });
    // Another process of the wiki, which kept nothing in memory, reads from the bucket.
    const other = new Wiki(db, stories(), new Files(storage()));
    const image = await other.read("a.png");
    expect(image.content).toBe(PIXEL);
    expect((await other.revision(image.revision)).content).toBe(PIXEL);
    const entries = unzipSync(await zipOf(await other.contents()));
    expect(Buffer.from(entries["rules/Fees.pdf"] as Uint8Array).toString("base64")).toBe(PDF);
    expect((await other.revisionsAfter(0)).map((one) => one.content).sort()).toEqual([PDF, PIXEL].sort());
    const before = asked.length;
    await other.read("a.png");
    expect(asked.length).toBe(before);
  });

  it("keeps the same bytes once, and a proposal in the database until it is published", async () => {
    await publish("One", { action: "write", path: "a.png", content: PIXEL });
    await publish("The same picture elsewhere", { action: "write", path: "b.png", content: PIXEL });
    expect(bucket.size).toBe(1);
    const { revision } = await wiki.read("a.png");
    await expect(publish("Again", { action: "write", path: "a.png", content: PIXEL, base_revision: revision })).rejects.toThrow(/Nothing changes/);
    const proposed = await wiki.submit(agent, { message: "A file", publish: false, edits: [{ action: "write", path: "c.pdf", content: PDF }] });
    expect(bucket.size).toBe(1);
    expect((await wiki.change(proposed.id)).edits[0]).toMatchObject({ after: PDF });
    await wiki.approve(owner, proposed.id);
    expect(bucket.size).toBe(2);
    expect((await wiki.change(proposed.id)).edits[0]).toMatchObject({ after: PDF });
    expect((await wiki.read("c.pdf")).content).toBe(PDF);
  });

  it("moves there what the database held before, and says so when the storage is gone", async () => {
    const plain = new Wiki(db, stories());
    await plain.submit(owner, { message: "Before", publish: true, edits: [{ action: "write", path: "old.png", content: PIXEL }] });
    expect(await inDatabase("old.png")).toEqual([PIXEL]);
    await expect(plain.moveToStorage()).rejects.toThrow(/no storage of files/);
    expect(await wiki.moveToStorage()).toBe(1);
    expect(await wiki.moveToStorage()).toBe(0);
    expect((await inDatabase("old.png"))[0]).toMatch(/^blob:sha256:/);
    expect((await wiki.read("old.png")).content).toBe(PIXEL);
    await expect(plain.read("old.png")).rejects.toThrow(/has none now/);
    bucket.clear();
    await expect(new Wiki(db, stories(), new Files(storage())).read("old.png")).rejects.toThrow(/does not have this file any more/);
  });

  it("says what the storage answered when it refuses the key", async () => {
    const wrong = new Wiki(db, stories(), new Files(s3({ url: `http://127.0.0.1:${(server.address() as AddressInfo).port}/wiki`, region: "auto", keyId: "another", secret: "x" })));
    await expect(wrong.submit(owner, { message: "x", publish: true, edits: [{ action: "write", path: "a.png", content: PIXEL }] })).rejects.toThrow(/answered 403 .*SignatureDoesNotMatch/);
    expect(await inDatabase("a.png")).toEqual([]);
  });
});
