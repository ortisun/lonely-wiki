// Writing together, as far as one request after another shows it: the address of the sessions
// asked without a WebSocket, and `POST /api/together/save` by people who are in no session,
// with bodies that are wrong in every shape. A session itself is a WebSocket that both ends
// write to: tools/compare/together.mjs opens it against both servers.
export default async function together({ ask, ownerToken }) {
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const access = async (name, kind, role) => {
    const made = await ask("POST", "/api/access", { ...owner, body: { name, kind, role } });
    return { headers: { authorization: `Bearer ${made.json.token}` } };
  };
  const people = { owner, eva: await access("Eva", "person", "editor"), caio: await access("Caio", "person", "proposer"), rui: await access("Rui", "person", "reader"), bot: await access("bot", "agent", "proposer"), nobody: {} };
  const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
  const write = (path, content) => ({ action: "write", path, content });
  await ask("POST", "/api/changes", {
    ...owner,
    body: { message: "Fill", publish: true, edits: [write("Clearing.md", "# Clearing\n\nThe bank sends the files at night.\n"), write("people/Pay.md", "# Pay\n"), write("flow.mmd", "flowchart LR\n  bank --> shop\n"), write("card.png", PIXEL)] },
  });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "people", readers: [] } });

  // The address of the sessions, asked as any other address: it is none of the API.
  for (const [name, who] of Object.entries(people)) {
    await ask("GET", "/api/together?path=Clearing.md", { ...who, note: `as ${name}` });
    await ask("POST", "/api/together", { ...who, body: { path: "Clearing.md" }, note: `as ${name}` });
  }
  for (const path of ["/api/together", "/api/together?path=Nothing.md", "/api/together?path=Clearing.md&seed=1", "/api/together/", "/api/together/save", "/api/together/other"]) await ask("GET", path, people.eva);
  await ask("GET", "/api/together?path=Clearing.md", { ...people.eva, headers: { ...people.eva.headers, origin: "https://evil.example" }, note: "from another site" });
  await ask("DELETE", "/api/together/save", people.eva);

  // A save by someone who writes with nobody.
  const save = (more = {}) => ({ path: "Clearing.md", message: "", publish: true, vector: "AA==", edits: [], ...more });
  for (const [name, who] of Object.entries(people)) await ask("POST", "/api/together/save", { ...who, body: save(), note: `as ${name}` });
  for (const path of ["Nothing.md", "clearing.md", " /Clearing.md", "flow.mmd", "card.png", "people/Pay.md", "", "../x.md", "p".repeat(1001)]) {
    await ask("POST", "/api/together/save", { ...people.eva, body: save({ path }) });
    await ask("POST", "/api/together/save", { ...owner, body: save({ path }) });
  }

  // Bodies that are not a save. What a body lacks is said before the document is looked for.
  const file = { action: "write", path: "card.png", content: PIXEL, base_revision: null };
  const bodies = [
    null, [], "x", 7, {}, { path: "Clearing.md" }, save({ path: 5 }), save({ path: null }), save({ message: 5 }), save({ message: "x".repeat(2000) }), save({ message: "x".repeat(2001) }),
    save({ publish: "yes" }), save({ publish: 1 }), save({ publish: null }), save({ vector: 5 }), save({ vector: null }), save({ vector: "x".repeat(200_001) }), save({ vector: "not base64 at all" }), save({ vector: "" }),
    save({ base: 1 }), save({ base: 1.5 }), save({ base: "1" }), save({ base: null }), save({ base: -1 }), save({ base: 1e30 }),
    save({ edits: null }), save({ edits: {} }), save({ edits: [null] }), save({ edits: [{}] }), save({ edits: [{ ...file, action: "move" }] }), save({ edits: [{ ...file, path: 5 }] }), save({ edits: [{ ...file, base_revision: "1" }] }),
    save({ edits: [{ ...file, base_revision: 1.5 }] }), save({ edits: [{ ...file, new_path: null }] }), save({ edits: [{ ...file, content: 5 }] }), save({ edits: [file] }), save({ edits: Array(50).fill(file) }), save({ edits: Array(51).fill(file) }),
    save({ more: true }), save({ path: "Nothing.md", vector: 5 }), save({ path: "Nothing.md", edits: Array(51).fill(file) }),
  ];
  for (const body of bodies) await ask("POST", "/api/together/save", { ...people.eva, body });
  await ask("POST", "/api/together/save", { ...people.eva, raw: "{not json", note: "a body that is not JSON" });
  await ask("POST", "/api/together/save", { ...people.eva, raw: "", note: "no body" });
  await ask("POST", "/api/together/save", { ...people.eva, raw: JSON.stringify(save()), headers: { ...people.eva.headers, "content-type": "text/plain" }, note: "a body of another type" });
}
