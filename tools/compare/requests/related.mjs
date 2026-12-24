// The documents close to a text that someone writes, at `POST /api/related`: who may ask, what
// a body must be, the words that find a document, and what a closed folder hides.
export default async function related({ ask, ownerToken }) {
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const access = async (name, kind, role) => {
    const made = await ask("POST", "/api/access", { ...owner, body: { name, kind, role } });
    return { headers: { authorization: `Bearer ${made.json.token}` } };
  };
  const people = { owner, eva: await access("Eva", "person", "editor"), caio: await access("Caio", "person", "proposer"), rui: await access("Rui", "person", "reader"), bot: await access("bot", "agent", "proposer"), nobody: {} };
  const write = (path, content) => ({ action: "write", path, content });
  await ask("POST", "/api/changes", {
    ...owner,
    body: {
      message: "Fill", publish: true, edits: [
        write("concepts/Settlement.md", "# Settlement\n\nThe banks pay each other the net amounts. After this the acquirer pays the shop.\n"),
        write("concepts/Clearing.md", "# Clearing\n\nThe card network adds up what each bank owes the others.\n"),
        write("concepts/Refund.md", "# Refund\n\nThe shop gives the money back to the buyer.\n"),
        write("concepts/Acquirer.md", "---\ntitle: Acquirer\ntags: [bank]\n---\nThe bank of the shop.\n"),
        write("people/Pay.md", "# Pay\n\nWhat each bank pays its people.\n"),
        write("templates/Concept.md", "# A concept\n\nThe bank and the shop.\n"),
        write("notes/Today.md", "# Today\n\nThe bank pays the shop.\n"),
        write("notes/Liquidação.md", "# Liquidação\n\nA liquidação é quando os bancos pagam; não é a compensação.\n"),
        write("flow.mmd", "flowchart LR\n  bank --> shop\n"),
      ],
    },
  });
  const texts = [
    "When the bank pays the shop, the acquirer keeps its fee.", "the bank and the shop", "It is.", "", " ", "What the bank pays", "Os bancos pagam a liquidação", "BANK", "bank bank bank shop", "See `bank()` at https://example.com/bank and [[Clearing|the clearing]] of **cards**.",
    "nothing-like-this", "😀 bank", "bank's shop: 'net' \"amounts\"", "a:b & c | !d (e) <f>", "x".repeat(20_000),
  ];
  for (const text of texts) await ask("POST", "/api/related", { ...owner, body: { path: "notes/Today.md", text } });
  for (const path of ["", "nothing.md", "NOTES/today.md", "concepts/Settlement.md", "../x.md", "p".repeat(1000)]) await ask("POST", "/api/related", { ...owner, body: { path, text: "the bank and the shop" } });
  for (const [name, who] of Object.entries(people)) await ask("POST", "/api/related", { ...who, body: { path: "notes/Today.md", text: "What the bank pays" }, note: `as ${name}` });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "people", readers: [] } });
  for (const [name, who] of Object.entries(people)) await ask("POST", "/api/related", { ...who, body: { path: "notes/Today.md", text: "What the bank pays" }, note: `as ${name}` });

  // Bodies that are not a question.
  for (const body of [null, [], "x", {}, { path: "a.md" }, { text: "x" }, { path: 5, text: "x" }, { path: "a.md", text: 5 }, { path: null, text: null }, { path: "p".repeat(1001), text: "x" }, { path: "a.md", text: "x".repeat(20_001) }, { path: "a.md", text: "bank", limit: 1 }]) {
    await ask("POST", "/api/related", { ...owner, body });
  }
  await ask("POST", "/api/related", { ...people.rui, body: null });
  await ask("POST", "/api/related", { ...owner, raw: "{" });
  await ask("POST", "/api/related", { ...owner, raw: "" });
  await ask("GET", "/api/related", owner);
  await ask("POST", "/api/related", { ...owner, headers: { origin: "http://evil.test" }, body: { path: "a.md", text: "bank" } });
  await ask("POST", "/api/visitors", { ...owner, body: { on: true } });
  await ask("POST", "/api/related", { body: { path: "a.md", text: "bank" } });
}
