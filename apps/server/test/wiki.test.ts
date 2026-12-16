import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import { openDb } from "../src/db.ts";
import { merge } from "../src/merge.ts";
import { type Principal, Principals } from "../src/principals.ts";
import { Stories } from "../src/stories.ts";
import { View } from "../src/view.ts";
import { Wiki } from "../src/wiki.ts";

let wiki: Wiki;
let principals: Principals;
let owner: Principal;
let agent: Principal;

beforeEach(async () => {
  const db = await openDb({});
  wiki = new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  principals = new Principals(db);
  owner = (await principals.create({ name: "ana", kind: "person", role: "owner" })).principal;
  agent = (await principals.create({ name: "claude", kind: "agent", role: "proposer", publish_under: ["drafts"] })).principal;
});

const write = (path: string, content: string, base_revision: number | null = null, by = owner) =>
  wiki.submit(by, { message: `Write ${path}`, publish: true, edits: [{ action: "write", path, content, base_revision }] });

describe("versions", () => {
  it("keeps every revision, restores one, and revives a deleted page with its history", async () => {
    await write("a.md", "# One");
    const first = await wiki.read("a.md");
    await write("a.md", "# Two", first.revision);
    await wiki.restore(owner, first.revision);
    const restored = await wiki.read("a");
    expect(restored.content).toBe("# One");
    await wiki.submit(owner, { message: "Remove", publish: true, edits: [{ action: "delete", path: "a.md", base_revision: restored.revision }] });
    expect((await wiki.read("a.md")).deleted).toBe(true);
    expect(await wiki.list()).toEqual([]);
    await wiki.restore(owner, first.revision);
    const history = await wiki.history((await wiki.read("a.md")).id);
    expect(history.map((one) => one.action)).toEqual(["write", "delete", "write", "write", "write"]);
  });

  it("refuses a write over a revision the author did not read", async () => {
    await write("a.md", "one");
    const { revision } = await wiki.read("a.md");
    await write("a.md", "two", revision);
    await expect(write("a.md", "three", revision)).rejects.toThrow(/changed since/);
    await expect(write("a.md", "three")).rejects.toThrow(/exists/);
    expect((await wiki.read("a.md")).content).toBe("two");
  });

  it("publishes all the edits of a change or none", async () => {
    await expect(wiki.submit(owner, { message: "Both", publish: true, edits: [
      { action: "write", path: "ok.md", content: "fine" }, { action: "write", path: "bad.excalidraw", content: "{" },
    ] })).rejects.toThrow(/not JSON/);
    expect(await wiki.list()).toEqual([]);
  });

  it("treats two spellings of one path as one document", async () => {
    await write("Nota.md", "one");
    await expect(write("nota.md", "two")).rejects.toThrow(/exists/);
  });
});

