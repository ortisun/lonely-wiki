// The documents and their history. Every write is a change: one or more edits with an author
// and a message, published at once or proposed for a review. Publishing adds revisions and
// never alters one, so any version can be read, compared and restored.
import {
  type Extraction, type Kind, type Resolvable, Resolver, checkPath, extensionOf, extract, filesOfStory, fold, folderOf, kindOf,
} from "@lonely-wiki/core";

import type { Db, Queries, Row } from "./db.ts";
import { WikiError } from "./errors.ts";
import { contentOf } from "./files.ts";
import { mermaidOf } from "./markdown.ts";
import { merge } from "./merge.ts";
import { mermaidProblem } from "./mermaid.ts";
import { type Principal, atLeast, covers, requireRole } from "./principals.ts";
import { keywords } from "./related.ts";
import type { Stories, StoryResult } from "./stories.ts";
import { Files } from "./store.ts";

export interface EditInput {
  action: "write" | "delete";
  path: string;
  /** Where the document moves to. A write with a new path and no content only moves. */
  new_path?: string | undefined;
  content?: string | undefined;
  /** The revision the author read. Null or absent for a new document. */
  base_revision?: number | null | undefined;
}

interface Edit {
  action: "write" | "delete";
  path: string;
  new_path: string | null;
  content: string | null;
  base_revision_id: number | null;
}

export interface EditReport {
  path: string;
  /** What the edit does to the wiki as it is now. An edit that does nothing is left out of a change. */
  does: "create" | "edit" | "move" | "delete" | "nothing";
  /** What stops the publication. */
  problems: string[];
  /** Whether it was joined with a version that the author had not read. */
  merged?: boolean;
  /** The current revision, when it touches the same lines and the two cannot be joined. */
  conflict?: number;
  /** What the author should know, such as a link to a document that does not exist. */
  warnings: string[];
}

interface LiveDocument extends Resolvable {
  kind: Kind;
  current_revision_id: number;
}

/** Whether whoever asks may see a path. */
export type Sees = (path: string) => boolean;
const EVERYTHING: Sees = () => true;

const LOCK = 727002;
const MOST_EDITS = 100;

export class Wiki {
  readonly db: Db;
  readonly stories: Stories;
  /** Called after each publication, once it is saved. */
  onPublished: () => void = () => undefined;
  /** Called after a change is published, proposed or refused, for whoever tells people about it. */
  onChange: (id: number, what: "published" | "proposed" | "rejected") => Promise<void> = async () => undefined;

  /** The bytes of images and files, here or in a storage outside. */
  readonly files: Files;

  constructor(db: Db, stories: Stories, files: Files = new Files()) {
    this.db = db;
    this.stories = stories;
    this.files = files;
  }

  // Reading

  list() {
    return this.db.query<LiveDocument & { tags: string[]; updated_at: string; author: string }>(
      `select d.id, d.path, d.kind, d.title, d.tags, d.current_revision_id, r.created_at as updated_at, p.name as author
       from documents d join revisions r on r.id = d.current_revision_id
       join changes c on c.id = r.change_id join principals p on p.id = c.author_id
       where not d.deleted order by d.path_key`,
    );
  }

  async read(path: string): Promise<Row> {
    const [document] = await this.db.query(
      `select d.id, d.path, d.kind, d.title, d.tags, d.deleted, d.current_revision_id as revision, d.review_on::text as review_on, r.content,
         r.created_at as updated_at, p.name as author, c.message
       from documents d join revisions r on r.id = d.current_revision_id
       join changes c on c.id = r.change_id join principals p on p.id = c.author_id
       where d.path_key = any($1) order by d.deleted, d.path_key <> $2, d.id desc limit 1`,
      // The path as it was asked comes before the same path with `.md`, when the wiki has both.
      [[fold(path), fold(`${path}.md`)], fold(path)],
    );
    if (document) return (await this.files.rows([document], "content"))[0] as Row;
    // A document that moved answers at the path it had.
    const [moved] = await this.db.query<{ path: string }>(
      `select d.path from revisions r join documents d on d.id = r.document_id
       where r.path = $1 and not d.deleted order by r.id desc limit 1`,
      [path],
    );
    if (moved && moved.path !== path) return this.read(moved.path);
    throw new WikiError(404, `There is no document at \`${path}\`.`);
  }

  async outgoing(id: number) {
    return this.db.query(
      `select l.target, l.relation, t.path, t.title, t.kind, t.current_revision_id as revision
       from links l left join documents t on t.id = l.to_id where l.from_id = $1 order by l.id`,
      [id],
    );
  }

  async backlinks(id: number) {
    return this.db.query(
      `select s.path, s.title, s.kind, array_agg(distinct l.relation) as relations
       from links l join documents s on s.id = l.from_id
       where l.to_id = $1 and l.from_id <> $1 group by s.id order by s.title`,
      [id],
    );
  }

