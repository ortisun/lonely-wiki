import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, readdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { isBytes, kindOf } from "@lonely-wiki/core";
import { unzipSync } from "fflate";
import { beforeEach, describe, expect, it } from "vitest";

import { openDb } from "../src/db.ts";
import { exampleEdits } from "../src/example.ts";
import { zipOf } from "../src/files.ts";
import { Mirror, kept } from "../src/mirror.ts";
import { type Principal, Principals } from "../src/principals.ts";
import { Stories } from "../src/stories.ts";
import { type EditInput, Wiki } from "../src/wiki.ts";

const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
let db: Awaited<ReturnType<typeof openDb>>;
let wiki: Wiki;
let owner: Principal;
let agent: Principal;
let folder: string;

beforeEach(async () => {
  db = await openDb({});
  wiki = new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  const principals = new Principals(db);
  owner = (await principals.create({ name: "Ana Lima", kind: "person", role: "owner" })).principal;
  agent = (await principals.create({ name: "claude", kind: "agent", role: "proposer" })).principal;
  folder = join(mkdtempSync(join(tmpdir(), "lw-mirror-")), "wiki");
});

const publish = (message: string, ...edits: EditInput[]) => wiki.submit(owner, { message, publish: true, edits });
const git = (...args: string[]) => execFileSync("git", args, { cwd: folder, encoding: "utf8" }).trim();
const files = () => readdirSync(folder, { recursive: true, withFileTypes: true })
  .filter((one) => one.isFile() && !one.parentPath.includes(".git")).map((one) => join(one.parentPath, one.name).slice(folder.length + 1)).sort();

describe("the export", () => {
  it("holds every document at its path, and an image as its bytes", async () => {
    await publish("Fill", ...exampleEdits(), { action: "write", path: "pictures/dot.png", content: PIXEL });
    const entries = unzipSync(await zipOf(await wiki.contents()));
    expect(Object.keys(entries).sort()).toEqual((await wiki.list()).map(({ path }) => path).sort());
    expect(Buffer.from(entries["pictures/dot.png"] as Uint8Array).toString("base64")).toBe(PIXEL);
    // A file of the example goes in as base64 and leaves as the same bytes.
    for (const { path, content } of exampleEdits()) {
      expect(Buffer.from(entries[path] as Uint8Array).toString(isBytes(kindOf(path)) ? "base64" : "utf8")).toBe(content);
    }
  });
});

describe("a file that is not an image", () => {
  const bytes = (text: string) => Buffer.from(text, "latin1").toString("base64");
  const PDF = bytes("%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n");
  const SHEET = bytes("PK\u0003\u0004 a workbook, zipped");
  const TABLE = Buffer.from("bank;fee\nAcquirer Norte;0,8\n").toString("base64");

  it("is kept as its bytes, with versions, in the export and in the search when it is text", async () => {
    await publish("Attach", { action: "write", path: "rules/Fees 2026.pdf", content: PDF }, { action: "write", path: "rules/fees.xlsx", content: SHEET }, { action: "write", path: "rules/fees.csv", content: TABLE });
    expect(await wiki.read("rules/Fees 2026.pdf")).toMatchObject({ kind: "file", title: "Fees 2026", content: PDF });
    const entries = unzipSync(await zipOf(await wiki.contents()));
    expect(Buffer.from(entries["rules/Fees 2026.pdf"] as Uint8Array).toString("latin1")).toMatch(/^%PDF-1\.7/);
    expect((await wiki.search("Norte")).map((one) => one.path)).toEqual(["rules/fees.csv"]);
    const { revision } = await wiki.read("rules/fees.csv");
    await publish("New fee", { action: "write", path: "rules/fees.csv", content: Buffer.from("bank;fee\nAcquirer Sul;0,9\n").toString("base64"), base_revision: revision });
    expect((await wiki.history((await wiki.read("rules/fees.csv")).id)).length).toBe(2);
  });

  it("is refused when its bytes are not what its name says", async () => {
    const reports = await wiki.check([
      { action: "write", path: "a.pdf", content: PIXEL },
      { action: "write", path: "b.docx", content: PDF },
      { action: "write", path: "c.csv", content: "bank;fee" },
      { action: "write", path: "d.txt", content: bytes("a\u0000b") },
    ]);
    expect(reports.map((one) => one.problems.length > 0)).toEqual([true, true, true, true]);
    await expect(wiki.check([{ action: "write", path: "e.exe", content: PDF }])).rejects.toThrow(/extension of a known kind/);
    expect(reports[0]?.problems.join()).toMatch(/not a file of the type application\/pdf/);
    expect(reports[2]?.problems.join()).toMatch(/in base64/);
  });
});

