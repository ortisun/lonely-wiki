//! The tables of the wiki, as the list of changes that made them.
//!
//! Each entry runs once, in order. A published entry is never edited: it ran in the databases
//! that exist, so a change is a new entry at the end. `fixtures/server/migrations.json` holds
//! every published version, and the test `migrations` of this crate fails when a version here
//! is not the one of that file. The same test adds a new version to the file, when it is run
//! with `UPDATE_FIXTURES=1`.
//!
//! The first 14 versions are the ones of the Node server that this server replaced, statement
//! by statement, so a database that the Node server made opens with this one.

/// The statements of each version. The entry at place `n` makes version `n + 1`.
pub const MIGRATIONS: &[&[&str]] = &[
    &[
        r#"create table principals (
      id int generated always as identity primary key,
      name text not null unique,
      kind text not null check (kind in ('person', 'agent')),
      role text not null check (role in ('reader', 'proposer', 'editor', 'owner')),
      publish_under text[] not null default '{}',
      token_hash text not null unique,
      created_at timestamptz not null default now(),
      revoked_at timestamptz
    )"#,
        r#"create table changes (
      id int generated always as identity primary key,
      status text not null check (status in ('proposed', 'published', 'rejected')),
      author_id int not null references principals,
      message text not null,
      created_at timestamptz not null default now(),
      decided_by int references principals,
      decided_at timestamptz,
      note text not null default ''
    )"#,
        r#"create table documents (
      id int generated always as identity primary key,
      path text not null,
      path_key text not null,
      kind text not null,
      title text not null,
      tags text[] not null default '{}',
      deleted boolean not null default false,
      current_revision_id int,
      search tsvector not null default ''
    )"#,
        r#"create unique index documents_live_path on documents (path_key) where not deleted"#,
        r#"create index documents_search on documents using gin (search)"#,
        r#"create table revisions (
      id int generated always as identity primary key,
      document_id int not null references documents,
      change_id int not null references changes,
      action text not null check (action in ('write', 'delete')),
      path text not null,
      kind text not null,
      title text not null,
      content text not null,
      created_at timestamptz not null default now()
    )"#,
        r#"create index revisions_document on revisions (document_id, id desc)"#,
        r#"create table edits (
      id int generated always as identity primary key,
      change_id int not null references changes,
      action text not null check (action in ('write', 'delete')),
      path text not null,
      new_path text,
      content text,
      base_revision_id int references revisions,
      revision_id int references revisions
    )"#,
        r#"create index edits_change on edits (change_id)"#,
        r#"create table links (
      id int generated always as identity primary key,
      from_id int not null references documents,
      target text not null,
      relation text not null,
      to_id int references documents
    )"#,
        r#"create index links_from on links (from_id)"#,
        r#"create index links_to on links (to_id)"#,
        r#"create table tool_calls (
      id int generated always as identity primary key,
      principal_id int not null references principals,
      tool text not null,
      input text not null,
      failed boolean not null,
      created_at timestamptz not null default now()
    )"#,
    ],
    &[
        r#"create table passages (
      id int generated always as identity primary key,
      document_id int not null references documents,
      revision_id int not null references revisions,
      model text not null,
      text text not null,
      vector bytea not null
    )"#,
        r#"create index passages_document on passages (document_id)"#,
    ],
    &[
        r#"create table closed_folders (
      id int generated always as identity primary key,
      folder text not null,
      folder_key text not null unique
    )"#,
        r#"create table folder_readers (
      folder_id int not null references closed_folders on delete cascade,
      principal_id int not null references principals,
      primary key (folder_id, principal_id)
    )"#,
    ],
    &[
        r#"create table comments (
      id int generated always as identity primary key,
      document_id int not null references documents,
      parent_id int references comments,
      author_id int not null references principals,
      text text not null,
      created_at timestamptz not null default now(),
      resolved_at timestamptz,
      resolved_by int references principals
    )"#,
        r#"create index comments_document on comments (document_id)"#,
        r#"create index comments_parent on comments (parent_id)"#,
    ],
    &[
        r#"alter table principals add column email text unique"#,
        r#"alter table principals add column subject text unique"#,
        r#"create table sessions (
      id int generated always as identity primary key,
      principal_id int not null references principals,
      token_hash text not null unique,
      expires_at timestamptz not null
    )"#,
    ],
    &[r#"alter table principals add column password_hash text"#, r#"create table settings (key text primary key, value text not null)"#],
    &[
        // A person follows a document, or a folder: `concepts/`, and the empty text for the whole wiki.
        r#"create table follows (
      id int generated always as identity primary key,
      principal_id int not null references principals,
      document_id int references documents,
      folder text,
      folder_key text,
      created_at timestamptz not null default now(),
      check ((document_id is null) <> (folder_key is null))
    )"#,
        r#"create unique index follows_document on follows (principal_id, document_id) where document_id is not null"#,
        r#"create unique index follows_folder on follows (principal_id, folder_key) where folder_key is not null"#,
        r#"create table notices (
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
    )"#,
        r#"create index notices_of on notices (principal_id, id desc)"#,
        r#"alter table principals add column mail text not null default 'each' check (mail in ('each', 'off'))"#,
        r#"alter table principals add column language text not null default 'en' check (language in ('en', 'pt'))"#,
        r#"create table resets (
      token_hash text primary key,
      principal_id int not null references principals,
      expires_at timestamptz not null
    )"#,
    ],
    &[
        // An address that the wiki tells when something happens. The secret signs each message.
        r#"create table webhooks (
      id int generated always as identity primary key,
      url text not null,
      secret text not null,
      events text[] not null,
      created_at timestamptz not null default now(),
      last_at timestamptz,
      last_status int,
      last_error text
    )"#,
    ],
    &[
        // What a person highlights in a page, kept by its words and by the words around them.
        r#"create table highlights (
      id int generated always as identity primary key,
      document_id int not null references documents,
      principal_id int not null references principals,
      quote text not null,
      prefix text not null default '',
      suffix text not null default '',
      note text not null default '',
      created_at timestamptz not null default now()
    )"#,
        r#"create index highlights_document on highlights (document_id)"#,
        r#"create index highlights_person on highlights (principal_id)"#,
        // The passage that a conversation is about, on its first comment. Without one it is about the
        // whole document.
        r#"alter table comments add column quote text"#,
        r#"alter table comments add column prefix text"#,
        r#"alter table comments add column suffix text"#,
    ],
    &[
        // The day by which someone reads a page again, from its front matter.
        r#"alter table documents add column review_on date"#,
        // How many times a document was opened on a day. Never who opened it.
        r#"create table reads (
      document_id int not null references documents,
      day date not null,
      views int not null default 0,
      primary key (document_id, day)
    )"#,
        r#"create index reads_day on reads (day)"#,
    ],
    &[
        // The second factor of a person: the key that the authenticator app shares with the wiki. It is
        // on once a code confirmed it, which a new key waits an hour for, and the last step used
        // refuses the same code twice.
        r#"create table second_factors (
      principal_id int primary key references principals,
      secret text not null,
      started_at timestamptz not null default now(),
      confirmed_at timestamptz,
      last_step int
    )"#,
        r#"create table recovery_codes (
      code_hash text primary key,
      principal_id int not null references principals
    )"#,
        r#"create index recovery_codes_of on recovery_codes (principal_id)"#,
        // What a browser holds between the password and the code. It is not a session.
        r#"create table tickets (
      token_hash text primary key,
      principal_id int not null references principals,
      expires_at timestamptz not null,
      forgets_password boolean not null default false
    )"#,
    ],
    &[
        // A document that a person marked, for the list at the top of their sidebar.
        r#"create table favorites (
      principal_id int not null references principals,
      document_id int not null references documents,
      created_at timestamptz not null default now(),
      primary key (principal_id, document_id)
    )"#,
    ],
    &[
        // A group of people and agents, which a rule names as it names one of them.
        r#"create table groups (
      id int generated always as identity primary key,
      name text not null,
      name_key text not null unique
    )"#,
        r#"create table group_members (
      group_id int not null references groups on delete cascade,
      principal_id int not null references principals,
      primary key (group_id, principal_id)
    )"#,
        r#"create index group_members_of on group_members (principal_id)"#,
        // A rule is about a folder or about one document, which it follows when the document moves. It
        // says who reads there (`read`, a closed folder) or who changes there (`write`).
        r#"alter table closed_folders add column mode text not null default 'read' check (mode in ('read', 'write'))"#,
        r#"alter table closed_folders add column document_id int unique references documents"#,
        r#"alter table closed_folders alter column folder drop not null"#,
        r#"alter table closed_folders alter column folder_key drop not null"#,
        r#"alter table closed_folders add constraint closed_folders_about check ((folder_key is null) <> (document_id is null))"#,
        r#"create table folder_groups (
      folder_id int not null references closed_folders on delete cascade,
      group_id int not null references groups on delete cascade,
      primary key (folder_id, group_id)
    )"#,
    ],
    &[
        // What a publication asks by, so that it reads the links and the documents that a change
        // touches and not all of them (`wiki/changes/near.rs`). The key of a text is its letters of
        // ASCII and its digits, without accents, in small letters: two texts that `fold` makes equal
        // have the same key. The last index finds the deleted document whose history a new page at
        // its path continues.
        r#"create index links_target_key on links ((translate(regexp_replace(normalize(target, NFD), '[^abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789]', '', 'g'), 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz')))"#,
        r#"create index documents_title_key on documents ((translate(regexp_replace(normalize(title, NFD), '[^abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789]', '', 'g'), 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz'))) where not deleted"#,
        r#"create index documents_name_key on documents ((translate(regexp_replace(normalize(regexp_replace(path, '^.*/', ''), NFD), '[^abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789]', '', 'g'), 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz'))) where not deleted"#,
        r#"create index revisions_path_key on revisions ((translate(regexp_replace(normalize(path, NFD), '[^abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789]', '', 'g'), 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz')))"#,
        r#"create index documents_gone on documents (path_key, id) where deleted"#,
    ],
    &[
        // Private conversations. The revisions let the server check the reader's access again.
        r#"create table assistant_chats (
      id int generated always as identity primary key,
      principal_id int not null references principals on delete cascade,
      provider text not null,
      scope text not null,
      subject text not null,
      turns jsonb not null,
      revisions int[] not null,
      updated_at timestamptz not null default now()
    )"#,
        "create index assistant_chats_of on assistant_chats (principal_id, updated_at desc)",
    ],
    &[
        // A private slip can also be a review card. Sources and links survive renames.
        r#"create table study_notes (
      id int generated always as identity primary key,
      principal_id int not null references principals on delete cascade,
      document_id int references documents,
      kind text not null check (kind in ('fleeting','literature','permanent')),
      title text not null,
      body text not null,
      question text not null,
      version int not null default 1,
      stage int not null default 0,
      reviews int not null default 0,
      due_at timestamptz,
      updated_at timestamptz not null default now(),
      unique (principal_id, id),
      check ((question = '') = (due_at is null))
    )"#,
        r#"create table study_links (
      principal_id int not null,
      origin int not null,
      target int not null,
      primary key (principal_id, origin, target),
      foreign key (principal_id, origin) references study_notes(principal_id, id) on delete cascade,
      foreign key (principal_id, target) references study_notes(principal_id, id) on delete cascade,
      check (origin <> target)
    )"#,
        "create index study_links_back on study_links (principal_id, target)",
    ],
    &[
        // Notes never enter the wiki document index, history, exports or agent tools.
        r#"create table personal_notes (
      id int generated always as identity primary key,
      author int not null references principals on delete cascade,
      title text not null,
      body text not null,
      topic text not null,
      pinned boolean not null default false,
      audience text not null default 'private' check (audience in ('private','shared','public')),
      version int not null default 1,
      updated_at timestamptz not null default now()
    )"#,
        r#"create table note_readers (
      note int not null references personal_notes on delete cascade,
      reader int not null references principals on delete cascade,
      primary key (note, reader)
    )"#,
        "create index notes_by_author on personal_notes (author, updated_at desc)",
        "create index notes_by_reader on note_readers (reader, note)",
        "create index public_notes on personal_notes (updated_at desc) where audience = 'public'",
    ],
    &[
        r#"create table author_rooms (
      id int generated always as identity primary key,
      document int not null references documents,
      original_path text not null,
      base int not null references revisions,
      creator int not null references principals,
      title text not null,
      draft bytea not null,
      version int not null default 1,
      proposal int unique references changes,
      closed boolean not null default false,
      updated_at timestamptz not null default now()
    )"#,
        r#"create table room_members (
      room int not null references author_rooms on delete cascade,
      member int not null references principals,
      role text not null check (role in ('observer','reviewer','author')),
      primary key (room,member)
    )"#,
        "create index rooms_of on room_members(member,room)",
        r#"create table room_messages (
      id int generated always as identity primary key,
      room int not null references author_rooms on delete cascade,
      author int not null references principals,
      version int not null,
      body text not null,
      target text not null default '',
      resolved boolean not null default false,
      answer text,
      suggestion text,
      outcome text,
      created_at timestamptz not null default now()
    )"#,
        "create index messages_of_room on room_messages(room,id)",
    ],
    &["alter table room_messages add column provider text, add column prior_text text, add column applied_by int references principals"],
];
