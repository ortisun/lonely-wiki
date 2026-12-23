// Addresses that the wiki tells when something happens: a change published, a proposal that
// waits or was refused, a comment. Another program, such as a chat or a build, listens there.
// The owner names them. A message carries no content of a document and nothing of a closed
// folder, and is signed so that the other side knows it came from this wiki.
import { createHmac, randomBytes, randomUUID } from "node:crypto";
import { fold } from "@lonely-wiki/core";

import type { Db } from "./db.ts";
import { WikiError } from "./errors.ts";
import { covers } from "./principals.ts";

export const EVENTS = ["published", "proposed", "rejected", "comment"] as const;
export type Event = (typeof EVENTS)[number];

export interface Webhook {
  id: number;
  url: string;
  events: Event[];
  created_at: string;
  /** When the wiki last called it, what it answered, and why it failed, if it did. */
  last_at: string | null;
  last_status: number | null;
  last_error: string | null;
}

interface Target {
  id: number;
  url: string;
  secret: string;
}

const MOST = 20;
const FIELDS = "id, url, events, created_at, last_at, last_status, last_error";

export class Webhooks {
  private readonly db: Db;
  private readonly address: string;
  private readonly send: typeof fetch;
  private readonly waits: readonly number[];

  /** `waits` is how long before each new try, in milliseconds, when the other side fails. */
  constructor(db: Db, options: { address: string; send?: typeof fetch; waits?: readonly number[] }) {
    this.db = db;
    this.address = options.address;
    this.send = options.send ?? fetch;
    this.waits = options.waits ?? [5_000, 60_000];
  }

  list(): Promise<Webhook[]> {
    return this.db.query<Webhook>(`select ${FIELDS} from webhooks order by id`);
  }

  /** The secret is shown here and never again: the other side keeps it to check each message. */
  async create(input: { url: string; events: readonly string[] }): Promise<{ id: number; secret: string }> {
    const url = addressOf(input.url);
    const events = EVENTS.filter((event) => input.events.includes(event));
    if (!events.length) throw new WikiError(400, `Choose at least one event: ${EVENTS.join(", ")}.`);
    const [{ count } = { count: 0 }] = await this.db.query<{ count: number }>("select count(*)::int as count from webhooks");
    if (count >= MOST) throw new WikiError(409, `The wiki tells at most ${MOST} addresses. Remove one first.`);
    const secret = `lwh_${randomBytes(24).toString("base64url")}`;
    const [row] = await this.db.query<{ id: number }>("insert into webhooks (url, secret, events) values ($1, $2, $3) returning id", [url, secret, events]);
    return { id: row?.id as number, secret };
  }

  async remove(id: number): Promise<void> {
    await this.db.query("delete from webhooks where id = $1", [id]);
  }

  /** Call one address now, once, so that the owner sees whether it answers. */
  async test(id: number): Promise<{ status: number | null; error: string | null }> {
    const [target] = await this.db.query<Target>("select id, url, secret from webhooks where id = $1", [id]);
    if (!target) throw new WikiError(404, `There is no webhook ${id}.`);
    return this.deliver(target, "ping", {}, []);
  }

  /** Tell the addresses that asked for it about a change. It ends when every try ended. */
  async changed(id: number, what: "published" | "proposed" | "rejected"): Promise<void> {
    const targets = await this.targets(what);
    if (!targets.length) return;
    const [change] = await this.db.query<{ message: string; note: string | null; author: string; decided_by: string | null }>(
      `select c.message, c.note, p.name as author, d.name as decided_by from changes c join principals p on p.id = c.author_id
       left join principals d on d.id = c.decided_by where c.id = $1`, [id],
    );
    if (!change) return;
    const touched = what === "published"
      ? await this.db.query<{ path: string; title: string | null; action: string }>("select r.path, r.title, r.action from revisions r where r.change_id = $1 order by r.id", [id])
      : await this.db.query<{ path: string; title: string | null; action: string }>("select coalesce(e.new_path, e.path) as path, null as title, e.action from edits e where e.change_id = $1 order by e.id", [id]);
    const open = await this.open(touched);
    if (!open.length) return;
    // The message of a change that also touches a closed folder may speak of it.
    const whole = open.length === touched.length;
    await this.tell(targets, what, {
      change: {
        id, message: whole ? change.message : null, author: change.author, url: `${this.address}/changes/${id}`,
        ...(change.decided_by && change.decided_by !== change.author ? { decided_by: change.decided_by } : {}),
        ...(what === "rejected" && whole && change.note ? { note: change.note } : {}),
      },
      documents: open.map(({ path, title, action }) => ({ path, ...(title ? { title } : {}), action, url: this.urlOf(path) })),
    });
  }

