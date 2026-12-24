// Several people write one text at the same time. A session is the text of one document as the
// people in it see it now: a Yjs document in the memory of the server, which every browser in
// the session keeps a copy of and which the connections keep the same. Nothing of a session is
// in the database. Saving is still a change of the wiki, made by a person, with a base.
import type { IncomingMessage, Server } from "node:http";
import type { Duplex } from "node:stream";

import { fold } from "@lonely-wiki/core";
import * as decoding from "lib0/decoding";
import * as encoding from "lib0/encoding";
import { type RawData, type WebSocket, WebSocketServer } from "ws";
import { Awareness, applyAwarenessUpdate, encodeAwarenessUpdate, removeAwarenessStates } from "y-protocols/awareness";
import { readSyncMessage, writeSyncStep1, writeUpdate } from "y-protocols/sync";
import * as Y from "yjs";

import { WikiError } from "./errors.ts";
import { type Principal, type Principals, SESSION_COOKIE, atLeast } from "./principals.ts";
import { View } from "./view.ts";
import type { EditInput, Wiki } from "./wiki.ts";

/** The two kinds of message of the Yjs protocol, as every Yjs connection numbers them. */
const SYNC = 0;
const AWARENESS = 1;
/** The kinds that are written as text. A drawing is edited by one person at a time. */
const WRITTEN = new Set(["page", "mermaid", "lonely-chart"]);
/** How many connections one session takes. */
export const MOST_PEOPLE = 20;
/** How many colors tell the cursors apart. The screens hold the colors. */
export const COLORS = 6;
/** The largest message that a connection may send: a page of a megabyte and what surrounds it. */
const MOST_BYTES = 2 * 1024 * 1024;
/** The codes that close a connection, for the screens to say why. */
export const CLOSED = { broken: 4400, refused: 4403, ended: 4409, full: 4429 } as const;

interface Member {
  socket: WebSocket;
  user: Principal;
  /** What proved who this is, to ask again whether it still holds. */
  token: string;
  /** The numbers under which this connection shows a cursor. */
  clients: Set<number>;
  color: number;
  /** Whether the person left on purpose, and not because a connection dropped. */
  bye?: boolean;
}

interface Room {
  /** The number of the document. */
  id: number;
  /** The revision whose text the session started from. A text that started elsewhere is not joined. */
  seed: number;
  /** The revision that the text of the session goes on from: the one a save names as its base. */
  base: number;
  doc: Y.Doc;
  awareness: Awareness;
  members: Set<Member>;
  /** How many saves of this session are being written now. */
  saving: number;
  ending?: ReturnType<typeof setTimeout> | undefined;
}

export interface TogetherOptions {
  /** How long a session with nobody in it is kept, for someone whose connection dropped. */
  grace?: number;
  /** How long a save waits for the last words of who saves. */
  wait?: number;
  /** How often the wiki asks again whether each person may still write the document. */
  recheck?: number;
}

/**
 * The text of a revision as a Yjs document, always the same bytes for the same revision. So a
 * browser that comes back with a text that started from this revision joins a session that
 * started from it too, and the page is not written twice.
 */
export function seeded(revision: number, content: string): Uint8Array {
  const doc = new Y.Doc();
  doc.clientID = revision;
  if (content) doc.getText("text").insert(0, content);
  const update = Y.encodeStateAsUpdate(doc);
  doc.destroy();
  return update;
}

/** Make a text say `to` where it says `from`, changing only what differs between the two. */
export function rewrite(text: Y.Text, from: string, to: string): void {
  let start = 0;
  while (start < from.length && start < to.length && from[start] === to[start]) start += 1;
  let [endFrom, endTo] = [from.length, to.length];
  while (endFrom > start && endTo > start && from[endFrom - 1] === to[endTo - 1]) { endFrom -= 1; endTo -= 1; }
  // A character of two units is changed whole.
  const high = (unit: string | undefined): boolean => unit !== undefined && unit >= "\ud800" && unit <= "\udbff";
  if (start > 0 && high(from[start - 1])) start -= 1;
  if (high(from[endFrom - 1]) && endFrom < from.length) { endFrom += 1; endTo += 1; }
  text.doc?.transact(() => {
    text.delete(start, endFrom - start);
    text.insert(start, to.slice(start, endTo));
  });
}

const frame = (kind: number, write: (encoder: encoding.Encoder) => void): Uint8Array => {
  const encoder = encoding.createEncoder();
  encoding.writeVarUint(encoder, kind);
  write(encoder);
  return encoding.toUint8Array(encoder);
};

export class Together {
  private readonly wiki: Wiki;
  private readonly principals: Principals;
  private readonly grace: number;
  private readonly wait: number;
  private readonly every: number;
  private readonly rooms = new Map<number, Room>();
  private readonly sockets = new WebSocketServer({ noServer: true, maxPayload: MOST_BYTES });
  private timer: ReturnType<typeof setInterval> | undefined;
  private detach: () => void = () => undefined;

