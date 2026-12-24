// The papers that the wiki asks Crossref for. Both servers start without SOURCES=crossref, so
// that nothing here asks Crossref: what is compared is who may ask, and what the wiki says
// when the installation did not turn the papers on. What the wiki makes of an answer of
// Crossref is compared by crates/server/tests/sources.rs with crates/server/tests/node/sources.json.
export default async function sources({ ask, ownerToken }) {
  const owner = (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie;
  const access = (body) => ask("POST", "/api/access", { cookie: owner, body });
  const reader = (await access({ name: "Eva", kind: "person", role: "reader" })).json.token;
  const proposer = (await access({ name: "Rui", kind: "person", role: "proposer" })).json.token;
  const agent = (await access({ name: "bot", kind: "agent", role: "proposer" })).json.token;

  await ask("GET", "/api/sources");
  await ask("GET", "/api/sources?q=banks");
  await ask("GET", "/api/sources?q=banks", { cookie: owner });
  await ask("GET", "/api/sources", { cookie: owner });
  await ask("GET", "/api/sources?q=", { cookie: owner });
  await ask("GET", "/api/sources?q=%ZZ&q=net+settlement", { cookie: owner });
  for (const token of [reader, proposer, agent]) await ask("GET", "/api/sources?q=banks", { headers: { authorization: `Bearer ${token}` } });
  await ask("HEAD", "/api/sources?q=banks", { cookie: owner });
  await ask("POST", "/api/sources?q=banks", { cookie: owner });
  await ask("GET", "/api/sources/x", { cookie: owner });
  await ask("POST", "/api/visitors", { cookie: owner, body: { on: true } });
  await ask("GET", "/api/sources?q=banks");
}
