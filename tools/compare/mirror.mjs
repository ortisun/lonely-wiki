// Lives the same changes through the Node server and through the Rust server, each with a
// mirror folder of its own, and compares the two histories of git: the name of each commit and
// of its tree, the author, the committer, the two dates, the message and the files. It also
// compares every command of git that each server ran, with its arguments, its input and what
// it said who the author is, in order, and what each server wrote in its log when the mirror
// failed (docs/server-in-rust.md).
//
//   node tools/compare/mirror.mjs
//
// The date of a commit is the moment of a revision, which the database gives and no server
// can fix. So the clock of the table `revisions` is fixed in both databases: one day and 61
// seconds for each revision, from one moment. Everything else goes through each server as a
// person and an agent would send it, at `POST /api/changes` and the addresses beside it.
//
// The mirror folders are in the folder of temporary files of the system, never inside a
// checkout: a command of git that finds no repository where it runs looks for one above. Git
// reads no configuration of the person who runs this: both servers get an empty home. The
// databases are made in the PostgreSQL of the tests (`TEST_DATABASE_URL`, or the container of
// tools/test-db.sh) and dropped at the end.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { delimiter, dirname, join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "../..");
const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const OTHER_PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
const CLOCK = [
  "create sequence lw_compare_clock",
  "alter table revisions alter column created_at set default timestamptz '2026-03-01 12:00:00.999999+00' + nextval('lw_compare_clock') * interval '1 day 61 seconds'",
];
const SIDES = ["node", "rust"];
const mask = (text) => text.replace(/lwt?_[A-Za-z0-9_-]{20,}/g, "lw_…");
const base64 = (text) => Buffer.from(text, "latin1").toString("base64");
const write = (path, content) => ({ action: "write", path, content });

for (const name of ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR", "GIT_NAMESPACE"]) {
  if (process.env[name]) throw new Error(`${name} is set: this script runs git, and would run it in the repository that it names.`);
}

// ---------------------------------------------------------------------------------------------
// The sessions. A step is lived by both servers, one after the other. `on` starts the server
// again: without a mirror, with one, or with one that pushes. After a change the script waits
// until the mirror wrote it, so that both servers run their commands in the same order; a
// change that is `quick` is not waited for. `wait: "fails"` waits until the server says that
// its mirror failed.

