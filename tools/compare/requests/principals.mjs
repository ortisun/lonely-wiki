// The requests about the people and their rights: what stands in front of every address,
// signing in, the account, who has access, visitors, groups, the rules of folders and the
// second factor. Every address here is built in the Rust server.
import { fromBase32, steady, totp } from "../helpers.mjs";

export default async function principals({ ask, base, ownerToken }) {
  const good = "correct horse battery";

  // What stands in front of every address.
  await ask("GET", "/health");
  await ask("HEAD", "/health");
  await ask("POST", "/health");
  await ask("GET", "/api/access");
  await ask("GET", "/api");
  await ask("GET", "/api/");
  await ask("HEAD", "/api/access");
  await ask("OPTIONS", "/api/access");
  await ask("PUT", "/api/access");
  await ask("POST", "/api/visitors", { headers: { "content-type": "text/plain" }, body: { on: true } });
  await ask("POST", "/api/visitors", { headers: { "content-type": null }, raw: "{}" });
  await ask("POST", "/api/visitors", { headers: { origin: "http://evil.test" } });
  await ask("POST", "/api/visitors", { headers: { origin: "null" } });
  await ask("POST", "/api/visitors", { headers: { "sec-fetch-site": "cross-site" } });
  await ask("POST", "/api/visitors", { headers: { "sec-fetch-site": "same-origin", origin: base } });
  await ask("GET", "/render/abc");
  await ask("GET", "/render/a/b");
  await ask("POST", "/render/abc");
  await ask("GET", "/raw/1");
  await ask("GET", "/nowhere");
  await ask("POST", "/nowhere");
  await ask("DELETE", "/nowhere");
  await ask("GET", "/assets/none.js");
  await ask("GET", "/excalidraw/x.woff2");
  await ask("GET", "/w/Some page.md".replaceAll(" ", "%20"));
  await ask("GET", "/%E0%A4%A");

  // Signing in.
  for (const body of [{}, { token: 5 }, null, "x", { token: "" }, { token: "lw_invented_invented_invented" }, { email: "a" }, { email: "a".repeat(255), password: "b" }, { email: "ana@x.test", password: "b".repeat(1001) }, { email: "nobody@x.test", password: "wrong" }, { token: "t", email: 5 }]) {
    await ask("POST", "/api/session", { body });
  }
  await ask("POST", "/api/session", { raw: "" });
  await ask("POST", "/api/session", { raw: "{not json" });
  await ask("POST", "/api/session", { raw: "[1,2" });
  await ask("POST", "/api/session/code", { body: { code: "123456" } });
  await ask("POST", "/api/session/code", { body: { code: 123456 } });
  await ask("POST", "/api/session/code", { body: { code: "1".repeat(101) } });
  await ask("DELETE", "/api/session");
  const first = await ask("POST", "/api/session", { body: { token: ` ${ownerToken} ` } });
  const owner0 = first.cookie;
  await ask("POST", "/api/session", { body: { token: ownerToken }, headers: { "x-forwarded-proto": "https" } });
  await ask("GET", "/api/nothing", { cookie: owner0 });
  await ask("PUT", "/api/access", { cookie: owner0 });
  await ask("GET", "/api/session", { cookie: owner0 });
  await ask("GET", "/api/people", { cookie: owner0 });
  await ask("GET", "/api/people", { headers: { authorization: `Bearer ${ownerToken}` } });
  await ask("GET", "/api/people", { headers: { authorization: `bearer ${ownerToken}` } });
  await ask("GET", "/api/people", { headers: { authorization: `Basic ${ownerToken}` } });
  await ask("GET", "/api/people", { cookie: `x=1; lonely_wiki="${ownerToken}"` });

  // The account of the owner.
  for (const body of [{}, { password: 5 }, { password: good }, { email: "not an email", password: good }, { email: "ana@x.test", password: "short" }, { email: "ana@x.test", password: "x".repeat(201) }, { email: "a".repeat(255), password: good }]) {
    await ask("POST", "/api/account", { cookie: owner0, body });
  }
  const chosen = await ask("POST", "/api/account", { cookie: owner0, body: { email: " Ana@X.test ", password: good } });
  const owner = chosen.cookie;
  await ask("GET", "/api/people", { cookie: owner0 });
  await ask("POST", "/api/session", { body: { token: ownerToken } });
  await ask("POST", "/api/account", { cookie: owner, body: { password: "another long password" } });
  await ask("POST", "/api/account", { cookie: owner, body: { current: "wrong", password: "another long password" } });
  await ask("POST", "/api/account/mail", { cookie: owner, body: { mail: "sometimes" } });
  await ask("POST", "/api/account/mail", { cookie: owner, body: { mail: "off" } });
  await ask("POST", "/api/account/language", { cookie: owner, body: { language: "pt" } });
  await ask("POST", "/api/account/language", { cookie: owner, body: {} });

  // Who has access.
  const access = (body) => ask("POST", "/api/access", { cookie: owner, body });
  for (const body of [
    {}, { name: "x" }, { name: "x", kind: "robot", role: "reader" }, { name: "x", kind: "person", role: "owner" }, { name: "  ", kind: "person", role: "reader" },
    { name: "n".repeat(81), kind: "person", role: "reader" }, { name: "bot 2", kind: "agent", role: "editor" }, { name: "Caio", kind: "person", role: "reader", email: "not an email" },
    { name: "bot 3", kind: "agent", role: "reader", publish_under: ["../x"] }, { name: "bot 4", kind: "agent", role: "reader", publish_under: "drafts" },
    { name: "bot 5", kind: "agent", role: "reader", publish_under: [" "] }, { name: "Dan", kind: "person", role: "reader", send: true }, { name: "Dan", kind: "person", role: "reader", send: "yes" },
  ]) await access(body);
  const bia = await access({ name: " Bia Reis ", kind: "person", role: "editor", email: "Bia@x.test", extra: 1 });
  const bot = await access({ name: "bot", kind: "agent", role: "proposer", publish_under: ["Drafts//", " notes ", "a/b/"], email: "ignored@x.test" });
  await access({ name: "bia reis", kind: "person", role: "reader", email: "bia@x.test" });
  await access({ name: "Bia Reis", kind: "person", role: "reader" });
  const rui = await access({ name: "Rui", kind: "person", role: "reader" });
  const caio = await access({ name: "Caio", kind: "person", role: "proposer", email: "caio@x.test" });
  await ask("GET", "/api/access", { cookie: owner });
  await ask("GET", "/api/access", { headers: { authorization: `Bearer ${bot.json.token}` } });
  await ask("GET", "/api/people", { headers: { authorization: `Bearer ${bot.json.token}` } });
  await ask("POST", "/api/session", { body: { token: bot.json.token } });
  await ask("POST", "/api/account/mail", { headers: { authorization: `Bearer ${bot.json.token}` }, body: { mail: "off" } });
  const biaId = bia.json.principal.id, ruiId = rui.json.principal.id, caioId = caio.json.principal.id, botId = bot.json.principal.id;
  for (const [id, body] of [[biaId, { email: "caio@x.test" }], [biaId, { email: "x" }], [biaId, {}], [biaId, { email: "bia.reis@x.test" }], [botId, { email: "bot@x.test" }], [999, { email: "z@x.test" }], ["abc", { email: "z@x.test" }], ["0", { email: "z@x.test" }], ["1.5", { email: "z@x.test" }], ["2147483648", { email: "z@x.test" }], ["0x2", {}], ["%202", { email: "" }]]) {
    await ask("POST", `/api/access/${id}/email`, { cookie: owner, body });
  }
  for (const id of [1, botId, 999, "abc", biaId]) await ask("POST", `/api/access/${id}/renew`, { cookie: owner });
  await ask("POST", `/api/access/${ruiId}/renew`, { cookie: owner, raw: "not json" });
  await ask("POST", `/api/access/${ruiId}/renew`, { cookie: owner, body: { send: true } });
  await ask("POST", `/api/access/${ruiId}/renew`, { cookie: owner, body: { send: "x" } });
  const ruiToken = (await ask("POST", `/api/access/${ruiId}/renew`, { cookie: owner, body: { send: false } })).json.token;
  const ruiCookie = (await ask("POST", "/api/session", { body: { token: ruiToken } })).cookie;
  await ask("POST", "/api/visitors", { cookie: ruiCookie, body: "not an object" });
  await ask("POST", "/api/visitors", { cookie: ruiCookie, raw: "not json" });
  await ask("GET", "/api/access", { cookie: ruiCookie });
  await ask("POST", "/api/account", { cookie: ruiCookie, body: { password: good } });

  // Visitors.
  for (const body of [{}, { on: "yes" }, { on: 1 }, { on: true }]) await ask("POST", "/api/visitors", { cookie: owner, body });
  await ask("GET", "/api/people");
  await ask("POST", "/api/visitors", { cookie: owner, body: { on: false } });

  // Groups and rules.
  const group = (body, id = "") => ask("POST", `/api/groups${id}`, { cookie: owner, body });
  for (const body of [{}, { name: "x" }, { name: "x", members: "all" }, { name: "x", members: [1.5] }, { name: "x", members: ["1"] }, { name: "  ", members: [] }, { name: "g".repeat(81), members: [] }, { name: "g".repeat(201), members: [] }, { name: "x", members: [1e20] }]) await group(body);
  const team = (await group({ name: " People team ", members: [biaId, caioId, 9999, biaId] })).json.id;
  await group({ name: "people TEAM", members: [] });
  await group({ name: "People", members: [ruiId] }, `/${team}`);
  await group({ name: "People", members: [ruiId] }, "/999");
  await group({ name: "People", members: [ruiId] }, "/abc");
  await group({}, "/abc");
  const other = (await group({ name: "Other", members: [] })).json.id;
  await group({ name: "people", members: [] }, `/${other}`);
  const closed = (body) => ask("POST", "/api/closed", { cookie: owner, body });
  for (const body of [{}, { folder: "people" }, { folder: "people", readers: [1.5] }, { folder: "  ", readers: [] }, { folder: "../x", readers: [] }, { folder: "People/Nothing.md", readers: [] }, { folder: "a.png", readers: [] }, { folder: "people", readers: [], mode: "delete" }, { folder: "f".repeat(1001), readers: [] }, { folder: "people", readers: [], groups: "all" }]) await closed(body);
  await closed({ folder: "/People/", readers: [caioId, 9999], groups: [team, 999] });
  await closed({ folder: "people", readers: [biaId], mode: "write" });
  await closed({ folder: "Policies/Leave", readers: [], groups: [team], mode: "write" });
  await closed({ folder: "notes with spaces ", readers: [] });
  const rules = (await ask("GET", "/api/access", { cookie: owner })).json.closed;
  await ask("POST", "/api/session", { body: { token: (await ask("POST", `/api/access/${caioId}/renew`, { cookie: owner })).json.token } });
  await ask("DELETE", `/api/groups/${other}`, { cookie: owner });
  await ask("DELETE", `/api/groups/${other}`, { cookie: owner });
  await ask("DELETE", "/api/groups/abc", { cookie: owner });
  await ask("DELETE", `/api/groups/${team}`, { cookie: ruiCookie });
  await ask("DELETE", `/api/groups/${team}`, { cookie: owner });
  await ask("DELETE", `/api/closed/${rules[0].id}`, { cookie: owner });
  await ask("DELETE", `/api/closed/${rules[0].id}`, { cookie: owner });
  await ask("DELETE", "/api/closed/x", { cookie: owner });
  await ask("GET", "/api/access", { cookie: owner });

  // The second factor.
  const factor = (step, body, cookie = owner) => ask("POST", `/api/account/second-factor/${step}`, { cookie, body });
  for (const body of [{}, { current: 5 }, { current: "wrong" }]) await factor("start", body);
  await factor("start", { current: "" }, ruiCookie);
  await factor("start", { current: "" }, "");
  await factor("confirm", { code: "123456" });
  await factor("off", { code: "123456" });
  await factor("recovery-codes", { code: "123456" });
  // What follows uses the code of one step of the app, and must not cross into the next.
  await steady();
  const started = await factor("start", { current: good });
  const secret = fromBase32(started.json.secret);
  await factor("confirm", {});
  await factor("confirm", { code: "000000" });
  await factor("confirm", { code: "not a code" });
  const confirmed = await factor("confirm", { code: ` ${totp(secret)} ` });
  const codes = confirmed.json.recovery_codes;
  await factor("start", { current: good });
  await factor("confirm", { code: totp(secret) });
  const waiting = await ask("POST", "/api/session", { body: { email: "ana@x.test", password: good } });
  await ask("GET", "/api/people", { cookie: waiting.cookie });
  await ask("POST", "/api/session/code", { cookie: waiting.cookie, body: { code: "000000" } });
  await ask("POST", "/api/session/code", { cookie: waiting.cookie, body: { code: totp(secret) } });
  const inside = await ask("POST", "/api/session/code", { cookie: waiting.cookie, body: { code: codes[0].toUpperCase().replaceAll("-", " ") } });
  await ask("POST", "/api/session/code", { cookie: waiting.cookie, body: { code: codes[1] } });
  await ask("GET", "/api/people", { cookie: inside.cookie });
  await ask("GET", "/api/access", { cookie: inside.cookie });
  await factor("recovery-codes", { code: "000000" }, inside.cookie);
  const fresh = (await factor("recovery-codes", { code: codes[2] }, inside.cookie)).json.recovery_codes;
  await factor("off", { code: fresh[0] }, inside.cookie);
  await factor("off", { current: "wrong", code: fresh[0] }, inside.cookie);
  await factor("off", { current: good, code: "000000" }, inside.cookie);
  await factor("off", { current: good, code: fresh[0] }, inside.cookie);
  await factor("off", { current: good, code: fresh[1] }, inside.cookie);
  await ask("POST", "/api/session", { body: { email: "ANA@x.test ", password: good } });

  // Revoking, and signing out.
  await ask("DELETE", `/api/access/${ruiId}`, { cookie: ruiCookie });
  await ask("DELETE", `/api/access/${ruiId}`, { cookie: owner });
  await ask("DELETE", `/api/access/${ruiId}`, { cookie: owner });
  await ask("DELETE", "/api/access/1", { cookie: owner });
  await ask("GET", "/api/people", { cookie: ruiCookie });
  await access({ name: "Rui", kind: "person", role: "reader" });
  await ask("GET", "/api/access", { cookie: inside.cookie });
  await ask("DELETE", "/api/session", { cookie: inside.cookie });
  await ask("GET", "/api/people", { cookie: inside.cookie });
  // Wrong passwords, until the brake.
  for (let i = 0; i < 11; i++) await ask("POST", "/api/session", { body: { email: "caio@x.test", password: "wrong" }, note: `try ${i}` });

  // A number that PostgreSQL does not hold as an int is an error of the server in both. The Node
  // server finds it in the statement, after a number of a group was taken, and the Rust one
  // before the statement: so this is asked last, where the numbers of the groups no longer show.
  await group({ name: "x", members: [3000000000] });

}
