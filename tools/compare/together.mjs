// Writes one page together against the Node server and against the Rust server, each on a new
// database, and prints where the two differ. A request file of tools/compare/requests asks
// addresses one after the other; a session is a WebSocket that both ends write to, so it has
// this command of its own (docs/server-in-rust.md, "Writing together").
//
//   node tools/compare/together.mjs            the session, then the probes
//   node tools/compare/together.mjs session    the session alone
//   node tools/compare/together.mjs probes     the probes alone
//   node tools/compare/together.mjs --slow     adds the cursor that nobody renews for 30 seconds
//   node tools/compare/together.mjs --hang     adds the number that the Node server never
//                                              finishes writing: its process is killed a second later
//
// The session is the browser's own module, `apps/web/src/together.ts`, imported as it is and
// run in Node: the same `Session` that the editor opens, with the same yjs, y-protocols and
// lib0. What a browser gives it and Node does not is stood in for, and nothing else:
// `location`, `addEventListener`, and a `WebSocket` that sends the `Origin` of the page and
// the cookie of the person, and keeps every frame that crosses. The edits are made as
// y-codemirror.next makes them: a delete and an insert on the text in one transaction.
//
// The probes are what a browser never sends, and the limits: one or two raw connections that
// send something, and what comes back. The probes in which the two servers are known to
// differ are in `KNOWN`, each with its reason; any other difference fails the command, and so
// does a probe of `KNOWN` in which they no longer differ.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { randomBytes, webcrypto } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import net from "node:net";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "../..");

/** A package as the screens import it, so that this file and they share one copy of it. */
function library(specifier, from = "apps/web") {
  const [name, ...rest] = specifier.split("/");
  const manifest = createRequire(join(root, from, "package.json")).resolve(`${name}/package.json`);
  let entry = JSON.parse(readFileSync(manifest, "utf8")).exports[rest.length ? `./${rest.join("/")}` : "."];
  while (typeof entry === "object") entry = entry.import ?? entry.default;
  return import(pathToFileURL(join(dirname(manifest), entry)).href);
}

const PAGE = "# Clearing\n\nThe bank sends the files at night.\n\nThe shop is paid the next day.\n";
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

// The probes in which the two servers differ, and why. docs/server-in-rust.md lists them.
const KNOWN = {
  "a connection of nobody, from the screens of the wiki": "The guard of the Rust server answers before the session does, as for every address of the API: the status is the same, with words.",
  "a connection of nobody, from another site": "The guard of the Rust server answers 401 before the origin is looked at. The Node server looks at the origin first and answers 403.",
  "a cookie that is not written as an address writes it": "The Node server answers 500, since `decodeURIComponent` throws. The guard of the Rust server reads it as no session.",
  "a WebSocket asked of another address": "The Node server cuts the connection: only the sessions take a WebSocket. The Rust server answers it as any request to that address, here with 404.",
  "a cursor nested 5,000 deep": "The Rust server reads a cursor no deeper than 128, and closes the connection. The Node server sends it on.",
  "what is written after the wiki closed the connection": "The Node server goes on taking what a connection writes after it told it to leave, until the connection answers or 30 seconds pass. The Rust server takes nothing more.",
  "what a browser that joins is given while an update waits": "The Node server gives a browser that joins the update that waits, inside the whole document. The Rust server gives the document without it, and the browser gets those words when they go in: `yrs` panics when it writes back some updates that wait. Both browsers end with the same text.",
  "an update whose beginning never came, and a save meanwhile": "The Rust server does not save while an update waits for another, since `yrs` leaves it out of the text. The Node server saves the text without it.",
  "a number that the Node server never finishes writing": "The Node server reads the number as Infinity and never finishes writing it back: it answers nobody after it. The Rust server closes the connection.",
};

// ---------------------------------------------------------------------------------------------
// the two servers

const freePort = () =>
  new Promise((done, failed) => {
    const server = net.createServer();
    server.once("error", failed);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => done(port));
    });
  });

const masked = (text) => text.replace(/lwt?_[A-Za-z0-9_-]{20,}/g, "<token>");

/** A server on a new database, with the people of the test and one page. */
async function world(side, admin, work) {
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
  const database = `lw_together_${side}_${process.pid}_${randomBytes(3).toString("hex")}`;
  await sql(`create database ${database}`);
  const url = new URL(admin);
  url.pathname = `/${database}`;
  const port = await freePort();
  const [command, args] = side === "node" ? [process.execPath, ["apps/server/src/main.ts"]] : [join(root, "target/debug/lonely-wiki"), []];
  const env = { PATH: process.env.PATH, HOME: process.env.HOME, HOST: "127.0.0.1", PORT: String(port), WIKI_OWNER: "owner", DATABASE_URL: url.href, WIKI_DATA: join(work, `${database}`) };
  const child = spawn(command, args, { cwd: root, env, stdio: ["ignore", "pipe", "pipe"] });
  let log = "";
  child.stdout.on("data", (chunk) => (log += chunk));
  child.stderr.on("data", (chunk) => (log += chunk));
  const base = `http://127.0.0.1:${port}`;
  const stop = async () => {
    if (child.exitCode === null && child.signalCode === null) {
      const gone = new Promise((done) => child.once("exit", done));
      child.kill();
      // A server that no longer answers does not hear the first signal.
      const hard = setTimeout(() => child.kill("SIGKILL"), 2000);
      await gone;
      clearTimeout(hard);
    }
    await sql(`drop database if exists ${database} with (force)`);
  };
  try {
    let token;
    for (const until = Date.now() + 60_000; ; await sleep(50)) {
      token = /sign-in#(lw_\S+)/.exec(log)?.[1];
      if (token && (await fetch(`${base}/health`).then((answer) => answer.ok, () => false))) break;
      if (child.exitCode !== null || Date.now() > until) throw new Error(`${side} did not start:\n${masked(log)}`);
    }
    const post = async (path, body, cookie = "") => {
      const answer = await fetch(base + path, { method: "POST", headers: { "content-type": "application/json", ...(cookie ? { cookie } : {}) }, body: JSON.stringify(body) });
      if (!answer.ok) throw new Error(`${side}: ${path} answered ${answer.status}: ${masked(await answer.text())}`);
      return { json: await answer.json(), cookie: answer.headers.getSetCookie().map((one) => one.split(";")[0]).join("; ") };
    };
    const cookie = { Ana: (await post("/api/session", { token })).cookie };
    const bearer = {};
    for (const [name, kind, role] of [["Eva", "person", "editor"], ["Bia", "person", "editor"], ["Caio", "person", "proposer"], ["Rui", "person", "reader"], ["Bot", "agent", "proposer"]]) {
      const made = (await post("/api/access", { name, kind, role }, cookie.Ana)).json;
      if (kind === "agent") bearer[name] = made.token;
      else cookie[name] = (await post("/api/session", { token: made.token })).cookie;
    }
    await post("/api/changes", { message: "x", publish: true, edits: [{ action: "write", path: "Clearing.md", content: PAGE, base_revision: null }] }, cookie.Ana);
    return { side, base, cookie, bearer, stop, kill: () => child.kill("SIGKILL"), log: () => masked(log) };
  } catch (error) {
    await stop();
    throw error;
  }
}