  history(id: number) {
    return this.db.query(
      `select r.id, r.action, r.path, r.title, r.created_at, c.id as change, c.message, p.name as author, p.kind as author_kind,
         d.name as approved_by
       from revisions r join changes c on c.id = r.change_id join principals p on p.id = c.author_id
       left join principals d on d.id = c.decided_by and d.id <> c.author_id
       where r.document_id = $1 order by r.id desc`,
      [id],
    );
  }

  /** Every live document with its content, to leave as files. */
  async contents() {
    return this.files.rows(await this.db.query<{ path: string; kind: Kind; content: string; updated_at: Date }>(
      `select d.path, d.kind, r.content, r.created_at as updated_at from documents d join revisions r on r.id = d.current_revision_id
       where not d.deleted order by d.path_key`,
    ), "content");
  }

  /**
   * Move to the storage the images and files that are still in the database, from before the
   * installation named one. The number of versions moved.
   */
  async moveToStorage(): Promise<number> {
    if (!this.files.store) throw new WikiError(409, "The wiki has no storage of files. Set FILES_URL, FILES_KEY_ID and FILES_SECRET.");
    const rows = await this.db.query<{ id: number; kind: string; content: string }>(
      "select id, kind, content from revisions where kind in ('image', 'file') and content <> '' and content not like 'blob:sha256:%' order by id",
    );
    for (const { id, kind, content } of rows) {
      await this.db.query("update revisions set content = $2 where id = $1", [id, await this.files.keep(kind, content)]);
    }
    return rows.length;
  }

  /** What was published after a revision, in order, each with the path its document had before. */
  async revisionsAfter(id: number) {
    return this.files.rows(await this.db.query(
      `select r.id, r.action, r.path, r.kind, r.content, r.created_at, r.change_id as change, c.message, p.name as author,
         d.name as approved_by,
         (select b.path from revisions b where b.document_id = r.document_id and b.id < r.id and b.action = 'write' order by b.id desc limit 1) as before
       from revisions r join changes c on c.id = r.change_id join principals p on p.id = c.author_id
       left join principals d on d.id = c.decided_by and d.id <> c.author_id
       where r.id > $1 order by r.id`,
      [id],
    ), "content");
  }

  async revision(id: number) {
    const [row] = await this.db.query(
      `select r.id, r.document_id, d.path as document_path, r.action, r.path, r.kind, r.title, r.content, r.created_at, c.message, p.name as author,
         (r.id = d.current_revision_id and not d.deleted) as current
       from revisions r join documents d on d.id = r.document_id join changes c on c.id = r.change_id
       join principals p on p.id = c.author_id where r.id = $1`,
      [id],
    );
    if (!row) throw new WikiError(404, `There is no revision ${id}.`);
    return (await this.files.rows([row], "content"))[0] as Row;
  }

  async search(input: string, limit = 20, hidden: readonly string[] = []) {
    const tags = [...input.matchAll(/(?:^|\s)tag:(\S+)/g)].map((match) => match[1] as string);
    const words = input.replace(/(?:^|\s)tag:\S+/g, " ").trim();
    if (!words && !tags.length) return [];
    // Three readings of the words: as Portuguese, as English, and as written without accents.
    return this.db.query<{ path: string; title: string; kind: Kind; tags: string[]; revision: number; snippet: string }>(
      `with q as (select plainto_tsquery('portuguese', $1) || plainto_tsquery('english', $1) || plainto_tsquery('simple', $2) as query)
       select d.path, d.title, d.kind, d.tags, d.current_revision_id as revision,
         case when $1 = '' or d.kind in ('image', 'file') then '' else ts_headline('portuguese', left(r.content, 100000), q.query,
           'StartSel=' || chr(1) || ', StopSel=' || chr(2) || ', MaxFragments=2, MaxWords=24, MinWords=8, FragmentDelimiter=" … "') end as snippet
       from documents d cross join q join revisions r on r.id = d.current_revision_id
       where not d.deleted and d.tags @> $3::text[] and ($1 = '' or d.search @@ q.query)
         and not exists (select 1 from unnest($5::text[]) h where starts_with(d.path_key, h))
       order by case when $1 = '' then 0 else ts_rank(d.search, q.query) end desc, d.title limit $4`,
      [words, fold(words), tags, Math.min(Math.max(limit, 1), 50), hidden],
    );
  }

