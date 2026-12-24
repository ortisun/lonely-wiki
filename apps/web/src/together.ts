// The browser's side of a session in which several people write one text. It keeps a copy of
// the text as a Yjs document, sends what is written here and takes what the others write, and
// says in words what happens around the text: who is here, which version it goes on from.
// The module is loaded when an editor opens, so the first screen does not carry Yjs.
import * as decoding from "lib0/decoding";
import * as encoding from "lib0/encoding";
import { Awareness, applyAwarenessUpdate, encodeAwarenessUpdate, removeAwarenessStates } from "y-protocols/awareness";
import { readSyncMessage, writeSyncStep1, writeUpdate } from "y-protocols/sync";
import * as Y from "yjs";

import { COLORS, type News, type Person, type Shared, type Stage } from "./together-state.ts";

const SYNC = 0;
const AWARENESS = 1;
/** How long the first connection may take before the person writes alone. */
const PATIENCE = 4000;
/** The codes with which the wiki closes a connection for good. */
const FINAL = new Set([4403, 4409, 4429]);

/** Make a text say `to` where it says `from`, changing only what differs between the two. */
export function rewrite(text: Y.Text, from: string, to: string): void {
  let start = 0;
  while (start < from.length && start < to.length && from[start] === to[start]) start += 1;
  let [endFrom, endTo] = [from.length, to.length];
  while (endFrom > start && endTo > start && from[endFrom - 1] === to[endTo - 1]) { endFrom -= 1; endTo -= 1; }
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

/** What the editor binds to: the text, the cursors of everyone, and an undo of one's own words only. */
export interface Binding { text: Y.Text; awareness: Awareness; undo: Y.UndoManager }

export class Session {
  readonly doc = new Y.Doc();
  readonly text = this.doc.getText("text");
  readonly awareness = new Awareness(this.doc);
  readonly binding: Binding = { text: this.text, awareness: this.awareness, undo: new Y.UndoManager(this.text) };
  private socket: WebSocket | null = null;
  private stage: Stage = "opening";
  private seed: number | null = null;
  private base: number | null = null;
  private people: Person[] = [];
  private me: Person | null = null;
  private news: News | null = null;
  private why = "";
  private synced = false;
  private tries = 0;
  private gone = false;
  private waiting: ReturnType<typeof setTimeout> | undefined;
  private readonly patience: ReturnType<typeof setTimeout>;
  private readonly path: string;
  private readonly report: (now: Omit<Shared, "session">) => void;

  constructor(path: string, report: (now: Omit<Shared, "session">) => void) {
    this.path = path;
    this.report = report;
    this.doc.on("update", (update: Uint8Array, origin: unknown) => {
      if (origin !== this) this.send(frame(SYNC, (encoder) => writeUpdate(encoder, update)));
    });
    this.awareness.on("update", ({ added, updated, removed }: { added: number[]; updated: number[]; removed: number[] }, origin: unknown) => {
      if (origin !== this) this.send(frame(AWARENESS, (encoder) => encoding.writeVarUint8Array(encoder, encodeAwarenessUpdate(this.awareness, [...added, ...updated, ...removed]))));
    });
    // A wiki that does not answer leaves the person writing alone, as before sessions existed.
    this.patience = setTimeout(() => { if (!this.synced) this.finish("alone", "slow"); }, PATIENCE);
    // Closing the tab is leaving on purpose. The browser keeps a draft of a text written alone.
    addEventListener("pagehide", this.bye);
    this.connect();
  }

  private readonly bye = (): void => {
    if (this.socket?.readyState === WebSocket.OPEN) this.socket.send(JSON.stringify({ type: "bye" }));
  };

  private send(bytes: Uint8Array): void {
    if (this.socket?.readyState === WebSocket.OPEN) this.socket.send(bytes as Uint8Array<ArrayBuffer>);
  }

  private tell(): void {
    if (this.gone) return;
    this.report({ stage: this.stage, seed: this.seed, base: this.base, people: this.people, me: this.me, news: this.news, why: this.why });
  }

  private connect(): void {
    const address = new URL("/api/together", location.href);
    address.protocol = location.protocol === "https:" ? "wss:" : "ws:";
    address.searchParams.set("path", this.path);
    // Coming back, the text here started from a revision, and joins only a session that started from it too.
    if (this.seed !== null) address.searchParams.set("seed", String(this.seed));
    const socket = new WebSocket(address);
    socket.binaryType = "arraybuffer";
    this.socket = socket;
    socket.onopen = () => {
      this.send(frame(SYNC, (encoder) => writeSyncStep1(encoder, this.doc)));
      if (this.awareness.getLocalState()) this.send(frame(AWARENESS, (encoder) => encoding.writeVarUint8Array(encoder, encodeAwarenessUpdate(this.awareness, [this.doc.clientID]))));
    };
    socket.onmessage = (event: MessageEvent<ArrayBuffer | string>) => {
      if (typeof event.data === "string") this.said(JSON.parse(event.data) as Record<string, unknown>);
      else this.take(new Uint8Array(event.data));
    };
    socket.onclose = (event) => {
      if (this.socket !== socket || this.gone) return;
      this.socket = null;
      removeAwarenessStates(this.awareness, [...this.awareness.getStates().keys()].filter((client) => client !== this.doc.clientID), this);
      this.people = [];
      if (this.stage === "ended" || this.stage === "alone") return;
      // Never opened: the wiki has no sessions, or something between it and the browser carries no such connection.
      if (!this.synced) return this.finish("alone", event.code === 4429 ? "full" : "closed");
      if (FINAL.has(event.code)) return this.finish("ended", this.why || "closed");
      this.stage = "away";
      this.tell();
      this.tries += 1;
      this.waiting = setTimeout(() => this.connect(), Math.min(15_000, 500 * 2 ** this.tries));
    };
  }

  private finish(stage: "alone" | "ended", why: string): void {
    clearTimeout(this.patience);
    this.stage = stage;
    this.why = why;
    this.people = [];
    this.tell();
    this.socket?.close();
  }

  private said(message: Record<string, unknown>): void {
    const by = String(message.by ?? "");
    if (message.type === "hello") {
      this.seed = message.seed as number;
      this.base = message.base as number;
      this.me = { name: message.name as string, color: message.color as number };
      const color = COLORS[this.me.color % COLORS.length] as string;
      this.awareness.setLocalStateField("user", { name: this.me.name, color, colorLight: `${color}33` });
    } else if (message.type === "people") this.people = message.people as Person[];
    else if (message.type === "base") {
      this.base = message.revision as number;
      this.news = { what: "published", by, at: Date.now() };
    } else if (message.type === "proposed") this.news = { what: "proposed", by, at: Date.now() };
    else if (message.type === "outside") this.news = { what: "outside", by, at: Date.now() };
    else if (message.type === "ended") this.why = message.reason === "access" ? "access" : "left";
    else if (message.type === "full") this.why = "full";
    this.tell();
  }

  private take(bytes: Uint8Array): void {
    const decoder = decoding.createDecoder(bytes);
    const kind = decoding.readVarUint(decoder);
    if (kind === SYNC) {
      const answer = encoding.createEncoder();
      encoding.writeVarUint(answer, SYNC);
      // The second step of the greeting brings what this browser lacks: the text is whole after it.
      const step = readSyncMessage(decoder, answer, this.doc, this);
      if (encoding.length(answer) > 1) this.send(encoding.toUint8Array(answer));
      if (step === 1 && this.stage !== "together") {
        clearTimeout(this.patience);
        this.synced = true;
        this.tries = 0;
        this.stage = "together";
        this.tell();
      }
    } else if (kind === AWARENESS) applyAwarenessUpdate(this.awareness, decoding.readVarUint8Array(decoder), this);
  }

  /** The words of the text that this browser has, for the wiki to wait for them before it saves. */
  vector(): string {
    let text = "";
    for (const byte of Y.encodeStateVector(this.doc)) text += String.fromCharCode(byte);
    return btoa(text);
  }

  /** Write a draft over the text, as the words of this person. */
  put(content: string): void {
    rewrite(this.text, this.text.toString(), content);
  }

  /** Leave on purpose. A session that its last person leaves this way ends at once, with its text. */
  leave(): void {
    this.gone = true;
    clearTimeout(this.patience);
    clearTimeout(this.waiting);
    removeEventListener("pagehide", this.bye);
    this.bye();
    this.socket?.close();
    this.awareness.destroy();
    this.doc.destroy();
  }
}

export const join = (path: string, report: (now: Omit<Shared, "session">) => void): Session => new Session(path, report);
