// What people and agents say about a document, beside it and outside its history. A comment
// opens a conversation, replies join it, and it stays open until someone resolves it.
import type { Passage } from "@lonely-wiki/core";

import type { Db } from "./db.ts";
import { WikiError } from "./errors.ts";
import { pageText, passageIn } from "./highlights.ts";
import { type Principal, atLeast } from "./principals.ts";
import type { View } from "./view.ts";

export interface Comment {
  id: number;
  parent: number | null;
  author: string;
  author_kind: "person" | "agent";
  text: string;
  /** The words of the page that the conversation is about, on its first comment. */
  passage: Passage | null;
  created_at: string;
  resolved_by: string | null;
  resolved_at: string | null;
  /** Whether whoever asks may resolve it, or remove it. */
  may_resolve: boolean;
  may_remove: boolean;
}

const MOST_TEXT = 10_000;

export const mayComment = (user: Principal): boolean => user.kind === "person" || atLeast(user, "proposer");

export class Comments {
  /** Called after a comment is saved, for whoever tells people about it. */
  onAdded: (id: number) => Promise<void> = async () => undefined;
  private readonly db: Db;

  constructor(db: Db) {
    this.db = db;
  }

  /** The comments of a document, each conversation from its first to its last word. */
  async of(view: View, path: string): Promise<Comment[]> {
    const { id } = await view.read(path);
    const rows = await this.db.query(
      `select c.id, c.parent_id as parent, p.name as author, p.kind as author_kind, c.author_id, c.text, c.quote, c.prefix, c.suffix, c.created_at, r.name as resolved_by, c.resolved_at,
         exists (select 1 from comments a where a.parent_id = c.id) as answered
       from comments c join principals p on p.id = c.author_id left join principals r on r.id = c.resolved_by
       where c.document_id = $1 order by coalesce(c.parent_id, c.id), c.id`, [id],
    );
    return rows.map(({ author_id, answered, quote, prefix, suffix, ...row }) => ({
      ...row, passage: quote === null ? null : { quote, prefix: prefix ?? "", suffix: suffix ?? "" }, may_resolve: row.parent === null && mayResolve(view.user, author_id), may_remove: !answered && mayRemove(view.user, author_id),
    }) as Comment);
  }

  /** The conversations that wait, in the documents that the user reads. */
  async open(view: View) {
    const rows = await this.db.query<{ id: number; path: string; title: string; author: string; text: string; created_at: string; replies: number }>(
      `select c.id, d.path, d.title, p.name as author, left(c.text, 300) as text, c.created_at,
         (select count(*)::int from comments a where a.parent_id = c.id) as replies
       from comments c join documents d on d.id = c.document_id join principals p on p.id = c.author_id
       where c.parent_id is null and c.resolved_at is null and not d.deleted order by c.id desc limit 200`,
    );
    return rows.filter(({ path }) => view.sees(path));
  }

  /**
   * Comment on a document, answer a comment, or comment on a passage of a page: its words, and
   * the words around them when the same words are in the page more than once.
   */
  async add(view: View, input: { path: string; text: string; reply_to?: number | null | undefined; passage?: { quote: string; prefix?: string | undefined; suffix?: string | undefined } | null | undefined }): Promise<{ id: number }> {
    if (!mayComment(view.user)) throw new WikiError(403, `${view.user.name} reads, and does not comment.`);
    const text = input.text.trim();
    if (!text || text.length > MOST_TEXT) throw new WikiError(400, `A comment needs 1 to ${MOST_TEXT.toLocaleString("en")} characters.`);
    const document = await view.read(input.path);
    if (document.deleted) throw new WikiError(409, `\`${document.path}\` was deleted.`);
    let parent: number | null = null;
    if (input.reply_to) {
      const [row] = await this.db.query("select id, parent_id from comments where id = $1 and document_id = $2", [input.reply_to, document.id]);
      if (!row) throw new WikiError(404, `There is no comment ${input.reply_to} on \`${document.path}\`.`);
      parent = row.parent_id ?? row.id;
    }
    // An answer is about what its conversation is about.
    const passage = input.passage && !parent ? passageIn((await pageText(view, document.path)).text, document.path, input.passage) : null;
    const saved = await this.db.transaction(async (tx) => {
      const [row] = await tx.query<{ id: number }>(
        "insert into comments (document_id, parent_id, author_id, text, quote, prefix, suffix) values ($1, $2, $3, $4, $5, $6, $7) returning id",
        [document.id, parent, view.user.id, text, passage?.quote ?? null, passage?.prefix ?? null, passage?.suffix ?? null],
      );
      // An answer to a conversation that was closed opens it again, or nobody would see it.
      if (parent) await tx.query("update comments set resolved_at = null, resolved_by = null where id = $1", [parent]);
      return row as { id: number };
    });
    try {
      await this.onAdded(saved.id);
    } catch (error) {
      console.error(`The notices of the comment ${saved.id} were not written:`, error);
    }
    return saved;
  }

  async resolve(view: View, id: number, resolved: boolean): Promise<void> {
    const comment = await this.find(view, id);
    if (comment.parent_id !== null) throw new WikiError(400, "Resolve the first comment of the conversation.");
    if (!mayResolve(view.user, comment.author_id)) throw new WikiError(403, "The author of the comment or an editor resolves it.");
    await this.db.query(
      "update comments set resolved_at = case when $2 then now() end, resolved_by = case when $2 then $3::int end where id = $1", [id, resolved, view.user.id],
    );
  }

  async remove(view: View, id: number): Promise<void> {
    const comment = await this.find(view, id);
    if (!mayRemove(view.user, comment.author_id)) throw new WikiError(403, "The author of the comment or the owner removes it.");
    const rows = await this.db.query(
      "delete from comments c where id = $1 and not exists (select 1 from comments a where a.parent_id = c.id) returning id", [id],
    );
    if (!rows.length) throw new WikiError(409, "The comment has answers. Resolve the conversation instead.");
  }

  private async find(view: View, id: number) {
    const [row] = await this.db.query(
      "select c.id, c.parent_id, c.author_id, d.path from comments c join documents d on d.id = c.document_id where c.id = $1", [id],
    );
    if (!row || !view.sees(row.path)) throw new WikiError(404, `There is no comment ${id}.`);
    return row;
  }
}

const mayResolve = (user: Principal, author: number): boolean => user.id === author || (user.kind === "person" && atLeast(user, "editor"));
const mayRemove = (user: Principal, author: number): boolean => user.id === author || atLeast(user, "owner");