// ---------------------------------------------------------------------------------------------
// the session, in a process of its own: it stands in for the browser of one server

async function session() {
  const { base, cookie } = JSON.parse(process.env.TOGETHER_WORLD);
  const target = process.env.TOGETHER_SIDE;
  // The identifiers that a browser draws at random are drawn from a fixed sequence, so that
  // the browsers of the two servers write the same bytes.
  let state = 20261224;
  const draw = () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return (t ^ (t >>> 14)) >>> 0;
  };
  webcrypto.getRandomValues = (array) => {
    for (let at = 0; at < array.length; at += 1) array[at] = draw();
    return array;
  };
  const { WebSocket: Ws } = await library("ws", "apps/server");
  const Y = await library("yjs");

  globalThis.location = new URL(`${base}/edit/Clearing.md`);
  globalThis.addEventListener = () => undefined;
  globalThis.removeEventListener = () => undefined;
  const wire = {};
  let who = null;
  class BrowserSocket extends Ws {
    constructor(address) {
      const name = who;
      super(String(address), { headers: { origin: base, cookie: cookie[name] } });
      const log = (wire[name] ??= []);
      log.push({ open: String(address).replace(base.replace("http", "ws"), "") });
      this.on("message", (data, binary) => log.push({ in: binary ? Buffer.from(data).toString("hex") : String(data), binary }));
      this.on("close", (code) => log.push({ close: code }));
      const send = this.send.bind(this);
      this.send = (data) => {
        log.push({ out: typeof data === "string" ? data : Buffer.from(data).toString("hex"), binary: typeof data !== "string" });
        send(data);
      };
    }
  }
  globalThis.WebSocket = BrowserSocket;
  const { join: open } = await import(pathToFileURL(join(root, "apps/web/src/together.ts")).href);

  const until = async (what, label, limit = 20_000) => {
    for (const start = Date.now(); !(await what()); await sleep(10)) if (Date.now() - start > limit) throw new Error(`never: ${label}`);
  };
  const people = {};
  /** Opens the editor of a person: `join(path, report)` as `useTogether` calls it. */
  const enter = (name) => {
    who = name;
    const person = { name, shared: null };
    person.session = open("Clearing.md", (now) => (person.shared = now));
    // A connection that is tried again is opened by a timer: it is the same person.
    const connect = person.session.connect.bind(person.session);
    person.session.connect = () => {
      who = name;
      connect();
    };
    people[name] = person;
    return person;
  };
  const text = (person) => person.session.text.toString();
  /** One change of the editor, as y-codemirror.next applies it. */
  const change = (person, from, remove, insert) =>
    person.session.doc.transact(() => {
      if (remove) person.session.text.delete(from, remove);
      if (insert) person.session.text.insert(from, insert);
    });
  const cursor = (person, anchor, head = anchor) => {
    const at = (index) => Y.relativePositionToJSON(Y.createRelativePositionFromTypeIndex(person.session.text, index));
    person.session.awareness.setLocalStateField("cursor", { anchor: at(anchor), head: at(head) });
  };
  /** Where one person sees the cursor of another. */
  const seen = (viewer, of) => {
    const shown = viewer.session.awareness.getStates().get(of.session.doc.clientID);
    if (!shown?.cursor) return null;
    const where = (json) => Y.createAbsolutePositionFromRelativePosition(Y.createRelativePositionFromJSON(json), viewer.session.doc)?.index ?? null;
    return { name: shown.user?.name, color: shown.user?.color, anchor: where(shown.cursor.anchor), head: where(shown.cursor.head) };
  };
  const same = (...list) => list.every((person) => text(person) === text(list[0]));
  const steps = [];
  const note = (step, facts) => {
    steps.push({ step, ...facts });
    console.log(`  ${target}: ${step}`);
  };
  const ask = async (name, path, body) => {
    const answer = await fetch(base + path, { method: body ? "POST" : "GET", headers: { cookie: cookie[name], "content-type": "application/json", origin: base }, ...(body ? { body: JSON.stringify(body) } : {}) });
    return { status: answer.status, json: await answer.json().catch(() => null) };
  };
  /** The version of the page that the wiki has now. */
  const published = async () => {
    const history = (await ask("Ana", "/api/history?path=Clearing.md")).json;
    const list = Array.isArray(history) ? history : (history.revisions ?? []);
    const latest = list.reduce((most, one) => (one.id > most.id ? one : most));
    const revision = (await ask("Ana", `/api/revisions/${latest.id}`)).json;
    return { revision: latest.id, author: latest.author ?? revision.author, content: revision.content };
  };

  let failed = null;
  try {
    // 1. Two people open the same page.
    const eva = enter("Eva");
    await until(() => eva.shared?.stage === "together", "Eva is in the session");
    const bia = enter("Bia");
    await until(() => bia.shared?.stage === "together" && eva.shared.people.length === 2 && bia.shared.people.length === 2, "Bia is in the session");
    note("two people opened the page", { texts: [text(eva), text(bia)], hello: [eva.shared.me, bia.shared.me], seed: eva.shared.seed, people: eva.shared.people });
    const seed = eva.shared.seed;

    // 2. Both type at once, a character at a time: Eva in the first paragraph, Bia at the end.
    const first = "Every day, às 2h, ação 😀 — ";
    const last = "\nThe fee is taken first: 1,5 % 🧾.\n";
    const [a, b] = [[...first], [...last]];
    let at = text(eva).indexOf("The bank");
    for (let k = 0; k < Math.max(a.length, b.length); k += 1) {
      if (a[k]) {
        change(eva, at, 0, a[k]);
        at += a[k].length;
        cursor(eva, at);
      }
      if (b[k]) {
        change(bia, text(bia).length, 0, b[k]);
        cursor(bia, text(bia).length);
      }
      if (k % 7 === 0) await sleep(1);
    }
    await until(() => same(eva, bia) && text(eva).includes(first) && text(eva).endsWith(last), "both have what both typed");
    await until(() => seen(eva, bia)?.anchor === text(eva).length && seen(bia, eva)?.anchor === text(bia).indexOf("The bank"), "each sees the cursor of the other where it is");
    note("both typed at once", { text: text(eva), cursors: { "Bia as Eva sees": seen(eva, bia), "Eva as Bia sees": seen(bia, eva) } });

    // 3. Someone joins late, and three type at once.
    const caio = enter("Caio");
    await until(() => caio.shared?.stage === "together" && caio.shared.people.length === 3 && same(eva, bia, caio), "Caio has the text");
    await until(() => seen(caio, eva)?.name === "Eva" && seen(caio, bia)?.name === "Bia", "Caio sees the cursors that were there");
    note("a third person joined late", { text: text(caio), people: caio.shared.people, cursors: { Eva: seen(caio, eva), Bia: seen(caio, bia) } });
    for (let k = 0; k < 30; k += 1) {
      change(eva, text(eva).indexOf("Clearing"), 0, "é");
      change(bia, text(bia).length, 0, "😀");
      change(caio, text(caio).indexOf("The shop"), 0, k % 3 ? "x" : "漢");
      if (k % 5 === 0) change(caio, text(caio).indexOf("The shop") - 1, 1, "");
      if (k % 4 === 0) await sleep(1);
    }
    await until(() => same(eva, bia, caio) && text(eva).includes("é".repeat(30)) && text(eva).endsWith("😀".repeat(30)), "three have what three typed");
    note("three typed at once", { units: text(eva).length, has: ["é".repeat(30), "😀".repeat(30)].map((piece) => text(eva).includes(piece)) });

    // 4. A connection drops. Eva goes on writing, and so do the others. She comes back by herself.
    const before = text(eva);
    eva.session.socket.terminate();
    await until(() => eva.shared.stage === "away" && bia.shared.people.length === 2, "the others see that Eva is away");
    await until(() => seen(bia, eva) === null, "the cursor of Eva is gone for the others");
    change(eva, text(eva).length, 0, "Written on the train, sem ligação. 🚆\n");
    change(eva, text(eva).indexOf("at night"), "at night".length, "at dawn");
    change(bia, text(bia).indexOf("The shop"), 0, "Meanwhile, Bia wrote this. ");
    change(caio, 0, 0, "<!-- Caio --> ");
    await until(() => eva.shared.stage === "together" && same(eva, bia, caio), "Eva is back and all three have everything");
    await until(() => seen(bia, eva)?.name === "Eva", "the cursor of Eva is back for the others");
    const after = text(eva);
    note("a connection dropped and came back with what was written away", {
      once: after.split("Clearing\n").length === 2,
      has: ["Written on the train, sem ligação. 🚆\n", "at dawn", "Meanwhile, Bia wrote this. ", "<!-- Caio --> "].map((piece) => after.includes(piece)),
      grew: after.length - before.length,
      connections: wire.Eva.filter((one) => one.open).map((one) => one.open),
    });

    // 5. Eva undoes her last words: an undo of her own words only.
    eva.session.binding.undo.undo();
    await until(() => same(eva, bia, caio), "all three have the undo");
    note("one person undid her words", { units: text(eva).length, kept: text(eva).includes("Meanwhile, Bia wrote this. ") && text(eva).includes("<!-- Caio --> ") });

    // 6. A paste of about 100,000 characters.
    const paste = "A pasted line, colada de uma vez: ação, 😀, 漢字.\n".repeat(2000);
    change(caio, text(caio).length, 0, paste);
    await until(() => same(eva, bia, caio) && text(eva).endsWith(paste), "all three have the paste");
    note("a large paste", { pasted: paste.length, units: text(eva).length });

    // 7. Bia, who publishes, saves: the text of the session is a version of the wiki, under her name.
    const saved = await ask("Bia", "/api/together/save", { path: "Clearing.md", message: "Three of us", publish: true, vector: bia.session.vector(), edits: [] });
    await until(() => [eva, bia, caio].every((person) => person.shared.news?.what === "published"), "everyone is told of the version");
    const version = await published();
    note("an editor saved", { status: saved.status, saved: saved.json?.status, author: version.author, equal: version.content === text(bia), base: [eva, bia, caio].map((person) => person.shared.base === version.revision), by: eva.shared.news.by });

    // 8. Caio, who does not publish, writes a line and saves: a proposal, and the session goes on.
    change(caio, text(caio).length, 0, "A line that Caio proposes.\n");
    await until(() => same(eva, bia, caio), "all three have the line of Caio");
    const proposed = await ask("Caio", "/api/together/save", { path: "Clearing.md", message: "One more line", publish: false, vector: caio.session.vector(), edits: [] });
    await until(() => [eva, bia, caio].every((person) => person.shared.news?.what === "proposed"), "everyone is told of the proposal");
    const still = await published();
    note("a proposer saved", { status: proposed.status, saved: proposed.json?.status, by: eva.shared.news.by, "the wiki has the version of before": still.revision === version.revision && still.content === version.content, base: [eva, bia, caio].map((person) => person.shared.base === version.revision) });

    // 9. Bia closes the editor. The others go on.
    bia.session.leave();
    await until(() => eva.shared.people.length === 2 && caio.shared.people.length === 2, "the others see that Bia left");
    change(eva, 0, 0, "After Bia left. ");
    await until(() => same(eva, caio), "the two that stay go on");
    note("one person left on purpose", { people: eva.shared.people, text: text(eva).slice(0, 60) });

    // 10. Everyone leaves on purpose: the session ends with its text, and the next one starts
    // from the version that the wiki has, so a browser that kept the old text is told so.
    eva.session.leave();
    await until(() => caio.shared.people.length === 1, "Caio sees that Eva left");
    caio.session.leave();
    const late = await new Promise((done) => {
      const words = [];
      const socket = new Ws(`${base.replace("http", "ws")}/api/together?path=Clearing.md&seed=${seed}`, { headers: { origin: base, cookie: cookie.Ana } });
      socket.on("message", (data, binary) => !binary && words.push(JSON.parse(String(data)).type));
      socket.on("close", (code) => done({ code, words }));
      socket.on("error", () => done({ code: null, words }));
    });
    const alone = await ask("Eva", "/api/together/save", { path: "Clearing.md", message: "", publish: true, vector: "AA==", edits: [] });
    note("everyone left", { "a browser with the old text": late, "a save with no session": [alone.status, alone.json?.error] });
  } catch (error) {
    failed = error.message;
    console.log(`  ${target}: FAILED: ${failed}`);
  }
  const ends = Object.fromEntries(Object.entries(people).map(([name, person]) => [name, { stage: person.shared?.stage, why: person.shared?.why }]));
  writeFileSync(process.env.TOGETHER_OUT, JSON.stringify({ target, failed, steps, ends, wire }));
  process.exit(failed ? 1 : 0);
}