describe("an import over what exists", () => {
  it("says what each file does, and leaves out what is the same", async () => {
    await publish("Fill", { action: "write", path: "a.md", content: "a" }, { action: "write", path: "b.md", content: "b" });
    const { revision } = await wiki.read("b.md");
    const edits: EditInput[] = [
      { action: "write", path: "a.md", content: "a", base_revision: null },
      { action: "write", path: "b.md", content: "B", base_revision: revision },
      { action: "write", path: "c.md", content: "c" },
    ];
    expect((await wiki.check(edits)).map(({ does }) => does)).toEqual(["nothing", "edit", "create"]);
    const { id } = await publish("Import", ...edits);
    expect((await wiki.change(id)).edits.map((edit: { path: string }) => edit.path)).toEqual(["b.md", "c.md"]);
    await expect(publish("Again", { action: "write", path: "a.md", content: "a" })).rejects.toThrow(/Nothing changes/);
  });
});

describe("the mirror in git", () => {
  it("makes one commit for each change, with its author, its day and its files", async () => {
    await publish("First line\n\nAnd why", { action: "write", path: "deep/er/a.md", content: "a" }, { action: "write", path: "p.png", content: PIXEL });
    const proposal = await wiki.submit(agent, { message: "Add b", publish: false, edits: [{ action: "write", path: "b é.md", content: "b" }] });
    const mirror = new Mirror(wiki, { folder });
    await mirror.sync();
    expect(mirror.problem).toBe("");
    expect(files()).toEqual(["deep/er/a.md", "p.png"]);
    expect(readFileSync(join(folder, "p.png")).toString("base64")).toBe(PIXEL);
    await wiki.approve(owner, proposal.id);
    await mirror.sync();
    expect(git("log", "--format=%an|%s").split("\n")).toEqual(["claude|Add b", "Ana Lima|First line"]);
    expect(git("log", "-1", "--format=%b")).toContain("Approved-By: Ana Lima");
    expect(git("status", "--porcelain")).toBe("");
    await mirror.sync();
    expect(git("rev-list", "--count", "HEAD")).toBe("2");
  });

  it("follows a move, a swap, a new spelling and a deletion, from a folder that starts late", async () => {
    await publish("Fill", { action: "write", path: "x/a.md", content: "a" }, { action: "write", path: "b.md", content: "b" }, { action: "write", path: "c.md", content: "c" });
    const at = async (path: string) => (await wiki.read(path)).revision as number;
    await publish("Swap", { action: "write", path: "b.md", new_path: "c.md", base_revision: await at("b.md") }, { action: "write", path: "c.md", new_path: "b.md", base_revision: await at("c.md") });
    const mirror = new Mirror(wiki, { folder });
    await mirror.sync();
    expect(readFileSync(join(folder, "c.md"), "utf8")).toBe("b");
    await publish("Move", { action: "write", path: "x/a.md", new_path: "A.md", base_revision: await at("x/a.md") });
    await publish("Spell", { action: "write", path: "A.md", new_path: "a.md", base_revision: await at("A.md") });
    await publish("Delete", { action: "delete", path: "b.md", base_revision: await at("b.md") });
    await mirror.sync();
    expect(mirror.problem).toBe("");
    expect(files()).toEqual(["a.md", "c.md"]);
    expect(existsSync(join(folder, "x"))).toBe(false);
    expect(git("ls-files").split("\n")).toEqual(["a.md", "c.md"]);
    expect(git("status", "--porcelain")).toBe("");
  });

  it("leaves a repository with other commits alone", async () => {
    await publish("Fill", { action: "write", path: "a.md", content: "a" });
    execFileSync("git", ["init", "--quiet", folder]);
    execFileSync("git", ["-c", "user.name=x", "-c", "user.email=x@localhost", "commit", "--quiet", "--allow-empty", "-m", "Mine"], { cwd: folder });
    const mirror = new Mirror(wiki, { folder });
    await mirror.sync();
    expect(mirror.problem).toMatch(/other commits/);
    expect(files()).toEqual([]);
  });

  it.each(["../escaped.md", ".git/hooks/post-commit"])("writes nothing outside its folder and nothing inside its repository: %s", async (path) => {
    // The wiki refuses such a path. A row that came another way is refused here.
    await publish("One", { action: "write", path: "a.md", content: "a" });
    const mirror = new Mirror(wiki, { folder });
    await mirror.sync();
    expect(mirror.problem).toBe("");
    await publish("Two", { action: "write", path: "b.md", content: "b" });
    await db.query("update revisions set path = $1 where path = 'b.md'", [path]);
    await mirror.sync();
    expect(mirror.problem).toBe(`The mirror does not write \`${path}\`: it is outside the folder of the mirror, or inside its .git.`);
    expect(existsSync(join(folder, path))).toBe(false);
    expect(files()).toEqual(["a.md"]);
    expect(git("log", "--format=%s")).toBe("One");
  });

  it("gives git no secret of the wiki and no other repository", () => {
    const got = kept({ PATH: "/usr/bin", GIT_SSH_COMMAND: "ssh", DATABASE_URL: "postgres://wiki:secret@db/wiki", SMTP_URL: "smtps://wiki:secret@mail", FILES_SECRET: "s", OIDC_CLIENT_SECRET: "s", EMBEDDINGS_KEY: "s", GIT_DIR: "/another/.git", GIT_WORK_TREE: "/another" });
    expect(Object.keys(got)).toEqual(["PATH", "GIT_SSH_COMMAND"]);
  });
});
