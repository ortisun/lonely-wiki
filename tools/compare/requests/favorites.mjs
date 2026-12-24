// The favorites of each person: a session with people of every role, two agents and nobody.
// Documents are marked by their path as it is written, without `.md`, in another case and by a
// path they had before. Folders are closed and opened, a document moves into a closed folder
// and out of it, and one is deleted and written again. Then a visitor of a public wiki, bodies
// that are wrong in every shape, and someone whose access ended.
const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const PDF = Buffer.from("%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n", "latin1").toString("base64");
const query = (path) => encodeURIComponent(path);

export default async function favorites({ ask, ownerToken }) {
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const made = {};
  const access = async (name, kind, role) => {
    const answer = await ask("POST", "/api/access", { ...owner, body: { name, kind, role } });
    made[name] = answer.json.principal.id;
    if (kind === "agent") return { headers: { authorization: `Bearer ${answer.json.token}` } };
    return { cookie: (await ask("POST", "/api/session", { body: { token: answer.json.token } })).cookie };
  };
  const eva = await access("Eva", "person", "editor");
  const bia = await access("Bia", "person", "editor");
  const caio = await access("Caio", "person", "proposer");
  const rui = await access("Rui", "person", "reader");
  const bot = await access("bot", "agent", "proposer");
  const spy = await access("spy", "agent", "reader");
  const everyone = { owner, eva, bia, caio, rui, bot, spy, nobody: {} };
  const each = async (method, path, body) => {
    for (const [name, who] of Object.entries(everyone)) await ask(method, path, { ...who, body, note: `as ${name}` });
  };
  const write = (path, content, base_revision) => ({ action: "write", path, content, ...(base_revision === undefined ? {} : { base_revision }) });
  const move = (path, new_path, base_revision) => ({ action: "write", path, new_path, base_revision });
  const remove = (path, base_revision) => ({ action: "delete", path, base_revision });
  const publish = (who, message, ...edits) => ask("POST", "/api/changes", { ...who, body: { message, publish: true, edits } });
  const at = async (path) => (await ask("GET", `/api/history?path=${query(path)}`, owner)).json?.[0]?.id;
  const mark = (who, path, on = true) => ask("POST", "/api/favorite", { ...who, body: { path, on } });
  const marks = () => each("GET", "/api/favorites");

  // A wiki with nothing in it.
  await marks();
  await each("POST", "/api/favorite", { path: "Home.md", on: true });
  await each("POST", "/api/favorite", { path: "Home.md", on: false });

  await publish(
    owner, "Fill the wiki",
    write("Home.md", "# Home\n\nSee [[Clearing]].\n"), write("concepts/Clearing.md", "# Clearing\n"), write("concepts/Settlement.md", "# Settlement\n"),
    write("staff/Pay.md", "# Pay\n"), write("staff/photo.png", PIXEL), write("rules/Fees 2026.pdf", PDF), write("map.mmd", "flowchart LR\n  a --> b\n"),
    write("notes/Ação & reação 😀.md", "# Ação\n"), write("policies/Leave.md", "# Leave\n"),
  );

  // On, twice, off, twice, by each person and by who has no favorites.
  await each("POST", "/api/favorite", { path: "Home.md", on: true });
  await each("POST", "/api/favorite", { path: "Home.md", on: true });
  await marks();
  await mark(eva, "concepts/Clearing.md");
  await mark(eva, "staff/Pay.md");
  await mark(eva, "staff/photo.png");
  await mark(eva, "rules/Fees 2026.pdf");
  await mark(eva, "map.mmd");
  await mark(eva, "notes/Ação & reação 😀.md");
  await mark(bia, "staff/Pay.md");
  await mark(caio, "staff/Pay.md");
  await mark(rui, "staff/Pay.md");
  await mark(rui, "policies/Leave.md");
  await mark(owner, "staff/Pay.md");
  await marks();
  await mark(eva, "map.mmd", false);
  await mark(eva, "map.mmd", false);
  await mark(bia, "map.mmd", false);
  await marks();

  // A path as it is written, and as a person writes it.
  for (const path of ["home", "HOME.md", "Home", "concepts/settlement", "CONCEPTS/SETTLEMENT.MD", "/Home.md", "//Home.md", " Home.md", "Home.md ", "Home.md/", "notes/ação & reação 😀", "nothing.md", "", " ", "concepts", "concepts/", "staff/photo", "rules/Fees 2026"]) {
    await mark(bia, path);
    await mark(bia, path, false);
  }
  await mark(bia, "concepts/settlement");
  await marks();

  // Folders that are closed, a page that is closed, and a folder that only some people change.
  const team = await ask("POST", "/api/groups", { ...owner, body: { name: "People team", members: [made.Bia] } });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [made.Caio], groups: [team.json?.id] } });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "rules/Fees 2026.pdf", readers: [] } });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "policies", readers: [], mode: "write" } });
  await marks();
  await each("POST", "/api/favorite", { path: "staff/Pay.md", on: true });
  await each("POST", "/api/favorite", { path: "staff/pay", on: false });
  await each("POST", "/api/favorite", { path: "rules/Fees 2026.pdf", on: true });
  await each("POST", "/api/favorite", { path: "policies/Leave.md", on: true });
  await marks();
  // The group loses its member, and the rules are taken away: the marks come back.
  await ask("POST", `/api/groups/${team.json?.id}`, { ...owner, body: { name: "People team", members: [made.Eva] } });
  await marks();
  const rules = (await ask("GET", "/api/access", owner)).json?.closed ?? [];
  for (const rule of rules) await ask("DELETE", `/api/closed/${rule.id}`, owner);
  await marks();

  // A document that moves: by the path it has, by the one it had, into a closed folder and out.
  await ask("POST", "/api/closed", { ...owner, body: { folder: "board", readers: [made.Bia] } });
  await publish(eva, "Move", move("concepts/Clearing.md", "process/The clearing.md", await at("concepts/Clearing.md")));
  await marks();
  await mark(rui, "concepts/Clearing.md");
  await mark(caio, "process/The clearing.md");
  await mark(caio, "process/the clearing");
  await marks();
  await publish(owner, "Into the closed folder", move("process/The clearing.md", "board/Clearing.md", await at("process/The clearing.md")));
  await marks();
  await each("POST", "/api/favorite", { path: "concepts/Clearing.md", on: true });
  await each("POST", "/api/favorite", { path: "process/The clearing.md", on: false });
  await publish(owner, "Out of the closed folder", move("board/Clearing.md", "concepts/Clearing.md", await at("board/Clearing.md")));
  await marks();

  // A document that is deleted, and one that is written where it was.
  await publish(eva, "Delete", remove("Home.md", await at("Home.md")));
  await marks();
  await each("POST", "/api/favorite", { path: "Home.md", on: true });
  await each("POST", "/api/favorite", { path: "home", on: true });
  await mark(rui, "Home.md", false);
  await marks();
  await publish(eva, "Write where a page was", write("Home.md", "# Home again\n"));
  await marks();
  await each("POST", "/api/favorite", { path: "Home.md", on: true });
  await marks();
  await publish(eva, "Delete an image", remove("staff/photo.png", await at("staff/photo.png")));
  await marks();

  // A wiki that anybody reads: a visitor has no favorites.
  await ask("POST", "/api/visitors", { ...owner, body: { on: true } });
  await ask("GET", "/api/favorites");
  await ask("POST", "/api/favorite", { body: { path: "Home.md", on: true } });
  await ask("POST", "/api/favorite", { body: { path: "Home.md", on: false } });
  await ask("POST", "/api/favorite", { body: {} });
  await ask("GET", "/api/favorites", { headers: { authorization: "Bearer lw_invented_invented_invented" } });
  await ask("POST", "/api/visitors", { ...owner, body: { on: false } });

  // Bodies that are not a mark, by a person and by an agent: the body is read before the person.
  const bodies = [
    null, [], "x", 5, true, {}, { path: "Home.md" }, { on: true }, { path: 5, on: true }, { path: null, on: true }, { path: ["Home.md"], on: true }, { path: { path: "Home.md" }, on: true },
    { path: "Home.md", on: "yes" }, { path: "Home.md", on: 1 }, { path: "Home.md", on: 0 }, { path: "Home.md", on: null }, { path: "Home.md", on: "true" }, { path: "Home.md", on: [true] },
    { path: "Home.md", on: true, extra: { a: 1 } }, { PATH: "Home.md", ON: true }, { path: "", on: true }, { path: " ", on: false }, { path: "../Home.md", on: true }, { path: "a/../Home.md", on: true },
    { path: "%2e%2e/Home.md", on: true }, { path: "Home.md%00", on: true }, { path: "Home.md\u0000", on: true }, { path: "a\\b.md", on: true }, { path: "<script>alert(1)</script>", on: true },
    { path: "`Home.md`", on: true }, { path: "😀".repeat(50), on: true }, { path: `${"d/".repeat(200)}x.md`, on: true }, { path: "n".repeat(5000), on: false }, { path: "Home.md\n", on: true }, { path: "\ufeffHome.md", on: true },
  ];
  for (const body of bodies) {
    await ask("POST", "/api/favorite", { ...rui, body });
    await ask("POST", "/api/favorite", { ...bot, body });
  }
  for (const raw of ["", "{", "[1,2", "null", "true", "\"Home.md\"", "{\"path\":\"Home.md\",\"on\":true,\"on\":false}", "{\"path\":\"Home.md\",\"path\":\"nothing.md\",\"on\":true}", "\ufeff{\"path\":\"Home.md\",\"on\":true}", "{\"path\":\"Home.md\",\"on\":true} trailing"]) {
    await ask("POST", "/api/favorite", { ...rui, raw });
  }
  await ask("POST", "/api/favorite", { ...rui, headers: { "content-type": "text/plain" }, body: { path: "Home.md", on: true } });
  await ask("POST", "/api/favorite", { ...rui, headers: { "content-type": null }, body: { path: "Home.md", on: true } });
  await ask("POST", "/api/favorite", { ...rui, headers: { origin: "http://evil.test" }, body: { path: "Home.md", on: true } });
  await ask("POST", "/api/favorite", { ...rui, headers: { "sec-fetch-site": "cross-site" }, body: { path: "Home.md", on: true } });
  await ask("POST", "/api/favorite", { ...rui, headers: { "content-type": "application/json; charset=utf-8", "sec-fetch-site": "same-origin" }, body: { path: "Home.md", on: true } });
  await marks();

  // The addresses take one method each, and nothing after them.
  for (const [method, path] of [["GET", "/api/favorite"], ["PUT", "/api/favorite"], ["DELETE", "/api/favorite"], ["POST", "/api/favorites"], ["DELETE", "/api/favorites"], ["HEAD", "/api/favorites"], ["GET", "/api/favorites/"], ["GET", "/api/favorites/1"], ["POST", "/api/favorite/Home.md"], ["GET", "/api/favorites?path=Home.md"], ["GET", "/api/Favorites"], ["GET", "/api/%66avorites"]]) {
    await ask(method, path, rui);
  }

  // Someone whose access ended, and the marks of the others after it.
  await ask("DELETE", `/api/access/${made.Rui}`, owner);
  await ask("GET", "/api/favorites", rui);
  await ask("POST", "/api/favorite", { ...rui, body: { path: "Home.md", on: false } });
  await marks();
}