/** Runs the session against one server, and gives what it wrote down. */
async function played(side, admin, work) {
  const server = await world(side, admin, work);
  try {
    const out = join(work, `session-${side}.json`);
    const env = { ...process.env, TOGETHER_SIDE: side, TOGETHER_WORLD: JSON.stringify({ base: server.base, cookie: server.cookie }), TOGETHER_OUT: out };
    const child = spawn(process.execPath, [import.meta.filename, "--play"], { env, stdio: "inherit" });
    await new Promise((done) => child.once("exit", done));
    return JSON.parse(readFileSync(out, "utf8"));
  } finally {
    await server.stop();
  }
}

/** Compares two runs of the session: what each step ended with, and every frame that crossed. */
async function compared(a, b) {
  const Y = await library("yjs");
  const decoding = await library("lib0/decoding");
  let differences = 0;
  const say = (line) => console.log(line);
  say(`\nThe session: ${a.target} ${a.failed ? `FAILED (${a.failed})` : "ran to its end"}, ${b.target} ${b.failed ? `FAILED (${b.failed})` : "ran to its end"}.`);
  if (a.failed || b.failed) differences += 1;
  let equal = 0;
  for (const [index, step] of a.steps.entries()) {
    if (JSON.stringify(step) === JSON.stringify(b.steps[index])) equal += 1;
    else {
      differences += 1;
      say(`  A STEP DIFFERS: ${step.step}\n    ${a.target}: ${JSON.stringify(step).slice(0, 600)}\n    ${b.target}: ${JSON.stringify(b.steps[index]).slice(0, 600)}`);
    }
  }
  say(`  Steps whose facts (texts, people, cursors, answers) are equal: ${equal} of ${a.steps.length}.`);
  const ends = JSON.stringify(a.ends) === JSON.stringify(b.ends);
  if (!ends) differences += 1;
  say(`  How each person ended: ${ends ? "equal" : `${JSON.stringify(a.ends)} against ${JSON.stringify(b.ends)}`}.`);

  /** A frame as what it is. */
  const read = (frame) => {
    if (frame.open) return { dir: "open", kind: "open", key: `open ${frame.open}` };
    if (frame.close !== undefined) return { dir: "close", kind: "close", key: `close ${frame.close}` };
    const dir = frame.in === undefined ? "out" : "in";
    const data = frame.in ?? frame.out;
    if (!frame.binary) return { dir, kind: `words ${JSON.parse(data).type}`, key: `${dir} ${data}` };
    const decoder = decoding.createDecoder(Buffer.from(data, "hex"));
    if (decoding.readVarUint(decoder) === 0) {
      const step = decoding.readVarUint(decoder);
      return { dir, kind: ["sync step 1", "sync step 2", "sync update"][step], key: `${dir} ${data}`, step, payload: decoding.readVarUint8Array(decoder) };
    }
    const update = decoding.createDecoder(decoding.readVarUint8Array(decoder));
    const entries = [];
    for (let left = decoding.readVarUint(update); left > 0; left -= 1) entries.push([decoding.readVarUint(update), decoding.readVarUint(update), decoding.readVarString(update)]);
    return { dir, kind: "awareness", key: `${dir} ${data}`, entries };
  };
  /** What a frame says, when its bytes are not the same: the same words in another order. */
  const meaning = (one) => {
    if (one.kind === "awareness") return `awareness ${JSON.stringify([...one.entries].sort((x, y) => x[0] - y[0]))}`;
    if (one.step === 0) return `step 1 ${JSON.stringify([...Y.decodeStateVector(one.payload)].sort((x, y) => x[0] - y[0]))}`;
    if (one.payload) {
      const { structs, ds } = Y.decodeUpdate(one.payload);
      const blocks = structs.map((block) => [block.id.client, block.id.clock, block.length, block.constructor.name, block.content?.getContent?.().join("") ?? ""]);
      const deleted = [...ds.clients].map(([client, ranges]) => [client, ranges.map((range) => [range.clock, range.len])]).sort((x, y) => x[0] - y[0]);
      return `${one.kind} ${JSON.stringify([blocks.sort((x, y) => x[0] - y[0] || x[1] - y[1]), deleted])}`;
    }
    return one.key;
  };
  const total = { frames: [0, 0], exact: 0, meant: 0, only: 0 };
  for (const name of Object.keys(a.wire)) {
    const [fa, fb] = [a.wire[name].map(read), (b.wire[name] ?? []).map(read)];
    total.frames[0] += fa.length;
    total.frames[1] += fb.length;
    const sent = (list) => JSON.stringify(list.filter((one) => one.dir === "out").map((one) => one.key));
    const order = fa.length === fb.length && fa.every((one, index) => one.key === fb[index].key);
    const got = (list) => list.filter((one) => one.dir !== "out");
    const left = new Map();
    for (const one of got(fb)) left.set(one.key, (left.get(one.key) ?? 0) + 1);
    const lone = [];
    let exact = 0;
    for (const one of got(fa)) {
      if (left.get(one.key)) {
        left.set(one.key, left.get(one.key) - 1);
        exact += 1;
      } else lone.push(one);
    }
    const rest = got(fb).filter((one) => {
      if (!left.get(one.key)) return false;
      left.set(one.key, left.get(one.key) - 1);
      return true;
    });
    let meant = 0;
    const only = [];
    for (const one of lone) {
      const found = rest.findIndex((other) => other.kind === one.kind && meaning(other) === meaning(one));
      if (found >= 0) {
        rest.splice(found, 1);
        meant += 1;
      } else only.push(`only ${a.target}: ${meaning(one).slice(0, 300)}`);
    }
    only.push(...rest.map((one) => `only ${b.target}: ${meaning(one).slice(0, 300)}`));
    total.exact += exact;
    total.meant += meant;
    total.only += only.length;
    say(`  ${name}: ${fa.length} frames with ${a.target}, ${fb.length} with ${b.target}. Sent the same, in order: ${sent(fa) === sent(fb)}. Received: ${exact} the same bytes, ${meant} that say the same in other bytes, ${only.length} that only one server sent. The same bytes in the same order: ${order}.`);
    if (!order) {
      // Two people wrote at once: which of their frames a server sends on first is a matter of time.
      const at = fa.findIndex((one, index) => one.key !== fb[index]?.key);
      say(`    The order differs first at frame ${at}: ${a.target} has ${fa[at]?.dir} ${fa[at]?.kind} there, ${b.target} has ${fb[at]?.dir} ${fb[at]?.kind}.`);
    }
    for (const line of only) say(`    ${line}`);
  }
  if (total.only) differences += 1;
  say(`  All connections: ${total.frames[0]} frames with ${a.target}, ${total.frames[1]} with ${b.target}; ${total.exact} received frames are the same bytes, ${total.meant} say the same in other bytes, ${total.only} came from one server only.`);
  return differences;
}

