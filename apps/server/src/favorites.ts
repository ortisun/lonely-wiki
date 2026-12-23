// The documents that a person marked as favorites, for the list at the top of their sidebar.
// A favorite is a mark of one person on one document. Visitors and agents have none.
import type { Db, Row } from "./db.ts";
import { WikiError } from "./errors.ts";
import type { Principal } from "./principals.ts";
import type { View } from "./view.ts";

export class Favorites {
  private readonly db: Db;

  constructor(db: Db) {
    this.db = db;
  }

  /**
   * The numbers of the favorite documents of a person. One that was deleted, or that is now in
   * a folder closed to the person, is left out, and comes back if it does.
   */
  async of(user: Principal, view: View): Promise<number[]> {
    const rows = await this.db.query<{ id: number; path: string }>(
      `select d.id, d.path from favorites f join documents d on d.id = f.document_id
       where f.principal_id = $1 and not d.deleted order by d.id`, [user.id],
    );
    return rows.filter(({ path }) => view.sees(path)).map(({ id }) => id);
  }

  /** Mark a document that the person reads, or take the mark away. */
  async set(user: Principal, document: Row, on: boolean): Promise<void> {
    if (!on) {
      await this.db.query("delete from favorites where principal_id = $1 and document_id = $2", [user.id, document.id]);
      return;
    }
    if (document.deleted) throw new WikiError(409, `\`${document.path}\` was deleted. Restore it from its history first.`);
    await this.db.query("insert into favorites (principal_id, document_id) values ($1, $2) on conflict do nothing", [user.id, document.id]);
  }
}
