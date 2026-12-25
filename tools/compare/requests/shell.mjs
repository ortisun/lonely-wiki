// The four addresses that join several modules: `/api/sign-in`, `/api/me`, `/api/document`
// and `/api/upkeep`. They are asked by nobody, by the owner, by an editor, by an editor who
// publishes in one folder only, by a proposer, by a reader, by an agent that proposes and by
// one that only reads, in a wiki that is not public and then in one that is.
//
// The wiki has a document of every kind, a folder that is closed to all but one person, a
// page that is closed to all but a group, a folder that only some people change, a page that
// moved, one that was deleted, a proposal that waits, comments, readings, someone who follows,
// a name, a logo and a menu. Each address is asked with a path in every spelling, with a query
// that is wrong in every shape, and with every method that it does not have.
//
// The comparison shows the first 2000 characters of an answer. A longer one is followed by a
// request to `/health` whose note is the fingerprint of the whole answer, so every byte counts.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const root = resolve(import.meta.dirname, "../../..");
const example = (path) => readFileSync(resolve(root, "examples/payments", path), "utf8");
const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const PDF = Buffer.from("%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n", "latin1").toString("base64");
const query = (path) => encodeURIComponent(path);

const HOME = `---
title: The home of the wiki
tags: [start, money]
review: 2020-01-02
---
# Home

See [[Clearing]], [[staff/Pay|what we pay]], [[Nothing here]] and [[board/Plan]].

![[pictures/dot.png]]

The cost is $a^2 + b^2$, and the code is \`let x = 1;\`.

\`\`\`rust
fn main() { println!("<b>not a tag</b>"); }
\`\`\`

\`\`\`mermaid
flowchart LR
  a --> b
\`\`\`

- [ ] a task
- [x] a task that is done

A note.[^1]

[^1]: The note itself. <script>alert(1)</script>
`;