// ---------------------------------------------------------------------------------------------
// the probes

async function probed(server, { slow, hang }) {
  const { WebSocket } = await library("ws", "apps/server");
  const Y = await library("yjs");
  const decoding = await library("lib0/decoding");
  const encoding = await library("lib0/encoding");
  const { base, cookie, bearer, side } = server;
  const socketBase = base.replace("http", "ws");
  const bytes = (write) => {
    const encoder = encoding.createEncoder();
    write(encoder);
    return encoding.toUint8Array(encoder);
  };
  const sync = (step, payload) =>
    bytes((e) => {
      encoding.writeVarUint(e, 0);
      encoding.writeVarUint(e, step);
      encoding.writeVarUint8Array(e, payload);
    });
  const aware = (entries) =>
    bytes((e) => {
      encoding.writeVarUint(e, 1);
      encoding.writeVarUint8Array(e, bytes((inner) => {
        encoding.writeVarUint(inner, entries.length);
        for (const [client, clock, shown] of entries) {
          encoding.writeVarUint(inner, client);
          encoding.writeVarUint(inner, clock);
          encoding.writeVarString(inner, typeof shown === "string" ? shown : JSON.stringify(shown));
        }
      }));
    });
  const nothing = () => Y.encodeStateVector(new Y.Doc());
  /** A frame as what it says, without what differs by chance. */
  const read = (data, binary) => {
    if (!binary) return String(data);
    const decoder = decoding.createDecoder(new Uint8Array(data));
    const kind = decoding.readVarUint(decoder);
    if (kind === 0) {
      const step = decoding.readVarUint(decoder);
      const payload = decoding.readVarUint8Array(decoder);
      if (step === 0) return `step1 ${JSON.stringify([...Y.decodeStateVector(payload)].sort((x, y) => x[0] - y[0]))}`;
      const doc = new Y.Doc();
      Y.applyUpdate(doc, payload);
      const { structs } = Y.decodeUpdate(payload);
      return `${step === 1 ? "step2" : "update"} structs=${structs.length} units=${structs.reduce((sum, one) => sum + one.length, 0)} text=${JSON.stringify(doc.getText("text").toString().slice(0, 40))}`;
    }
    const update = decoding.createDecoder(decoding.readVarUint8Array(decoder));
    const entries = [];
    for (let left = decoding.readVarUint(update); left > 0; left -= 1) entries.push([decoding.readVarUint(update), decoding.readVarUint(update), decoding.readVarString(update)]);
    return `awareness ${JSON.stringify(entries)}`;
  };
  const api = async (who, path, body) => {
    const answer = await fetch(base + path, { method: body ? "POST" : "GET", headers: { ...(cookie[who] ? { cookie: cookie[who] } : {}), "content-type": "application/json", origin: base }, ...(body ? { body: JSON.stringify(body) } : {}) });
    return { status: answer.status, text: await answer.text() };
  };
  let pages = 0;
  const page = async (content = "Some text.\n") => {
    pages += 1;
    const path = `Probe${pages}.md`;
    await api("Ana", "/api/changes", { message: "x", publish: true, edits: [{ action: "write", path, content, base_revision: null }] });
    return path;
  };
  const open = (who, path, { seed, quiet = false, headers } = {}) =>
    new Promise((done) => {
      const address = `${socketBase}/api/together${path === null ? "" : `?path=${encodeURIComponent(path)}`}${seed === undefined ? "" : `&seed=${seed}`}`;
      const socket = new WebSocket(address, { headers: headers ?? { origin: base, ...(cookie[who] ? { cookie: cookie[who] } : {}), ...(bearer[who] ? { authorization: `Bearer ${bearer[who]}` } : {}) } });
      const one = { socket, frames: [], closed: null, refused: null, pongs: 0 };
      socket.on("message", (data, binary) => one.frames.push(read(data, binary)));
      socket.on("close", (code) => {
        one.closed = code;
        done(one);
      });
      socket.on("unexpected-response", (_request, response) => {
        let body = "";
        response.on("data", (chunk) => (body += chunk));
        response.on("end", () => {
          one.refused = `${response.statusCode} ${response.statusMessage}${body ? `, with words` : ", with no words"}`;
          done(one);
        });
      });
      socket.on("error", () => undefined);
      socket.on("pong", () => (one.pongs += 1));
      socket.on("open", () => {
        if (!quiet) socket.send(sync(0, nothing()));
        done(one);
      });
    });
  /** A connection that never answers a close, as no browser is: what it writes after one. */
  const deaf = (who, path) =>
    new Promise((done) => {
      const { port } = new URL(base);
      const socket = net.connect(Number(port), "127.0.0.1", () =>
        socket.write(`GET /api/together?path=${encodeURIComponent(path)} HTTP/1.1\r\nHost: 127.0.0.1:${port}\r\nOrigin: ${base}\r\nCookie: ${cookie[who]}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${randomBytes(16).toString("base64")}\r\n\r\n`));
      let head = "";
      const send = (payload) => {
        const mask = randomBytes(4);
        const length = payload.length < 126 ? Buffer.from([0x82, 0x80 | payload.length]) : Buffer.from([0x82, 0x80 | 126, payload.length >> 8, payload.length & 255]);
        socket.write(Buffer.concat([length, mask, Buffer.from(payload).map((byte, at) => byte ^ mask[at % 4])]));
      };
      socket.on("data", (chunk) => {
        if (head.includes("\r\n\r\n")) return;
        head += chunk.toString("latin1");
        if (head.includes("\r\n\r\n")) done({ send, end: () => socket.destroy() });
      });
      socket.on("error", () => undefined);
    });
  /** What a connection got after it settled. */
  const settle = async (one, ms = 250) => {
    await sleep(ms);
    return { frames: one.frames.splice(0), closed: one.closed };
  };
  const alive = async (one) => {
    one.frames.length = 0;
    if (one.socket.readyState !== WebSocket.OPEN) return false;
    one.socket.send(sync(0, nothing()));
    await sleep(200);
    return one.frames.some((frame) => frame.startsWith("step2"));
  };
  const probes = {};
  const probe = async (name, body) => {
    try {
      probes[name] = await body();
    } catch (error) {
      probes[name] = { error: error.message };
    }
  };
  const one = (name, send, { after = () => ({}), who = "Eva" } = {}) =>
    probe(name, async () => {
      const a = await open(who, await page());
      await settle(a);
      await send(a);
      const got = await settle(a, 400);
      const result = { ...got, alive: await alive(a), ...(await after(a)) };
      a.socket.close();
      return result;
    });
  const refusal = (name, who, path, headers) => probe(name, async () => ({ refused: (await open(who, path, { headers })).refused }));
  const nested = (depth) => aware([[111, 1, `{"user":{"name":"Eva"},"deep":${"[".repeat(depth)}${"]".repeat(depth)}}`]]);

  // Who may open a session.
  await refusal("a connection from another site", "Eva", "Clearing.md", { origin: "https://evil.example", cookie: cookie.Eva });
  await refusal("a connection with no origin", "Eva", "Clearing.md", { cookie: cookie.Eva });
  await refusal("a connection of a reader", "Rui", "Clearing.md");
  await refusal("a connection of an agent", "Bot", "Clearing.md");
  await refusal("a connection for no path", "Eva", null);
  await refusal("a connection for a document that is not there", "Eva", "Nothing.md");
  await refusal("a connection of nobody, from the screens of the wiki", "nobody", "Clearing.md");
  await refusal("a connection of nobody, from another site", "nobody", "Clearing.md", { origin: "https://evil.example" });
  await refusal("a cookie that is not written as an address writes it", "nobody", "Clearing.md", { origin: base, cookie: "lonely_wiki=%E0%A4%A" });
  await probe("a WebSocket asked of another address", () =>
    new Promise((done) => {
      const socket = new WebSocket(`${socketBase}/api/other`, { headers: { origin: base, cookie: cookie.Eva } });
      socket.on("unexpected-response", (_request, response) => {
        response.resume();
        done({ answered: response.statusCode });
      });
      socket.on("error", () => done({ answered: "nothing: the connection is cut" }));
      socket.on("open", () => done({ answered: "a WebSocket" }));
    }));
  await probe("an address of the sessions asked without a WebSocket", async () => api("Eva", "/api/together?path=Clearing.md"));
  await probe("an address of the sessions asked without a WebSocket, by nobody", async () => api("nobody", "/api/together?path=Clearing.md"));

  // What a connection sends.
  await probe("the greeting of a new connection", async () => {
    const a = await open("Eva", await page("Olá, ação 😀.\n"));
    const got = await settle(a);
    a.socket.close();
    return { frames: got.frames.map((frame) => frame.replace(/"(seed|base)":\d+/g, '"$1":N').replace(/Probe\d+/, "ProbeN")) };
  });
  await one("a frame of bytes that mean nothing", (a) => a.socket.send(Uint8Array.from([9, 9, 9])));
  await one("an empty frame of bytes", (a) => a.socket.send(new Uint8Array(0)));
  await one("a kind of sync that does not exist", (a) => a.socket.send(Uint8Array.from([0, 7, 0])));
  await one("the kind 3 of y-websocket, which the wiki does not speak", (a) => a.socket.send(Uint8Array.from([3])));
  await one("a number that never ends", (a) => a.socket.send(Uint8Array.from([0, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff])));
  await one("an update that is not an update, in a good frame", (a) => a.socket.send(sync(2, Uint8Array.from([1, 2, 3]))));
  await one("a step 2 that is not an update, in a good frame", (a) => a.socket.send(sync(1, Uint8Array.from([255, 255, 255, 255]))));
  await one("a step 1 with a state vector that is cut short", (a) => a.socket.send(sync(0, Uint8Array.from([5, 1]))));
  await one("words that are not the goodbye", (a) => a.socket.send("hello"));
  await one("a cursor under the name of who signed in", (a) => a.socket.send(aware([[111, 1, { user: { name: "Eva", color: "#d4303a" }, cursor: null }]])));
  await one("a cursor under another name", (a) => a.socket.send(aware([[111, 1, { user: { name: "Ana" } }]])));
  await one("a state without a user", (a) => a.socket.send(aware([[111, 1, { cursor: { anchor: 1 } }]])));
  await one("a state whose user is null", (a) => a.socket.send(aware([[111, 1, { user: null }]])));
  await one("a state whose user is a string", (a) => a.socket.send(aware([[111, 1, { user: "Eva" }]])));
  await one("a state that is not JSON", (a) => a.socket.send(aware([[111, 1, "{not json"]])));
  await one("a state that is the number 0", (a) => a.socket.send(aware([[111, 1, 0]])));
  await one("a state with the same key twice", (a) => a.socket.send(aware([[111, 1, '{"user":{"name":"Eva"},"user":{"name":"Ana"}}']])));
  await one("a state with a number too large for a double", (a) => a.socket.send(aware([[111, 1, '{"user":{"name":"Eva"},"n":1e999}']])));
  await one("a state with half a character escaped", (a) => a.socket.send(aware([[111, 1, '{"user":{"name":"Eva"},"s":"\\ud83d"}']])));
  await one("a state with spaces and another order of escapes", (a) => a.socket.send(aware([[111, 1, '{ "user" : { "name" : "Eva" }, "s" : "\\u00e9\\/", "10" : 1, "2" : 2 }']])));
  await one("a cursor nested 100 deep", (a) => a.socket.send(nested(100)));
  await one("a cursor nested 5,000 deep", (a) => a.socket.send(nested(5000)));
  await one("five cursors on one connection", (a) => {
    for (let k = 1; k <= 5; k += 1) a.socket.send(aware([[200 + k, 1, { user: { name: "Eva" } }]]));
  });
  await one("a cursor with the clock 0", (a) => a.socket.send(aware([[111, 0, { user: { name: "Eva" } }]])));
  await one("the same clock twice", (a) => {
    a.socket.send(aware([[111, 3, { user: { name: "Eva" }, n: 1 }]]));
    a.socket.send(aware([[111, 3, { user: { name: "Eva" }, n: 2 }]]));
  });
  await one("a cursor, then its removal with the same clock", (a) => {
    a.socket.send(aware([[111, 3, { user: { name: "Eva" } }]]));
    a.socket.send(aware([[111, 3, null]]));
  });
  await one("a removal of a cursor that was never there", (a) => a.socket.send(aware([[111, 3, null]])));
  // A server that closes a connection in the middle of a message may reset it before this
  // end reads why, with either server: the probe is tried up to three times for the reason.
  // The Rust server keeps such a connection a second after it said why, so that a browser
  // reads it. The Node server closes it when the browser answers.
  const tooLong = (name, message) =>
    probe(name, async () => {
      let got;
      for (let tries = 0; tries < 3 && got?.closed !== 1009; tries += 1) {
        const a = await open("Eva", await page());
        await settle(a);
        a.socket.send(message);
        got = await settle(a, 2000);
        a.socket.terminate();
      }
      return got;
    });
  await tooLong("a message of 2 MiB and one byte", new Uint8Array(2 * 1024 * 1024 + 1));
  await one("a message of 2 MiB exactly, that means nothing", (a) => a.socket.send(new Uint8Array(2 * 1024 * 1024).fill(9)));
  await tooLong("words of 2 MiB and one byte", "x".repeat(2 * 1024 * 1024 + 1));
  await one("a ping", (a) => a.socket.ping(), { after: async (a) => ({ pongs: a.pongs }) });
  await one("the step 1 twice", (a) => {
    a.socket.send(sync(0, nothing()));
    a.socket.send(sync(0, nothing()));
  });
  await one("two messages in one frame", (a) => a.socket.send(Buffer.concat([sync(0, nothing()), sync(0, nothing())])));

  await probe("the cursor of another connection", async () => {
    const path = await page();
    const [a, b] = [await open("Eva", path), await open("Bia", path)];
    a.socket.send(aware([[111, 1, { user: { name: "Eva" } }]]));
    await settle(a);
    await settle(b);
    b.socket.send(aware([[111, 2, { user: { name: "Bia" } }]]));
    const got = { b: await settle(b, 400), a: await settle(a, 10) };
    a.socket.close();
    b.socket.close();
    return got;
  });
  await probe("the removal of the cursor of another connection", async () => {
    const path = await page();
    const [a, b] = [await open("Eva", path), await open("Bia", path)];
    a.socket.send(aware([[111, 1, { user: { name: "Eva" } }]]));
    await settle(a);
    await settle(b);
    b.socket.send(aware([[111, 1, null]]));
    const got = { b: await settle(b, 400), a: await settle(a, 10) };
    a.socket.close();
    b.socket.close();
    return got;
  });
  await probe("a cursor is shown to the others and to who sent it, and goes when the connection closes", async () => {
    const path = await page();
    const [a, b] = [await open("Eva", path), await open("Bia", path)];
    await settle(a);
    await settle(b);
    a.socket.send(aware([[111, 4, { user: { name: "Eva" }, cursor: { anchor: { type: null, tname: "text", item: null, assoc: 0 }, head: { type: null, tname: "text", item: null, assoc: 0 } } }]]));
    const shown = { a: await settle(a, 300), b: await settle(b, 10) };
    const late = await open("Caio", path);
    const joined = await settle(late, 300);
    a.socket.close();
    const gone = await settle(b, 300);
    // The same client comes back on a new connection with the clock it had, as a browser does.
    const back = await open("Eva", path);
    await settle(back);
    await settle(b);
    back.socket.send(aware([[111, 4, { user: { name: "Eva" } }]]));
    const same = await settle(b, 300);
    back.socket.send(aware([[111, 5, { user: { name: "Eva" } }]]));
    const next = await settle(b, 300);
    for (const each of [b, late, back]) each.socket.close();
    return { shown, joined: joined.frames.filter((frame) => frame.startsWith("awareness")), gone: gone.frames, "back with the same clock": same.frames, "back with the next clock": next.frames };
  });
  await probe("what is written after the wiki closed the connection", async () => {
    const path = await page("abc\n");
    const a = await open("Eva", path);
    const b = await deaf("Bia", path);
    await settle(a);
    // Bia shows a cursor under another name: the wiki tells her to leave, and she does not answer.
    b.send(aware([[222, 1, { user: { name: "Ana" } }]]));
    await settle(a, 300);
    const doc = new Y.Doc();
    doc.clientID = 888;
    doc.getText("text").insert(0, "Written after the door closed. ");
    b.send(sync(2, Y.encodeStateAsUpdate(doc)));
    const got = await settle(a, 400);
    b.end();
    a.socket.close();
    return { "the others got it": got.frames.some((frame) => frame.includes("Written after")) };
  });
  await probe("an update twice, and an update whose beginning never came", async () => {
    const path = await page("abc\n");
    const [a, b] = [await open("Eva", path), await open("Bia", path)];
    await settle(a);
    await settle(b);
    const doc = new Y.Doc();
    doc.clientID = 777;
    const updates = [];
    doc.on("update", (update) => updates.push(update));
    doc.getText("text").insert(0, "one ");
    doc.getText("text").insert(4, "two ");
    doc.getText("text").insert(8, "three ");
    a.socket.send(sync(2, updates[0]));
    a.socket.send(sync(2, updates[0]));
    const twice = await settle(b, 300);
    a.socket.send(sync(2, updates[2]));
    const early = await settle(b, 300);
    const late = await open("Caio", path);
    const joined = await settle(late, 300);
    a.socket.send(sync(2, updates[1]));
    const whole = await settle(b, 300);
    const saved = await api("Eva", "/api/together/save", { path, message: "", publish: true, vector: Buffer.from(Y.encodeStateVector(doc)).toString("base64"), edits: [] });
    const history = JSON.parse((await api("Ana", `/api/history?path=${path}`)).text);
    for (const each of [a, b, late]) each.socket.close();
    return { twice: twice.frames, early: early.frames, "the text of who joins while it waits": joined.frames.filter((frame) => frame.startsWith("step2")).map((frame) => frame.slice(frame.indexOf("text="))), whole: whole.frames, saved: saved.status, versions: (Array.isArray(history) ? history : history.revisions).length };
  });
  await probe("what a browser that joins is given while an update waits", async () => {
    const path = await page("abc\n");
    const a = await open("Eva", path);
    await settle(a);
    const doc = new Y.Doc();
    doc.clientID = 776;
    const updates = [];
    doc.on("update", (update) => updates.push(update));
    doc.getText("text").insert(0, "one ");
    doc.getText("text").insert(4, "two ");
    a.socket.send(sync(2, updates[1]));
    await settle(a, 200);
    const late = await open("Caio", path);
    const joined = await settle(late, 300);
    a.socket.send(sync(2, updates[0]));
    const whole = await settle(late, 300);
    a.socket.close();
    late.socket.close();
    return { joined: joined.frames.filter((frame) => frame.startsWith("step2")), "when the beginning comes": whole.frames };
  });
  await probe("an update whose beginning never came, and a save meanwhile", async () => {
    const path = await page("abc\n");
    const a = await open("Eva", path);
    await settle(a);
    const doc = new Y.Doc();
    doc.clientID = 778;
    const updates = [];
    doc.on("update", (update) => updates.push(update));
    doc.getText("text").insert(0, "one ");
    doc.getText("text").insert(4, "two ");
    a.socket.send(sync(2, updates[1]));
    // Something that the wiki does have, so that the save has a text to save.
    const mine = new Y.Doc();
    mine.clientID = 779;
    mine.getText("text").insert(0, "Mine. ");
    a.socket.send(sync(2, Y.encodeStateAsUpdate(mine)));
    await settle(a, 300);
    const saved = await api("Eva", "/api/together/save", { path, message: "", publish: true, vector: Buffer.from(Y.encodeStateVector(mine)).toString("base64"), edits: [] });
    a.socket.close();
    return { saved: saved.status, words: saved.status === 200 ? "" : JSON.parse(saved.text).error };
  });
  await probe("the 21st connection of a session", async () => {
    const path = await page();
    const all = [];
    for (let k = 0; k < 21; k += 1) all.push(await open("Eva", path));
    const last = all[20];
    await sleep(400);
    const got = { frames: last.frames.filter((frame) => !frame.startsWith("step")), closed: last.closed, colors: all.slice(0, 8).map((each) => JSON.parse(each.frames.find((frame) => frame.includes('"hello"'))).color) };
    for (const each of all) each.socket.close();
    return got;
  });
  await probe("a text that started from another revision, and seeds that are not numbers", async () => {
    const path = await page();
    const a = await open("Eva", path);
    await sleep(200);
    const { seed } = JSON.parse(a.frames.find((frame) => frame.includes('"hello"')));
    const out = {};
    for (const [label, value] of [["the same", seed], ["another", seed + 1], ["words", "abc"], ["nothing", ""], ["a fraction", `${seed}.0`], ["with spaces", `%20${seed}`], ["hexadecimal", `0x${seed.toString(16)}`], ["an exponent", `${seed}e0`], ["Infinity", "Infinity"]]) {
      const b = await open("Bia", path, { seed: value });
      await sleep(250);
      out[label] = { closed: b.closed, words: b.frames.filter((frame) => frame.startsWith("{")).map((frame) => JSON.parse(frame).type) };
      b.socket.close();
    }
    a.socket.close();
    return out;
  });
  if (slow) {
    await probe("a cursor that is not renewed for 30 seconds", async () => {
      const path = await page();
      const [a, b] = [await open("Eva", path), await open("Bia", path)];
      await settle(a);
      await settle(b);
      const start = Date.now();
      a.socket.send(aware([[111, 1, { user: { name: "Eva" } }]]));
      await settle(b, 300);
      let removed = null;
      while (Date.now() - start < 40_000 && removed === null) {
        await sleep(100);
        if (b.frames.some((frame) => frame === 'awareness [[111,1,"null"]]')) removed = Date.now() - start;
      }
      const got = { frames: b.frames.splice(0), "removed between 30 and 33 seconds later": removed !== null && removed >= 29_900 && removed <= 33_500, "the connection of the cursor is still open": a.socket.readyState === WebSocket.OPEN };
      a.socket.close();
      b.socket.close();
      return got;
    });
  }
  if (hang) {
    // The last probe: the Node server answers nobody after it, and is killed.
    await probe("a number that the Node server never finishes writing", async () => {
      const a = await open("Eva", await page());
      await settle(a);
      // One cursor, under a client whose number takes 148 bytes: `lib0` reads it as Infinity.
      const update = Uint8Array.from([1, ...Array(147).fill(0x80), 1, 1, 2, 0x7b, 0x7d]);
      a.socket.send(bytes((e) => {
        encoding.writeVarUint(e, 1);
        encoding.writeVarUint8Array(e, update);
      }));
      await sleep(300);
      const health = await fetch(`${base}/health`, { signal: AbortSignal.timeout(1000) }).then((answer) => answer.status, () => "no answer in a second");
      if (health !== 200) server.kill();
      return { closed: a.closed, health };
    });
  }
  console.log(`  ${side}: ${Object.keys(probes).length} probes sent.`);
  return probes;
}

