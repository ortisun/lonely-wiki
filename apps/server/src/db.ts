// One dialect, two engines: PostgreSQL when DATABASE_URL is set, and otherwise PGlite, the
// same PostgreSQL compiled to WebAssembly, in a folder. Nothing to install for a first run.
import { mkdirSync } from "node:fs";
import { PGlite } from "@electric-sql/pglite";
import pg from "pg";

export type Row = Record<string, any>;

export interface Queries {
  query<T extends Row = Row>(sql: string, params?: unknown[]): Promise<T[]>;
}

export interface Db extends Queries {
  transaction<T>(work: (tx: Queries) => Promise<T>): Promise<T>;
  close(): Promise<void>;
}

export async function openDb(options: { url?: string | undefined; folder?: string | undefined }): Promise<Db> {
  const db = options.url ? openPostgres(options.url) : await openPglite(options.folder);
  await migrate(db);
  return db;
}

async function openPglite(folder?: string): Promise<Db> {
  if (folder) mkdirSync(folder, { recursive: true });
  const lite = await PGlite.create(folder);
  return {
    query: async <T extends Row>(sql: string, params?: unknown[]) => (await lite.query<T>(sql, params)).rows,
    transaction: (work) =>
      lite.transaction((tx) =>
        work({ query: async <T extends Row>(sql: string, params?: unknown[]) => (await tx.query<T>(sql, params)).rows }),
      ) as Promise<any>,
    close: () => lite.close(),
  };
}

function openPostgres(url: string): Db {
  const pool = new pg.Pool({ connectionString: url });
  return {
    query: async <T extends Row>(sql: string, params?: unknown[]) => (await pool.query<T>(sql, params)).rows,
    transaction: async (work) => {
      const client = await pool.connect();
      try {
        await client.query("begin");
        const result = await work({
          query: async <T extends Row>(sql: string, params?: unknown[]) => (await client.query<T>(sql, params)).rows,
        });
        await client.query("commit");
        return result;
      } catch (error) {
        await client.query("rollback");
        throw error;
      } finally {
        client.release();
      }
    },
    close: () => pool.end(),
  };
}

