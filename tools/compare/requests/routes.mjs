// Every address that `apps/server/src/app.ts` declares, asked with no sign-in, as a reader and
// as the owner, and then with no sign-in again once the wiki is public. The addresses are read
// from `app.ts` itself, so an address that is added there is asked here without a line, and an
// address that the Rust server forgot shows as a difference: it answers "There is no such
// address in the API.", or the page of the screens, where the Node server answers its handler.
//
// The other files of this folder ask each address in depth. This one asks every address once
// in each of its shapes: bare, with the query that it reads, and with an empty body.
//
// `WAITS` names the addresses that are not asked, each with the module that it waits for. It is
// empty: every module is ported. A session of writing together is a WebSocket, which
// tools/compare/together.mjs opens, and the layer for agents speaks a protocol of its own, which
// tools/compare/requests/mcp.mjs speaks: here their addresses are asked as any other.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

// A public page says the day of a change, which the Node server writes in the time zone of the
// machine and the Rust server in UTC (docs/server-in-rust.md). With the clock of both in UTC
// the two are the same at every hour, as in tools/compare/requests/public.mjs.
export const env = { TZ: "UTC" };

const source = readFileSync(resolve(import.meta.dirname, "../../../apps/server/src/app.ts"), "utf8");

/** The addresses that wait for a module of the Rust server, each with the module. None waits. */
const WAITS = {};

/** What an address reads of its query, so that it is asked with it as well as bare. */
const QUERIES = {
  "/api/document": ["path=Home.md", "path=staff/Pay.md", "path=nothing.md"],
  "/api/history": ["path=Home.md"],
  "/api/story": ["path=Home.md", "path=story.lcl"],
  "/api/search": ["q=home"],
  "/api/close": ["q=home"],
  "/api/sources": ["q=home"],
  "/api/comments": ["path=Home.md"],
  "/api/highlights": ["path=Home.md"],
  "/api/changes": ["status=proposed"],
  "/api/oidc/callback": ["code=x&state=y"],
  "/logo": ["v=1"],
};

/** The methods of `app.all`. */
const ALL = ["GET", "POST", "PUT", "PATCH", "DELETE"];

/** The addresses that stand for a pattern of `app.ts`: its parameters filled, and `*` as some paths. */
function addressesOf(pattern, spare) {
  if (pattern === "/api/*") return ["/api", "/api/", "/api/nothing", "/api/document/x", "/api/me/", "/api/upkeep/x", "/api/sign-in/x", "/api/together"];
  if (pattern === "/*") return ["/", "/w/Home.md", "/w/staff/Pay.md", "/w/nothing.md", "/nothing", "/sign-in", "/upkeep", "/assets/nothing.js", "/index.html", "/favicon.svg"];
  const filled = pattern
    .replace("/api/access/:id", `/api/access/${spare}`)
    .replace(":decision{approve|reject}", ":decision")
    .replace(":hash", "0123456789abcdef")
    .replace(/:(id|revision)/g, "1");
  return filled.includes(":decision") ? [filled.replace(":decision", "approve"), filled.replace(":decision", "reject")] : [filled];
}

export default async function routes({ ask, ownerToken }) {
  const declared = [...source.matchAll(/\bapp\.(get|post|delete|all)\("([^"]+)"/g)].map(([, method, pattern]) => ({ method, pattern }));
  if (declared.length < 70) throw new Error(`Only ${declared.length} addresses were read from app.ts: the way they are declared changed.`);

  const signIn = async (token) => (await ask("POST", "/api/session", { body: { token } })).cookie;
  const owner = { cookie: await signIn(ownerToken) };
  const access = async (name, kind, role) => (await ask("POST", "/api/access", { ...owner, body: { name, kind, role } })).json;
  const ruiAccess = await access("Rui", "person", "reader");
  const rui = { cookie: await signIn(ruiAccess.token) };
  const spare = (await access("Spare", "person", "reader")).principal.id;
  const write = (path, content) => ({ action: "write", path, content });

  // A wiki with something at each address: documents, a closed folder, a proposal, a group, a
  // webhook, a comment, a highlight, a favorite, someone who follows, a name and a menu.
  await ask("POST", "/api/changes", {
    ...owner,
    body: {
      message: "Fill", publish: true, edits: [
        write("Home.md", "# Home\n\nSee [[Pay]], [[Nothing]] and [[Notes]].\n\n```js\nlet a = 1;\n```\n\n$x^2$\n"),
        write("Notes.md", "---\nreview: 2020-01-01\n---\n# Notes\n\nSee [[Home]].\n"),
        write("staff/Pay.md", "# Pay\n\nSECRET\n"),
        write("story.lcl", "story \"x\" {}\n"),
        write("flow.mmd", "flowchart LR\n  a --> b\n"),
      ],
    },
  });
  await ask("POST", "/api/changes", { ...owner, body: { message: "Waits", publish: false, edits: [write("Proposed.md", "# Proposed\n")] } });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [] } });
  await ask("POST", "/api/groups", { ...owner, body: { name: "Team", members: [ruiAccess.principal.id] } });
  await ask("POST", "/api/webhooks", { ...owner, body: { url: "https://hooks.example.com/x", events: ["change.published"] } });
  await ask("POST", "/api/comments", { ...rui, body: { path: "Home.md", text: "A question." } });
  await ask("POST", "/api/highlights", { ...rui, body: { path: "Home.md", quote: "See" } });
  await ask("POST", "/api/favorite", { ...rui, body: { path: "Home.md", on: true } });
  await ask("POST", "/api/follow", { ...rui, body: { path: "Home.md", on: true } });
  await ask("POST", "/api/read", { ...rui, body: { path: "Home.md" } });
  await ask("POST", "/api/settings", { ...owner, body: { name: "The wiki", logo: null, menu: [{ label: "Pay", to: "staff/Pay.md" }, { label: "Notes", to: "Notes.md" }] } });

  /** One address in each of its shapes, as each of some people. */
  const walk = async (people) => {
    for (const { method, pattern } of declared) {
      const waits = WAITS[`${method} ${pattern}`];
      if (waits) {
        await ask("GET", "/health", { note: `${method} ${pattern} is not asked: it waits for \`${waits}\`` });
        continue;
      }
      const methods = method === "all" ? ALL : [method.toUpperCase()];
      for (const address of addressesOf(pattern, spare)) {
        const shapes = [address, ...(QUERIES[address] ?? []).map((query) => `${address}?${query}`)];
        for (const shape of shapes) {
          for (const verb of methods) {
            for (const [name, who] of Object.entries(people)) {
              // Signing out ends the session, so it is done with one made for it.
              const as = verb === "DELETE" && address === "/api/session" && who.token ? { cookie: await signIn(who.token) } : who;
              // The export is an archive, which the two servers do not compress to the same bytes:
              // tools/compare/requests/files.mjs opens it. Here only its status and its headers.
              const sent = verb === "GET" && address === "/api/export" ? "HEAD" : verb;
              await ask(sent, shape, { cookie: as.cookie, note: `${method} ${pattern} as ${name}` });
            }
          }
        }
      }
    }
  };
  await walk({ nobody: {}, reader: { ...rui, token: ruiAccess.token }, owner: { ...owner, token: ownerToken } });

  // The same addresses for a visitor of a public wiki. The walk of the owner opened the folder
  // again and removed the comment, so both are made again before the wiki opens.
  await ask("GET", "/api/access", owner);
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [] } });
  await ask("POST", "/api/comments", { ...rui, body: { path: "Home.md", text: "Another question." } });
  await ask("POST", "/api/visitors", { ...owner, body: { on: true } });
  await walk({ visitor: {} });
}
