// Writes crates/server/tests/node/example.json: what the Node server makes of the example, so
// that the tests of the Rust server compare with it and not with what someone thought the
// TypeScript does. Run it again when example.ts, mirror.ts or a file of examples/ changes:
//
//   node crates/server/tests/node/example.mjs
//
// It holds the edits of `exampleEdits()`, the rows of a wiki after `fill()`, and the commits
// that `Mirror` writes for that wiki and for three changes after it, with the clock of the
// revisions fixed: the same changes at the same moments give the same commits, down to their
// names. The steps are in the file, and crates/server/tests/example.rs and mirror.rs live them
// again through the Rust server. The file comes out the same at each run.
//
// The folder of the mirror is in the folder of temporary files of the system, never inside a
// checkout: a command of git that finds no repository where it runs looks for one above.
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";

const here = import.meta.dirname;
const from = (file) => import(resolve(here, "../../../../apps/server/src", file));

// The owner has the name that `main.ts` gives it when nothing names another.
delete process.env.WIKI_OWNER;
for (const name of ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR", "GIT_NAMESPACE"]) {
  if (process.env[name]) throw new Error(`${name} is set: this script runs git, and would run it in the repository that it names.`);
}
const work = mkdtempSync(join(realpathSync(tmpdir()), "lw-example-"));
for (let above = work; above !== dirname(above); above = dirname(above)) {
  if (existsSync(join(above, ".git"))) throw new Error(`${work} is inside a repository of git.`);
}

const { openDb } = await from("db.ts");
const { exampleEdits, fill } = await from("example.ts");
const { Mirror } = await from("mirror.ts");
const { Principals } = await from("principals.ts");
const { Stories } = await from("stories.ts");
const { Wiki } = await from("wiki.ts");

/** What a wiki holds, as rows that are the same in both servers: no moment and no token. */
const ROWS = {
  principals: "select id, name, kind, role, publish_under, revoked_at is not null as revoked from principals order by id",
  changes: "select id, status, author_id, message, decided_by, decided_at is not null as decided, note from changes order by id",
  edits: "select id, change_id, action, path, new_path, content, base_revision_id, revision_id from edits order by id",
  revisions: "select id, document_id, change_id, action, path, kind, title, content from revisions order by id",
  documents: "select id, path, path_key, kind, title, tags, deleted, current_revision_id from documents order by id",
  links: "select from_id, target, relation, to_id from links order by id",
};
/**
 * The clock of the revisions, fixed after each step: a day and 61 seconds for each revision,
 * and a fraction of a second that JavaScript cuts to 999 milliseconds and git to none.
 */
const CLOCK = "update revisions set created_at = timestamptz '2026-03-01 12:00:00.999999+00' + id * interval '1 day 61 seconds'";
/** What happens after `fill()`, one change for each step, the mirror called after each. */
const STEPS = [
  { does: "approve", change: 2, as: "owner" },
  {
    does: "publish", as: "owner", message: "Rename the template, and drop the table\n\nThe table is in the decision now.",
    edits: [
      { action: "write", path: "templates/Decision.md", new_path: "templates/A decision é.md", base: "templates/Decision.md" },
      { action: "delete", path: "decisions/Retries in the first week.csv", base: "decisions/Retries in the first week.csv" },
      { action: "write", path: "pictures/dot.png", content: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==" },
    ],
  },
  { does: "restore", path: "concepts/Authorization.md", as: "owner" },
];

const db = await openDb({});
const principals = new Principals(db);
const wiki = new Wiki(db, new Stories({ cache: join(work, "stories") }));
await principals.ownerToken(false);
await fill(wiki, principals);
// A wiki that has a change already is left as it is.
await fill(wiki, principals);

const rows = async () => Object.fromEntries(await Promise.all(Object.entries(ROWS).map(async ([name, sql]) => [name, await db.query(sql)])));
const folder = join(work, "wiki");
const git = (...args) => execFileSync("git", args, { cwd: folder, encoding: "utf8", env: { ...process.env, GIT_CEILING_DIRECTORIES: work } });
/** Every commit of the folder, the first one first, and every file that git holds in the last. */
const history = () => ({
  commits: git("log", "--reverse", "--format=%H%x01%T%x01%an <%ae>%x01%at%x01%cn <%ce>%x01%ct%x01%B%x00").split("\0").map((one) => one.replace(/^\n/, "")).filter(Boolean)
    .map((one) => {
      const [commit, tree, author, authored, committer, committed, message] = one.split("\u0001");
      return { commit, tree, author, authored: Number(authored), committer, committed: Number(committed), message };
    }),
  files: git("-c", "core.quotePath=false", "ls-tree", "-r", "HEAD").trim().split("\n"),
});

const filled = await rows();
const mirror = new Mirror(wiki, { folder });
const copy = async () => {
  await db.query(CLOCK);
  await mirror.sync();
  if (mirror.problem) throw new Error(mirror.problem);
  return history();
};
const who = async (name) => (await db.query("select id, name, kind, role, publish_under, '{}'::text[] as protected from principals where name = $1", [name]))[0];
const histories = [await copy()];
for (const step of STEPS) {
  const person = await who(step.as);
  if (step.does === "approve") await wiki.approve(person, step.change);
  if (step.does === "publish") {
    const edits = [];
    for (const { base, ...edit } of step.edits) edits.push({ ...edit, ...(base ? { base_revision: (await wiki.read(base)).revision } : {}) });
    await wiki.submit(person, { message: step.message, publish: true, edits });
  }
  // The first version of the document: the one that the example wrote.
  if (step.does === "restore") await wiki.restore(person, (await wiki.history((await wiki.read(step.path)).id)).at(-1).id);
  histories.push(await copy());
}
const format = git("rev-parse", "--show-object-format").trim();
if (format !== "sha1") throw new Error(`The git of this machine names its commits with ${format}. The fixture holds the names of sha1.`);

writeFileSync(join(here, "example.json"), `${JSON.stringify({
  edits: exampleEdits(), queries: ROWS, filled, clock: CLOCK, steps: STEPS, histories, rows: await rows(),
}, null, 2)}\n`);
await db.close();
rmSync(work, { recursive: true, force: true });
