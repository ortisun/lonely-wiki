// The tool `search` of `/mcp` where the installation names a model: the documents that have
// the words come first, with `found_by: words`, and up to five that are close in meaning come
// after them, with `found_by: meaning`. Both servers start with a model, which is a server
// that this file starts on this machine, as tools/compare/requests/meaning.mjs does: it knows
// three subjects, and can be told to fail. tools/compare/requests/mcp.mjs asks everything
// else of the layer for agents, on a wiki with no model.
import { createServer } from "node:http";

const SUBJECTS = [/money|payment|refund|cash/gi, /cat|dog|animal|pet/gi, /rain|sun|weather/gi];
let asked = 0;
let broken = false;
const model = createServer(async (request, response) => {
  let body = "";
  for await (const piece of request) body += piece;
  asked += 1;
  if (broken) return void response.writeHead(500, { "content-type": "text/plain" }).end("no memory");
  const { input } = JSON.parse(body);
  const data = input.map((text, index) => ({ index, embedding: [...SUBJECTS.map((one) => (text.match(one) ?? []).length), 0.1] }));
  response.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ data: data.reverse() }));
});
await new Promise((done) => model.listen(0, "127.0.0.1", done));
model.unref();

export const env = { EMBEDDINGS_URL: `http://127.0.0.1:${model.address().port}/v1/`, EMBEDDINGS_MODEL: "m", EMBEDDINGS_KEY: "k" };

export default async function mcpMeaning({ ask, ownerToken }) {
  broken = false;
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const access = async (name, role) => (await ask("POST", "/api/access", { ...owner, body: { name, kind: "agent", role } })).json.token;
  const reader = await access("reader", "reader");
  const proposer = await access("proposer", "proposer");
  const rpc = (token, body, note) => ask("POST", "/mcp", { headers: { accept: "application/json, text/event-stream", authorization: `Bearer ${token}` }, body, note });
  const search = (token, args, note = "") => rpc(token, { jsonrpc: "2.0", id: 1, method: "tools/call", params: { name: "search", arguments: args } }, note);
  /** Publishes, and waits until the model was asked about each document that changed. */
  const publish = async (documents, ...edits) => {
    const before = asked;
    await ask("POST", "/api/changes", { ...owner, body: { message: "x", publish: true, edits } });
    for (let tries = 0; asked < before + documents && tries < 400; tries += 1) await new Promise((done) => setTimeout(done, 25));
    await new Promise((done) => setTimeout(done, 300));
  };
  const write = (path, content) => ({ action: "write", path, content });

  // The description of the tool says that some results come by meaning.
  const listed = await rpc(reader, { jsonrpc: "2.0", id: 1, method: "tools/list" }, "the list where a model is configured");
  await ask("GET", "/health", { note: `the description of search: ${listed.json.result.tools.find((tool) => tool.name === "search").description}` });
  await search(reader, { query: "payment" }, "a wiki with no document");
  const pets = Array.from({ length: 7 }, (_, at) => write(`pets/${at}.md`, `# Pet ${at}\n\nA dog and a cat, ${at} times an animal.`));
  await publish(11, write("a.md", "# Refunds\n\nThe cash goes back."), write("b.md", "# Payment\n\nA payment by card."), write("staff/Pay.md", "# Pay\n\nThe money of each person."), write("c.md", "# Weather\n\nRain, and then the sun."), ...pets);
  for (const query of ["payment", "animal", "pet", "rain", "nothing of the three", "PAYMENT refund cash", "tag:x payment", "payment tag:x", "tag: payment", "tag:", "say\ttag:x", "x-tag:y payment"]) {
    await search(reader, { query });
    await search(proposer, { query, limit: 1 });
  }
  // A folder that is closed to the agent is in neither half of the answer.
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [] } });
  await search(reader, { query: "payment" }, "after staff/ was closed");
  await search(reader, { query: "money" }, "after staff/ was closed");
  // The words still answer when the model does not.
  broken = true;
  await search(reader, { query: "payment" }, "the model fails");
  await search(reader, { query: "nothing of the three" }, "the model fails");
  broken = false;
  await search(reader, { query: "payment" }, "the model answers again");
}