  /**
   * The documents close to a text that is being written: those that have any of the words
   * that carry its subject, the ones with more of them first. Not the document itself, whose
   * path is `except`, and not a template, which is copied and not read. A page comes with the
   * passage that has the words, without its properties; the source of a drawing is not a passage.
   */
  async related(text: string, except: string, limit = 6, hidden: readonly string[] = []) {
    const words = keywords(text);
    if (!words.length) return [];
    return this.db.query<{ path: string; title: string; kind: Kind; tags: string[]; revision: number; snippet: string }>(
      `with q as (select to_tsquery('portuguese', $1) || to_tsquery('english', $1) || to_tsquery('simple', $2) as query)
       select d.path, d.title, d.kind, d.tags, d.current_revision_id as revision,
         case when d.kind <> 'page' then '' else ts_headline('portuguese',
           left(regexp_replace(r.content, '^---' || chr(10) || '.*?' || chr(10) || '---' || chr(10), ''), 100000), q.query,
           'StartSel=' || chr(1) || ', StopSel=' || chr(2) || ', MaxFragments=1, MaxWords=24, MinWords=8') end as snippet
       from documents d cross join q join revisions r on r.id = d.current_revision_id
       where not d.deleted and d.search @@ q.query and d.path_key <> $3 and not starts_with(d.path_key, 'templates/')
         and not exists (select 1 from unnest($5::text[]) h where starts_with(d.path_key, h))
       order by (select count(*) from unnest($6::text[], $7::text[]) as w(word, plain)
           where d.search @@ (to_tsquery('portuguese', w.word) || to_tsquery('english', w.word) || to_tsquery('simple', w.plain))) desc,
         ts_rank(d.search, q.query) desc, d.title limit $4`,
      // A document with four of the words is closer than one whose title is one of them.
      [words.join(" | "), words.map(fold).join(" | "), fold(except), Math.min(Math.max(limit, 1), 20), hidden, words, words.map(fold)],
    );
  }

  async graph() {
    const nodes = await this.db.query<{ id: number; path: string; title: string; kind: Kind }>(
      "select id, path, title, kind from documents where not deleted order by id",
    );
    const edges = await this.db.query<{ from: number; to: number; relation: string }>(
      `select distinct l.from_id as "from", l.to_id as "to", l.relation from links l where l.to_id is not null and l.to_id <> l.from_id`,
    );
    return { nodes, edges };
  }

  /** What the wiki should have and does not: targets nobody wrote, pages nobody links. */
  async upkeep(hidden: readonly string[] = []) {
    const missing = await this.db.query(
      `select l.target, count(distinct l.from_id)::int as wanted_by, array_agg(distinct s.path) as sources
       from links l join documents s on s.id = l.from_id left join documents t on t.id = l.to_id
       where not exists (select 1 from unnest($1::text[]) h where starts_with(s.path_key, h))
       and (l.to_id is null or not not exists (select 1 from unnest($1::text[]) h where starts_with(t.path_key, h)))
       group by l.target order by 2 desc, 1`, [hidden],
    );
    // A template is copied, not read, so nobody is asked to link it.
    const unlinked = await this.db.query(
      `select d.path, d.title, d.kind from documents d where not d.deleted and not starts_with(d.path_key, 'templates/')
       and not exists (select 1 from unnest($1::text[]) h where starts_with(d.path_key, h))
       and not exists (select 1 from links l join documents s on s.id = l.from_id where l.to_id = d.id and l.from_id <> d.id
         and not exists (select 1 from unnest($1::text[]) h where starts_with(s.path_key, h))) order by d.path_key`, [hidden],
    );
    // A page says in its front matter by which day someone reads it again. The ones whose day
    // passed, or comes within two weeks, wait here, the latest first.
    const review = await this.db.query<{ path: string; title: string; review_on: string; days: number }>(
      `select d.path, d.title, d.review_on::text as review_on, (d.review_on - current_date)::int as days from documents d
       where not d.deleted and d.review_on <= current_date + 14
       and not exists (select 1 from unnest($1::text[]) h where starts_with(d.path_key, h)) order by d.review_on, d.path_key limit 200`, [hidden],
    );
    // What nobody changed in a year, and that no day of review covers, may no longer be true.
    // A template is not read as a page, and is right for as long as it is used.
    const old = await this.db.query<{ path: string; title: string; kind: Kind; days: number }>(
      `select d.path, d.title, d.kind, (current_date - r.created_at::date)::int as days from documents d join revisions r on r.id = d.current_revision_id
       where not d.deleted and d.review_on is null and d.kind not in ('image', 'file') and r.created_at < now() - interval '365 days'
       and not starts_with(d.path_key, 'templates/')
       and not exists (select 1 from unnest($1::text[]) h where starts_with(d.path_key, h)) order by r.created_at, d.path_key limit 50`, [hidden],
    );
    return { missing, unlinked, review, old };
  }

  async resolver(db: Queries = this.db, sees: Sees = EVERYTHING): Promise<{ resolver: Resolver; byId: Map<number, LiveDocument> }> {
    const documents = (await db.query<LiveDocument>(
      "select id, path, title, kind, current_revision_id from documents where not deleted",
    )).filter(({ path }) => sees(path));
    return { resolver: new Resolver(documents, await formerPaths(db)), byId: new Map(documents.map((one) => [one.id, one])) };
  }

  /** Build a story with the documents it names. */
  async story(path: string, content: string, sees: Sees = EVERYTHING): Promise<StoryResult> {
    const { resolver, byId } = await this.resolver(this.db, sees);
    return this.play(this.db, path, content, resolver, (id) => byId.get(id));
  }