describe("two edits at once", () => {
  const base = "one\ntwo\nthree\nfour\nfive\n";
  it("joins different lines, and refuses the same ones", () => {
    expect(merge(base, base.replace("one", "ONE"), base.replace("five", "FIVE"))).toBe("ONE\ntwo\nthree\nfour\nFIVE\n");
    expect(merge(base, `zero\n${base}`, `${base}six`)).toBe(`zero\n${base}six`);
    expect(merge(base, base.replace("two\n", ""), base.replace("four", "4"))).toBe("one\nthree\n4\nfive\n");
    expect(merge(base, base.replace("two", "2"), base.replace("two", "II"))).toBeNull();
    expect(merge(base, base.replace("two", "2"), base.replace("three", "3"))).toBeNull();
    expect(merge(base, `${base}a\n`, `${base}b\n`)).toBeNull();
    const both = base.replace("two", "2");
    expect(merge(base, both, both.replace("five", "5"))).toBe("one\n2\nthree\nfour\n5\n");
    expect(merge("a", "a\nb", "a")).toBe("a\nb");
  });

  it("publishes a proposal over what a person changed, and shows what it would do", async () => {
    await write("a.md", base);
    const { revision } = await wiki.read("a.md");
    const { id } = await wiki.submit(agent, { message: "x", publish: false, edits: [{ action: "write", path: "a.md", content: base.replace("five", "[[FIVE]]"), base_revision: revision }] });
    await write("a.md", base.replace("one", "ONE"), revision);
    const joined = "ONE\ntwo\nthree\nfour\n[[FIVE]]\n";
    const waiting = (await wiki.change(id)).edits[0];
    expect(waiting).toMatchObject({ merged: true, problems: [], before: base.replace("one", "ONE"), after: joined });
    await wiki.approve(owner, id);
    expect((await wiki.read("a.md")).content).toBe(joined);
    expect((await wiki.change(id)).edits[0]).toMatchObject({ merged: true, before: base.replace("one", "ONE"), after: joined });
    expect((await wiki.upkeep()).missing).toHaveLength(1);
  });

  it("never joins a drawing, nor a deletion, and moves what changed", async () => {
    const drawing = (text: string) => JSON.stringify({ type: "excalidraw", elements: [{ id: "a", type: "text", text }] }, null, 1);
    await write("d.excalidraw", drawing("one"));
    const { revision } = await wiki.read("d.excalidraw");
    await write("d.excalidraw", drawing("two"), revision);
    const [report] = await wiki.check([{ action: "write", path: "d.excalidraw", content: drawing("three"), base_revision: revision }]);
    expect(report?.conflict).toBe((await wiki.read("d.excalidraw")).revision);
    await expect(wiki.submit(owner, { message: "x", publish: true, edits: [{ action: "delete", path: "d.excalidraw", base_revision: revision }] })).rejects.toThrow(/changed since/);
    const moved = await wiki.submit(owner, { message: "x", publish: true, edits: [{ action: "write", path: "d.excalidraw", new_path: "e.excalidraw", base_revision: revision }] });
    expect(moved.merged).toEqual(["e.excalidraw"]);
    expect((await wiki.read("e.excalidraw")).content).toBe(drawing("two"));
  });

  it("keeps the page whole when a proposal brings what is already there", async () => {
    await write("a.md", "---\ntags: [x]\n---\none\n");
    const { revision } = await wiki.read("a.md");
    const next = "---\ntags: [x]\n---\n[[two]]\n";
    const { id } = await wiki.submit(agent, { message: "x", publish: false, edits: [{ action: "write", path: "a.md", content: next, base_revision: revision }] });
    await write("a.md", next, revision);
    await wiki.approve(owner, id);
    const page = await wiki.read("a.md");
    expect(page).toMatchObject({ content: next, tags: ["x"] });
    expect(await wiki.outgoing(page.id)).toHaveLength(1);
    expect(await wiki.history(page.id)).toHaveLength(2);
  });
});

describe("links", () => {
  it("finds a page written after the link, and keeps the link when it moves", async () => {
    await write("a.md", 'Goes to [[b]].\n');
    expect((await wiki.upkeep()).missing).toMatchObject([{ target: "b", wanted_by: 1 }]);
    await write("b.md", "# The end");
    const b = await wiki.read("b.md");
    expect(await wiki.backlinks(b.id)).toMatchObject([{ path: "a.md", relations: ["links"] }]);
    await wiki.submit(owner, { message: "Move", publish: true, edits: [{ action: "write", path: "b.md", new_path: "deep/c.md", base_revision: b.revision }] });
    expect(await wiki.backlinks(b.id)).toHaveLength(1);
    expect((await wiki.read("b.md")).path).toBe("deep/c.md");
  });

  it("exchanges the paths of two documents in one change", async () => {
    await write("a.md", "A");
    await write("b.md", "B");
    const [a, b] = [await wiki.read("a.md"), await wiki.read("b.md")];
    await wiki.submit(owner, { message: "Swap", publish: true, edits: [
      { action: "write", path: "a.md", new_path: "b.md", base_revision: a.revision },
      { action: "write", path: "b.md", new_path: "a.md", base_revision: b.revision },
    ] });
    expect((await wiki.read("a.md")).content).toBe("B");
  });

  it("walks the links in both directions", async () => {
    await write("a.md", '---\ndepends-on: "[[b]]"\n---\n');
    await write("b.md", "[[c]]");
    await write("c.md", "end");
    const view = new View(wiki, owner, []);
    expect((await view.neighbors("c", 1)).documents.map((one) => one.path)).toEqual(["c.md", "b.md"]);
    expect((await view.neighbors("c", 2)).links).toContainEqual({ from: "a.md", relation: "depends-on", to: "b.md" });
  });
});

