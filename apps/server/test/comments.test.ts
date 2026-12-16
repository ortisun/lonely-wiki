import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { beforeEach, expect, it } from "vitest";

import { Comments } from "../src/comments.ts";
import { openDb } from "../src/db.ts";
import { type Principal, Principals } from "../src/principals.ts";
import { Stories } from "../src/stories.ts";
import { View } from "../src/view.ts";
import { Wiki } from "../src/wiki.ts";

let wiki: Wiki;
let comments: Comments;
let views: { ana: View; leo: View; agent: View; mute: View };

beforeEach(async () => {
  const db = await openDb({});
  wiki = new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  comments = new Comments(db);
  const principals = new Principals(db);
  const view = async (name: string, kind: Principal["kind"], role: Principal["role"], hidden: string[] = []) => new View(wiki, (await principals.create({ name, kind, role })).principal, hidden);
  views = { ana: await view("Ana", "person", "owner"), leo: await view("Leo", "person", "reader"), agent: await view("claude", "agent", "proposer"), mute: await view("bot", "agent", "reader") };
  await views.ana.submit({ message: "x", publish: true, edits: [{ action: "write", path: "a.md", content: "a" }] });
});

it("keeps a conversation until it is resolved, and opens it again with an answer", async () => {
  const { id } = await comments.add(views.leo, { path: "a", text: " Is this right? " });
  const reply = await comments.add(views.agent, { path: "a.md", text: "Yes", reply_to: id });
  // An answer to an answer stays in the one conversation.
  await comments.add(views.ana, { path: "a.md", text: "Thanks", reply_to: reply.id });
  expect((await comments.of(views.leo, "a.md")).map(({ author, parent, text }) => [author, parent, text])).toEqual([["Leo", null, "Is this right?"], ["claude", id, "Yes"], ["Ana", id, "Thanks"]]);
  expect(await comments.open(views.leo)).toMatchObject([{ path: "a.md", replies: 2 }]);
  await expect(comments.resolve(views.agent, id, true)).rejects.toThrow(/author of the comment or an editor/);
  await expect(comments.resolve(views.ana, reply.id, true)).rejects.toThrow(/first comment/);
  await comments.resolve(views.leo, id, true);
  expect(await comments.open(views.ana)).toEqual([]);
  expect((await comments.of(views.ana, "a.md"))[0]).toMatchObject({ resolved_by: "Leo" });
  await comments.add(views.agent, { path: "a.md", text: "One more thing", reply_to: id });
  expect(await comments.open(views.ana)).toHaveLength(1);
});

it("follows a document that moves, and stays closed with its folder", async () => {
  const { id } = await comments.add(views.ana, { path: "a.md", text: "x" });
  const { revision } = await wiki.read("a.md");
  await views.ana.submit({ message: "x", publish: true, edits: [{ action: "write", path: "a.md", new_path: "shut/a.md", base_revision: revision }] });
  expect(await comments.of(views.ana, "shut/a.md")).toHaveLength(1);
  const out = new View(wiki, views.leo.user, ["shut/"]);
  expect(await comments.open(out)).toEqual([]);
  await expect(comments.of(out, "shut/a.md")).rejects.toThrow(/no document/);
  await expect(comments.add(out, { path: "shut/a.md", text: "x" })).rejects.toThrow(/no document/);
  await expect(comments.resolve(out, id, true)).rejects.toThrow(/no comment/);
});

it("lets the author remove a comment without answers, and an agent that only reads say nothing", async () => {
  const { id } = await comments.add(views.leo, { path: "a.md", text: "x" });
  await expect(comments.remove(views.agent, id)).rejects.toThrow(/removes it/);
  const reply = await comments.add(views.ana, { path: "a.md", text: "y", reply_to: id });
  await expect(comments.remove(views.leo, id)).rejects.toThrow(/has answers/);
  await comments.remove(views.ana, reply.id);
  await comments.remove(views.leo, id);
  expect(await comments.of(views.ana, "a.md")).toEqual([]);
  await expect(comments.add(views.mute, { path: "a.md", text: "x" })).rejects.toThrow(/does not comment/);
  await expect(comments.add(views.leo, { path: "a.md", text: "  " })).rejects.toThrow(/1 to 10,000/);
  await expect(comments.add(views.leo, { path: "a.md", text: "x", reply_to: 999 })).rejects.toThrow(/no comment 999/);
});