/** Everything that the mirror knows how to write, from a folder that starts late to a push. */
const whole = [
  { on: "no mirror" },
  { access: { name: "Eva Reis", kind: "person", role: "editor" } },
  { access: { name: "claude", kind: "agent", role: "proposer" } },
  {
    as: "owner", message: "Fill", edits: [
      write("Home.md", "# Home\n\nAção, 😀 and the end.\r\nA line of Windows.\n"), write("deep/er/and deeper/a b.md", "a"), write("pictures/dot.png", PIXEL),
      write("rules/Fees 2026.pdf", base64("%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n\u00ff\u0000\u00fe")), write("rules/fees.csv", base64("bank;fee\nAcquirer Norte;0,8\n")),
      write("ação/Über café ☕.md", "outside ASCII"), write("-rf.md", "a path that starts as an option"), write("--.md", "another"),
      write("x/a.md", "a"), write("b.md", "b"), write("c.md", "c"), write("empty.md", ""), write("flow.mmd", "flowchart LR\n  a --> b\n"),
      write("big.md", "The same line of a long page.\n".repeat(20_000)),
    ],
  },
  { as: "owner", message: "Swap", edits: [{ action: "write", path: "b.md", new_path: "c.md", base: "b.md" }, { action: "write", path: "c.md", new_path: "b.md", base: "c.md" }] },
  { as: "claude", message: "Add notes\n\nWith a body\nof two lines", publish: false, edits: [write("notes/n é.md", "n")], decide: "approve", by: "Eva Reis" },
  { as: "claude", message: "Never published", publish: false, edits: [write("notes/never.md", "x")], decide: "reject", by: "owner" },
  { as: "Eva Reis", message: "--amend", edits: [{ ...write("Home.md", "# Home\n\nAnother text.\n"), base: "Home.md" }] },
  // The folder starts late: four changes are published already.
  { on: "mirror", wait: "copies" },
  { as: "owner", message: "Move", edits: [{ action: "write", path: "x/a.md", new_path: "A.md", base: "x/a.md" }] },
  { as: "owner", message: "Spell", edits: [{ action: "write", path: "A.md", new_path: "a.md", base: "A.md" }] },
  { as: "owner", message: "Delete", edits: [{ action: "delete", path: "b.md", base: "b.md" }] },
  { as: "Eva Reis", restore: "Home.md" },
  { as: "owner", message: "New bytes", edits: [{ ...write("pictures/dot.png", OTHER_PIXEL), base: "pictures/dot.png" }, { ...write("rules/fees.csv", base64("bank;fee\nAcquirer Sul;0,9\n")), base: "rules/fees.csv" }] },
  {
    as: "Eva Reis", message: "# A message that starts as a comment\n\n-m \"x\" --author=evil\n\nWiki-Revision: 1\nSigned-off-by: Nobody <nobody@localhost>",
    edits: [{ action: "write", path: "deep/er/and deeper/a b.md", new_path: "shallow.md", base: "deep/er/and deeper/a b.md" }, { action: "delete", path: "ação/Über café ☕.md", base: "ação/Über café ☕.md" }, write("deep/new.md", "new")],
  },
  { as: "claude", message: "Ünïcödé — and a tab\there", publish: false, edits: [{ ...write("-rf.md", "edited by an agent"), base: "-rf.md" }, write("notes/second.md", "2")], decide: "approve", by: "owner" },
  // The same folder, which now sends each commit to a remote.
  { on: "mirror that pushes" },
  { as: "owner", message: "First that is pushed", edits: [write("pushed/one.md", "1")] },
  { as: "owner", message: "Second", edits: [write("pushed/two.md", "2"), { action: "delete", path: "pushed/one.md", base: "pushed/one.md" }] },
  // The remote goes away: the commit is made, and the push says why it failed.
  { remote: "gone" },
  { as: "owner", message: "With no remote", edits: [write("pushed/three.md", "3")], wait: "fails" },
];

/** Changes that come faster than the mirror writes them: the calls wait for each other. */
const fast = [
  { on: "mirror", wait: "copies" },
  ...Array.from({ length: 12 }, (_, at) => ({ as: "owner", message: `Change ${at}`, edits: [write(`fast/${at % 4}/${at}.md`, `text ${at}`)], quick: true })),
  { as: "owner", message: "The last one", edits: [{ action: "delete", path: "fast/0/0.md", base: "fast/0/0.md" }] },
];

/** What stops the mirror of the Node server, and of the Rust server that ports it as it is. */
const cut = [
  { on: "mirror", wait: "copies" },
  { as: "owner", message: "One", edits: [write("a.md", "a")] },
  { as: "owner", message: "Paste of a commit\n# ------------------------ >8 ------------------------\ndiff", edits: [write("b.md", "b")] },
  { as: "owner", message: "Three", edits: [write("c.md", "c")], wait: "fails" },
];
const named = [
  { on: "mirror", wait: "copies" },
  { access: { name: "Rui\nWiki-Revision: 0", kind: "person", role: "editor" } },
  { access: { name: "claude", kind: "agent", role: "proposer" } },
  { as: "claude", message: "Add a", publish: false, edits: [write("a.md", "a")], decide: "approve", by: "Rui\nWiki-Revision: 0" },
  { as: "Rui\nWiki-Revision: 0", message: "Add b", edits: [write("b.md", "b")], wait: "fails" },
];
const under = [
  { on: "mirror", wait: "copies" },
  { as: "owner", message: "One", edits: [write("a.md", "a")] },
  { as: "owner", message: "Two", edits: [write("a.md/b.md", "b")], wait: "fails" },
];
/** In a session whose changes are not waited for, how many each copy finds is a matter of time, and so are its commands. */
const SESSIONS = {
  "the whole session": { steps: whole },
  "changes that come faster than the mirror": { steps: fast, commands: false },
  "a message with the cut line of git": { steps: cut },
  "an approver whose name has a new line": { steps: named },
  // What the disk refuses is said by Node in the Node server and by Rust in the Rust server.
  "a document under the path of another": { steps: under, words: false },
};

