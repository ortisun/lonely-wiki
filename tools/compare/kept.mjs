// What a server kept in its database, for the files of tools/compare/requests whose module
// answers nothing of what it keeps: `reads` counts and tells no number at an address of its
// own, and `settings` keeps its menu as a text that only `/api/me` shows whole.
//
// compare.mjs gives each server a database of its own, named `lw_compare_<side>_<pid>`, and
// drops it before the other server starts. So while a file of requests runs, one of the two
// exists, and it is the database of the server that is asked.
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "../..");

/** The rows that a statement answers in the database of the server that is asked now. */
export async function kept(sql) {
  const admin = process.env.TEST_DATABASE_URL || execFileSync(join(root, "tools/test-db.sh"), { encoding: "utf8" }).trim();
  const { Client } = createRequire(join(root, "apps/server/package.json"))("pg");
  const run = async (address, text, values) => {
    const client = new Client({ connectionString: address });
    await client.connect();
    try {
      return (await client.query(text, values)).rows;
    } finally {
      await client.end();
    }
  };
  const names = [`lw_compare_node_${process.pid}`, `lw_compare_rust_${process.pid}`];
  const found = await run(admin, "select datname from pg_database where datname = any($1)", [names]);
  if (found.length !== 1) throw new Error(`One database of ${names.join(" and ")} is expected, and ${found.length} exist.`);
  const address = new URL(admin);
  address.pathname = `/${found[0].datname}`;
  return run(address.href, sql);
}
