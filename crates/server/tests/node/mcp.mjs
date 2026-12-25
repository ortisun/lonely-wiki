// Writes crates/server/tests/node/mcp.json: what the Node server answers at `/mcp`, so that the
// tests of the Rust server compare with it and not with what someone thought the SDK of the
// Model Context Protocol and zod do. Run it again when apps/server/src/mcp.ts changes, or the
// version of `@modelcontextprotocol/sdk` or of `zod` in the lockfile:
//
//   node crates/server/tests/node/mcp.mjs
//
// It holds four things, and crates/server/tests/mcp.rs lives each again through the Rust server:
//
//   lists     what `tools/list` answers, byte for byte, for each kind of asker: a reader, a
//             proposer, one that publishes alone under some folders, an editor and an owner,
//             then the same where only some people change two folders, and a wiki with a model
//             for the search by meaning. The schemas of the tools are typed once more in Rust,
//             and this is the check that the two are the same.
//   requests  requests in the order they were sent, on a wiki that starts with no document, and
//             the status, the headers and the body of each answer: the transport, the protocol,
//             the batches, and each tool with right and wrong arguments. `never` marks a request
//             that the Node server does not answer at all. A moment in an answer is written
//             `<moment>`, since it is another one at each run.
//   calls     the audit after those requests: who called which tool, with what, and whether it
//             failed.
//   moments   what `Date.parse` makes of a text, in milliseconds, for `since` of
//             `recent_changes`. The clock of this process is in UTC: a moment written without a
//             zone is read in the zone of the machine by Node, and in UTC by the Rust server
//             (docs/server-in-rust.md, "Where the two servers differ today").
//
// The file comes out the same at each run. No token is written in it.
process.env.TZ = "UTC";

import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const here = import.meta.dirname;
const from = (file) => import(resolve(here, "../../../../apps/server/src", file));
const { createApp } = await from("app.ts");
const { openDb } = await from("db.ts");
const { Principals } = await from("principals.ts");
const { Stories } = await from("stories.ts");
const { Wiki } = await from("wiki.ts");

// What the TypeScript writes to the log of the server when a tool fails is not part of the answer.
console.error = () => {};
const work = mkdtempSync(join(tmpdir(), "lw-mcp-"));

/** A wiki of its own, with the agents of the fixture. `meaning` stands for a model that is configured. */
async function wikiOf({ meaning } = {}) {
  const db = await openDb({});
  const principals = new Principals(db);
  const wiki = new Wiki(db, new Stories({ cache: join(work, String(Math.random()).slice(2)) }));
  const app = createApp({ wiki, principals, web: "/nowhere", ...(meaning ? { meaning: { search: async () => [] } } : {}) });
  const tokens = {};
  for (const agent of AGENTS) tokens[agent.name] = (await principals.create(agent)).token;
  return { db, principals, app, tokens };
}

/**
 * Who asks, in the order they are made. The Rust test makes the same ones. An agent reads or
 * proposes, so the editor and the owner are people: the address takes the token of a person too.
 */
const AGENTS = [
  { name: "reader", kind: "agent", role: "reader" },
  { name: "proposer", kind: "agent", role: "proposer" },
  { name: "publisher", kind: "agent", role: "proposer", publish_under: ["drafts", "notes/"] },
  { name: "editor", kind: "person", role: "editor" },
  { name: "owner", kind: "person", role: "owner" },
];

const ACCEPT = "application/json, text/event-stream";

/** One request to `/mcp`, and what came back: nothing within the wait is `never`. */
async function send(app, token, { method = "POST", headers = {}, body }) {
  const sent = { ...(token ? { authorization: `Bearer ${token}` } : {}), ...headers };
  const init = { method, headers: sent };
  if (body !== undefined && method !== "GET" && method !== "HEAD") init.body = body;
  const answer = await Promise.race([app.request("http://wiki.test/mcp", init), new Promise((done) => setTimeout(() => done(null), 700))]);
  if (!answer) return { never: true };
  const kind = answer.headers.get("content-type");
  const told = { status: answer.status, type: kind, allow: answer.headers.get("allow"), cache: answer.headers.get("cache-control") };
  if (kind === "text/event-stream") {
    await answer.body?.cancel();
    return { ...told, stream: true };
  }
  return { ...told, text: await answer.text() };
}

// ---------------------------------------------------------------------------------------------
// The lists.

const list = JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/list" });
const POST = { accept: ACCEPT, "content-type": "application/json" };
const lists = [];
{
  const { principals, app, tokens } = await wikiOf();
  for (const { name } of AGENTS) lists.push({ agent: name, closed: [], meaning: false, text: (await send(app, tokens[name], { headers: POST, body: list })).text });
  // Only some people change these two, and nobody is named: every agent but the owner is told.
  const closed = ["decisions/", "Rules/"];
  for (const folder of closed) await principals.close(folder, [], [], "write");
  for (const { name } of AGENTS) lists.push({ agent: name, closed, meaning: false, text: (await send(app, tokens[name], { headers: POST, body: list })).text });
}
{
  const { app, tokens } = await wikiOf({ meaning: true });
  for (const name of ["reader", "publisher"]) lists.push({ agent: name, closed: [], meaning: true, text: (await send(app, tokens[name], { headers: POST, body: list })).text });
}

// ---------------------------------------------------------------------------------------------
// The requests.

const rpc = (method, params, id = 1) => ({ jsonrpc: "2.0", id, method, ...(params === undefined ? {} : { params }) });
const note = (method, params) => ({ jsonrpc: "2.0", method, ...(params === undefined ? {} : { params }) });
const call = (name, args, id = 1) => rpc("tools/call", { name, ...(args === undefined ? {} : { arguments: args }) }, id);
const INIT = { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "test", version: "1" } };
const init = (more = {}, id = 1) => rpc("initialize", { ...INIT, ...more }, id);
const edit = { action: "write", path: "a.md", content: "# A\n" };

const requests = [];
/** The start of some arguments, for the name of a request, cut between two characters. */
const short = (args, most) => [...JSON.stringify(args)].slice(0, most).join("");
/** A request with the usual headers of a client. `body` is a value, written as JSON, or `raw`, a text sent as it is. */
const ask = (name, as, body, more = {}) => {
  const { raw, headers = {}, method = "POST", ...rest } = more;
  const sent = { ...POST, ...headers };
  for (const key of Object.keys(sent)) if (sent[key] === null) delete sent[key];
  requests.push({ name, as, method, headers: sent, ...(method === "GET" || method === "HEAD" ? {} : { body: raw ?? JSON.stringify(body) }), ...rest });
};

// Who may ask.
ask("no token", null, rpc("ping"));
ask("a token that the wiki never gave", null, rpc("ping"), { headers: { authorization: "Bearer lw_never" } });
ask("another scheme", null, rpc("ping"), { headers: { authorization: "Basic lw_never" } });
ask("no token, a GET", null, undefined, { method: "GET" });
ask("no token, a DELETE", null, undefined, { method: "DELETE", headers: { "content-type": null } });
ask("no token, a method that the address does not have", null, undefined, { method: "PUT" });
ask("no token and nothing else", null, undefined, { raw: "", headers: { accept: null, "content-type": null } });