  /**
   * A story names a file by a path beside it, and a link names a document the same way, so a
   * file that moved is still found. The compiler gets each one under the name the story wrote.
   */
  private async play(
    db: Queries, path: string, content: string, resolver: Resolver,
    find: (id: number) => { path: string; current_revision_id?: number; content?: string } | undefined,
  ): Promise<StoryResult> {
    const files = new Map<string, Buffer>();
    for (const name of filesOfStory(content)) {
      const document = find(resolver.resolve(name, path) ?? Number.NaN);
      if (!document || extensionOf(document.path) !== extensionOf(name)) continue;
      const text = document.content ?? (await db.query<{ content: string }>(
        "select content from revisions where id = $1", [document.current_revision_id],
      ))[0]?.content;
      if (text !== undefined) files.set(name, contentOf({ kind: kindOf(name) ?? "", content: await this.files.whole(kindOf(name), text) }));
    }
    return this.stories.build(content, files);
  }

  // Writing

  /** Say what is wrong with some edits, without saving anything. */
  async check(inputs: readonly EditInput[], sees: Sees = EVERYTHING): Promise<EditReport[]> {
    return (await this.examine(this.db, normalize(inputs), sees)).map(({ report }) => report);
  }

  async submit(author: Principal, input: { message: string; edits: readonly EditInput[]; publish: boolean }, sees: Sees = EVERYTHING) {
    requireRole(author, "proposer");
    const message = input.message.trim();
    if (!message || message.length > 2000) throw new WikiError(400, "A change needs a message of 1 to 2,000 characters.");
    const results = await this.examine(this.db, normalize(input.edits), sees);
    const edits = results.filter(({ report }) => report.does !== "nothing").map(({ edit }) => edit);
    if (!edits.length) throw new WikiError(409, "Nothing changes: the wiki already has this content.");
    if (input.publish) requirePublish(author, edits);
    refuse(results.map(({ report }) => report));
    const merged = results.filter(({ report }) => report.merged).map(({ report }) => report.path);
    const saved = await this.db.transaction(async (tx) => {
      await tx.query("select pg_advisory_xact_lock($1)", [LOCK]);
      const [change] = await tx.query<{ id: number }>(
        "insert into changes (status, author_id, message) values ('proposed', $1, $2) returning id",
        [author.id, message],
      );
      const id = change?.id as number;
      for (const edit of edits) {
        await tx.query(
          "insert into edits (change_id, action, path, new_path, content, base_revision_id) values ($1, $2, $3, $4, $5, $6)",
          [id, edit.action, edit.path, edit.new_path, edit.content, edit.base_revision_id],
        );
      }
      if (input.publish) await this.apply(tx, id, author, "", sees);
      return { id, status: input.publish ? "published" : "proposed", merged };
    });
    if (input.publish) this.onPublished();
    await this.tell(saved.id, input.publish ? "published" : "proposed");
    return saved;
  }

  /** Publish a proposal. A person decides it, so an agent never approves an agent. */
  async approve(person: Principal, id: number, note = "", sees: Sees = EVERYTHING): Promise<void> {
    requireReviewer(person);
    await this.db.transaction(async (tx) => {
      await tx.query("select pg_advisory_xact_lock($1)", [LOCK]);
      await this.apply(tx, id, person, note, sees);
    });
    this.onPublished();
    await this.tell(id, "published");
  }

  /** The change is saved already: a notice that fails must not look like a save that failed. */
  private async tell(id: number, what: "published" | "proposed" | "rejected"): Promise<void> {
    try {
      await this.onChange(id, what);
    } catch (error) {
      console.error(`The notices of the change ${id} were not written:`, error);
    }
  }

  async reject(person: Principal, id: number, note = ""): Promise<void> {
    requireReviewer(person);
    const rows = await this.db.query(
      `update changes set status = 'rejected', decided_by = $2, decided_at = now(), note = $3
       where id = $1 and status = 'proposed' returning id`,
      [id, person.id, note.trim()],
    );
    if (!rows.length) throw new WikiError(409, `The change ${id} is not waiting for a decision.`);
    await this.tell(id, "rejected");
  }

  async restore(author: Principal, revisionId: number, sees: Sees = EVERYTHING) {
    const revision = await this.revision(revisionId);
    if (revision.action === "delete") throw new WikiError(400, "This revision is a deletion. Restore the one before it.");
    const [document] = await this.db.query("select path, deleted, current_revision_id from documents where id = $1", [revision.document_id]);
    return this.submit(author, {
      message: `Restore revision ${revisionId}`,
      publish: true,
      edits: [{
        action: "write", path: document?.path, content: revision.content,
        base_revision: document?.deleted ? null : document?.current_revision_id,
      }],
    }, sees);
  }

  /** The changes with a document that `sees` allows, each with the paths it allows. */
  async changes(status?: string, sees: Sees = EVERYTHING) {
    const changes = await this.db.query(
      `select c.id, c.status, c.message, c.created_at, c.decided_at, c.note, p.name as author, p.kind as author_kind, d.name as decided_by,
         (select jsonb_agg(jsonb_build_array(coalesce(e.new_path, e.path), e.path, coalesce(d.path, e.path)) order by e.id)
          from edits e left join revisions r on r.id = coalesce(e.revision_id, e.base_revision_id) left join documents d on d.id = r.document_id
          where e.change_id = c.id) as paths
       from changes c join principals p on p.id = c.author_id left join principals d on d.id = c.decided_by
       where $1::text is null or c.status = $1 order by c.id desc limit 200`,
      [status ?? null],
    );
    return changes.map((change) => ({ ...change, paths: (change.paths as string[][]).filter((one) => one.every(sees)).map(([path]) => path as string) }) as Row)
      .filter(({ paths }) => paths.length);
  }

