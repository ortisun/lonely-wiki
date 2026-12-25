// What `/api/sign-in`, `/api/me` and `/api/upkeep` say of how the wiki was installed, to each
// role and to nobody: with an identity provider, a server of email, a draw.io, the papers of
// Crossref, a model for the search by meaning, a mirror in git, and an address of its own.
// tools/compare/requests/shell.mjs asks the same addresses of a wiki that names none of them.
//
// The model is a port where nothing listens and the mirror is a folder that holds somebody
// else's commits, so both fail, and `/api/upkeep` shows why to whoever signed in. Each copy
// and each reading runs beside the requests: before the upkeep is compared, this file waits,
// with requests that are not compared, until the server says both problems.
import { execFileSync } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";

/** A port of this machine where nothing listens. */
const closed = await new Promise((done) => {
  const server = createServer();
  server.listen(0, "127.0.0.1", () => {
    const { port } = server.address();
    server.close(() => done(port));
  });
});

// A folder of git with a commit of its own, which is not a mirror of this wiki.
const mirror = mkdtempSync(join(tmpdir(), "lonely-wiki-compare-mirror-"));
const git = (...args) => execFileSync("git", ["-c", "user.name=x", "-c", "user.email=x@localhost", "-c", "commit.gpgSign=false", ...args], { cwd: mirror, stdio: "ignore" });
git("init", "--quiet");
git("commit", "--quiet", "--allow-empty", "-m", "Mine");

export const env = {
  WIKI_URL: "https://wiki.example.com/",
  DRAWIO_URL: "https://draw.example.com/?embed=1&x=<b>",
  SOURCES: "crossref",
  OIDC_ISSUER: `http://127.0.0.1:${closed}/`,
  OIDC_CLIENT_ID: "wiki",
  SMTP_URL: `smtp://127.0.0.1:${closed}`,
  MAIL_FROM: "The wiki <wiki@example.com>",
  EMBEDDINGS_URL: `http://127.0.0.1:${closed}/v1/`,
  EMBEDDINGS_MODEL: "m",
  WIKI_MIRROR: mirror,
  ...(process.env.LONELY_CHART_BIN ? { LONELY_CHART_BIN: process.env.LONELY_CHART_BIN } : {}),
};

export default async function installed({ ask, base, ownerToken }) {
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const access = async (name, kind, role) => {
    const answer = await ask("POST", "/api/access", { ...owner, body: { name, kind, role } });
    if (kind === "agent") return { headers: { authorization: `Bearer ${answer.json.token}` } };
    return { cookie: (await ask("POST", "/api/session", { body: { token: answer.json.token } })).cookie };
  };
  const everyone = {
    owner, eva: await access("Eva", "person", "editor"), caio: await access("Caio", "person", "proposer"), rui: await access("Rui", "person", "reader"),
    bot: await access("bot", "agent", "proposer"), spy: await access("spy", "agent", "reader"), nobody: {},
  };
  const each = async (path) => {
    for (const [name, who] of Object.entries(everyone)) await ask("GET", path, { ...who, note: `as ${name}` });
  };
  /** Waits until the mirror and the search by meaning said why they failed. Not compared. */
  const settled = async () => {
    const until = Date.now() + 30_000;
    for (;;) {
      const upkeep = await (await fetch(`${base}/api/upkeep`, { headers: { cookie: owner.cookie } })).json();
      if ((upkeep.mirror && upkeep.meaning) || Date.now() > until) return;
      await new Promise((done) => setTimeout(done, 50));
    }
  };

  await each("/api/sign-in");
  await each("/api/me");
  const sent = await ask("POST", "/api/changes", {
    ...owner,
    body: { message: "Start", publish: true, edits: [{ action: "write", path: "Home.md", content: "# Home\n\nSee [[staff/Pay]].\n" }, { action: "write", path: "staff/Pay.md", content: "# Pay\n" }] },
  });
  if (sent.status !== 200) throw new Error(`The wiki was not filled: ${sent.text}`);
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [] } });
  await settled();
  await each("/api/upkeep");
  await each("/api/document?path=Home.md");

  // A public wiki: a visitor is told of the installation only what a visitor uses.
  await ask("POST", "/api/visitors", { ...owner, body: { on: true } });
  await settled();
  for (const path of ["/api/sign-in", "/api/me", "/api/upkeep", "/api/document?path=Home.md"]) await each(path);
  await ask("GET", "/api/sign-in", { cookie: "lonely_wiki_refused=The%20provider%20did%20not%20answer.", note: "after the provider refused" });
}
