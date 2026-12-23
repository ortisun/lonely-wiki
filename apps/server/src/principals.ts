// Who may do what. A person and an agent are both principals, each with its own token, so the
// history always says which one wrote.
import { createHash, randomBytes } from "node:crypto";

import { checkPath, fold } from "@lonely-wiki/core";
import type { Db, Queries } from "./db.ts";
import { WikiError } from "./errors.ts";
import { Brake, fingerprint, matches } from "./passwords.ts";

export const ROLES = ["reader", "proposer", "editor", "owner"] as const;
export type Role = (typeof ROLES)[number];

export interface Principal {
  id: number;
  name: string;
  kind: "person" | "agent";
  role: Role;
  /** Folders where a proposer publishes without a review, such as `drafts/`. */
  publish_under: string[];
}

/** Whoever opens a public wiki without signing in. It is nobody in the database, so it writes nothing. */
export const VISITOR: Principal = { id: 0, name: "Visitor", kind: "person", role: "reader", publish_under: [] };

const COLUMNS = "id, name, kind, role, publish_under";
const hash = (token: string): string => createHash("sha256").update(token).digest("hex");
const newToken = (): string => `lw_${randomBytes(32).toString("base64url")}`;

export function atLeast(principal: Principal, role: Role): boolean {
  return ROLES.indexOf(principal.role) >= ROLES.indexOf(role);
}

export function requireRole(principal: Principal, role: Role): void {
  if (!atLeast(principal, role)) {
    throw new WikiError(403, `This needs the role ${role}; ${principal.name} has the role ${principal.role}.`);
  }
}

export class Principals {
  private readonly db: Db;
  private readonly brake = new Brake();
  /** Three addresses by email in a quarter of an hour, for one email. */
  private readonly asked = new Brake(3);

  constructor(db: Db) {
    this.db = db;
  }

  async byToken(token: string): Promise<Principal | null> {
    const [row] = await this.db.query<Principal>(
      `select ${COLUMNS} from principals p where revoked_at is null and (token_hash = $1
         or exists (select 1 from sessions s where s.principal_id = p.id and s.token_hash = $1 and s.expires_at > now()))`,
      [hash(token)],
    );
    return row ?? null;
  }

  /**
   * A session for someone that the identity provider named. The first time, a person is found by
   * the email that the owner gave them; after it by the identity itself, so a new email changes
   * nothing and an email that passes to someone else opens nothing.
   */
  async signIn(who: { subject: string; email: string; name: string; role?: Role | undefined }): Promise<string> {
    return this.db.transaction(async (tx) => {
      let [person] = await tx.query<{ id: number; revoked: boolean }>("select id, revoked_at is not null as revoked from principals where subject = $1", [who.subject]);
      if (!person && who.email) {
        [person] = await tx.query<{ id: number; revoked: boolean }>(
          `update principals set subject = $1 where email = $2 and subject is null and kind = 'person' and revoked_at is null
           returning id, false as revoked`, [who.subject, who.email],
        );
      }
      if (!person && who.role && who.email) {
        // A name is never reused, so the second person with one gets the email beside it.
        for (const name of [who.name.slice(0, 80), `${who.name.slice(0, 40)} (${who.email})`.trim().slice(0, 80)].filter(Boolean)) {
          [person] = await tx.query<{ id: number; revoked: boolean }>(
            `insert into principals (name, kind, role, token_hash, email, subject) values ($1, 'person', $2, $3, $4, $5)
             on conflict do nothing returning id, false as revoked`, [name, who.role, hash(newToken()), who.email, who.subject],
          );
          if (person) break;
        }
      }
      if (!person || person.revoked) {
        throw new WikiError(403, `${who.email || who.name || "This identity"} has no access to this wiki. Ask its owner${who.email ? "" : ", and check that the provider confirms your email"}.`);
      }
      return session(tx, person.id);
    });
  }

  async signInWithPassword(input: { email: string; password: string }): Promise<string> {
    const address = input.email.trim().toLowerCase();
    this.brake.take(address);
    const [person] = await this.db.query<{ id: number; password_hash: string }>(
      "select id, password_hash from principals where email = $1 and kind = 'person' and revoked_at is null and password_hash is not null", [address],
    );
    if (!(await matches(input.password, person?.password_hash)) || !person) throw new WikiError(401, "The email or the password is wrong.");
    this.brake.forget(address);
    return session(this.db, person.id);
  }