// The methods of HTTP.
ask("GET opens a stream", "reader", undefined, { method: "GET", headers: { accept: "text/event-stream", "content-type": null } });
ask("GET with both kinds accepted", "reader", undefined, { method: "GET", headers: { "content-type": null } });
ask("GET that does not accept a stream", "reader", undefined, { method: "GET", headers: { accept: "application/json", "content-type": null } });
ask("GET with no Accept", "reader", undefined, { method: "GET", headers: { accept: null, "content-type": null } });
ask("GET with a version that nobody knows", "reader", undefined, { method: "GET", headers: { accept: "text/event-stream", "content-type": null, "mcp-protocol-version": "1999-01-01" } });
ask("GET with a version that is known", "reader", undefined, { method: "GET", headers: { accept: "text/event-stream", "content-type": null, "mcp-protocol-version": "2024-11-05" } });
ask("DELETE", "reader", undefined, { method: "DELETE", headers: { accept: null, "content-type": null } });
ask("DELETE with a body", "reader", rpc("ping"), { method: "DELETE" });
ask("DELETE with a version that nobody knows", "reader", undefined, { method: "DELETE", headers: { accept: null, "content-type": null, "mcp-protocol-version": "2" } });
ask("PUT", "reader", rpc("ping"), { method: "PUT" });
ask("PATCH", "reader", rpc("ping"), { method: "PATCH" });
ask("OPTIONS", "reader", undefined, { method: "OPTIONS", headers: { accept: null, "content-type": null } });

// What a POST must say of itself.
ask("no Accept", "reader", rpc("ping"), { headers: { accept: null } });
ask("only JSON accepted", "reader", rpc("ping"), { headers: { accept: "application/json" } });
ask("only a stream accepted", "reader", rpc("ping"), { headers: { accept: "text/event-stream" } });
ask("anything accepted", "reader", rpc("ping"), { headers: { accept: "*/*" } });
ask("the kinds in capitals", "reader", rpc("ping"), { headers: { accept: "Application/JSON, Text/Event-Stream" } });
ask("the kinds with weights, in the other order", "reader", rpc("ping"), { headers: { accept: "text/event-stream;q=0.5,application/json;q=0.9, text/html" } });
ask("the kinds inside other words", "reader", rpc("ping"), { headers: { accept: "xapplication/jsonx-text/event-streamx" } });
ask("no Content-Type", "reader", rpc("ping"), { headers: { "content-type": null } });
ask("a text", "reader", rpc("ping"), { headers: { "content-type": "text/plain" } });
ask("JSON with a charset", "reader", rpc("ping"), { headers: { "content-type": "application/json; charset=utf-8" } });
ask("JSON in capitals", "reader", rpc("ping"), { headers: { "content-type": "APPLICATION/JSON" } });
ask("JSON with spaces around", "reader", rpc("ping"), { headers: { "content-type": "  application/json  " } });
ask("JSON and a semicolon", "reader", rpc("ping"), { headers: { "content-type": "application/json;" } });
ask("JSON and a parameter that is not one", "reader", rpc("ping"), { headers: { "content-type": "application/json; charset" } });
ask("JSON and a parameter in quotes", "reader", rpc("ping"), { headers: { "content-type": "application/json;charset=\"utf-8\" ; a=b" } });
ask("JSON and a comma after it", "reader", rpc("ping"), { headers: { "content-type": "application/json; a, text/plain" } });
ask("two kinds with a comma", "reader", rpc("ping"), { headers: { "content-type": "application/json, text/plain" } });
ask("a kind that only starts as JSON", "reader", rpc("ping"), { headers: { "content-type": "application/json-patch+json" } });
ask("a kind with a suffix of JSON", "reader", rpc("ping"), { headers: { "content-type": "application/vnd.api+json" } });
ask("a kind that is no kind, then a semicolon", "reader", rpc("ping"), { headers: { "content-type": "application/json x; a=b" } });
ask("the Accept is checked before the Content-Type", "reader", rpc("ping"), { headers: { accept: "text/html", "content-type": "text/plain" } });
ask("the Content-Type is checked before the body", "reader", undefined, { raw: "{", headers: { "content-type": "text/plain" } });

// A body that is not a message.
for (const [name, raw] of [
  ["no body", ""], ["half an object", "{"], ["a word", "ping"], ["null", "null"], ["a number", "1"], ["a text", "\"ping\""], ["true", "true"],
  ["an empty object", "{}"], ["a list of a number", "[1]"], ["a list in a list", "[[]]"], ["a message and more", `${JSON.stringify(rpc("ping"))} x`],
  ["two messages", `${JSON.stringify(rpc("ping"))}${JSON.stringify(rpc("ping"))}`], ["a comment", `${JSON.stringify(rpc("ping"))} // x`],
  ["a single quote", "{'jsonrpc':'2.0','id':1,'method':'ping'}"], ["a comma at the end", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",}"],
  ["a number with a zero in front", "{\"jsonrpc\":\"2.0\",\"id\":01,\"method\":\"ping\"}"], ["a tab in a text", "{\"jsonrpc\":\"2.0\",\"id\":\"a\tb\",\"method\":\"ping\"}"],
  ["NaN", "{\"jsonrpc\":\"2.0\",\"id\":NaN,\"method\":\"ping\"}"], ["a wrong escape", "{\"jsonrpc\":\"2.0\",\"id\":\"\\x41\",\"method\":\"ping\"}"],
  ["another version of JSON-RPC", "{\"jsonrpc\":\"1.0\",\"id\":1,\"method\":\"ping\"}"], ["no version of JSON-RPC", "{\"id\":1,\"method\":\"ping\"}"],
  ["a version that is a number", "{\"jsonrpc\":2.0,\"id\":1,\"method\":\"ping\"}"], ["a method that is a number", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":5}"],
  ["no method", "{\"jsonrpc\":\"2.0\",\"id\":1}"], ["a key that no message has", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"extra\":1}"],
  ["params that are a list", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":[]}"], ["params that are null", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":null}"],
  ["params that are a text", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":\"x\"}"],
  ["a _meta that is a number", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":{\"_meta\":5}}"],
  ["a progress token with a fraction", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":{\"_meta\":{\"progressToken\":1.5}}}"],
  ["a related task that is not one", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":{\"_meta\":{\"io.modelcontextprotocol/related-task\":{\"taskId\":5}}}}"],
  ["a result and a method", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"result\":{}}"], ["a result that is a list", "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":[]}"],
  ["an error without a message", "{\"jsonrpc\":\"2.0\",\"id\":1,\"error\":{\"code\":1}}"], ["an error with a key more", "{\"jsonrpc\":\"2.0\",\"id\":1,\"error\":{\"code\":1,\"message\":\"x\",\"more\":1}}"],
  ["a list with one that is not a message", `[${JSON.stringify(rpc("ping"))},{}]`],
  // An id of each type of JSON.
  ["an id that is null", "{\"jsonrpc\":\"2.0\",\"id\":null,\"method\":\"ping\"}"], ["an id that is true", "{\"jsonrpc\":\"2.0\",\"id\":true,\"method\":\"ping\"}"],
  ["an id that is an object", "{\"jsonrpc\":\"2.0\",\"id\":{},\"method\":\"ping\"}"], ["an id that is a list", "{\"jsonrpc\":\"2.0\",\"id\":[1],\"method\":\"ping\"}"],
  ["an id with a fraction", "{\"jsonrpc\":\"2.0\",\"id\":1.5,\"method\":\"ping\"}"], ["an id past the whole numbers of JavaScript", "{\"jsonrpc\":\"2.0\",\"id\":9007199254740992,\"method\":\"ping\"}"],
  ["an id that rounds past them", "{\"jsonrpc\":\"2.0\",\"id\":9007199254740993,\"method\":\"ping\"}"], ["an id too large for a number", "{\"jsonrpc\":\"2.0\",\"id\":1e400,\"method\":\"ping\"}"],
  ["an id that is a text", "{\"jsonrpc\":\"2.0\",\"id\":\"a\",\"method\":\"ping\"}"], ["an id that is an empty text", "{\"jsonrpc\":\"2.0\",\"id\":\"\",\"method\":\"ping\"}"],
  ["an id with what JSON escapes", "{\"jsonrpc\":\"2.0\",\"id\":\"q\\\"\\\\\\n\\u0001\\u00e9\\ud83d\\ude00/<\",\"method\":\"ping\"}"],
  ["an id that is zero", "{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"ping\"}"], ["an id below zero", "{\"jsonrpc\":\"2.0\",\"id\":-7,\"method\":\"ping\"}"],
  ["an id that is minus zero", "{\"jsonrpc\":\"2.0\",\"id\":-0,\"method\":\"ping\"}"], ["an id written with a fraction of zero", "{\"jsonrpc\":\"2.0\",\"id\":3.0,\"method\":\"ping\"}"],
  ["an id written with an exponent", "{\"jsonrpc\":\"2.0\",\"id\":1E2,\"method\":\"ping\"}"], ["the largest whole number of JavaScript", "{\"jsonrpc\":\"2.0\",\"id\":9007199254740991,\"method\":\"ping\"}"],
  ["the smallest", "{\"jsonrpc\":\"2.0\",\"id\":-9007199254740991,\"method\":\"ping\"}"], ["an id with many digits that is whole", "{\"jsonrpc\":\"2.0\",\"id\":12300000000000000e-14,\"method\":\"ping\"}"],
  // What JSON allows and a reader could get wrong.
  ["the same key twice", "{\"jsonrpc\":\"2.0\",\"id\":1,\"id\":2,\"method\":\"nope\",\"method\":\"ping\"}"], ["spaces and lines around", " \n\t{ \"jsonrpc\" : \"2.0\" ,\r\n \"id\" : 1 , \"method\" : \"ping\" } \n"],
  ["a mark of byte order in front", `\ufeff${JSON.stringify(rpc("ping"))}`], ["two marks of byte order", `\ufeff\ufeff${JSON.stringify(rpc("ping"))}`],
  ["a key named __proto__", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"__proto__\":{\"x\":1}}"],
  ["a key named __proto__ in the params", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":{\"__proto__\":{\"x\":1},\"constructor\":1}}"],
  ["a key named constructor", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"constructor\":1}"],
]) ask(`a body: ${name}`, "reader", undefined, { raw });
// Bytes that are not UTF-8 become U+FFFD where a text has them, and break the JSON anywhere else.
ask("a body: bytes that are not UTF-8 in a text", "reader", undefined, { hex: Buffer.concat([Buffer.from("{\"jsonrpc\":\"2.0\",\"id\":\"a"), Buffer.from([0xff, 0xc3, 0x28, 0xe2, 0x82]), Buffer.from("b\",\"method\":\"ping\"}")]).toString("hex") });
ask("a body: a byte that is not UTF-8 between two keys", "reader", undefined, { hex: Buffer.concat([Buffer.from("{\"jsonrpc\":\"2.0\","), Buffer.from([0xff]), Buffer.from("\"id\":1,\"method\":\"ping\"}")]).toString("hex") });
// The limit of the SDK: 4 MiB. Spaces after a message are still JSON.
ask("a body of exactly 4 MiB", "reader", undefined, { pad: 4 * 1024 * 1024 });
ask("a body of 4 MiB and a byte", "reader", undefined, { pad: 4 * 1024 * 1024 + 1 });