  /**
   * The last published changes, for whoever reads only what is published now. Each one names
   * the documents that `sees` allows and that still exist, under the title and the path they
   * have now, since an older title is text that was removed. A change that also touches what
   * `sees` hides comes without its message, which may speak of it.
   */
  async news(sees: Sees = EVERYTHING, most = 50) {
    interface News { id: number; message: string | null; at: Date; author: string; documents: { path: string; title: string; kind: Kind; created: boolean }[] }
    const found: News[] = [];
    for (let offset = 0; found.length < most; offset += 200) {
      const rows = await this.db.query<{ id: number; message: string; at: Date; author: string; action: string; was_at: string; path: string; title: string; kind: Kind; deleted: boolean; created: boolean }>(
        `select c.id, c.message, c.at, p.name as author, r.action, r.path as was_at, d.path, d.title, d.kind, d.deleted,
           not exists (select 1 from revisions b where b.document_id = r.document_id and b.id < r.id) as created
         from (select id, message, author_id, coalesce(decided_at, created_at) as at from changes where status = 'published'
           order by coalesce(decided_at, created_at) desc, id desc limit 200 offset $1) c
         join principals p on p.id = c.author_id join revisions r on r.change_id = c.id join documents d on d.id = r.document_id
         order by c.at desc, c.id desc, r.id`,
        [offset],
      );
      if (!rows.length) break;
      const changes = new Map<number, typeof rows>();
      for (const row of rows) changes.set(row.id, [...(changes.get(row.id) ?? []), row]);
      for (const [id, touched] of changes) {
        // A version written in a closed folder stays closed after its document moves out.
        const open = (row: (typeof rows)[number]) => sees(row.was_at) && sees(row.path);
        const documents = touched.filter((row) => open(row) && !row.deleted && row.action === "write").map(({ path, title, kind, created }) => ({ path, title, kind, created }));
        const [{ message, at, author }] = touched as [(typeof rows)[number]];
        if (documents.length && found.length < most) found.push({ id, message: touched.every(open) ? message : null, at, author, documents });
      }
    }
    return found;
  }

  /** A change with the edits that `sees` allows. `closed` counts the others. */
  async change(id: number, sees: Sees = EVERYTHING): Promise<Row> {
    const [change] = await this.db.query(
      `select c.id, c.status, c.message, c.created_at, c.decided_at, c.note, p.name as author, p.kind as author_kind, d.name as decided_by
       from changes c join principals p on p.id = c.author_id left join principals d on d.id = c.decided_by where c.id = $1`,
      [id],
    );
    if (!change) throw new WikiError(404, `There is no change ${id}.`);
    const all = await this.db.query<Row & Edit>(
      `select e.id, e.action, e.path, e.new_path, e.base_revision_id, coalesce(e.content, n.content) as content,
         case when e.revision_id is null then b.content else o.content end as before, o.id <> e.base_revision_id as merged, b.content as read, d.path as now_at
       from edits e left join revisions b on b.id = e.base_revision_id left join revisions n on n.id = e.revision_id
       left join lateral (select id, content from revisions where e.base_revision_id is not null and document_id = n.document_id and id < n.id
         order by id desc limit 1) o on true
       left join documents d on d.id = coalesce(n.document_id, b.document_id)
       where e.change_id = $1 order by e.id`,
      [id],
    );
    await this.files.rows(all, "content", "before", "read");
    // A document that moved into a closed folder takes its older versions with it.
    const open = (edit: Row) => [edit.path, edit.new_path ?? edit.path, edit.now_at ?? edit.path].every(sees);
    const edits = all.filter(open);
    if (!edits.length) throw new WikiError(404, `There is no change ${id}.`);
    const examined = change.status === "proposed" ? await this.examine(this.db, all, sees) : null;
    const results = examined?.filter((_, index) => open(all[index] as Row));
    return {
      ...change,
      closed: all.length - edits.length,
      edits: edits.map(({ content, before, merged, read, now_at: _, ...edit }, index) => {
        const result = results?.[index];
        // A proposal that was joined shows what its publication would do to the page as it is now.
        const joined = result?.report.merged;
        return {
          ...edit,
          kind: kindOf(edit.new_path ?? edit.path),
          before: (joined ? result.current : before) ?? null,
          after: edit.action === "delete" ? null : (joined ? result.content : content ?? read),
          merged: joined ?? merged ?? false,
          problems: result?.report.problems ?? [],
          warnings: result?.report.warnings ?? [],
        };
      }),
    };
  }

