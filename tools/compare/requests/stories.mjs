// The page of a story that was built, at `GET /render/{hash}`. The Rust server has no `wiki`
// and no `view` yet, so nothing here builds a story: both servers start with the same folder
// of data, where this file has put one page under the name that a build would give it, and
// they are asked for it, for a story that was not built, and for what is not the name of one.
// `GET` and `POST /api/story` are not asked: they wait for `view`.
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const data = mkdtempSync(join(tmpdir(), "lonely-wiki-compare-stories-"));
process.on("exit", () => rmSync(data, { recursive: true, force: true }));
const hash = "0123456789abcdef".repeat(4);
mkdirSync(join(data, "stories"));
writeFileSync(join(data, "stories", `${hash}.html`), "<!doctype html><title>A story</title><script>document.title = 'played';</script><p>Ação, 😀 and the end.</p>\n");
// What a name must not reach.
writeFileSync(join(data, "stories", "secret.html"), "not a story");
writeFileSync(join(data, "outside.html"), "not a story");

export const env = { WIKI_DATA: data };

export default async function stories({ ask, ownerToken }) {
  const owner = (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie;
  const bot = await ask("POST", "/api/access", { cookie: owner, body: { name: "bot", kind: "agent", role: "reader" } });
  const agent = { authorization: `Bearer ${bot.json.token}` };

  // Without signing in.
  await ask("GET", `/render/${hash}`);
  await ask("GET", `/render/${"f".repeat(64)}`);
  await ask("GET", "/render/abc");
  await ask("GET", `/render/${hash}`, { headers: { authorization: "Bearer lw_invented_invented_invented" } });

  // The page, for a person and for an agent.
  await ask("GET", `/render/${hash}`, { cookie: owner });
  await ask("GET", `/render/${hash}`, { headers: agent });
  await ask("GET", `/render/${hash}?x=1`, { cookie: owner });
  await ask("HEAD", `/render/${hash}`, { cookie: owner });
  await ask("GET", `/render/${hash}`, { cookie: owner, headers: { "if-none-match": "*", range: "bytes=0-9" } });
  await ask("GET", `/render/${hash.replaceAll("a", "%61")}`, { cookie: owner });

  // A story that was not built, and what is not the name of one.
  for (const name of [
    "f".repeat(64), hash.toUpperCase(), hash.slice(1), `${hash}0`, `${hash}.html`, "abc", "secret", "secret.html", "..%2Foutside", "..%2Foutside.html", "%2e%2e", `${hash}%00`, `${hash}%20`, `%20${hash}`,
    `${hash}%2F`, "%ff", "%E0%A4%A", "😀", `${hash.slice(0, 63)}g`, `${hash.slice(0, 62)}é`,
  ]) await ask("GET", `/render/${name}`, { cookie: owner });
  await ask("GET", "/render", { cookie: owner });
  await ask("GET", "/render/", { cookie: owner });
  await ask("GET", `/render/${hash}/`, { cookie: owner });
  await ask("GET", `/render/${hash}/x`, { cookie: owner });
  await ask("GET", `/render//${hash}`, { cookie: owner });

  // Nobody writes to it.
  for (const method of ["POST", "PUT", "DELETE", "OPTIONS"]) await ask(method, `/render/${hash}`, { cookie: owner });
  await ask("POST", `/render/${hash}`);
  await ask("POST", `/render/${hash}`, { cookie: owner, headers: { origin: "http://evil.test" } });

  // A visitor of a public wiki reads it, and only while the wiki is public.
  await ask("POST", "/api/visitors", { cookie: owner, body: { on: true } });
  await ask("GET", `/render/${hash}`);
  await ask("GET", `/render/${"f".repeat(64)}`);
  await ask("GET", "/render/abc");
  await ask("GET", `/render/${hash}/x`);
  await ask("POST", `/render/${hash}`);
  await ask("POST", "/api/visitors", { cookie: owner, body: { on: false } });
  await ask("GET", `/render/${hash}`);
}