  /** Tell the addresses that asked for it about a comment. */
  async commented(id: number): Promise<void> {
    const targets = await this.targets("comment");
    if (!targets.length) return;
    const [comment] = await this.db.query<{ text: string; author: string; path: string; title: string }>(
      `select k.text, p.name as author, d.path, d.title from comments k join principals p on p.id = k.author_id
       join documents d on d.id = k.document_id where k.id = $1`, [id],
    );
    if (!comment || !(await this.open([comment])).length) return;
    await this.tell(targets, "comment", {
      comment: { id, author: comment.author, text: comment.text },
      documents: [{ path: comment.path, title: comment.title, url: this.urlOf(comment.path) }],
    });
  }

  // Inside

  private targets(event: Event): Promise<Target[]> {
    return this.db.query<Target>("select id, url, secret from webhooks where $1 = any(events) order by id", [event]);
  }

  /** The documents that are in no closed folder. An address outside is nobody's reader. */
  private async open<T extends { path: string }>(documents: readonly T[]): Promise<T[]> {
    const closed = await this.db.query<{ key: string }>(
      "select coalesce(d.path_key, f.folder_key) as key from closed_folders f left join documents d on d.id = f.document_id where f.mode = 'read'");
    return documents.filter(({ path }) => !closed.some(({ key }) => covers(key, fold(path))));
  }

  private urlOf(path: string): string {
    return `${this.address}/w/${path.split("/").map(encodeURIComponent).join("/")}`;
  }

  private async tell(targets: readonly Target[], event: Event, about: Record<string, unknown>): Promise<void> {
    await Promise.all(targets.map((target) => this.deliver(target, event, about, this.waits)));
  }

  private async deliver(target: Target, event: Event | "ping", about: Record<string, unknown>, waits: readonly number[]): Promise<{ status: number | null; error: string | null }> {
    const body = JSON.stringify({ event, at: new Date().toISOString(), wiki: this.address, ...about });
    const headers = {
      "content-type": "application/json",
      "user-agent": "lonely-wiki",
      "x-lonely-wiki-event": event,
      // The same in every try, so that the other side does twice nothing.
      "x-lonely-wiki-delivery": randomUUID(),
      "x-lonely-wiki-signature": `sha256=${createHmac("sha256", target.secret).update(body).digest("hex")}`,
    };
    let result: { status: number | null; error: string | null } = { status: null, error: null };
    for (let attempt = 0; ; attempt++) {
      try {
        // An answer that sends the wiki elsewhere is not followed: the owner named this address.
        const answer = await this.send(target.url, { method: "POST", headers, body, redirect: "manual", signal: AbortSignal.timeout(10_000) });
        await answer.body?.cancel();
        result = { status: answer.status, error: answer.ok ? null : `The address answered ${answer.status}.` };
      } catch (error) {
        result = { status: null, error: (error instanceof Error ? error.message : String(error)).slice(0, 300) };
      }
      const wait = waits[attempt];
      if (!result.error || wait === undefined) break;
      await new Promise<void>((resolve) => { setTimeout(resolve, wait).unref(); });
    }
    await this.db.query("update webhooks set last_at = now(), last_status = $2, last_error = $3 where id = $1", [target.id, result.status, result.error]);
    return result;
  }
}

/** An address of the web, without a password in it: the list shows it to every owner. */
function addressOf(input: string): string {
  const refused = new WikiError(400, "Give an address that starts with `https://` or `http://`, of at most 1000 letters, without a name and a password in it.");
  let url: URL;
  try {
    url = new URL(input.trim());
  } catch {
    throw refused;
  }
  if (!["https:", "http:"].includes(url.protocol) || url.username || url.password || url.href.length > 1000) throw refused;
  return url.href;
}