// The version of the protocol, in the header.
for (const version of ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05", "2024-10-07"]) ask(`the version ${version} in the header`, "reader", rpc("ping"), { headers: { "mcp-protocol-version": version } });
ask("a version that nobody knows in the header", "reader", rpc("ping"), { headers: { "mcp-protocol-version": "1999-01-01" } });
ask("a version with a space after it", "reader", rpc("ping"), { headers: { "mcp-protocol-version": "2025-06-18 " } });
ask("a version that nobody knows, and a notification", "reader", note("notifications/initialized"), { headers: { "mcp-protocol-version": "x" } });
ask("a version that nobody knows, and initialize", "reader", init(), { headers: { "mcp-protocol-version": "x" } });
ask("a version that nobody knows, and an initialize that is not one", "reader", rpc("initialize", {}), { headers: { "mcp-protocol-version": "x" } });
ask("a version that nobody knows is told after the message is read", "reader", undefined, { raw: "{}", headers: { "mcp-protocol-version": "x" } });

// initialize.
ask("initialize", "reader", init());
for (const version of ["2025-11-25", "2025-03-26", "2024-11-05", "2024-10-07", "2026-07-28", "1999-01-01", ""]) ask(`initialize with the version ${JSON.stringify(version)}`, "proposer", init({ protocolVersion: version }));
ask("initialize with all that a client may say", "reader", init({
  _meta: { progressToken: 5, more: [1] },
  capabilities: {
    experimental: { a: {}, b: { c: 1 } }, sampling: { context: {}, tools: {} }, elicitation: { form: { applyDefaults: true, x: 1 }, url: {} },
    roots: { listChanged: true }, tasks: { list: {}, cancel: {}, requests: { sampling: { createMessage: {} }, elicitation: { create: {} }, more: 1 }, more: 2 }, extensions: { "x/y": {} },
  },
  clientInfo: { name: "test", title: "Test", version: "1", websiteUrl: "https://x.test", description: "d", icons: [{ src: "https://x.test/i.png", mimeType: "image/png", sizes: ["48x48"], theme: "dark" }] },
  more: { anything: true },
}, "init"));
ask("initialize with an elicitation that says nothing", "reader", init({ capabilities: { elicitation: {} } }));
ask("initialize as a notification", "reader", note("initialize", INIT));
for (const [name, params] of [
  ["no params", undefined], ["empty params", {}], ["a version that is a number", { ...INIT, protocolVersion: 5 }], ["no capabilities", { protocolVersion: "2025-06-18", clientInfo: INIT.clientInfo }],
  ["capabilities that are a list", { ...INIT, capabilities: [] }], ["capabilities that are null", { ...INIT, capabilities: null }], ["a client without a name", { ...INIT, clientInfo: { version: "1" } }],
  ["a client that is a text", { ...INIT, clientInfo: "test" }], ["a client with numbers", { ...INIT, clientInfo: { name: 1, version: 2, title: 3, websiteUrl: 4, description: 5, icons: 6 } }],
  ["icons that are not icons", { ...INIT, clientInfo: { ...INIT.clientInfo, icons: [{}, { src: 1, sizes: [1, "a"], theme: "blue" }, 5] } }],
  ["roots that are true", { ...INIT, capabilities: { roots: true } }], ["a roots.listChanged that is a text", { ...INIT, capabilities: { roots: { listChanged: "yes" } } }],
  ["an experimental that is a text", { ...INIT, capabilities: { experimental: "x" } }], ["experimental values that are not objects", { ...INIT, capabilities: { experimental: { b: 1, 2: "x", 1: null, c: {}, d: [] } } }],
  ["a sampling with numbers", { ...INIT, capabilities: { sampling: { context: 1, tools: "x" } } }], ["an elicitation that is a number", { ...INIT, capabilities: { elicitation: 5 } }],
  ["an elicitation that is a list", { ...INIT, capabilities: { elicitation: [] } }], ["an elicitation with a form that is a number", { ...INIT, capabilities: { elicitation: { form: 5 } } }],
  ["an elicitation with wrong parts", { ...INIT, capabilities: { elicitation: { form: { applyDefaults: "x" }, url: 5 } } }],
  ["tasks with wrong parts", { ...INIT, capabilities: { tasks: { list: 1, cancel: "x", requests: { sampling: { createMessage: 1 }, elicitation: 5 } } } }],
  ["tasks that are a list", { ...INIT, capabilities: { tasks: [] } }], ["extensions with a number", { ...INIT, capabilities: { extensions: { a: 1 } } }],
  ["a _meta with a wrong token", { ...INIT, _meta: { progressToken: "t", "io.modelcontextprotocol/related-task": { taskId: "t" } } }],
  ["many things wrong", { protocolVersion: null, capabilities: { roots: { listChanged: 1 }, sampling: 5 }, clientInfo: { name: [] } }],
  ["a task asked", { ...INIT, task: {} }], ["a task that is no task", { ...INIT, task: 5 }],
]) ask(`initialize: ${name}`, "reader", rpc("initialize", params));

// ping, and the methods that this server does not have.
ask("ping", "reader", rpc("ping"));
ask("ping with empty params", "reader", rpc("ping", {}));
ask("ping with params that nobody reads", "reader", rpc("ping", { a: 1, _meta: { progressToken: "t", x: 1 } }));
ask("ping with a task", "reader", rpc("ping", { task: {} }));
ask("ping with a task that lives some time", "reader", rpc("ping", { task: { ttl: 5 } }));
ask("ping with a task that is no task", "reader", rpc("ping", { task: 5 }));
ask("ping with a task whose time is a text", "reader", rpc("ping", { task: { ttl: "x" } }));
ask("ping with a task that is null", "reader", rpc("ping", { task: null }));
ask("ping with a related task", "reader", rpc("ping", { _meta: { "io.modelcontextprotocol/related-task": { taskId: "t" } } }));
for (const method of [
  "resources/list", "resources/templates/list", "resources/read", "resources/subscribe", "prompts/list", "prompts/get", "logging/setLevel", "completion/complete",
  "tasks/list", "tasks/get", "tasks/cancel", "roots/list", "sampling/createMessage", "elicitation/create", "notifications/initialized", "tools/nope", "Ping", "", "constructor", "__proto__",
]) ask(`the method ${JSON.stringify(method)}`, "proposer", rpc(method, {}, 3));
ask("a method that the server does not have, with a task", "reader", rpc("resources/list", { task: {} }));

// What is no request gets no answer.
ask("a notification", "reader", note("notifications/initialized"));
ask("a notification that nobody knows", "reader", note("notifications/nope", { a: 1 }));
ask("a notification of a cancellation of nothing", "reader", note("notifications/cancelled", { requestId: 5 }));
ask("a notification of progress", "reader", note("notifications/progress", { progressToken: 1, progress: 1 }));
ask("an answer to nothing", "reader", { jsonrpc: "2.0", id: 5, result: {} });
ask("an error for nothing", "reader", { jsonrpc: "2.0", id: 5, error: { code: 1, message: "x" } });
ask("an error for nothing, without an id", "reader", { jsonrpc: "2.0", error: { code: 1, message: "x", data: [1] } });
ask("an empty list", "reader", []);
ask("a list of notifications and answers", "reader", [note("notifications/initialized"), { jsonrpc: "2.0", id: 5, result: {} }]);

// The batches.
ask("a list of one", "reader", [rpc("ping")]);
ask("a list of two", "reader", [rpc("ping", undefined, 1), rpc("ping", undefined, 2)]);
ask("a list where the ids are a number and its text", "reader", [rpc("ping", undefined, 1), rpc("nope", undefined, "1")]);
ask("a list where one id is written in two ways", "reader", undefined, { raw: "[{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"},{\"jsonrpc\":\"2.0\",\"id\":1.0,\"method\":\"nope\"}]" });
ask("a list of a request and a notification", "reader", [note("notifications/initialized"), rpc("ping", undefined, "p")]);
ask("a list of a request and an answer", "reader", [{ jsonrpc: "2.0", id: 1, result: {} }, rpc("ping")]);
ask("a list of every kind of answer", "proposer", [
  rpc("tools/call", { name: "nope" }, "unknown tool"), rpc("ping", undefined, "ping"), rpc("nope", undefined, "unknown method"), rpc("ping", { task: {} }, "task"),
  call("search", {}, "wrong arguments"), rpc("tools/call", undefined, "no params"), call("list_documents", {}, "a tool"), call("read_document", { path: "nothing.md" }, "a tool that fails"),
]);
ask("a list of 100", "reader", Array.from({ length: 100 }, (_, at) => rpc("ping", undefined, at)));
ask("a list of 101", "reader", Array.from({ length: 101 }, (_, at) => rpc("ping", undefined, at)));
ask("a list of 101 that are not messages", "reader", Array.from({ length: 101 }, () => 1));
ask("a list of 100 notifications", "reader", Array.from({ length: 100 }, () => note("notifications/initialized")));
ask("a list with initialize and more", "reader", [init(), rpc("ping", undefined, 2)]);
ask("a list with a notification and initialize", "reader", [note("notifications/initialized"), init()]);
ask("a list with only initialize", "reader", [init()]);
ask("a list with an initialize that is not one, and more", "reader", [rpc("initialize", {}), rpc("ping", undefined, 2)]);
// The same id twice: one answer for it, and which one depends on what answers first.
const twice = {
  "ping, tools/list": [rpc("ping"), rpc("tools/call", { name: "nope" })], "an unknown tool, ping": [rpc("tools/call", { name: "nope" }), rpc("ping")],
  "ping, an unknown method": [rpc("ping"), rpc("nope")], "an unknown method, ping": [rpc("nope"), rpc("ping")],
  "ping, a ping with wrong params": [rpc("ping"), rpc("ping", { task: 5 })], "a ping with wrong params, ping": [rpc("ping", { task: 5 }), rpc("ping")],
  "ping, a task": [rpc("ping"), rpc("ping", { task: {} })], "a task, ping": [rpc("ping", { task: {} }), rpc("ping")],
  "a task, wrong params": [rpc("ping", { task: {} }), rpc("tools/call")], "wrong params, a task": [rpc("tools/call"), rpc("ping", { task: {} })],
  "ping, wrong arguments": [rpc("ping"), call("search", {})], "wrong arguments, ping": [call("search", {}), rpc("ping")],
  "an unknown tool, wrong arguments": [rpc("tools/call", { name: "nope" }), call("search", {})], "wrong arguments, an unknown tool": [call("search", {}), rpc("tools/call", { name: "nope" })],
  "ping, a tool": [rpc("ping"), call("list_documents", {})], "a tool, ping": [call("list_documents", {}), rpc("ping")],
  "wrong arguments, a tool": [call("search", {}), call("list_documents", {})], "a tool, wrong arguments": [call("list_documents", {}), call("search", {})],
  "a tool, an unknown method": [call("list_documents", {}), rpc("nope")], "ping, initialize that is not one": [rpc("ping"), rpc("initialize", {})],
  "initialize that is not one, ping": [rpc("initialize", {}), rpc("ping")], "ping, ping with params": [rpc("ping"), rpc("ping", { a: 1 })],
  "three: a tool, ping, an unknown method": [call("list_documents", {}), rpc("ping"), rpc("nope")],
  "a tool and another id": [call("list_documents", {}), rpc("ping", undefined, 2), rpc("ping")],
  "a tool that waits for another id": [rpc("ping"), call("list_documents", {}, 2), rpc("nope")],
  "a tool that waits for another tool": [call("search", {}), call("list_documents", {}, 2), rpc("ping")],
};
for (const [name, body] of Object.entries(twice)) ask(`the same id twice: ${name}`, "proposer", body);
// A cancellation in the same list as its request: the request is never answered.
const cancelled = (requestId, more = {}) => note("notifications/cancelled", { requestId, ...more });
ask("a ping and its cancellation", "reader", [rpc("ping"), cancelled(1)], { never: true });
ask("a cancellation and then its ping", "reader", [cancelled(1, { reason: "no" }), rpc("ping")], { never: true });
ask("a tool and its cancellation", "reader", [call("list_documents", { folder: "cancelled" }), cancelled(1)], { never: true });
ask("a ping, another and the cancellation of the first", "reader", [rpc("ping", undefined, 1), rpc("ping", undefined, 2), cancelled(1)], { never: true });
ask("a ping and the cancellation of another", "reader", [rpc("ping"), cancelled(2)]);
ask("a ping and the cancellation of the text of its id", "reader", [rpc("ping"), cancelled("1")]);
ask("a ping with the id zero and its cancellation", "reader", [rpc("ping", undefined, 0), cancelled(0)]);
ask("a ping with an empty id and its cancellation", "reader", [rpc("ping", undefined, ""), cancelled("")]);
ask("an unknown method and its cancellation", "reader", [rpc("nope"), cancelled(1)]);
ask("a ping with wrong params and its cancellation", "reader", [rpc("ping", { task: 5 }), cancelled(1)], { never: true });
ask("a task and its cancellation", "reader", [rpc("ping", { task: {} }), cancelled(1)], { never: true });
ask("a request with wrong params and its cancellation", "reader", [rpc("tools/call"), cancelled(1)], { never: true });
ask("an unknown tool and its cancellation", "reader", [rpc("tools/call", { name: "nope" }), cancelled(1)], { never: true });
ask("wrong arguments and their cancellation", "reader", [call("search", {}), cancelled(1)], { never: true });
ask("a ping and a cancellation without params", "reader", [rpc("ping"), note("notifications/cancelled")]);
ask("a ping and a cancellation without an id", "reader", [rpc("ping"), note("notifications/cancelled", {})]);
ask("a ping and a cancellation with a reason that is a number", "reader", [rpc("ping"), cancelled(1, { reason: 5 })]);
ask("a ping and a cancellation with more keys", "reader", [rpc("ping"), cancelled(1, { more: 1, _meta: { x: 1 } })], { never: true });
ask("the same id twice and one cancellation", "reader", [rpc("ping"), rpc("ping", { a: 1 }), cancelled(1)]);
ask("the same id twice, the first an unknown method, and one cancellation", "reader", [rpc("nope"), rpc("ping"), cancelled(1)]);
ask("a ping, its cancellation and another ping with its id", "reader", [rpc("ping"), cancelled(1), rpc("ping", { a: 1 })]);

// tools/list.
ask("tools/list with a cursor", "reader", rpc("tools/list", { cursor: "x" }));
ask("tools/list with a cursor that is a number", "reader", rpc("tools/list", { cursor: 5 }));
ask("tools/list with a _meta and more", "reader", rpc("tools/list", { _meta: {}, more: 1 }));
ask("tools/list with a task", "reader", rpc("tools/list", { task: { ttl: 1 } }));

// tools/call, before any tool runs.
for (const [name, params] of [
  ["no params", undefined], ["empty params", {}], ["a name that is a number", { name: 5 }], ["a name that is null", { name: null }],
  ["arguments that are a list", { name: "search", arguments: [] }], ["arguments that are null", { name: "search", arguments: null }], ["arguments that are a text", { name: "search", arguments: "x" }],
  ["a task", { name: "search", arguments: { query: "x" }, task: {} }], ["a task with a time", { name: "nope", task: { ttl: 5, more: 1 } }], ["a task that is a text", { name: "search", task: "x" }],
  ["a task whose time is a text", { name: 5, arguments: 5, task: { ttl: "x" } }], ["a _meta that is fine and more keys", { name: "list_documents", arguments: {}, _meta: { progressToken: 1 }, more: 1 }],
]) ask(`tools/call: ${name}`, "proposer", rpc("tools/call", params));
// A tool that the wiki does not have, or that this agent may not use.
for (const name of ["nope", "", "About", "about ", "constructor", "__proto__", "toString", "hasOwnProperty", "valueOf", "isPrototypeOf", "propertyIsEnumerable", "toLocaleString", "__defineGetter__", "__defineSetter__", "__lookupGetter__", "__lookupSetter__", "a\nb \"c\" \u00e9\ud83d\ude00"]) {
  ask(`an unknown tool: ${JSON.stringify(name)}`, "proposer", call(name, {}));
}
for (const name of ["writing_guide", "check", "propose_change", "comment", "get_change"]) {
  ask(`a reader calls ${name}`, "reader", call(name, name === "propose_change" ? { message: "x", edits: [edit], publish: true } : {}));
}

// Each tool: arguments that are wrong, in the words of zod.
const wrong = {
  about: [undefined, { more: 1 }],
  search: [undefined, {}, { query: 5 }, { query: null }, { query: ["x"] }, { query: {} }, { query: true }, { query: "x", limit: 0 }, { query: "x", limit: 51 }, { query: "x", limit: 1.5 }, { query: "x", limit: "3" },
    { query: "x", limit: null }, { query: "x", limit: -1 }, { query: "x", limit: true }, { query: "x", limit: [] }, { query: "x", limit: {} }, { limit: 100.5 }, { query: 1, limit: 99 }, { Query: "x" }],
  list_documents: [{ folder: 5 }, { folder: null }, { folder: [] }],
  read_document: [undefined, {}, { path: 1 }, { path: null }, { Path: "a.md" }],
  neighbors: [{}, { path: "a.md", steps: 0 }, { path: "a.md", steps: 4 }, { path: "a.md", steps: 2.5 }, { path: "a.md", steps: "1" }, { steps: 9 }, { path: 1, steps: 0.5 }],
  history: [{}, { path: {} }],
  read_revision: [{}, { revision: 1.5 }, { revision: "1" }, { revision: null }, { revision: 9007199254740992 }, { revision: -9007199254740992 }, { revision: 1e300 }, { revision: -1e300 }, { revision: [] }],
  recent_changes: [{ since: 5 }, { since: null }, { limit: 0 }, { limit: 101 }, { limit: 1.5 }, { since: 1, limit: "x" }],
  highlighted: [{}, { path: 5 }],
  upkeep: [],
  writing_guide: [{}, { kind: "nope" }, { kind: 5 }, { kind: null }, { kind: "Page" }, { kind: ["page"] }, { kind: "" }],
  check: [{}, { edits: [] }, { edits: "x" }, { edits: {} }, { edits: null }, { edits: [1, "x", null, [], true] }, { edits: [{}] }, { edits: [{ action: "x", path: 1, content: 2, new_path: 3, base_revision: "4" }] },
    { edits: [edit, { action: "delete" }, { ...edit, base_revision: 1.5 }, { ...edit, base_revision: null }, { ...edit, content: null }, { ...edit, new_path: null }, { ...edit, base_revision: 9007199254740992 }] },
    { edits: Array.from({ length: 101 }, () => edit) }, { edits: Array.from({ length: 101 }, () => 1) }, { edits: Array.from({ length: 102 }, (_, at) => (at === 101 ? 1 : edit)) },
    { edits: Array.from({ length: 300 }, () => 1) }],
  propose_change: [{}, { message: "x" }, { edits: [edit] }, { message: 1, edits: [edit], publish: "yes" }, { message: "x", edits: [edit], publish: null }, { message: "x", edits: [edit], publish: 1 }, { message: "x", edits: [] }],
  comment: [{}, { path: "a.md" }, { path: "a.md", text: 5 }, { path: "a.md", text: "x", reply_to: 1.5 }, { path: "a.md", text: "x", reply_to: "1" }, { path: "a.md", text: "x", reply_to: null },
    { path: "a.md", text: "x", quote: "q".repeat(2001) }, { path: "a.md", text: "x", quote: "\ud83d\ude00".repeat(2001) }, { path: "a.md", text: "x", quote: 5 }, { path: "a.md", text: "x", quote: null }],
  get_change: [{}, { id: "1" }, { id: 1.5 }, { id: null }],
};
for (const [name, list] of Object.entries(wrong)) for (const args of list) ask(`${name} with ${args === undefined ? "no arguments" : short(args, 80)}`, "proposer", call(name, args));
// Numbers that JSON writes and JavaScript reads as no number, or as another one.
ask("search with a limit too large for a number", "proposer", undefined, { raw: "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"search\",\"arguments\":{\"query\":\"x\",\"limit\":1e400}}}" });
ask("search with a limit too small for a number", "proposer", undefined, { raw: "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"search\",\"arguments\":{\"query\":\"x\",\"limit\":-1e400}}}" });
ask("search with a limit past the whole numbers", "proposer", call("search", { query: "x", limit: 1e300 }));
ask("search with a limit below the whole numbers", "proposer", call("search", { query: "x", limit: -1e300 }));
ask("tools/call with a task whose time is too large for a number", "proposer", undefined, { raw: "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"search\",\"task\":{\"ttl\":1e400}}}" });
ask("tools/call with a name too large for a number", "proposer", undefined, { raw: "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":-1e400}}" });
ask("search with a limit written with an exponent", "proposer", undefined, { raw: "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"search\",\"arguments\":{\"query\":\"zzz\",\"limit\":0.5e1}}}" });
ask("read_revision with a number that rounds to a whole one", "proposer", undefined, { raw: "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"read_revision\",\"arguments\":{\"revision\":7.00000000000000000001}}}" });
ask("arguments whose keys are numbers", "proposer", undefined, { raw: "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"search\",\"arguments\":{\"b\":1,\"2\":2,\"query\":\"zzz\",\"1\":3,\"limit\":2}}}" });

// Each tool: arguments that are right, on a wiki with no document.
const right = {
  about: [{}], search: [{ query: "nothing" }, { query: "tag:x nothing", limit: 50 }, { query: "" }, { query: "x", more: { deep: [1] } }],
  list_documents: [{}, { folder: "a/b/" }, { folder: "" }], read_document: [{ path: "nothing.md" }, { path: "" }, { path: "/a/../b.md" }, { path: "a`b.md" }],
  neighbors: [{ path: "nothing.md" }, { path: "nothing.md", steps: 3 }], history: [{ path: "nothing.md" }],
  read_revision: [{ revision: 1 }, { revision: 0 }, { revision: -1 }, { revision: 2147483647 }, { revision: 2147483648 }, { revision: 9007199254740991 }, { revision: -9007199254740991 }],
  recent_changes: [{}, { limit: 1 }, { limit: 100 }, { since: "2026-12-23T18:00:00Z" }, { since: "2026-12-23T18:00:00.000+02:00", limit: 5 }, { since: "yesterday" }, { since: "" },
    { since: `${"\ud83d\ude00".repeat(25)} is no moment` }, { since: "a `moment` with marks" }],
  writing_guide: [{ kind: "page" }, { kind: "lonely-chart" }, { kind: "excalidraw" }, { kind: "drawio" }, { kind: "bpmn" }, { kind: "mermaid" }, { kind: "image" }, { kind: "file" }],
  check: [{ edits: [edit] }, { edits: [{ ...edit, base_revision: null, new_path: "b.md" }] }, { edits: [{ action: "delete", path: "nothing.md" }] }, { edits: [edit, edit] }, { edits: [{ action: "write", path: "a.exe", content: "x" }] }],
  propose_change: [{ message: "x", edits: [edit], publish: true }, { message: "", edits: [edit] }, { message: "Add a page", edits: [edit] }, { message: "Add another", edits: [{ ...edit, path: "b.md" }], publish: false, more: 1 }],
  get_change: [{ id: 99 }, { id: 0 }, { id: -5 }, { id: 2147483648 }],
};
for (const [name, list] of Object.entries(right)) for (const args of list) ask(`${name} with ${short(args, 90)}`, "proposer", call(name, args));
ask("about, as a reader", "reader", call("about", {}));
ask("about, as one who publishes alone", "publisher", call("about", {}));
ask("about, as the owner", "owner", call("about"));
ask("what the editor publishes", "editor", call("propose_change", { message: "Publish a page", edits: [{ ...edit, path: "c.md" }], publish: true }));
ask("what one who publishes alone may not publish", "publisher", call("propose_change", { message: "Outside", edits: [{ ...edit, path: "d.md" }], publish: true }));
ask("what one who publishes alone publishes", "publisher", call("propose_change", { message: "Inside", edits: [{ ...edit, path: "Drafts/d.md" }], publish: true }));
// A wiki with pages: what the tools that read answer of them.
ask("the editor publishes a page with links", "editor", call("propose_change", { message: "Link the pages", edits: [{ action: "write", path: "e.md", content: "---\ntags: [x, y]\n---\n# E\n\nSee [[c]] and [[nothing]]. The words to find.\n" }], publish: true }));
ask("list_documents of a wiki with pages", "proposer", call("list_documents", {}));
ask("list_documents under a folder", "proposer", call("list_documents", { folder: "/Drafts//" }));
ask("list_documents under a folder in another case", "proposer", call("list_documents", { folder: "drafts" }));
ask("neighbors of a page", "reader", call("neighbors", { path: "e.md", steps: 2 }));
ask("history of a page", "reader", call("history", { path: "c.md" }));
ask("read_revision of a page", "reader", call("read_revision", { revision: 1 }));
ask("search that finds", "reader", call("search", { query: "words find" }));
ask("search by a tag", "reader", call("search", { query: "tag:x", limit: 1 }));
ask("recent_changes of a wiki with pages", "reader", call("recent_changes", {}));
ask("recent_changes since long ago", "reader", call("recent_changes", { since: "2020-01-01", limit: 2 }));
ask("recent_changes since a moment to come", "reader", call("recent_changes", { since: "2999-01-01T00:00:00Z" }));
ask("get_change of a change that waits", "proposer", call("get_change", { id: 1 }));
ask("get_change of a change that was published", "proposer", call("get_change", { id: 5 }));
ask("get_change of the next", "proposer", call("get_change", { id: 6 }));
// The comments and the highlights.
ask("highlighted, of nothing", "reader", call("highlighted", { path: "nothing.md" }));
ask("highlighted, of a page", "reader", call("highlighted", { path: "c.md" }));
ask("upkeep", "reader", call("upkeep", {}));
ask("upkeep with no arguments", "reader", call("upkeep"));
ask("comment with 2,000 characters of two units each", "proposer", call("comment", { path: "nothing.md", text: "x", quote: "\ud83d\ude00".repeat(2000) }));
ask("comment on nothing", "proposer", call("comment", { path: "nothing.md", text: "A question" }));
ask("comment with no words", "proposer", call("comment", { path: "c.md", text: "  " }));
ask("comment on a page", "proposer", call("comment", { path: "c.md", text: "A question", quote: "" }));
ask("an answer to a comment that is not there", "proposer", call("comment", { path: "c.md", text: "An answer", reply_to: 99 }));
ask("comment with a number too large for the database", "proposer", call("comment", { path: "c.md", text: "An answer", reply_to: 2147483648 }));
ask("comment on some words of a page", "proposer", call("comment", { path: "e.md", text: "Which words?", quote: "The words to find." }));
ask("comment on words that the page does not have", "proposer", call("comment", { path: "e.md", text: "Which words?", quote: "No such words." }));
ask("an answer to a comment", "proposer", call("comment", { path: "e.md", text: "These.", reply_to: 2 }));
ask("a reader comments", "reader", call("comment", { path: "e.md", text: "x" }));
ask("read_document of a page with links and comments", "reader", call("read_document", { path: "e.md" }));
ask("read_document of a page that is linked", "reader", call("read_document", { path: "c.md" }));
ask("upkeep of a wiki with comments", "reader", call("upkeep", {}));
ask("no token, a HEAD", null, undefined, { method: "HEAD", headers: { "content-type": null } });
ask("HEAD", "reader", undefined, { method: "HEAD", headers: { accept: "text/event-stream", "content-type": null } });

const { db, app, tokens } = await wikiOf();
for (const request of requests) {
  const { name, as, pad, hex, never, ...sent } = request;
  if (pad) sent.body = JSON.stringify(rpc("ping")).padEnd(pad, " ");
  if (hex) sent.body = Buffer.from(hex, "hex");
  if (as !== null && !tokens[as]) throw new Error(`${name}: there is no agent ${as}.`);
  const answer = await send(app, as === null ? null : tokens[as], sent);
  if (Boolean(answer.never) !== Boolean(never)) throw new Error(`${name}: ${never ? "it was answered" : "it was never answered"}.`);
  if (answer.text && /lw_[A-Za-z0-9_-]{20}/.test(answer.text)) throw new Error(`${name}: the answer holds a token.`);
  delete request.never;
  // A moment is another one at each run.
  if (answer.text) answer.text = answer.text.replace(/\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z/g, "<moment>");
  request.answer = answer;
}
// A request that was never answered may still be at work.
await new Promise((done) => setTimeout(done, 300));
// Every call that was kept, and not the last 100 that `principals.calls()` shows.
const calls = await db.query("select p.name, c.tool, c.input, c.failed from tool_calls c join principals p on p.id = c.principal_id order by c.id");

// ---------------------------------------------------------------------------------------------
// The moments.

const texts = [
  "2026-12-23T18:00:00Z", "2026-12-23T18:00:00.000Z", "2026-12-23T18:00:00.5Z", "2026-12-23T18:00:00.123456789Z", "2026-12-23T18:00:00.1234567891234Z", "2026-12-23T18:00:00.Z",
  "2026-12-23T18:00:00+00:00", "2026-12-23T18:00:00-03:00", "2026-12-23T18:00:00+0530", "2026-12-23T18:00:00+05", "2026-12-23T18:00:00+5:30", "2026-12-23T18:00:00+24:00", "2026-12-23T18:00:00+23:59",
  "2026-12-23T18:00:00+23:60", "2026-12-23T18:00Z", "2026-12-23T18Z", "2026-12-23T18:00", "2026-12-23T18:00:00", "2026-12-23T18:00:00.250", "2026-12-23", "2026-12", "2026", "2026-1", "2026-01-1",
  "2026-13-01", "2026-00-10", "2026-12-32", "2026-02-30", "2026-02-31T00:00:00Z", "2026-12-23T24:00:00Z", "2026-12-23T24:00:00.000Z", "2026-12-23T24:00:01Z", "2026-12-23T24:01:00Z", "2026-12-23T25:00:00Z",
  "2026-12-23T18:60:00Z", "2026-12-23T18:00:60Z", "2026-12-23T1:00:00Z", "2026-12-23T18:0:00Z", "2026-12-23t18:00:00z", "2026-12-23 18:00:00Z", "2026-12-23 18:00:00", "2026-12-23 18:00", "2026-12-23T18:00:00 Z",
  "2026-12-23T18:00:00Z ", " 2026-12-23T18:00:00Z", "2026-12-23T18:00:00ZZ", "2026-12-23T18:00:00z+01", "+002026-12-23T18:00:00Z", "-000001-01-01T00:00:00Z", "-000000-01-01T00:00:00Z", "+275760-09-13T00:00:00.000Z",
  "+275760-09-13T00:00:00.001Z", "-271821-04-20T00:00:00Z", "-271821-04-19T23:59:59.999Z", "+20261-12-23", "20261-12-23", "0000-01-01T00:00:00Z", "0001-01-01", "0099-12-31T23:59:59Z", "1970-01-01T00:00:00Z",
  "1969-12-31T23:59:59.999Z", "1900-02-29", "2000-02-29", "2100-02-29T12:00:00Z", "9999-12-31T23:59:59.999Z", "10000-01-01", "yesterday", "", " ", "now", "today", "0", "1", "12", "32", "49", "50", "99", "100", "1970",
  "2026/12/23", "12/23/2026", "23/12/2026", "12-23-2026", "23-12-2026", "12.23.2026", "2026.12.23", "12/23/26", "12/23/50", "12/23", "1/2/3", "32/1/2", "1/32/2", "13/1/2026", "0/1/2026", "1/0/2026",
  "Dec 23 2026", "Dec 23, 2026", "December 23, 2026", "23 December 2026", "23 Dec 2026 18:00", "23 Dec 2026 18:00:00 GMT", "23 Dec 2026 18:00:00 UTC", "23 Dec 2026 18:00:00 UT", "23 Dec 2026 18:00:00 Z",
  "Wed, 23 Dec 2026 18:00:00 GMT", "Wed Dec 23 2026 18:00:00 GMT+0000 (Coordinated Universal Time)", "Wed Dec 23 2026 15:00:00 GMT-0300 (Brasilia Standard Time)", "Wed Dec 23 2026 18:00:00 GMT+0530",
  "Thu, 23 Dec 2026 18:00:00 GMT", "Dec 23 2026 18:00:00 EST", "Dec 23 2026 18:00:00 EDT", "Dec 23 2026 18:00:00 CST", "Dec 23 2026 18:00:00 CDT", "Dec 23 2026 18:00:00 MST", "Dec 23 2026 18:00:00 MDT",
  "Dec 23 2026 18:00:00 PST", "Dec 23 2026 18:00:00 PDT", "Dec 23 2026 18:00:00 BRT", "Dec 23 2026 18:00:00 GMT+1", "Dec 23 2026 18:00:00 GMT-8", "Dec 23 2026 18:00:00 GMT+01:30", "Dec 23 2026 18:00:00 GMT+0130",
  "Dec 23 2026 18:00:00 GMT+130", "Dec 23 2026 18:00:00 GMT+12345", "Dec 23 2026 18:00:00 +0100", "Dec 23 2026 18:00:00 -0100", "Dec 23 2026 18:00:00+01:00", "Dec 23 2026 18:00:00 UTC+2", "Dec 23 2026 18:00:00 Z+2",
  "Dec 23 2026 6:00 PM", "Dec 23 2026 6:00 pm UTC", "Dec 23 2026 6pm", "Dec 23 2026 12:00 AM UTC", "Dec 23 2026 12:00 PM UTC", "Dec 23 2026 13:00 PM UTC", "Dec 23 2026 0:00 AM UTC", "Dec 23 2026 6:00:00.5 PM UTC",
  "Dec 23 2026 18:00:00.123 UTC", "Dec 23 2026 18:00:00.1 UTC", "Dec 23 2026 18:00:00.12345 UTC", "Dec 23 2026 18:00:00. UTC", "Dec 23 2026 18:00: UTC", "Dec 23 2026 18:: UTC", "Dec 23 2026 18::30 UTC",
  "Dec 23 2026 18:00:00:00 UTC", "Dec 23 2026 18:00:00:00:00 UTC", "Dec 23 2026 24:00 UTC", "Dec 23 2026 24:01 UTC", "Dec 23 2026 25:00 UTC", "Dec 23 2026 18:60 UTC", "Dec 23 2026 18:00:60 UTC",
  "Dec 23", "Dec", "23 Dec", "Dec 2026", "2026 Dec", "2026 Dec 23", "Dec 2026 23", "23 2026 Dec", "Dec 32 2026", "Dec 0 2026", "Dec 23 26", "Dec 23 49", "Dec 23 50", "Dec 23 99", "Dec 23 100", "Dec 23 0",
  "Decem 23 2026", "Dece 23 2026", "DEC 23 2026", "dec 23 2026", "Dez 23 2026", "Mai 23 2026", "May 23 2026", "Maybe 23 2026", "Sept 23 2026", "Septiembre 23 2026", "Jan-23-2026", "23-Jan-2026", "2026-Jan-23",
  "Jan 23 2026 Feb", "Jan Feb 23 2026", "Tuesday Dec 23 2026", "foo Dec 23 2026", "Dec 23 2026 foo", "Dec 23 foo 2026", "foo 2026-12-23", "foo2026", "2026foo", "2026 foo", "the 23 of Dec 2026", "23rd Dec 2026",
  "Dec 23rd 2026", "Dec 23 2026 at 18:00", "Dec 23 2026, 18:00:00", "Dec 23 2026 (a comment) 18:00 UTC", "Dec 23 2026 (a (nested) comment) 18:00 UTC", "Dec 23 2026 (never closed 18:00 UTC", "Dec 23 2026 ) 18:00",
  "(a comment) Dec 23 2026", "Dec 23 2026 18:00 UTC (", "Dec 23 2026 + 18:00", "Dec 23 2026 - 18:00", "Dec 23 2026 18:00 +", "Dec 23 2026 18:00 -", "Dec 23 2026 18:00 + +", "Dec 23 2026 18:00 +1 +2", "Dec 23 2026 18:00 +1 2",
  "Dec 23 2026 18:00 +01:00:00", "Dec 23 2026 18:00 +1:5", "Dec 23 2026 18:00 +99:99", "Dec 23 2026 18:00 +9999", "Dec 23 2026 18:00 +999", "Dec 23 2026 18:00 +99", "Dec 23 2026 18:00 UTC 30", "Dec 23 2026 UTC",
  "Dec 23 2026 UTC+1", "UTC Dec 23 2026", "Z", "T", "T18:00", "18:00", "18:00:00", "18:00 Dec 23 2026", "18:00 UTC Dec 23 2026", "18 Dec 23 2026", "2026-12-23T", "2026-12-23TZ", "2026-12-23T18", "2026-12-23T18:",
  "2026-12-23T18:00:", "2026-12-23T18:00:00.", "2026-12-23T18:00:00,5Z", "2026-12-23T18:00:00+", "2026-12-23T18:00:00-", "2026-12-23T18:00:00+1", "2026-12-23T18:00:00+01:", "2026-12-23T18:00:00+01:0",
  "2026-12-23T18:00:00+01:00:00", "2026-12-23T18:00:00+010", "2026-12-23T18:00:00+01000", "2026-12-23T18:00:00 +01:00", "2026-12-23T18:00:00UTC", "2026-12-23T18:00:00 UTC", "2026-12-23T18:00:00GMT+1",
  "2026-12-23-18:00", "2026-12-23-03:00", "2026-12-23+03:00", "2026-12-23Z", "2026-12-23 Z", "2026-12-23 UTC", "2026-12-23 +01:00", "2026-12Z", "2026Z", "2026 Z", "2026-12-23T18:00:00Z\n", "\t2026-12-23\t",
  "2026-12-23\u00a018:00:00Z", "2026-12-23T18:00:00\u2028Z", "\u00e9 2026-12-23", "2026-12-23 \u00e9", "\ud83d\ude00", "2026-12-23 \ud83d\ude00", "２０２６-12-23", "2026‐12‐23", "20261223", "20261223T180000Z", "2026-W52-3",
  "2026-357", "1766512800000", "1766512800", "-1", "+1", "1e3", "0x10", "1.5", "1,5", "1:2", "1:2:3", "1:2:3.4", "1:2:3:4", ":", "::", "-", "+", ".", "/", "//", "1/", "1//2", "1/2/", "1 2 3", "1 2 3 4", "1, 2, 3", "31 12 2026",
  "12 31 2026", "2026 12 31", "2026 31 12", "32 12 2026", "000012 31 2026", "12 31 02026", "12 31 999999999", "12 31 9999999999", "12 31 99999999999999999999", "12 31 275760", "9 13 275760", "9 14 275760",
  "4 20 -271821", "1 1 1", "1 1 01", "1 1 001", "1 1 0001", "01 01 0000", "1 1 -1", "Jan 1 -1", "Jan 1 -1 UTC", "Jan 1 2026 -1", "Jan 1 2026 0:0 -1", "Jan 1 2026 0:0 -1:", "Jan 1 2026 0:0 UTC-1", "jan 1 2026 0:0 utc",
  "Jan 1 2026 0:0 Utc", "Jan 1 2026 0:0 UTCX", "Jan 1 2026 0:0 GMTX", "Jan 1 2026 0:0 ZZ", "Jan 1 2026 0:0 AMX", "Jan 1 2026 0:0 A", "Jan 1 2026 0:0 P", "Jan 1 2026 0:0 A.M.", "Jan 1 2026 1:0 p.m.", "Jan 1 2026 AM",
  "AM Jan 1 2026", "Jan 1 2026 0:0 AM PM", "Jan 1 2026 12 AM", "Jan 1 2026 12AM", "Jan 1 2026 1 AM", "Jan 1 2026 1AM", "Jan 1 2026 1:AM", "Jan 1 2026 1.5 AM", "Jan 1 2026 1:30.5 AM", "Jan 1 2026 1:30:15.5 AM",
  "Jan 1 2026 1:30:15.555555 AM", "Jan 1 2026 1:30:15.0005 AM", "Jan 1 2026 1:30:15.9999999999 AM", "Jan.1.2026", "Jan/1/2026", "1.Jan.2026", "1/Jan/2026", "Jan1 2026", "Jan12026", "1Jan2026", "1Jan 2026", "2026Jan1",
  "Dec 23 2026 18:00 +400000:00", "Dec 23 2026 18:00 +600000:00", "Dec 23 2026 18:00 +1200000:00", "Dec 23 2026 18:00 +999999999:59", "Dec 23 2026 18:00 +0:999999999", "Dec 23 2026 18:00 -596523:14",
  "Dec 23 2026 18:00 -596523:15", "Dec 23 999999999", "Dec 23 400000", "Dec 23 -400000", "999999999-12-23", "300000 1 1", "1 1 300000", "1 1 275760", "9 13 275760 UTC", "9 13 275760 0:0:0.001 UTC",
  "Sat Jan 1 2026", "Sat, Jan 1 2026", "Sat,Jan 1 2026", "Sat1 Jan 2026", "Sat 1Jan 2026", "T2026", "2026T", "2026 T", "2026-12-23TT18:00", "2026-12-23T 18:00", "2026-12-23 T18:00", "2026-12-23 T 18:00",
];
const moments = texts.map((text) => {
  const at = Date.parse(text);
  return [text, Number.isNaN(at) ? null : at];
});

rmSync(work, { recursive: true, force: true });
const agents = AGENTS.map(({ name, kind, role, publish_under }) => ({ name, kind, role, publish_under: publish_under ?? [] }));
writeFileSync(join(here, "mcp.json"), `${JSON.stringify({ agents, lists, requests, calls, moments }, null, 1)}\n`);
console.log(`${lists.length} lists, ${requests.length} requests, ${calls.length} calls kept, ${moments.length} moments.`);
// PGlite and the timers of the requests that were never answered would keep the process alive.
process.exit(0);
