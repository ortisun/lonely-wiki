import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, readdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { unzipSync } from "fflate";
import { beforeEach, describe, expect, it } from "vitest";

import { openDb } from "../src/db.ts";
import { exampleEdits } from "../src/example.ts";
import { zipOf } from "../src/files.ts";
import { Mirror } from "../src/mirror.ts";
import { type Principal, Principals } from "../src/principals.ts";
import { Stories } from "../src/stories.ts";
import { type EditInput, Wiki } from "../src/wiki.ts";

const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
let wiki: Wiki;
let owner: Principal;
let agent: Principal;
let folder: string;

beforeEach(async () => {
  const db = await openDb({});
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
    for (const { path, content } of exampleEdits()) expect(new TextDecoder().decode(entries[path])).toBe(content);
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
});
