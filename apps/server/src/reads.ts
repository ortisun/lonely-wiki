// How many times each document was opened, day by day. The wiki keeps a number for a document
// and a day, and never who opened it: nobody can ask the wiki what a colleague read.
import type { Db } from "./db.ts";
import { VISITOR } from "./principals.ts";
import type { View } from "./view.ts";

/** A person who opens a document again within this time is not counted again. */
const AGAIN = 30 * 60_000;
/** The days that the counts are kept. */
const KEPT = 400;
const RECENT = 30;
const QUIET = 90;

const dayOf = (date: Date, back = 0): string => new Date(date.getTime() - back * 86_400_000).toISOString().slice(0, 10);

export interface Reading {
  /** The day of the first count that the wiki holds, or nothing when it counted nothing yet. */
  since: string | null;
  /** The documents opened most in the last thirty days. */
  most: { path: string; title: string; views: number }[];
  /** What nobody opened in ninety days. Nothing until the wiki counted for ninety days. */
  unopened: { path: string; title: string }[] | null;
}

export class Reads {
  private readonly db: Db;
  private readonly now: () => Date;
  /** When each person opened each document last, in memory only: it is never written. */
  private readonly last = new Map<string, number>();
  private pruned = "";

  constructor(db: Db, now: () => Date = () => new Date()) {
    this.db = db;
    this.now = now;
  }

  /**
   * Count that the reader of a view opened a document. A person counts once in half an hour,
   * every visitor counts, and an agent never does.
   *
   * # Errors
   *
   * 404 when the reader does not read the document.
   */
  async opened(view: View, path: string): Promise<void> {
    const document = await view.read(path);
    if (document.deleted || view.user.kind !== "person") return;
    const at = this.now();
    if (view.user.id !== VISITOR.id) {
      const key = `${view.user.id}:${document.id}`;
      if (at.getTime() - (this.last.get(key) ?? -Infinity) < AGAIN) return;
      this.last.set(key, at.getTime());
    }
    const day = dayOf(at);
    await this.db.query(
      "insert into reads (document_id, day, views) values ($1, $2, 1) on conflict (document_id, day) do update set views = reads.views + 1", [document.id, day],
    );
    if (day === this.pruned) return;
    // Once a day: forget the counts that are too old, and the people of yesterday.
    this.pruned = day;
    await this.db.query("delete from reads where day < $1", [dayOf(at, KEPT)]);
    for (const [key, time] of this.last) if (at.getTime() - time >= AGAIN) this.last.delete(key);
  }

  /** How many times a document was opened in the last thirty days. */
  async of(document: number): Promise<number> {
    const [row] = await this.db.query<{ views: number }>(
      "select coalesce(sum(views), 0)::int as views from reads where document_id = $1 and day > $2", [document, dayOf(this.now(), RECENT)],
    );
    return row?.views ?? 0;
  }

  /** What the upkeep says about reading, of the documents that the reader of a view reads. */
  async summary(view: View): Promise<Reading> {
    const at = this.now();
    const [first] = await this.db.query<{ since: string | null }>("select min(day)::text as since from reads");
    const most = await this.db.query<{ path: string; title: string; views: number }>(
      `select d.path, d.title, sum(r.views)::int as views from reads r join documents d on d.id = r.document_id
       where r.day > $1 and not d.deleted group by d.id order by 3 desc, d.path_key limit 60`, [dayOf(at, RECENT)],
    );
    const since = first?.since ?? null;
    const counted = since !== null && since <= dayOf(at, QUIET);
    const unopened = counted ? await this.db.query<{ path: string; title: string }>(
      `select d.path, d.title from documents d join revisions v on v.id = d.current_revision_id
       where not d.deleted and d.kind not in ('image', 'file') and v.created_at < $2::date and not starts_with(d.path_key, 'templates/')
       and not exists (select 1 from reads r where r.document_id = d.id and r.day > $1) order by d.path_key limit 200`, [dayOf(at, QUIET), dayOf(at, QUIET)],
    ) : null;
    return {
      since, most: most.filter(({ path }) => view.sees(path)).slice(0, 10),
      unopened: unopened?.filter(({ path }) => view.sees(path)).slice(0, 50) ?? null,
    };
  }
}