  constructor(wiki: Wiki, principals: Principals, options: TogetherOptions = {}) {
    this.wiki = wiki;
    this.principals = principals;
    this.grace = options.grace ?? 60_000;
    this.wait = options.wait ?? 3000;
    this.every = options.recheck ?? 60_000;
  }

  /** Take the connections that a browser opens at `/api/together`, on the server of the wiki. */
  attach(server: Server): void {
    const upgrade = (request: IncomingMessage, socket: Duplex, head: Buffer) => {
      const url = new URL(request.url ?? "/", "http://wiki");
      if (url.pathname !== "/api/together") { socket.destroy(); return; }
      this.admit(request, url).then(
        (entry) => this.sockets.handleUpgrade(request, socket, head, (opened) => this.enter(opened, entry)),
        (error: unknown) => {
          if (!(error instanceof WikiError)) console.error("A session of writing together did not open:", error);
          const status = error instanceof WikiError ? error.status : 500;
          socket.end(`HTTP/1.1 ${status} Refused\r\nConnection: close\r\nContent-Length: 0\r\n\r\n`);
        },
      );
    };
    server.on("upgrade", upgrade);
    this.detach = () => server.off("upgrade", upgrade);
    this.timer = setInterval(() => void this.recheck().catch((error: unknown) => console.error("The sessions were not checked:", error)), this.every);
    this.timer.unref();
  }

  /**
   * Who asks, and for which document. A connection is not a request of the API, so it is
   * checked here by the same rules: a session of a person, from the screens of this wiki and
   * no other site, for a document that the person reads and may write.
   */
  private async admit(request: IncomingMessage, url: URL) {
    const { origin, host, authorization, cookie } = request.headers;
    let from = "";
    try { from = new URL(origin ?? "").host; } catch { /* No origin, or not an address: refused below. */ }
    if (!host || from !== host) throw new WikiError(403, "A session opens from the screens of the wiki.");
    const bearer = /^Bearer (.+)$/i.exec(authorization ?? "")?.[1];
    const kept = new RegExp(`(?:^|;\\s*)${SESSION_COOKIE}=([^;]+)`).exec(cookie ?? "")?.[1];
    const token = bearer ?? (kept ? decodeURIComponent(kept) : "");
    const user = token ? await this.principals.byToken(token) : null;
    if (!user) throw new WikiError(401, "Sign in first.");
    if (user.kind !== "person") throw new WikiError(403, "A person writes with others. An agent proposes a change.");
    if (!atLeast(user, "proposer")) throw new WikiError(403, `${user.name} reads the wiki and does not write it.`);
    const document = await new View(this.wiki, user, await this.principals.hidden(user)).read(url.searchParams.get("path") ?? "");
    if (document.deleted) throw new WikiError(404, `There is no document ${document.path}.`);
    if (!WRITTEN.has(document.kind)) throw new WikiError(400, "A page, a Mermaid diagram and a story are written by several people at once. A drawing is not.");
    const seed = url.searchParams.get("seed");
    return {
      user, token, seed: seed === null ? undefined : Number(seed),
      document: { id: document.id as number, path: document.path as string, revision: document.revision as number, content: document.content as string },
    };
  }

