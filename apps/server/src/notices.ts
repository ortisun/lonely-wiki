// Who follows what, and what each person is told. A person follows a document, a folder or the
// whole wiki, and is told when someone else changes it or comments on it. The author of a
// proposal is told what was decided. Nobody is told about a folder they do not read, and an
// agent is never told: it reads the wiki when it is asked to.
import { fold } from "@lonely-wiki/core";

import type { Db } from "./db.ts";
import { WikiError } from "./errors.ts";
import { mentioned } from "./mentions.ts";
import { type Principal, covers } from "./principals.ts";

export type NoticeKind = "change" | "review" | "approved" | "rejected" | "comment" | "reply" | "mention";

export interface Notice {
  id: number;
  kind: NoticeKind;
  created_at: string;
  read: boolean;
  /** The document, or the first of several. A refused proposal of a new document has none. */
  path: string | null;
  title: string | null;
  /** How many other documents of the same change the person follows. */
  more: number;
  change_id: number | null;
  /** The message of the change, and what the reviewer said when deciding it. */
  message: string | null;
  note: string | null;
  comment_id: number | null;
  /** The start of the comment, for a notice about one. */
  text: string | null;
  /** Who did it: the author of the change or of the comment, or who decided the proposal. */
  by: string;
}

export interface Followed {
  documents: { id: number; path: string; title: string }[];
  /** Each folder ends with `/`. The whole wiki is the empty folder. */
  folders: string[];
}

interface Touched {
  id: number | null;
  path: string;
}

/** A folder as the wiki keeps it: `concepts/`, and the empty text for the whole wiki. */
function folderOf(input: string): string {
  const clean = input.trim().replace(/^\/+|\/+$/g, "");
  if (clean.length > 400 || /[\\\0]/.test(clean)) throw new WikiError(400, `\`${input}\` is not a folder of the wiki.`);
  return clean ? `${clean}/` : "";
}

const ROWS = `select n.id, n.kind, n.created_at, n.read_at is not null as read, n.more, n.change_id, n.comment_id,
    d.path, d.title, c.message, c.note, left(k.text, 300) as text,
    case when n.kind in ('approved', 'rejected') then decider.name when n.kind in ('comment', 'reply', 'mention') then commenter.name else author.name end as by
  from notices n
  left join documents d on d.id = n.document_id
  left join changes c on c.id = n.change_id
  left join principals author on author.id = c.author_id
  left join principals decider on decider.id = c.decided_by
  left join comments k on k.id = n.comment_id
  left join principals commenter on commenter.id = k.author_id`;

export class Notices {
  private readonly db: Db;

  constructor(db: Db) {
    this.db = db;
  }

  // Following

  async follow(user: Principal, what: { document?: number | undefined; folder?: string | undefined }): Promise<void> {
    if (user.kind !== "person" || user.id === 0) throw new WikiError(403, "Only a person who signed in follows a document.");
    if (what.document !== undefined) {
      await this.db.query("insert into follows (principal_id, document_id) select $1, id from documents where id = $2 on conflict do nothing", [user.id, what.document]);
    } else {
      const folder = folderOf(what.folder ?? "");
      await this.db.query("insert into follows (principal_id, folder, folder_key) values ($1, $2, $3) on conflict do nothing", [user.id, folder, fold(folder)]);
    }
  }

  async unfollow(user: Principal, what: { document?: number | undefined; folder?: string | undefined }): Promise<void> {
    if (what.document !== undefined) await this.db.query("delete from follows where principal_id = $1 and document_id = $2", [user.id, what.document]);
    else await this.db.query("delete from follows where principal_id = $1 and folder_key = $2", [user.id, fold(folderOf(what.folder ?? ""))]);
  }

  /** How a person follows a document: by itself, and by the nearest folder that holds it. */
  async follows(user: Principal, document: { id: number; path: string }): Promise<{ document: boolean; folder: string | null }> {
    const rows = await this.db.query<{ document_id: number | null; folder: string | null; folder_key: string | null }>(
      "select document_id, folder, folder_key from follows where principal_id = $1 and (document_id = $2 or folder_key is not null)", [user.id, document.id],
    );
    const key = fold(document.path);
    const folders = rows.filter((row) => row.folder_key !== null && key.startsWith(row.folder_key)).sort((a, b) => (b.folder_key ?? "").length - (a.folder_key ?? "").length);
    return { document: rows.some((row) => row.document_id === document.id), folder: folders[0]?.folder ?? null };
  }