// ---------------------------------------------------------------------------------------------
// The servers.

const freePort = () =>
  new Promise((done, failed) => {
    const server = createServer();
    server.once("error", failed);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => done(port));
    });
  });

/** Starts a server and waits until it answers and has written the address of the owner. */
async function start(side, env) {
  const port = await freePort();
  const [command, args] = side === "node" ? [process.execPath, ["apps/server/src/main.ts", "--sign-in"]] : [join(root, "target/debug/lonely-wiki"), ["--sign-in"]];
  const child = spawn(command, args, { cwd: root, env: { HOST: "127.0.0.1", PORT: String(port), WIKI_OWNER: "owner", ...env }, stdio: ["ignore", "pipe", "pipe"] });
  const server = { child, base: `http://127.0.0.1:${port}`, log: "", errors: "" };
  child.stdout.on("data", (chunk) => (server.log += chunk));
  child.stderr.on("data", (chunk) => {
    server.log += chunk;
    server.errors += chunk;
  });
  const until = Date.now() + 60_000;
  for (;;) {
    server.token = /sign-in#(lw_\S+)/.exec(server.log)?.[1];
    if (server.token && (await fetch(`${server.base}/health`).then((answer) => answer.ok, () => false))) return server;
    if (child.exitCode !== null || Date.now() > until) {
      child.kill();
      throw new Error(`The ${side} server did not start:\n${mask(server.log)}`);
    }
    await new Promise((done) => setTimeout(done, 50));
  }
}

const stop = (child) =>
  new Promise((done) => {
    if (child.exitCode !== null) return done();
    child.once("exit", done);
    child.kill();
  });

const FAILED = "The mirror in git failed";
/** How many times a server said that its mirror failed. */
const failed = (server) => server.errors.split("\n").filter((line) => line.startsWith(FAILED)).length;
/** What a server wrote about its mirror, from the first failure on, without the folder of this run. */
const complaints = (server, folder) => {
  const from = server.errors.indexOf(FAILED);
  return from < 0 ? [] : server.errors.slice(from).trimEnd().replaceAll(folder, "<the mirror>").replaceAll(dirname(folder), "<its folder>").split("\n");
};

// ---------------------------------------------------------------------------------------------
// One session through one server.