  private enter(socket: WebSocket, entry: Awaited<ReturnType<Together["admit"]>>): void {
    const { user, token, document } = entry;
    const room = this.rooms.get(document.id) ?? this.open(document);
    if (room.ending) clearTimeout(room.ending);
    room.ending = undefined;
    const say = (message: unknown) => socket.send(JSON.stringify(message));
    // A text that started from another revision would bring the page a second time.
    if (entry.seed !== undefined && entry.seed !== room.seed) {
      say({ type: "ended", base: room.base });
      socket.close(CLOSED.ended);
      this.emptied(room);
      return;
    }
    if (room.members.size >= MOST_PEOPLE) {
      say({ type: "full" });
      socket.close(CLOSED.full);
      return;
    }
    const taken = new Set([...room.members].map((one) => one.color));
    const member: Member = { socket, user, token, clients: new Set(), color: [...Array(COLORS).keys()].find((color) => !taken.has(color)) ?? room.members.size % COLORS };
    room.members.add(member);
    say({ type: "hello", seed: room.seed, base: room.base, name: user.name, path: document.path, color: member.color });
    this.people(room);
    socket.send(frame(SYNC, (encoder) => writeSyncStep1(encoder, room.doc)));
    const here = [...room.awareness.getStates().keys()];
    if (here.length) socket.send(frame(AWARENESS, (encoder) => encoding.writeVarUint8Array(encoder, encodeAwarenessUpdate(room.awareness, here))));
    socket.on("message", (data: RawData, binary: boolean) => {
      // The one thing a browser says in words: that the person leaves on purpose.
      if (!binary) { member.bye = String(data).slice(0, 100) === '{"type":"bye"}'; return; }
      try {
        const bytes = Array.isArray(data) ? Buffer.concat(data) : data instanceof ArrayBuffer ? Buffer.from(data) : data;
        this.take(room, member, new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength));
      } catch {
        socket.close(CLOSED.broken);
      }
    });
    socket.on("error", () => socket.terminate());
    socket.on("close", () => {
      if (!room.members.delete(member)) return;
      removeAwarenessStates(room.awareness, [...member.clients], null);
      this.people(room);
      // Whoever closes the editor takes the text along. A connection that dropped may come back for it.
      if (member.bye) this.end(room);
      else this.emptied(room);
    });
  }

  private open(document: { id: number; revision: number; content: string }): Room {
    const doc = new Y.Doc();
    Y.applyUpdate(doc, seeded(document.revision, document.content));
    const awareness = new Awareness(doc);
    // The server is in no session: it shows no cursor.
    awareness.setLocalState(null);
    const room: Room = { id: document.id, seed: document.revision, base: document.revision, doc, awareness, members: new Set(), saving: 0 };
    doc.on("update", (update: Uint8Array, origin: unknown) => {
      const message = frame(SYNC, (encoder) => writeUpdate(encoder, update));
      for (const member of room.members) if (member !== origin) member.socket.send(message);
    });
    awareness.on("update", ({ added, updated, removed }: { added: number[]; updated: number[]; removed: number[] }) => {
      const message = frame(AWARENESS, (encoder) => encoding.writeVarUint8Array(encoder, encodeAwarenessUpdate(awareness, [...added, ...updated, ...removed])));
      for (const member of room.members) member.socket.send(message);
    });
    this.rooms.set(room.id, room);
    return room;
  }

  private take(room: Room, member: Member, bytes: Uint8Array): void {
    const decoder = decoding.createDecoder(bytes);
    const kind = decoding.readVarUint(decoder);
    if (kind === SYNC) {
      const answer = encoding.createEncoder();
      encoding.writeVarUint(answer, SYNC);
      readSyncMessage(decoder, answer, room.doc, member);
      if (encoding.length(answer) > 1) member.socket.send(encoding.toUint8Array(answer));
    } else if (kind === AWARENESS) {
      const update = decoding.readVarUint8Array(decoder);
      if (!this.honest(room, member, update)) {
        member.socket.send(JSON.stringify({ type: "ended", reason: "name" }));
        member.socket.close(CLOSED.refused);
        return;
      }
      applyAwarenessUpdate(room.awareness, update, member);
    }
  }

  /**
   * Whether a connection speaks only for itself: the cursors it shows carry the name of who
   * signed in, and none of them is the cursor of another connection.
   */
  private honest(room: Room, member: Member, update: Uint8Array): boolean {
    const decoder = decoding.createDecoder(update);
    for (let left = decoding.readVarUint(decoder); left > 0; left -= 1) {
      const client = decoding.readVarUint(decoder);
      decoding.readVarUint(decoder);
      const state = JSON.parse(decoding.readVarString(decoder)) as { user?: { name?: unknown } } | null;
      if ([...room.members].some((other) => other !== member && other.clients.has(client))) return false;
      if (state?.user !== undefined && state.user.name !== member.user.name) return false;
      member.clients.add(client);
      if (member.clients.size > 4) return false;
    }
    return true;
  }

  private tell(room: Room, message: unknown): void {
    const text = JSON.stringify(message);
    for (const member of room.members) member.socket.send(text);
  }

  private people(room: Room): void {
    this.tell(room, { type: "people", people: [...room.members].map(({ user, color }) => ({ name: user.name, color })) });
  }

  /** A session that its last person left is kept a moment, for a connection that dropped, and then ends. */
  private emptied(room: Room): void {
    if (room.members.size) return;
    if (this.grace <= 0) this.end(room);
    else {
      room.ending = setTimeout(() => this.end(room), this.grace);
      room.ending.unref();
    }
  }

  private end(room: Room): void {
    if (room.members.size) return;
    if (this.rooms.get(room.id) === room) this.rooms.delete(room.id);
    room.awareness.destroy();
    room.doc.destroy();
  }

  /**
   * Save the text of a session as a change of the wiki, under the name of who saves. The text is
   * the one the server has, after it got the last words of that person (`vector` says which
   * they are), so that what is published is what everyone in the session sees. `base` is given
   * by someone who read what changed outside and says that the text has it.
   */
  async save(view: View, user: Principal, input: { path: string; message: string; publish: boolean; vector: string; base?: number | undefined; edits?: readonly EditInput[] | undefined }) {
    const document = await view.read(input.path);
    const room = this.rooms.get(document.id);
    if (!room || ![...room.members].some((member) => member.user.id === user.id)) {
      throw new WikiError(409, "You are not writing this document with others now. Open it to edit again, and save from there.");
    }
    let asked: Map<number, number>;
    try {
      asked = Y.decodeStateVector(new Uint8Array(Buffer.from(input.vector, "base64")));
    } catch {
      throw new WikiError(400, "The save does not say which words it has.");
    }
    const arrived = (): boolean => {
      const got = Y.decodeStateVector(Y.encodeStateVector(room.doc));
      return [...asked].every(([client, clock]) => (got.get(client) ?? 0) >= clock);
    };
    for (const start = Date.now(); !arrived();) {
      if (Date.now() - start > this.wait) throw new WikiError(409, "The wiki did not get the last words you wrote. Wait a moment and save again.");
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    const extra = input.edits ?? [];
    if (extra.some((edit) => [edit.path, edit.new_path ?? edit.path].some((path) => fold(path.trim().replace(/^\/+/, "")) === fold(document.path)))) {
      throw new WikiError(400, "The text of the session is what is saved. The other edits of the change are its files.");
    }
    // The text as it is now. Whoever writes while the change is saved is ahead of it, and stays so.
    const content = room.doc.getText("text").toString();
    const frozen = new Y.Doc();
    Y.applyUpdate(frozen, Y.encodeStateAsUpdate(room.doc));
    room.saving += 1;
    try {
      const saved = await view.submit({
        message: input.message.trim() || `Edit ${document.path}`, publish: input.publish,
        edits: [{ action: "write", path: document.path, content, base_revision: input.base ?? room.base }, ...extra],
      });
      if (saved.status !== "published") {
        this.tell(room, { type: "proposed", by: user.name, change: saved.id });
        return saved;
      }
      const [written] = await this.wiki.db.query<{ revision_id: number }>(
        "select e.revision_id from edits e join revisions r on r.id = e.revision_id where e.change_id = $1 and r.document_id = $2", [saved.id, document.id],
      );
      if (written) {
        const published = (await this.wiki.revision(written.revision_id)).content as string;
        // The wiki joined a version from outside the session. The same join is made in the text
        // of the session, as an edit over the text that was saved, so it lands in the right
        // place whatever was written since.
        if (published !== content) {
          rewrite(frozen.getText("text"), content, published);
          Y.applyUpdate(room.doc, Y.encodeStateAsUpdate(frozen, Y.encodeStateVector(room.doc)));
        }
        room.base = written.revision_id;
        this.tell(room, { type: "base", revision: room.base, by: user.name });
      }
      return saved;
    } finally {
      room.saving -= 1;
      frozen.destroy();
    }
  }

  /** Tell a session that its document got a version from outside it. Saving joins the two. */
  async changed(id: number, what: "published" | "proposed" | "rejected"): Promise<void> {
    if (what !== "published" || !this.rooms.size) return;
    const rows = await this.wiki.db.query<{ document_id: number; revision: number; by: string }>(
      `select r.document_id, r.id as revision, p.name as by from edits e join revisions r on r.id = e.revision_id
       join changes c on c.id = e.change_id join principals p on p.id = c.author_id where e.change_id = $1`, [id],
    );
    for (const { document_id, revision, by } of rows) {
      const room = this.rooms.get(document_id);
      if (room && !room.saving) this.tell(room, { type: "outside", revision, by });
    }
  }

  /** Put out of every session whoever may no longer write its document: access revoked, a folder closed, a document deleted. */
  async recheck(): Promise<void> {
    for (const room of [...this.rooms.values()]) {
      const [document] = await this.wiki.db.query<{ path: string; deleted: boolean }>("select path, deleted from documents where id = $1", [room.id]);
      for (const member of [...room.members]) {
        const user = await this.principals.byToken(member.token);
        const may = user && document && !document.deleted && atLeast(user, "proposer")
          && new View(this.wiki, user, await this.principals.hidden(user)).sees(document.path);
        if (may) continue;
        member.socket.send(JSON.stringify({ type: "ended", reason: "access" }));
        member.socket.close(CLOSED.refused);
      }
    }
  }

  /** How many people write each document now, for the tests and for the upkeep. */
  sessions(): { document: number; people: number }[] {
    return [...this.rooms.values()].map((room) => ({ document: room.id, people: room.members.size }));
  }

  /** End every session, when the server stops. */
  close(): void {
    if (this.timer) clearInterval(this.timer);
    this.detach();
    for (const room of [...this.rooms.values()]) {
      for (const member of room.members) member.socket.terminate();
      room.members.clear();
      if (room.ending) clearTimeout(room.ending);
      this.end(room);
    }
    this.sockets.close();
  }
}