  /** Look at each edit against the wiki as it is now, with the other edits of the change applied. */
  private async examine(db: Queries, edits: readonly Edit[], sees: Sees) {
    const live = await db.query<LiveDocument & { path_key: string }>(
      "select id, path, path_key, title, kind, current_revision_id from documents where not deleted",
    );
    const byKey = new Map(live.map((one) => [one.path_key, one]));
    const contents = new Map((await this.files.rows(await db.query<{ id: number; kind: string; content: string }>(
      "select id, kind, content from revisions where id = any($1)", [edits.flatMap(({ path }) => byKey.get(fold(path))?.current_revision_id ?? [])],
    ), "content")).map(({ id, content }) => [id, content]));
    const after = new Map<number, Resolvable>(live.map((one) => [one.id, one]));
    const results: { edit: Edit; document: LiveDocument | null; extraction: Extraction | null; kind: Kind; content: string; current: string | null; report: EditReport }[] = [];
    const bases = await this.bases(db, edits);
    for (const [index, edit] of edits.entries()) {
      const path = edit.new_path ?? edit.path;
      const document = byKey.get(fold(edit.path)) ?? null;
      const report: EditReport = {
        path, problems: [], warnings: [],
        does: edit.action === "delete" ? "delete" : !document ? "create" : edit.new_path ? "move" : "edit",
      };
      const kind = kindOf(path) as Kind;
      const current = document ? (contents.get(document.current_revision_id) ?? "") : null;
      const result = { edit, document, extraction: null as Extraction | null, kind, content: edit.content ?? current ?? "", current, report };
      results.push(result);
      const before = bases.get(edit.base_revision_id ?? 0);
      if (document && edit.base_revision_id === null && edit.content !== current) {
        report.problems.push(`\`${edit.path}\` exists. Read it, and send its revision ${document.current_revision_id} as the base.`);
      } else if (document && edit.base_revision_id !== null && edit.base_revision_id !== document.current_revision_id) {
        const joined = edit.action === "write" && before?.document_id === document.id && before.action === "write"
          ? join(kind, before.content, current ?? "", edit.content) : null;
        if (joined === null) {
          report.conflict = document.current_revision_id;
          report.problems.push(`\`${edit.path}\` changed since the revision ${edit.base_revision_id}; it is now at ${document.current_revision_id}, and the two versions change the same place. Read it again and redo the edit.`);
        } else {
          report.merged = true;
          result.content = joined;
        }
      }
      if (document && !edit.new_path && edit.action === "write" && result.content === current && edit.path === document.path) {
        report.does = "nothing";
        continue;
      }
      if (!document && (edit.base_revision_id !== null || edit.action === "delete" || edit.content === null)) {
        report.problems.push(`There is no document at \`${edit.path}\`.`);
      }
      if (edit.action === "delete") {
        if (document) after.delete(document.id);
        continue;
      }
      result.extraction = extract(kind, path, result.content);
      report.problems.push(...result.extraction.problems);
      // A new document has no id yet; a negative one stands for it while the links are read.
      after.set(document?.id ?? -1 - index, { id: document?.id ?? -1 - index, path, title: result.extraction.title });
    }
    const paths = new Map<string, number>();
    for (const { path } of after.values()) paths.set(fold(path), (paths.get(fold(path)) ?? 0) + 1);
    const resolver = new Resolver([...after.values()].filter(({ path }) => sees(path)), await formerPaths(db));
    const liveById = new Map(live.map((one) => [one.id, one]));
    const edited = new Map(results.flatMap(({ edit, document, kind, content }, index) =>
      edit.action === "write" ? [[document?.id ?? -1 - index, { path: edit.new_path ?? edit.path, kind, content }] as const] : []));
    const find = (id: number) => (after.has(id) ? edited.get(id) ?? liveById.get(id) : undefined);
    // A drawing that changes or goes away can stop a story that shows it, in another document.
    const drawn = results.flatMap(({ document, kind, report }) => (document && kind !== "page" && report.does !== "nothing" ? [document.id] : []));
    const shown = drawn.length ? await db.query<{ id: number; path: string; content: string; drawn: number }>(
      `select distinct s.id, s.path, r.content, l.to_id as drawn from links l join documents s on s.id = l.from_id
       join revisions r on r.id = s.current_revision_id where l.relation = 'draws' and l.to_id = any($1)`, [drawn],
    ) : [];
    await Promise.all(shown.filter(({ id, path }) => !edited.has(id) && after.has(id) && sees(path)).map(async (story) => {
      const result = await this.play(db, story.path, story.content, resolver, find);
      if (result.state !== "refused") return;
      results.find(({ document }) => document?.id === story.drawn)?.report.warnings.push(`The story \`${story.path}\` shows this and would stop playing. ${result.diagnostics}`);
    }));
    await Promise.all(results.map(async ({ edit, extraction, kind, content, report }) => {
      if (edit.action === "delete" || !extraction) return;
      if ((paths.get(fold(report.path)) ?? 0) > 1) report.problems.push(`Another document is at \`${report.path}\`.`);
      for (const { target } of extraction.links) {
        const id = resolver.resolve(target, report.path);
        if (id === null || !after.has(id)) report.warnings.push(`\`[[${target}]]\` names no document, or more than one.`);
      }
      if (kind === "lonely-chart" && !extraction.problems.length) {
        const story = await this.play(db, report.path, content, resolver, find);
        if (story.state === "refused") report.problems.push(story.diagnostics);
        else if (story.diagnostics) report.warnings.push(story.diagnostics);
      }
      if (kind === "mermaid") {
        const problem = await mermaidProblem(content);
        if (problem) report.problems.push(problem);
      }
      // A page stays a page with a diagram that does not draw, so its author is only told.
      if (kind === "page") {
        for (const diagram of mermaidOf(content)) {
          const problem = await mermaidProblem(diagram);
          if (problem) report.warnings.push(`A Mermaid diagram of this page cannot be drawn. ${problem}`);
        }
      }
    }));
    return results;
  }