  async account(id: number): Promise<{ email: string | null; has_password: boolean; mail: "each" | "off"; language: "en" | "pt" }> {
    const [row] = await this.db.query<{ email: string | null; has_password: boolean; mail: "each" | "off"; language: "en" | "pt" }>(
      "select email, password_hash is not null as has_password, mail, language from principals where id = $1", [id],
    );
    return row ?? { email: null, has_password: false, mail: "off", language: "en" };
  }

  /** Whether the wiki writes to a person about what they follow. Turning it on starts from now. */
  async setMail(user: Principal, mail: "each" | "off"): Promise<void> {
    await this.db.transaction(async (tx) => {
      await tx.query("update principals set mail = $2 where id = $1", [user.id, mail]);
      await tx.query("update notices set mailed_at = now() where principal_id = $1 and mailed_at is null", [user.id]);
    });
  }

  /** The language of the screens of a person, so that a message comes in the same one. */
  async setLanguage(user: Principal, language: "en" | "pt"): Promise<void> {
    await this.db.query("update principals set language = $2 where id = $1", [user.id, language]);
  }

  /** The names of the people with access, in their order. A comment mentions them. */
  async people(): Promise<string[]> {
    const rows = await this.db.query<{ name: string }>("select name from principals where kind = 'person' and revoked_at is null order by lower(name)");
    return rows.map(({ name }) => name);
  }

  /** A person with access and an email, for a message. */
  async reachable(id: number): Promise<{ name: string; email: string; language: "en" | "pt" } | null> {
    const [row] = await this.db.query<{ name: string; email: string; language: "en" | "pt" }>(
      "select name, email, language from principals where id = $1 and kind = 'person' and revoked_at is null and email is not null", [id],
    );
    return row ?? null;
  }

  /**
   * An address that signs in once, within half an hour, for the person of an email. Asking for
   * it changes nothing, or anyone could close the access of another by typing their email.
   */
  async reset(input: string): Promise<{ token: string; name: string; email: string; language: "en" | "pt" } | null> {
    const address = input.trim().toLowerCase();
    try {
      this.asked.take(address);
    } catch {
      return null;
    }
    const [person] = await this.db.query<{ id: number; name: string; email: string; language: "en" | "pt" }>(
      "select id, name, email, language from principals where email = $1 and kind = 'person' and revoked_at is null", [address],
    );
    if (!person) return null;
    const token = newToken();
    await this.db.query("delete from resets where expires_at < now()");
    await this.db.query("insert into resets (token_hash, principal_id, expires_at) values ($1, $2, now() + interval '30 minutes')", [hash(token), person.id]);
    return { token, name: person.name, email: person.email, language: person.language };
  }

  /**
   * Sign in with an address that came by email. It works once. The password is forgotten here,
   * and every other session ends: whoever reads the email of the person is the person.
   */
  async useReset(token: string): Promise<string | null> {
    return this.db.transaction(async (tx) => {
      const [row] = await tx.query<{ principal_id: number }>(
        `delete from resets r using principals p where r.token_hash = $1 and r.expires_at > now()
         and p.id = r.principal_id and p.revoked_at is null returning r.principal_id`, [hash(token)],
      );
      if (!row) return null;
      await tx.query("update principals set password_hash = null where id = $1", [row.principal_id]);
      await tx.query("delete from sessions where principal_id = $1", [row.principal_id]);
      await tx.query("delete from resets where principal_id = $1", [row.principal_id]);
      return session(tx, row.principal_id);
    });
  }

