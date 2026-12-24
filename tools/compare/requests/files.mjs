// The export, at `GET /api/export`: who gets it, and what it holds for each person.
//
// The two servers do not write the same bytes: `fflate` and `flate2` compress with different
// programs, and each entry has the time of its own database. So the archive is asked here,
// outside `ask`, and opened: the names of its entries, in their order, and the fingerprint of
// what each one holds go into the lines to compare as the note of a request for the headers.
import { createHash } from "node:crypto";
import { createRequire } from "node:module";
import { resolve } from "node:path";

const { unzipSync } = createRequire(resolve(import.meta.dirname, "../../../apps/server/package.json"))("fflate");
const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

export default async function files({ ask, base, ownerToken }) {
  /** What the export holds for someone: each entry and the start of the SHA-256 of its bytes. */
  const held = async (who) => {
    const response = await fetch(`${base}/api/export`, { headers: who.cookie ? { cookie: who.cookie } : (who.headers ?? {}) });
    if (response.status !== 200) return `${response.status}`;
    const entries = unzipSync(new Uint8Array(await response.arrayBuffer()));
    return Object.keys(entries).map((name) => `${name}=${entries[name].length}:${createHash("sha256").update(entries[name]).digest("hex").slice(0, 12)}`).join(" | ") || "an empty archive";
  };
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const access = async (name, kind, role) => {
    const made = await ask("POST", "/api/access", { ...owner, body: { name, kind, role } });
    return { id: made.json.id, headers: { authorization: `Bearer ${made.json.token}` } };
  };
  const people = { owner, eva: await access("Eva", "person", "editor"), rui: await access("Rui", "person", "reader"), bot: await access("bot", "agent", "reader"), nobody: {} };
  const everyone = async () => {
    for (const [name, who] of Object.entries(people)) {
      await ask("HEAD", "/api/export", { cookie: who.cookie, headers: who.headers, note: `as ${name}: ${await held(who)}` });
    }
  };
  const write = (path, content) => ({ action: "write", path, content });

  await everyone();
  await ask("GET", "/api/export");
  await ask("POST", "/api/changes", {
    ...owner,
    body: {
      message: "Fill", publish: true, edits: [
        write("Home.md", "# Home\n\nAção, 😀 and the end.\n"), write("deep/er/and deeper/a b.md", "a"), write("pictures/dot.png", PIXEL),
        write("rules/Fees 2026.pdf", Buffer.from("%PDF-1.7\n%%EOF\n").toString("base64")), write("rules/fees.csv", Buffer.from("bank;fee\nAcquirer Norte;0,8\n").toString("base64")),
        write("staff/Pay.md", "salary"), write("flow.mmd", "flowchart LR\n  a --> b\n"), write("big.md", "The same line of a long page.\n".repeat(20_000)), write("empty.md", ""),
      ],
    },
  });
  const home = (await ask("GET", "/api/history?path=Home.md", owner)).json[0].id;
  await ask("POST", "/api/changes", { ...owner, body: { message: "Move and delete", publish: true, edits: [{ action: "write", path: "Home.md", new_path: "Start.md", base_revision: home }, { action: "delete", path: "empty.md", base_revision: (await ask("GET", "/api/history?path=empty.md", owner)).json[0].id }] } });
  await ask("POST", "/api/changes", { ...people.eva, body: { message: "Waits", publish: false, edits: [write("proposed.md", "not in the export")] } });
  await everyone();
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [people.eva.id] } });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "rules/fees.csv", readers: [] } });
  await everyone();
  await ask("POST", "/api/export", owner);
  await ask("GET", "/api/export/x", owner);
  await ask("HEAD", "/api/export?path=Home.md", { ...owner, headers: { range: "bytes=0-1" } });
  await ask("POST", "/api/visitors", { ...owner, body: { on: true } });
  await ask("GET", "/api/export");
}