async function live(side, steps, { work, admin, sql, recorder }) {
  const database = `lw_mirror_${side}_${process.pid}`;
  const here = join(work, side);
  const [folder, remote, home, log] = [join(here, "wiki"), join(here, "remote.git"), join(here, "home"), join(here, "git.log")];
  mkdirSync(home, { recursive: true });
  await sql(admin, `drop database if exists ${database} with (force)`);
  await sql(admin, `create database ${database}`);
  const url = new URL(admin);
  url.pathname = `/${database}`;
  // Git for the script itself: in the folder that it names, and never above it.
  const git = (cwd, ...args) => execFileSync("git", args, { cwd, encoding: "utf8", env: { PATH: process.env.PATH, HOME: home, GIT_CONFIG_NOSYSTEM: "1", GIT_CEILING_DIRECTORIES: here, GIT_TERMINAL_PROMPT: "0" } });
  const env = { PATH: `${dirname(recorder)}${delimiter}${process.env.PATH}`, HOME: home, GIT_CONFIG_NOSYSTEM: "1", LW_GIT_LOG: log, DATABASE_URL: url.href, WIKI_DATA: join(here, "data") };
  const tokens = {};
  const said = [];
  let server;
  let clock = false;
  let failures = 0;
  let pushes = false;
  let mirrored = false;
  let sent = [];
  /** How many commands of git ended. */
  const ended = () => (existsSync(log) ? readFileSync(log, "utf8").split("\n").filter((line) => line.startsWith("  ended ")).length : 0);
  try {
    const ask = async (who, method, path, body) => {
      const response = await fetch(server.base + path, { method, headers: { authorization: `Bearer ${tokens[who]}`, ...(body ? { "content-type": "application/json" } : {}) }, ...(body ? { body: JSON.stringify(body) } : {}) });
      const text = await response.text();
      if (!response.ok) throw new Error(`${side}: ${method} ${path} as ${JSON.stringify(who)} answered ${response.status}: ${mask(text)}`);
      return JSON.parse(text);
    };
    const revision = async (who, path) => (await ask(who, "GET", `/api/history?path=${encodeURIComponent(path)}`))[0].id;
    const settled = async (what) => {
      const until = Date.now() + 120_000;
      for (;;) {
        if (what === "fails" && failed(server) > failures) {
          // What git said after the first line is written with it.
          await new Promise((done) => setTimeout(done, 200));
          failures = failed(server);
          return;
        }
        if (what === "copies") {
          const [{ last }] = await sql(url.href, "select coalesce(max(id), 0)::int as last from revisions");
          const head = existsSync(join(folder, ".git")) ? spawnSync("git", ["log", "-1", "--format=%B"], { cwd: folder, encoding: "utf8", env: { PATH: process.env.PATH, HOME: home, GIT_CEILING_DIRECTORIES: here } }).stdout : "";
          const there = last === 0 ? existsSync(join(folder, ".git")) : head.trimEnd().endsWith(`\nWiki-Revision: ${last}`);
          const sent = !pushes || last === 0 || spawnSync("git", ["rev-parse", "main"], { cwd: remote, encoding: "utf8" }).stdout === spawnSync("git", ["rev-parse", "HEAD"], { cwd: folder, encoding: "utf8" }).stdout;
          if (there && sent) return;
        }
        if (Date.now() > until) throw new Error(`${side}: the mirror did not ${what === "fails" ? "fail" : "copy"} in two minutes.\n${mask(server.log)}`);
        await new Promise((done) => setTimeout(done, 50));
      }
    };
    for (const step of steps) {
      if (step.on) {
        if (server) await stop(server.child);
        if (step.on === "mirror that pushes" && !pushes) {
          git(here, "init", "--quiet", "--bare", "--initial-branch=main", remote);
          git(folder, "remote", "add", "origin", remote);
          pushes = true;
        }
        const mirror = step.on === "no mirror" ? {} : { WIKI_MIRROR: folder, ...(pushes ? { WIKI_MIRROR_PUSH: "1" } : {}) };
        mirrored = step.on !== "no mirror";
        if (server) said.push(...complaints(server, folder));
        failures = 0;
        const before = ended();
        server = await start(side, { ...env, ...mirror });
        tokens.owner = server.token;
        // A server looks at its mirror when it starts: two commands of git, then a question
        // to the database. A change that came before that question would be written by this
        // first copy and not by its own, and the commands would come in another order.
        if (mirrored) {
          const until = Date.now() + 60_000;
          while (ended() < before + 2 && Date.now() < until) await new Promise((done) => setTimeout(done, 20));
          await new Promise((done) => setTimeout(done, 1000));
        }
        // The tables are made by the first start, and the clock of the revisions is fixed then.
        if (!clock) for (const statement of CLOCK) await sql(url.href, statement);
        clock = true;
      }
      if (step.access) tokens[step.access.name] = (await ask("owner", "POST", "/api/access", step.access)).token;
      if (step.remote === "gone") {
        sent = git(remote, "log", "--format=%H %s", "main").trim().split("\n").reverse();
        rmSync(remote, { recursive: true, force: true });
      }
      if (step.edits) {
        const edits = [];
        for (const { base, ...edit } of step.edits) edits.push({ ...edit, ...(base ? { base_revision: await revision(step.as, base) } : {}) });
        const { id } = await ask(step.as, "POST", "/api/changes", { message: step.message, publish: step.publish ?? true, edits });
        if (step.decide) await ask(step.by, "POST", `/api/changes/${id}/${step.decide}`, { note: "" });
      }
      // The first version of the document.
      if (step.restore) await ask(step.as, "POST", `/api/revisions/${(await ask(step.as, "GET", `/api/history?path=${encodeURIComponent(step.restore)}`)).at(-1).id}/restore`, {});
      const wait = step.wait ?? ((step.edits || step.restore) && mirrored && !step.quick ? "copies" : undefined);
      if (wait) await settled(wait);
    }
    await stop(server.child);
    said.push(...complaints(server, folder));
    server = undefined;

    // What the session left: the history, the files that git holds and the files of the folder.
    const history = git(folder, "log", "--format=commit %H%ntree %T%nauthor %an <%ae> %aI%ncommitter %cn <%ce> %cI%n%n%B%x00").split("\0").map((one) => one.replace(/^\n/, "")).filter(Boolean).reverse();
    const held = existsSync(join(folder, ".git/refs/heads/main")) ? git(folder, "-c", "core.quotePath=false", "ls-tree", "-r", "HEAD").trim().split("\n") : [];
    const files = readdirSync(folder, { recursive: true, withFileTypes: true })
      .filter((one) => one.isFile() && !`${one.parentPath}/`.includes("/.git/")).map((one) => join(one.parentPath, one.name)).sort()
      .map((file) => `${file.slice(folder.length + 1)} ${statSync(file).size} ${createHash("sha256").update(readFileSync(file)).digest("hex").slice(0, 16)}`);
    if (existsSync(remote)) sent = git(remote, "log", "--format=%H %s", "main").trim().split("\n").reverse();
    const commands = existsSync(log) ? readFileSync(log, "utf8").trim().split("\n") : [];
    return { history, held, files, sent, commands, said, status: git(folder, "status", "--porcelain").trim() };
  } finally {
    if (server) await stop(server.child);
    await sql(admin, `drop database if exists ${database} with (force)`);
  }
}