describe("search", () => {
  it("finds Portuguese words in another form, without accents, and by tag", async () => {
    await write("liq.md", "---\ntags: [pagamentos]\n---\n# Compensação\nAs liquidações ocorrem à noite.");
    for (const query of ["liquidação", "liquidacoes", "compensacao", "tag:pagamentos", "tag:pagamentos noite"]) {
      expect((await wiki.search(query)).map((one) => one.path), query).toEqual(["liq.md"]);
    }
    expect(await wiki.search("tag:other noite")).toEqual([]);
    expect(await wiki.search("'; drop table documents; --")).toEqual([]);
  });
});

describe("proposals", () => {
  const propose = (path: string, content: string, publish = false, base_revision: number | null = null) =>
    wiki.submit(agent, { message: "From the agent", publish, edits: [{ action: "write", path, content, base_revision }] });

  it("changes nothing until a person approves", async () => {
    const { id, status } = await propose("new.md", "[[nowhere]]");
    expect(status).toBe("proposed");
    expect(await wiki.list()).toEqual([]);
    expect((await wiki.change(id)).edits[0]?.warnings).toHaveLength(1);
    await expect(wiki.approve(agent, id)).rejects.toThrow(/needs the role/);
    await wiki.approve(owner, id, "Good");
    const [revision] = await wiki.history((await wiki.read("new.md")).id);
    expect(revision).toMatchObject({ author: "claude", author_kind: "agent", approved_by: "ana" });
    await expect(wiki.approve(owner, id)).rejects.toThrow(/not waiting/);
  });

  it("lets an agent publish only in its folders", async () => {
    await expect(propose("new.md", "x", true)).rejects.toThrow(/only under drafts\//);
    await expect(propose("draftsx/new.md", "x", true)).rejects.toThrow(/only under/);
    expect((await propose("drafts/new.md", "x", true)).status).toBe("published");
    const { revision } = await wiki.read("drafts/new.md");
    await expect(wiki.submit(agent, { message: "Out", publish: true, edits: [
      { action: "write", path: "drafts/new.md", new_path: "home.md", base_revision: revision },
    ] })).rejects.toThrow(/only under/);
  });

  it("does not publish a proposal whose page changed meanwhile", async () => {
    await write("a.md", "one");
    const { revision } = await wiki.read("a.md");
    const { id } = await propose("a.md", "agent", false, revision);
    await write("a.md", "person", revision);
    await expect(wiki.approve(owner, id)).rejects.toThrow(/changed since/);
    expect((await wiki.change(id)).status).toBe("proposed");
    await wiki.reject(owner, id, "Too late");
    expect(await wiki.change(id)).toMatchObject({ status: "rejected", note: "Too late" });
  });

  it("gives no agent the right to decide, and refuses a revoked token", async () => {
    await expect(principals.create({ name: "x", kind: "agent", role: "editor" })).rejects.toThrow(/reads or proposes/);
    const { token, principal } = await principals.create({ name: "y", kind: "agent", role: "reader" });
    expect((await principals.byToken(token))?.name).toBe("y");
    await principals.revoke(principal.id);
    expect(await principals.byToken(token)).toBeNull();
  });
});
