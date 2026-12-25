// The test of tools/pglite-to-postgres.mjs: `pnpm test:copy`. It makes a wiki in PGlite with the
// code of the Node server, copies it into a new database of the PostgreSQL of the tests
// (TEST_DATABASE_URL, as tools/test-db.sh gives it), and reads the copy with the same code.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, readdirSync, rmSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";

import { openDb } from "../apps/server/src/db.ts";
import { fill } from "../apps/server/src/example.ts";
import { Principals } from "../apps/server/src/principals.ts";
import { Stories } from "../apps/server/src/stories.ts";
import { Wiki } from "../apps/server/src/wiki.ts";
import { Refused, copy, ordered } from "./pglite-to-postgres.mjs";

const pg = createRequire(new URL("../apps/server/package.json", import.meta.url))("pg");

const server = process.env.TEST_DATABASE_URL;
assert.ok(server, "TEST_DATABASE_URL is not set. Run `pnpm test:copy`, which starts the PostgreSQL of the tests.");

const scratch = mkdtempSync(join(tmpdir(), "lonely-wiki-copy-test-"));
const folder = join(scratch, "db");
const made = [];
const PASSWORD = "a long password of the test";
// Every byte there is, and enough of them to pass one page of the database.
const BYTES = Buffer.from(Array.from({ length: 70_000 }, (_, at) => (at * 7 + (at >> 8)) & 255));
const TAGS = ["plain", 'with "quotes"', "a,comma", "{braces}", "back\\slash", "São Tomé", "🙂", ""];

/** A new database in the PostgreSQL of the tests, and its address. */
async function database() {
  const name = `copy_${process.pid}_${made.length}_${Date.now()}`;
  const admin = new pg.Client({ connectionString: server });
  await admin.connect();
  await admin.query(`create database ${name}`);
  await admin.end();
  made.push(name);
  const url = new URL(server);
  url.pathname = `/${name}`;
  return url.href;
}

/** The fingerprint of every file of a folder, to see that nothing in it changed. */
function fingerprint(under) {
  const hash = createHash("sha256");
  for (const name of readdirSync(under, { recursive: true }).sort()) {
    const file = join(under, name);
    if (statSync(file).isFile()) hash.update(name).update(readFileSync(file));
  }
  return hash.digest("hex");
}

/** One client of the copy, for a few questions. */
async function asking(url, work) {
  const client = new pg.Client({ connectionString: url });
  await client.connect();
  try {
    return await work(async (sql, values) => (await client.query(sql, values)).rows);
  } finally {
    await client.end();
  }
}

let session;
let counts;

before(async () => {
  // A wiki as the Node server makes one: the example, an owner with a password, and rows in
  // the tables that the example leaves empty.
  const db = await openDb({ folder });
  const principals = new Principals(db);
  await principals.ownerToken(false);
  const wiki = new Wiki(db, new Stories({ cache: join(scratch, "stories") }));
  await fill(wiki, principals);
  const [owner] = await db.query("select id, name, kind, role, publish_under, '{}'::text[] as protected from principals where role = 'owner'");
  session = await principals.setPassword(owner, { email: "ana@wiki.test", password: PASSWORD });
  const [page] = await db.query("select id from documents where path = 'Home.md'");
  const [revision] = await db.query("select id from revisions where document_id = $1 order by id desc limit 1", [page.id]);
  await db.query("update documents set tags = $1, review_on = '2027-02-28' where id = $2", [TAGS, page.id]);
  // A moment with microseconds, which a date of JavaScript would round.
  await db.query("update revisions set created_at = '2026-12-01 10:20:30.123456+02' where id = $1", [revision.id]);
  const [first] = await db.query("insert into comments (document_id, author_id, text, quote, prefix, suffix) values ($1, $2, 'A question', 'Card', '', ' payments') returning id", [page.id, owner.id]);
  await db.query("insert into comments (document_id, parent_id, author_id, text) values ($1, $2, $3, 'An answer\nin two lines')", [page.id, first.id, owner.id]);
  await db.query("insert into highlights (document_id, principal_id, quote, note) values ($1, $2, 'Card payments', 'Read this')", [page.id, owner.id]);
  await db.query("insert into settings (key, value) values ('name', 'The wiki of the test'), ('public', 'yes')");
  await db.query("insert into reads (document_id, day, views) values ($1, '2026-12-24', 41)", [page.id]);
  await db.query("insert into passages (document_id, revision_id, text, model, vector) values ($1, $2, 'Card payments', 'a-model', $3)", [page.id, revision.id, BYTES]);
  await db.query("insert into favorites (principal_id, document_id) values ($1, $2)", [owner.id, page.id]);
  // An identity that is ahead of its rows: a number that was taken and given back.
  await db.query("insert into highlights (document_id, principal_id, quote) values ($1, $2, 'gone')", [page.id, owner.id]);
  await db.query("delete from highlights where quote = 'gone'");
  counts = Object.fromEntries(
    await Promise.all(
      (await db.query("select relname from pg_class where relnamespace = 'public'::regnamespace and relkind = 'r'")).map(async ({ relname }) => [
        relname,
        (await db.query(`select count(*)::int as rows from "${relname}"`))[0].rows,
      ]),
    ),
  );
  await db.close();
});

after(async () => {
  const admin = new pg.Client({ connectionString: server });
  await admin.connect();
  for (const name of made) await admin.query(`drop database if exists ${name} with (force)`);
  await admin.end();
  rmSync(scratch, { recursive: true, force: true });
});