async function main() {
  const admin = process.env.TEST_DATABASE_URL || execFileSync(join(root, "tools/test-db.sh"), { encoding: "utf8" }).trim();
  const built = spawnSync("cargo", ["build", "--quiet", "-p", "lonely-wiki-server"], { cwd: root, stdio: "inherit" });
  if (built.status !== 0) process.exit(1);
  const { Client } = createRequire(join(root, "apps/server/package.json"))("pg");
  const sql = async (address, text) => {
    const client = new Client({ connectionString: address });
    await client.connect();
    try {
      return (await client.query(text)).rows;
    } finally {
      await client.end();
    }
  };
  const top = mkdtempSync(join(realpathSync(tmpdir()), "lonely-wiki-mirror-"));
  for (let above = top; above !== dirname(above); above = dirname(above)) {
    if (existsSync(join(above, ".git"))) throw new Error(`${top} is inside a repository of git.`);
  }
  // A program named `git`, first in the PATH of both servers, that writes down what it was
  // asked, gives the same to the real git, and writes down how that one ended. A NUL of the
  // input is written as `|` and a new line as `;`.
  const real = (process.env.PATH ?? "").split(delimiter).map((folder) => join(folder, "git")).find((file) => existsSync(file) && statSync(file).isFile());
  if (!real) throw new Error("git is not installed.");
  const recorder = join(top, "bin", "git");
  mkdirSync(dirname(recorder));
  writeFileSync(recorder, [
    "#!/bin/sh",
    'input=$(/usr/bin/mktemp "${LW_GIT_LOG}.input.XXXXXX") || exit 97',
    '/bin/cat > "$input"',
    "{",
    '  printf "git"; for one in "$@"; do printf " [%s]" "$one"; done; printf "\\n"',
    '  printf "  prompt=%s author=%s <%s> %s committer=%s <%s> %s\\n" "$GIT_TERMINAL_PROMPT" "$GIT_AUTHOR_NAME" "$GIT_AUTHOR_EMAIL" "$GIT_AUTHOR_DATE" "$GIT_COMMITTER_NAME" "$GIT_COMMITTER_EMAIL" "$GIT_COMMITTER_DATE" | /usr/bin/tr "\\n" ";"; printf "\\n"',
    '  printf "  input="; /usr/bin/tr "\\0\\n" "|;" < "$input"; printf "\\n"',
    '} >> "$LW_GIT_LOG"',
    `'${real}' "$@" < "$input"`,
    "code=$?",
    '/bin/rm -f "$input"',
    'printf "  ended %s\\n" "$code" >> "$LW_GIT_LOG"',
    "exit $code",
    "",
  ].join("\n"));
  chmodSync(recorder, 0o755);

  let differences = 0;
  try {
    for (const [name, { steps, commands = true, words = true }] of Object.entries(SESSIONS)) {
      const work = join(top, name.replaceAll(" ", "-"));
      const left = {};
      for (const side of SIDES) left[side] = await live(side, steps, { work, admin, sql, recorder });
      const { node, rust } = left;
      console.log(`\n${name}: ${steps.filter((step) => step.edits || step.restore).length} changes through each server.`);
      const parts = [
        ["history", "the commits", "commits with the same names, trees, authors, committers, dates and messages"],
        ["held", "the files that git holds", "files in the last commit, with the same names of their contents"],
        ["files", "the files of the folder", "files in the folder, with the same bytes"],
        ["sent", "the commits of the remote", "commits in the remote"],
        ["commands", "the commands of git", "lines of commands of git: the same arguments, input and environment, in the same order"],
        ["said", "what the server says of its mirror", "lines in the log of the server about the mirror"],
      ];
      for (const [key, title, same] of parts) {
        if (key === "commands" && !commands) {
          console.log(`  ${node.commands.length} and ${rust.commands.length} lines of commands of git, not compared: how many changes a copy finds is a matter of time.`);
          continue;
        }
        if (key === "said" && !words) {
          console.log(`  ${node.said.length} and ${rust.said.length} lines in the log of the server about the mirror, not compared: the disk refused, and each server says so in the words of its language.`);
          for (const side of SIDES) for (const line of left[side].said) console.log(`    ${side}: ${line}`);
          continue;
        }
        for (const side of SIDES) writeFileSync(join(work, `${key}.${side}.txt`), `${left[side][key].join("\n")}\n`);
        const diff = spawnSync("diff", ["--text", "-U", "2", "--label", "node", "--label", "rust", join(work, `${key}.node.txt`), join(work, `${key}.rust.txt`)], { encoding: "utf8" });
        if (diff.status === 0) {
          console.log(`  ${node[key].length} ${same}.`);
        } else {
          differences += 1;
          console.log(`  ${title} differ:\n${diff.stdout}`);
        }
      }
      if (node.status || rust.status) {
        differences += 1;
        console.log(`  the folder holds what git does not: node ${JSON.stringify(node.status)}, rust ${JSON.stringify(rust.status)}`);
      }
      // The history of the Node server, to read: the Rust one is the same when nothing differs.
      for (const commit of node.history) {
        const lines = commit.split("\n");
        console.log(`    ${lines[0].slice(7, 17)} ${lines[2].slice(7)} | ${lines[3].slice(10).replace(/ <.*> /, " ")} | ${JSON.stringify(lines[5])} | ${lines.filter((line) => /^(Approved-By|Wiki-Revision): /.test(line)).join(", ")}`);
      }
      if (words) for (const line of node.said) console.log(`    ${line}`);
    }
  } finally {
    // `KEEP=1 node tools/compare/mirror.mjs` leaves the folders, to read what differs.
    if (process.env.KEEP) console.log(`\nKept: ${top}`);
    else rmSync(top, { recursive: true, force: true });
  }
  console.log(differences ? `\n${differences} parts differ.` : "\nThe two servers write the same history of git.");
  process.exit(differences ? 1 : 0);
}

await main();
