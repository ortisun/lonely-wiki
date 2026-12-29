// Room sources are Yjs snapshots. Never send a replacement string on reconnect.
import { diagramBlocks } from "@wiki-pp/core/blocks";
import * as Y from "yjs";
import { Awareness, removeAwarenessStates } from "y-protocols/awareness";
import * as encoding from "lib0/encoding";
import { applyAwarenessUpdate } from "y-protocols/awareness";
import type { Binding } from "./together.ts";

export function encode(bytes: Uint8Array): string {
  let value = "";
  for (let i = 0; i < bytes.length; i += 8192) value += String.fromCharCode(...bytes.subarray(i, i + 8192));
  return btoa(value);
}
export const decode = (value: string): Uint8Array => Uint8Array.from(atob(value), c => c.charCodeAt(0));

export interface Target { id: string; from: number; to: number; block: number }
export function targetsIn(content: string, story: boolean): Target[] {
  const blocks = story ? [{ content, start: 0 }] : diagramBlocks(content).filter(b => b.kind === "lonely-chart");
  return blocks.flatMap((b, block) => {
    const offset = story ? 0 : content.indexOf("\n", b.start) + 1;
    const scenes: Target[] = [];
    let indent: number | undefined;
    let lineAt = offset;
    for (const line of b.content.split("\n")) {
      const header = /^( *)scenes:\s*(?:#.*)?$/.exec(line);
      if (header) indent = header[1]!.length;
      else if (indent !== undefined && /\S/.test(line) && line.search(/\S/) <= indent) indent = undefined;
      const xml = /<scene\s+[^>]*?\bid=["']([\w.-]+)["']/.exec(line);
      const yaml = indent === undefined ? null : /^( *)-\s+id:\s*["']?([\w.-]+)/.exec(line);
      const id = xml?.[1] ?? (yaml?.[1]?.length === (indent ?? 0) + 2 ? yaml?.[2] : undefined);
      if (id) scenes.push({ id, from: lineAt, to: lineAt + line.length, block });
      lineAt += line.length + 1;
    }
    return scenes;
  });
}

export function locate(target: string, content: string, story: boolean): Target | null {
  if (target.startsWith("quote:")) {
    const id = target.slice(6);
    const from = content.indexOf(id);
    return id && from >= 0 && from === content.lastIndexOf(id) ? { id, from, to: from + id.length, block: -1 } : null;
  }
  const found = targetsIn(content, story).filter(s => "scene:" + s.id === target);
  return found.length === 1 ? found[0]! : null;
}

const colors = ["#1169ca", "#b04417", "#7242ce", "#087a62", "#ac2d67", "#52620b", "#ad3453", "#006f8e", "#9b4b00", "#7040cf", "#077573", "#4756b9", "#b32445"];
export function colorOf(name: string) {
  let hash = 0;
  for (const c of name) hash = (hash * 31 + c.charCodeAt(0)) >>> 0;
  return colors[hash % colors.length]!;
}

export interface StageBox {
  a: number; d: number; e: number; f: number;
  left: number; top: number; right: number; bottom: number; scene: string;
}
export function stagePosition(box: StageBox, point: {x: number; y: number; scene: string}) {
  const x = box.a * point.x + box.e;
  const y = box.d * point.y + box.f;
  return box.scene === point.scene && x >= box.left && x <= box.right && y >= box.top && y <= box.bottom ? {x, y} : null;
}

export interface Presence { tab: string; typing: boolean; name: string; client: number; cursor: unknown; scene: string; version: number }
export class LiveDraft {
  readonly doc = new Y.Doc();
  readonly text = this.doc.getText("text");
  readonly awareness = new Awareness(this.doc);
  readonly binding: Binding = { text: this.text, awareness: this.awareness, undo: new Y.UndoManager(this.text) };
  pending: Uint8Array[] = [];
  version = 0;
  private clock = 0;

  constructor(name: string, pending: () => void) {
    const color = colorOf(name);
    this.awareness.setLocalStateField("user", { name, color, colorLight: color + "33" });
    this.doc.on("update", (bytes: Uint8Array, origin: unknown) => {
      if (origin === this) return;
      this.pending.push(bytes);
      pending();
    });
  }

  receive(version: number, draft: string | undefined, online: Presence[]) {
    if (draft) Y.applyUpdate(this.doc, decode(draft), this);
    this.version = version;
    const others = online.filter(p => p.client !== this.doc.clientID && p.cursor);
    const gone = [...this.awareness.getStates().keys()].filter(id => id !== this.doc.clientID && !others.some(p => p.client === id));
    if (gone.length) removeAwarenessStates(this.awareness, gone, this);
    if (!others.length) return;
    const e = encoding.createEncoder();
    encoding.writeVarUint(e, others.length);
    for (const p of others) {
      encoding.writeVarUint(e, p.client);
      encoding.writeVarUint(e, ++this.clock);
      const color = colorOf(p.name);
      encoding.writeVarString(e, JSON.stringify({ user: { name: p.name, color, colorLight: color + "33" }, cursor: p.cursor }));
    }
    applyAwarenessUpdate(this.awareness, encoding.toUint8Array(e), this);
  }
  destroy() {
    this.awareness.destroy();
    this.doc.destroy();
  }
}
