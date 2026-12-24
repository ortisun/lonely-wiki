// The requests about who follows what and what each person was told. The Rust server has no
// `wiki` yet, so no change is published here and no notice is written: the lists are empty in
// both servers, and the notices themselves are compared by `fixtures/server/notices.json`.
// `POST /api/follow` is asked for a folder only. With a `path` it needs `view`, which is not
// built (docs/server-in-rust.md, "Where the two servers differ today").
export default async function notices({ ask, ownerToken }) {
  const owner = (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie;
  const access = (body) => ask("POST", "/api/access", { cookie: owner, body });
  const bia = await access({ name: "Bia Reis", kind: "person", role: "reader", email: "bia@x.test" });
  const bot = await access({ name: "bot", kind: "agent", role: "proposer" });
  const biaCookie = (await ask("POST", "/api/session", { body: { token: bia.json.token } })).cookie;
  const agent = { authorization: `Bearer ${bot.json.token}` };

  // Without signing in, and with a token that is nobody's.
  for (const path of ["/api/notices", "/api/following"]) {
    await ask("GET", path);
    await ask("GET", path, { headers: { authorization: "Bearer lw_invented_invented_invented" } });
    await ask("POST", path, { cookie: owner });
  }
  await ask("POST", "/api/notices/read");
  await ask("POST", "/api/follow", { body: { folder: "", on: true } });
  await ask("GET", "/api/notices/read", { cookie: owner });
  await ask("GET", "/api/follow", { cookie: owner });

  // Nothing yet.
  await ask("GET", "/api/notices", { cookie: owner });
  await ask("GET", "/api/following", { cookie: owner });
  await ask("GET", "/api/notices?only=unread&x=1", { cookie: biaCookie });
  await ask("GET", "/api/notices", { headers: agent });
  await ask("GET", "/api/following", { headers: agent });

  // Following a folder, and the whole wiki.
  const follow = (cookie, body) => ask("POST", "/api/follow", { cookie, body });
  for (const body of [
    {}, { on: "yes" }, { on: 1 }, { folder: "concepts" }, { folder: 5, on: true }, { folder: null, on: true }, { path: 5, on: true }, { folder: "x".repeat(401), on: true }, { folder: "a\\b", on: true },
    { folder: "a\u0000b", on: false }, { folder: ` ${"y".repeat(399)} `, on: true }, { folder: ` /${"z".repeat(398)}/ `, on: true }, null, "follow", [],
  ]) await follow(owner, body);
  await ask("POST", "/api/follow", { cookie: owner, raw: "{not json" });
  await ask("POST", "/api/follow", { cookie: owner, raw: "" });
  await ask("POST", "/api/follow", { cookie: owner, headers: { "content-type": "text/plain" }, body: { folder: "", on: true } });
  await ask("GET", "/api/following", { cookie: owner });
  for (const body of [
    { folder: "concepts", on: true }, { folder: "Concepts/", on: true }, { folder: " /Ação e reação// ", on: true }, { folder: "", on: true }, { on: true }, { folder: "/", on: true },
    { folder: "a/b", on: true, extra: 1 }, { folder: "B", on: true }, { folder: "a", on: true }, { folder: "😀", on: true },
  ]) await follow(biaCookie, body);
  await ask("GET", "/api/following", { cookie: biaCookie });
  await ask("GET", "/api/following", { cookie: owner });
  for (const body of [{ folder: "CONCEPTS", on: false }, { folder: "never followed", on: false }, { on: false }, { folder: "acao e reacao", on: false }]) await follow(biaCookie, body);
  await ask("GET", "/api/following", { cookie: biaCookie });

  // An agent follows nothing, and neither does a visitor of a public wiki.
  await ask("POST", "/api/follow", { headers: agent, body: { folder: "", on: true } });
  await ask("POST", "/api/follow", { headers: agent, body: { folder: "", on: false } });
  await ask("POST", "/api/follow", { headers: agent, body: {} });
  await ask("POST", "/api/visitors", { cookie: owner, body: { on: true } });
  await ask("GET", "/api/notices");
  await ask("GET", "/api/following");
  await ask("POST", "/api/follow", { body: { folder: "", on: true } });
  await ask("POST", "/api/follow", { body: { folder: "", on: false } });
  await ask("POST", "/api/notices/read", { body: {} });
  await ask("POST", "/api/visitors", { cookie: owner, body: { on: false } });

  // Marking as read.
  const read = (cookie, body) => ask("POST", "/api/notices/read", { cookie, body });
  for (const body of [
    {}, { ids: [] }, { ids: [1, 2, 3] }, { ids: null }, { ids: "all" }, { ids: [1.5] }, { ids: ["1"] }, { ids: [-1, 0] }, { ids: Array.from({ length: 100 }, (_, at) => at) },
    { ids: Array.from({ length: 101 }, (_, at) => at) }, { ids: [2147483647] }, { ids: [2147483648] }, { ids: [1e20] }, { ids: [1], extra: true }, null, [1],
  ]) await read(biaCookie, body);
  await ask("POST", "/api/notices/read", { cookie: owner, raw: "not json" });
  await ask("POST", "/api/notices/read", { headers: agent, body: { ids: [1] } });
  await ask("GET", "/api/notices", { cookie: biaCookie });

  // Someone whose access ended.
  await ask("DELETE", `/api/access/${bia.json.principal.id}`, { cookie: owner });
  await ask("GET", "/api/notices", { cookie: biaCookie });
  await ask("POST", "/api/follow", { cookie: biaCookie, body: { folder: "", on: true } });
}
