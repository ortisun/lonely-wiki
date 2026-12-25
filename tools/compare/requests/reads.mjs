// How many times each document was opened: a session with people of every role, two agents
// and nobody, in a wiki that is not public and then in one that is. Documents of several kinds
// are opened by their path as it is written, without `.md`, in another case and by a path they
// had before, in folders that are closed, after they move and after they are deleted. Then
// bodies that are wrong in every shape.
//
// `POST /api/read` answers `{}` and no number, and the addresses that show a count
// (`/api/document`, `/api/upkeep`) show what one reader may see: tools/compare/requests/shell.mjs
// asks them. So after each part the
// table `reads` of the server that is asked goes into the lines to compare, as the note of a
// request to `/health`: the document, how many times it was opened, and whether the day is
// today. The columns of the table go with it, since the wiki keeps a number for a document and
// a day, and nothing about who opened it.
import { kept } from "../kept.mjs";

const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const PDF = Buffer.from("%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n", "latin1").toString("base64");
const query = (path) => encodeURIComponent(path);

export default async function reads({ ask, ownerToken }) {
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const made = {};
  const access = async (name, kind, role) => {
    const answer = await ask("POST", "/api/access", { ...owner, body: { name, kind, role } });
    made[name] = answer.json.principal.id;
    if (kind === "agent") return { headers: { authorization: `Bearer ${answer.json.token}` } };
    return { cookie: (await ask("POST", "/api/session", { body: { token: answer.json.token } })).cookie };
  };
  const eva = await access("Eva", "person", "editor");
  const caio = await access("Caio", "person", "proposer");
  const rui = await access("Rui", "person", "reader");
  const bot = await access("bot", "agent", "proposer");
  const spy = await access("spy", "agent", "reader");
  const everyone = { owner, eva, caio, rui, bot, spy, nobody: {} };
  const each = async (path) => {
    for (const [name, who] of Object.entries(everyone)) await ask("POST", "/api/read", { ...who, body: { path }, note: `as ${name}` });
  };
  const write = (path, content, base_revision) => ({ action: "write", path, content, ...(base_revision === undefined ? {} : { base_revision }) });
  const move = (path, new_path, base_revision) => ({ action: "write", path, new_path, base_revision });
  const remove = (path, base_revision) => ({ action: "delete", path, base_revision });
  const publish = (who, message, ...edits) => ask("POST", "/api/changes", { ...who, body: { message, publish: true, edits } });
  const at = async (path) => (await ask("GET", `/api/history?path=${query(path)}`, owner)).json?.[0]?.id;
  const read = (who, path) => ask("POST", "/api/read", { ...who, body: { path } });

  /** What the server kept of the readings, as a line to compare. */
  const counted = async (after) => {
    const today = new Date().toISOString().slice(0, 10);
    const rows = await kept("select d.id, d.path, r.day::text as day, r.views from reads r join documents d on d.id = r.document_id order by d.id, r.day");
    const columns = await kept("select column_name as name, data_type as type from information_schema.columns where table_name = 'reads' order by ordinal_position");
    const said = rows.map((row) => `${row.id} ${row.path} ${row.day === today ? "today" : row.day} ${row.views}`).join("; ");
    await ask("GET", "/health", { note: `the readings after ${after}: ${said || "none"} | ${columns.map((one) => `${one.name} ${one.type}`).join(", ")}` });
  };

  // A wiki with nothing in it.
  await each("Home.md");
  await counted("nothing");

  await publish(
    owner, "Fill the wiki",
    write("Home.md", "# Home\n\nSee [[Clearing]].\n"), write("concepts/Clearing.md", "# Clearing\n"), write("concepts/Settlement.md", "# Settlement\n"),
    write("staff/Pay.md", "# Pay\n"), write("staff/photo.png", PIXEL), write("pictures/dot.png", PIXEL), write("rules/Fees 2026.pdf", PDF), write("map.mmd", "flowchart LR\n  a --> b\n"),
    write("templates/Decision.md", "**{{title}}.**\n"), write("notes/Ação & reação 😀.md", "# Ação\n"), write("policies/Leave.md", "# Leave\n"),
  );

  // Each person once in half an hour, an agent never, and nobody in a wiki that is not public.
  await each("Home.md");
  await each("Home.md");
  await counted("the home, twice by each");
  // The same document by another spelling of its path is the same document.
  for (const path of ["home", "HOME.md", "Home", "/Home.md", "//Home.md", "home.MD"]) await read(eva, path);
  for (const path of ["concepts/Clearing.md", "concepts/clearing", "pictures/dot.png", "rules/Fees 2026.pdf", "map.mmd", "templates/Decision.md", "notes/Ação & reação 😀.md", "notes/ação & reação 😀", "policies/Leave.md"]) {
    await read(eva, path);
    await read(rui, path);
    await read(bot, path);
  }
  // What is no document, and what is no path of the wiki.
  for (const path of ["nothing.md", "", " ", "concepts", "concepts/", "pictures/dot", "../Home.md", "a/../Home.md", "Home.md/", " Home.md", "Home.md ", "%2e%2e/Home.md", "Home.md%00", "a\\b.md", "<script>alert(1)</script>", "`x`", "😀".repeat(50), `${"d/".repeat(200)}x.md`, "n".repeat(5000)]) {
    await read(caio, path);
  }
  await read(caio, "Home.md\u0000");
  await counted("every kind, by a person, a reader and an agent");

  // Folders that are closed, a page that is closed, and a folder that only some people change.
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [made.Caio] } });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "rules/Fees 2026.pdf", readers: [] } });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "policies", readers: [], mode: "write" } });
  await each("staff/Pay.md");
  await each("staff/pay");
  await each("staff/photo.png");
  await each("rules/Fees 2026.pdf");
  await each("policies/Leave.md");
  await counted("the closed folders");

  // A document that moves is the same document, by the path it has and by the one it had.
  await publish(eva, "Move", move("concepts/Settlement.md", "process/Settlement.md", await at("concepts/Settlement.md")));
  await each("concepts/Settlement.md");
  await each("process/Settlement.md");
  await publish(owner, "Into the closed folder", move("process/Settlement.md", "staff/Settlement.md", await at("process/Settlement.md")));
  await each("process/Settlement.md");
  await each("concepts/Settlement.md");
  await counted("a document that moved");

  // A document that was deleted is read by a person, and that is not a reading.
  await publish(eva, "Delete", remove("map.mmd", await at("map.mmd")));
  await publish(eva, "Delete what nobody opened", remove("pictures/dot.png", await at("pictures/dot.png")));
  await each("map.mmd");
  await each("pictures/dot.png");
  await publish(eva, "Write where a document was", write("map.mmd", "flowchart LR\n  b --> c\n"));
  await each("map.mmd");
  await counted("a document that was deleted, and one written where it was");

  // A wiki that anybody reads: every visitor counts, since one is not told from another.
  await ask("POST", "/api/visitors", { ...owner, body: { on: true } });
  for (const path of ["Home.md", "Home.md", "home", "concepts/Clearing.md", "staff/Pay.md", "rules/Fees 2026.pdf", "policies/Leave.md", "pictures/dot.png", "nothing.md", "", "templates/Decision.md", "notes/Ação & reação 😀.md"]) await read({}, path);
  await ask("POST", "/api/read", { headers: { authorization: "Bearer lw_invented_invented_invented" }, body: { path: "Home.md" } });
  await ask("POST", "/api/read", { headers: { cookie: "lonely_wiki=lw_invented_invented_invented" }, body: { path: "Home.md" } });
  await each("concepts/Clearing.md");
  await counted("the visitors");

  // Bodies that are not a path, by the owner and by a visitor.
  const bodies = [
    null, [], "x", 5, true, {}, { path: 5 }, { path: null }, { path: true }, { path: ["Home.md"] }, { path: { path: "Home.md" } }, { PATH: "Home.md" }, { paths: ["Home.md"] },
    { path: "Home.md", who: "Eva", views: 1000, day: "2020-01-01" }, { path: "Home.md", document_id: 2 },
  ];
  for (const body of bodies) {
    await ask("POST", "/api/read", { ...owner, body });
    await ask("POST", "/api/read", { body });
  }
  for (const raw of ["", "{", "[1,2", "null", "\"Home.md\"", "{\"path\":\"Home.md\",\"path\":\"nothing.md\"}", "{\"path\":\"nothing.md\",\"path\":\"Home.md\"}", "\ufeff{\"path\":\"Home.md\"}", "{\"path\":\"Home.md\"} trailing"]) {
    await ask("POST", "/api/read", { ...owner, raw });
    await ask("POST", "/api/read", { raw });
  }
  // A request that writes comes from the screens, for a visitor as for anyone.
  for (const headers of [{ "content-type": "text/plain" }, { "content-type": null }, { origin: "http://evil.test" }, { "sec-fetch-site": "cross-site" }, { "sec-fetch-site": "same-site" }, { "content-type": "application/json; charset=utf-8", "sec-fetch-site": "same-origin" }]) {
    await ask("POST", "/api/read", { headers, body: { path: "concepts/Clearing.md" } });
    await ask("POST", "/api/read", { ...caio, headers, body: { path: "concepts/Clearing.md" } });
  }
  // The address is told, and tells nothing.
  for (const [method, path] of [["GET", "/api/read"], ["GET", "/api/read?path=Home.md"], ["PUT", "/api/read"], ["DELETE", "/api/read"], ["HEAD", "/api/read"], ["POST", "/api/read/"], ["POST", "/api/read/Home.md"], ["POST", "/api/reads"], ["GET", "/api/reads"], ["POST", "/api/Read"], ["POST", "/api/%72ead"]]) {
    await ask(method, path, { body: { path: "Home.md" } });
    await ask(method, path, { ...owner, body: { path: "Home.md" } });
  }
  await counted("the wrong bodies");

  // The wiki closes again, and someone's access ends.
  await ask("POST", "/api/visitors", { ...owner, body: { on: false } });
  await read({}, "Home.md");
  await ask("DELETE", `/api/access/${made.Rui}`, owner);
  await read(rui, "policies/Leave.md");
  await counted("the wiki closed again");
}
