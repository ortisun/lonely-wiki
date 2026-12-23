// Who may do what. A person and an agent are both principals, each with its own token, so the
// history always says which one wrote.
import { createHash, randomBytes } from "node:crypto";

import { checkPath, fold, kindOf } from "@lonely-wiki/core";
import type { Db, Queries } from "./db.ts";
import { WikiError } from "./errors.ts";
import { Brake, fingerprint, matches } from "./passwords.ts";
import { base32, fromBase32, newRecoveryCodes, newSecret, otpauth, qr, stepOfCode, typed } from "./second-factor.ts";

export const ROLES = ["reader", "proposer", "editor", "owner"] as const;
export type Role = (typeof ROLES)[number];

export interface Principal {
  id: number;
  name: string;
  kind: "person" | "agent";
  role: Role;
  /** Folders where a proposer publishes without a review, such as `drafts/`. */
  publish_under: string[];
  /**
   * What only some people change, and this one is not among them: folders, which end in `/`,
   * and documents, folded. There a change of theirs is a proposal, whatever their role.
   */
  protected: string[];
}

/** Whether a rule is about a path. A rule that ends in `/` is about a folder, another about one document. */
export const covers = (rule: string, key: string): boolean => (rule.endsWith("/") ? key.startsWith(rule) : key === rule);

/** The cookie that holds the session of a person. */
export const SESSION_COOKIE = "lonely_wiki";

/** Whoever opens a public wiki without signing in. It is nobody in the database, so it writes nothing. */
export const VISITOR: Principal = { id: 0, name: "Visitor", kind: "person", role: "reader", publish_under: [], protected: [] };

/** Whether a rule `f` names someone, by themselves or by a group that they are in. */
const named = (id: string): string => `(exists (select 1 from folder_readers r where r.folder_id = f.id and r.principal_id = ${id})
  or exists (select 1 from folder_groups fg join group_members m on m.group_id = fg.group_id where fg.folder_id = f.id and m.principal_id = ${id}))`;
/** What a rule is about, folded: its folder, or where its document is now. */
const ABOUT = "coalesce(d.path_key, f.folder_key)";
const RULES = "closed_folders f left join documents d on d.id = f.document_id";
const columns = (table: string): string => `${table}.id, ${table}.name, ${table}.kind, ${table}.role, ${table}.publish_under,
  case when ${table}.role = 'owner' then '{}'::text[] else array(select ${ABOUT} from ${RULES} where f.mode = 'write' and not ${named(`${table}.id`)}) end as protected`;
const COLUMNS = columns("principals");
const hash = (token: string): string => createHash("sha256").update(token).digest("hex");
const newToken = (): string => `lw_${randomBytes(32).toString("base64url")}`;

/**
 * What a sign-in gives: a session, or, for someone with a second factor, a ticket that only the
 * code turns into one.
 */
export type Entry = { session: string } | { ticket: string };