  /** The versions that the authors of some edits had read. */
  private async bases(db: Queries, edits: readonly Edit[]) {
    const rows = await this.files.rows(await db.query<{ id: number; document_id: number; action: string; kind: string; content: string }>(
      "select id, document_id, action, kind, content from revisions where id = any($1)", [edits.flatMap(({ base_revision_id }) => base_revision_id ?? [])],
    ), "content");
    return new Map(rows.map((row) => [row.id, row]));
  }

  private async apply(tx: Queries, id: number, decider: Principal, note: string, sees: Sees): Promise<void> {
    const [change] = await tx.query<{ id: number }>(
      `update changes set status = 'published', decided_by = $2, decided_at = now(), note = $3
       where id = $1 and status = 'proposed' returning id`,
      [id, decider.id, note.trim()],
    );
    if (!change) throw new WikiError(409, `The change ${id} is not waiting for a decision.`);
    const edits = await tx.query<Edit & { id: number }>("select * from edits where change_id = $1 order by id", [id]);
    const results = await this.examine(tx, edits, sees);
    // Whoever publishes or approves is one of those who change every document of it, where it is now too.
    const kept = protectedAmong(decider, results.flatMap(({ edit, document }) => [edit.path, edit.new_path ?? edit.path, document?.path ?? edit.path]));
    if (kept !== undefined) throw new WikiError(403, `Only some people change \`${kept}\`. One of them decides.`);
    refuse(results.map(({ report }) => report));
    // Free the paths first, so that two documents can exchange theirs in one change.
    const moving = results.flatMap(({ edit, document }) => (document && edit.new_path ? [document.id] : []));
    await tx.query("update documents set path_key = chr(1) || id where id = any($1)", [moving]);
    for (const { edit, document, extraction, kind, content, report } of results) {
      const path = report.path;
      if (report.does === "nothing") {
        await tx.query("update edits set content = null, revision_id = $1 where id = $2", [document?.current_revision_id, (edit as Row).id]);
        continue;
      }
      let documentId = document?.id;
      if (documentId === undefined) {
        // A path that was deleted continues its history.
        const [gone] = await tx.query<{ id: number }>(
          "select id from documents where path_key = $1 and deleted order by id desc limit 1", [fold(path)],
        );
        documentId = gone?.id ?? (await tx.query<{ id: number }>(
          "insert into documents (path, path_key, kind, title, deleted) values ($1, $2, $3, $1, true) returning id",
          [path, fold(path), kind],
        ))[0]?.id as number;
      }
      const title = extraction?.title ?? document?.title ?? path;
      const [revision] = await tx.query<{ id: number }>(
        `insert into revisions (document_id, change_id, action, path, kind, title, content)
         values ($1, $2, $3, $4, $5, $6, $7) returning id`,
        [documentId, id, edit.action, path, kind, title, await this.files.keep(kind, content)],
      );
      // The revision now holds the content; the edit keeps only where it went.
      await tx.query("update edits set content = null, revision_id = $1 where id = $2", [revision?.id, (edit as Row).id]);
      await tx.query("delete from links where from_id = $1", [documentId]);
      await tx.query(
        `update documents set path = $2, path_key = $3, kind = $4, title = $5, tags = $6, deleted = $7, current_revision_id = $8, review_on = $12::date,
           search = setweight(to_tsvector('simple', $9), 'A') || setweight(to_tsvector('portuguese', $5), 'A')
             || to_tsvector('portuguese', $10) || to_tsvector('english', $10) || to_tsvector('simple', $11)
         where id = $1`,
        [documentId, path, fold(path), kind, title, extraction?.tags ?? [], edit.action === "delete", revision?.id,
          fold(`${title} ${(extraction?.tags ?? []).join(" ")}`), searchable(extraction?.text), fold(searchable(extraction?.text)), extraction?.review ?? null],
      );
      for (const { target, relation } of extraction?.links ?? []) {
        await tx.query("insert into links (from_id, target, relation) values ($1, $2, $3)", [documentId, target, relation]);
      }
    }
    await this.relink(tx);
  }

