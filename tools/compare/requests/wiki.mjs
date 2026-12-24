// The documents and their history, as each person may see them: a session of a wiki from its
// first document. Documents of every kind are created, edited, proposed, approved and
// rejected, joined and refused in a conflict, moved, deleted and restored. Their history,
// their versions, the search and the graph are asked by people of different roles and groups,
// with folders that are closed and folders that only some people change. Then bodies that are
// wrong in every shape, and paths that try to leave the wiki.
//
// At the end, Mermaid diagrams that do not draw: a document is refused and a page is saved with
// a warning.
// Neither server is given a command line of lonely-chart, so a story is kept unchecked in both:
// tools/compare/requests/stories.mjs asks the stories.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const example = (path) => readFileSync(resolve(import.meta.dirname, "../../../examples/payments", path));
const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const PDF = Buffer.from("%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n", "latin1").toString("base64");
const SVG = Buffer.from('<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>').toString("base64");
const query = (path) => encodeURIComponent(path);

export default async function wiki({ ask, base, ownerToken }) {
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const made = {};
  const access = async (name, kind, role, more = {}) => {
    const answer = await ask("POST", "/api/access", { ...owner, body: { name, kind, role, ...more } });
    made[name] = answer.json.id;
    if (kind === "agent") return { headers: { authorization: `Bearer ${answer.json.token}` } };
    return { cookie: (await ask("POST", "/api/session", { body: { token: answer.json.token } })).cookie };
  };
  const eva = await access("Eva", "person", "editor");
  const bia = await access("Bia", "person", "editor");
  const caio = await access("Caio", "person", "proposer");
  const rui = await access("Rui", "person", "reader");
  const bot = await access("bot", "agent", "proposer", { publish_under: ["drafts"] });
  const spy = await access("spy", "agent", "reader");
  const everyone = { owner, eva, bia, caio, rui, bot, spy, nobody: {} };
  // Who follows what, from the start: every change of this session then tells someone.
  await ask("POST", "/api/follow", { ...rui, body: { folder: "", on: true } });
  await ask("POST", "/api/follow", { ...bia, body: { folder: "concepts", on: true } });
  await ask("POST", "/api/follow", { ...caio, body: { folder: "staff/", on: true } });
  const each = async (method, path, body) => {
    for (const [name, who] of Object.entries(everyone)) await ask(method, path, { ...who, body, note: `as ${name}` });
  };

  /**
   * The graph as someone sees it. Its statement names no order for the links, so PostgreSQL
   * gives them in the order of its own pages, which is not the same in two databases. The
   * graph is asked here, outside `ask`, and goes into the lines to compare with its links in
   * order, as the note of a request for the headers.
   */
  const graph = async (who = {}, name = "") => {
    const response = await fetch(`${base}/api/graph`, { headers: who.cookie ? { cookie: who.cookie } : (who.headers ?? {}) });
    const text = await response.text();
    let said = `${response.status} ${text}`;
    if (response.status === 200) {
      const { nodes, edges } = JSON.parse(text);
      edges.sort((a, b) => a.from - b.from || a.to - b.to || a.relation.localeCompare(b.relation));
      said = JSON.stringify({ nodes, edges });
    }
    await ask("HEAD", "/api/graph", { cookie: who.cookie, headers: who.headers, note: `${name ? `as ${name}: ` : ""}${said}` });
  };
  const write = (path, content, base_revision) => ({ action: "write", path, content, ...(base_revision === undefined ? {} : { base_revision }) });
  const move = (path, new_path, base_revision, content) => ({ action: "write", path, new_path, base_revision, ...(content === undefined ? {} : { content }) });
  const remove = (path, base_revision) => ({ action: "delete", path, base_revision });
  const publish = (who, message, ...edits) => ask("POST", "/api/changes", { ...who, body: { message, publish: true, edits } });
  const propose = (who, message, ...edits) => ask("POST", "/api/changes", { ...who, body: { message, publish: false, edits } });
  const check = (who, ...edits) => ask("POST", "/api/check", { ...who, body: { edits } });
  /** The revision that a document has now, as its history says. */
  const at = async (path) => (await ask("GET", `/api/history?path=${query(path)}`, owner)).json?.[0]?.id;

  // A wiki with nothing in it.
  for (const path of ["/api/documents", "/api/history?path=Home.md", "/api/history", "/api/revisions/1", "/raw/1", "/api/search?q=bank", "/api/search", "/api/graph", "/api/changes", "/api/changes?status=proposed", "/api/changes/1"]) {
    await ask("GET", path, owner);
    await ask("GET", path);
  }
  await ask("POST", "/api/revisions/1/restore", owner);
  await ask("POST", "/api/changes/1/approve", { ...owner, body: { note: "" } });
  await ask("POST", "/api/changes/1/reject", { ...owner, body: { note: "" } });

  // Documents of every kind, in one change.
  const kinds = [
    write("Home.md", example("Home.md").toString("utf8")),
    write("concepts/Authorization.md", example("concepts/Authorization.md").toString("utf8")),
    write("concepts/Clearing.md", example("concepts/Clearing.md").toString("utf8")),
    write("concepts/Settlement.md", example("concepts/Settlement.md").toString("utf8")),
    write("concepts/Issuer.md", example("concepts/Issuer.md").toString("utf8")),
    write("concepts/Acquirer.md", example("concepts/Acquirer.md").toString("utf8")),
    write("decisions/One retry, by the acquirer.md", example("decisions/One retry, by the acquirer.md").toString("utf8")),
    write("decisions/Retries in the first week.csv", example("decisions/Retries in the first week.csv").toString("base64")),
    write("templates/Decision.md", example("templates/Decision.md").toString("utf8")),
    write("diagrams/Who talks to whom.excalidraw", example("diagrams/Who talks to whom.excalidraw").toString("utf8")),
    write("diagrams/authorization.bpmn", example("diagrams/authorization.bpmn").toString("utf8")),
    write("diagrams/The states of a payment.mmd", example("diagrams/The states of a payment.mmd").toString("utf8")),
    write("diagrams/systems.drawio", example("diagrams/systems.drawio").toString("utf8")),
    write("diagrams/payment-story.lcl", example("diagrams/payment-story.lcl").toString("utf8")),
    write("pictures/dot.png", PIXEL),
    write("rules/Fees 2026.pdf", PDF),
    write("notes/Ação & reação 😀.md", "---\ntitle: Ação\ntags: [money, Ação]\nreview: 2020-01-01\n---\n# Ação\n\nSee [[Clearing]], [[Nothing here]] and ![[dot.png]].\n\nA liquidação dos bancos.\n"),
  ];
  await check(owner, ...kinds);
  await check(rui, ...kinds);
  await check({}, ...kinds);
  await publish(rui, "A reader writes", ...kinds);
  await publish({}, "Nobody writes", ...kinds);
  await publish(owner, "Fill the wiki", ...kinds);
  await publish(owner, "Fill the wiki again", ...kinds);
  await each("GET", "/api/documents");
  await ask("GET", "/api/changes/1", owner);
  await graph(owner);

  // History, versions and the bytes of a file.
  for (const path of ["Home.md", "home.md", "HOME", "Home", "concepts/Clearing", "concepts/clearing.MD", "pictures/dot.png", "pictures/dot", "nothing.md", "", " ", "notes/Ação & reação 😀.md", "notes/ação & reação 😀"]) {
    await ask("GET", `/api/history?path=${query(path)}`, owner);
  }
  await ask("GET", "/api/history?path=Home.md&path=nothing.md", owner);
  await ask("GET", "/api/history?path=%ZZ", owner);
  await ask("GET", "/api/history?path=%E0%A4%A", owner);
  await ask("GET", "/api/history?path=Home.md%00", owner);
  await ask("GET", "/api/history?other=1", owner);
  for (const id of ["1", "15", "16", "17", "18", "0", "-1", "1.5", "1e2", "abc", "99999", "2147483647", "2147483648", "99999999999999999999", "%31", "1%20", "0x10", "+1", "１"]) {
    await ask("GET", `/api/revisions/${id}`, owner);
    await ask("GET", `/raw/${id}`, owner);
  }
  await ask("GET", "/api/revisions/", owner);
  await ask("GET", "/api/revisions", owner);
  await ask("GET", "/raw/", owner);
  await ask("GET", "/raw/15/x", owner);
  await ask("HEAD", "/raw/15", owner);
  await ask("POST", "/raw/15", owner);
  await each("GET", "/raw/15");
  await each("GET", "/raw/16");
  await each("GET", "/api/revisions/1");

  // An edit, with the revision that was read, without it, and over one that is old.
  const home = await at("Home.md");
  await publish(eva, "No base", write("Home.md", "# Home\n\nOne.\nTwo.\nThree.\nFour.\nFive.\n"));
  await publish(eva, "A base that is not a revision", write("Home.md", "x", 99999));
  await publish(eva, "The base of another document", write("Home.md", "x", 2));
  await publish(eva, "Lines", write("Home.md", "# Home\n\nOne.\nTwo.\nThree.\nFour.\nFive.\n", home));
  const lines = await at("Home.md");
  await publish(eva, "The first line", write("Home.md", "# Home\n\nOne, by Eva.\nTwo.\nThree.\nFour.\nFive.\n", lines));
  // Bia read the same revision and changed another line: the two are joined.
  await check(bia, write("Home.md", "# Home\n\nOne.\nTwo.\nThree.\nFour.\nFive, by Bia.\n", lines));
  await publish(bia, "The last line", write("Home.md", "# Home\n\nOne.\nTwo.\nThree.\nFour.\nFive, by Bia.\n", lines));
  // Caio changed the same line as Eva: a conflict, and nothing is kept.
  await check(caio, write("Home.md", "# Home\n\nOne, by Caio.\nTwo.\nThree.\nFour.\nFive.\n", lines));
  await propose(caio, "The first line, again", write("Home.md", "# Home\n\nOne, by Caio.\nTwo.\nThree.\nFour.\nFive.\n", lines));
  await publish(bia, "The same as it is", write("Home.md", (await ask("GET", `/api/revisions/${await at("Home.md")}`, owner)).json?.content ?? "", await at("Home.md")));
  // A drawing is never joined.
  const drawing = await at("diagrams/The states of a payment.mmd");
  await publish(eva, "Another state", write("diagrams/The states of a payment.mmd", "stateDiagram-v2\n  [*] --> Asked\n  Asked --> [*]\n", drawing));
  await publish(bia, "Over an old drawing", write("diagrams/The states of a payment.mmd", "stateDiagram-v2\n  [*] --> Paid\n", drawing));
  await ask("GET", `/api/history?path=Home.md`, owner);

  // Proposals: who sends, who sees, who decides.
  const first = await propose(caio, "A new page", write("drafts/Refund.md", "# Refund\n\nThe shop gives the money back. See [[Settlement]].\n"));
  const second = await propose(bot, "By the agent, outside its folder", write("concepts/Chargeback.md", "# Chargeback\n\nThe issuer takes the money back.\n"));
  await publish(bot, "By the agent, outside its folder", write("concepts/Chargeback.md", "# Chargeback\n"));
  await publish(bot, "By the agent, in its folder", write("drafts/Bot.md", "# Bot\n\nWritten by an agent.\n"));
  await publish(bot, "In and out of its folder", write("drafts/Bot2.md", "x"), write("Out.md", "x"));
  await propose(rui, "A reader proposes", write("x.md", "x"));
  await propose(spy, "A reading agent proposes", write("x.md", "x"));
  const third = await propose(caio, "An edit of the home", write("Home.md", "# Home\n\nOne, by Eva.\nTwo, by Caio.\nThree.\nFour.\nFive, by Bia.\n", await at("Home.md")));
  const fourth = await propose(caio, "Delete a page", remove("concepts/Issuer.md", await at("concepts/Issuer.md")));
  for (const status of ["", "?status=proposed", "?status=published", "?status=rejected", "?status=nothing", "?status=", "?status=proposed&status=published", "?status=PROPOSED"]) await ask("GET", `/api/changes${status}`, owner);
  await each("GET", "/api/changes?status=proposed");
  await each("GET", `/api/changes/${first.json?.id}`);
  for (const id of ["0", "-1", "1.5", "abc", "99999", "2147483648", ""]) await ask("GET", `/api/changes/${id}`, owner);
  await each("POST", `/api/changes/${first.json?.id}/approve`, { note: "Good" });
  await ask("POST", `/api/changes/${first.json?.id}/approve`, { ...eva, body: { note: "Again" } });
  await ask("POST", `/api/changes/${first.json?.id}/reject`, { ...eva, body: { note: "Too late" } });
  await each("POST", `/api/changes/${second.json?.id}/reject`, { note: "  Not now  " });
  await ask("POST", `/api/changes/${second.json?.id}/reject`, { ...eva, body: { note: "Again" } });
  await ask("POST", `/api/changes/${second.json?.id}/approve`, { ...eva, body: { note: "After all" } });
  await ask("GET", `/api/changes/${second.json?.id}`, owner);
  // The home changes while the proposal waits: the proposal is joined when it is approved.
  await publish(eva, "The third line", write("Home.md", "# Home\n\nOne, by Eva.\nTwo.\nThree, by Eva.\nFour.\nFive, by Bia.\n", await at("Home.md")));
  await ask("GET", `/api/changes/${third.json?.id}`, owner);
  await ask("POST", `/api/changes/${third.json?.id}/approve`, { ...bia, body: {} });
  await ask("GET", `/api/changes/${third.json?.id}`, owner);
  await ask("GET", `/api/revisions/${await at("Home.md")}`, owner);
  // The page that a proposal deletes changes while it waits: the proposal cannot be approved.
  await publish(eva, "More about the issuer", write("concepts/Issuer.md", "# Issuer\n\nThe bank of the buyer.\n", await at("concepts/Issuer.md")));
  await ask("GET", `/api/changes/${fourth.json?.id}`, owner);
  await ask("POST", `/api/changes/${fourth.json?.id}/approve`, { ...eva, body: { note: "" } });
  await ask("POST", `/api/changes/${fourth.json?.id}/reject`, { ...eva, body: { note: "It changed" } });
  for (const body of [null, [], "x", { note: 5 }, { note: null }, { note: "n".repeat(2001) }, { note: "n".repeat(2000) }, { other: 1 }]) {
    await ask("POST", "/api/changes/99999/approve", { ...eva, body });
    await ask("POST", "/api/changes/99999/reject", { ...eva, body });
  }
  await ask("POST", "/api/changes/abc/approve", { ...eva, body: { note: 5 } });
  await ask("POST", "/api/changes/1/decide", { ...eva, body: { note: "" } });
  await ask("GET", "/api/changes/1/approve", eva);
  await ask("POST", "/api/changes/1/approve", { ...eva, raw: "{not json" });
  await ask("POST", "/api/changes/1/approve", { ...eva, raw: "" });

  // A move, a move with another content, two documents that exchange their paths, another spelling.
  await publish(eva, "Move", move("concepts/Clearing.md", "process/Clearing.md", await at("concepts/Clearing.md")));
  await ask("GET", "/api/history?path=concepts/Clearing.md", owner);
  await ask("GET", "/api/history?path=process/Clearing.md", owner);
  await publish(eva, "Move and change", move("process/Clearing.md", "process/The clearing.md", await at("process/Clearing.md"), "# The clearing\n\nThe network adds up what each bank owes.\n"));
  await publish(eva, "Onto another", move("concepts/Acquirer.md", "concepts/Issuer.md", await at("concepts/Acquirer.md")));
  await publish(eva, "To where it is", move("concepts/Acquirer.md", "concepts/Acquirer.md", await at("concepts/Acquirer.md")));
  await publish(eva, "To another kind", move("concepts/Acquirer.md", "concepts/Acquirer.bpmn", await at("concepts/Acquirer.md")));
  await publish(eva, "No base", { action: "write", path: "concepts/Acquirer.md", new_path: "concepts/Bank.md" });
  await publish(eva, "A move of nothing", move("nothing.md", "something.md", 1));
  await publish(eva, "Swap", move("concepts/Acquirer.md", "concepts/Issuer.md", await at("concepts/Acquirer.md")), move("concepts/Issuer.md", "concepts/Acquirer.md", await at("concepts/Issuer.md")));
  await publish(eva, "Spell", move("concepts/Settlement.md", "concepts/settlement.md", await at("concepts/Settlement.md")));
  await publish(eva, "Twice in one change", write("twice.md", "a"), write("Twice.md", "b"));
  await publish(eva, "A delete and a write", write("gone.md", "a"), remove("gone.md", null));
  await ask("GET", "/api/documents", owner);
  await graph(rui);

  // A deletion, the history after it, a revision that is restored, a page that comes back.
  const settlement = await at("concepts/settlement.md");
  await publish(eva, "Delete without a base", { action: "delete", path: "concepts/settlement.md" });
  await publish(eva, "Delete what is not there", remove("nothing.md", 1));
  await publish(eva, "Delete over an old revision", remove("Home.md", home));
  await publish(eva, "Delete with a content", { action: "delete", path: "concepts/settlement.md", content: "x", base_revision: settlement });
  await publish(eva, "Delete", remove("concepts/settlement.md", settlement));
  await ask("GET", "/api/history?path=concepts/settlement.md", owner);
  await ask("GET", "/api/history?path=concepts/Settlement.md", owner);
  const deletion = (await ask("GET", "/api/changes?status=published", owner)).json?.[0]?.id;
  const removed = (await ask("GET", `/api/changes/${deletion}`, owner)).json?.edits?.[0]?.revision_id;
  await ask("GET", `/api/revisions/${removed}`, owner);
  await each("POST", `/api/revisions/${removed}/restore`);
  await each("POST", `/api/revisions/${settlement}/restore`);
  await ask("POST", `/api/revisions/${settlement}/restore`, eva);
  await ask("POST", `/api/revisions/${home}/restore`, { ...eva, body: { ignored: true } });
  await ask("POST", `/api/revisions/${home}/restore`, { ...eva, raw: "not json" });
  await ask("GET", "/api/history?path=Home.md", owner);
  for (const id of ["0", "abc", "99999", "1.5", "-3"]) await ask("POST", `/api/revisions/${id}/restore`, eva);
  await ask("GET", `/api/revisions/${home}/restore`, eva);
  await publish(eva, "Delete again", remove("concepts/settlement.md", await at("concepts/settlement.md")));
  await publish(eva, "Write where a page was", write("concepts/Settlement.md", "# Settlement\n\nThe banks pay each other the net amounts.\n"));
  await ask("GET", "/api/history?path=concepts/Settlement.md", owner);
  await ask("POST", `/api/revisions/15/restore`, eva);
  await ask("POST", `/api/revisions/16/restore`, eva);

  // The search.
  for (const q of ["bank", "BANKS", "liquidacao", "liquidação", "bancos", "money", "tag:money", "#money", "ação", "Acao", "issuer bank", "\"net amounts\"", "net -amounts", "bank OR shop", "a", "the", "", " ", "%", "_", "'", "\\", "😀", "<script>", "refund", "dot", "Fees", "csv", "acquirer:*", "!!", "a".repeat(3000), "nothing-like-this"]) {
    await ask("GET", `/api/search?q=${query(q)}`, owner);
  }
  // Neither server has a model for the search by meaning.
  await each("GET", "/api/close?q=bank");
  await ask("GET", "/api/search?q=bank&q=shop", owner);
  await ask("GET", "/api/search?q=%ZZ", owner);
  await ask("GET", "/api/search?q=bank&limit=1", owner);
  await ask("POST", "/api/search?q=bank", owner);
  await each("GET", "/api/search?q=bank");
  for (const [name, who] of Object.entries(everyone)) await graph(who, name);

  // Folders that are closed, a page that is closed, and a folder that only some people change.
  const team = await ask("POST", "/api/groups", { ...owner, body: { name: "People team", members: [made.Bia] } });
  await publish(owner, "The people", write("staff/Pay.md", "# Pay\n\nWhat each bank pays its people. See [[Home]].\n"), write("staff/org.mmd", "flowchart LR\n  boss --> ana\n"), write("staff/photo.png", PIXEL), write("Open.md", "# Open\n\nSee [[Pay]] and [[Leave]].\n"), write("policies/Leave.md", "# Leave\n\nTwenty days.\n"));
  const pay = await at("staff/Pay.md");
  const photo = await at("staff/photo.png");
  await propose(caio, "About the pay, before the folder closes", write("staff/Pay.md", "# Pay\n\nMore.\n", pay), write("Open.md", "# Open\n\nBy Caio.\n", await at("Open.md")));
  const mixed = (await ask("GET", "/api/changes?status=proposed", owner)).json?.[0]?.id;
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [made.Caio], groups: [team.json?.id] } });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "rules/Fees 2026.pdf", readers: [] } });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "policies", readers: [], groups: [team.json?.id], mode: "write" } });
  const seen = ["/api/documents", "/api/search?q=pay", "/api/search?q=fees", "/api/history?path=staff/Pay.md", "/api/history?path=rules/Fees%202026.pdf", `/api/revisions/${pay}`, `/raw/${photo}`, "/raw/16", "/api/revisions/16", "/api/changes", "/api/changes?status=proposed", `/api/changes/${mixed}`, "/api/history?path=Open.md", "/api/history?path=policies/Leave.md"];
  for (const path of seen) await each("GET", path);
  for (const [name, who] of Object.entries(everyone)) await graph(who, name);
  await each("POST", `/api/revisions/${pay}/restore`);
  await each("POST", "/api/check", { edits: [write("staff/New.md", "# New\n"), write("policies/New.md", "# New\n"), write("Open.md", "# Open\n\nSee [[Pay]], [[org.mmd]] and [[Leave]].\n", await at("Open.md")), write("staff/Pay.md", "x", pay)] });
  await each("POST", "/api/changes", { message: "Into the closed folder", publish: true, edits: [write("staff/By someone.md", "# By someone\n")] });
  await each("POST", "/api/changes", { message: "Into the folder that some change", publish: true, edits: [write("policies/Leave.md", "# Leave\n\nThirty days.\n", await at("policies/Leave.md"))] });
  await publish(eva, "Move into the folder that some change", move("Open.md", "policies/Open.md", await at("Open.md")));
  await publish(eva, "Move out of the closed folder", move("staff/Pay.md", "Pay.md", pay));
  await publish(eva, "Delete in the folder that some change", remove("policies/Leave.md", await at("policies/Leave.md")));
  const leave = await propose(eva, "Proposed where only some change", write("policies/Leave.md", "# Leave\n\nForty days.\n", await at("policies/Leave.md")));
  await each("GET", `/api/changes/${leave.json?.id}`);
  await each("POST", `/api/changes/${leave.json?.id}/reject`, { note: "No" });
  const again = await propose(eva, "Proposed again", write("policies/Leave.md", "# Leave\n\nForty days.\n", await at("policies/Leave.md")));
  await each("POST", `/api/changes/${again.json?.id}/approve`, { note: "" });
  // The change with a page of the closed folder and one outside it.
  await each("POST", `/api/changes/${mixed}/approve`, { note: "" });
  await each("GET", `/api/changes/${mixed}`);
  // The group loses its member, and the rules are taken away.
  await ask("POST", `/api/groups/${team.json?.id}`, { ...owner, body: { name: "People team", members: [made.Eva] } });
  for (const path of ["/api/documents", "/api/search?q=pay", `/api/revisions/${pay}`, "/api/changes"]) {
    await ask("GET", path, { ...bia, note: "as bia" });
    await ask("GET", path, { ...eva, note: "as eva" });
  }
  await publish(eva, "By the new member", write("policies/Leave.md", "# Leave\n\nFifty days.\n", await at("policies/Leave.md")));
  await publish(bia, "By the old member", write("policies/Leave.md", "# Leave\n\nSixty days.\n", await at("policies/Leave.md")));

  // A wiki that anybody reads: what a visitor gets.
  await ask("POST", "/api/visitors", { ...owner, body: { on: true } });
  await graph();
  for (const path of ["/api/documents", "/api/search?q=bank", "/api/search?q=pay", "/raw/15", "/raw/16", `/raw/${photo}`, "/api/history?path=Home.md", "/api/revisions/1", "/api/changes", "/api/changes/1"]) await ask("GET", path);
  await ask("POST", "/api/changes", { body: { message: "By a visitor", publish: true, edits: [write("v.md", "x")] } });
  await ask("POST", "/api/check", { body: { edits: [write("v.md", "x")] } });
  await ask("POST", "/api/revisions/1/restore");
  await ask("POST", "/api/visitors", { ...owner, body: { on: false } });

  // Bodies that are not a change.
  const one = write("body.md", "x");
  const bodies = [
    null, [], "x", 5, true, {}, { message: "x" }, { message: "x", publish: true }, { message: "x", edits: [one] }, { edits: [one], publish: true },
    { message: 5, publish: true, edits: [one] }, { message: null, publish: true, edits: [one] }, { message: "", publish: true, edits: [one] }, { message: "   ", publish: true, edits: [one] },
    { message: "m".repeat(2001), publish: true, edits: [one] }, { message: "m".repeat(2000), publish: "yes", edits: [one] }, { message: "x", publish: 1, edits: [one] }, { message: "x", publish: null, edits: [one] },
    { message: "x", publish: true, edits: {} }, { message: "x", publish: true, edits: "x" }, { message: "x", publish: true, edits: null }, { message: "x", publish: true, edits: [] },
    { message: "x", publish: true, edits: [null] }, { message: "x", publish: true, edits: ["x"] }, { message: "x", publish: true, edits: [[]] }, { message: "x", publish: true, edits: [{}] },
    { message: "x", publish: true, edits: [{ action: "write" }] }, { message: "x", publish: true, edits: [{ path: "a.md" }] }, { message: "x", publish: true, edits: [{ action: "move", path: "a.md" }] },
    { message: "x", publish: true, edits: [{ action: "WRITE", path: "a.md", content: "x" }] }, { message: "x", publish: true, edits: [{ action: "write", path: 5, content: "x" }] },
    { message: "x", publish: true, edits: [{ action: "write", path: null, content: "x" }] }, { message: "x", publish: true, edits: [{ action: "write", path: "a.md", content: 5 }] },
    { message: "x", publish: true, edits: [{ action: "write", path: "a.md", content: null }] }, { message: "x", publish: true, edits: [{ action: "write", path: "a.md" }] },
    { message: "x", publish: true, edits: [{ action: "write", path: "a.md", content: "x", new_path: 5 }] }, { message: "x", publish: true, edits: [{ action: "write", path: "a.md", content: "x", new_path: null }] },
    { message: "x", publish: true, edits: [{ action: "write", path: "a.md", content: "x", base_revision: "1" }] }, { message: "x", publish: true, edits: [{ action: "write", path: "a.md", content: "x", base_revision: 1.5 }] },
    { message: "x", publish: true, edits: [{ action: "write", path: "a.md", content: "x", base_revision: -1 }] }, { message: "x", publish: true, edits: [{ action: "write", path: "a.md", content: "x", base_revision: 0 }] },
    { message: "x", publish: true, edits: [{ action: "write", path: "a.md", content: "x", base_revision: 2147483648 }] }, { message: "x", publish: true, edits: [{ action: "write", path: "a.md", content: "x", base_revision: 9007199254740993 }] },
    { message: "x", publish: true, edits: [{ action: "write", path: "a.md", content: "x", base_revision: true }] }, { message: "x", publish: true, edits: [{ action: "delete", path: "a.md" }] },
    { message: "x", publish: true, edits: [{ action: "delete", path: "Home.md", new_path: "b.md", base_revision: 1 }] }, { message: "x", publish: true, edits: [one, one] },
    { message: "x", publish: true, edits: [one], extra: { a: 1 } }, { message: "x", publish: true, edits: [{ ...one, extra: 1 }] },
    { message: "x", publish: true, edits: Array.from({ length: 101 }, (_, index) => write(`many/${index}.md`, "x")) },
    { message: "x", publish: false, edits: [write("first.md", "x"), write("second.exe", "x"), { action: "write", path: 5 }] },
  ];
  for (const body of bodies) {
    await ask("POST", "/api/changes", { ...eva, body });
    await ask("POST", "/api/check", { ...eva, body });
  }
  for (const raw of ["", "{", "[1,2", "null", "\"x\"", "{\"message\":\"x\",\"publish\":true,\"edits\":[{\"action\":\"write\",\"path\":\"dup.md\",\"path\":\"dup2.md\",\"content\":\"x\"}]}"]) {
    await ask("POST", "/api/changes", { ...eva, raw });
    await ask("POST", "/api/check", { ...eva, raw });
  }
  await ask("POST", "/api/changes", { ...eva, headers: { "content-type": "text/plain" }, body: { message: "x", publish: true, edits: [one] } });
  await ask("POST", "/api/changes", { ...eva, headers: { origin: "http://evil.test" }, body: { message: "x", publish: true, edits: [one] } });
  await ask("POST", "/api/check", { ...rui, body: null });
  await ask("POST", "/api/check", { body: null });
  await ask("PUT", "/api/changes", { ...eva, body: { message: "x", publish: true, edits: [one] } });
  await ask("DELETE", "/api/changes/1", eva);
  await ask("GET", "/api/check", eva);

  // Contents that are not what their name says, and contents at the limits.
  await check(
    eva,
    write("a.pdf", PIXEL), write("b.png", PDF), write("c.csv", "bank;fee"), write("d.txt", Buffer.from("a\u0000b").toString("base64")), write("e.svg", SVG), write("f.png", ""), write("g.png", "not base64 !!"),
    write("h.excalidraw", "{not json"), write("i.excalidraw", "{}"), write("j.bpmn", "<definitions"), write("k.drawio", "<mxfile></mxfile>"), write("l.lcl", "lcl: 1.0\nfoo"), write("m.lcl.xml", "<lcl"),
    write("n.md", "---\ntitle: [\n---\nx"), write("o.md", "---\nreview: tomorrow\ntags: 5\n---\nx"), write("p.md", ""), write("q.md", "\u0000"), write("r.md", "x".repeat(200_001)), write("s.md", "[[a|b|c]] [[]] [[ ]] ![[x]] [[Home#Part]] [[home]] [[HOME.md]]"),
  );
  await publish(eva, "Wrong and right", write("ok.md", "x"), write("a.pdf", PIXEL));
  await ask("GET", "/api/history?path=ok.md", owner);

  // Paths that try to leave the wiki, and paths that the wiki does not take.
  const hostile = [
    "../x.md", "..", ".", "/abs.md", "a/../b.md", "a/./b.md", "a//b.md", "a\\b.md", "\\\\server\\x.md", "C:\\x.md", "C:/x.md", "~/x.md", "./x.md", "a/..md", "..md", ".md", ".hidden.md", "a/.hidden/b.md", ".git/config.md",
    "x.exe", "x", "x.", "x.md.", "x.md ", " x.md", "x.md/", "/", "", " ", "\t.md", "a\nb.md", "a\u0000b.md", "a\u007fb.md", "a\u200bb.md", "a\u202eb.md", "\ufeffx.md", "x.MD", "X.Md", "CON.md", "aux.md", "com1.md", "a:b.md", "a*b.md", "a?b.md", "a<b>.md", "a|b.md", "a\"b.md",
    "%2e%2e/x.md", "%2e%2e%2fx.md", "a%00b.md", "a%2fb.md", "café.md", "cafe\u0301.md", "😀.md", "a b.md", "a  b.md", "a/b /c.md", "a/ b/c.md", `${"d/".repeat(60)}x.md`, `${"n".repeat(250)}.md`, `${"n".repeat(1000)}.md`, `${"é".repeat(300)}.md`, "x.lcl.xml", "x.xml", "x.lcl.md", "x.tar.gz", "x.html", "x.js", "x.svg",
  ];
  for (const path of hostile) await check(eva, write(path, "x"));
  for (const path of ["../x.md", "/abs.md", "a//b.md", "x.exe", "", "a\u0000b.md", "x.md ", `${"n".repeat(1000)}.md`]) {
    await check(eva, move("Home.md", path, 1));
    await publish(eva, "A hostile path", write(path, "x"));
    await ask("GET", `/api/history?path=${query(path)}`, owner);
  }
  await publish(eva, "Paths that are taken", write("café.md", "one"), write("😀.md", "two"), write("a b.md", "three"), write("x.MD", "four"));
  await publish(eva, "Another spelling of one that is taken", write("cafe\u0301.md", "five"), write("CAFÉ.md", "six"));
  await ask("GET", "/api/documents", owner);
  await ask("GET", "/api/changes", owner);
  await graph(owner);

  // Following one document by its path: as it is written, without its `.md`, in another case,
  // by a path it had before, inside a closed folder, and where there is no document.
  for (const path of ["Home.md", "Home", "home.md", "Pay.md", "staff/Pay.md", "staff/By someone.md", "rules/Fees 2026.pdf", "café.md", "nowhere.md", "", "../x.md"]) {
    await each("POST", "/api/follow", { path, on: true });
  }
  await each("GET", "/api/following");
  await each("POST", "/api/follow", { path: "Home.md", on: false });
  await ask("POST", "/api/follow", { ...eva, body: { path: "Home.md", folder: "concepts", on: true } });
  // A body that starts with a byte order mark is read as if it had none.
  await ask("POST", "/api/follow", { ...eva, raw: '\ufeff{"folder":"marked","on":true}' });
  await ask("POST", "/api/follow", { ...eva, raw: '\ufeff\ufeff{"folder":"marked twice","on":true}' });
  await ask("POST", "/api/follow", { ...eva, raw: '\ufeff\ufeff\ufeff{"folder":"marked three times","on":true}' });
  await ask("POST", "/api/follow", { ...eva, raw: '{\ufeff"folder":"marked inside","on":true}' });
  await ask("POST", "/api/follow", { ...eva, raw: '\ufeff' });

  // Mermaid diagrams that do not draw. A document that is one is refused, with the line and
  // the column; a page that holds one is saved, and its author is told.
  const wrong = "flowchart LR\n a --> \n";
  const diagrams = [
    write("wrong/arrow.mmd", wrong),
    write("wrong/unknown.mmd", "a drawing of something\n"),
    write("wrong/empty.mmd", ""),
    write("wrong/blank.mmd", " \n\t\n"),
    write("wrong/only a comment.mmd", "%% nothing drawn\n"),
    write("wrong/state.mmd", "stateDiagram-v2\n [*] --> \n"),
    write("wrong/sequence.mmd", "sequenceDiagram\n Shop->>: authorize\n"),
    write("wrong/class.mmd", "classDiagram\n class {\n"),
    write("wrong/pie.mmd", "pie title Outcomes\n \"Approved\" 92\n"),
    write("wrong/ação 😀.mmd", "flowchart LR\n ação[\"São Paulo 😀\"] --> \n"),
    write("wrong/a page as a diagram.mmd", "# A page\n\nNot a diagram.\n"),
    write("wrong/windows.mmd", "flowchart LR\r\n a --> \r\n"),
    write("right/flow.mmd", "flowchart LR\n a --> b\n"),
    write("right/state.mmd", "stateDiagram-v2\n [*] --> Authorized\n Authorized --> [*]\n"),
    write("right/class.mmd", "classDiagram\n class Payment\n"),
    write("right/pie.mmd", "pie title Outcomes\n \"Approved\" : 92\n \"Declined\" : 8\n"),
    write("right/sequence.mmd", "sequenceDiagram\n  Shop->>Acquirer: authorize\n"),
    write("right/windows.mmd", "flowchart LR\r\n a --> b\r\n"),
  ];
  const fence = (text, mark = "```") => `${mark}mermaid\n${text}${mark}\n`;
  const drawn = [
    write("pages/One wrong.md", `Text\n\n${fence(wrong)}`),
    write("pages/One right.md", `# Right\n\n${fence("sequenceDiagram\n  Shop->>Acquirer: authorize\n")}`),
    write("pages/Two wrong and one right.md", `${fence(wrong)}\n${fence("flowchart LR\n a --> b\n")}\n${fence("nothing known\n", "~~~")}`),
    write("pages/An empty one.md", `${fence("")}\n${fence(" \n")}`),
    write("pages/In a quote and a list.md", `> ${fence(wrong).replaceAll("\n", "\n> ")}\n\n- item\n\n  ${fence(wrong).replaceAll("\n", "\n  ")}\n`),
    write("pages/Not closed.md", `\`\`\`mermaid\n${wrong}`),
    write("pages/Other names.md", `\`\`\`Mermaid\n${wrong}\`\`\`\n\n\`\`\`mermaid extra\n${wrong}\`\`\`\n\n\`\`\` mermaid\n${wrong}\`\`\`\n\n\`\`\`mermaidx\n${wrong}\`\`\`\n\n    \`\`\`mermaid\n    ${wrong}    \`\`\`\n`),
    write("pages/With front matter.md", `---\ntitle: Drawn\n---\n${fence(wrong)}`),
  ];
  for (const who of [owner, caio, rui, {}]) await check(who, ...diagrams, ...drawn);
  for (const edit of diagrams) await check(owner, edit);
  // One wrong diagram stops the whole change, published or proposed, and nothing is kept.
  for (const edit of diagrams.slice(0, 4)) await publish(owner, "A diagram that does not draw", edit);
  await publish(eva, "A right page and a wrong diagram", write("pages/Beside.md", "# Beside\n"), diagrams[0]);
  await propose(caio, "A wrong diagram, proposed", diagrams[0]);
  await propose(bot, "A wrong diagram, by an agent", write("drafts/arrow.mmd", wrong));
  for (const path of ["wrong/arrow.mmd", "wrong/unknown.mmd", "wrong/empty.mmd", "pages/Beside.md", "drafts/arrow.mmd"]) await ask("GET", `/api/history?path=${query(path)}`, owner);
  // The right ones are saved, and one of them cannot become wrong.
  await publish(owner, "Diagrams that draw", ...diagrams.filter((edit) => edit.path.startsWith("right/")));
  await publish(eva, "A right diagram made wrong", write("right/flow.mmd", wrong, await at("right/flow.mmd")));
  await publish(eva, "A right diagram moved and made wrong", move("right/state.mmd", "right/moved.mmd", await at("right/state.mmd"), "stateDiagram-v2\n [*] --> \n"));
  await ask("GET", `/api/history?path=${query("right/flow.mmd")}`, owner);
  // A page that is moved to the path of a diagram is read as one.
  await publish(owner, "A page that will be moved", write("pages/To move.md", "# A page\n\nNot a diagram.\n"));
  await publish(eva, "A page moved to the path of a diagram", move("pages/To move.md", "pages/moved.mmd", await at("pages/To move.md")));
  await publish(eva, "A page moved and made a diagram", move("pages/To move.md", "pages/moved.mmd", await at("pages/To move.md"), "flowchart LR\n a --> b\n"));
  // A page stays a page: it is saved, proposed and approved with its warnings.
  await publish(eva, "Pages with diagrams", ...drawn);
  const proposal = await propose(caio, "A page with a wrong diagram, proposed", write("pages/Proposed.md", fence(wrong)));
  await ask("GET", `/api/changes/${proposal.json?.id}`, owner);
  await ask("POST", `/api/changes/${proposal.json?.id}/approve`, { ...owner, body: { note: "" } });
  for (const edit of drawn) await ask("GET", `/api/history?path=${query(edit.path)}`, owner);
  await ask("GET", "/api/changes", owner);

  // What each person was told of all of the above.
  await each("GET", "/api/notices");
  await each("GET", "/api/following");
}