const WRONG_CODE = "This code is wrong. Type the six digits that the app shows now, or one of your recovery codes.";
const TOO_LATE = "The sign-in took too long. Start again with your email and password.";
const NO_KEY = "No key waits for a code, or it waited for more than an hour. Start turning the second factor on again.";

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
  private readonly now: () => number;
  private readonly brake: Brake;
  /** Three addresses by email in a quarter of an hour, for one email. */
  private readonly asked: Brake;
  /** Wrong codes of the second factor, counted for each person as wrong passwords are. */
  private readonly codes: Brake;

  /** `now` is the clock that the codes of the second factor and the brakes read. A test gives its own. */
  constructor(db: Db, now: () => number = Date.now) {
    this.db = db;
    this.now = now;
    this.brake = new Brake(10, now);
    this.asked = new Brake(3, now);
    this.codes = new Brake(10, now, "Too many wrong codes for this account.");
  }

  async byToken(token: string): Promise<Principal | null> {
    const [row] = await this.db.query<Principal>(
      `select ${columns("p")} from principals p where revoked_at is null and (token_hash = $1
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

  /** The first step for someone with a second factor, and the whole sign-in for anyone else. */
  async signInWithPassword(input: { email: string; password: string }): Promise<Entry> {
    const address = input.email.trim().toLowerCase();
    this.brake.take(address);
    const [person] = await this.db.query<{ id: number; password_hash: string }>(
      "select id, password_hash from principals where email = $1 and kind = 'person' and revoked_at is null and password_hash is not null", [address],
    );
    if (!(await matches(input.password, person?.password_hash)) || !person) throw new WikiError(401, "The email or the password is wrong.");
    this.brake.forget(address);
    return enter(this.db, person.id);
  }

  /**
   * The second step of a sign-in: the code of the app, or a recovery code, for the ticket that
   * the first step gave. The ticket is spent with the code, so it makes one session.
   */
  async signInWithCode(ticket: string, code: string): Promise<string> {
    const [waiting] = await this.db.query<{ principal_id: number; forgets_password: boolean }>(
      `select t.principal_id, t.forgets_password from tickets t join principals p on p.id = t.principal_id
       where t.token_hash = $1 and t.expires_at > now() and p.revoked_at is null`, [hash(ticket)],
    );
    if (!waiting) throw new WikiError(401, TOO_LATE);
    await this.checkCode(waiting.principal_id, code, 401);
    return this.db.transaction(async (tx) => {
      const spent = await tx.query("delete from tickets where token_hash = $1 returning principal_id", [hash(ticket)]);
      if (!spent.length) throw new WikiError(401, TOO_LATE);
      // The ticket came from the address for a forgotten password, and now it is the person.
      if (waiting.forgets_password) await forgetPassword(tx, waiting.principal_id);
      return session(tx, waiting.principal_id);
    });
  }

  /**
   * Whether this is the code that the app shows now, or a recovery code that was not used. A
   * wrong one counts for the person as a wrong password does, wherever it is typed, so six
   * digits are not guessed. A right one is spent: the step of a code is remembered, and a
   * recovery code is deleted.
   */
  private async checkCode(id: number, code: string, status: 401 | 403): Promise<void> {
    const [factor] = await this.db.query<{ secret: string }>("select secret from second_factors where principal_id = $1 and confirmed_at is not null", [id]);
    if (!factor) throw new WikiError(409, "The second factor is not on.");
    const key = String(id);
    this.codes.take(key);
    const what = typed(code);
    if ("app" in what) {
      const step = stepOfCode(fromBase32(factor.secret), what.app, this.now());
      if (step === null) throw new WikiError(status, WRONG_CODE);
      // Written only when the step is later than the last one, so one code never passes twice, even at the same moment.
      const later = await this.db.query(
        "update second_factors set last_step = $2 where principal_id = $1 and confirmed_at is not null and coalesce(last_step, 0) < $2 returning principal_id", [id, step],
      );
      if (!later.length) throw new WikiError(status, "This code was used already. Wait for the app to show the next one.");
    } else {
      const used = await this.db.query("delete from recovery_codes where principal_id = $1 and code_hash = $2 returning principal_id", [id, hash(what.recovery)]);
      if (!used.length) throw new WikiError(status, WRONG_CODE);
    }
    this.codes.forget(key);
  }

  /** A person who typed their password again: an open session is not enough to change how the account is protected. */
  private async withPassword(user: Principal, current: string, needed: boolean): Promise<{ email: string | null }> {
    const [row] = await this.db.query<{ email: string | null; password_hash: string | null }>("select email, password_hash from principals where id = $1 and kind = 'person'", [user.id]);
    if (!row) throw new WikiError(403, "Only a person has a second factor.");
    if (!row.password_hash && needed) throw new WikiError(409, "Choose a password first. The second factor is asked after it.");
    if (row.password_hash) {
      const key = `account ${user.id}`;
      this.brake.take(key);
      if (!(await matches(current, row.password_hash))) throw new WikiError(403, "The current password is wrong.");
      this.brake.forget(key);
    }
    return { email: row.email };
  }

  /**
   * Start turning the second factor on: a new key, as text and as the QR code that an app
   * reads. Nothing is on until `confirmSecondFactor` gets a code, since the app may never have
   * read it. The key waits an hour for that code, so one that was left behind confirms nothing
   * later. `issuer` is the name of the wiki in the app, its address.
   */
  async startSecondFactor(user: Principal, input: { current: string; issuer: string }): Promise<{ secret: string; uri: string; qr: string[] }> {
    const { email } = await this.withPassword(user, input.current, true);
    const secret = newSecret();
    const kept = await this.db.query(
      `insert into second_factors (principal_id, secret) values ($1, $2)
       on conflict (principal_id) do update set secret = excluded.secret, started_at = now(), last_step = null where second_factors.confirmed_at is null
       returning principal_id`, [user.id, base32(secret)],
    );
    if (!kept.length) throw new WikiError(409, "The second factor is already on. To use another app, turn it off first.");
    const uri = otpauth(secret, email ?? user.name, input.issuer);
    return { secret: base32(secret), uri, qr: qr(uri) };
  }

  /** Turn the second factor on with a code of the app, and get the recovery codes, which are shown once. */
  async confirmSecondFactor(user: Principal, code: string): Promise<string[]> {
    const [pending] = await this.db.query<{ secret: string }>(
      "select secret from second_factors where principal_id = $1 and confirmed_at is null and started_at > now() - interval '1 hour'", [user.id],
    );
    if (!pending) throw new WikiError(409, NO_KEY);
    const key = String(user.id);
    this.codes.take(key);
    const what = typed(code);
    const step = "app" in what ? stepOfCode(fromBase32(pending.secret), what.app, this.now()) : null;
    if (step === null) throw new WikiError(403, "This code is wrong. Type the six digits that the app shows now. If it fails again, check that the clock of the phone is right.");
    this.codes.forget(key);
    const codes = newRecoveryCodes();
    await this.db.transaction(async (tx) => {
      // The step of this code is the last one used, so it does not sign in afterwards.
      const on = await tx.query("update second_factors set confirmed_at = now(), last_step = $2 where principal_id = $1 and confirmed_at is null and secret = $3 returning principal_id", [user.id, step, pending.secret]);
      if (!on.length) throw new WikiError(409, NO_KEY);
      await keepRecoveryCodes(tx, user.id, codes);
    });
    return codes;
  }

  /** Turn the second factor off: the password, when there is one, and a code. */
  async turnOffSecondFactor(user: Principal, input: { current?: string | undefined; code: string }): Promise<void> {
    await this.withPassword(user, input.current ?? "", false);
    await this.checkCode(user.id, input.code, 403);
    await this.db.transaction((tx) => dropSecondFactor(tx, user.id));
  }

  /** Ten new recovery codes, for a code. The ones of before stop working. */
  async renewRecoveryCodes(user: Principal, code: string): Promise<string[]> {
    await this.checkCode(user.id, code, 403);
    const codes = newRecoveryCodes();
    await this.db.transaction((tx) => keepRecoveryCodes(tx, user.id, codes));
    return codes;
  }

  async account(id: number): Promise<Account> {
    const [row] = await this.db.query<Account>(
      `select email, password_hash is not null as has_password, mail, language, ${HAS_FACTOR} as second_factor,
        (select count(*)::int from recovery_codes r where r.principal_id = principals.id) as recovery_codes
       from principals where id = $1`, [id],
    );
    return row ?? { email: null, has_password: false, mail: "off", language: "en", second_factor: false, recovery_codes: 0 };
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
   * and every other session ends: whoever reads the email of the person is the person. With a
   * second factor that is not enough, so the address gives a ticket and nothing changes before
   * the code is right.
   */
  async useReset(token: string): Promise<Entry | null> {
    return this.db.transaction(async (tx) => {
      const [row] = await tx.query<{ principal_id: number }>(
        `delete from resets r using principals p where r.token_hash = $1 and r.expires_at > now()
         and p.id = r.principal_id and p.revoked_at is null returning r.principal_id`, [hash(token)],
      );
      if (!row) return null;
      const entry = await enter(tx, row.principal_id, true);
      if ("session" in entry) await forgetPassword(tx, row.principal_id, entry.session);
      return entry;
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
      await signOut(tx, user.id);
      return session(tx, user.id);
    });
  }

  /**
   * A new address to sign in, for someone who lost the first, forgot the password or lost the
   * phone. The second factor goes off with the password: the owner vouches for the person.
   */
  async renew(id: number): Promise<string> {
    const token = newToken();
    const rows = await this.db.query(
      "update principals set token_hash = $2, password_hash = null where id = $1 and kind = 'person' and role <> 'owner' and revoked_at is null returning id", [id, hash(token)],
    );
    if (!rows.length) throw new WikiError(404, "There is no such person with access.");
    await dropSecondFactor(this.db, id);
    await signOut(this.db, id);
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
    await signOut(this.db, id);
  }

  list() {
    return this.db.query(
      `select ${COLUMNS}, email, password_hash is not null as has_password, ${HAS_FACTOR} as second_factor, created_at, revoked_at,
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

  /**
   * The closed folders and the closed pages that someone does not read, folded: a folder ends
   * in `/`, and a page is where it is now. The owner reads everything. Someone reads what a
   * rule closes when it names them or a group that they are in.
   */
  async hidden(principal: Principal): Promise<string[]> {
    if (principal.role === "owner") return [];
    return (await this.db.query<{ key: string }>(
      `select ${ABOUT} as key from ${RULES} where f.mode = 'read' and not ${named("$1")}`, [principal.id],
    )).map((one) => one.key);
  }

  /** The rules: each folder or page that only some read (`read`) or only some change (`write`). */
  closed() {
    return this.db.query<Rule>(
      `select f.id, coalesce(d.path, f.folder) as path, f.document_id is not null as page, f.mode,
        array(select principal_id from folder_readers where folder_id = f.id order by 1) as readers,
        array(select group_id from folder_groups where folder_id = f.id order by 1) as groups
       from ${RULES} order by ${ABOUT}`,
    );
  }

  /**
   * Close a folder or one page to everyone but the owner and whom the rule names, or let only
   * them change it, or change who they are. A path that names a document of the wiki is a rule
   * for that page, which follows it when it moves. A path has one rule.
   */
  async close(input: string, readers: readonly number[], groups: readonly number[] = [], mode: Rule["mode"] = "read"): Promise<void> {
    const about = await this.about(input);
    await this.db.transaction(async (tx) => {
      const [row] = "document" in about
        ? await tx.query<{ id: number }>(
          "insert into closed_folders (document_id, mode) values ($1, $2) on conflict (document_id) do update set mode = excluded.mode returning id", [about.document, mode])
        : await tx.query<{ id: number }>(
          "insert into closed_folders (folder, folder_key, mode) values ($1, $2, $3) on conflict (folder_key) do update set mode = excluded.mode returning id",
          [about.folder, fold(about.folder), mode]);
      await tx.query("delete from folder_readers where folder_id = $1", [row?.id]);
      await tx.query("insert into folder_readers (folder_id, principal_id) select $1, id from principals where id = any($2) and revoked_at is null", [row?.id, readers]);
      await tx.query("delete from folder_groups where folder_id = $1", [row?.id]);
      await tx.query("insert into folder_groups (folder_id, group_id) select $1, id from groups where id = any($2)", [row?.id, groups]);
    });
  }

  /** What a path names for a rule: a document that the wiki has, or a folder. */
  private async about(input: string): Promise<{ document: number } | { folder: string }> {
    const path = input.trim().replace(/^\/+/, "");
    const [document] = await this.db.query<{ id: number }>("select id from documents where path_key = $1 and not deleted", [fold(path)]);
    if (document) return { document: document.id };
    if (kindOf(path)) throw new WikiError(404, `The wiki has no document \`${path}\`. A rule is for a document that exists, or for a folder.`);
    return { folder: folder(input) };
  }

  async open(id: number): Promise<void> {
    const rows = await this.db.query("delete from closed_folders where id = $1 returning id", [id]);
    if (!rows.length) throw new WikiError(404, "There is no such rule.");
  }

  /** Whether a rule closes a path to some readers, and whether one lets only some change it. */
  async limits(path: string): Promise<{ read: boolean; write: boolean }> {
    const rows = await this.db.query<{ mode: Rule["mode"]; key: string }>(`select f.mode, ${ABOUT} as key from ${RULES}`);
    const under = rows.filter((one) => covers(one.key, fold(path)));
    return { read: under.some((one) => one.mode === "read"), write: under.some((one) => one.mode === "write") };
  }

  /** The groups, each with its members. */
  groups() {
    return this.db.query<{ id: number; name: string; members: number[] }>(
      "select g.id, g.name, array(select principal_id from group_members where group_id = g.id order by 1) as members from groups g order by g.name_key",
    );
  }

  /** A new group, or with an `id` another name and other members for one. A name is of one group. */
  async keepGroup(input: { id?: number | undefined; name: string; members: readonly number[] }): Promise<{ id: number }> {
    const name = input.name.trim();
    if (!name || name.length > 80) throw new WikiError(400, "The name of a group needs 1 to 80 characters.");
    return this.db.transaction(async (tx) => {
      const [row] = input.id === undefined
        ? await tx.query<{ id: number }>("insert into groups (name, name_key) values ($1, $2) on conflict do nothing returning id", [name, fold(name)])
        : await tx.query<{ id: number }>(
          "update groups set name = $2, name_key = $3 where id = $1 and not exists (select 1 from groups o where o.name_key = $3 and o.id <> $1) returning id", [input.id, name, fold(name)]);
      if (!row && input.id !== undefined && !(await tx.query("select 1 from groups where id = $1", [input.id])).length) throw new WikiError(404, "There is no such group.");
      if (!row) throw new WikiError(409, `Another group is named ${name}.`);
      await tx.query("delete from group_members where group_id = $1", [row.id]);
      await tx.query("insert into group_members (group_id, principal_id) select $1, id from principals where id = any($2) and revoked_at is null", [row.id, input.members]);
      return row;
    });
  }

  /** Remove a group. The rules that named it stay, without it, so nothing opens. */
  async removeGroup(id: number): Promise<void> {
    const rows = await this.db.query("delete from groups where id = $1 returning id", [id]);
    if (!rows.length) throw new WikiError(404, "There is no such group.");
  }

  /**
   * The owner on the first run, or a new token for one who lost the password or the phone: the
   * second factor goes off too, since whoever runs the server is the owner. Returns null when
   * nothing was asked.
   */
  async ownerToken(renew: boolean): Promise<string | null> {
    const [owner] = await this.db.query<{ id: number }>("select id from principals where role = 'owner' order by id limit 1");
    if (!owner) return (await this.create({ name: process.env.WIKI_OWNER ?? "owner", kind: "person", role: "owner" })).token;
    if (!renew) return null;
    const token = newToken();
    await this.db.query("update principals set token_hash = $1, password_hash = null where id = $2", [hash(token), owner.id]);
    await dropSecondFactor(this.db, owner.id);
    await signOut(this.db, owner.id);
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

/** A rule of access: who reads, or who changes, a folder or one page. */
export interface Rule {
  id: number;
  /** The folder, which ends in `/`, or the path of the page as it is now. */
  path: string;
  /** Whether the rule is about one page, which it follows when the page moves. */
  page: boolean;
  /** `read`: only the named read it. `write`: everyone reads it, and only the named change it. */
  mode: "read" | "write";
  readers: number[];
  groups: number[];
}

/** What a person sees of their own account. */
export interface Account {
  email: string | null;
  has_password: boolean;
  mail: "each" | "off";
  language: "en" | "pt";
  /** Whether the wiki asks for a code after the password. */
  second_factor: boolean;
  /** How many recovery codes were not used. */
  recovery_codes: number;
}

/** Whether a row of `principals` has a second factor that a code confirmed. */
const HAS_FACTOR = "exists (select 1 from second_factors f where f.principal_id = principals.id and f.confirmed_at is not null)";

/**
 * What someone gets once the first proof is right: a session, or with a second factor a ticket
 * for the code. The ticket lasts five minutes, the database keeps its fingerprint, and it is in
 * a table that no other question reads, so it opens nothing but the step of the code.
 */
async function enter(db: Queries, id: number, forgetsPassword = false): Promise<Entry> {
  const [factor] = await db.query("select 1 from second_factors where principal_id = $1 and confirmed_at is not null", [id]);
  if (!factor) return { session: await session(db, id) };
  const ticket = `lwt_${randomBytes(32).toString("base64url")}`;
  await db.query("delete from tickets where expires_at < now()");
  await db.query("insert into tickets (token_hash, principal_id, expires_at, forgets_password) values ($1, $2, now() + interval '5 minutes', $3)", [hash(ticket), id, forgetsPassword]);
  return { ticket };
}

/** End every session of someone, and every sign-in of theirs that waits for a code. */
async function signOut(db: Queries, id: number): Promise<void> {
  await db.query("delete from sessions where principal_id = $1", [id]);
  await db.query("delete from tickets where principal_id = $1", [id]);
}

/** What the address for a forgotten password does: no password, no other session, no other such address. */
async function forgetPassword(db: Queries, id: number, keep = ""): Promise<void> {
  await db.query("update principals set password_hash = null where id = $1", [id]);
  await db.query("delete from sessions where principal_id = $1 and token_hash <> $2", [id, hash(keep)]);
  await db.query("delete from tickets where principal_id = $1", [id]);
  await db.query("delete from resets where principal_id = $1", [id]);
}

async function dropSecondFactor(db: Queries, id: number): Promise<void> {
  await db.query("delete from recovery_codes where principal_id = $1", [id]);
  await db.query("delete from second_factors where principal_id = $1", [id]);
  await db.query("delete from tickets where principal_id = $1", [id]);
}

/** Only the fingerprints of the recovery codes are kept. The ones of before are gone. */
async function keepRecoveryCodes(db: Queries, id: number, codes: readonly string[]): Promise<void> {
  await db.query("delete from recovery_codes where principal_id = $1", [id]);
  await db.query("insert into recovery_codes (code_hash, principal_id) select unnest($2::text[]), $1", [id, codes.map((code) => hash(code.replaceAll("-", "")))]);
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