/** Each entry runs once, in order. A published entry is never edited; a change is a new one. */
const MIGRATIONS: readonly (readonly string[])[] = [
  [
    `create table principals (
      id int generated always as identity primary key,
      name text not null unique,
      kind text not null check (kind in ('person', 'agent')),
      role text not null check (role in ('reader', 'proposer', 'editor', 'owner')),
      publish_under text[] not null default '{}',
      token_hash text not null unique,
      created_at timestamptz not null default now(),
      revoked_at timestamptz
    )`,
    `create table changes (
      id int generated always as identity primary key,
      status text not null check (status in ('proposed', 'published', 'rejected')),
      author_id int not null references principals,
      message text not null,
      created_at timestamptz not null default now(),
      decided_by int references principals,
      decided_at timestamptz,
      note text not null default ''
    )`,
    `create table documents (
      id int generated always as identity primary key,
      path text not null,
      path_key text not null,
      kind text not null,
      title text not null,
      tags text[] not null default '{}',
      deleted boolean not null default false,
      current_revision_id int,
      search tsvector not null default ''
    )`,
    `create unique index documents_live_path on documents (path_key) where not deleted`,
    `create index documents_search on documents using gin (search)`,
    `create table revisions (
      id int generated always as identity primary key,
      document_id int not null references documents,
      change_id int not null references changes,
      action text not null check (action in ('write', 'delete')),
      path text not null,
      kind text not null,
      title text not null,
      content text not null,
      created_at timestamptz not null default now()
    )`,
    `create index revisions_document on revisions (document_id, id desc)`,
    `create table edits (
      id int generated always as identity primary key,
      change_id int not null references changes,
      action text not null check (action in ('write', 'delete')),
      path text not null,
      new_path text,
      content text,
      base_revision_id int references revisions,
      revision_id int references revisions
    )`,
    `create index edits_change on edits (change_id)`,
    `create table links (
      id int generated always as identity primary key,
      from_id int not null references documents,
      target text not null,
      relation text not null,
      to_id int references documents
    )`,
    `create index links_from on links (from_id)`,
    `create index links_to on links (to_id)`,
    `create table tool_calls (
      id int generated always as identity primary key,
      principal_id int not null references principals,
      tool text not null,
      input text not null,
      failed boolean not null,
      created_at timestamptz not null default now()
    )`,
  ],
  [
    `create table passages (
      id int generated always as identity primary key,
      document_id int not null references documents,
      revision_id int not null references revisions,
      model text not null,
      text text not null,
      vector bytea not null
    )`,
    `create index passages_document on passages (document_id)`,
  ],
  [
    `create table closed_folders (
      id int generated always as identity primary key,
      folder text not null,
      folder_key text not null unique
    )`,
    `create table folder_readers (
      folder_id int not null references closed_folders on delete cascade,
      principal_id int not null references principals,
      primary key (folder_id, principal_id)
    )`,
  ],
  [
    `create table comments (
      id int generated always as identity primary key,
      document_id int not null references documents,
      parent_id int references comments,
      author_id int not null references principals,
      text text not null,
      created_at timestamptz not null default now(),
      resolved_at timestamptz,
      resolved_by int references principals
    )`,
    `create index comments_document on comments (document_id)`,
    `create index comments_parent on comments (parent_id)`,
  ],
  [
    `alter table principals add column email text unique`,
    `alter table principals add column subject text unique`,
    `create table sessions (
      id int generated always as identity primary key,
      principal_id int not null references principals,
      token_hash text not null unique,
      expires_at timestamptz not null
    )`,
  ],
  [
    `alter table principals add column password_hash text`,
    `create table settings (key text primary key, value text not null)`,
  ],
  [
    // A person follows a document, or a folder: `concepts/`, and the empty text for the whole wiki.
    `create table follows (
      id int generated always as identity primary key,
      principal_id int not null references principals,
      document_id int references documents,
      folder text,
      folder_key text,
      created_at timestamptz not null default now(),
      check ((document_id is null) <> (folder_key is null))
    )`,
    `create unique index follows_document on follows (principal_id, document_id) where document_id is not null`,
    `create unique index follows_folder on follows (principal_id, folder_key) where folder_key is not null`,
    `create table notices (
      id int generated always as identity primary key,
      principal_id int not null references principals,
      kind text not null,
      document_id int references documents,
      more int not null default 0,
      change_id int references changes,
      comment_id int references comments on delete cascade,
      created_at timestamptz not null default now(),
      read_at timestamptz,
      mailed_at timestamptz
    )`,
    `create index notices_of on notices (principal_id, id desc)`,
    `alter table principals add column mail text not null default 'each' check (mail in ('each', 'off'))`,
    `alter table principals add column language text not null default 'en' check (language in ('en', 'pt'))`,
    `create table resets (
      token_hash text primary key,
      principal_id int not null references principals,
      expires_at timestamptz not null
    )`,
  ],
  [
    // An address that the wiki tells when something happens. The secret signs each message.
    `create table webhooks (
      id int generated always as identity primary key,
      url text not null,
      secret text not null,
      events text[] not null,
      created_at timestamptz not null default now(),
      last_at timestamptz,
      last_status int,
      last_error text
    )`,
  ],
  [
    // What a person highlights in a page, kept by its words and by the words around them.
    `create table highlights (
      id int generated always as identity primary key,
      document_id int not null references documents,
      principal_id int not null references principals,
      quote text not null,
      prefix text not null default '',
      suffix text not null default '',
      note text not null default '',
      created_at timestamptz not null default now()
    )`,
    `create index highlights_document on highlights (document_id)`,
    `create index highlights_person on highlights (principal_id)`,
    // The passage that a conversation is about, on its first comment. Without one it is about the whole document.
    `alter table comments add column quote text`,
    `alter table comments add column prefix text`,
    `alter table comments add column suffix text`,
  ],
  [
    // The day by which someone reads a page again, from its front matter.
    `alter table documents add column review_on date`,
    // How many times a document was opened on a day. Never who opened it.
    `create table reads (
      document_id int not null references documents,
      day date not null,
      views int not null default 0,
      primary key (document_id, day)
    )`,
    `create index reads_day on reads (day)`,
  ],
  [
    // The second factor of a person: the key that the authenticator app shares with the wiki.
    // It is on once a code confirmed it, which a new key waits an hour for, and the last step
    // used refuses the same code twice.
    `create table second_factors (
      principal_id int primary key references principals,
      secret text not null,
      started_at timestamptz not null default now(),
      confirmed_at timestamptz,
      last_step int
    )`,
    `create table recovery_codes (
      code_hash text primary key,
      principal_id int not null references principals
    )`,
    `create index recovery_codes_of on recovery_codes (principal_id)`,
    // What a browser holds between the password and the code. It is not a session.
    `create table tickets (
      token_hash text primary key,
      principal_id int not null references principals,
      expires_at timestamptz not null,
      forgets_password boolean not null default false
    )`,
  ],
  [
    // A document that a person marked, for the list at the top of their sidebar.
    `create table favorites (
      principal_id int not null references principals,
      document_id int not null references documents,
      created_at timestamptz not null default now(),
      primary key (principal_id, document_id)
    )`,
  ],
  [
    // A group of people and agents, which a rule names as it names one of them.
    `create table groups (
      id int generated always as identity primary key,
      name text not null,
      name_key text not null unique
    )`,
    `create table group_members (
      group_id int not null references groups on delete cascade,
      principal_id int not null references principals,
      primary key (group_id, principal_id)
    )`,
    `create index group_members_of on group_members (principal_id)`,
    // A rule is about a folder or about one document, which it follows when the document moves.
    // It says who reads there (`read`, a closed folder) or who changes there (`write`).
    `alter table closed_folders add column mode text not null default 'read' check (mode in ('read', 'write'))`,
    `alter table closed_folders add column document_id int unique references documents`,
    `alter table closed_folders alter column folder drop not null`,
    `alter table closed_folders alter column folder_key drop not null`,
    `alter table closed_folders add constraint closed_folders_about check ((folder_key is null) <> (document_id is null))`,
    `create table folder_groups (
      folder_id int not null references closed_folders on delete cascade,
      group_id int not null references groups on delete cascade,
      primary key (folder_id, group_id)
    )`,
  ],
  [
    // What a publication of the Rust server asks by, so that it reads the links and the documents
    // that a change touches and not all of them (crates/server/src/wiki/changes/near.rs). The key of a
    // text is its letters of ASCII and its digits, without accents, in small letters: two texts that
    // `fold` makes equal have the same key. The last index finds the deleted document whose history a
    // new page at its path continues.
    `create index links_target_key on links ((translate(regexp_replace(normalize(target, NFD), '[^abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789]', '', 'g'), 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz')))`,
    `create index documents_title_key on documents ((translate(regexp_replace(normalize(title, NFD), '[^abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789]', '', 'g'), 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz'))) where not deleted`,
    `create index documents_name_key on documents ((translate(regexp_replace(normalize(regexp_replace(path, '^.*/', ''), NFD), '[^abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789]', '', 'g'), 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz'))) where not deleted`,
    `create index revisions_path_key on revisions ((translate(regexp_replace(normalize(path, NFD), '[^abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789]', '', 'g'), 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz')))`,
    `create index documents_gone on documents (path_key, id) where deleted`,
  ],
];

async function migrate(db: Db): Promise<void> {
  await db.transaction(async (tx) => {
    await tx.query("select pg_advisory_xact_lock(727001)");
    await tx.query("create table if not exists migrations (version int primary key)");
    const [row] = await tx.query<{ version: number }>("select coalesce(max(version), 0)::int as version from migrations");
    for (let version = row?.version ?? 0; version < MIGRATIONS.length; version++) {
      for (const statement of MIGRATIONS[version] ?? []) await tx.query(statement);
      await tx.query("insert into migrations (version) values ($1)", [version + 1]);
    }
  });
}