  /** Everything a person follows, without what they do not read now. */
  async followed(user: Principal, hidden: readonly string[]): Promise<Followed> {
    const sees = (path: string): boolean => !hidden.some((rule) => covers(rule, fold(path)));
    const documents = await this.db.query<{ id: number; path: string; title: string }>(
      "select d.id, d.path, d.title from follows f join documents d on d.id = f.document_id where f.principal_id = $1 and not d.deleted order by d.path_key", [user.id],
    );
    const folders = await this.db.query<{ folder: string }>("select folder from follows where principal_id = $1 and folder_key is not null order by folder_key", [user.id]);
    return { documents: documents.filter(({ path }) => sees(path)), folders: folders.map(({ folder }) => folder).filter((folder) => !folder || sees(folder)) };
  }

  // What happened

  /** Tell whoever follows the documents of a change, and its author when someone else decided it. */
  async changed(id: number, what: "published" | "proposed" | "rejected"): Promise<void> {
    const [change] = await this.db.query<{ author_id: number; decided_by: number | null; author_is_person: boolean }>(
      "select c.author_id, c.decided_by, p.kind = 'person' and p.revoked_at is null as author_is_person from changes c join principals p on p.id = c.author_id where c.id = $1", [id],
    );
    if (!change) return;
    const decidedByOther = change.decided_by !== null && change.decided_by !== change.author_id;
    if (what === "rejected") {
      if (decidedByOther && change.author_is_person) await this.give([{ principal: change.author_id, kind: "rejected", document: null, more: 0 }], { change: id });
      return;
    }
    const touched: Touched[] = what === "published"
      ? await this.db.query("select distinct on (d.id) d.id, d.path from revisions r join documents d on d.id = r.document_id where r.change_id = $1 order by d.id", [id])
      : await this.proposed(id);
    const first = touched[0];
    const given: Given[] = [];
    if (what === "published") {
      // Who creates a document follows it. An import of many documents is not a wish to follow each one.
      const created = await this.db.query<{ document_id: number }>(
        `select r.document_id from revisions r where r.change_id = $1 and r.action = 'write'
         and not exists (select 1 from revisions o where o.document_id = r.document_id and o.id < r.id)`, [id],
      );
      if (change.author_is_person && created.length <= 20) {
        await this.db.query(
          "insert into follows (principal_id, document_id) select $1, unnest($2::int[]) on conflict do nothing", [change.author_id, created.map((one) => one.document_id)],
        );
      }
      if (decidedByOther && change.author_is_person) given.push({ principal: change.author_id, kind: "approved", document: first?.id ?? null, more: touched.length - 1 });
    }
    const except = [change.author_id, ...(change.decided_by === null ? [] : [change.decided_by])];
    for (const [principal, { document, count }] of await this.followers(touched, except, what === "proposed")) {
      given.push({ principal, kind: what === "published" ? "change" : "review", document, more: count - 1 });
    }
    await this.give(given, { change: id });
  }

  /** Tell whoever follows the document of a comment, and the person it answers. */
  async commented(id: number): Promise<void> {
    const [comment] = await this.db.query<{ author_id: number; document_id: number; path: string; text: string; answers: number | null }>(
      `select k.author_id, k.document_id, d.path, k.text,
        (select p.id from comments first join principals p on p.id = first.author_id
         where first.id = k.parent_id and p.kind = 'person' and p.revoked_at is null) as answers
       from comments k join documents d on d.id = k.document_id where k.id = $1`, [id],
    );
    if (!comment) return;
    const given = new Map<number, Given>();
    for (const [principal] of await this.followers([{ id: comment.document_id, path: comment.path }], [comment.author_id], false)) {
      given.set(principal, { principal, kind: "comment", document: comment.document_id, more: 0 });
    }
    if (comment.answers !== null && comment.answers !== comment.author_id && (await this.reads(comment.answers, comment.path))) {
      given.set(comment.answers, { principal: comment.answers, kind: "reply", document: comment.document_id, more: 0 });
    }
    // A person named in the comment is told, following the document or not, and told once.
    const people = await this.db.query<{ id: number; name: string }>("select id, name from principals where kind = 'person' and revoked_at is null");
    for (const { id: principal } of mentioned(comment.text, people)) {
      if (principal !== comment.author_id && (await this.reads(principal, comment.path))) {
        given.set(principal, { principal, kind: "mention", document: comment.document_id, more: 0 });
      }
    }
    await this.give([...given.values()], { comment: id });
  }

  // What a person was told