  /** Find again what every link names: a new page can answer a link that was waiting for it. */
  private async relink(tx: Queries): Promise<void> {
    const { resolver, byId } = await this.resolver(tx);
    const links = await tx.query<{ id: number; from_id: number; target: string; to_id: number | null }>(
      "select id, from_id, target, to_id from links",
    );
    const ids: number[] = [];
    const targets: (number | null)[] = [];
    for (const link of links) {
      const to = resolver.resolve(link.target, byId.get(link.from_id)?.path ?? "");
      if (to === link.to_id) continue;
      ids.push(link.id);
      targets.push(to);
    }
    if (ids.length) {
      await tx.query(
        "update links set to_id = v.to_id from unnest($1::int[], $2::int[]) as v (id, to_id) where links.id = v.id", [ids, targets],
      );
    }
  }
}

function formerPaths(db: Queries): Promise<{ path: string; id: number }[]> {
  return db.query(
    `select r.path, r.document_id as id from revisions r join documents d on d.id = r.document_id
     where not d.deleted and r.path <> d.path order by r.id`,
  );
}

/** The documents within some steps of one, with the links between them, in both directions. */
export function walk({ nodes, edges }: Awaited<ReturnType<Wiki["graph"]>>, center: number, depth: number) {
  const reached = new Map<number, number>([[center, 0]]);
  for (let step = 1; step <= depth; step++) {
    for (const { from, to } of edges) {
      for (const [here, there] of [[from, to], [to, from]] as const) {
        if (reached.get(here) === step - 1 && !reached.has(there)) reached.set(there, step);
      }
    }
  }
  const byId = new Map(nodes.map((node) => [node.id, node]));
  return {
    documents: nodes.filter(({ id }) => reached.has(id))
      .map(({ id, path, title, kind }) => ({ path, title, kind, steps: reached.get(id) }))
      .sort((a, b) => (a.steps ?? 0) - (b.steps ?? 0)),
    links: edges.filter(({ from, to }) => reached.has(from) && reached.has(to))
      .map(({ from, to, relation }) => ({ from: byId.get(from)?.path, relation, to: byId.get(to)?.path })),
  };
}

/**
 * Two edits of one document that started from the same version. A move goes with any content.
 * Only a text is joined: a drawing is one structure, and half of each would be neither.
 */
function join(kind: Kind, base: string, current: string, proposed: string | null): string | null {
  if (proposed === null || proposed === base) return current;
  return kind === "page" || kind === "lonely-chart" || kind === "mermaid" ? merge(base, current, proposed) : null;
}

/** The index of PostgreSQL holds at most 1 MB of words for a document. */
function searchable(text = ""): string {
  return text.slice(0, 200_000);
}

function normalize(inputs: readonly EditInput[]): Edit[] {
  if (!inputs.length || inputs.length > MOST_EDITS) throw new WikiError(400, `A change has 1 to ${MOST_EDITS} edits.`);
  const seen = new Set<string>();
  return inputs.map((input) => {
    const path = validPath(input.path);
    const moved = input.new_path === undefined ? null : validPath(input.new_path);
    if (seen.has(fold(path))) throw new WikiError(400, `The change edits \`${path}\` twice.`);
    seen.add(fold(path));
    if (input.action === "write" && input.content === undefined && moved === null) {
      throw new WikiError(400, `The edit of \`${path}\` has neither content nor a new path.`);
    }
    return {
      action: input.action,
      path,
      new_path: input.action === "delete" || moved === path ? null : moved,
      content: input.action === "delete" ? null : (input.content ?? null),
      base_revision_id: input.base_revision ?? null,
    };
  });
}

function validPath(input: string): string {
  const checked = checkPath(input);
  if ("problem" in checked) throw new WikiError(400, checked.problem);
  return checked.path;
}

function refuse(reports: readonly EditReport[]): void {
  const refused = reports.filter(({ problems }) => problems.length);
  if (refused.length) {
    throw new WikiError(422, refused.map(({ path, problems }) => `${path}: ${problems.join(" ")}`).join("\n"), refused);
  }
}

function requireReviewer(person: Principal): void {
  requireRole(person, "editor");
  if (person.kind !== "person") throw new WikiError(403, "A person decides a proposal, not an agent.");
}

/** The first of some paths that only some people change, and this one is not among them. */
export function protectedAmong(person: Principal, paths: readonly string[]): string | undefined {
  return paths.find((path) => person.protected.some((rule) => covers(rule, fold(path))));
}

export function mayPublish(author: Principal, paths: readonly string[]): boolean {
  if (protectedAmong(author, paths) !== undefined) return false;
  if (atLeast(author, "editor")) return true;
  return atLeast(author, "proposer") && paths.length > 0 && paths.every((path) =>
    author.publish_under.some((folder) => fold(`${folderOf(path)}/`).startsWith(fold(folder))));
}

function requirePublish(author: Principal, edits: readonly Edit[]): void {
  const paths = edits.flatMap(({ path, new_path }) => (new_path ? [path, new_path] : [path]));
  if (mayPublish(author, paths)) return;
  const kept = protectedAmong(author, paths);
  if (kept !== undefined) throw new WikiError(403, `Only some people change \`${kept}\`. Propose the change instead.`);
  const where = author.publish_under.length ? `only under ${author.publish_under.join(", ")}` : "nowhere without a review";
  throw new WikiError(403, `${author.name} may publish ${where}. Propose the change instead.`);
}
