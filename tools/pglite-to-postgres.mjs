// Copies a wiki that the Node server kept in PGlite, in a folder such as data/example/db or
// data/db, into a PostgreSQL database that holds nothing, for the Rust server to open.
//
//   DATABASE_URL=postgres://wiki:password@127.0.0.1:5432/wiki node tools/pglite-to-postgres.mjs data/db
//   tools/local-db.sh example node tools/pglite-to-postgres.mjs data/example/db
//
// What it does, in order:
//
// 1.  It copies the folder to a folder of temporary files and opens the copy. The folder itself
//     is never opened and never written, so a Node server that still runs on it is not
//     disturbed. Stop that server first all the same: the tool refuses a folder that changed
//     while it was copied, since such a copy may lack the last words.
// 2.  It refuses a database that holds a row in any table. It never deletes or replaces.
// 3.  It makes the tables in the database with the migrations of the Node server, which are
//     those of the Rust server, and brings the copy of the folder to the same migration.
// 4.  In one transaction it copies every table, the tables that others refer to first, each
//     value as PostgreSQL writes it and the bytes of a file as bytes, and sets each identity
//     to go on from where it was, never before the highest number in its table.
// 5.  It counts the rows of each table and computes a checksum of them in both, and compares.
//     When one differs nothing is kept: the transaction is taken back.
//
// It prints the tables with their rows, and never the address of the database. It needs the
// packages of apps/server (PGlite and pg), so it lives as long as the Node server does.
import { cpSync, existsSync, lstatSync, mkdtempSync, readdirSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

import { openDb } from "../apps/server/src/db.ts";

const require = createRequire(new URL("../apps/server/package.json", import.meta.url));
const { PGlite } = require("@electric-sql/pglite");
const pg = require("pg");

/** An error that is said in one sentence, without a stack. */
export class Refused extends Error {}

/** A name of a table or of a column, quoted for a statement. */
const quoted = (name) => `"${name.replaceAll('"', '""')}"`;

/** Every file of a folder with its size and the moment it was last written. */
function listing(folder, under = "") {
  const found = [];
  for (const name of readdirSync(join(folder, under)).sort()) {
    const path = join(under, name);
    const stat = lstatSync(join(folder, path));
    if (stat.isDirectory()) found.push(...listing(folder, path));
    else found.push(`${path} ${stat.size} ${stat.mtimeMs}`);
  }
  return found;
}

/** The same settings in both, so that a moment, a number and a list are written the same. */
const SETTINGS = ["set timezone = 'UTC'", "set datestyle = 'ISO, MDY'", "set intervalstyle = 'postgres'", "set extra_float_digits = 1", "set bytea_output = 'hex'"];

/** The tables of the schema `public`, with the columns that are kept and not computed. */
async function tables(ask) {
  const found = new Map();
  const columns = await ask(
    `select c.relname as "table", a.attname as "column", format_type(a.atttypid, a.atttypmod) as "type",
            a.attgenerated::text as generated, a.attidentity::text as "identity"
       from pg_class c join pg_attribute a on a.attrelid = c.oid
      where c.relnamespace = 'public'::regnamespace and c.relkind = 'r' and a.attnum > 0 and not a.attisdropped
      order by c.relname, a.attnum`,
  );
  for (const { table, column, type, generated, identity } of columns) {
    if (!found.has(table)) found.set(table, { name: table, columns: [], computed: [], key: [], after: new Set() });
    if (generated) found.get(table).computed.push(column);
    else found.get(table).columns.push({ name: column, type, identity: identity !== "" });
  }
  const keys = await ask(
    `select c.relname as "table", a.attname as "column"
       from pg_index i join pg_class c on c.oid = i.indrelid join pg_attribute a on a.attrelid = c.oid and a.attnum = any (i.indkey)
      where c.relnamespace = 'public'::regnamespace and i.indisprimary
      order by c.relname, array_position(i.indkey::int[], a.attnum::int)`,
  );
  for (const { table, column } of keys) found.get(table)?.key.push(column);
  const references = await ask(
    `select child.relname as child, parent.relname as parent
       from pg_constraint k join pg_class child on child.oid = k.conrelid join pg_class parent on parent.oid = k.confrelid
      where k.contype = 'f' and k.connamespace = 'public'::regnamespace`,
  );
  // A table that refers to itself is copied in the order of its key: a row refers to an older one.
  for (const { child, parent } of references) if (child !== parent) found.get(child)?.after.add(parent);
  return found;
}

/** The tables in an order in which each comes after those it refers to. */
export function ordered(found) {
  const [order, placed] = [[], new Set()];
  while (order.length < found.size) {
    const next = [...found.values()].filter((table) => !placed.has(table.name) && [...table.after].every((name) => placed.has(name)));
    if (!next.length) {
      const left = [...found.keys()].filter((name) => !placed.has(name));
      throw new Refused(`These tables refer to each other in a circle, so no order copies them: ${left.join(", ")}.`);
    }
    for (const table of next.sort((a, b) => a.name.localeCompare(b.name))) {
      order.push(table);
      placed.add(table.name);
    }
  }
  return order;
}

/** The statement that counts the rows of a table and computes one checksum of all of them. */
function checksum(table) {
  const values = table.columns.map(({ name, type }) => `coalesce(${type === "bytea" ? `md5(${quoted(name)})` : `${quoted(name)}::text`}, chr(1))`);
  return `select count(*)::text as rows, coalesce(md5(string_agg(row, '' order by row)), '') as sum
            from (select md5(concat_ws(chr(31), ${values.join(", ")})) as row from ${quoted(table.name)}) each`;
}

/**
 * Copies the wiki of a PGlite folder into the database at `url`, and answers the tables with
 * the rows of each. `say` is told what happens.
 */
export async function copy(folder, url, say = () => {}) {
  folder = resolve(folder);
  if (!existsSync(join(folder, "PG_VERSION"))) throw new Refused(`${folder} is not a folder of PGlite: it has no file PG_VERSION. The Node server keeps one in data/db, and the example in data/example/db.`);
  if (!url) throw new Refused("DATABASE_URL is not set. Name the PostgreSQL database that the wiki is copied into: one that holds nothing.");

  // The database first: nothing is copied when it is not empty.
  let target;
  try {
    target = new pg.Client({ connectionString: url });
    await target.connect();
  } catch (error) {
    // The message of the driver names the host and the user, and never the password.
    throw new Refused(`The database of DATABASE_URL does not answer: ${String(error.message).replaceAll(url, "DATABASE_URL")}`);
  }
  const scratch = mkdtempSync(join(tmpdir(), "lonely-wiki-pglite-"));
  let source;
  try {
    const there = await target.query("select relname from pg_class where relnamespace = 'public'::regnamespace and relkind = 'r' order by relname");
    const held = [];
    for (const { relname } of there.rows) {
      if (relname === "migrations") continue;
      if ((await target.query(`select 1 from ${quoted(relname)} limit 1`)).rowCount) held.push(relname);
    }
    if (held.length) throw new Refused(`The database of DATABASE_URL is not empty: it has rows in ${held.join(", ")}. This tool writes only into a database that holds nothing, and deletes nothing. Make a new database for the copy.`);

    // The folder is copied and the copy is opened: a server that runs on the folder keeps it.
    const before = listing(folder).join("\n");
    const copied = join(scratch, "db");
    cpSync(folder, copied, { recursive: true });
    if (listing(folder).join("\n") !== before) throw new Refused(`${folder} changed while it was copied: a server still writes to it. Stop that server and run this again.`);
    say(`Copied ${folder} to a folder of temporary files. The folder itself is not opened.`);

    // The same migrations in both: those of the Node server, which are those of the Rust one.
    await (await openDb({ folder: copied })).close();
    await (await openDb({ url })).close();
    source = await PGlite.create(copied);
    const fromSource = async (sql, values) => (await source.query(sql, values)).rows;
    const fromTarget = async (sql, values) => (await target.query(sql, values)).rows;
    for (const setting of SETTINGS) await source.exec(setting);

    const [from, to] = [await tables(fromSource), await tables(fromTarget)];
    const shape = (found) => JSON.stringify([...found.values()].map((table) => [table.name, table.columns, table.computed, table.key]));
    if (shape(from) !== shape(to)) throw new Refused("The tables of the folder and of the database are not the same after the migrations of both. Nothing was copied.");

    const summary = [];
    await target.query("begin");
    try {
      for (const setting of SETTINGS) await target.query(setting.replace("set ", "set local "));
      for (const table of ordered(from)) {
        const name = quoted(table.name);
        const columns = table.columns.map((column) => quoted(column.name));
        const read = table.columns.map((column) => (column.type === "bytea" ? quoted(column.name) : `${quoted(column.name)}::text`));
        const order = (table.key.length ? table.key : table.columns.map((column) => column.name)).map(quoted).join(", ");
        const rows = table.name === "migrations" ? [] : (await source.query(`select ${read.join(", ")} from ${name} order by ${order}`, [], { rowMode: "array" })).rows;
        const write = {
          name: `copy-${table.name}`,
          text: `insert into ${name} (${columns.join(", ")})${table.columns.some((column) => column.identity) ? " overriding system value" : ""}
                 values (${table.columns.map((column, at) => `$${at + 1}::${column.type}`).join(", ")})`,
        };
        for (const row of rows) await target.query({ ...write, values: row.map((value) => (value instanceof Uint8Array ? Buffer.from(value) : value)) });

        // Each identity goes on from where it was, and never before the highest number.
        for (const column of table.columns.filter((one) => one.identity)) {
          const [{ sequence }] = await fromSource("select pg_get_serial_sequence($1, $2) as sequence", [`public.${name}`, column.name]);
          const [{ last, called }] = await fromSource(`select last_value::text as last, is_called as called from ${sequence}`);
          const [{ most }] = await fromSource(`select max(${quoted(column.name)})::text as most from ${name}`);
          const next = most !== null && BigInt(most) >= BigInt(last) ? [most, true] : [last, called];
          await target.query("select setval(pg_get_serial_sequence($1, $2), $3::bigint, $4)", [`public.${name}`, column.name, ...next]);
        }
      }

      // The count and the checksum of each table, asked of both in the same words.
      const differ = [];
      for (const table of ordered(from)) {
        const [[there], [here]] = [await fromSource(checksum(table)), await fromTarget(checksum(table))];
        if (there.rows !== here.rows || there.sum !== here.sum) differ.push(`${table.name} (${there.rows} rows in the folder, ${here.rows} in the database)`);
        summary.push({ table: table.name, rows: Number(here.rows), sum: here.sum });
      }
      if (differ.length) throw new Refused(`The copy is not the same as the folder in ${differ.join(", ")}. Nothing was kept: the database is as empty as it was.`);
      await target.query("commit");
    } catch (error) {
      await target.query("rollback").catch(() => {});
      throw error;
    }
    return summary;
  } finally {
    await source?.close().catch(() => {});
    await target.end().catch(() => {});
    rmSync(scratch, { recursive: true, force: true });
  }
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [folder] = process.argv.slice(2);
  if (!folder) {
    console.error("Name the folder of PGlite: DATABASE_URL=postgres://... node tools/pglite-to-postgres.mjs data/db");
    process.exit(2);
  }
  try {
    const summary = await copy(folder, process.env.DATABASE_URL, (line) => console.log(line));
    const width = Math.max(...summary.map(({ table }) => table.length));
    for (const { table, rows } of summary) console.log(`${table.padEnd(width)}  ${String(rows).padStart(7)} rows, the same in both`);
    console.log(`Copied ${summary.reduce((sum, { rows }) => sum + rows, 0)} rows of ${summary.length} tables. Start the Rust server on that database: it holds the wiki.`);
  } catch (error) {
    // The address of the database has a password, and is in no message.
    console.error(error instanceof Refused ? error.message : `The copy failed, and nothing was kept: ${error.message}`);
    process.exit(1);
  }
}