  /**
   * Choose a password, and get a new session. Every other session ends, and so does the address
   * or token that opened the first one: from here on the person signs in with the password.
   * Only the owner gives emails, the owner's own too, since an email says who someone is.
   */
  async setPassword(user: Principal, input: { email?: string | undefined; current?: string | undefined; password: string }): Promise<string> {
    const [row] = await this.db.query<{ email: string | null; password_hash: string | null }>("select email, password_hash from principals where id = $1 and kind = 'person'", [user.id]);
    if (!row) throw new WikiError(403, "Only a person has a password.");
    const key = `account ${user.id}`;
    if (row.password_hash) {
      this.brake.take(key);
      if (!(await matches(input.current ?? "", row.password_hash))) throw new WikiError(403, "The current password is wrong.");
      this.brake.forget(key);
    }
    const address = user.role === "owner" ? email(input.email ?? row.email ?? "") : row.email;
    if (!address) throw new WikiError(409, user.role === "owner" ? "Give the email that you will sign in with." : "Your access has no email yet. Ask the owner of the wiki to give it one.");
    const kept = await fingerprint(input.password);
    await this.release(address);
    return this.db.transaction(async (tx) => {
      const rows = await tx.query(
        `update principals set password_hash = $2, token_hash = $3, subject = case when email = $4 then subject end, email = $4 where id = $1
         and not exists (select 1 from principals o where o.email = $4 and o.id <> $1) returning id`, [user.id, kept, hash(newToken()), address],
      );
      if (!rows.length) throw new WikiError(409, "Another person has this email.");
      await tx.query("delete from sessions where principal_id = $1", [user.id]);
      return session(tx, user.id);
    });
  }

  /** A new address to sign in, for someone who lost the first or forgot the password. */
  async renew(id: number): Promise<string> {
    const token = newToken();
    const rows = await this.db.query(
      "update principals set token_hash = $2, password_hash = null where id = $1 and kind = 'person' and role <> 'owner' and revoked_at is null returning id", [id, hash(token)],
    );
    if (!rows.length) throw new WikiError(404, "There is no such person with access.");
    await this.db.query("delete from sessions where principal_id = $1", [id]);
    return token;
  }

  /** Whether anyone who opens the address reads the wiki, as a visitor. */
  async isPublic(): Promise<boolean> {
    return (await this.db.query("select 1 from settings where key = 'public' and value = 'yes'")).length > 0;
  }

  async setPublic(on: boolean): Promise<void> {
    await this.db.query("insert into settings (key, value) values ('public', $1) on conflict (key) do update set value = excluded.value", [on ? "yes" : "no"]);
  }

  /** A revoked access keeps its email and identity, which stay refused until the owner gives them to someone. */
  private async release(address: string | null): Promise<void> {
    if (address) await this.db.query("update principals set email = null, subject = null where email = $1 and revoked_at is not null", [address]);
  }

  async signOut(token: string): Promise<void> {
    await this.db.query("delete from sessions where token_hash = $1", [hash(token)]);
  }

  /** The email with which a person signs in. A new one also forgets the identity of the old. */
  async setEmail(id: number, input: string): Promise<void> {
    await this.release(email(input));
    const rows = await this.db.query(
      `update principals set email = $2, subject = null where id = $1 and kind = 'person' and revoked_at is null
       and not exists (select 1 from principals o where o.email = $2 and o.id <> $1) returning id`, [id, email(input)],
    );
    if (!rows.length) throw new WikiError(409, "Another person has this email, or this access is not an active person.");
    await this.db.query("delete from sessions where principal_id = $1", [id]);
  }

  list() {
    return this.db.query(
      `select ${COLUMNS}, email, password_hash is not null as has_password, created_at, revoked_at,
        (select max(created_at) from tool_calls where principal_id = principals.id) as last_call
       from principals order by revoked_at nulls first, id`,
    );
  }

  async create(input: { name: string; kind: "person" | "agent"; role: Role; publish_under?: string[]; email?: string | undefined }) {
    const name = input.name.trim();
    if (!name || name.length > 80) throw new WikiError(400, "The name needs 1 to 80 characters.");
    if (input.kind === "agent" && (input.role === "owner" || input.role === "editor")) {
      throw new WikiError(400, "An agent reads or proposes. To let it publish, name the folders where it may.");
    }
    const folders = (input.publish_under ?? []).map(folder);
    const address = input.kind === "person" ? email(input.email ?? "") : null;
    await this.release(address);
    const token = newToken();
    const rows = await this.db.query<Principal>(
      `insert into principals (name, kind, role, publish_under, token_hash, email) values ($1, $2, $3, $4, $5, $6)
       on conflict do nothing returning ${COLUMNS}`,
      [name, input.kind, input.role, folders, hash(token), address],
    );
    if (!rows[0]) throw new WikiError(409, `The name ${name} is taken, or the email is. A name is never reused, because the history shows it.`);
    return { principal: rows[0], token };
  }