  async of(user: Principal, hidden: readonly string[], only: "all" | "to mail" = "all"): Promise<Notice[]> {
    const rows = await this.db.query<Notice>(
      `${ROWS} where n.principal_id = $1 ${only === "to mail" ? "and n.read_at is null and n.mailed_at is null" : ""} order by n.id desc limit 100`, [user.id],
    );
    return rows.filter(({ path }) => path === null || !hidden.some((rule) => covers(rule, fold(path))));
  }

  async unread(user: Principal, hidden: readonly string[]): Promise<number> {
    return (await this.of(user, hidden)).filter((one) => !one.read).length;
  }

  /** Mark as read some notices of a person, or all of them. */
  async read(user: Principal, ids?: readonly number[]): Promise<void> {
    await this.db.query(
      "update notices set read_at = now() where principal_id = $1 and read_at is null and ($2::int[] is null or id = any($2))", [user.id, ids ?? null],
    );
  }

  // Inside

  private async give(given: readonly Given[], about: { change?: number; comment?: number }): Promise<void> {
    for (const { principal, kind, document, more } of given) {
      await this.db.query(
        "insert into notices (principal_id, kind, document_id, more, change_id, comment_id) values ($1, $2, $3, $4, $5, $6)",
        [principal, kind, document, Math.max(0, more), about.change ?? null, about.comment ?? null],
      );
    }
  }

  /**
   * The people who follow some of these documents and read them, with the first one and how many.
   * `reviewers` keeps only who decides a proposal.
   */
  private async followers(touched: readonly Touched[], except: readonly number[], reviewers: boolean): Promise<Map<number, { document: number | null; count: number }>> {
    const rows = await this.db.query<{ principal_id: number; role: string; document_id: number | null; folder_key: string | null }>(
      `select f.principal_id, p.role, f.document_id, f.folder_key from follows f join principals p on p.id = f.principal_id
       where p.kind = 'person' and p.revoked_at is null and p.id <> all($1::int[]) ${reviewers ? "and p.role in ('owner', 'editor')" : ""}`, [except],
    );
    const closed = await this.closed();
    const found = new Map<number, { document: number | null; count: number }>();
    const people = new Map<number, typeof rows>();
    for (const row of rows) people.set(row.principal_id, [...(people.get(row.principal_id) ?? []), row]);
    for (const [principal, follows] of people) {
      const role = follows[0]?.role ?? "";
      const matched = touched.filter(({ id, path }) => {
        const key = fold(path);
        const followed = follows.some((one) => (one.document_id !== null ? one.document_id === id : key.startsWith(one.folder_key ?? "")));
        return followed && sees(closed, principal, role, key);
      });
      if (matched.length) found.set(principal, { document: matched[0]?.id ?? null, count: matched.length });
    }
    return found;
  }

  /** The documents that a proposal would change. One that it would create is not a document yet. */
  private async proposed(id: number): Promise<Touched[]> {
    const edits = await this.db.query<{ path: string; new_path: string | null }>("select path, new_path from edits where change_id = $1 order by id", [id]);
    const live = await this.db.query<{ id: number; path_key: string }>("select id, path_key from documents where not deleted and path_key = any($1)", [edits.map(({ path }) => fold(path))]);
    return edits.map(({ path, new_path }) => ({ id: live.find((one) => one.path_key === fold(path))?.id ?? null, path: new_path ?? path }));
  }

  private async reads(principal: number, path: string): Promise<boolean> {
    const [row] = await this.db.query<{ role: string }>("select role from principals where id = $1", [principal]);
    return sees(await this.closed(), principal, row?.role ?? "", fold(path));
  }

  private closed(): Promise<Closed[]> {
    // What is closed, each with whom it names, by themselves or by a group. A page is where it is now.
    return this.db.query<Closed>(
      `select coalesce(d.path_key, f.folder_key) as folder_key, array(select r.principal_id from folder_readers r where r.folder_id = f.id
         union select m.principal_id from folder_groups g join group_members m on m.group_id = g.group_id where g.folder_id = f.id) as readers
       from closed_folders f left join documents d on d.id = f.document_id where f.mode = 'read'`,
    );
  }
}

interface Given {
  principal: number;
  kind: NoticeKind;
  document: number | null;
  more: number;
}

interface Closed {
  folder_key: string;
  readers: number[];
}

function sees(closed: readonly Closed[], principal: number, role: string, key: string): boolean {
  return role === "owner" || !closed.some((folder) => covers(folder.folder_key, key) && !folder.readers.includes(principal));
}