export default async function shell({ ask, base, ownerToken }) {
  /** Asks, and adds the fingerprint of an answer that is longer than the comparison shows. */
  const whole = async (method, path, options = {}) => {
    const answer = await ask(method, path, options);
    const text = answer.text.replace(/\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z/g, "<time>").replaceAll(base, "<base>");
    if (text.length > 1900) await ask("GET", "/health", { note: `the answer before has ${text.length} characters and the fingerprint ${createHash("sha256").update(text).digest("hex")}` });
    return answer;
  };
  const get = (who, path, note = "") => whole("GET", path, { ...who, note });

  // Before anyone signs in.
  await get({}, "/api/sign-in");
  await get({ cookie: "lonely_wiki_refused=ana%40example.com%20has%20no%20access" }, "/api/sign-in");
  await get({ cookie: "lonely_wiki_refused=%E0%A4%A; other=1" }, "/api/sign-in");
  await get({ cookie: "lonely_wiki_refused=" }, "/api/sign-in");
  await get({ cookie: "lonely_wiki=lw_nothing" }, "/api/sign-in");
  for (const path of ["/api/me", "/api/document?path=Home.md", "/api/document", "/api/upkeep"]) {
    await get({}, path);
    await get({ cookie: "lonely_wiki=lw_nothing" }, path);
    await get({ headers: { authorization: "Bearer lw_nothing" } }, path);
    await get({ headers: { authorization: "Basic b3duZXI6eA==" } }, path);
  }

  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  // Who reads a revision for the others: the owner, and Ana once the owner chose a password.
  let admin = owner;
  const made = {};
  const access = async (name, kind, role, more = {}) => {
    const answer = await ask("POST", "/api/access", { ...owner, body: { name, kind, role, ...more } });
    made[name] = answer.json.principal.id;
    if (kind === "agent") return { headers: { authorization: `Bearer ${answer.json.token}` } };
    return { cookie: (await ask("POST", "/api/session", { body: { token: answer.json.token } })).cookie };
  };

  // A wiki with nothing in it, and an owner who chose no password yet.
  for (const path of ["/api/me", "/api/upkeep", "/api/document?path=Home.md", "/api/sign-in"]) await get(owner, path);

  const eva = await access("Eva", "person", "editor", { email: "eva@example.com" });
  const bia = await access("Bia", "person", "editor", { publish_under: ["concepts/"] });
  const caio = await access("Caio", "person", "proposer");
  const rui = await access("Rui", "person", "reader");
  const bot = await access("bot", "agent", "proposer");
  const spy = await access("spy", "agent", "reader");
  const people = { owner, eva, bia, caio, rui, bot, spy };
  const everyone = { ...people, nobody: {} };
  const each = async (path, among = everyone) => {
    for (const [name, who] of Object.entries(among)) await get(who, path, `as ${name}`);
  };

  const write = (path, content, base_revision) => ({ action: "write", path, content, ...(base_revision === undefined ? {} : { base_revision }) });
  const move = (path, new_path, base_revision) => ({ action: "write", path, new_path, base_revision });
  const remove = (path, base_revision) => ({ action: "delete", path, base_revision });
  const publish = (who, message, ...edits) => must("POST", "/api/changes", { ...who, body: { message, publish: true, edits } });
  const propose = (who, message, ...edits) => must("POST", "/api/changes", { ...who, body: { message, publish: false, edits } });
  const at = async (path) => {
    const revision = (await ask("GET", `/api/history?path=${query(path)}`, admin)).json?.[0]?.id;
    if (typeof revision !== "number") throw new Error(`No revision was read for ${path}.`);
    return revision;
  };
  /** A request that prepares the wiki, which has to succeed in both servers. */
  const must = async (method, path, options) => {
    const answer = await ask(method, path, options);
    if (answer.status !== 200) throw new Error(`${method} ${path} answered ${answer.status}: ${answer.text.slice(0, 300)}`);
    return answer;
  };

  await publish(
    owner, "Fill the wiki",
    write("Home.md", HOME),
    write("concepts/Clearing.md", "# Clearing\n\nBack to [[Home]]. See [[Settlement]].\n"),
    write("concepts/Settlement.md", "---\nreview: 2999-01-01\n---\n# Settlement\n\nAfter [[Clearing]].\n"),
    write("staff/Pay.md", "# Pay\n\nThe SECRET salary. See [[Home]] and [[Clearing]].\n"),
    write("staff/photo.png", PIXEL),
    write("board/Plan.md", "# Plan\n\nThe board meets on Friday. [[Home]]\n"),
    write("policies/Leave.md", "# Leave\n\nThirty days.\n"),
    write("pictures/dot.png", PIXEL),
    write("rules/Fees 2026.pdf", PDF),
    write("map.mmd", "flowchart LR\n  a --> b\n"),
    write("diagrams/Who talks to whom.excalidraw", example("diagrams/Who talks to whom.excalidraw")),
    write("diagrams/authorization.bpmn", example("diagrams/authorization.bpmn")),
    write("diagrams/systems.drawio", example("diagrams/systems.drawio")),
    write("told.lcl", "lcl: 1.0\n"),
    write("templates/Decision.md", "**{{title}}.** By {{author}} on {{date}}.\n"),
    write("notes/Ação & reação 😀.md", "# Ação\n\n[[Home]] and [[home]] and [[HOME.md]].\n"),
    write("Alone.md", "# Alone\n"),
  );

  // A folder for Eva only, a page for a group only, and a folder that only Bia and the group change.
  await must("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [made.Eva] } });
  const group = (await must("POST", "/api/groups", { ...owner, body: { name: "The board", members: [made.Caio, made.spy] } })).json;
  await must("POST", "/api/closed", { ...owner, body: { folder: "board/Plan.md", readers: [], groups: [group.id] } });
  await must("POST", "/api/closed", { ...owner, body: { folder: "policies", readers: [made.Bia], groups: [group.id], mode: "write" } });

  // Who each one is, and what each one is told of the installation.
  await each("/api/me");
  await each("/api/upkeep");
  await each("/api/sign-in", { owner, rui, spy, nobody: {} });

  // A document of every kind, to each one.
  const PATHS = [
    "Home.md", "concepts/Clearing.md", "concepts/Settlement.md", "staff/Pay.md", "staff/photo.png", "board/Plan.md", "policies/Leave.md",
    "pictures/dot.png", "rules/Fees 2026.pdf", "map.mmd", "diagrams/Who talks to whom.excalidraw", "diagrams/authorization.bpmn",
    "diagrams/systems.drawio", "told.lcl", "templates/Decision.md", "notes/Ação & reação 😀.md", "Alone.md", "Nothing here.md",
  ];
  for (const path of PATHS) await each(`/api/document?path=${query(path)}`);

  // A path in every spelling, and a query that is wrong in every shape.
  const SPELLINGS = [
    "path=home", "path=HOME.md", "path=Home", "path=/Home.md", "path=Home.md/", "path=./Home.md", "path=../Home.md", "path=concepts/../Home.md",
    "path=concepts/clearing", "path=CONCEPTS/CLEARING.MD", "path=concepts%2FClearing.md", "path=concepts/Clearing.md.md", "path=concepts/Clearing.MD",
    "path=notes/a%C3%A7%C3%A3o%20%26%20rea%C3%A7%C3%A3o%20%F0%9F%98%80", "path=notes/Ac%CC%A7a%CC%83o%20%26%20rea%C3%A7%C3%A3o%20%F0%9F%98%80.md",
    "path=rules/Fees+2026.pdf", "path=rules/Fees%202026.pdf", "path=rules/fees%202026", "path=map", "path=told", "path=told.lcl.xml",
    "path=staff/pay", "path=STAFF/PAY.md", "path=staff", "path=staff/", "path=board/plan", "path=board/Plan.md.md",
    "", "path", "path=", "path=%20", "path=%", "path=%ZZ", "path=%E0%A4%A", "path=%00", "path=Home.md%00", "path=Home.md&path=staff/Pay.md",
    "path=staff/Pay.md&path=Home.md", "PATH=Home.md", "path[]=Home.md", "other=1&path=Home.md&more=2", "path=Home.md#x", "path=1", "path=null",
    `path=${"a".repeat(3000)}.md`, `path=${"a/".repeat(600)}b.md`, "path=%F0%9F%98%80.md", "path=Home.md%0A", "path=%0AHome.md", "path=Home%2Emd",
    "id=1", "path=Home.md&revision=1", "path=<script>alert(1)</script>.md", "path=%27%20or%201%3D1%20--.md",
  ];
  for (const one of SPELLINGS) {
    for (const [name, who] of Object.entries({ owner, eva, rui, nobody: {} })) await get(who, `/api/document${one === "" ? "" : `?${one}`}`, `as ${name}`);
  }
  for (const path of ["/api/me?x=1", "/api/me?path=staff/Pay.md", "/api/upkeep?path=staff/Pay.md", "/api/sign-in?refused=x", "/api/me/", "/api/upkeep/", "/api/document/", "/api/sign-in/", "/api/document/Home.md", "/api/ME", "/api/Document?path=Home.md"]) {
    await each(path, { owner, rui, nobody: {} });
  }
  for (const method of ["POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"]) {
    for (const path of ["/api/sign-in", "/api/me", "/api/document?path=Home.md", "/api/upkeep"]) {
      for (const [name, who] of Object.entries({ owner, nobody: {} })) await ask(method, path, { ...who, note: `as ${name}` });
    }
  }

  // Someone follows, and a change tells them.
  await ask("POST", "/api/follow", { ...rui, body: { folder: "concepts", on: true } });
  await ask("POST", "/api/follow", { ...rui, body: { path: "Home.md", on: true } });
  await ask("POST", "/api/follow", { ...caio, body: { folder: "staff", on: true } });
  await ask("POST", "/api/follow", { ...eva, body: { folder: "", on: true } });
  await publish(eva, "More of each", write("concepts/Clearing.md", "# Clearing\n\nBack to [[Home]]. See [[Settlement]]. More.\n", await at("concepts/Clearing.md")), write("staff/Pay.md", "# Pay\n\nThe SECRET salary, raised.\n", await at("staff/Pay.md")));
  await propose(caio, "A proposal", write("Home.md", `${HOME}\nProposed by Caio.\n`, await at("Home.md")));
  await propose(bot, "By the agent", write("concepts/Netting.md", "# Netting\n\n[[Clearing]]\n"));
  await propose(eva, "In the closed folder", write("staff/Raise.md", "# Raise\n"));
  // An agent proposes nothing in a folder that is closed to it.
  await ask("POST", "/api/changes", { ...bot, body: { message: "Refused", publish: false, edits: [write("staff/Other.md", "# Other\n")] } });
  await each("/api/me", people);
  for (const path of ["Home.md", "concepts/Clearing.md", "staff/Pay.md"]) await each(`/api/document?path=${query(path)}`);
  const notices = (await ask("GET", "/api/notices", rui)).json;
  await ask("POST", "/api/notices/read", { ...rui, body: { ids: notices.slice(0, 1).map((one) => one.id) } });
  await get(rui, "/api/me", "after one notice was read");

  // Comments that wait, one of them in the folder that is closed.
  const first = (await ask("POST", "/api/comments", { ...rui, body: { path: "Home.md", text: "Is this right, @Eva?" } })).json;
  await ask("POST", "/api/comments", { ...bot, body: { path: "Home.md", text: "Yes.", reply_to: first.id } });
  await ask("POST", "/api/comments", { ...eva, body: { path: "staff/Pay.md", text: "The SECRET of the comment." } });
  await ask("POST", "/api/comments", { ...caio, body: { path: "board/Plan.md", text: "é".repeat(400) } });
  const settled = (await ask("POST", "/api/comments", { ...caio, body: { path: "Alone.md", text: "Settled." } })).json;
  await ask("POST", "/api/comments/" + settled.id + "/resolve", { ...caio, body: { resolved: true } });

  // Readings: each person once in half an hour, an agent never.
  for (const path of ["Home.md", "staff/Pay.md", "concepts/Clearing.md"]) {
    for (const who of Object.values(everyone)) await ask("POST", "/api/read", { ...who, body: { path } });
  }
  await each("/api/upkeep");
  for (const path of ["Home.md", "staff/Pay.md", "board/Plan.md", "policies/Leave.md"]) await each(`/api/document?path=${query(path)}`);

  // The name, the logo and the menu, with a link to a page that few read.
  const settings = {
    name: "Payments <b>handbook</b>", logo: "pictures/dot.png",
    menu: [{ label: "Start", to: "Home.md" }, { label: "Pay", to: "staff/Pay.md" }, { label: "Plan", to: "board/Plan" }, { label: "Status", to: "https://status.example.com/now?x=1" }, { label: "The map", to: "map.mmd" }],
  };
  await must("POST", "/api/settings", { ...owner, body: settings });
  await each("/api/me");
  await each("/api/sign-in", { owner, rui, nobody: {} });
  await ask("POST", "/api/settings", { ...owner, body: { ...settings, logo: "staff/photo.png" } });
  await each("/api/me", { owner, eva, rui });
  await get({}, "/api/sign-in", "after a logo in the closed folder was refused");

  // The account of each: an email and a password, a language, the email off, a favorite.
  const chosen = await must("POST", "/api/account", { ...owner, body: { email: "Ana@Example.com", password: "correct horse battery" } });
  const ana = { cookie: chosen.cookie };
  admin = ana;
  await get(owner, "/api/me", "with the session of before the password");
  await get(ana, "/api/me", "with the new session");
  await ask("POST", "/api/account/language", { ...rui, body: { language: "pt" } });
  await ask("POST", "/api/account/mail", { ...rui, body: { mail: "off" } });
  await ask("POST", "/api/favorite", { ...rui, body: { path: "Home.md", on: true } });
  await each("/api/me", { ana, eva, rui });
  everyone.owner = ana;
  people.owner = ana;

  // A page that moves, one that is deleted, and one that moves into the closed folder.
  await publish(ana, "Move the home", move("Home.md", "Start here.md", await at("Home.md")));
  await publish(ana, "Delete one", remove("Alone.md", await at("Alone.md")));
  await publish(ana, "Hide one", move("concepts/Settlement.md", "staff/Settlement.md", await at("concepts/Settlement.md")));
  await publish(ana, "Another home", write("Home.md", "# The second home\n\n[[Start here]]\n"));
  for (const path of ["Home.md", "home", "Start here.md", "start here", "Alone.md", "alone", "concepts/Settlement.md", "staff/Settlement.md", "concepts/Clearing.md"]) {
    await each(`/api/document?path=${query(path)}`);
  }
  await each("/api/upkeep", { ana, eva, rui, spy });
  await each("/api/me", { ana, rui });

  // A public wiki: whoever did not sign in is a visitor.
  await must("POST", "/api/visitors", { ...ana, body: { on: true } });
  for (const path of ["/api/me", "/api/sign-in", "/api/upkeep"]) await each(path, { ana, rui, spy, nobody: {} });
  await get({ cookie: "lonely_wiki=lw_nothing" }, "/api/me", "with a session that is not one");
  await get({ headers: { authorization: "Bearer lw_nothing" } }, "/api/me", "with a token that is not one");
  for (const path of [...PATHS, "Start here.md", "home", "staff/Settlement.md", "concepts/Netting.md", "staff/Raise.md"]) {
    await each(`/api/document?path=${query(path)}`, { rui, nobody: {} });
  }
  for (const one of ["", "path=", "path=%00", "path=staff", "path=STAFF/PAY", "path=Home.md&path=staff/Pay.md", "path=alone"]) await get({}, `/api/document${one === "" ? "" : `?${one}`}`, "as a visitor");
  for (const method of ["POST", "DELETE", "HEAD"]) {
    for (const path of ["/api/sign-in", "/api/me", "/api/document?path=Home.md", "/api/upkeep"]) await ask(method, path, { note: "as a visitor" });
  }
  // The folder opens: what was closed is read, and its links are drawn.
  const closed = (await ask("GET", "/api/access", ana)).json?.closed ?? [];
  if (closed.length !== 3) throw new Error(`The wiki has ${closed.length} rules of folders, and not the three that were made.`);
  for (const one of closed) await must("DELETE", `/api/closed/${one.id}`, ana);
  for (const path of ["Start here.md", "staff/Pay.md", "board/Plan.md"]) await each(`/api/document?path=${query(path)}`, { rui, spy, nobody: {} });
  await each("/api/upkeep", { rui, spy, nobody: {} });
  await each("/api/me", { rui, nobody: {} });

  // The wiki closes again, and an access ends.
  await ask("POST", "/api/visitors", { ...ana, body: { on: false } });
  await must("DELETE", `/api/access/${made.Rui}`, ana);
  await must("DELETE", `/api/access/${made.spy}`, ana);
  for (const path of ["/api/me", "/api/document?path=Home.md", "/api/upkeep", "/api/sign-in"]) await each(path, { rui, spy, nobody: {} });
  await ask("DELETE", "/api/session", ana);
  for (const path of ["/api/me", "/api/document?path=Home.md", "/api/upkeep", "/api/sign-in"]) await get(ana, path, "after signing out");
}