  async revoke(id: number): Promise<void> {
    const rows = await this.db.query(
      "update principals set revoked_at = now() where id = $1 and role <> 'owner' and revoked_at is null returning id",
      [id],
    );
    if (!rows.length) throw new WikiError(404, "There is no such active access, or it is the owner's.");
  }

  /** The closed folders that someone does not read, folded. The owner reads everything. */
  async hidden(principal: Principal): Promise<string[]> {
    if (principal.role === "owner") return [];
    return (await this.db.query<{ folder_key: string }>(
      `select folder_key from closed_folders f
       where not exists (select 1 from folder_readers r where r.folder_id = f.id and r.principal_id = $1)`, [principal.id],
    )).map((one) => one.folder_key);
  }

  closed() {
    return this.db.query<{ id: number; folder: string; readers: number[] }>(
      `select id, folder, array(select principal_id from folder_readers where folder_id = f.id order by 1) as readers
       from closed_folders f order by folder_key`,
    );
  }

  /** Close a folder to everyone but the owner and some readers, or change who they are. */
  async close(input: string, readers: readonly number[]): Promise<void> {
    const path = folder(input);
    await this.db.transaction(async (tx) => {
      const [row] = await tx.query<{ id: number }>(
        "insert into closed_folders (folder, folder_key) values ($1, $2) on conflict (folder_key) do update set folder = closed_folders.folder returning id",
        [path, fold(path)],
      );
      await tx.query("delete from folder_readers where folder_id = $1", [row?.id]);
      await tx.query("insert into folder_readers (folder_id, principal_id) select $1, id from principals where id = any($2) and revoked_at is null", [row?.id, readers]);
    });
  }

  async open(id: number): Promise<void> {
    const rows = await this.db.query("delete from closed_folders where id = $1 returning id", [id]);
    if (!rows.length) throw new WikiError(404, "This folder is not closed.");
  }

  /** The owner on the first run, or a new token for one who lost the password. Returns null when nothing was asked. */
  async ownerToken(renew: boolean): Promise<string | null> {
    const [owner] = await this.db.query<{ id: number }>("select id from principals where role = 'owner' order by id limit 1");
    if (!owner) return (await this.create({ name: process.env.WIKI_OWNER ?? "owner", kind: "person", role: "owner" })).token;
    if (!renew) return null;
    const token = newToken();
    await this.db.query("update principals set token_hash = $1, password_hash = null where id = $2", [hash(token), owner.id]);
    await this.db.query("delete from sessions where principal_id = $1", [owner.id]);
    return token;
  }

  async log(principal: Principal, tool: string, input: unknown, failed: boolean): Promise<void> {
    await this.db.query("insert into tool_calls (principal_id, tool, input, failed) values ($1, $2, $3, $4)", [
      principal.id, tool, JSON.stringify(input ?? {}).slice(0, 500), failed,
    ]);
  }

  calls() {
    return this.db.query(
      `select c.id, p.name, c.tool, c.input, c.failed, c.created_at
       from tool_calls c join principals p on p.id = c.principal_id order by c.id desc limit 100`,
    );
  }
}

async function session(db: Queries, id: number): Promise<string> {
  const token = newToken();
  await db.query("delete from sessions where expires_at < now()");
  await db.query("insert into sessions (principal_id, token_hash, expires_at) values ($1, $2, now() + interval '30 days')", [id, hash(token)]);
  return token;
}

function email(input: string): string | null {
  const address = input.trim().toLowerCase();
  if (!address) return null;
  if (address.length > 254 || !/^[^\s@]+@[^\s@]+$/.test(address)) throw new WikiError(400, `\`${input}\` is not an email.`);
  return address;
}

function folder(input: string): string {
  const checked = checkPath(`${input.trim().replace(/\/+$/, "")}/x.md`);
  if ("problem" in checked || !input.trim()) throw new WikiError(400, `\`${input}\` is not a folder of the wiki.`);
  return checked.path.slice(0, -"x.md".length);
}
