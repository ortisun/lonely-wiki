// Sends the same requests to the Node server and to the Rust server, each on a new database,
// and prints where the answers differ. While both servers exist, this is how a module that is
// ported is shown to answer as the one it replaces (docs/server-in-rust.md).
//
//   pnpm compare              every file of tools/compare/requests
//   pnpm compare principals   one of them
//
// A file of requests exports one function, which gets `ask` and the token of the owner, and
// may export `env`, the variables that both servers start with. tools/compare/helpers.mjs has
// what several files need. A file asks only addresses that the Rust server has built, so no
// difference is the result to expect. The databases are made in the PostgreSQL of the tests (`TEST_DATABASE_URL`, or the
// container of tools/test-db.sh) and dropped at the end.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "../..");

// What changes from one run to the next, and says nothing about the server.
const mask = (text) =>
  text
    .replace(/lwt?_[A-Za-z0-9_-]{20,}/g, "<token>")
    .replace(/\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z/g, "<time>")
    .replace(/"secret":"[A-Z2-7]{32}"/g, '"secret":"<secret>"')
    .replace(/secret=[A-Z2-7]{32}/g, "secret=<secret>")
    .replace(/"qr":\[[^\]]*\]/g, '"qr":[<qr>]')
    .replace(/"code":"\s*\d{6}\s*"/g, '"code":"<code>"')
    .replace(/"[0-9a-z]{4}-[0-9a-z]{4}-[0-9a-z]{4}"/g, '"<recovery code>"')
    .replace(/"[0-9A-Z]{4} [0-9A-Z]{4} [0-9A-Z]{4}"/g, '"<recovery code>"')
    .replace(/127\.0\.0\.1:\d+/g, "<host>");

const SHOWN = ["content-type", "cache-control", "content-security-policy", "x-content-type-options", "referrer-policy", "x-robots-tag", "vary", "location", "content-disposition"];

/** What one server answers to the requests of a file, as lines to compare. */
async function talk(requests, base, ownerToken) {
  const lines = [];
  let step = 0;
  async function ask(method, path, { cookie = "", body, headers = {}, raw, note = "" } = {}) {
    const reads = method === "GET" || method === "HEAD";
    const sent = { ...(cookie ? { cookie } : {}), ...(reads ? {} : { "content-type": "application/json" }), ...headers };
    for (const key of Object.keys(sent)) if (sent[key] === null) delete sent[key];
    const init = { method, headers: sent, redirect: "manual" };
    if (raw !== undefined) init.body = raw;
    else if (!reads) init.body = JSON.stringify(body ?? {});
    // A request that fails to be sent names itself and its server, so that it can be found.
    const response = await fetch(base + path, init).catch((error) => {
      throw new Error(`${method} ${path} ${note} to ${base} was not answered: ${error.cause?.message ?? error.message}`, { cause: error });
    });
    const text = await response.text();
    const shown = SHOWN.filter((name) => response.headers.has(name)).map((name) => `${name}: ${response.headers.get(name)}`);
    const cookies = response.headers.getSetCookie();
    const said = mask(text);
    lines.push(
      mask(`#${++step} ${method} ${path} ${note} ${JSON.stringify(headers)} ${raw !== undefined ? `raw(${String(raw).length})` : JSON.stringify(body ?? null)}`),
      `  -> ${response.status} ${said.length > 2000 ? `${said.slice(0, 2000)}…(${said.length})` : said}`,
      ...shown.map((line) => `  ${line}`),
      ...cookies.map((one) => mask(`  set-cookie: ${one}`)),
    );
    let json = null;
    try {
      json = JSON.parse(text);
    } catch {}
    // The cookies that the answer gives, without the ones that it takes away.
    const kept = cookies.map((one) => one.split(";")[0]).filter((one) => !one.endsWith("="));
    return { status: response.status, text, json, cookie: kept.join("; ") };
  }
  await requests({ ask, base, ownerToken });
  return { lines, requests: step };
}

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
async function start(command, args, env) {
  const port = await freePort();
  const child = spawn(command, args, { cwd: root, env: { PATH: process.env.PATH, HOME: process.env.HOME, HOST: "127.0.0.1", PORT: String(port), WIKI_OWNER: "owner", ...env }, stdio: ["ignore", "pipe", "pipe"] });
  let log = "";
  child.stdout.on("data", (chunk) => (log += chunk));
  child.stderr.on("data", (chunk) => (log += chunk));
  const base = `http://127.0.0.1:${port}`;
  const until = Date.now() + 60_000;
  for (;;) {
    const token = /sign-in#(lw_\S+)/.exec(log)?.[1];
    const up = token && (await fetch(`${base}/health`).then((answer) => answer.ok, () => false));
    if (up) return { child, base, token };
    if (child.exitCode !== null || Date.now() > until) {
      child.kill();
      throw new Error(`${command} did not start:\n${mask(log)}`);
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

async function main() {
  const admin = process.env.TEST_DATABASE_URL || execFileSync(join(root, "tools/test-db.sh"), { encoding: "utf8" }).trim();
  const built = spawnSync("cargo", ["build", "--quiet", "-p", "lonely-wiki-server"], { cwd: root, stdio: "inherit" });
  if (built.status !== 0) process.exit(1);
  const { Client } = createRequire(join(root, "apps/server/package.json"))("pg");
  const sql = async (text) => {
    const client = new Client({ connectionString: admin });
    await client.connect();
    try {
      await client.query(text);
    } finally {
      await client.end();
    }
  };
  const folder = join(root, "tools/compare/requests");
  const asked = process.argv.slice(2);
  const names = asked.length ? asked : readdirSync(folder).filter((name) => name.endsWith(".mjs")).map((name) => basename(name, ".mjs")).sort();
  const work = mkdtempSync(join(tmpdir(), "lonely-wiki-compare-"));
  let differences = 0;
  try {
    for (const name of names) {
      const module = await import(pathToFileURL(join(folder, `${name}.mjs`)).href);
      const lines = {};
      let requests = 0;
      for (const side of ["node", "rust"]) {
        const database = `lw_compare_${side}_${process.pid}`;
        await sql(`drop database if exists ${database} with (force)`);
        await sql(`create database ${database}`);
        const url = new URL(admin);
        url.pathname = `/${database}`;
        const env = { DATABASE_URL: url.href, WIKI_DATA: join(work, `${name}-${side}`), ...(module.env ?? {}) };
        const server = side === "node" ? await start(process.execPath, ["apps/server/src/main.ts"], env) : await start(join(root, "target/debug/lonely-wiki"), [], env);
        try {
          ({ lines: lines[side], requests } = await talk(module.default, server.base, server.token));
        } finally {
          await stop(server.child);
          await sql(`drop database if exists ${database} with (force)`);
        }
        writeFileSync(join(work, `${name}.${side}.txt`), `${lines[side].join("\n")}\n`);
      }
      const diff = spawnSync("diff", ["--text", "-U", "3", "--label", "node", "--label", "rust", join(work, `${name}.node.txt`), join(work, `${name}.rust.txt`)], { encoding: "utf8" });
      if (diff.status === 0) {
        console.log(`${name}: ${requests} requests, the two servers answer the same.`);
      } else {
        differences += 1;
        console.log(`${name}: ${requests} requests, and the answers differ:\n${diff.stdout}`);
      }
    }
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
  process.exit(differences ? 1 : 0);
}

await main();