// ---------------------------------------------------------------------------------------------

async function main() {
  const flags = process.argv.slice(2);
  const parts = flags.filter((flag) => !flag.startsWith("--"));
  const wants = (part) => !parts.length || parts.includes(part);
  const admin = process.env.TEST_DATABASE_URL || execFileSync(join(root, "tools/test-db.sh"), { encoding: "utf8" }).trim();
  if (spawnSync("cargo", ["build", "--quiet", "-p", "lonely-wiki-server"], { cwd: root, stdio: "inherit" }).status !== 0) process.exit(1);
  const work = mkdtempSync(join(tmpdir(), "lonely-wiki-together-"));
  let differences = 0;
  try {
    if (wants("session")) {
      console.log("The session of the browser's own module, against each server:");
      const node = await played("node", admin, work);
      const rust = await played("rust", admin, work);
      differences += await compared(node, rust);
    }
    if (wants("probes")) {
      console.log("\nThe probes, against both servers at once:");
      const servers = await Promise.all(["node", "rust"].map((side) => world(side, admin, work)));
      let node;
      let rust;
      try {
        [node, rust] = await Promise.all(servers.map((server) => probed(server, { slow: flags.includes("--slow"), hang: flags.includes("--hang") })));
      } finally {
        await Promise.all(servers.map((server) => server.stop()));
      }
      const names = Object.keys(node);
      const differ = names.filter((name) => JSON.stringify(node[name]) !== JSON.stringify(rust[name]));
      const known = differ.filter((name) => KNOWN[name]);
      const stale = names.filter((name) => KNOWN[name] && !differ.includes(name));
      const unknown = differ.filter((name) => !KNOWN[name]);
      console.log(`\n${names.length} probes. The two servers answer the same in ${names.length - differ.length}. They differ in ${known.length} as the page says, and in ${unknown.length} that it does not explain.`);
      const show = (name) => `  ${name}\n    node: ${JSON.stringify(node[name]).slice(0, 700)}\n    rust: ${JSON.stringify(rust[name]).slice(0, 700)}`;
      for (const name of known) console.log(`${show(name)}\n    why: ${KNOWN[name]}`);
      for (const name of unknown) console.log(`${show(name)}\n    NOT EXPLAINED`);
      for (const name of stale) console.log(`  ${name}\n    is listed as a difference, and the two servers answer the same: ${JSON.stringify(node[name]).slice(0, 300)}`);
      differences += unknown.length + stale.length;
    }
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
  process.exit(differences ? 1 : 0);
}

if (process.argv.includes("--play")) await session();
else await main();
