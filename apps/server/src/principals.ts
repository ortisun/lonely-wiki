// Who may do what. A person and an agent are both principals, each with its own token, so the
// history always says which one wrote.
import { createHash, randomBytes } from "node:crypto";

import { checkPath, fold } from "@lonely-wiki/core";
import type { Db } from "./db.ts";
import { WikiError } from "./errors.ts";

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

  constructor(db: Db) {
    this.db = db;
  }

  async byToken(token: string): Promise<Principal | null> {
    const [row] = await this.db.query<Principal>(
      `select ${COLUMNS} from principals where token_hash = $1 and revoked_at is null`,
      [hash(token)],
    );
    return row ?? null;
  }

  list() {
    return this.db.query(
      `select ${COLUMNS}, created_at, revoked_at,
        (select max(created_at) from tool_calls where principal_id = principals.id) as last_call
       from principals order by revoked_at nulls first, id`,
    );
  }

  async create(input: { name: string; kind: "person" | "agent"; role: Role; publish_under?: string[] }) {
    const name = input.name.trim();
    if (!name || name.length > 80) throw new WikiError(400, "The name needs 1 to 80 characters.");
    if (input.kind === "agent" && (input.role === "owner" || input.role === "editor")) {
      throw new WikiError(400, "An agent reads or proposes. To let it publish, name the folders where it may.");
    }
    const folders = (input.publish_under ?? []).map(folder);
    const token = newToken();
    const rows = await this.db.query<Principal>(
      `insert into principals (name, kind, role, publish_under, token_hash) values ($1, $2, $3, $4, $5)
       on conflict (name) do nothing returning ${COLUMNS}`,
      [name, input.kind, input.role, folders, hash(token)],
    );
    if (!rows[0]) throw new WikiError(409, `The name ${name} is taken. A name is never reused, because the history shows it.`);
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

  /** The owner on the first run, or a new token for it. Returns null when nothing was asked. */
  async ownerToken(renew: boolean): Promise<string | null> {
    const [owner] = await this.db.query<{ id: number }>("select id from principals where role = 'owner' order by id limit 1");
    if (!owner) return (await this.create({ name: process.env.WIKI_OWNER ?? "owner", kind: "person", role: "owner" })).token;
    if (!renew) return null;
    const token = newToken();
    await this.db.query("update principals set token_hash = $1 where id = $2", [hash(token), owner.id]);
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

function folder(input: string): string {
  const checked = checkPath(`${input.trim().replace(/\/+$/, "")}/x.md`);
  if ("problem" in checked || !input.trim()) throw new WikiError(400, `\`${input}\` is not a folder of the wiki.`);
  return checked.path.slice(0, -"x.md".length);
}
