import { mkdtempSync } from "node:fs";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { serve } from "@hono/node-server";
import * as decoding from "lib0/decoding";
import * as encoding from "lib0/encoding";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { WebSocket } from "ws";
import { Awareness, applyAwarenessUpdate, encodeAwarenessUpdate } from "y-protocols/awareness";
import { readSyncMessage, writeSyncStep1, writeUpdate } from "y-protocols/sync";
import * as Y from "yjs";

import { createApp } from "../src/app.ts";
import { config } from "../src/config.ts";
import { openDb } from "../src/db.ts";
import { Principals } from "../src/principals.ts";
import { Stories } from "../src/stories.ts";
import { Together } from "../src/together.ts";
import { Wiki } from "../src/wiki.ts";

// Several people write one text at the same time. The tests open real connections to a real
// server, since what matters is what crosses them.
let server: ReturnType<typeof serve>;
let together: Together;
let principals: Principals;
let base: string;
const token: Record<string, string> = {};
const peers: Peer[] = [];
const PAGE = "# Clearing\n\nThe bank sends the files at night.\n\nThe shop is paid the next day.\n";

beforeEach(async () => {
  const db = await openDb({});
  const wiki = new Wiki(db, new Stories({ command: config.lonelyChart, cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  principals = new Principals(db);
  together = new Together(wiki, principals, { grace: 0, wait: 100 });
  const app = createApp({ wiki, principals, web: "/nowhere", together });
  await new Promise<void>((resolve) => { server = serve({ fetch: app.fetch, port: 0, hostname: "127.0.0.1" }, () => resolve()); });
  together.attach(server as never);
  base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  for (const [name, role] of [["Ana", "owner"], ["Eva", "editor"], ["Bia", "editor"], ["Caio", "proposer"], ["Rui", "reader"]] as const) {
    token[name] = (await principals.create({ name, kind: "person", role })).token;
  }
  token.Bot = (await principals.create({ name: "Bot", kind: "agent", role: "proposer" })).token;
  expect((await publish("Ana", "Clearing.md", PAGE)).status).toBe(200);
});

afterEach(async () => {
  for (const peer of peers.splice(0)) peer.leave();
  together.close();
  await new Promise((resolve) => server.close(resolve));
});

const ask = async (who: string, path: string, body?: unknown) => {
  const response = await fetch(base + path, {
    method: body ? "POST" : "GET", headers: { authorization: `Bearer ${token[who]}`, "content-type": "application/json", origin: base }, ...(body ? { body: JSON.stringify(body) } : {}),
  });
  const text = await response.text();
  return { status: response.status, text, json: () => JSON.parse(text) };
};
const read = async (path: string) => (await ask("Ana", `/api/document?path=${encodeURIComponent(path)}`)).json() as { revision: number; content: string; author: string };
const publish = async (who: string, path: string, content: string, base_revision: number | null = null) =>
  ask(who, "/api/changes", { message: "x", publish: true, edits: [{ action: "write", path, content, base_revision }] });
const until = async (what: () => boolean, label = "") => {
  for (let tries = 0; tries < 300 && !what(); tries += 1) await new Promise((resolve) => setTimeout(resolve, 10));
  expect(what(), label).toBe(true);
};
const vector = (doc: Y.Doc): string => Buffer.from(Y.encodeStateVector(doc)).toString("base64");

/** One browser in a session: a text of its own, which the connection keeps the same as the others'. */
class Peer {
  doc: Y.Doc;
  text: Y.Text;
  awareness: Awareness;
  /** What the wiki said in words: who is here, which version the text goes on from. */
  told: Record<string, unknown>[] = [];
  socket: WebSocket;
  refused: number | null = null;
  ended: number | null = null;
  synced = false;

  constructor(who: string, path: string, options: { doc?: Y.Doc; seed?: number; origin?: string; headers?: Record<string, string> } = {}) {
    this.doc = options.doc ?? new Y.Doc();
    this.text = this.doc.getText("text");
    this.awareness = new Awareness(this.doc);
    const seed = options.seed === undefined ? "" : `&seed=${options.seed}`;
    this.socket = new WebSocket(`${base.replace("http", "ws")}/api/together?path=${encodeURIComponent(path)}${seed}`, {
      headers: options.headers ?? { ...(token[who] ? { authorization: `Bearer ${token[who]}` } : {}), origin: options.origin ?? base },
    });
    this.socket.binaryType = "arraybuffer";
    this.socket.on("unexpected-response", (_request, response) => { this.refused = response.statusCode ?? 0; });
    this.socket.on("error", () => undefined);
    this.socket.on("close", (code) => { this.ended = code; });
    this.socket.on("open", () => {
      const encoder = encoding.createEncoder();
      encoding.writeVarUint(encoder, 0);
      writeSyncStep1(encoder, this.doc);
      this.socket.send(encoding.toUint8Array(encoder));
    });
    this.socket.on("message", (data, binary) => {
      if (!binary) { this.told.push(JSON.parse(String(data))); return; }
      const decoder = decoding.createDecoder(new Uint8Array(data as ArrayBuffer));
      const kind = decoding.readVarUint(decoder);
      if (kind === 0) {
        const encoder = encoding.createEncoder();
        encoding.writeVarUint(encoder, 0);
        if (readSyncMessage(decoder, encoder, this.doc, this) === 1) this.synced = true;
        if (encoding.length(encoder) > 1) this.socket.send(encoding.toUint8Array(encoder));
      } else if (kind === 1) applyAwarenessUpdate(this.awareness, decoding.readVarUint8Array(decoder), this);
    });
    this.doc.on("update", (update: Uint8Array, origin: unknown) => {
      if (origin === this || this.socket.readyState !== WebSocket.OPEN) return;
      const encoder = encoding.createEncoder();
      encoding.writeVarUint(encoder, 0);
      writeUpdate(encoder, update);
      this.socket.send(encoding.toUint8Array(encoder));
    });
    peers.push(this);
  }

  /** Say who writes here, as the screen does for the cursor of each person. */
  introduce(name: string): void {
    this.awareness.setLocalStateField("user", { name });
    const encoder = encoding.createEncoder();
    encoding.writeVarUint(encoder, 1);
    encoding.writeVarUint8Array(encoder, encodeAwarenessUpdate(this.awareness, [this.doc.clientID]));
    this.socket.send(encoding.toUint8Array(encoder));
  }

  said(type: string): Record<string, unknown> | undefined {
    return this.told.findLast((one) => one.type === type);
  }

  async ready(): Promise<this> {
    await until(() => this.synced && Boolean(this.said("hello")), "the session opened");
    return this;
  }

  leave(): void {
    this.socket.close();
  }
}

describe("a text that several people write", () => {
  it("is the same for all of them, whoever writes where", async () => {
    const eva = await new Peer("Eva", "Clearing.md").ready();
    const bia = await new Peer("Bia", "clearing").ready();
    const { revision } = await read("Clearing.md");
    expect(eva.text.toString()).toBe(PAGE);
    expect(bia.text.toString()).toBe(PAGE);
    expect(eva.said("hello")).toMatchObject({ seed: revision, base: revision, name: "Eva", path: "Clearing.md" });
    await until(() => (eva.said("people")?.people as unknown[])?.length === 2);
    expect((eva.said("people")?.people as { name: string }[]).map((one) => one.name)).toEqual(["Eva", "Bia"]);
    expect(new Set((bia.said("people")?.people as { color: number }[]).map((one) => one.color)).size).toBe(2);

    eva.text.insert(PAGE.indexOf("The bank"), "Every day, ");
    bia.text.insert(bia.text.length, "\nThe fee is taken first.\n");
    const whole = PAGE.replace("The bank", "Every day, The bank") + "\nThe fee is taken first.\n";
    await until(() => eva.text.toString() === whole && bia.text.toString() === whole, "both have both");

    // Who leaves is no longer listed, and who arrives later gets the text as it is now.
    bia.leave();
    await until(() => (eva.said("people")?.people as unknown[])?.length === 1);
    const caio = await new Peer("Caio", "Clearing.md").ready();
    expect(caio.text.toString()).toBe(whole);
  });

  it("opens only for a person who may write the document, from the screens of the wiki", async () => {
    await publish("Ana", "People/Salaries.md", "# Salaries\n");
    await publish("Ana", "card.png", "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==");
    await ask("Ana", "/api/closed", { folder: "people", readers: [] });
    const tries: [string, Peer, number][] = [
      ["nobody", new Peer("nobody", "Clearing.md"), 401],
      ["a reader", new Peer("Rui", "Clearing.md"), 403],
      ["an agent", new Peer("Bot", "Clearing.md"), 403],
      ["another site", new Peer("Eva", "Clearing.md", { origin: "https://evil.example" }), 403],
      ["no origin", new Peer("Eva", "Clearing.md", { headers: { authorization: `Bearer ${token.Eva}` } }), 403],
      ["a closed folder", new Peer("Eva", "People/Salaries.md"), 404],
      ["a document that is not there", new Peer("Eva", "Nothing.md"), 404],
      ["an image", new Peer("Eva", "card.png"), 400],
    ];
    for (const [label, peer, status] of tries) {
      await until(() => peer.refused !== null || peer.synced, label);
      expect([label, peer.refused], label).toEqual([label, status]);
    }
    // The owner reads the closed folder, and writes there.
    expect((await new Peer("Ana", "People/Salaries.md").ready()).text.toString()).toBe("# Salaries\n");
  });

  it("shows each cursor under the name of who signed in, and no other", async () => {
    const eva = await new Peer("Eva", "Clearing.md").ready();
    const bia = await new Peer("Bia", "Clearing.md").ready();
    eva.introduce("Eva");
    await until(() => [...bia.awareness.getStates().values()].some((state) => (state.user as { name: string } | undefined)?.name === "Eva"));
    bia.introduce("Ana");
    await until(() => bia.ended !== null, "the one who lied is put out");
    expect(bia.ended).toBe(4403);
    expect([...eva.awareness.getStates().values()].some((state) => (state.user as { name: string } | undefined)?.name === "Ana")).toBe(false);
  });

  it("ends for someone who may no longer read the document", async () => {
    await publish("Ana", "People/Salaries.md", "# Salaries\n");
    const eva = await new Peer("Eva", "People/Salaries.md").ready();
    const ana = await new Peer("Ana", "People/Salaries.md").ready();
    await ask("Ana", "/api/closed", { folder: "people", readers: [] });
    await together.recheck();
    await until(() => eva.ended !== null);
    expect(eva.ended).toBe(4403);
    expect(ana.ended).toBeNull();
  });
});

describe("saving what several people wrote", () => {
  it("publishes the text of the session under the name of who saved, and everyone goes on from it", async () => {
    const eva = await new Peer("Eva", "Clearing.md").ready();
    const bia = await new Peer("Bia", "Clearing.md").ready();
    const first = (await read("Clearing.md")).revision;
    eva.text.insert(eva.text.length, "Eva adds this.\n");
    await until(() => bia.text.toString().endsWith("Eva adds this.\n"));
    bia.text.insert(bia.text.length, "Bia adds that.\n");

    const saved = await ask("Bia", "/api/together/save", { path: "Clearing.md", message: "Two of us", publish: true, vector: vector(bia.doc) });
    expect(saved.status, saved.text).toBe(200);
    expect(saved.json()).toMatchObject({ status: "published", merged: [] });
    const now = await read("Clearing.md");
    expect(now).toMatchObject({ content: `${PAGE}Eva adds this.\nBia adds that.\n`, author: "Bia" });
    expect(now.revision).not.toBe(first);
    await until(() => Boolean(eva.said("base")) && Boolean(bia.said("base")));
    expect(eva.said("base")).toMatchObject({ revision: now.revision, by: "Bia" });

    // Eva goes on, and saves over the version of Bia without anything to join.
    eva.text.insert(eva.text.length, "And Eva goes on.\n");
    const again = await ask("Eva", "/api/together/save", { path: "Clearing.md", message: "", publish: true, vector: vector(eva.doc) });
    expect(again.status, again.text).toBe(200);
    expect(again.json()).toMatchObject({ status: "published", merged: [] });
    expect((await read("Clearing.md")).content).toBe(`${PAGE}Eva adds this.\nBia adds that.\nAnd Eva goes on.\n`);
    const history = (await ask("Ana", "/api/history?path=Clearing.md")).json() as { author: string; message: string }[];
    expect(history.slice(0, 2).map((one) => [one.author, one.message])).toEqual([["Eva", "Edit Clearing.md"], ["Bia", "Two of us"]]);
  });

  it("waits for the last words of who saves, and refuses when they do not arrive", async () => {
    const eva = await new Peer("Eva", "Clearing.md").ready();
    // Words that the wiki never got: the vector says one more than the connection carried.
    const ahead = new Y.Doc();
    Y.applyUpdate(ahead, Y.encodeStateAsUpdate(eva.doc));
    ahead.getText("text").insert(0, "Never sent. ");
    const refused = await ask("Eva", "/api/together/save", { path: "Clearing.md", message: "", publish: true, vector: vector(ahead) });
    expect(refused.status).toBe(409);
    expect(refused.text).toMatch(/did not get the last words/);
    expect((await read("Clearing.md")).content).toBe(PAGE);
    // Someone who is not in the session saves nothing through it.
    expect((await ask("Bia", "/api/together/save", { path: "Clearing.md", message: "", publish: true, vector: vector(eva.doc) })).status).toBe(409);
  });

  it("joins a version that someone published outside the session, and shows it to everyone", async () => {
    const eva = await new Peer("Eva", "Clearing.md").ready();
    const bia = await new Peer("Bia", "Clearing.md").ready();
    const { revision } = await read("Clearing.md");
    eva.text.insert(eva.text.length, "Written together.\n");
    // Caio, alone in another window, proposes a change of the first paragraph, and Ana approves it.
    const outside = PAGE.replace("at night", "at two in the morning");
    const proposed = await ask("Caio", "/api/changes", { message: "The hour", publish: false, edits: [{ action: "write", path: "Clearing.md", content: outside, base_revision: revision }] });
    expect((await ask("Ana", `/api/changes/${proposed.json().id}/approve`, { note: "" })).status).toBe(200);
    await until(() => Boolean(bia.said("outside")));
    expect(bia.said("outside")).toMatchObject({ by: "Caio" });
    expect(eva.said("base")).toBeUndefined();

    await until(() => bia.text.toString().endsWith("Written together.\n"));
    const saved = await ask("Bia", "/api/together/save", { path: "Clearing.md", message: "", publish: true, vector: vector(bia.doc) });
    expect(saved.status, saved.text).toBe(200);
    expect(saved.json().merged).toEqual(["Clearing.md"]);
    const joined = `${outside}Written together.\n`;
    expect((await read("Clearing.md")).content).toBe(joined);
    await until(() => eva.text.toString() === joined && bia.text.toString() === joined, "the text of the session has the other version too");
    expect(eva.said("base")).toMatchObject({ revision: (await read("Clearing.md")).revision });
  });

  it("refuses when the two versions change the same place, until someone says that the text has both", async () => {
    const eva = await new Peer("Eva", "Clearing.md").ready();
    const { revision } = await read("Clearing.md");
    eva.text.delete(PAGE.indexOf("at night"), "at night".length);
    eva.text.insert(PAGE.indexOf("at night"), "at dawn");
    expect((await publish("Caio", "Clearing.md", PAGE.replace("at night", "at two in the morning"), revision)).status).toBe(403);
    expect((await publish("Bia", "Clearing.md", PAGE.replace("at night", "at two in the morning"), revision)).status).toBe(200);
    const refused = await ask("Eva", "/api/together/save", { path: "Clearing.md", message: "", publish: true, vector: vector(eva.doc) });
    expect(refused.status).toBe(422);
    expect(refused.json().details[0]).toMatchObject({ path: "Clearing.md", conflict: (await read("Clearing.md")).revision });
    const over = await ask("Eva", "/api/together/save", { path: "Clearing.md", message: "", publish: true, vector: vector(eva.doc), base: (await read("Clearing.md")).revision });
    expect(over.status, over.text).toBe(200);
    expect((await read("Clearing.md")).content).toBe(PAGE.replace("at night", "at dawn"));
  });

  it("proposes the text for someone who does not publish, and the session goes on from the same version", async () => {
    const caio = await new Peer("Caio", "Clearing.md").ready();
    const eva = await new Peer("Eva", "Clearing.md").ready();
    const { revision } = await read("Clearing.md");
    caio.text.insert(caio.text.length, "Caio proposes this.\n");
    expect((await ask("Caio", "/api/together/save", { path: "Clearing.md", message: "", publish: true, vector: vector(caio.doc) })).status).toBe(403);
    const proposed = await ask("Caio", "/api/together/save", { path: "Clearing.md", message: "", publish: false, vector: vector(caio.doc) });
    expect(proposed.json()).toMatchObject({ status: "proposed" });
    expect((await read("Clearing.md")).revision).toBe(revision);
    await until(() => Boolean(eva.said("proposed")));
    expect(eva.said("proposed")).toMatchObject({ by: "Caio", change: proposed.json().id });
    expect(eva.said("base")).toBeUndefined();
  });

  it("carries the files of the page in the same change", async () => {
    const eva = await new Peer("Eva", "Clearing.md").ready();
    eva.text.insert(eva.text.length, "\n![[card.png]]\n");
    const png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    const saved = await ask("Eva", "/api/together/save", {
      path: "Clearing.md", message: "", publish: true, vector: vector(eva.doc),
      edits: [{ action: "write", path: "card.png", content: png, base_revision: null }, { action: "write", path: "Clearing.md", content: "not this", base_revision: null }],
    });
    expect(saved.status, saved.text).toBe(400);
    const again = await ask("Eva", "/api/together/save", {
      path: "Clearing.md", message: "", publish: true, vector: vector(eva.doc), edits: [{ action: "write", path: "card.png", content: png, base_revision: null }],
    });
    expect(again.status, again.text).toBe(200);
    expect((await ask("Ana", "/api/document?path=card.png")).status).toBe(200);
  });
});

describe("coming back to a session", () => {
  it("joins what was written without a connection, and never writes the page twice", async () => {
    const eva = await new Peer("Eva", "Clearing.md").ready();
    const { revision } = await read("Clearing.md");
    eva.leave();
    await until(() => eva.ended !== null);
    // The session ended with its last person. Eva goes on writing, and returns with her text.
    eva.text.insert(eva.text.length, "Written on the train.\n");
    const back = await new Peer("Eva", "Clearing.md", { doc: eva.doc, seed: revision }).ready();
    const bia = await new Peer("Bia", "Clearing.md").ready();
    expect(back.text.toString()).toBe(`${PAGE}Written on the train.\n`);
    await until(() => bia.text.toString() === `${PAGE}Written on the train.\n`, "the others get what was written away");
  });

  it("keeps the text a moment for a connection that dropped, and ends at once when the last person leaves on purpose", async () => {
    together.close();
    const patient = new Together((together as unknown as { wiki: Wiki }).wiki, principals, { grace: 60_000 });
    patient.attach(server as never);
    try {
      const eva = await new Peer("Eva", "Clearing.md").ready();
      eva.text.insert(eva.text.length, "Not saved yet.\n");
      await until(() => patient.sessions().length === 1);
      eva.socket.terminate();
      await until(() => eva.ended !== null);
      // The connection dropped: someone who opens the editor now finds the words.
      const bia = await new Peer("Bia", "Clearing.md").ready();
      expect(bia.text.toString()).toBe(`${PAGE}Not saved yet.\n`);
      bia.socket.send(JSON.stringify({ type: "bye" }));
      bia.leave();
      await until(() => patient.sessions().length === 0, "the session ended with who left");
      expect((await new Peer("Caio", "Clearing.md").ready()).text.toString()).toBe(PAGE);
    } finally {
      for (const peer of peers.splice(0)) peer.leave();
      patient.close();
    }
  });

  it("says so when the others saved and left meanwhile, and keeps out a text that starts elsewhere", async () => {
    const eva = await new Peer("Eva", "Clearing.md").ready();
    const bia = await new Peer("Bia", "Clearing.md").ready();
    const { revision } = await read("Clearing.md");
    eva.leave();
    await until(() => eva.ended !== null);
    bia.text.insert(bia.text.length, "Bia saves this.\n");
    expect((await ask("Bia", "/api/together/save", { path: "Clearing.md", message: "", publish: true, vector: vector(bia.doc) })).status).toBe(200);
    bia.leave();
    await until(() => bia.ended !== null);
    // A new session starts from the version of Bia. The text of Eva starts from the one before.
    eva.text.insert(0, "Eva, away. ");
    const back = new Peer("Eva", "Clearing.md", { doc: eva.doc, seed: revision });
    await until(() => back.ended !== null);
    expect(back.ended).toBe(4409);
    expect(back.said("ended")).toMatchObject({ base: (await read("Clearing.md")).revision });
    const fresh = await new Peer("Caio", "Clearing.md").ready();
    expect(fresh.text.toString()).toBe(`${PAGE}Bia saves this.\n`);
  });
});