test("copies every table of a wiki, and leaves the folder as it was", async () => {
  const url = await database();
  const before = fingerprint(folder);
  const said = [];
  const summary = await copy(folder, url, (line) => said.push(line));
  assert.equal(fingerprint(folder), before, "the folder of PGlite changed");
  assert.deepEqual(Object.fromEntries(summary.map(({ table, rows }) => [table, rows])), counts);
  assert.ok(counts.documents === 15 && counts.revisions >= 15 && counts.comments === 2 && counts.passages === 1 && counts.sessions === 1);
  assert.ok(!said.join("\n").includes(new URL(url).pathname.slice(1)), "the address of the database is printed");

  await asking(url, async (ask) => {
    // The values that are easy to lose on the way.
    const [page] = await ask("select tags, review_on::text as review_on, search::text <> '' as searched from documents where path = 'Home.md'");
    assert.deepEqual(page, { tags: TAGS, review_on: "2027-02-28", searched: true });
    const [moment] = await ask("select to_char(created_at at time zone 'UTC', 'YYYY-MM-DD HH24:MI:SS.US') as at from revisions r join documents d on d.id = r.document_id where d.path = 'Home.md' order by r.id desc limit 1");
    assert.equal(moment.at, "2026-12-01 08:20:30.123456");
    const [passage] = await ask("select vector from passages");
    assert.ok(BYTES.equals(passage.vector), "the bytes are not the bytes");
    const comments = await ask("select parent_id, text from comments order by id");
    assert.deepEqual(comments.map((one) => one.text), ["A question", "An answer\nin two lines"]);
    assert.equal(comments[1].parent_id !== null, true);
    assert.deepEqual(await ask("select day::text as day, views from reads"), [{ day: "2026-12-24", views: 41 }]);
    // The search of the wiki finds a page of the copy.
    assert.ok((await ask("select 1 from documents where search @@ plainto_tsquery('simple', 'settlement')")).length > 0);
    // An identity goes on after the number that was taken and given back, as in the folder.
    const [highest] = await ask("select max(id) as id from highlights");
    const [next] = await ask("insert into highlights (document_id, principal_id, quote) select document_id, principal_id, 'new' from highlights limit 1 returning id");
    assert.equal(next.id, highest.id + 2);
    const [person] = await ask("insert into principals (name, kind, role, token_hash) values ('new', 'person', 'reader', 'x') returning id");
    assert.equal(person.id, counts.principals + 1);
  });

  // The code of the Node server reads the copy: the session and the password still open it.
  const db = await openDb({ url });
  const principals = new Principals(db);
  assert.equal((await principals.byToken(session))?.role, "owner");
  assert.ok((await principals.signInWithPassword({ email: "ana@wiki.test", password: PASSWORD })).session);
  await assert.rejects(principals.signInWithPassword({ email: "ana@wiki.test", password: "another password" }));
  const wiki = new Wiki(db, new Stories({ cache: join(scratch, "stories-of-the-copy") }));
  assert.equal((await wiki.list()).length, 15);
  assert.ok((await wiki.read("concepts/Settlement.md")).content.length > 0);
  assert.equal((await wiki.changes()).filter((change) => change.status === "proposed").length, 1);
  await db.close();
});

test("refuses a database that holds something, and changes nothing in it", async () => {
  const url = await database();
  await copy(folder, url);
  const held = () => asking(url, async (ask) => JSON.stringify(await ask("select (select count(*) from documents) as documents, (select count(*) from principals) as principals, (select max(id) from revisions) as last")));
  const before = await held();
  await assert.rejects(copy(folder, url), (error) => error instanceof Refused && /is not empty: it has rows in .*documents/.test(error.message) && !error.message.includes("postgres://"));
  assert.equal(await held(), before);

  // One row is enough, in a database that has the tables and nothing else.
  const other = await database();
  await (await openDb({ url: other })).close();
  await asking(other, (ask) => ask("insert into settings (key, value) values ('name', 'Ours')"));
  await assert.rejects(copy(folder, other), /is not empty: it has rows in settings/);
  assert.deepEqual(await asking(other, (ask) => ask("select (select count(*)::int from documents) as documents, (select count(*)::int from settings) as settings")), [{ documents: 0, settings: 1 }]);

  // A database that has the tables and no row is empty.
  const migrated = await database();
  await (await openDb({ url: migrated })).close();
  assert.equal((await copy(folder, migrated)).find(({ table }) => table === "documents").rows, 15);
});

test("says in one sentence what it cannot copy", async () => {
  const url = await database();
  await assert.rejects(copy(scratch, url), (error) => error instanceof Refused && error.message.includes("is not a folder of PGlite"));
  await assert.rejects(copy(folder, ""), (error) => error instanceof Refused && error.message.startsWith("DATABASE_URL is not set."));
  const nowhere = "postgres://wiki:a-secret-of-the-test@127.0.0.1:1/wiki";
  await assert.rejects(copy(folder, nowhere), (error) => error instanceof Refused && !error.message.includes("a-secret-of-the-test"));
  // Nothing was made in the database that the first refusal named.
  assert.deepEqual(await asking(url, (ask) => ask("select relname from pg_class where relnamespace = 'public'::regnamespace and relkind = 'r'")), []);
});

test("orders the tables so that each comes after those it refers to", () => {
  const table = (name, ...after) => [name, { name, after: new Set(after) }];
  const order = ordered(new Map([table("revisions", "documents", "changes"), table("changes", "principals"), table("documents"), table("principals")]));
  assert.deepEqual(order.map((one) => one.name), ["documents", "principals", "changes", "revisions"]);
  assert.throws(() => ordered(new Map([table("a", "b"), table("b", "a")])), /refer to each other in a circle.*a, b/);
});
